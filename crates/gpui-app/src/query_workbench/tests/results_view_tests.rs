use super::*;

#[test]
fn numeric_columns_align_by_declared_type() {
    for data_type in [
        "INTEGER",
        "BIGINT",
        "SMALLINT",
        "SERIAL",
        "REAL",
        "NUMERIC(12,2)",
        "DECIMAL",
        "DOUBLE PRECISION",
        "FLOAT",
    ] {
        assert!(is_numeric_column(data_type), "{data_type}");
    }
    for data_type in ["TEXT", "VARCHAR(50)", "BOOLEAN", "JSON", "BLOB", "INTERVAL"] {
        assert!(!is_numeric_column(data_type), "{data_type}");
    }
}
