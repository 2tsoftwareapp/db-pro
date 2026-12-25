use crate::domain::error::DbError;
use crate::domain::query::QueryParam;
use crate::ports::SqlDialect;

use super::{cell_to_param, qualify, FilterOp, PlaceholderWriter, SortClause, SortDir, TableFilter};

/// The slice of rows one page read asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowWindow {
    pub limit: u64,
    pub offset: u64,
}

pub fn build_select(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    filters: &[TableFilter],
    sorts: &[SortClause],
    limit: u64,
    offset: u64,
) -> Result<(String, Vec<QueryParam>), DbError> {
    build_select_where(
        dialect,
        &qualify(dialect, schema, table),
        build_where(dialect, filters),
        sorts,
        RowWindow { limit, offset },
    )
}

pub(super) fn build_select_where(
    dialect: &dyn SqlDialect,
    target: &str,
    (where_clause, params): (String, Vec<QueryParam>),
    sorts: &[SortClause],
    window: RowWindow,
) -> Result<(String, Vec<QueryParam>), DbError> {
    if dialect.pagination_requires_order_by() && sorts.is_empty() {
        return Err(DbError::Validation("pagination requires an ORDER BY clause".into()));
    }
    let limit =
        i64::try_from(window.limit).map_err(|_| DbError::Validation("limit exceeds database integer range".into()))?;
    let offset = i64::try_from(window.offset)
        .map_err(|_| DbError::Validation("offset exceeds database integer range".into()))?;
    let order_clause = build_order(dialect, sorts);
    let mut pw = PlaceholderWriter::new(dialect);
    pw.counter = params.len();
    let limit_ph = pw.next();
    let offset_ph = pw.next();

    let pagination = dialect.pagination_clause(&limit_ph, &offset_ph);

    let sql = format!("SELECT * FROM {target}{}{}{pagination}", where_clause, order_clause,);

    let mut all_params = params;
    let [first_page_value, second_page_value] = dialect.pagination_values(limit, offset);
    all_params.push(QueryParam::Int64(first_page_value));
    all_params.push(QueryParam::Int64(second_page_value));

    Ok((sql, all_params))
}

pub fn build_count(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    filters: &[TableFilter],
) -> (String, Vec<QueryParam>) {
    build_count_where(dialect, schema, table, build_where(dialect, filters))
}

pub(super) fn build_count_where(
    dialect: &dyn SqlDialect,
    schema: &str,
    table: &str,
    (where_clause, params): (String, Vec<QueryParam>),
) -> (String, Vec<QueryParam>) {
    let target = qualify(dialect, schema, table);

    let sql = format!("SELECT COUNT(*) FROM {target}{}", where_clause,);

    (sql, params)
}

fn build_where(dialect: &dyn SqlDialect, filters: &[TableFilter]) -> (String, Vec<QueryParam>) {
    if filters.is_empty() {
        return (String::new(), Vec::new());
    }

    let mut conditions = Vec::with_capacity(filters.len());
    let mut params = Vec::new();
    let mut pw = PlaceholderWriter::new(dialect);

    for filter in filters {
        let column = dialect.quote_identifier(&filter.column);
        match filter.op {
            FilterOp::IsNull => conditions.push(format!("{column} IS NULL")),
            FilterOp::IsNotNull => conditions.push(format!("{column} IS NOT NULL")),
            FilterOp::Eq => {
                conditions.push(format!("{column} = {}", pw.next()));
                params.push(cell_to_param(&filter.value));
            }
            FilterOp::Neq => {
                conditions.push(format!("{column} != {}", pw.next()));
                params.push(cell_to_param(&filter.value));
            }
            FilterOp::Lt => {
                conditions.push(format!("{column} < {}", pw.next()));
                params.push(cell_to_param(&filter.value));
            }
            FilterOp::Lte => {
                conditions.push(format!("{column} <= {}", pw.next()));
                params.push(cell_to_param(&filter.value));
            }
            FilterOp::Gt => {
                conditions.push(format!("{column} > {}", pw.next()));
                params.push(cell_to_param(&filter.value));
            }
            FilterOp::Gte => {
                conditions.push(format!("{column} >= {}", pw.next()));
                params.push(cell_to_param(&filter.value));
            }
            FilterOp::Like => {
                let placeholder = pw.next();
                conditions.push(dialect.text_like(&column, &placeholder));
                params.push(cell_to_param(&filter.value));
            }
        }
    }

    (format!(" WHERE {}", conditions.join(" AND ")), params)
}

pub(super) fn build_order(dialect: &dyn SqlDialect, sorts: &[SortClause]) -> String {
    if sorts.is_empty() {
        return String::new();
    }

    let parts: Vec<String> = sorts
        .iter()
        .map(|sort| {
            let direction = match sort.direction {
                SortDir::Asc => "ASC",
                SortDir::Desc => "DESC",
            };
            format!("{} {direction}", dialect.quote_identifier(&sort.column))
        })
        .collect();

    format!(" ORDER BY {}", parts.join(", "))
}
