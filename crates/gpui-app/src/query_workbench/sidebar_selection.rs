//! Pure multi-selection state and batch SQL/clipboard helpers for the schema explorer sidebar.

use std::collections::HashSet;

use db_pro_core::application::result_export::qualified_sql_name;
use db_pro_core::application::table_sql_templates::{generate_table_sql, TableSqlTemplateKind};

#[derive(Default, Debug, Clone)]
pub(super) struct SidebarSelection {
    selected: HashSet<String>,
    anchor: Option<String>,
}

impl SidebarSelection {
    pub(super) fn contains(&self, table_id: &str) -> bool {
        self.selected.contains(table_id)
    }

    pub(super) fn len(&self) -> usize {
        self.selected.len()
    }

    pub(super) fn is_multi(&self) -> bool {
        self.selected.len() > 1
    }

    pub(super) fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    pub(super) fn select_single(&mut self, table_id: &str) {
        self.selected.clear();
        self.selected.insert(table_id.to_owned());
        self.anchor = Some(table_id.to_owned());
    }

    pub(super) fn toggle(&mut self, table_id: &str) {
        if !self.selected.remove(table_id) {
            self.selected.insert(table_id.to_owned());
            self.anchor = Some(table_id.to_owned());
        }
    }

    /// Selects every visible table between `self.anchor` and `target_id` (inclusive).
    pub(super) fn select_range(&mut self, visible_table_ids: &[String], target_id: &str) {
        let Some(target_idx) = visible_table_ids.iter().position(|id| id == target_id) else {
            self.select_single(target_id);
            return;
        };
        let anchor_idx = self
            .anchor
            .as_deref()
            .and_then(|anchor| visible_table_ids.iter().position(|id| id == anchor))
            .unwrap_or(target_idx);
        let (start, end) = if anchor_idx <= target_idx {
            (anchor_idx, target_idx)
        } else {
            (target_idx, anchor_idx)
        };
        self.selected.clear();
        for id in &visible_table_ids[start..=end] {
            self.selected.insert(id.clone());
        }
        if self.anchor.is_none() {
            self.anchor = Some(target_id.to_owned());
        }
    }

    /// Returns the effective target tables in visible display order.
    /// If `fallback` is part of a multi-selection, returns all selected tables; otherwise just `[fallback]`.
    pub(super) fn ordered_targets(&self, visible_table_ids: &[String], fallback: &str) -> Vec<String> {
        if self.selected.len() > 1 && self.selected.contains(fallback) {
            let ordered: Vec<String> = visible_table_ids
                .iter()
                .filter(|id| self.selected.contains(id.as_str()))
                .cloned()
                .collect();
            if !ordered.is_empty() {
                return ordered;
            }
        }
        vec![fallback.to_owned()]
    }

    /// Returns all currently selected tables in visible display order.
    pub(super) fn selected_in_order(&self, visible_table_ids: &[String]) -> Vec<String> {
        visible_table_ids
            .iter()
            .filter(|id| self.selected.contains(id.as_str()))
            .cloned()
            .collect()
    }
}

pub(super) fn split_table_id(table_id: &str) -> (String, String) {
    match table_id.split_once('.') {
        Some((schema, name)) => (schema.to_owned(), name.to_owned()),
        None => (String::new(), table_id.to_owned()),
    }
}

pub(super) fn format_batch_table_names(driver: &str, tables: &[(String, String)], qualified: bool) -> String {
    tables
        .iter()
        .map(|(schema, name)| {
            if qualified {
                qualified_sql_name(driver, schema, name)
            } else {
                name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn batch_table_sql(
    driver: &str,
    tables: &[(String, String)],
    kind: TableSqlTemplateKind,
) -> Result<String, String> {
    let mut statements = Vec::with_capacity(tables.len());
    for (schema, name) in tables {
        statements.push(generate_table_sql(driver, schema, name, &[], &[], kind)?);
    }
    Ok(statements.join("\n"))
}

pub(super) fn batch_ask_agent_prompt(tables: &[(String, String)]) -> String {
    let list = tables
        .iter()
        .map(|(schema, name)| {
            if schema.is_empty() {
                name.clone()
            } else {
                format!("{schema}.{name}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("Explain these tables and how they relate to each other: {list}.")
}

#[cfg(test)]
#[path = "tests/sidebar_selection_tests.rs"]
mod tests;
