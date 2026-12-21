//! Pure sidebar search matching (`Contains` / `Fuzzy` / `Regex`, `schema.table`, match spans)
//! and persistent Include/Exclude wildcard table name filtering.

use db_pro_core::domain::history::SidebarTableNameFilter;
use gpui_kit::{div, px, AnyElement, Hsla, IntoElement as _, ParentElement as _, Styled as _};
use regex::Regex;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SidebarSearchMode {
    #[default]
    Auto,
    Contains,
    Fuzzy,
    Regex,
}

pub(super) struct SidebarQueryMatcher {
    mode: SidebarSearchMode,
    raw: String,
    schema_query: Option<String>,
    table_query: String,
    regex: Option<Regex>,
    pub(super) regex_error: Option<String>,
}

impl SidebarQueryMatcher {
    pub(super) fn compile(query: &str, mode: SidebarSearchMode) -> Self {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Self::empty(mode);
        }
        if mode == SidebarSearchMode::Regex {
            return Self::compile_regex(trimmed);
        }
        if mode == SidebarSearchMode::Auto {
            if let Some(regex_pattern) = extract_auto_regex(trimmed) {
                return Self::compile_regex(regex_pattern);
            }
        }
        let lower = trimmed.to_lowercase();
        let (schema_query, table_query) = match lower.split_once('.') {
            Some((schema, table)) => (Some(schema.to_owned()), table.to_owned()),
            None => (None, lower),
        };
        Self {
            mode,
            raw: trimmed.to_owned(),
            schema_query,
            table_query,
            regex: None,
            regex_error: None,
        }
    }

    fn empty(mode: SidebarSearchMode) -> Self {
        Self {
            mode,
            raw: String::new(),
            schema_query: None,
            table_query: String::new(),
            regex: None,
            regex_error: None,
        }
    }

    fn compile_regex(trimmed: &str) -> Self {
        let pattern = format!("(?i){trimmed}");
        match Regex::new(&pattern) {
            Ok(re) => Self {
                mode: SidebarSearchMode::Regex,
                raw: trimmed.to_owned(),
                schema_query: None,
                table_query: trimmed.to_owned(),
                regex: Some(re),
                regex_error: None,
            },
            Err(err) => Self {
                mode: SidebarSearchMode::Regex,
                raw: trimmed.to_owned(),
                schema_query: None,
                table_query: trimmed.to_owned(),
                regex: None,
                regex_error: Some(err.to_string()),
            },
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub(super) fn matches_table(&self, schema: &str, table: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        if self.regex_error.is_some() {
            return false;
        }
        if let Some(schema_q) = &self.schema_query {
            if match_text(schema, schema_q, self.mode, None).is_none() {
                return false;
            }
            return self.table_query.is_empty() || match_text(table, &self.table_query, self.mode, None).is_some();
        }
        let qualified = format!("{schema}.{table}");
        match_text(table, &self.table_query, self.mode, self.regex.as_ref()).is_some()
            || match_text(&qualified, &self.table_query, self.mode, self.regex.as_ref()).is_some()
    }

    pub(super) fn matches_column(&self, column: &str) -> bool {
        if self.is_empty() || self.regex_error.is_some() || self.schema_query.is_some() {
            return false;
        }
        match_text(column, &self.table_query, self.mode, self.regex.as_ref()).is_some()
    }

    pub(super) fn highlight_spans(&self, text: &str) -> Option<Vec<(usize, usize)>> {
        if self.is_empty() || self.regex_error.is_some() || self.table_query.is_empty() {
            return None;
        }
        match_text(text, &self.table_query, self.mode, self.regex.as_ref())
    }
}

fn match_text(text: &str, query: &str, mode: SidebarSearchMode, regex: Option<&Regex>) -> Option<Vec<(usize, usize)>> {
    if query.is_empty() {
        return Some(Vec::new());
    }
    match mode {
        SidebarSearchMode::Auto => match_contains(text, query).or_else(|| match_fuzzy(text, query)),
        SidebarSearchMode::Contains => match_contains(text, query),
        SidebarSearchMode::Fuzzy => match_fuzzy(text, query),
        SidebarSearchMode::Regex => match_regex(text, regex?),
    }
}

/// Detects regex queries in `Auto` mode: `/pattern/` wrappers or explicit regex metacharacters.
/// A bare `.` is reserved for `schema.table` lookup so `public.orders` stays plain text/fuzzy.
fn extract_auto_regex(trimmed: &str) -> Option<&str> {
    if trimmed.len() >= 2 && trimmed.starts_with('/') && trimmed.ends_with('/') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if !inner.is_empty() {
            return Some(inner);
        }
    }
    if trimmed.chars().any(|c| {
        matches!(
            c,
            '^' | '$' | '|' | '*' | '+' | '?' | '[' | ']' | '(' | ')' | '{' | '}' | '\\'
        )
    }) {
        return Some(trimmed);
    }
    None
}

