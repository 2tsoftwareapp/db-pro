use super::*;

#[test]
fn drop_preserves_policy_name_whitespace_and_quotes_identifiers() {
    let sql = plan_drop_policy(" public ", " order\"lines ", " read\"policy ").expect("preview");
    assert_eq!(
        sql,
        "DROP POLICY IF EXISTS \" read\"\"policy \" ON \"public\".\"order\"\"lines\";"
    );
}

#[test]
fn forced_rls_uses_the_force_statement() {
    let sql = plan_table_rls(TableRlsPreviewRequest {
        schema: " public ",
        table: " orders ",
        force: true,
        enable: true,
    })
    .expect("preview");

    assert_eq!(sql, "ALTER TABLE \"public\".\"orders\" FORCE ROW LEVEL SECURITY;");
}
