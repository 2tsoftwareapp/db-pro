//! What the empty / truncate / drop dialog will run: pure SQL and wording.

use db_pro_core::application::object_sql_templates::supports_drop_cascade;
use db_pro_core::application::result_export::qualified_sql_name;
use db_pro_core::application::table_sql_templates::{table_mutation_capabilities, TableSqlTemplateKind};
use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::{UiSchemaSummary, UiSequenceSummary};

use super::sidebar_menu_model::SidebarMenuTarget;
use super::sidebar_selection::batch_table_sql;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DestroyAction {
    Empty,
    Truncate,
    Drop,
}

impl DestroyAction {
    pub(super) fn verb(self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Truncate => "Truncate",
            Self::Drop => "Drop",
        }
    }

    pub(super) fn past_tense(self) -> &'static str {
        match self {
            Self::Empty => "Emptied",
            Self::Truncate => "Truncated",
            Self::Drop => "Dropped",
        }
    }
}

/// Objects picked in the explorer, waiting for the user to confirm what happens to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DestroyPlan {
    pub(super) driver: String,
    /// Never empty; more than one only for tables.
    pub(super) targets: Vec<SidebarMenuTarget>,
}

impl DestroyPlan {
    fn tables(&self) -> Option<Vec<(String, String)>> {
        self.targets
            .iter()
            .map(|target| match target {
                SidebarMenuTarget::Table { schema, name } => Some((schema.clone(), name.clone())),
                _ => None,
            })
            .collect()
    }

    fn is_postgres(&self) -> bool {
        DriverType::from_name(&self.driver) == Some(DriverType::Postgres)
    }

    /// Choices for the dialog, from least to most destructive.
    pub(super) fn actions(&self) -> Vec<DestroyAction> {
        if self.tables().is_none() {
            return vec![DestroyAction::Drop];
        }
        let mut actions = vec![DestroyAction::Empty];
        if table_mutation_capabilities(&self.driver).truncate {
            actions.push(DestroyAction::Truncate);
        }
        actions.push(DestroyAction::Drop);
        actions
    }

    pub(super) fn supports_cascade(&self, action: DestroyAction) -> bool {
        match action {
            DestroyAction::Empty => false,
            DestroyAction::Truncate => self.is_postgres(),
            DestroyAction::Drop => self
                .targets
                .iter()
                .filter_map(|target| target.drop_parts().ok())
                .any(|(_, _, target)| supports_drop_cascade(&self.driver, target)),
        }
    }

    pub(super) fn sql(&self, action: DestroyAction, cascade: bool) -> Result<String, String> {
        let cascade = cascade && self.supports_cascade(action);
        let Some(tables) = self.tables() else {
            let statements: Result<Vec<String>, String> = self
                .targets
                .iter()
                .map(|target| target.drop_sql(&self.driver, cascade))
                .collect();
            return Ok(statements?.join("\n"));
        };
        let kind = match action {
            DestroyAction::Empty => TableSqlTemplateKind::Empty,
            DestroyAction::Truncate => TableSqlTemplateKind::Truncate,
            DestroyAction::Drop => TableSqlTemplateKind::Drop,
        };
        if action == DestroyAction::Empty || !self.is_postgres() {
            return batch_table_sql(&self.driver, &tables, kind);
        }
        // One statement, so tables that reference each other do not block one another.
        let names: Vec<String> = tables
            .iter()
            .map(|(schema, name)| qualified_sql_name(&self.driver, schema, name))
            .collect();
        let keyword = if action == DestroyAction::Drop {
            "DROP TABLE"
        } else {
            "TRUNCATE TABLE"
        };
        let suffix = if cascade { " CASCADE" } else { "" };
        Ok(format!("{keyword} {}{suffix};", names.join(", ")))
    }

    /// What the dialog names as its object: one title, or the number of tables.
    pub(super) fn subject(&self) -> String {
        match self.targets.as_slice() {
            [target] => format!("{} {}", target.kind_label().to_lowercase(), target.title()),
            targets => format!("{} tables", targets.len()),
        }
    }

    pub(super) fn consequence(&self, action: DestroyAction, cascade: bool) -> String {
        let base = match (action, self.targets.first()) {
            (DestroyAction::Empty, _) => "Deletes every row. The table and its structure stay.",
            (DestroyAction::Truncate, _) => {
                "Removes every row at once without running row-level delete triggers. The structure stays."
            }
            (DestroyAction::Drop, Some(SidebarMenuTarget::Table { .. })) => {
                "Removes the table with all of its rows, indexes and triggers."
            }
            (DestroyAction::Drop, Some(SidebarMenuTarget::Column { .. })) => {
                "Removes the column and its values from every row."
            }
            (DestroyAction::Drop, Some(SidebarMenuTarget::Schema { .. })) if cascade || !self.is_postgres() => {
                "Removes the schema and every object in it."
            }
            (DestroyAction::Drop, Some(SidebarMenuTarget::Schema { .. })) => {
                "Removes the schema. PostgreSQL refuses while the schema still holds objects."
            }
            (DestroyAction::Drop, _) => "Removes the object and its definition.",
        };
        if cascade && action == DestroyAction::Truncate {
            format!("{base} CASCADE also empties every table that references it.")
        } else if cascade {
            format!("{base} CASCADE also removes everything that depends on it.")
        } else {
            base.to_owned()
        }
    }

    /// Sequence note: dropping an owned sequence breaks the default of its column.
    pub(super) fn owner_note(&self, summary: &UiSchemaSummary) -> Option<String> {
        let [SidebarMenuTarget::Sequence { schema, name, .. }] = self.targets.as_slice() else {
            return None;
        };
        let matches = |sequence: &&UiSequenceSummary| sequence.schema == *schema && sequence.name == *name;
        let owner = summary.sequences.iter().find(matches)?.owned_by.clone()?;
        Some(format!("Used by {owner}."))
    }

    /// Whether an open tab on `(schema, relation)` shows something this plan changes.
    pub(super) fn affects(&self, schema: &str, relation: &str) -> bool {
        self.targets.iter().any(|target| match target {
            SidebarMenuTarget::Schema { name } => name == schema,
            SidebarMenuTarget::Table { schema: s, name } | SidebarMenuTarget::View { schema: s, name, .. } => {
                s == schema && name == relation
            }
            SidebarMenuTarget::Column { schema: s, table, .. } => s == schema && table == relation,
            _ => false,
        })
    }

    /// Whether the relations themselves are gone after `action`, so their tabs must close.
    pub(super) fn removes_relations(&self, action: DestroyAction) -> bool {
        action == DestroyAction::Drop && !matches!(self.targets.as_slice(), [SidebarMenuTarget::Column { .. }])
    }
}

#[cfg(test)]
#[path = "tests/sidebar_destroy_model_tests.rs"]
mod tests;
