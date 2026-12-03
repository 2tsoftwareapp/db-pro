use super::OracleDialect;
use db_pro_core::ports::SqlDialect;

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
