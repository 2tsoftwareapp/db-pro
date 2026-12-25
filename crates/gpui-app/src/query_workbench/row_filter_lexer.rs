//! Tokens of the grid's WHERE and ORDER BY boxes.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TokenKind {
    /// An unquoted word: a keyword or a column name.
    Word(String),
    /// A quoted identifier, without its quotes.
    Quoted(String),
    /// A string literal, without its quotes.
    Text(String),
    Number(String),
    Symbol(&'static str),
    /// A quote that is never closed. Holds the text typed so far.
    Unclosed {
        quote: char,
        text: String,
    },
    Unknown(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) kind: TokenKind,
    pub(super) range: Range<usize>,
}

impl Token {
    pub(super) fn is_word(&self, word: &str) -> bool {
        matches!(&self.kind, TokenKind::Word(text) if text.eq_ignore_ascii_case(word))
    }

    pub(super) fn is_symbol(&self, symbol: &str) -> bool {
        matches!(&self.kind, TokenKind::Symbol(text) if *text == symbol)
    }
}

/// Longer symbols first, so `<=` is not read as `<` and `=`.
const SYMBOLS: [&str; 12] = ["<=", ">=", "<>", "!=", "=", "<", ">", "(", ")", ",", ".", "-"];

pub(super) fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(character) = text[at..].chars().next() {
        if character.is_whitespace() {
            at += character.len_utf8();
            continue;
        }
        let (kind, length) = next_token(&text[at..], character);
        tokens.push(Token {
            kind,
            range: at..at + length,
        });
        at += length;
    }
    tokens
}

fn next_token(rest: &str, first: char) -> (TokenKind, usize) {
    match first {
        '\'' | '"' | '`' | '[' => return quoted(rest, first),
        _ if first.is_ascii_digit() => return number(rest),
        _ if first.is_alphabetic() || first == '_' => {
            let length = rest
                .find(|character: char| !(character.is_alphanumeric() || matches!(character, '_' | '$')))
                .unwrap_or(rest.len());
            return (TokenKind::Word(rest[..length].to_owned()), length);
        }
        _ => {}
    }
    SYMBOLS
        .iter()
        .find(|symbol| rest.starts_with(**symbol))
        .map_or((TokenKind::Unknown(first), first.len_utf8()), |symbol| {
            (TokenKind::Symbol(symbol), symbol.len())
        })
}

/// A doubled closing quote stands for one quote inside the text.
fn quoted(rest: &str, open: char) -> (TokenKind, usize) {
    let close = if open == '[' { ']' } else { open };
    let mut text = String::new();
    let mut characters = rest.char_indices().skip(1).peekable();
    while let Some((index, character)) = characters.next() {
        if character != close {
            text.push(character);
        } else if characters.peek().is_some_and(|(_, next)| *next == close) {
            text.push(close);
            characters.next();
        } else {
            let kind = if open == '\'' {
                TokenKind::Text(text)
            } else {
                TokenKind::Quoted(text)
            };
            return (kind, index + close.len_utf8());
        }
    }
    (TokenKind::Unclosed { quote: open, text }, rest.len())
}

fn number(rest: &str) -> (TokenKind, usize) {
    let digits = |from: usize| {
        rest[from..]
            .find(|character: char| !character.is_ascii_digit())
            .map_or(rest.len(), |length| from + length)
    };
    let mut end = digits(0);
    if rest[end..].starts_with('.') {
        end = digits(end + 1);
    }
    if rest[end..].starts_with(['e', 'E']) {
        let signed = end + 1 + usize::from(rest[end + 1..].starts_with(['+', '-']));
        let exponent = digits(signed);
        if exponent > signed {
            end = exponent;
        }
    }
    (TokenKind::Number(rest[..end].to_owned()), end)
}
