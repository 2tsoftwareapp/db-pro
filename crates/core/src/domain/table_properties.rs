//! Everything the Table Properties screen shows about one table.
//!
//! The `*Spec` types describe what a user can define, so a staged change is a pair of specs. The
//! `*Properties` types add what only the server knows, such as sizes and usage counters.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableProperties {
    pub schema: String,
    pub table: String,
    pub overview: TableOverview,
    pub columns: Vec<ColumnSpec>,
    /// Primary key, unique, check and exclusion constraints. Foreign keys are listed apart.
    pub constraints: Vec<ConstraintProperties>,
    pub foreign_keys: Vec<ForeignKeyProperties>,
    pub inbound: Vec<InboundReference>,
    pub indexes: Vec<IndexProperties>,
    pub triggers: Vec<TriggerProperties>,
    pub statistics: Vec<ColumnStatistics>,
    /// `None` when the engine has no per-table privileges.
    pub access: Option<TableAccess>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableOverview {
    pub owner: Option<String>,
    pub tablespace: Option<String>,
    pub comment: Option<String>,
    /// Planner estimate; `None` before the first ANALYZE.
    pub estimated_rows: Option<u64>,
    pub table_bytes: Option<u64>,
    pub index_bytes: Option<u64>,
    pub toast_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub live_rows: Option<u64>,
    pub dead_rows: Option<u64>,
    /// UTC, already formatted for display.
    pub last_vacuum: Option<String>,
    pub last_analyze: Option<String>,
    pub seconds_since_analyze: Option<u64>,
    pub changes_since_analyze: Option<u64>,
}

