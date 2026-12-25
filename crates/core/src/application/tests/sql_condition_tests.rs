//! Tests for `../sql_builder/condition.rs`.
use super::*;

struct DollarDialect;
impl SqlDialect for DollarDialect {
    fn placeholder(&self, index: usize) -> String {
        format!("${index}")
    }
    fn quote_identifier(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

fn column(name: &str) -> ConditionColumn {
    ConditionColumn {
        name: name.to_owned(),
        data_type: "text".to_owned(),
    }
}

fn equals(name: &str, value: i64) -> RowCondition {
    RowCondition::Compare {
        column: column(name),
        op: CompareOp::Eq,
        value: CellValue::Int64(value),
    }
}

fn select(condition: &RowCondition) -> Result<(String, Vec<QueryParam>), DbError> {
    build_select_matching(
        &DollarDialect,
        "public",
        "t",
        Some(condition),
        &[],
        RowWindow { limit: 50, offset: 100 },
    )
}

#[test]
fn groups_keep_their_precedence_and_pagination_follows_the_filter_params() {
    let condition = RowCondition::All(vec![
        RowCondition::Any(vec![equals("a", 1), equals("b", 2)]),
        RowCondition::Not(Box::new(RowCondition::IsNull(column("c")))),
        RowCondition::InList {
            column: column("d"),
            values: vec![CellValue::Int64(3), CellValue::Int64(4)],
        },
    ]);
    let (sql, params) = select(&condition).unwrap();
    assert_eq!(
        sql,
        "SELECT * FROM \"public\".\"t\" WHERE (\"a\" = $1 OR \"b\" = $2) AND NOT (\"c\" IS NULL) \
         AND \"d\" IN ($3, $4) LIMIT $5 OFFSET $6"
    );
    assert_eq!(params.len(), 6);
    assert_eq!(params[4..], [QueryParam::Int64(50), QueryParam::Int64(100)]);

    let (count, count_params) = build_count_matching(&DollarDialect, "public", "t", Some(&condition)).unwrap();
    assert!(count.starts_with("SELECT COUNT(*) FROM \"public\".\"t\" WHERE ("));
    assert_eq!(count_params.len(), 4);
}

#[test]
fn values_and_identifiers_never_reach_the_sql_unquoted() {
    let condition = RowCondition::Compare {
        column: column("na\"me"),
        op: CompareOp::Neq,
        value: CellValue::Text("'; DROP TABLE t; --".to_owned()),
    };
    let (sql, params) = select(&condition).unwrap();
    assert!(sql.contains("WHERE \"na\"\"me\" <> $1"), "{sql}");
    assert!(!sql.contains("DROP"));
    assert_eq!(params[0], QueryParam::Text("'; DROP TABLE t; --".to_owned()));
}

#[test]
fn no_condition_reads_the_whole_table() {
    let (sql, _) =
        build_select_matching(&DollarDialect, "", "t", None, &[], RowWindow { limit: 1, offset: 0 }).unwrap();
    assert_eq!(sql, "SELECT * FROM \"t\" LIMIT $1 OFFSET $2");
}

#[test]
fn unsupported_or_meaningless_conditions_are_refused() {
    let ilike = RowCondition::Like {
        column: column("a"),
        pattern: "x%".to_owned(),
        case_insensitive: true,
    };
    let null_compare = RowCondition::Compare {
        column: column("a"),
        op: CompareOp::Eq,
        value: CellValue::Null,
    };
    let empty_list = RowCondition::InList {
        column: column("a"),
        values: Vec::new(),
    };
    let nested = (0..=MAX_CONDITION_DEPTH + 1).fold(equals("a", 1), |inner, _| RowCondition::Not(Box::new(inner)));
    for condition in [ilike, null_compare, empty_list, RowCondition::All(Vec::new()), nested] {
        assert!(matches!(select(&condition), Err(DbError::Validation(_))));
    }
}
