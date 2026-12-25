//! Rows of the lists that define the table: columns, constraints, keys, indexes and triggers.

use db_pro_core::domain::table_properties::{
    ColumnSpec, ConstraintKind, ConstraintSpec, ForeignKeySpec, IndexSpec, TableProperties, TriggerMode, TriggerSpec,
};

use super::super::format::{bytes, count};
use super::super::forms::{display_name, display_names};
use super::super::model::{ObjectKey, ObjectList};
use super::{Cell, ListRow, Tone};

pub(super) fn column_rows(table: &TableProperties) -> Vec<ListRow> {
    let row = |column: &ColumnSpec| ListRow {
        key: ObjectKey::existing(ObjectList::Columns, &column.name),
        cells: column_cells(table, column),
        staged: None,
        groups: Vec::new(),
    };
    table.columns.iter().map(row).collect()
}

pub(super) fn column_cells(table: &TableProperties, column: &ColumnSpec) -> Vec<Cell> {
    let nullability = if column.nullable {
        Cell::tag("NULLABLE", Tone::Muted)
    } else {
        Cell::tag("NOT NULL", Tone::Success)
    };
    let default = match (&column.identity, &column.default) {
        (Some(identity), _) => Cell::text(format!("IDENTITY {identity}"), Tone::Special),
        (None, Some(expression)) if column.generated => Cell::text(format!("= {expression}"), Tone::Special),
        (None, default) => Cell::or_dash(default.as_deref(), Tone::Primary),
    };
    vec![
        Cell::text(&column.name, Tone::Normal),
        Cell::text(&column.data_type, Tone::Info),
        nullability,
        default,
        column_role(table, &column.name),
        Cell::or_dash(column.comment.as_deref(), Tone::Muted),
    ]
}

/// The most telling thing the column takes part in.
fn column_role(table: &TableProperties, column: &str) -> Cell {
    let uses = |columns: &[String]| columns.iter().any(|name| name == column);
    let key_of = |kind| {
        table
            .constraints
            .iter()
            .find(|constraint| constraint.spec.kind == kind && uses(&constraint.spec.columns))
    };
    if key_of(ConstraintKind::PrimaryKey).is_some() {
        return Cell::tag("PRIMARY KEY", Tone::Warning);
    }
    if let Some(key) = table.foreign_keys.iter().find(|key| uses(&key.spec.columns)) {
        return Cell::tag(format!("FK → {}", key.spec.ref_table), Tone::Primary);
    }
    if let Some(key) = key_of(ConstraintKind::Unique) {
        // One column of a wider key is not unique by itself.
        return match key.spec.columns.len() {
            0 | 1 => Cell::tag("UNIQUE", Tone::Info),
            width => Cell::tag(format!("UNIQUE · {width} cols"), Tone::Info),
        };
    }
    Cell::text("—", Tone::Muted)
}

pub(super) fn constraint_rows(table: &TableProperties) -> Vec<ListRow> {
    table
        .constraints
        .iter()
        .map(|constraint| ListRow {
            key: ObjectKey::existing(ObjectList::Constraints, &constraint.spec.name),
            cells: constraint_cells(&constraint.spec),
            staged: None,
            groups: vec![constraint.spec.kind.sql().to_owned()],
        })
        .collect()
}

pub(super) fn constraint_cells(spec: &ConstraintSpec) -> Vec<Cell> {
    let tone = match spec.kind {
        ConstraintKind::PrimaryKey => Tone::Warning,
        ConstraintKind::Unique => Tone::Info,
        ConstraintKind::Check | ConstraintKind::Exclude => Tone::Special,
    };
    let definition = if spec.kind.uses_columns() {
        display_names(&spec.columns)
    } else {
        spec.expression.clone()
    };
    vec![
        Cell::text(&spec.name, Tone::Normal),
        Cell::tag(spec.kind.sql(), tone),
        Cell::text(definition, Tone::Primary),
        validation(spec.validated),
        deferral(spec.deferrable, spec.initially_deferred),
    ]
}

fn validation(validated: bool) -> Cell {
    if validated {
        Cell::tag("VALIDATED", Tone::Success)
    } else {
        Cell::tag("NOT VALID", Tone::Warning)
    }
}

fn deferral(deferrable: bool, initially_deferred: bool) -> Cell {
    match (deferrable, initially_deferred) {
        (true, true) => Cell::text("At commit", Tone::Normal),
        (true, false) => Cell::text("Deferrable", Tone::Normal),
        (false, _) => Cell::text("Immediate", Tone::Muted),
    }
}

