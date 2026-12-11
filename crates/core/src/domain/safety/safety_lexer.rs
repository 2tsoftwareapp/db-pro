use crate::domain::connection::DriverType;

pub(super) fn special_token_end(bytes: &[u8], start: usize, backslash_escapes: bool) -> Option<usize> {
    special_token_end_for_driver(bytes, start, DriverType::Postgres, backslash_escapes)
}

pub(super) fn special_token_end_for_driver(
    bytes: &[u8],
    start: usize,
    driver: DriverType,
    backslash_escapes: bool,
) -> Option<usize> {
    if let Some(end) = comment_end_for_driver(bytes, start, driver) {
        return Some(end);
    }
    match bytes[start] {
        b'\'' => Some(skip_quoted(bytes, start, b'\'', backslash_escapes)),
        b'"' => Some(skip_quoted(bytes, start, b'"', backslash_escapes)),
        byte if driver == DriverType::Postgres && is_escape_string_start(bytes, start, byte) => {
            // PostgreSQL `E'…'` literals opt into backslash escapes regardless of
            // `standard_conforming_strings`.
            Some(skip_quoted(bytes, start + 1, b'\'', true))
        }
        b'`' if matches!(driver, DriverType::Mysql | DriverType::SQLite) => {
            Some(skip_quoted(bytes, start, b'`', false))
        }
        b'[' if matches!(driver, DriverType::SQLite | DriverType::SqlServer) => {
            Some(skip_bracket_identifier(bytes, start))
        }
        b'q' | b'Q' if driver == DriverType::Oracle && bytes.get(start + 1) == Some(&b'\'') => {
            skip_oracle_q_quote(bytes, start)
        }
        b'$' if driver == DriverType::Postgres => skip_dollar_quote(bytes, start),
        _ => None,
    }
}

/// End of the comment that starts at `start`, or `None` when no comment starts there.
pub(super) fn comment_end_for_driver(bytes: &[u8], start: usize, driver: DriverType) -> Option<usize> {
    match bytes[start] {
        b'-' if bytes.get(start + 1) == Some(&b'-') => Some(skip_line_comment(bytes, start)),
        b'#' if driver == DriverType::Mysql => Some(skip_hash_comment(bytes, start)),
        b'/' if bytes.get(start + 1) == Some(&b'*') => Some(skip_block_comment_for_driver(bytes, start, driver)),
        _ => None,
    }
}

