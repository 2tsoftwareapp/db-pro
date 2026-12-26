use super::super::snapshot::{AttributeRow, DiffState, ObjectCategory, ObjectDiff};
use super::*;

fn objects() -> Vec<ObjectDiff> {
    vec![
        ObjectDiff {
            object: "public.orders.notes".to_owned(),
            kind: "Column".to_owned(),
            category: ObjectCategory::TablesColumns,
            state: DiffState::Changed,
            baseline: "text · NULL".to_owned(),
            candidate: "text · NOT NULL".to_owned(),
            attributes: vec![AttributeRow {
                attribute: "Nullable",
                baseline: "true".to_owned(),
                candidate: "false".to_owned(),
                changed: true,
            }],
        },
        ObjectDiff {
            object: "public.orders.id".to_owned(),
            kind: "Column".to_owned(),
            category: ObjectCategory::TablesColumns,
            state: DiffState::Matched,
            baseline: "integer · NOT NULL · PK".to_owned(),
            candidate: "integer · NOT NULL · PK".to_owned(),
            attributes: Vec::new(),
        },
        ObjectDiff {
            object: "public.orders (indexes)".to_owned(),
            kind: "Index".to_owned(),
            category: ObjectCategory::Indexes,
            state: DiffState::Unknown,
            baseline: "Not compared".to_owned(),
            candidate: "Not compared".to_owned(),
            attributes: Vec::new(),
        },
    ]
}

fn context(objects: &[ObjectDiff]) -> ReportContext<'_> {
    ReportContext {
        connection: "QA Staging (postgres, qa)",
        captured_at: "2026-12-21 19:10:00 UTC",
        scope: CompareScope {
            constraints_fks: true,
            views: true,
            indexes: false,
            triggers_functions: true,
        },
        objects,
    }
}

#[test]
fn markdown_report_omits_matched_rows_by_default() {
    let objects = objects();
    let report = build_report(ReportFormat::Markdown, false, &context(&objects));
    assert!(report.contains("public.orders.notes"));
    assert!(!report.contains("public.orders.id"));
    assert!(report.contains("Incomplete comparison warning"));
}

#[test]
fn markdown_report_includes_matched_rows_when_requested() {
    let objects = objects();
    let report = build_report(ReportFormat::Markdown, true, &context(&objects));
    assert!(report.contains("public.orders.id"));
}

#[test]
fn json_report_round_trips_through_serde_json() {
    let objects = objects();
    let report = build_report(ReportFormat::Json, true, &context(&objects));
    let value: serde_json::Value = serde_json::from_str(&report).expect("valid JSON");
    let entries = value["objects"].as_array().expect("objects array");
    assert_eq!(entries.len(), objects.len());
    assert_eq!(value["scope"]["indexes"], serde_json::json!(false));
}

#[test]
fn json_report_excludes_matched_rows_when_not_requested() {
    let objects = objects();
    let report = build_report(ReportFormat::Json, false, &context(&objects));
    let value: serde_json::Value = serde_json::from_str(&report).expect("valid JSON");
    let entries = value["objects"].as_array().expect("objects array");
    assert_eq!(entries.len(), objects.len() - 1);
}

#[test]
fn escape_cell_strips_crlf_and_bare_cr_as_well_as_bare_lf() {
    assert_eq!(escape_cell("line one\r\nline two"), "line one line two");
    assert_eq!(escape_cell("line one\nline two"), "line one line two");
    assert_eq!(escape_cell("line one\rline two"), "line one line two");
    assert_eq!(escape_cell("a | b"), "a \\| b");
}
