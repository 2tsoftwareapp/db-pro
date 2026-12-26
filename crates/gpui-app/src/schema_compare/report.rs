//! Markdown/JSON schema-diff report generation (local file only — no network
//! export, no credentials: see `render_report_privacy_notice` in `view.rs`).

use super::snapshot::{DiffState, ObjectCategory, ObjectDiff};
use super::CompareScope;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ReportFormat {
    #[default]
    Markdown,
    Json,
}

impl ReportFormat {
    pub(super) fn extension(self) -> &'static str {
        match self {
            ReportFormat::Markdown => "md",
            ReportFormat::Json => "json",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            ReportFormat::Markdown => "Markdown",
            ReportFormat::Json => "JSON",
        }
    }
}

#[derive(Default)]
pub(super) struct ReportPanel {
    pub(super) format: ReportFormat,
    pub(super) include_matched: bool,
    pub(super) saving: bool,
    pub(super) notice: Option<String>,
    pub(super) error: Option<String>,
}

pub(super) struct ReportContext<'a> {
    pub(super) connection: &'a str,
    pub(super) captured_at: &'a str,
    pub(super) scope: CompareScope,
    pub(super) objects: &'a [ObjectDiff],
}

fn included_entries(objects: &[ObjectDiff], include_matched: bool) -> Vec<&ObjectDiff> {
    objects
        .iter()
        .filter(|object| include_matched || object.state != DiffState::Matched)
        .collect()
}

pub(super) fn build_report(format: ReportFormat, include_matched: bool, context: &ReportContext<'_>) -> String {
    match format {
        ReportFormat::Markdown => build_markdown(include_matched, context),
        ReportFormat::Json => build_json(include_matched, context),
    }
}

fn build_markdown(include_matched: bool, context: &ReportContext<'_>) -> String {
    let entries = included_entries(context.objects, include_matched);
    let generated = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC");
    let omitted = context.objects.len() - entries.len();
    let mut out = String::new();
    out.push_str("# FerroDB Schema Comparison Report\n\n");
    out.push_str(&format!("Generated locally: {generated}\n\n"));
    out.push_str(&format!("Baseline snapshot: {}\n\n", context.captured_at));
    out.push_str(&format!("Candidate connection: {}\n\n", context.connection));
    out.push_str("Scope: Tables & Columns (always), ");
    out.push_str(&format!(
        "Constraints & FKs ({}), Views ({}), Indexes ({}), Triggers & Functions ({})\n\n",
        included(context.scope.constraints_fks),
        included(context.scope.views),
        included(context.scope.indexes),
        included(context.scope.triggers_functions),
    ));
    let unknown_count = context.objects.iter().filter(|o| o.state == DiffState::Unknown).count();
    if unknown_count > 0 {
        out.push_str("> **Incomplete comparison warning:** ");
        out.push_str(&format!(
            "{unknown_count} object(s) are outside the selected scope and are reported as **Unknown**"
        ));
        out.push_str(" — never inferred as matched or absent.\n\n");
    }
    for state in DiffState::ALL {
        let count = context.objects.iter().filter(|o| o.state == state).count();
        out.push_str(&format!("- {}: {count}\n", state.label()));
    }
    out.push('\n');
    if omitted > 0 {
        out.push_str(&format!("_{omitted} matched row(s) omitted from this report._\n\n"));
    }
    out.push_str("| Object | Type | State | Baseline | Candidate |\n");
    out.push_str("|---|---|---|---|---|\n");
    for entry in &entries {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            escape_cell(&entry.object),
            escape_cell(&entry.kind),
            entry.state.label(),
            escape_cell(&entry.baseline),
            escape_cell(&entry.candidate),
        ));
    }
    out
}

fn included(flag: bool) -> &'static str {
    if flag {
        "included"
    } else {
        "excluded"
    }
}

fn escape_cell(value: &str) -> String {
    value
        .replace('|', "\\|")
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
}

fn build_json(include_matched: bool, context: &ReportContext<'_>) -> String {
    let entries = included_entries(context.objects, include_matched);
    let objects = entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "object": entry.object,
                "kind": entry.kind,
                "category": category_key(entry.category),
                "state": entry.state.label(),
                "baseline": entry.baseline,
                "candidate": entry.candidate,
                "attributes": entry.attributes.iter().map(|row| serde_json::json!({
                    "attribute": row.attribute,
                    "baseline": row.baseline,
                    "candidate": row.candidate,
                    "changed": row.changed,
                })).collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
    let report = serde_json::json!({
        "generatedAt": chrono::Utc::now().to_rfc3339(),
        "baselineCapturedAt": context.captured_at,
        "candidateConnection": context.connection,
        "scope": {
            "tablesColumns": true,
            "constraintsFks": context.scope.constraints_fks,
            "views": context.scope.views,
            "indexes": context.scope.indexes,
            "triggersFunctions": context.scope.triggers_functions,
        },
        "counts": DiffState::ALL.iter().map(|state| {
            (state.label(), context.objects.iter().filter(|o| o.state == *state).count())
        }).collect::<std::collections::BTreeMap<_, _>>(),
        "objects": objects,
    });
    serde_json::to_string_pretty(&report).unwrap_or_default()
}

fn category_key(category: ObjectCategory) -> &'static str {
    match category {
        ObjectCategory::TablesColumns => "tables_columns",
        ObjectCategory::ConstraintsFks => "constraints_fks",
        ObjectCategory::Views => "views",
        ObjectCategory::Indexes => "indexes",
        ObjectCategory::TriggersFunctions => "triggers_functions",
    }
}

pub(super) fn default_file_name(format: ReportFormat) -> String {
    let date = chrono::Utc::now().format("%Y-%m-%d");
    format!("schema-diff-{date}.{}", format.extension())
}

#[cfg(test)]
#[path = "tests/report_tests.rs"]
mod tests;
