//! Foreign keys of a loaded row, as links to the rows they point at.

use db_pro_protocol::{UiCell, UiQueryResult, UiSchemaForeignKey, UiSchemaSummary, UiTableInfo};

use super::row_filter::{column_text, text_literal};
use super::table_data_preview::preview_cell_text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LinkKind {
    /// This row references one row of another table.
    References,
    /// Rows of another table reference this one.
    ReferencedBy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RowLink {
    pub(super) kind: LinkKind,
    pub(super) schema: String,
    pub(super) table: String,
    /// The columns of this row the link is built from.
    pub(super) columns: Vec<String>,
    /// The key values, `8412` or `8412, eu`.
    pub(super) value: String,
    /// WHERE text that finds the linked rows.
    pub(super) filter: String,
}

/// Every link of `row`. A key with a NULL or cut-off value links to nothing.
pub(super) fn row_links(
    result: &UiQueryResult,
    row: usize,
    info: &UiTableInfo,
    summary: Option<&UiSchemaSummary>,
) -> Vec<RowLink> {
    let Some(cells) = result.rows.get(row) else {
        return Vec::new();
    };
    let value_of = |name: &String| {
        let index = result.columns.iter().position(|column| column.name == *name)?;
        cells.get(index)
    };
    let outbound = info.foreign_keys.iter().filter_map(|key| {
        let (value, filter) = link_target(&key.from_columns, &key.to_columns, value_of)?;
        Some(RowLink {
            kind: LinkKind::References,
            schema: key.to_schema.clone(),
            table: key.to_table.clone(),
            columns: key.from_columns.clone(),
            value,
            filter,
        })
    });
    let inbound = inbound_keys(info, summary).filter_map(|(schema, table, key)| {
        let (value, filter) = link_target(&key.to_columns, &key.from_columns, value_of)?;
        Some(RowLink {
            kind: LinkKind::ReferencedBy,
            schema: schema.clone(),
            table: table.clone(),
            columns: key.to_columns.clone(),
            value,
            filter,
        })
    });
    outbound.chain(inbound).collect()
}

/// Tables with a foreign key to this one, by name.
pub(super) fn referencing_tables(info: &UiTableInfo, summary: Option<&UiSchemaSummary>) -> Vec<String> {
    let mut tables: Vec<String> = inbound_keys(info, summary)
        .map(|(schema, table, _)| format!("{schema}.{table}"))
        .collect();
    tables.sort();
    tables.dedup();
    tables
}

fn inbound_keys<'a>(
    info: &'a UiTableInfo,
    summary: Option<&'a UiSchemaSummary>,
) -> impl Iterator<Item = (&'a String, &'a String, &'a UiSchemaForeignKey)> {
    summary
        .into_iter()
        .flat_map(|summary| &summary.table_details)
        .flat_map(|table| {
            table
                .foreign_keys
                .iter()
                .map(move |key| (&table.schema, &table.name, key))
        })
        .filter(|(_, _, key)| key.to_schema == info.schema && key.to_table == info.name)
}

fn link_target<'a>(
    own_columns: &[String],
    linked_columns: &[String],
    value_of: impl Fn(&String) -> Option<&'a UiCell>,
) -> Option<(String, String)> {
    if own_columns.is_empty() || own_columns.len() != linked_columns.len() {
        return None;
    }
    let mut values = Vec::with_capacity(own_columns.len());
    let mut predicates = Vec::with_capacity(own_columns.len());
    for (own, linked) in own_columns.iter().zip(linked_columns) {
        let cell = value_of(own).filter(|cell| !cell.is_truncated())?;
        let literal = match cell {
            UiCell::Null | UiCell::Json(_) | UiCell::Bytes(_) => return None,
            UiCell::Boolean(value) => value.to_string(),
            UiCell::Number(value) => value.clone(),
            UiCell::Text(value) => text_literal(value),
        };
        values.push(preview_cell_text(cell));
        predicates.push(format!("{} = {literal}", column_text(linked)));
    }
    Some((values.join(", "), predicates.join(" AND ")))
}

#[cfg(test)]
#[path = "tests/table_links_tests.rs"]
mod tests;
