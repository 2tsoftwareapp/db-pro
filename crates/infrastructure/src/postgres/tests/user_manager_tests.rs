//! Tests for `../user_manager.rs` (moved out of the source file).
use super::*;

#[test]
fn quote_identifier_escapes_embedded_quotes() {
    assert_eq!(quote_identifier(r#"role"name"#, "role").unwrap(), r#""role""name""#);
}

#[test]
fn quote_identifier_rejects_empty_and_null_values() {
    assert!(matches!(quote_identifier(" ", "role"), Err(DbError::Validation(_))));
    assert!(matches!(
        quote_identifier("role\0name", "role"),
        Err(DbError::Validation(_))
    ));
}

#[test]
fn quote_privilege_allows_known_table_privileges_only() {
    assert_eq!(quote_table_privilege(" select ").unwrap(), "SELECT");
    assert!(matches!(
        quote_table_privilege("SELECT; DROP TABLE users"),
        Err(DbError::Validation(_))
    ));
}

#[test]
fn unsupported_sequence_privilege_is_explicit() {
    assert!(matches!(
        quote_sequence_privilege("DELETE"),
        Err(DbError::Unsupported(_))
    ));
}

#[test]
fn dollar_quote_password_avoids_single_quoted_literal() {
    let quoted = dollar_quote_password("s3cret").expect("encode");
    assert!(quoted.starts_with("$pwd"));
    assert!(quoted.ends_with('$'));
    assert!(!quoted.contains("'s3cret'"));
    assert!(quoted.contains("s3cret"));
}

fn table_grant(via_role: &str, depth: i64, object_name: &str, privilege_type: &str) -> AncestorGrant {
    AncestorGrant {
        privilege: Privilege {
            object_kind: PrivilegeObjectKind::Table,
            schema: "public".to_owned(),
            object_name: object_name.to_owned(),
            privilege_type: privilege_type.to_owned(),
        },
        via_role: via_role.to_owned(),
        depth,
        grantor: Some("qa_maintainer".to_owned()),
        grantable: false,
    }
}

#[test]
fn merge_ancestor_grants_prefers_direct_over_inherited_and_public() {
    let effective = merge_ancestor_grants(vec![
        table_grant("PUBLIC", 999, "orders", "SELECT"),
        table_grant("qa_reporting_base", 1, "orders", "SELECT"),
        table_grant("qa_readonly", 0, "orders", "SELECT"),
    ]);
    assert_eq!(effective.len(), 1);
    assert_eq!(effective[0].source, PrivilegeSource::Direct);
    assert_eq!(effective[0].via_role, None);
}

#[test]
fn merge_ancestor_grants_falls_back_to_inherited_then_public() {
    let effective = merge_ancestor_grants(vec![
        table_grant("PUBLIC", 999, "customers", "SELECT"),
        table_grant("qa_reporting_base", 1, "customers", "SELECT"),
    ]);
    assert_eq!(effective.len(), 1);
    assert_eq!(effective[0].source, PrivilegeSource::Inherited);
    assert_eq!(effective[0].via_role.as_deref(), Some("qa_reporting_base"));

    let public_only = merge_ancestor_grants(vec![table_grant("PUBLIC", 999, "order_total", "EXECUTE")]);
    assert_eq!(public_only.len(), 1);
    assert_eq!(public_only[0].source, PrivilegeSource::Public);
    assert_eq!(public_only[0].via_role, None);
}

#[test]
fn merge_ancestor_grants_keeps_distinct_privileges_on_the_same_object() {
    let effective = merge_ancestor_grants(vec![
        table_grant("qa_readonly", 0, "orders", "SELECT"),
        table_grant("qa_readonly", 0, "orders", "INSERT"),
    ]);
    assert_eq!(effective.len(), 2);
}

fn table_grant_with_option(
    via_role: &str,
    depth: i64,
    object_name: &str,
    privilege_type: &str,
    grantable: bool,
) -> AncestorGrant {
    AncestorGrant {
        grantable,
        ..table_grant(via_role, depth, object_name, privilege_type)
    }
}

#[test]
fn merge_ancestor_grants_ors_grantable_across_equal_depth_rows() {
    // Two grantors at the same depth for the same object/privilege: one
    // without WITH GRANT OPTION, one with it. The merged row must keep the
    // grant option rather than silently dropping it depending on row order.
    let effective = merge_ancestor_grants(vec![
        table_grant_with_option("qa_readonly", 0, "orders", "SELECT", false),
        table_grant_with_option("qa_readonly", 0, "orders", "SELECT", true),
    ]);
    assert_eq!(effective.len(), 1);
    assert!(effective[0].grantable);
}

#[test]
fn merge_ancestor_grants_ors_grantable_across_depths() {
    // A direct grant without WITH GRANT OPTION, plus an inherited grant that
    // does carry it: PostgreSQL still lets the role grant via the inherited
    // membership, so the merged row (reporting the direct grant as its
    // source) must still carry `grantable = true`, not silently drop it
    // because the direct row replaced the deeper one.
    let effective = merge_ancestor_grants(vec![
        table_grant_with_option("qa_readonly", 0, "orders", "SELECT", false),
        table_grant_with_option("qa_reporting_base", 1, "orders", "SELECT", true),
    ]);
    assert_eq!(effective.len(), 1);
    assert_eq!(effective[0].source, PrivilegeSource::Direct);
    assert!(effective[0].grantable);

    // Same inputs in the other arrival order must agree.
    let reversed = merge_ancestor_grants(vec![
        table_grant_with_option("qa_reporting_base", 1, "orders", "SELECT", true),
        table_grant_with_option("qa_readonly", 0, "orders", "SELECT", false),
    ]);
    assert_eq!(reversed.len(), 1);
    assert_eq!(reversed[0].source, PrivilegeSource::Direct);
    assert!(reversed[0].grantable);
}

#[test]
fn merge_ancestor_grants_breaks_equal_depth_ties_deterministically() {
    // Two equally-distant inherited roles (both depth 1): regardless of
    // which arrives from SQL first, the lexicographically smaller via_role
    // wins, so the result does not depend on row order.
    let forward = merge_ancestor_grants(vec![
        table_grant("qa_zeta_readers", 1, "order_items", "SELECT"),
        table_grant("qa_audit_readers", 1, "order_items", "SELECT"),
    ]);
    let reversed = merge_ancestor_grants(vec![
        table_grant("qa_audit_readers", 1, "order_items", "SELECT"),
        table_grant("qa_zeta_readers", 1, "order_items", "SELECT"),
    ]);
    assert_eq!(forward[0].via_role.as_deref(), Some("qa_audit_readers"));
    assert_eq!(forward[0].via_role, reversed[0].via_role);
}

#[test]
fn grant_option_clause_is_empty_unless_requested() {
    assert_eq!(grant_option_clause(false), "");
    assert_eq!(grant_option_clause(true), " WITH GRANT OPTION");
}
