use std::ops::Range;

use crate::editor::syntax::{SqlDialect, SqlHighlighter, SyntaxToken, SyntaxTokenKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewLanguage {
    Sql,
    Rust,
    Json,
    Yaml,
}

/// Tokenizes an entire review source. All byte ranges are absolute, ordered,
/// contiguous UTF-8 boundaries, including whitespace and malformed text.
pub fn tokenize_review_source(language: ReviewLanguage, source: &str) -> Vec<SyntaxToken> {
    match language {
        ReviewLanguage::Sql => SqlHighlighter::new(SqlDialect::Postgres).tokenize(source),
        ReviewLanguage::Rust => collect_tokens(source, scan_rust_token),
        ReviewLanguage::Json => collect_tokens(source, scan_json_token),
        ReviewLanguage::Yaml => collect_tokens(source, scan_yaml_token),
    }
}

/// Resolves a file name, path, extension, or common language label.
pub fn review_language_for_label(label: &str) -> Option<ReviewLanguage> {
    let normalized = label.trim().replace('\\', "/");
    let file_name = normalized.rsplit('/').next().unwrap_or_default();
    let lower = file_name.to_ascii_lowercase();
    match lower.as_str() {
        "sql" | "psql" | "postgres" | "postgresql" | ".sql" | ".psql" => Some(ReviewLanguage::Sql),
        "rust" | "rs" | ".rs" => Some(ReviewLanguage::Rust),
        "json" | "jsonl" | ".json" | ".jsonl" => Some(ReviewLanguage::Json),
        "yaml" | "yml" | ".yaml" | ".yml" => Some(ReviewLanguage::Yaml),
        _ => file_name
            .rsplit_once('.')
            .and_then(|(_, extension)| match extension.to_ascii_lowercase().as_str() {
                "sql" | "psql" => Some(ReviewLanguage::Sql),
                "rs" => Some(ReviewLanguage::Rust),
                "json" | "jsonl" => Some(ReviewLanguage::Json),
                "yaml" | "yml" => Some(ReviewLanguage::Yaml),
                _ => None,
            }),
    }
}

/// Clips whole-source tokens to a line byte range while retaining absolute
/// offsets. Partial UTF-8 boundaries are expanded outwards; invalid or empty
/// ranges produce no tokens. The source text is never rewritten.
pub fn clip_review_tokens(tokens: &[SyntaxToken], source: &str, range: Range<usize>) -> Vec<SyntaxToken> {
    let source_len = source.len();
    let range_start = range.start.min(source_len);
    let range_end = range.end.min(source_len);
    if range_start >= range_end {
        return Vec::new();
    }

    let mut start = range_start;
    while !source.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = range_end;
    while !source.is_char_boundary(end) {
        end += 1;
    }

    tokens
        .iter()
        .filter_map(|token| {
            let clipped_start = token.range.0.max(start);
            let clipped_end = token.range.1.min(end);
            (clipped_start < clipped_end).then_some(SyntaxToken {
                range: (clipped_start, clipped_end),
                kind: token.kind,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuoteMode {
    Backslash,
    Doubled,
}

fn collect_tokens(source: &str, scan: fn(&str, usize) -> (usize, SyntaxTokenKind)) -> Vec<SyntaxToken> {
    let mut tokens = Vec::new();
    let mut cursor = 0;
    while cursor < source.len() {
        let (end, kind) = scan(source, cursor);
        debug_assert!(end > cursor && source.is_char_boundary(end));
        tokens.push(SyntaxToken {
            range: (cursor, end),
            kind,
        });
        cursor = end;
    }
    tokens
}

fn next_char_end(source: &str, start: usize) -> usize {
    start + source[start..].chars().next().map_or(1, char::len_utf8)
}

fn whitespace_end(source: &str, start: usize) -> usize {
    let mut end = start;
    for character in source[start..].chars() {
        if !character.is_whitespace() {
            break;
        }
        end += character.len_utf8();
    }
    end
}

fn identifier_end(source: &str, start: usize) -> usize {
    let mut end = start;
    for character in source[start..].chars() {
        if !character.is_alphanumeric() && character != '_' {
            break;
        }
        end += character.len_utf8();
    }
    end
}

fn starts_with_identifier(source: &str, start: usize) -> bool {
    source[start..]
        .chars()
        .next()
        .is_some_and(|character| character.is_alphanumeric() || character == '_')
}

fn quoted_end(source: &str, start: usize, quote: u8, mode: QuoteMode) -> usize {
    let bytes = source.as_bytes();
    let mut cursor = start + 1;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if mode == QuoteMode::Backslash && byte == b'\\' {
            cursor += 1;
            if cursor < bytes.len() {
                cursor = next_char_end(source, cursor);
            }
            continue;
        }
        if byte == quote {
            if mode == QuoteMode::Doubled && bytes.get(cursor + 1) == Some(&quote) {
                cursor += 2;
                continue;
            }
            return cursor + 1;
        }
        cursor = next_char_end(source, cursor);
    }
    source.len()
}

fn line_comment_end(source: &str, start: usize) -> usize {
    source[start..].find('\n').map_or(source.len(), |offset| start + offset)
}

fn scan_json_token(source: &str, start: usize) -> (usize, SyntaxTokenKind) {
    let rest = &source[start..];
    if rest.chars().next().is_some_and(char::is_whitespace) {
        return (whitespace_end(source, start), SyntaxTokenKind::Whitespace);
    }
    if rest.starts_with('"') {
        return (
            quoted_end(source, start, b'"', QuoteMode::Backslash),
            SyntaxTokenKind::String,
        );
    }
    if rest.starts_with('-') || rest.as_bytes()[0].is_ascii_digit() {
        let end = json_number_end(source, start);
        if end > start {
            return (end, SyntaxTokenKind::Number);
        }
    }
    if starts_with_identifier(source, start) {
        let end = identifier_end(source, start);
        let kind = match &source[start..end] {
            "true" | "false" | "null" => SyntaxTokenKind::Keyword,
            _ => SyntaxTokenKind::Identifier,
        };
        return (end, kind);
    }
    let kind = if matches!(rest.as_bytes()[0], b'{' | b'}' | b'[' | b']' | b':' | b',') {
        SyntaxTokenKind::Punctuation
    } else {
        SyntaxTokenKind::Operator
    };
    (next_char_end(source, start), kind)
}

fn json_number_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut cursor = start;
    if bytes[cursor] == b'-' {
        cursor += 1;
    }
    cursor += bytes[cursor..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    if bytes.get(cursor) == Some(&b'.') {
        cursor += 1;
        cursor += bytes[cursor..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    }
    if matches!(bytes.get(cursor), Some(b'e' | b'E')) {
        cursor += 1;
        if matches!(bytes.get(cursor), Some(b'+' | b'-')) {
            cursor += 1;
        }
        cursor += bytes[cursor..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    }
    cursor
}

// cc-scan:allow COMPLEXITY — explicit token dispatch keeps lexer states readable.
fn scan_yaml_token(source: &str, start: usize) -> (usize, SyntaxTokenKind) {
    let rest = &source[start..];
    if rest.chars().next().is_some_and(char::is_whitespace) {
        return (whitespace_end(source, start), SyntaxTokenKind::Whitespace);
    }
    if rest.starts_with("---") || rest.starts_with("...") {
        return (start + 3, SyntaxTokenKind::Operator);
    }
    if rest.starts_with('\'') {
        return (
            quoted_end(source, start, b'\'', QuoteMode::Doubled),
            SyntaxTokenKind::String,
        );
    }
    if rest.starts_with('"') {
        return (
            quoted_end(source, start, b'"', QuoteMode::Backslash),
            SyntaxTokenKind::String,
        );
    }
    if rest.starts_with('#') {
        return (line_comment_end(source, start), SyntaxTokenKind::Comment);
    }
    if starts_with_identifier(source, start) || rest.as_bytes()[0].is_ascii_digit() {
        let end = yaml_plain_end(source, start);
        let word = &source[start..end];
        let kind = if matches!(word, "true" | "false" | "null" | "~") {
            SyntaxTokenKind::Keyword
        } else if yaml_number_like(word) {
            SyntaxTokenKind::Number
        } else {
            SyntaxTokenKind::Identifier
        };
        return (end, kind);
    }
    let byte = rest.as_bytes()[0];
    let kind = if matches!(byte, b':' | b'{' | b'}' | b'[' | b']' | b',') {
        SyntaxTokenKind::Punctuation
    } else {
        SyntaxTokenKind::Operator
    };
    (next_char_end(source, start), kind)
}

fn yaml_plain_end(source: &str, start: usize) -> usize {
    let mut end = start;
    for character in source[start..].chars() {
        if character.is_whitespace() || matches!(character, ':' | '{' | '}' | '[' | ']' | ',') {
            break;
        }
        end += character.len_utf8();
    }
    end
}

fn yaml_number_like(word: &str) -> bool {
    word.bytes().any(|byte| byte.is_ascii_digit())
        && word
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-'))
}

// cc-scan:allow COMPLEXITY,LONG_FUNCTION — explicit token dispatch keeps lexer states readable.
fn scan_rust_token(source: &str, start: usize) -> (usize, SyntaxTokenKind) {
    let rest = &source[start..];
    if rest.chars().next().is_some_and(char::is_whitespace) {
        return (whitespace_end(source, start), SyntaxTokenKind::Whitespace);
    }
    if rest.starts_with("//") {
        return (line_comment_end(source, start), SyntaxTokenKind::Comment);
    }
    if rest.starts_with("/*") {
        return (rust_block_comment_end(source, start), SyntaxTokenKind::Comment);
    }
    if let Some(end) = rust_raw_string_end(source, start) {
        return (end, SyntaxTokenKind::String);
    }
    if let Some(end) = rust_prefixed_quote_end(source, start) {
        return (end, SyntaxTokenKind::String);
    }
    if rest.starts_with('"') {
        return (
            quoted_end(source, start, b'"', QuoteMode::Backslash),
            SyntaxTokenKind::String,
        );
    }
    if rest.starts_with('\'') {
        if let Some(end) = rust_char_end(source, start) {
            return (end, SyntaxTokenKind::String);
        }
        let end = identifier_end(source, start + 1);
        if end > start + 1 {
            return (end, SyntaxTokenKind::Identifier);
        }
        return (start + 1, SyntaxTokenKind::Punctuation);
    }
    if rest.as_bytes()[0].is_ascii_digit() {
        return (rust_number_end(source, start), SyntaxTokenKind::Number);
    }
    if starts_with_identifier(source, start) {
        let end = identifier_end(source, start);
        return (end, rust_word_kind(source, start, end));
    }
    let byte = rest.as_bytes()[0];
    let kind = if matches!(
        byte,
        b'(' | b')' | b'{' | b'}' | b'[' | b']' | b';' | b',' | b':' | b'.'
    ) {
        SyntaxTokenKind::Punctuation
    } else {
        SyntaxTokenKind::Operator
    };
    (rust_operator_end(source, start), kind)
}

fn rust_block_comment_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut cursor = start + 2;
    let mut depth = 1;
    while cursor < bytes.len() {
        if bytes[cursor..].starts_with(b"/*") {
            depth += 1;
            cursor += 2;
        } else if bytes[cursor..].starts_with(b"*/") {
            depth -= 1;
            cursor += 2;
            if depth == 0 {
                return cursor;
            }
        } else {
            cursor = next_char_end(source, cursor);
        }
    }
    source.len()
}

fn rust_raw_string_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut cursor = start;
    if bytes[cursor] == b'b' {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'r') {
        return None;
    }
    cursor += 1;
    let mut hashes = 0;
    while bytes.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'"') {
        return None;
    }

    let mut search = cursor + 1;
    while let Some(offset) = source[search..].find('"') {
        let quote = search + offset;
        let end = quote + 1 + hashes;
        if bytes
            .get(quote + 1..end)
            .is_some_and(|suffix| suffix.iter().all(|byte| *byte == b'#'))
        {
            return Some(end);
        }
        search = quote + 1;
    }
    Some(source.len())
}

fn rust_prefixed_quote_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    if !matches!(bytes[start], b'b' | b'c') {
        return None;
    }
    match bytes.get(start + 1) {
        Some(b'\'') => Some(quoted_end(source, start, b'\'', QuoteMode::Backslash)),
        Some(b'"') => Some(quoted_end(source, start, b'"', QuoteMode::Backslash)),
        _ => None,
    }
}

fn rust_char_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut cursor = start + 1;
    if *bytes.get(cursor)? == b'\\' {
        cursor += 1;
        if bytes.get(cursor) == Some(&b'u') && source[cursor + 1..].starts_with('{') {
            cursor += 2;
            cursor += source[cursor..].find('}')? + 1;
        } else {
            cursor = next_char_end(source, cursor);
        }
    } else {
        cursor = next_char_end(source, cursor);
    }
    (bytes.get(cursor) == Some(&b'\'')).then_some(cursor + 1)
}

fn rust_number_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut cursor = start;
    while bytes
        .get(cursor)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_'))
    {
        cursor += 1;
    }
    if matches!(bytes.get(cursor.wrapping_sub(1)), Some(b'e' | b'E' | b'p' | b'P'))
        && matches!(bytes.get(cursor), Some(b'+' | b'-'))
    {
        cursor += 1;
        while bytes
            .get(cursor)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_'))
        {
            cursor += 1;
        }
    }
    cursor
}

fn rust_word_kind(source: &str, start: usize, end: usize) -> SyntaxTokenKind {
    let word = &source[start..end];
    if RUST_TYPES.split_ascii_whitespace().any(|candidate| candidate == word) {
        SyntaxTokenKind::Type
    } else if RUST_KEYWORDS
        .split_ascii_whitespace()
        .any(|candidate| candidate == word)
    {
        SyntaxTokenKind::Keyword
    } else if source[end..].trim_start().starts_with('(') {
        SyntaxTokenKind::Function
    } else {
        SyntaxTokenKind::Identifier
    }
}

fn rust_operator_end(source: &str, start: usize) -> usize {
    RUST_OPERATORS
        .iter()
        .find_map(|operator| source[start..].starts_with(operator).then_some(start + operator.len()))
        .unwrap_or_else(|| next_char_end(source, start))
}

const RUST_KEYWORDS: &str = concat!(
    "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move ",
    "mut pub ref return self Self static struct super trait true type unsafe use where while yield"
);
const RUST_TYPES: &str =
    "bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize String Vec Option Result";
const RUST_OPERATORS: &[&str] = &[
    "<<=", ">>=", "...", "..=", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "::", "+=", "-=", "*=", "/=", "%=",
    "&=", "|=", "^=", "<<", ">>", "..",
];

#[cfg(test)]
#[path = "tests/syntax_tests.rs"]
mod tests;
