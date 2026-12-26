use std::collections::{BTreeMap, BTreeSet};

use db_pro_core::application::MigrationPlanner;
use db_pro_core::domain::migration::MigrationPlan;
use db_pro_core::domain::schema::{Column, IntrospectResult, Table};
use db_pro_protocol::{UiSchemaForeignKey, UiSchemaIndex, UiSchemaSummary, UiTriggerSummary};

use super::qualified;

pub(super) struct SchemaSnapshot {
    pub(super) captured_at: String,
    pub(super) schema: UiSchemaSummary,
}

/// Which object categories beyond tables/columns are included in a comparison.
/// Tables and columns are always compared — they drive the migration plan.
/// An excluded category is reported as [`DiffState::Unknown`] rather than
/// silently dropped, so "no differences" never implies more coverage than was
/// actually checked (see `docs/design/schema-compare/schema-compare-baseline.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CompareScope {
    pub(super) constraints_fks: bool,
    pub(super) views: bool,
    pub(super) indexes: bool,
    pub(super) triggers_functions: bool,
}

impl Default for CompareScope {
    fn default() -> Self {
        Self {
            constraints_fks: true,
            views: true,
            indexes: true,
            triggers_functions: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ObjectCategory {
    TablesColumns,
    ConstraintsFks,
    Views,
    Indexes,
    TriggersFunctions,
}

impl ObjectCategory {
    pub(super) const ALL: [ObjectCategory; 5] = [
        ObjectCategory::TablesColumns,
        ObjectCategory::ConstraintsFks,
        ObjectCategory::Views,
        ObjectCategory::Indexes,
        ObjectCategory::TriggersFunctions,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            ObjectCategory::TablesColumns => "Tables & Columns",
            ObjectCategory::ConstraintsFks => "Constraints & FKs",
            ObjectCategory::Views => "Views",
            ObjectCategory::Indexes => "Indexes",
            ObjectCategory::TriggersFunctions => "Triggers & Functions",
        }
    }

    fn included(self, scope: CompareScope) -> bool {
        match self {
            ObjectCategory::TablesColumns => true,
            ObjectCategory::ConstraintsFks => scope.constraints_fks,
            ObjectCategory::Views => scope.views,
            ObjectCategory::Indexes => scope.indexes,
            ObjectCategory::TriggersFunctions => scope.triggers_functions,
        }
    }
}

/// `OnlyBaseline`/`OnlyCandidate` name which snapshot an object exists in
/// instead of "added"/"removed", because the plain word depends on which side
/// you read as the direction of travel — a real source of confusion flagged
/// against the previous UI (baseline §5, "ambiguous migration target").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum DiffState {
    Changed,
    OnlyBaseline,
    OnlyCandidate,
    Matched,
    Unknown,
}

impl DiffState {
    pub(super) const ALL: [DiffState; 5] = [
        DiffState::Changed,
        DiffState::OnlyBaseline,
        DiffState::OnlyCandidate,
        DiffState::Matched,
        DiffState::Unknown,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            DiffState::Changed => "Changed",
            DiffState::OnlyBaseline => "Only Baseline",
            DiffState::OnlyCandidate => "Only Candidate",
            DiffState::Matched => "Matched",
            DiffState::Unknown => "Unknown",
        }
    }
}

pub(super) struct AttributeRow {
    pub(super) attribute: &'static str,
    pub(super) baseline: String,
    pub(super) candidate: String,
    pub(super) changed: bool,
}

pub(super) struct ObjectDiff {
    pub(super) object: String,
    pub(super) kind: String,
    pub(super) category: ObjectCategory,
    pub(super) state: DiffState,
    pub(super) baseline: String,
    pub(super) candidate: String,
    pub(super) attributes: Vec<AttributeRow>,
}

pub(super) struct SchemaComparison {
    current: IntrospectResult,
    pub(super) scope: CompareScope,
    pub(super) objects: Vec<ObjectDiff>,
    pub(super) migration_blocker: Option<String>,
}

impl SchemaComparison {
    pub(super) fn count(&self, state: DiffState) -> usize {
        self.objects.iter().filter(|object| object.state == state).count()
    }

    pub(super) fn category_count(&self, category: ObjectCategory, side: CategorySide) -> usize {
        self.objects
            .iter()
            .filter(|object| object.category == category)
            .filter(|object| match side {
                CategorySide::Baseline => !matches!(object.state, DiffState::OnlyCandidate),
                CategorySide::Candidate => !matches!(object.state, DiffState::OnlyBaseline),
            })
            .filter(|object| object.state != DiffState::Unknown)
            .count()
    }
}