fn match_contains(text: &str, query: &str) -> Option<Vec<(usize, usize)>> {
    let lower_text = text.to_lowercase();
    let lower_query = query.to_lowercase();
    if lower_text.len() == text.len() {
        let start = lower_text.find(&lower_query)?;
        return Some(vec![(start, start + lower_query.len())]);
    }
    let needle: Vec<char> = lower_query.chars().collect();
    let hay: Vec<(usize, char)> = text
        .char_indices()
        .map(|(i, c)| (i, c.to_lowercase().next().unwrap_or(c)))
        .collect();
    let pos = hay
        .windows(needle.len())
        .position(|w| w.iter().zip(&needle).all(|((_, a), b)| a == b))?;
    let start = hay[pos].0;
    let end = hay.get(pos + needle.len()).map_or(text.len(), |(idx, _)| *idx);
    Some(vec![(start, end)])
}

fn match_fuzzy(text: &str, query: &str) -> Option<Vec<(usize, usize)>> {
    let needle: Vec<char> = query.to_lowercase().chars().collect();
    let mut spans: Vec<(usize, usize)> = Vec::with_capacity(needle.len());
    let mut needle_idx = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        if lower != needle[needle_idx] {
            continue;
        }
        append_span(&mut spans, byte_idx, byte_idx + ch.len_utf8());
        needle_idx += 1;
        if needle_idx == needle.len() {
            return Some(spans);
        }
    }
    None
}

fn append_span(spans: &mut Vec<(usize, usize)>, start: usize, end: usize) {
    if let Some(last) = spans.last_mut().filter(|last| last.1 == start) {
        last.1 = end;
    } else {
        spans.push((start, end));
    }
}

fn match_regex(text: &str, re: &Regex) -> Option<Vec<(usize, usize)>> {
    let spans: Vec<(usize, usize)> = re
        .find_iter(text)
        .filter(|m| m.start() < m.end())
        .map(|m| (m.start(), m.end()))
        .collect();
    (!spans.is_empty()).then_some(spans)
}

/// Case-insensitive glob/LIKE wildcard matcher supporting `*`/`%` (any sequence) and `?`/`_` (one char).
pub(super) fn wildcard_matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.trim().to_lowercase().chars().collect();
    if p.is_empty() {
        return true;
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && matches!(p[pi], '*' | '%') {
            star = Some((pi, ti));
            pi += 1;
        } else if pi < p.len() && (matches!(p[pi], '?' | '_') || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if let Some((sp, st)) = star {
            star = Some((sp, st + 1));
            pi = sp + 1;
            ti = st + 1;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|ch| matches!(ch, '*' | '%'))
}

pub(super) fn passes_persistent_table_filter(filter: &SidebarTableNameFilter, schema: &str, table: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let qualified = if schema.is_empty() {
        table.to_owned()
    } else {
        format!("{schema}.{table}")
    };
    let matches_any = |patterns: &[String]| {
        patterns
            .iter()
            .any(|pat| wildcard_matches(pat, table) || wildcard_matches(pat, &qualified))
    };
    if !filter.include.is_empty() && !matches_any(&filter.include) {
        return false;
    }
    !matches_any(&filter.exclude)
}

pub(super) fn parse_filter_patterns(raw: &str) -> Vec<String> {
    raw.split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn render_highlighted_text(
    text: &str,
    spans: Option<&[(usize, usize)]>,
    highlight_bg: Hsla,
    highlight_fg: Hsla,
) -> AnyElement {
    let Some(spans) = spans.filter(|s| !s.is_empty()) else {
        return div().truncate().child(text.to_owned()).into_any_element();
    };
    let mut row = div().flex().items_center().min_w(px(0.)).overflow_hidden();
    let mut cursor = 0usize;
    for &(start, end) in spans {
        let start = start.clamp(cursor, text.len());
        let end = end.clamp(start, text.len());
        if start > cursor {
            row = row.child(text[cursor..start].to_owned());
        }
        if end > start {
            row = row.child(
                div()
                    .px(px(1.))
                    .rounded(crate::app::tokens::radius_xs())
                    .bg(highlight_bg)
                    .text_color(highlight_fg)
                    .child(text[start..end].to_owned()),
            );
        }
        cursor = end;
    }
    if cursor < text.len() {
        row = row.child(text[cursor..].to_owned());
    }
    row.into_any_element()
}

#[cfg(test)]
#[path = "tests/sidebar_filter_tests.rs"]
mod tests;
