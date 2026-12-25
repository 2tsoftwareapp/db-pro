//! The strip of facts above each section. A fact the engine does not report is left out.

use db_pro_core::domain::table_design::TableSection;
use db_pro_core::domain::table_properties::{
    ConstraintKind, GrantOrigin, TableOverview, TableProperties, TriggerMode, PUBLIC_ROLE,
};

use super::format::{age, bytes, count, percent, plural};
use super::forms::{display_name, display_names};
use super::rows::Tone;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Fact {
    pub(super) label: &'static str,
    pub(super) value: String,
    pub(super) tone: Tone,
}

fn fact(label: &'static str, value: impl Into<String>, tone: Tone) -> Fact {
    Fact {
        label,
        value: value.into(),
        tone,
    }
}

pub(super) fn facts(table: &TableProperties, section: TableSection) -> Vec<Fact> {
    let mut facts = vec![fact(
        "Table",
        format!("{}.{}", display_name(&table.schema), display_name(&table.table)),
        Tone::Normal,
    )];
    facts.extend(match section {
        TableSection::Columns => overview(&table.overview),
        TableSection::Constraints => constraints(table),
        TableSection::ForeignKeys => foreign_keys(table),
        TableSection::Indexes => indexes(table),
        TableSection::Triggers => triggers(table),
        TableSection::Statistics => statistics(&table.overview),
        TableSection::Permissions => permissions(table),
    });
    facts
}