#[derive(Clone, Copy)]
pub(super) enum CategorySide {
    Baseline,
    Candidate,
}

impl SchemaSnapshot {
    pub(super) fn new(schema: &UiSchemaSummary) -> Self {
        Self {
            captured_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string(),
            schema: schema.clone(),
        }
    }

    pub(super) fn compare(&self, current: &UiSchemaSummary, scope: CompareScope) -> SchemaComparison {
        let baseline_objects = table_view_routine_identities(&self.schema);
        let current_objects = table_view_routine_identities(current);
        let mut objects = table_column_objects(&self.schema, current);
        objects.extend(view_objects(
            &self.schema,
            current,
            ObjectCategory::Views.included(scope),
        ));
        objects.extend(index_objects(
            &self.schema,
            current,
            ObjectCategory::Indexes.included(scope),
        ));
        objects.extend(fk_objects(
            &self.schema,
            current,
            ObjectCategory::ConstraintsFks.included(scope),
        ));
        objects.extend(trigger_function_objects(
            &self.schema,
            current,
            ObjectCategory::TriggersFunctions.included(scope),
        ));
        SchemaComparison {
            current: to_introspection(current),
            scope,
            objects,
            migration_blocker: baseline_objects
                .symmetric_difference(&current_objects)
                .find_map(ambiguous_migration_target),
        }
    }

    pub(super) fn migration_to(&self, comparison: &SchemaComparison, driver: &str) -> MigrationPlan {
        MigrationPlanner::plan_from_introspection(&to_introspection(&self.schema), &comparison.current, driver)
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Identity<'a> {
    Table(&'a str, &'a str),
    View(&'a str, &'a str),
    Routine(&'a str, &'a str, &'a str, &'a str),
}

fn table_view_routine_identities(schema: &UiSchemaSummary) -> BTreeSet<Identity<'_>> {
    let tables = schema.table_details.iter().map(|t| Identity::Table(&t.schema, &t.name));
    let views = schema.views.iter().map(|v| Identity::View(&v.schema, &v.name));
    let routines = schema
        .functions
        .iter()
        .map(|r| Identity::Routine(&r.schema, &r.name, &r.routine_type, &r.identity_arguments));
    tables.chain(views).chain(routines).collect()
}

fn identity_label(object: &Identity<'_>) -> String {
    match object {
        Identity::Table(schema, name) => format!("Table {}", qualified(schema, name)),
        Identity::View(schema, name) => format!("View {}", qualified(schema, name)),
        Identity::Routine(schema, name, kind, arguments) => {
            format!("{kind} {}({arguments})", qualified(schema, name))
        }
    }
}

fn ambiguous_migration_target(object: &Identity<'_>) -> Option<String> {
    let Identity::Table(schema, table) = object else {
        return None;
    };
    // CREATE/DROP targets go through the planner's first-dot split and edge trimming.
    let loses_edges = |name: &str| name.trim() != name || name.starts_with('"') || name.ends_with('"');
    (schema.contains('.') || loses_edges(schema) || loses_edges(table)).then(|| {
        format!(
            "The migration planner cannot preserve the exact identifier for {}.",
            identity_label(object)
        )
    })
}

fn row(attribute: &'static str, baseline: impl Into<String>, candidate: impl Into<String>) -> AttributeRow {
    let baseline = baseline.into();
    let candidate = candidate.into();
    let changed = baseline != candidate;
    AttributeRow {
        attribute,
        baseline,
        candidate,
        changed,
    }
}

fn state_from_rows(rows: &[AttributeRow]) -> DiffState {
    if rows.iter().any(|row| row.changed) {
        DiffState::Changed
    } else {
        DiffState::Matched
    }
}

fn table_column_objects(baseline: &UiSchemaSummary, current: &UiSchemaSummary) -> Vec<ObjectDiff> {
    let baseline_tables = baseline
        .table_details
        .iter()
        .map(|t| ((t.schema.as_str(), t.name.as_str()), t))
        .collect::<BTreeMap<_, _>>();
    let current_tables = current
        .table_details
        .iter()
        .map(|t| ((t.schema.as_str(), t.name.as_str()), t))
        .collect::<BTreeMap<_, _>>();
    let mut objects = Vec::new();
    for (&(schema, name), table) in &baseline_tables {
        let Some(other) = current_tables.get(&(schema, name)) else {
            objects.push(ObjectDiff {
                object: qualified(schema, name),
                kind: "Table".to_owned(),
                category: ObjectCategory::TablesColumns,
                state: DiffState::OnlyBaseline,
                baseline: format!("{} columns", table.columns.len()),
                candidate: "—".to_owned(),
                attributes: Vec::new(),
            });
            continue;
        };
        objects.extend(column_objects(schema, name, table, other));
    }
    for (&(schema, name), table) in &current_tables {
        if !baseline_tables.contains_key(&(schema, name)) {
            objects.push(ObjectDiff {
                object: qualified(schema, name),
                kind: "Table".to_owned(),
                category: ObjectCategory::TablesColumns,
                state: DiffState::OnlyCandidate,
                baseline: "—".to_owned(),
                candidate: format!("{} columns", table.columns.len()),
                attributes: Vec::new(),
            });
        }
    }
    objects
}

