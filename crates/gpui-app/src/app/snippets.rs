//! Built-in SQL starting points offered by the command palette. Edit the names before running.

pub(super) const SNIPPETS: [(&str, &str); 6] = [
    ("SELECT table", "SELECT *\nFROM table_name\nLIMIT 100;"),
    (
        "UPDATE by primary key",
        "UPDATE table_name\nSET column_name = value\nWHERE id = 1;",
    ),
    (
        "INSERT row",
        "INSERT INTO table_name (column_a, column_b)\nVALUES ($1, $2);",
    ),
    ("DELETE with WHERE", "DELETE FROM table_name\nWHERE id = $1;"),
    (
        "EXPLAIN ANALYZE",
        "EXPLAIN (ANALYZE, BUFFERS)\nSELECT *\nFROM table_name\nWHERE id = $1;",
    ),
    (
        "CREATE INDEX",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_table_name_column_name\nON table_name (column_name);",
    ),
];
