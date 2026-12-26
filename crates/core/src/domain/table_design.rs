//! Changes a user can stage on the Table Properties screen.

use super::connection::DriverType;
use super::table_properties::{
    ColumnSpec, ConstraintSpec, ForeignKeySpec, GrantSpec, IndexSpec, PolicySpec, RowSecurity, TriggerSpec,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectChange<T> {
    Create(T),
    Alter { from: T, to: T },
    Drop(T),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableChange {
    Column(ObjectChange<ColumnSpec>),
    Constraint(ObjectChange<ConstraintSpec>),
    ForeignKey(ObjectChange<ForeignKeySpec>),
    Index(ObjectChange<IndexSpec>),
    Trigger(ObjectChange<TriggerSpec>),
    Policy(ObjectChange<PolicySpec>),
    Grant(ObjectChange<GrantSpec>),
    RowSecurity { from: RowSecurity, to: RowSecurity },
}

/// How a change runs, as opposed to what it defines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeOptions {
    /// Drops the objects that depend on the dropped one too.
    pub cascade: bool,
    /// Builds and drops indexes without blocking writes, outside the transaction.
    pub concurrently: bool,
    /// Expression that converts existing values when a column changes its type.
    pub using: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedChange {
    pub change: TableChange,
    pub options: ChangeOptions,
}

/// The table the changes apply to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignTarget {
    pub driver: DriverType,
    pub schema: String,
    pub table: String,
    pub columns: Vec<String>,
}

/// The SQL for one or more staged changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesignPlan {
    /// Statements that run in one transaction, before the standalone ones.
    pub transactional: Vec<String>,
    /// Statements the server refuses inside a transaction. They run one by one.
    pub standalone: Vec<String>,
    /// Whether an object is removed.
    pub destructive: bool,
    /// Consequences to know before applying.
    pub notes: Vec<String>,
}

impl DesignPlan {
    pub fn is_empty(&self) -> bool {
        self.transactional.is_empty() && self.standalone.is_empty()
    }

    /// The statements as one script, in the order they run.
    pub fn script(&self) -> String {
        self.transactional
            .iter()
            .chain(&self.standalone)
            .map(|statement| format!("{statement};"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Why applying a plan stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignFailure {
    pub message: String,
    /// Statements that were committed before the failure.
    pub applied: usize,
}

impl DesignFailure {
    pub fn nothing_applied(message: &str) -> Self {
        Self {
            message: message.to_owned(),
            applied: 0,
        }
    }
}

/// The parts of the screen, in display order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TableSection {
    #[default]
    Columns,
    Constraints,
    ForeignKeys,
    Indexes,
    Triggers,
    Statistics,
    Permissions,
}

impl TableSection {
    pub const ALL: [Self; 7] = [
        Self::Columns,
        Self::Constraints,
        Self::ForeignKeys,
        Self::Indexes,
        Self::Triggers,
        Self::Statistics,
        Self::Permissions,
    ];

    /// Why `driver` cannot change this part of a table from here, or `None` when it can.
    pub fn edit_blocker(self, driver: DriverType) -> Option<&'static str> {
        match (driver, self) {
            (DriverType::Postgres, _) => None,
            (DriverType::SQLite, Self::Constraints | Self::ForeignKeys) => {
                Some("SQLite can only change constraints by rebuilding the table, which is not supported here.")
            }
            (DriverType::SQLite, Self::Permissions) => {
                Some("SQLite has no roles or privileges. Access is controlled by the file permissions.")
            }
            (DriverType::SQLite, _) => None,
            (_, Self::Permissions) => Some("Table privileges can be read and changed on PostgreSQL only."),
            _ => Some("Table structure can be changed on PostgreSQL and SQLite only."),
        }
    }
}