fn column_objects(
    schema: &str,
    table: &str,
    baseline: &db_pro_protocol::UiTableSummary,
    current: &db_pro_protocol::UiTableSummary,
) -> Vec<ObjectDiff> {
    let baseline_columns = baseline
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c))
        .collect::<BTreeMap<_, _>>();
    let current_columns = current
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c))
        .collect::<BTreeMap<_, _>>();
    let mut objects = Vec::new();
    for (&name, column) in &baseline_columns {
        let object = format!("{}.{name}", qualified(schema, table));
        let Some(other) = current_columns.get(name) else {
            objects.push(ObjectDiff {
                object,
                kind: "Column".to_owned(),
                category: ObjectCategory::TablesColumns,
                state: DiffState::OnlyBaseline,
                baseline: column_summary(column.data_type.as_str(), column.nullable, column.is_primary_key),
                candidate: "—".to_owned(),
                attributes: Vec::new(),
            });
            continue;
        };
        let rows = vec![
            row("Data type", column.data_type.clone(), other.data_type.clone()),
            row("Nullable", column.nullable.to_string(), other.nullable.to_string()),
            row(
                "Primary key",
                column.is_primary_key.to_string(),
                other.is_primary_key.to_string(),
            ),
        ];
        objects.push(ObjectDiff {
            object,
            kind: "Column".to_owned(),
            category: ObjectCategory::TablesColumns,
            state: state_from_rows(&rows),
            baseline: column_summary(column.data_type.as_str(), column.nullable, column.is_primary_key),
            candidate: column_summary(other.data_type.as_str(), other.nullable, other.is_primary_key),
            attributes: rows,
        });
    }
    for (&name, column) in &current_columns {
        if !baseline_columns.contains_key(name) {
            objects.push(ObjectDiff {
                object: format!("{}.{name}", qualified(schema, table)),
                kind: "Column".to_owned(),
                category: ObjectCategory::TablesColumns,
                state: DiffState::OnlyCandidate,
                baseline: "—".to_owned(),
                candidate: column_summary(column.data_type.as_str(), column.nullable, column.is_primary_key),
                attributes: Vec::new(),
            });
        }
    }
    objects
}

fn column_summary(data_type: &str, nullable: bool, primary_key: bool) -> String {
    let null = if nullable { "NULL" } else { "NOT NULL" };
    if primary_key {
        format!("{data_type} · {null} · PK")
    } else {
        format!("{data_type} · {null}")
    }
}

fn view_objects(baseline: &UiSchemaSummary, current: &UiSchemaSummary, included: bool) -> Vec<ObjectDiff> {
    let baseline_views = baseline
        .views
        .iter()
        .map(|v| ((v.schema.as_str(), v.name.as_str()), v))
        .collect::<BTreeMap<_, _>>();
    let current_views = current
        .views
        .iter()
        .map(|v| ((v.schema.as_str(), v.name.as_str()), v))
        .collect::<BTreeMap<_, _>>();
    let keys = baseline_views
        .keys()
        .chain(current_views.keys())
        .collect::<BTreeSet<_>>();
    keys.into_iter()
        .map(|&(schema, name)| {
            let object = qualified(schema, name);
            let found = (
                baseline_views.get(&(schema, name)).copied(),
                current_views.get(&(schema, name)).copied(),
            );
            build_object_diff(
                object,
                "View",
                ObjectCategory::Views,
                included,
                found,
                |b, c| {
                    vec![
                        row("Kind", format!("{:?}", b.kind), format!("{:?}", c.kind)),
                        row("Definition", b.definition.clone(), c.definition.clone()),
                    ]
                },
                |v| format!("{:?}", v.kind),
            )
        })
        .collect()
}

