//! SQL syntax highlighting adapter (`InputHighlighter`) and lint range decorations.

use std::ops::Range;
use std::rc::Rc;

use db_pro_core::domain::sql_syntax::{
    scan_sql_diagnostics, tokenize_sql, SqlLintDiagnostic, SqlLintRuleConfig, SqlLintSeverity, SqlSyntaxDialect,
    SqlSyntaxToken, SqlTokenKind,
};
use gpui_kit::component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory,
    RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, Rope,
};
use gpui_kit::component::Theme;
use gpui_kit::{App, Context, HighlightStyle, Hsla, SharedString, Window};

/// Pure-Rust SQL syntax highlighter implementing GPUI Base's [`InputHighlighter`].
pub(crate) struct SqlInputHighlighter {
    dialect: SqlSyntaxDialect,
    language: SharedString,
    tokens: Vec<SqlSyntaxToken>,
}

impl SqlInputHighlighter {
    /// Creates a highlighter for the given SQL dialect.
    pub(crate) fn new(dialect: SqlSyntaxDialect) -> Self {
        let language = match dialect {
            SqlSyntaxDialect::Postgres => "postgres",
            SqlSyntaxDialect::SQLite => "sqlite",
            SqlSyntaxDialect::Generic => "sql",
        };
        Self {
            dialect,
            language: SharedString::new_static(language),
            tokens: Vec::new(),
        }
    }

    /// Creates a highlighter inferred from a language or driver name.
    #[allow(dead_code)] // Available for language-mapped EditorState configurations.
    pub(crate) fn from_language(language: &str) -> Self {
        let dialect = if language.trim().is_empty() || language.eq_ignore_ascii_case("sql") {
            SqlSyntaxDialect::Generic
        } else {
            SqlSyntaxDialect::from_driver_name(language)
        };
        let mut this = Self::new(dialect);
        if !language.trim().is_empty() {
            this.language = SharedString::new(language);
        }
        this
    }

    fn retokenize(&mut self, text: &Rope) {
        let src = text.to_string();
        self.tokens = tokenize_sql(&src, self.dialect);
    }
}

impl InputHighlighter for SqlInputHighlighter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
        self.retokenize(text);
    }

    fn update_batch(
        &mut self,
        edits: &[(InputEdit, Rope)],
        _folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
        if let Some((_, text)) = edits.last() {
            self.retokenize(text);
        }
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        build_highlight_runs(&self.tokens, range, resolver)
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// Returns an [`InputHighlighterFactory`] pinned to `dialect`.
pub(crate) fn sql_highlighter_factory(dialect: SqlSyntaxDialect) -> InputHighlighterFactory {
    Rc::new(move |_| Some(Box::new(SqlInputHighlighter::new(dialect))))
}

/// Returns an [`InputHighlighterFactory`] resolving SQL dialects from editor language names.
#[allow(dead_code)] // Available for language-mapped EditorState configurations.
pub(crate) fn sql_language_highlighter_factory() -> InputHighlighterFactory {
    Rc::new(|language| {
        let lower = language.trim().to_ascii_lowercase();
        let is_sql = lower.is_empty()
            || matches!(
                lower.as_str(),
                "sql" | "postgres" | "postgresql" | "pg" | "sqlite" | "sqlite3" | "mysql" | "sqlserver" | "oracle"
            );
        is_sql.then(|| Box::new(SqlInputHighlighter::from_language(language)) as Box<dyn InputHighlighter>)
    })
}

/// Maps a [`SqlTokenKind`] to the GPUI [`HighlightStyleResolver`] token key.
pub(crate) fn token_highlight_name(kind: SqlTokenKind) -> Option<&'static str> {
    match kind {
        SqlTokenKind::Keyword => Some("keyword"),
        SqlTokenKind::Function => Some("function"),
        SqlTokenKind::Type => Some("type"),
        SqlTokenKind::String => Some("string"),
        SqlTokenKind::DollarQuote => Some("string.special"),
        SqlTokenKind::Number => Some("number"),
        SqlTokenKind::Comment => Some("comment"),
        SqlTokenKind::Operator => Some("operator"),
        SqlTokenKind::Punctuation => Some("punctuation"),
        SqlTokenKind::Identifier | SqlTokenKind::Whitespace => None,
    }
}

/// Builds ordered, non-overlapping style runs that completely cover `range`.
pub(crate) fn build_highlight_runs(
    tokens: &[SqlSyntaxToken],
    range: &Range<usize>,
    resolver: &dyn HighlightStyleResolver,
) -> Vec<(Range<usize>, HighlightStyle)> {
    if range.start >= range.end {
        return Vec::new();
    }

    let mut runs: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut cursor = range.start;
    let first_idx = tokens.partition_point(|tok| tok.range.1 <= range.start);

    for token in &tokens[first_idx..] {
        if token.range.0 >= range.end {
            break;
        }
        let start = token.range.0.max(cursor);
        let end = token.range.1.min(range.end);
        if start > cursor {
            push_run(&mut runs, cursor..start, HighlightStyle::default());
        }
        if end > start {
            let style = token_highlight_name(token.kind)
                .and_then(|name| resolver.style(name))
                .unwrap_or_default();
            push_run(&mut runs, start..end, style);
            cursor = end;
        }
    }

    if cursor < range.end {
        push_run(&mut runs, cursor..range.end, HighlightStyle::default());
    }

    runs
}

