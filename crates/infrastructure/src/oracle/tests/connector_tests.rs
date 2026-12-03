use super::OracleDialect;
use db_pro_core::{application::sql_builder, domain::query::QueryParam, ports::SqlDialect};

#[test]
fn oracle_update_compares_lob_and_json_values_with_native_helpers() {
    let dialect = OracleDialect;
    assert_eq!(
        dialect.update_value_matches("\"description\"", ":1", "NCLOB"),
        "DBMS_LOB.COMPARE(\"description\", TO_NCLOB(:1)) = 0"
    );
    assert_eq!(
        dialect.update_value_matches("\"payload\"", ":2", "JSON"),
        "JSON_EQUAL(\"payload\", :2)"
    );
}

#[test]
fn oracle_table_pagination_uses_offset_fetch_syntax() {
    let dialect = OracleDialect;
    let (sql, params) = sql_builder::build_select(&dialect, "DBPRO_META", "PREVIEW_FIXTURE", &[], &[], 50, 0)
        .expect("Oracle table preview SQL should build");

    assert_eq!(
        sql,
        "SELECT * FROM \"DBPRO_META\".\"PREVIEW_FIXTURE\" OFFSET :2 ROWS FETCH NEXT :1 ROWS ONLY"
    );
    assert_eq!(params, [QueryParam::Int64(0), QueryParam::Int64(50)]);
}

#[test]
fn oracle_text_filter_converts_values_to_character_data() {
    let dialect = OracleDialect;
    assert_eq!(
        dialect.text_like("\"LABEL\"", ":1"),
        "TO_CHAR(\"LABEL\") LIKE :1 ESCAPE '\\'"
    );
}
