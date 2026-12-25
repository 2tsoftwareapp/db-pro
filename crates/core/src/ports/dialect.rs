use crate::domain::query::QueryParam;

pub trait SqlDialect: Send + Sync {
    fn placeholder(&self, index: usize) -> String;
    fn quote_identifier(&self, name: &str) -> String;
    fn pagination_clause(&self, limit_placeholder: &str, offset_placeholder: &str) -> String {
        format!(" LIMIT {limit_placeholder} OFFSET {offset_placeholder}")
    }

    /// Values in bind order for `pagination_clause`; positional drivers may need these swapped.
    fn pagination_values(&self, limit: i64, offset: i64) -> [i64; 2] {
        [limit, offset]
    }

    fn pagination_requires_order_by(&self) -> bool {
        false
    }

    /// Text comparison for contains / starts with / ends with.
    /// Postgres and SQLite accept `CAST AS TEXT`. MySQL and SQL Server do not.
    fn text_like(&self, column: &str, placeholder: &str) -> String {
        format!("CAST({column} AS TEXT) LIKE {placeholder} ESCAPE '\\'")
    }

    /// Case-insensitive variant of [`Self::text_like`]; `None` when the database has no ILIKE.
    fn text_ilike(&self, _column: &str, _placeholder: &str) -> Option<String> {
        None
    }

    /// Operand for comparing a column of `data_type` with one bound filter value.
    /// Returns the SQL around the placeholder and the parameter to bind for it.
    fn filter_operand(&self, placeholder: &str, _data_type: &str, param: QueryParam) -> (String, QueryParam) {
        (placeholder.to_owned(), param)
    }

    /// SQL predicate that compares an editable value against the value originally loaded.
    fn update_value_matches(&self, column: &str, placeholder: &str, _data_type: &str) -> String {
        format!("{column} = {placeholder}")
    }

    /// SQL expression that assigns a bound value to an editable column.
    fn update_value_expression(&self, placeholder: &str, _data_type: &str) -> String {
        placeholder.to_owned()
    }
}
