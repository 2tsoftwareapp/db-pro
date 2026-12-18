//! Dialect-aware SQL tokenizer.

use super::keywords::classify_word;
use super::{SqlSyntaxDialect, SqlSyntaxToken, SqlTokenKind};

pub fn tokenize_sql(text: &str, dialect: SqlSyntaxDialect) -> Vec<SqlSyntaxToken> {
    tokenize_internal(text, dialect).0
}

pub(super) fn tokenize_internal(text: &str, dialect: SqlSyntaxDialect) -> (Vec<SqlSyntaxToken>, Vec<usize>) {
    let mut tokens = Vec::new();
    let mut unclosed_strings = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let (token, closed) = next_token(text, bytes, i, dialect);
        if !closed && token.kind == SqlTokenKind::String {
            unclosed_strings.push(token.range.0);
        }
        i = token.range.1;
        tokens.push(token);
    }

    (tokens, unclosed_strings)
}

fn next_token(text: &str, bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> (SqlSyntaxToken, bool) {
    if let Some(res) = next_comment_or_whitespace(bytes, start, dialect) {
        return (res, true);
    }
    if let Some(res) = next_literal_token(text, bytes, start, dialect) {
        return res;
    }
    (next_word_or_symbol(text, bytes, start, dialect), true)
}

fn next_comment_or_whitespace(bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> Option<SqlSyntaxToken> {
    let b = bytes[start];
    if b.is_ascii_whitespace() {
        return Some(scan_whitespace(bytes, start));
    }
    if b == b'-' && bytes.get(start + 1) == Some(&b'-') {
        return Some(scan_line_comment(bytes, start));
    }
    if b == b'/' && bytes.get(start + 1) == Some(&b'*') {
        return Some(scan_block_comment(bytes, start, dialect));
    }
    None
}

fn next_literal_token(
    text: &str,
    bytes: &[u8],
    start: usize,
    dialect: SqlSyntaxDialect,
) -> Option<(SqlSyntaxToken, bool)> {
    let b = bytes[start];
    if dialect != SqlSyntaxDialect::SQLite && b == b'$' {
        if let Some(tok) = scan_dollar_quote(text, bytes, start) {
            return Some((tok, true));
        }
    }
    if b == b'\'' {
        return Some(scan_string(bytes, start, dialect));
    }
    if b.is_ascii_digit() || (b == b'.' && bytes.get(start + 1).is_some_and(u8::is_ascii_digit)) {
        return Some((scan_number(bytes, start), true));
    }
    None
}

fn next_word_or_symbol(text: &str, bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> SqlSyntaxToken {
    let b = bytes[start];
    if b == b'"' || b == b'`' || (b == b'[' && dialect == SqlSyntaxDialect::SQLite) {
        return scan_quoted_identifier(bytes, start, b);
    }
    if b.is_ascii_alphabetic() || b == b'_' || b >= 128 {
        return scan_word(text, bytes, start);
    }
    if matches!(b, b';' | b',' | b'(' | b')' | b'[' | b']' | b'{' | b'}') {
        return SqlSyntaxToken {
            range: (start, start + 1),
            kind: SqlTokenKind::Punctuation,
        };
    }
    scan_operator(bytes, start)
}

fn scan_whitespace(bytes: &[u8], mut i: usize) -> SqlSyntaxToken {
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Whitespace,
    }
}

fn scan_line_comment(bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start + 2;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Comment,
    }
}

fn scan_block_comment(bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> SqlSyntaxToken {
    let mut depth = 1usize;
    let mut i = start + 2;
    while i < bytes.len() && depth > 0 {
        let pair = bytes.get(i..i + 2);
        if pair == Some(b"*/") {
            depth -= 1;
            i += 2;
        } else if dialect == SqlSyntaxDialect::Postgres && pair == Some(b"/*") {
            depth += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Comment,
    }
}

fn scan_dollar_quote(text: &str, bytes: &[u8], start: usize) -> Option<SqlSyntaxToken> {
    let tag_end = bytes[start + 1..].iter().position(|&x| x == b'$')?;
    let tag = text.get(start..=start + 1 + tag_end)?;
    let valid_tag = tag == "$$" || tag[1..tag.len() - 1].chars().all(|c| c.is_alphanumeric() || c == '_');
    if !valid_tag {
        return None;
    }
    let after_tag = start + tag.len();
    let end = match text[after_tag..].find(tag) {
        Some(close_idx) => after_tag + close_idx + tag.len(),
        None => bytes.len(),
    };
    Some(SqlSyntaxToken {
        range: (start, end),
        kind: SqlTokenKind::DollarQuote,
    })
}

fn scan_string(bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> (SqlSyntaxToken, bool) {
    let escapes = string_escapes_active(bytes, start, dialect);
    let mut i = start + 1;
    let mut closed = false;
    while i < bytes.len() {
        if escapes && bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'\'' {
            i += 1;
            if i < bytes.len() && bytes[i] == b'\'' {
                i += 1;
                continue;
            }
            closed = true;
            break;
        }
        i += 1;
    }
    (
        SqlSyntaxToken {
            range: (start, i),
            kind: SqlTokenKind::String,
        },
        closed,
    )
}

fn scan_quoted_identifier(bytes: &[u8], start: usize, open: u8) -> SqlSyntaxToken {
    let close = if open == b'[' { b']' } else { open };
    let mut i = start + 1;
    while i < bytes.len() {
        let current = bytes[i];
        i += 1;
        if current == close {
            if open == b'[' || bytes.get(i) != Some(&close) {
                break;
            }
            i += 1;
        }
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Identifier,
    }
}

fn scan_number(bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b'e' | b'E' | b'_')) {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Number,
    }
}

fn scan_word(text: &str, bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c >= 128 {
            i += 1;
        } else {
            break;
        }
    }
    let upper = text[start..i].to_ascii_uppercase();
    let kind = classify_word(&upper);
    SqlSyntaxToken {
        range: (start, i),
        kind,
    }
}

fn scan_operator(bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start + 1;
    while i < bytes.len()
        && matches!(
            bytes[i],
            b'=' | b'<' | b'>' | b'!' | b'+' | b'-' | b'*' | b'/' | b'%' | b':' | b'|' | b'&' | b'~' | b'^'
        )
    {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Operator,
    }
}

fn is_identifier_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 128
}

fn string_escapes_active(bytes: &[u8], string_start: usize, dialect: SqlSyntaxDialect) -> bool {
    match dialect {
        SqlSyntaxDialect::SQLite => false,
        SqlSyntaxDialect::Generic => true,
        SqlSyntaxDialect::Postgres => {
            string_start >= 1
                && matches!(bytes[string_start - 1], b'E' | b'e')
                && (string_start < 2 || !is_identifier_byte(bytes[string_start - 2]))
        }
    }
}
