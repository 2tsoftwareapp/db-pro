use super::model::{BuilderColumn, BuilderPredicate};
use super::QueryBuilderPanel;
use gpui_kit::Context;

pub(super) enum PendingChange {
    RemoveFrom { label: String },
    RemoveJoin { index: usize, label: String },
    RemoveColumn { index: usize, label: String },
    RemoveFilter { index: usize, label: String },
    RemoveOrder { index: usize, label: String },
    ClearDraft { sql: String },
}

impl PendingChange {
    pub(super) fn prompt(&self, connection_name: &str) -> String {
        match self {
            Self::RemoveFrom { label } => {
                format!("Remove {label} and all joins and clauses from the draft for {connection_name}?")
            }
            Self::RemoveJoin { label, .. } => format!("Remove {label} and clauses that use its alias?"),
            Self::RemoveColumn { label, .. } => format!("Remove column {label} from this draft?"),
            Self::RemoveFilter { label, .. } => format!("Remove filter {label} from this draft?"),
            Self::RemoveOrder { label, .. } => format!("Remove sort item {label} from this draft?"),
            Self::ClearDraft { sql } => {
                format!("Clear the query draft for {connection_name}? Current target: {sql}")
            }
        }
    }
}

impl QueryBuilderPanel {
    pub(super) fn request_remove_from(&mut self) {
        let Some(table) = &self.draft.table else { return };
        self.pending_change = Some(PendingChange::RemoveFrom {
            label: format!("FROM {} AS {}", qualify(&table.schema, &table.name), table.alias),
        });
    }

    pub(super) fn request_remove_join(&mut self, index: usize) {
        let Some(join) = self.draft.joins.get(index) else {
            return;
        };
        self.pending_change = Some(PendingChange::RemoveJoin {
            index,
            label: format!(
                "INNER JOIN {} AS {}",
                qualify(&join.table.schema, &join.table.name),
                join.table.alias
            ),
        });
    }

    pub(super) fn request_remove_column(&mut self, index: usize) {
        let Some(column) = self.draft.columns.get(index) else {
            return;
        };
        self.pending_change = Some(PendingChange::RemoveColumn {
            index,
            label: column_label(column),
        });
    }

    pub(super) fn request_remove_filter(&mut self, index: usize) {
        let Some(filter) = self.draft.predicates.get(index) else {
            return;
        };
        self.pending_change = Some(PendingChange::RemoveFilter {
            index,
            label: filter_label(filter),
        });
    }

    pub(super) fn request_remove_order(&mut self, index: usize) {
        let Some(order) = self.draft.order_by.get(index) else {
            return;
        };
        self.pending_change = Some(PendingChange::RemoveOrder {
            index,
            label: format!(
                "{}.{} {}",
                order.alias,
                order.column,
                if order.descending { "DESC" } else { "ASC" }
            ),
        });
    }

    pub(super) fn request_clear_draft(&mut self) {
        let Some(table) = &self.draft.table else { return };
        let target = if self.sql_preview.is_empty() {
            format!(
                "draft for FROM {} AS {} ({} join(s), {} column(s), {} filter(s), {} sort item(s))",
                qualify(&table.schema, &table.name),
                table.alias,
                self.draft.joins.len(),
                self.draft.columns.len(),
                self.draft.predicates.len(),
                self.draft.order_by.len(),
            )
        } else {
            self.sql_preview.clone()
        };
        self.pending_change = Some(PendingChange::ClearDraft { sql: target });
    }

    pub(super) fn confirm_pending_change(&mut self, cx: &mut Context<Self>) {
        let Some(change) = self.pending_change.take() else {
            return;
        };
        match change {
            PendingChange::RemoveFrom { .. } | PendingChange::ClearDraft { .. } => self.draft.clear(),
            PendingChange::RemoveJoin { index, .. } => self.remove_join_and_dependents(index),
            PendingChange::RemoveColumn { index, .. } => {
                if index < self.draft.columns.len() {
                    self.draft.columns.remove(index);
                }
            }
            PendingChange::RemoveFilter { index, .. } => {
                if index < self.draft.predicates.len() {
                    self.draft.predicates.remove(index);
                }
            }
            PendingChange::RemoveOrder { index, .. } => {
                if index < self.draft.order_by.len() {
                    self.draft.order_by.remove(index);
                }
            }
        }
        self.notice = Some("Draft updated.".to_owned());
        self.refresh_preview();
        cx.notify();
    }

    pub(super) fn cancel_pending_change(&mut self, cx: &mut Context<Self>) {
        self.pending_change = None;
        cx.notify();
    }
}

fn qualify(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        name.to_owned()
    } else {
        format!("{schema}.{name}")
    }
}

fn column_label(column: &BuilderColumn) -> String {
    let expression = match &column.aggregate {
        Some(aggregate) => format!("{}({}.{})", aggregate, column.table_alias, column.column),
        None => format!("{}.{}", column.table_alias, column.column),
    };
    match &column.alias {
        Some(alias) => format!("{expression} AS {alias}"),
        None => expression,
    }
}

fn filter_label(filter: &BuilderPredicate) -> String {
    if filter.is_null_check {
        format!("{}.{} {}", filter.left_alias, filter.left_column, filter.op)
    } else {
        format!(
            "{}.{} {} {}",
            filter.left_alias, filter.left_column, filter.op, filter.value
        )
    }
}