impl TableOverview {
    /// Whether the planner works from old numbers: never analyzed, or more rows changed since
    /// than the default autovacuum threshold (50 rows plus a tenth of the table).
    pub fn statistics_are_stale(&self) -> bool {
        if self.last_analyze.is_none() {
            // SQLite keeps row estimates but neither the time nor the changes since.
            return self.estimated_rows.is_none() || self.changes_since_analyze.is_some();
        }
        let threshold = 50 + self.estimated_rows.unwrap_or(0) / 10;
        self.changes_since_analyze.unwrap_or(0) > threshold
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnSpec {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    /// `ALWAYS` or `BY DEFAULT` for identity columns.
    pub identity: Option<String>,
    pub generated: bool,
    /// Only when it differs from the default collation of the type.
    pub collation: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintKind {
    PrimaryKey,
    Unique,
    #[default]
    Check,
    Exclude,
}

impl ConstraintKind {
    pub const ALL: [Self; 4] = [Self::Check, Self::Unique, Self::PrimaryKey, Self::Exclude];

    pub fn sql(self) -> &'static str {
        match self {
            Self::PrimaryKey => "PRIMARY KEY",
            Self::Unique => "UNIQUE",
            Self::Check => "CHECK",
            Self::Exclude => "EXCLUDE",
        }
    }

    /// Keys are defined by columns; the other kinds by an SQL expression.
    pub fn uses_columns(self) -> bool {
        matches!(self, Self::PrimaryKey | Self::Unique)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConstraintSpec {
    pub name: String,
    pub kind: ConstraintKind,
    pub columns: Vec<String>,
    /// Check expression, or `USING gist (…)` for an exclusion constraint.
    pub expression: String,
    /// `NULLS NOT DISTINCT`, written before the column list.
    pub modifier: String,
    /// Clauses after the definition that the form does not edit, such as `INCLUDE (…)`.
    pub options: String,
    pub deferrable: bool,
    pub initially_deferred: bool,
    pub validated: bool,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConstraintProperties {
    pub spec: ConstraintSpec,
    /// Access method of the index behind the constraint, if it has one.
    pub index_method: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForeignKeySpec {
    pub name: String,
    pub columns: Vec<String>,
    pub ref_schema: String,
    pub ref_table: String,
    /// Empty means the primary key of the target.
    pub ref_columns: Vec<String>,
    pub on_update: String,
    pub on_delete: String,
    /// `MATCH FULL`, or empty for the default.
    pub match_clause: String,
    pub deferrable: bool,
    pub initially_deferred: bool,
    pub validated: bool,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForeignKeyProperties {
    pub spec: ForeignKeySpec,
    /// Whether an index starts with the referencing columns.
    pub indexed: bool,
    /// Why the key cannot be edited without losing part of it.
    pub locked: Option<String>,
    /// Belongs to the partitioned parent, so it cannot be dropped here either.
    pub from_parent: bool,
}

/// A foreign key of another table that points at this one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InboundReference {
    pub name: String,
    pub schema: String,
    pub table: String,
    pub columns: Vec<String>,
    pub ref_columns: Vec<String>,
    pub on_delete: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexSpec {
    pub name: String,
    pub method: String,
    /// Key list as SQL, for example `customer_id, created_at DESC`.
    pub keys: String,
    pub unique: bool,
    pub predicate: Option<String>,
    /// Clauses between the key list and `WHERE` that the form does not edit.
    pub options: String,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexProperties {
    pub spec: IndexSpec,
    /// `CREATE INDEX` text from the server.
    pub definition: String,
    pub primary: bool,
    pub valid: bool,
    /// Constraint that owns the index; such an index is changed through its constraint.
    pub constraint: Option<String>,
    pub bytes: Option<u64>,
    pub scans: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    #[default]
    Origin,
    Disabled,
    Replica,
    Always,
}

impl TriggerMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Origin => "ENABLED",
            Self::Disabled => "DISABLED",
            Self::Replica => "REPLICA",
            Self::Always => "ALWAYS",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TriggerSpec {
    pub name: String,
    /// `BEFORE`, `AFTER` or `INSTEAD OF`.
    pub timing: String,
    /// `INSERT OR UPDATE OF status`.
    pub events: String,
    pub for_each_row: bool,
    pub condition: Option<String>,
    /// Function call on PostgreSQL, the statements between `BEGIN` and `END` on SQLite.
    pub action: String,
    /// `REFERENCING …`, which the form does not edit.
    pub options: String,
    pub mode: TriggerMode,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TriggerProperties {
    pub spec: TriggerSpec,
    /// `CREATE TRIGGER` text from the server.
    pub definition: String,
    /// Why the trigger cannot be edited without losing part of it.
    pub locked: Option<String>,
    /// Belongs to the partitioned parent, so it cannot be dropped here either.
    pub from_parent: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnStatistics {
    pub column: String,
    pub null_fraction: Option<f64>,
    /// Estimated number of distinct values.
    pub distinct: Option<f64>,
    pub average_width: Option<u32>,
    pub common_values: Vec<CommonValue>,
    /// Bounds the server keeps; only the first and last are carried.
    pub histogram_buckets: u32,
    pub histogram_first: Option<String>,
    pub histogram_last: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommonValue {
    pub value: String,
    pub fraction: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableAccess {
    pub security: RowSecurity,
    pub grants: Vec<GrantProperties>,
    pub policies: Vec<PolicySpec>,
    /// Role names a grant or policy can name.
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RowSecurity {
    pub enabled: bool,
    /// Applies the policies to the table owner too.
    pub forced: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantOrigin {
    Owner,
    #[default]
    Direct,
    Inherited,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrantSpec {
    /// Role name; [`PUBLIC_ROLE`] for everyone.
    pub role: String,
    pub privileges: Vec<String>,
    pub grantable: bool,
}

/// Name PostgreSQL gives to "every role". No real role can be called this.
pub const PUBLIC_ROLE: &str = "PUBLIC";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrantProperties {
    pub spec: GrantSpec,
    pub origin: GrantOrigin,
    /// Role the privileges come from when they are inherited.
    pub via: Option<String>,
    pub bypasses_rls: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicySpec {
    pub name: String,
    pub permissive: bool,
    /// `ALL`, `SELECT`, `INSERT`, `UPDATE` or `DELETE`.
    pub command: String,
    /// Empty means every role.
    pub roles: Vec<String>,
    pub using_expr: Option<String>,
    pub check_expr: Option<String>,
    pub comment: Option<String>,
}

#[cfg(test)]
#[path = "tests/table_properties_tests.rs"]
mod tests;