fn index_objects(baseline: &UiSchemaSummary, current: &UiSchemaSummary, included: bool) -> Vec<ObjectDiff> {
    let key = |index: &UiSchemaIndex| (index.schema.clone(), index.table_name.clone(), index.name.clone());
    let baseline_indexes = baseline.indexes.iter().map(|i| (key(i), i)).collect::<BTreeMap<_, _>>();
    let current_indexes = current.indexes.iter().map(|i| (key(i), i)).collect::<BTreeMap<_, _>>();
    let keys = baseline_indexes
        .keys()
        .chain(current_indexes.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    keys.into_iter()
        .map(|k| {
            let object = format!("{}.{} (index)", qualified(&k.0, &k.1), k.2);
            let found = (baseline_indexes.get(&k).copied(), current_indexes.get(&k).copied());
            build_object_diff(
                object,
                "Index",
                ObjectCategory::Indexes,
                included,
                found,
                |b, c| {
                    vec![
                        row("Columns", b.columns.join(", "), c.columns.join(", ")),
                        row("Unique", b.unique.to_string(), c.unique.to_string()),
                        row("Definition", b.definition.clone(), c.definition.clone()),
                    ]
                },
                index_summary,
            )
        })
        .collect()
}

fn index_summary(index: &UiSchemaIndex) -> String {
    format!(
        "{} ({})",
        index.columns.join(", "),
        if index.unique { "unique" } else { "non-unique" }
    )
}

fn fk_objects(baseline: &UiSchemaSummary, current: &UiSchemaSummary, included: bool) -> Vec<ObjectDiff> {
    let baseline_fks = foreign_keys_by_identity(baseline);
    let current_fks = foreign_keys_by_identity(current);
    let keys = baseline_fks
        .keys()
        .chain(current_fks.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    keys.into_iter()
        .map(|k| {
            let object = format!("{}.{}", qualified(&k.0, &k.1), k.2);
            let found = (baseline_fks.get(&k).copied(), current_fks.get(&k).copied());
            build_object_diff(
                object,
                "Foreign key",
                ObjectCategory::ConstraintsFks,
                included,
                found,
                |b, c| {
                    vec![
                        row("Columns", b.from_columns.join(", "), c.from_columns.join(", ")),
                        row("References", fk_target(b), fk_target(c)),
                        row("On update", b.on_update.clone(), c.on_update.clone()),
                        row("On delete", b.on_delete.clone(), c.on_delete.clone()),
                    ]
                },
                fk_target,
            )
        })
        .collect()
}

type ForeignKeyIdentity = (String, String, String);

fn foreign_keys_by_identity(schema: &UiSchemaSummary) -> BTreeMap<ForeignKeyIdentity, &UiSchemaForeignKey> {
    schema
        .table_details
        .iter()
        .flat_map(|t| {
            t.foreign_keys
                .iter()
                .map(move |fk| ((t.schema.clone(), t.name.clone(), fk.name.clone()), fk))
        })
        .collect()
}

fn fk_target(fk: &UiSchemaForeignKey) -> String {
    format!(
        "{} ({})",
        qualified(&fk.to_schema, &fk.to_table),
        fk.to_columns.join(", ")
    )
}

fn trigger_function_objects(baseline: &UiSchemaSummary, current: &UiSchemaSummary, included: bool) -> Vec<ObjectDiff> {
    let mut objects = trigger_objects(baseline, current, included);
    objects.extend(function_objects(baseline, current, included));
    objects
}

fn trigger_objects(baseline: &UiSchemaSummary, current: &UiSchemaSummary, included: bool) -> Vec<ObjectDiff> {
    let key = |t: &UiTriggerSummary| (t.schema.clone(), t.table_name.clone(), t.name.clone());
    let baseline_triggers = baseline
        .triggers
        .iter()
        .map(|t| (key(t), t))
        .collect::<BTreeMap<_, _>>();
    let current_triggers = current.triggers.iter().map(|t| (key(t), t)).collect::<BTreeMap<_, _>>();
    let keys = baseline_triggers
        .keys()
        .chain(current_triggers.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    keys.into_iter()
        .map(|k| {
            let object = format!("{}.{}", qualified(&k.0, &k.1), k.2);
            let found = (baseline_triggers.get(&k).copied(), current_triggers.get(&k).copied());
            build_object_diff(
                object,
                "Trigger",
                ObjectCategory::TriggersFunctions,
                included,
                found,
                |b, c| {
                    vec![
                        row("Timing", b.timing.clone(), c.timing.clone()),
                        row("Event", b.event.clone(), c.event.clone()),
                        row("Enabled", b.enabled.to_string(), c.enabled.to_string()),
                        row("Definition", b.definition.clone(), c.definition.clone()),
                    ]
                },
                trigger_summary,
            )
        })
        .collect()
}

fn trigger_summary(trigger: &UiTriggerSummary) -> String {
    format!("{} {}", trigger.timing, trigger.event)
}

type FunctionIdentity = (String, String, String, String);

fn function_objects(baseline: &UiSchemaSummary, current: &UiSchemaSummary, included: bool) -> Vec<ObjectDiff> {
    let key = |f: &db_pro_protocol::UiFunctionSummary| -> FunctionIdentity {
        (
            f.schema.clone(),
            f.name.clone(),
            f.routine_type.clone(),
            f.identity_arguments.clone(),
        )
    };
    let baseline_fns = baseline
        .functions
        .iter()
        .map(|f| (key(f), f))
        .collect::<BTreeMap<_, _>>();
    let current_fns = current
        .functions
        .iter()
        .map(|f| (key(f), f))
        .collect::<BTreeMap<_, _>>();
    let keys = baseline_fns
        .keys()
        .chain(current_fns.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    keys.into_iter()
        .map(|k| {
            let object = format!("{}({})", qualified(&k.0, &k.1), k.3);
            let found = (baseline_fns.get(&k).copied(), current_fns.get(&k).copied());
            if !included {
                return unknown_object(
                    object,
                    k.2.clone(),
                    ObjectCategory::TriggersFunctions,
                    found.0.is_some(),
                    found.1.is_some(),
                );
            }
            build_object_diff(
                object,
                k.2.clone(),
                ObjectCategory::TriggersFunctions,
                true,
                found,
                function_attribute_rows,
                |f| f.data_type.clone(),
            )
        })
        .collect()
}

fn function_attribute_rows(
    baseline: &db_pro_protocol::UiFunctionSummary,
    current: &db_pro_protocol::UiFunctionSummary,
) -> Vec<AttributeRow> {
    vec![
        row("Return type", baseline.data_type.clone(), current.data_type.clone()),
        row("Volatility", baseline.volatility.clone(), current.volatility.clone()),
        row(
            "Security definer",
            baseline.security_definer.to_string(),
            current.security_definer.to_string(),
        ),
        row("Definition", baseline.definition.clone(), current.definition.clone()),
    ]
}

/// Shared shape for every category: both sides present (diffed by `attributes`),
/// only one side present, or (when `included` is false) `Unknown` regardless of
/// presence — scope exclusion must never be read as a match or an absence.
fn build_object_diff<T>(
    object: String,
    kind: impl Into<String>,
    category: ObjectCategory,
    included: bool,
    found: (Option<&T>, Option<&T>),
    attributes: impl FnOnce(&T, &T) -> Vec<AttributeRow>,
    summary: impl Fn(&T) -> String,
) -> ObjectDiff {
    let kind = kind.into();
    if !included {
        return unknown_object(object, kind, category, found.0.is_some(), found.1.is_some());
    }
    match found {
        (Some(b), Some(c)) => {
            let rows = attributes(b, c);
            ObjectDiff {
                object,
                kind,
                category,
                state: state_from_rows(&rows),
                baseline: summary(b),
                candidate: summary(c),
                attributes: rows,
            }
        }
        (Some(b), None) => ObjectDiff {
            object,
            kind,
            category,
            state: DiffState::OnlyBaseline,
            baseline: summary(b),
            candidate: "—".to_owned(),
            attributes: Vec::new(),
        },
        (None, Some(c)) => ObjectDiff {
            object,
            kind,
            category,
            state: DiffState::OnlyCandidate,
            baseline: "—".to_owned(),
            candidate: summary(c),
            attributes: Vec::new(),
        },
        (None, None) => unreachable!("key came from one of the two maps"),
    }
}

fn unknown_object(
    object: String,
    kind: impl Into<String>,
    category: ObjectCategory,
    in_baseline: bool,
    in_candidate: bool,
) -> ObjectDiff {
    ObjectDiff {
        object,
        kind: kind.into(),
        category,
        state: DiffState::Unknown,
        baseline: if in_baseline { "Not compared" } else { "—" }.to_owned(),
        candidate: if in_candidate { "Not compared" } else { "—" }.to_owned(),
        attributes: Vec::new(),
    }
}

fn to_introspection(summary: &UiSchemaSummary) -> IntrospectResult {
    let mut result = IntrospectResult::empty();
    for table in &summary.table_details {
        result.tables.push(Table {
            name: table.name.clone(),
            schema: table.schema.clone(),
            row_count: table.row_count,
        });
        result.columns.extend(table.columns.iter().map(|column| Column {
            name: column.name.clone(),
            data_type: column.data_type.clone(),
            nullable: column.nullable,
            is_primary_key: column.is_primary_key,
            table_name: table.name.clone(),
            schema: table.schema.clone(),
            ..Default::default()
        }));
    }
    result
}

#[cfg(test)]
#[path = "tests/snapshot_tests.rs"]
mod tests;
