//! Rows of the lists that only report: inbound references and planner statistics.

use db_pro_core::domain::table_properties::{ColumnStatistics, TableProperties};

use super::super::format::{estimate, percent};
use super::super::forms::{display_name, display_names};
use super::super::model::{ObjectKey, ObjectList};
use super::{Cell, ListRow, Tone};

/// A share of nulls that is worth a second look.
const MANY_NULLS: f64 = 0.5;

pub(super) fn inbound_rows(table: &TableProperties) -> Vec<ListRow> {
    table
        .inbound
        .iter()
        .map(|reference| ListRow {
            key: ObjectKey::existing(ObjectList::Inbound, inbound_id(reference)),
            cells: vec![
                Cell::text(
                    format!("{}.{}", display_name(&reference.schema), display_name(&reference.table)),
                    Tone::Info,
                ),
                Cell::text(display_names(&reference.columns), Tone::Primary),
                Cell::text(display_names(&reference.ref_columns), Tone::Normal),
                Cell::tag(
                    &reference.on_delete,
                    match reference.on_delete.as_str() {
                        "CASCADE" => Tone::Danger,
                        "NO ACTION" | "RESTRICT" => Tone::Warning,
                        _ => Tone::Muted,
                    },
                ),
                Cell::text(&reference.name, Tone::Muted),
            ],
            staged: None,
            groups: vec!["Referenced by".to_owned()],
        })
        .collect()
}

/// Constraint names are only unique per table.
pub(in super::super) fn inbound_id(reference: &db_pro_core::domain::table_properties::InboundReference) -> String {
    format!("{}.{}.{}", reference.schema, reference.table, reference.name)
}

pub(super) fn statistics_rows(table: &TableProperties) -> Vec<ListRow> {
    table
        .statistics
        .iter()
        .map(|statistics| ListRow {
            key: ObjectKey::existing(ObjectList::Statistics, &statistics.column),
            cells: statistics_cells(statistics),
            staged: None,
            groups: Vec::new(),
        })
        .collect()
}

fn statistics_cells(statistics: &ColumnStatistics) -> Vec<Cell> {
    let null_tone = match statistics.null_fraction {
        Some(fraction) if fraction > MANY_NULLS => Tone::Warning,
        Some(fraction) if fraction > 0. => Tone::Normal,
        _ => Tone::Success,
    };
    vec![
        Cell::text(&statistics.column, Tone::Normal),
        Cell::or_dash(statistics.null_fraction.map(percent).as_deref(), null_tone),
        Cell::or_dash(statistics.distinct.map(estimate).as_deref(), Tone::Primary),
        Cell::or_dash(
            statistics.average_width.map(|width| format!("{width} B")).as_deref(),
            Tone::Normal,
        ),
        distribution(statistics),
    ]
}

fn distribution(statistics: &ColumnStatistics) -> Cell {
    let top: Vec<_> = statistics
        .common_values
        .iter()
        .take(3)
        .map(|common| format!("{} ({})", common.value, percent(common.fraction)))
        .collect();
    let mut parts = Vec::new();
    if !top.is_empty() {
        parts.push(top.join(", "));
    }
    if statistics.histogram_buckets > 0 {
        parts.push(format!("histogram, {} buckets", statistics.histogram_buckets));
    }
    Cell::or_dash(Some(&parts.join(" + ")), Tone::Primary)
}
