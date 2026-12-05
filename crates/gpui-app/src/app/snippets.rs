//! Built-in SQL starting points offered by the command palette with `${1:...}` tab stops.

pub(super) const SNIPPETS: [(&str, &str); 6] = [
    ("SELECT table", "SELECT ${1:*}\nFROM ${2:table_name}\nLIMIT ${3:100};"),
    (
        "UPDATE by primary key",
        "UPDATE ${1:table_name}\nSET ${2:column_name} = ${3:value}\nWHERE ${4:id} = ${5:1};",
    ),
    (
        "INSERT row",
        "INSERT INTO ${1:table_name} (${2:column_a}, ${3:column_b})\nVALUES (${4:value_a}, ${5:value_b});",
    ),
    (
        "DELETE with WHERE",
        "DELETE FROM ${1:table_name}\nWHERE ${2:id} = ${3:1};",
    ),
    (
        "EXPLAIN ANALYZE",
        "EXPLAIN (ANALYZE, BUFFERS)\nSELECT ${1:*}\nFROM ${2:table_name}\nWHERE ${3:id} = ${4:1};",
    ),
    (
        "CREATE INDEX",
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_${1:table_name}_${2:column_name}\nON ${1:table_name} (${2:column_name});",
    ),
];