fn push_run(runs: &mut Vec<(Range<usize>, HighlightStyle)>, range: Range<usize>, style: HighlightStyle) {
    if let Some((last_range, last_style)) = runs.last_mut() {
        if last_range.end == range.start && *last_style == style {
            last_range.end = range.end;
            return;
        }
    }
    runs.push((range, style));
}

/// Structured lint item suitable for inline badges, tooltips, or diagnostic popovers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SqlLintIssue {
    pub(crate) range: Range<usize>,
    pub(crate) severity: SqlLintSeverity,
    pub(crate) code: String,
    pub(crate) message: String,
    pub(crate) fix: Option<String>,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

/// Combined editor range decorations and lint summary items from [`scan_sql_diagnostics`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SqlLintDecorations {
    pub(crate) decorations: Vec<RangeDecoration>,
    pub(crate) issues: Vec<SqlLintIssue>,
}

impl SqlLintDecorations {
    /// Counts `(errors, warnings, info_or_hints)` for compact status/badge display.
    pub(crate) fn severity_counts(&self) -> (usize, usize, usize) {
        let mut errors = 0usize;
        let mut warnings = 0usize;
        let mut infos = 0usize;
        for issue in &self.issues {
            match issue.severity {
                SqlLintSeverity::Error => errors += 1,
                SqlLintSeverity::Warning => warnings += 1,
                SqlLintSeverity::Information | SqlLintSeverity::Hint => infos += 1,
            }
        }
        (errors, warnings, infos)
    }
}

/// Semantic colors used to style lint decorations without relying on `wasm_stub::StatusColors`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LintSeverityPalette {
    pub(crate) error: Hsla,
    pub(crate) warning: Hsla,
    pub(crate) info: Hsla,
}

impl LintSeverityPalette {
    /// Derives lint colors directly from DB Pro's [`Theme`] tokens.
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        Self {
            error: theme.danger,
            warning: theme.warning,
            info: theme.info,
        }
    }

    fn color_for(self, severity: SqlLintSeverity) -> Hsla {
        match severity {
            SqlLintSeverity::Error => self.error,
            SqlLintSeverity::Warning => self.warning,
            SqlLintSeverity::Information | SqlLintSeverity::Hint => self.info,
        }
    }
}

/// Scans `sql` and builds [`RangeDecoration`]s + [`SqlLintIssue`]s styled with `theme`.
pub(crate) fn build_sql_lint_decorations(
    sql: &str,
    dialect: SqlSyntaxDialect,
    config: &SqlLintRuleConfig,
    theme: &Theme,
) -> SqlLintDecorations {
    build_sql_lint_decorations_with_palette(sql, dialect, config, LintSeverityPalette::from_theme(theme))
}

/// Pure palette-parameterized builder for SQL lint decorations and summary items.
pub(crate) fn build_sql_lint_decorations_with_palette(
    sql: &str,
    dialect: SqlSyntaxDialect,
    config: &SqlLintRuleConfig,
    palette: LintSeverityPalette,
) -> SqlLintDecorations {
    let diagnostics = scan_sql_diagnostics(sql, dialect, config);
    let mut decorations = Vec::with_capacity(diagnostics.len());
    let mut issues = Vec::with_capacity(diagnostics.len());

    for diagnostic in diagnostics {
        let range = clamp_char_range(sql, diagnostic.range.0, diagnostic.range.1);
        let color = palette.color_for(diagnostic.severity);
        decorations.push(
            RangeDecoration::new(range.clone())
                .with_style(RangeDecorationStyle::Frame)
                .with_color(color),
        );
        issues.push(issue_from_diagnostic(sql, range, diagnostic));
    }

    SqlLintDecorations { decorations, issues }
}

/// Pushes built lint decorations into an editor's [`RangeDecorationCollection`].
pub(crate) fn apply_sql_lint_decorations(
    collection: &RangeDecorationCollection,
    lint: &SqlLintDecorations,
    cx: &mut App,
) {
    collection.set(lint.decorations.clone(), cx);
}

fn issue_from_diagnostic(sql: &str, range: Range<usize>, diagnostic: SqlLintDiagnostic) -> SqlLintIssue {
    let (line, column) = line_column_at(sql, range.start);
    SqlLintIssue {
        range,
        severity: diagnostic.severity,
        code: diagnostic.code,
        message: diagnostic.message,
        fix: diagnostic.fix,
        line,
        column,
    }
}

fn line_column_at(sql: &str, offset: usize) -> (usize, usize) {
    let prefix = &sql[..offset.min(sql.len())];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let column = prefix.rsplit('\n').next().map_or(1, |tail| tail.chars().count() + 1);
    (line, column)
}

fn clamp_char_range(text: &str, raw_start: usize, raw_end: usize) -> Range<usize> {
    let mut start = raw_start.min(text.len());
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = raw_end.min(text.len()).max(start);
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

#[cfg(test)]
#[path = "tests/highlighter_tests.rs"]
mod tests;