pub(super) fn foreign_key_rows(table: &TableProperties) -> Vec<ListRow> {
    table
        .foreign_keys
        .iter()
        .map(|key| ListRow {
            key: ObjectKey::existing(ObjectList::ForeignKeys, &key.spec.name),
            cells: foreign_key_cells(&key.spec, key.indexed),
            staged: None,
            groups: vec!["Outbound".to_owned()],
        })
        .collect()
}

pub(super) fn foreign_key_cells(spec: &ForeignKeySpec, indexed: bool) -> Vec<Cell> {
    let status = if !spec.validated {
        validation(false)
    } else if indexed {
        Cell::tag("INDEXED", Tone::Success)
    } else {
        Cell::tag("NOT INDEXED", Tone::Warning)
    };
    let mut target = format!("{}.{}", display_name(&spec.ref_schema), display_name(&spec.ref_table));
    // Without columns the key points at the primary key of the target.
    if !spec.ref_columns.is_empty() {
        target.push_str(&format!(" ({})", display_names(&spec.ref_columns)));
    }
    vec![
        Cell::text(&spec.name, Tone::Normal),
        Cell::text(display_names(&spec.columns), Tone::Primary),
        Cell::text(target, Tone::Info),
        Cell::text(format!("{} / {}", spec.on_update, spec.on_delete), Tone::Normal),
        status,
    ]
}

pub(super) fn index_rows(table: &TableProperties) -> Vec<ListRow> {
    table
        .indexes
        .iter()
        .map(|index| {
            let mut cells = index_cells(&index.spec);
            cells[4] = if index.valid {
                Cell::tag("VALID", Tone::Success)
            } else {
                Cell::tag("INVALID", Tone::Danger)
            };
            cells[5] = Cell::or_dash(index.bytes.map(bytes).as_deref(), Tone::Normal);
            // A key's index is needed even when no query ever scans it.
            let unused = index.scans == Some(0) && !index.spec.unique;
            let tone = if unused { Tone::Warning } else { Tone::Normal };
            cells[6] = Cell::or_dash(index.scans.map(count).as_deref(), tone);
            ListRow {
                key: ObjectKey::existing(ObjectList::Indexes, &index.spec.name),
                cells,
                staged: None,
                groups: vec![index.spec.method.clone()],
            }
        })
        .collect()
}

pub(super) fn index_cells(spec: &IndexSpec) -> Vec<Cell> {
    let keys = match &spec.predicate {
        Some(predicate) => format!("{} · WHERE {predicate}", spec.keys),
        None => spec.keys.clone(),
    };
    vec![
        Cell::text(&spec.name, Tone::Normal),
        Cell::text(&spec.method, Tone::Info),
        Cell::text(keys, Tone::Primary),
        if spec.unique {
            Cell::tag("UNIQUE", Tone::Warning)
        } else {
            Cell::text("No", Tone::Muted)
        },
        Cell::text("—", Tone::Muted),
        Cell::text("—", Tone::Muted),
        Cell::text("—", Tone::Muted),
    ]
}

pub(super) fn trigger_rows(table: &TableProperties) -> Vec<ListRow> {
    table
        .triggers
        .iter()
        .map(|trigger| ListRow {
            key: ObjectKey::existing(ObjectList::Triggers, &trigger.spec.name),
            cells: trigger_cells(&trigger.spec),
            staged: None,
            groups: vec![if trigger.spec.mode == TriggerMode::Disabled {
                "Disabled".to_owned()
            } else {
                "Enabled".to_owned()
            }],
        })
        .collect()
}

pub(super) fn trigger_cells(spec: &TriggerSpec) -> Vec<Cell> {
    let tone = match spec.mode {
        TriggerMode::Origin | TriggerMode::Always => Tone::Success,
        TriggerMode::Disabled => Tone::Muted,
        TriggerMode::Replica => Tone::Warning,
    };
    vec![
        Cell::text(&spec.name, Tone::Normal),
        Cell::tag(&spec.timing, Tone::Special),
        Cell::text(&spec.events, Tone::Primary),
        Cell::text(if spec.for_each_row { "ROW" } else { "STATEMENT" }, Tone::Normal),
        Cell::text(&spec.action, Tone::Info),
        Cell::tag(spec.mode.label(), tone),
    ]
}