fn overview(overview: &TableOverview) -> Vec<Fact> {
    let text = |label, value: &Option<String>, tone| value.as_ref().map(|value| fact(label, value, tone));
    let size = overview.table_bytes.zip(overview.index_bytes);
    [
        text("Owner", &overview.owner, Tone::Primary),
        text("Tablespace", &overview.tablespace, Tone::Normal),
        overview
            .estimated_rows
            .map(|rows| fact("Est. rows", format!("~{}", count(rows)), Tone::Normal)),
        size.map(|(data, index)| {
            fact(
                "Data / index size",
                format!("{} / {}", bytes(data), bytes(index)),
                Tone::Info,
            )
        }),
        text("Comment", &overview.comment, Tone::Normal),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn constraints(table: &TableProperties) -> Vec<Fact> {
    let of = |kind| {
        table
            .constraints
            .iter()
            .filter(move |constraint| constraint.spec.kind == kind)
    };
    let primary = of(ConstraintKind::PrimaryKey).next();
    let pending = table.constraints.iter().filter(|c| !c.spec.validated).count();
    vec![
        primary.map_or_else(
            || fact("Primary key", "None", Tone::Warning),
            |key| fact("Primary key", display_names(&key.spec.columns), Tone::Warning),
        ),
        fact(
            "Unique",
            plural(of(ConstraintKind::Unique).count(), "constraint", "constraints"),
            Tone::Info,
        ),
        fact(
            "Checks",
            plural(of(ConstraintKind::Check).count(), "rule", "rules"),
            Tone::Special,
        ),
        if pending == 0 {
            fact("Validation", "All validated", Tone::Success)
        } else {
            fact("Validation", format!("{pending} not validated"), Tone::Warning)
        },
    ]
}

fn foreign_keys(table: &TableProperties) -> Vec<Fact> {
    let unindexed = table.foreign_keys.iter().filter(|key| !key.indexed).count();
    let pending = table.foreign_keys.iter().filter(|key| !key.spec.validated).count();
    let mut rules: Vec<_> = table
        .foreign_keys
        .iter()
        .map(|key| key.spec.on_delete.as_str())
        .collect();
    rules.sort_unstable();
    rules.dedup();
    let mut facts = vec![
        fact(
            "Outbound",
            plural(table.foreign_keys.len(), "foreign key", "foreign keys"),
            Tone::Primary,
        ),
        fact(
            "Inbound",
            plural(table.inbound.len(), "reference", "references"),
            Tone::Info,
        ),
    ];
    if !table.foreign_keys.is_empty() {
        facts.push(if unindexed == 0 {
            fact("Index coverage", "All indexed", Tone::Success)
        } else {
            fact("Index coverage", format!("{unindexed} not indexed"), Tone::Warning)
        });
        facts.push(fact("On delete", rules.join(" / "), Tone::Normal));
        facts.push(if pending == 0 {
            fact("Validation", "All validated", Tone::Success)
        } else {
            fact("Validation", format!("{pending} not validated"), Tone::Warning)
        });
    }
    facts
}

fn indexes(table: &TableProperties) -> Vec<Fact> {
    let mut methods: Vec<_> = table.indexes.iter().map(|index| index.spec.method.as_str()).collect();
    methods.sort_unstable();
    methods.dedup();
    let invalid = table.indexes.iter().filter(|index| !index.valid).count();
    let unused = table
        .indexes
        .iter()
        .filter(|index| index.scans == Some(0) && !index.spec.unique)
        .count();
    let mut facts = vec![fact("Indexes", count(table.indexes.len() as u64), Tone::Primary)];
    if let Some(size) = table.overview.index_bytes {
        facts.push(fact("Total index size", bytes(size), Tone::Info));
    }
    if !methods.is_empty() {
        facts.push(fact("Access methods", methods.join(", "), Tone::Normal));
    }
    if let Some(scans) = table.indexes.iter().map(|index| index.scans).sum::<Option<u64>>() {
        facts.push(fact("Index scans", count(scans), Tone::Success));
    }
    facts.push(match (invalid, unused) {
        (0, 0) => fact("Health", "No issues", Tone::Success),
        (0, unused) => fact("Health", format!("{unused} unused"), Tone::Warning),
        (invalid, 0) => fact("Health", format!("{invalid} invalid"), Tone::Danger),
        (invalid, unused) => fact("Health", format!("{invalid} invalid · {unused} unused"), Tone::Danger),
    });
    facts
}

fn triggers(table: &TableProperties) -> Vec<Fact> {
    let disabled = table
        .triggers
        .iter()
        .filter(|trigger| trigger.spec.mode == TriggerMode::Disabled)
        .count();
    let timed = |timing: &str| table.triggers.iter().filter(|t| t.spec.timing == timing).count();
    vec![
        fact("Triggers", count(table.triggers.len() as u64), Tone::Primary),
        fact(
            "Enabled",
            count((table.triggers.len() - disabled) as u64),
            Tone::Success,
        ),
        fact(
            "Disabled",
            count(disabled as u64),
            if disabled > 0 { Tone::Warning } else { Tone::Muted },
        ),
        fact(
            "Before / after",
            format!("{} / {}", timed("BEFORE"), timed("AFTER")),
            Tone::Normal,
        ),
    ]
}

fn statistics(overview: &TableOverview) -> Vec<Fact> {
    let mut facts = Vec::new();
    if let Some(rows) = overview.estimated_rows {
        facts.push(fact("Est. rows", format!("~{}", count(rows)), Tone::Normal));
    }
    if let (Some(table), Some(index)) = (overview.table_bytes, overview.index_bytes) {
        let toast = bytes(overview.toast_bytes.unwrap_or(0));
        facts.push(fact(
            "Table / index / toast",
            format!("{} / {} / {toast}", bytes(table), bytes(index)),
            Tone::Info,
        ));
    }
    if let Some(total) = overview.total_bytes {
        facts.push(fact("Total disk size", bytes(total), Tone::Normal));
    }
    if let (Some(live), Some(dead)) = (overview.live_rows, overview.dead_rows) {
        // Display precision only.
        let share = dead as f64 / (live + dead).max(1) as f64;
        let tone = if share > 0.1 { Tone::Warning } else { Tone::Normal };
        facts.push(fact(
            "Live / dead rows",
            format!("{} / {} ({})", count(live), count(dead), percent(share)),
            tone,
        ));
    }
    if overview.changes_since_analyze.is_some() {
        let vacuum = overview.last_vacuum.as_ref().map(|at| format!("{at} UTC"));
        facts.push(fact(
            "Last vacuum",
            vacuum.unwrap_or_else(|| "Never".to_owned()),
            Tone::Normal,
        ));
        facts.push(last_analyze(overview));
    }
    facts
}

fn last_analyze(overview: &TableOverview) -> Fact {
    let stale = overview.statistics_are_stale();
    let tone = if stale { Tone::Warning } else { Tone::Success };
    let value = match overview.seconds_since_analyze {
        Some(seconds) if overview.last_analyze.is_some() && stale => {
            format!("{} · stale", age(seconds))
        }
        Some(seconds) if overview.last_analyze.is_some() => age(seconds),
        _ => "Never".to_owned(),
    };
    fact("Last analyze", value, tone)
}

fn permissions(table: &TableProperties) -> Vec<Fact> {
    let Some(access) = &table.access else {
        return Vec::new();
    };
    let of = |origin| access.grants.iter().filter(move |grant| grant.origin == origin).count();
    let public = access.grants.iter().any(|grant| grant.spec.role == PUBLIC_ROLE);
    let security = match (access.security.enabled, access.security.forced) {
        (true, true) => fact("Row-level security", "Enabled, forced on owner", Tone::Success),
        (true, false) => fact("Row-level security", "Enabled", Tone::Success),
        (false, _) => fact("Row-level security", "Disabled", Tone::Muted),
    };
    vec![
        fact("Owner", table.overview.owner.clone().unwrap_or_default(), Tone::Primary),
        fact(
            "Role grants",
            format!(
                "{} direct · {} inherited",
                of(GrantOrigin::Direct),
                of(GrantOrigin::Inherited)
            ),
            Tone::Normal,
        ),
        security,
        fact("Policies", count(access.policies.len() as u64), Tone::Info),
        if public {
            fact("Public access", "Granted", Tone::Warning)
        } else {
            fact("Public access", "None", Tone::Success)
        },
    ]
}

#[cfg(test)]
#[path = "tests/facts_tests.rs"]
mod tests;
