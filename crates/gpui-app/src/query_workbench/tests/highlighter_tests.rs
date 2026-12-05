//! Tests for `../highlighter.rs`.

use std::collections::HashMap;

use db_pro_core::domain::sql_syntax::{
    tokenize_sql, SqlLintRuleConfig, SqlLintSeverity, SqlSyntaxDialect, SqlTokenKind,
};
use gpui_kit::component::input::{HighlightStyleResolver, RangeDecorationStyle};
use gpui_kit::{hsla, HighlightStyle};

use super::{build_highlight_runs, build_sql_lint_decorations_with_palette, token_highlight_name, LintSeverityPalette};

struct MapResolver(HashMap<&'static str, HighlightStyle>);

impl HighlightStyleResolver for MapResolver {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        self.0.get(name).copied()
    }
}

fn test_resolver() -> MapResolver {
    let mut styles = HashMap::new();
    styles.insert(
        "keyword",
        HighlightStyle {
            color: Some(hsla(0.6, 0.8, 0.5, 1.0)),
            ..Default::default()
        },
    );
    styles.insert(
        "string",
        HighlightStyle {
            color: Some(hsla(0.35, 0.7, 0.4, 1.0)),
            ..Default::default()
        },
    );
    styles.insert(
        "string.special",
        HighlightStyle {
            color: Some(hsla(0.3, 0.7, 0.45, 1.0)),
            ..Default::default()
        },
    );
    styles.insert(
        "number",
        HighlightStyle {
            color: Some(hsla(0.1, 0.8, 0.5, 1.0)),
            ..Default::default()
        },
    );
    styles.insert(
        "comment",
        HighlightStyle {
            color: Some(hsla(0.0, 0.0, 0.5, 1.0)),
            ..Default::default()
        },
    );
    MapResolver(styles)
}

#[test]
fn highlight_runs_cover_requested_range_without_gaps_or_overlaps() {
    let sql = "SELECT 'hi', 42, $$pg$$ -- note\nFROM users";
    let tokens = tokenize_sql(sql, SqlSyntaxDialect::Postgres);
    let resolver = test_resolver();

    let runs = build_highlight_runs(&tokens, &(0..sql.len()), &resolver);
    assert!(!runs.is_empty());
    assert_eq!(runs.first().unwrap().0.start, 0);
    assert_eq!(runs.last().unwrap().0.end, sql.len());
    for pair in runs.windows(2) {
        assert_eq!(pair[0].0.end, pair[1].0.start);
    }

    // Sub-range slicing mid-token must clip cleanly to the requested span.
    let sub = build_highlight_runs(&tokens, &(2..15), &resolver);
    assert_eq!(sub.first().unwrap().0.start, 2);
    assert_eq!(sub.last().unwrap().0.end, 15);
    for pair in sub.windows(2) {
        assert_eq!(pair[0].0.end, pair[1].0.start);
    }
}

#[test]
fn highlight_runs_fill_empty_or_stale_tail_with_default_style() {
    let tokens = tokenize_sql("SELECT 1", SqlSyntaxDialect::SQLite);
    let resolver = test_resolver();

    let empty = build_highlight_runs(&tokens, &(4..4), &resolver);
    assert!(empty.is_empty());

    let extended = build_highlight_runs(&tokens, &(0..12), &resolver);
    assert_eq!(extended.first().unwrap().0.start, 0);
    assert_eq!(extended.last().unwrap().0.end, 12);
}

#[test]
fn token_names_map_all_semantic_sql_kinds() {
    assert_eq!(token_highlight_name(SqlTokenKind::Keyword), Some("keyword"));
    assert_eq!(token_highlight_name(SqlTokenKind::Function), Some("function"));
    assert_eq!(token_highlight_name(SqlTokenKind::Type), Some("type"));
    assert_eq!(token_highlight_name(SqlTokenKind::String), Some("string"));
    assert_eq!(token_highlight_name(SqlTokenKind::DollarQuote), Some("string.special"));
    assert_eq!(token_highlight_name(SqlTokenKind::Number), Some("number"));
    assert_eq!(token_highlight_name(SqlTokenKind::Comment), Some("comment"));
    assert_eq!(token_highlight_name(SqlTokenKind::Operator), Some("operator"));
    assert_eq!(token_highlight_name(SqlTokenKind::Punctuation), Some("punctuation"));
    assert_eq!(token_highlight_name(SqlTokenKind::Identifier), None);
    assert_eq!(token_highlight_name(SqlTokenKind::Whitespace), None);
}

#[test]
fn lint_decorations_use_opaque_semantic_colors_and_compute_line_columns() {
    let sql = "SELECT *\nFROM users\nWHERE id = NULL;\nSELECT 'unclosed";
    let palette = LintSeverityPalette {
        error: hsla(0.0, 0.8, 0.5, 1.0),
        warning: hsla(0.12, 0.9, 0.5, 1.0),
        info: hsla(0.55, 0.8, 0.5, 1.0),
    };
    let lint = build_sql_lint_decorations_with_palette(
        sql,
        SqlSyntaxDialect::Postgres,
        &SqlLintRuleConfig::all_enabled(),
        palette,
    );

    assert_eq!(lint.decorations.len(), lint.issues.len());
    assert_eq!(lint.severity_counts(), (1, 2, 0));

    for decoration in &lint.decorations {
        assert_eq!(decoration.style(), RangeDecorationStyle::Frame);
        let color = decoration
            .color()
            .expect("lint decoration must carry explicit opaque color");
        assert!(color.a > 0.0, "decoration color must never be transparent");
    }

    let null_issue = lint
        .issues
        .iter()
        .find(|issue| issue.code == "lint.null-compare")
        .expect("null compare diagnostic");
    assert_eq!(null_issue.severity, SqlLintSeverity::Warning);
    assert_eq!(null_issue.line, 3);
    assert_eq!(null_issue.column, 10);
    assert_eq!(null_issue.fix.as_deref(), Some("IS NULL"));

    let unclosed = lint
        .issues
        .iter()
        .find(|issue| issue.code == "syntax.unclosed-string")
        .expect("unclosed string diagnostic");
    assert_eq!(unclosed.severity, SqlLintSeverity::Error);
    assert_eq!(unclosed.line, 4);
}