fn skip_bracket_identifier(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b']' {
            if bytes.get(index + 1) == Some(&b']') {
                index += 2;
            } else {
                return index + 1;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

fn skip_oracle_q_quote(bytes: &[u8], start: usize) -> Option<usize> {
    let opener = *bytes.get(start + 2)?;
    let closer = match opener {
        b'[' => b']',
        b'{' => b'}',
        b'(' => b')',
        b'<' => b'>',
        b'!' => b'!',
        _ => opener,
    };
    let mut index = start + 3;
    while index + 1 < bytes.len() {
        if bytes[index] == closer && bytes[index + 1] == b'\'' {
            return Some(index + 2);
        }
        index += 1;
    }
    Some(bytes.len())
}

/// `E`/`e` directly followed by `'`, where the `E` is not the tail of an
/// identifier (`someE'…'` is an identifier followed by a plain string).
pub(super) fn is_escape_string_start(bytes: &[u8], start: usize, byte: u8) -> bool {
    (byte == b'E' || byte == b'e')
        && bytes.get(start + 1) == Some(&b'\'')
        && (start == 0 || !is_identifier_continue(bytes[start - 1]))
}

pub(super) fn matching_parenthesis_end(sql: &str, backslash_escapes: bool) -> Option<usize> {
    let bytes = sql.as_bytes();
    let mut depth = 0;
    let mut index = 0;
    while index < bytes.len() {
        index = match bytes[index] {
            b'\'' => skip_quoted(bytes, index, b'\'', backslash_escapes),
            b'"' => skip_quoted(bytes, index, b'"', backslash_escapes),
            byte if is_escape_string_start(bytes, index, byte) => skip_quoted(bytes, index + 1, b'\'', true),
            b'-' if bytes.get(index + 1) == Some(&b'-') => skip_line_comment(bytes, index),
            b'/' if bytes.get(index + 1) == Some(&b'*') => skip_block_comment(bytes, index),
            b'$' => skip_dollar_quote(bytes, index).unwrap_or(index + 1),
            b'(' => {
                depth += 1;
                index + 1
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
                index + 1
            }
            _ => index + 1,
        };
    }

    None
}

pub(super) fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

pub(super) fn is_identifier_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

pub(super) fn scan_identifier(bytes: &[u8], start: usize) -> usize {
    let mut end = start + 1;
    while end < bytes.len() && is_identifier_continue(bytes[end]) {
        end += 1;
    }
    end
}

/// Scan a quoted run that starts at `bytes[start] == quote` and return the index
/// just past its closing quote. Doubled quotes (`''`, `""`) always stay inside.
///
/// `backslash_escapes` controls whether `\x` hides `x` from the closing-quote
/// scan. It must only be true for MySQL (whose default sql_mode enables
/// backslash escapes) or for PostgreSQL `E'…'` literals — callers opt into those
/// cases. With `standard_conforming_strings=on` (the PostgreSQL default) `'x\'`
/// is the string `x\` followed by a closing quote, so a trailing backslash never
/// escapes a quote (#477).
pub(super) fn skip_quoted(bytes: &[u8], start: usize, quote: u8, escapes_enabled: bool) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if escapes_enabled && quote == b'\'' && bytes[index] == b'\\' {
            index = (index + 2).min(bytes.len());
        } else if bytes[index] == quote {
            if bytes.get(index + 1) == Some(&quote) {
                index += 2;
            } else {
                return index + 1;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

pub(super) fn skip_line_comment(bytes: &[u8], start: usize) -> usize {
    skip_line_comment_after(bytes, start, 2)
}

pub(super) fn skip_hash_comment(bytes: &[u8], start: usize) -> usize {
    skip_line_comment_after(bytes, start, 1)
}

fn skip_line_comment_after(bytes: &[u8], start: usize, prefix_len: usize) -> usize {
    bytes[start + prefix_len..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(bytes.len(), |offset| start + prefix_len + offset + 1)
}

pub(super) fn skip_block_comment(bytes: &[u8], start: usize) -> usize {
    let mut depth = 1usize;
    let mut index = start + 2;
    while index + 1 < bytes.len() {
        if &bytes[index..index + 2] == b"/*" {
            depth += 1;
            index += 2;
        } else if &bytes[index..index + 2] == b"*/" {
            depth -= 1;
            index += 2;
            if depth == 0 {
                return index;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

pub(super) fn skip_block_comment_for_driver(bytes: &[u8], start: usize, driver: DriverType) -> usize {
    if matches!(driver, DriverType::Postgres | DriverType::SqlServer) {
        skip_block_comment(bytes, start)
    } else {
        bytes[start + 2..]
            .windows(2)
            .position(|window| window == b"*/")
            .map_or(bytes.len(), |offset| start + 2 + offset + 2)
    }
}

pub(super) fn skip_dollar_quote(bytes: &[u8], start: usize) -> Option<usize> {
    if start > 0 && is_identifier_continue(bytes[start - 1]) {
        return None;
    }

    let delimiter_end = bytes[start + 1..]
        .iter()
        .position(|byte| *byte == b'$')
        .map(|offset| start + 1 + offset)?;
    let tag = &bytes[start + 1..delimiter_end];
    if !tag.is_empty() && (!is_identifier_start(tag[0]) || !tag[1..].iter().all(|byte| is_identifier_continue(*byte))) {
        return None;
    }

    let delimiter = &bytes[start..=delimiter_end];
    let content_start = delimiter_end + 1;
    bytes[content_start..]
        .windows(delimiter.len())
        .position(|window| window == delimiter)
        .map_or(Some(bytes.len()), |offset| {
            Some(content_start + offset + delimiter.len())
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SqlTokenKind {
    Word,
    OpenParen,
    CloseParen,
    Comma,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SqlToken {
    pub(super) kind: SqlTokenKind,
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) fn tokenize_sql(sql: &str, backslash_escapes: bool) -> Vec<SqlToken> {
    tokenize_sql_for_driver(sql, DriverType::Postgres, backslash_escapes)
}

pub(super) fn tokenize_sql_for_driver(sql: &str, driver: DriverType, backslash_escapes: bool) -> Vec<SqlToken> {
    let bytes = sql.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        if let Some(end) = match bytes[index] {
            b'\'' => Some(skip_quoted(bytes, index, b'\'', backslash_escapes)),
            b'"' => Some(skip_quoted(bytes, index, b'"', backslash_escapes)),
            _ => special_token_end_for_driver(bytes, index, driver, backslash_escapes),
        } {
            index = end;
            continue;
        }

        let kind = match bytes[index] {
            b'(' => Some(SqlTokenKind::OpenParen),
            b')' => Some(SqlTokenKind::CloseParen),
            b',' => Some(SqlTokenKind::Comma),
            byte if is_identifier_start(byte) => {
                let end = scan_identifier(bytes, index);
                tokens.push(SqlToken {
                    kind: SqlTokenKind::Word,
                    start: index,
                    end,
                });
                index = end;
                continue;
            }
            _ => None,
        };

        if let Some(kind) = kind {
            tokens.push(SqlToken {
                kind,
                start: index,
                end: index + 1,
            });
        }
        index += 1;
    }

    tokens
}

pub(super) fn token_is_word(sql: &str, token: SqlToken, expected: &str) -> bool {
    token.kind == SqlTokenKind::Word && sql[token.start..token.end].eq_ignore_ascii_case(expected)
}
