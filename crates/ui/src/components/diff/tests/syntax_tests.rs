use std::ops::Range;

use super::*;
use crate::editor::syntax::{SqlDialect, SqlHighlighter, SyntaxTokenKind};

const SHORT_INPUT_ALPHABET: [char; 17] = [
    '\'', '"', '\\', 'r', 'b', 'u', '{', '}', '#', '*', '/', '-', '0', '$', 'é', '\n', '\0',
];

fn assert_golden(language: ReviewLanguage, source: &str, expected: &[(&str, SyntaxTokenKind)]) {
    let tokens = tokenize_review_source(language, source);
    assert_eq!(tokens.len(), expected.len(), "token count for {source:?}");
    let mut offset = 0;
    for (index, ((text, kind), token)) in expected.iter().zip(&tokens).enumerate() {
        assert_eq!(token.range, (offset, offset + text.len()), "token {index}: {text:?}");
        assert_eq!(&source[token.range.0..token.range.1], *text, "token {index} text");
        assert_eq!(token.kind, *kind, "token {index} kind");
        offset = token.range.1;
    }
    assert_eq!(offset, source.len(), "golden tokens must cover the source");
}

fn assert_fully_covered(language: ReviewLanguage, source: &str) {
    let tokens = tokenize_review_source(language, source);
    let mut cursor = 0;
    for token in &tokens {
        assert_eq!(token.range.0, cursor, "gap or overlap in {language:?}: {source:?}");
        assert!(token.range.1 > token.range.0, "empty token in {language:?}: {source:?}");
        assert!(source.is_char_boundary(token.range.0));
        assert!(source.is_char_boundary(token.range.1));
        cursor = token.range.1;
    }
    assert_eq!(
        cursor,
        source.len(),
        "missing trailing bytes in {language:?}: {source:?}"
    );
    let round_trip = tokens
        .iter()
        .map(|token| &source[token.range.0..token.range.1])
        .collect::<String>();
    assert_eq!(round_trip, source, "token text changed for {language:?}");
}

fn line_byte_range(source: &str, line_index: usize) -> Range<usize> {
    let mut start = 0;
    for (index, line) in source.split_inclusive('\n').enumerate() {
        if index == line_index {
            return start..start + line.len();
        }
        start += line.len();
    }
    panic!("test line does not exist");
}

#[test]
fn sql_golden_tokens_cover_keywords_literals_and_utf8() {
    let source = "SELECT count(*) FROM \"café\" -- 🚀\nWHERE n >= 12;";
    assert_golden(
        ReviewLanguage::Sql,
        source,
        &[
            ("SELECT", SyntaxTokenKind::Keyword),
            (" ", SyntaxTokenKind::Whitespace),
            ("count", SyntaxTokenKind::Function),
            ("(", SyntaxTokenKind::Punctuation),
            ("*", SyntaxTokenKind::Operator),
            (")", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("FROM", SyntaxTokenKind::Keyword),
            (" ", SyntaxTokenKind::Whitespace),
            ("\"café\"", SyntaxTokenKind::Identifier),
            (" ", SyntaxTokenKind::Whitespace),
            ("-- 🚀", SyntaxTokenKind::Comment),
            ("\n", SyntaxTokenKind::Whitespace),
            ("WHERE", SyntaxTokenKind::Keyword),
            (" ", SyntaxTokenKind::Whitespace),
            ("n", SyntaxTokenKind::Identifier),
            (" ", SyntaxTokenKind::Whitespace),
            (">=", SyntaxTokenKind::Operator),
            (" ", SyntaxTokenKind::Whitespace),
            ("12", SyntaxTokenKind::Number),
            (";", SyntaxTokenKind::Punctuation),
        ],
    );
}

#[test]
fn sql_multiline_literals_match_the_existing_whole_source_lexer() {
    let source = "/* outer\n/* inner */\nend */\nSELECT $tag$one\n'two'$tag$, 'it''s\nok';";
    let tokens = tokenize_review_source(ReviewLanguage::Sql, source);
    assert_eq!(tokens, SqlHighlighter::new(SqlDialect::Postgres).tokenize(source));

    let comments = tokens
        .iter()
        .filter(|token| token.kind == SyntaxTokenKind::Comment)
        .collect::<Vec<_>>();
    assert_eq!(comments.len(), 1);
    assert_eq!(
        &source[comments[0].range.0..comments[0].range.1],
        "/* outer\n/* inner */\nend */"
    );

    let dollar = tokens
        .iter()
        .find(|token| token.kind == SyntaxTokenKind::DollarQuote)
        .expect("dollar-quoted string");
    assert_eq!(&source[dollar.range.0..dollar.range.1], "$tag$one\n'two'$tag$");
    let string = tokens
        .iter()
        .find(|token| token.kind == SyntaxTokenKind::String)
        .expect("multiline string");
    assert_eq!(&source[string.range.0..string.range.1], "'it''s\nok'");
    assert_fully_covered(ReviewLanguage::Sql, source);
}

#[test]
fn rust_golden_tokens_cover_functions_types_numbers_and_comments() {
    let source = "fn answer() -> i32 { 42 } // café\n";
    assert_golden(
        ReviewLanguage::Rust,
        source,
        &[
            ("fn", SyntaxTokenKind::Keyword),
            (" ", SyntaxTokenKind::Whitespace),
            ("answer", SyntaxTokenKind::Function),
            ("(", SyntaxTokenKind::Punctuation),
            (")", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("->", SyntaxTokenKind::Operator),
            (" ", SyntaxTokenKind::Whitespace),
            ("i32", SyntaxTokenKind::Type),
            (" ", SyntaxTokenKind::Whitespace),
            ("{", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("42", SyntaxTokenKind::Number),
            (" ", SyntaxTokenKind::Whitespace),
            ("}", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("// café", SyntaxTokenKind::Comment),
            ("\n", SyntaxTokenKind::Whitespace),
        ],
    );
}

#[test]
fn rust_raw_strings_chars_and_lifetimes_are_distinct() {
    let source = "let x = r#\"raw\ntext\"#; let c = 'é'; let n: &'a str = \"v\";";
    assert_golden(
        ReviewLanguage::Rust,
        source,
        &[
            ("let", SyntaxTokenKind::Keyword),
            (" ", SyntaxTokenKind::Whitespace),
            ("x", SyntaxTokenKind::Identifier),
            (" ", SyntaxTokenKind::Whitespace),
            ("=", SyntaxTokenKind::Operator),
            (" ", SyntaxTokenKind::Whitespace),
            ("r#\"raw\ntext\"#", SyntaxTokenKind::String),
            (";", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("let", SyntaxTokenKind::Keyword),
            (" ", SyntaxTokenKind::Whitespace),
            ("c", SyntaxTokenKind::Identifier),
            (" ", SyntaxTokenKind::Whitespace),
            ("=", SyntaxTokenKind::Operator),
            (" ", SyntaxTokenKind::Whitespace),
            ("'é'", SyntaxTokenKind::String),
            (";", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("let", SyntaxTokenKind::Keyword),
            (" ", SyntaxTokenKind::Whitespace),
            ("n", SyntaxTokenKind::Identifier),
            (":", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("&", SyntaxTokenKind::Operator),
            ("'a", SyntaxTokenKind::Identifier),
            (" ", SyntaxTokenKind::Whitespace),
            ("str", SyntaxTokenKind::Type),
            (" ", SyntaxTokenKind::Whitespace),
            ("=", SyntaxTokenKind::Operator),
            (" ", SyntaxTokenKind::Whitespace),
            ("\"v\"", SyntaxTokenKind::String),
            (";", SyntaxTokenKind::Punctuation),
        ],
    );
}

#[test]
fn json_golden_tokens_cover_strings_keywords_and_numbers() {
    let source = "{\"name\":\"café\",\"ok\":true,\"n\":-1.5e2,\"none\":null}";
    assert_golden(
        ReviewLanguage::Json,
        source,
        &[
            ("{", SyntaxTokenKind::Punctuation),
            ("\"name\"", SyntaxTokenKind::String),
            (":", SyntaxTokenKind::Punctuation),
            ("\"café\"", SyntaxTokenKind::String),
            (",", SyntaxTokenKind::Punctuation),
            ("\"ok\"", SyntaxTokenKind::String),
            (":", SyntaxTokenKind::Punctuation),
            ("true", SyntaxTokenKind::Keyword),
            (",", SyntaxTokenKind::Punctuation),
            ("\"n\"", SyntaxTokenKind::String),
            (":", SyntaxTokenKind::Punctuation),
            ("-1.5e2", SyntaxTokenKind::Number),
            (",", SyntaxTokenKind::Punctuation),
            ("\"none\"", SyntaxTokenKind::String),
            (":", SyntaxTokenKind::Punctuation),
            ("null", SyntaxTokenKind::Keyword),
            ("}", SyntaxTokenKind::Punctuation),
        ],
    );
}

#[test]
fn yaml_golden_tokens_cover_documents_scalars_sequences_and_comments() {
    let source = "---\nname: \"café\" # note\nenabled: true\nports:\n  - 8080\n";
    assert_golden(
        ReviewLanguage::Yaml,
        source,
        &[
            ("---", SyntaxTokenKind::Operator),
            ("\n", SyntaxTokenKind::Whitespace),
            ("name", SyntaxTokenKind::Identifier),
            (":", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("\"café\"", SyntaxTokenKind::String),
            (" ", SyntaxTokenKind::Whitespace),
            ("# note", SyntaxTokenKind::Comment),
            ("\n", SyntaxTokenKind::Whitespace),
            ("enabled", SyntaxTokenKind::Identifier),
            (":", SyntaxTokenKind::Punctuation),
            (" ", SyntaxTokenKind::Whitespace),
            ("true", SyntaxTokenKind::Keyword),
            ("\n", SyntaxTokenKind::Whitespace),
            ("ports", SyntaxTokenKind::Identifier),
            (":", SyntaxTokenKind::Punctuation),
            ("\n  ", SyntaxTokenKind::Whitespace),
            ("-", SyntaxTokenKind::Operator),
            (" ", SyntaxTokenKind::Whitespace),
            ("8080", SyntaxTokenKind::Number),
            ("\n", SyntaxTokenKind::Whitespace),
        ],
    );
}

#[test]
fn review_language_labels_cover_common_extensions_and_aliases() {
    for (label, expected) in [
        ("query.sql", Some(ReviewLanguage::Sql)),
        (".SQL", Some(ReviewLanguage::Sql)),
        ("postgres", Some(ReviewLanguage::Sql)),
        ("src/lib.rs", Some(ReviewLanguage::Rust)),
        ("rs", Some(ReviewLanguage::Rust)),
        ("C:\\work\\query.sql", Some(ReviewLanguage::Sql)),
        ("package.json", Some(ReviewLanguage::Json)),
        ("config.yaml", Some(ReviewLanguage::Yaml)),
        (".yml", Some(ReviewLanguage::Yaml)),
        ("yaml", Some(ReviewLanguage::Yaml)),
        ("file.rs.bak", None),
        ("Makefile", None),
        ("", None),
    ] {
        assert_eq!(review_language_for_label(label), expected, "label {label:?}");
    }
}

#[test]
fn utf8_source_round_trips_for_every_language() {
    let source = "héllo 🚀 e\u{301}\n\t日本語 -- not a comment everywhere";
    for language in [
        ReviewLanguage::Sql,
        ReviewLanguage::Rust,
        ReviewLanguage::Json,
        ReviewLanguage::Yaml,
    ] {
        assert_fully_covered(language, source);
    }
}

#[test]
fn clipping_keeps_absolute_spans_and_splits_multiline_tokens_by_line() {
    let source = "SELECT 'a\nb';\n/* x\ny */ SELECT 2;\n";
    let original = source.to_owned();
    let full = tokenize_review_source(ReviewLanguage::Sql, source);
    assert!(full
        .iter()
        .any(|token| token.kind == SyntaxTokenKind::String && token.range.0 < line_byte_range(source, 1).start));

    for line_index in [1, 2] {
        let range = line_byte_range(source, line_index);
        let clipped = clip_review_tokens(&full, source, range.clone());
        assert!(!clipped.is_empty());
        assert_eq!(clipped.first().expect("first token").range.0, range.start);
        assert_eq!(clipped.last().expect("last token").range.1, range.end);
        let text = clipped
            .iter()
            .map(|token| &source[token.range.0..token.range.1])
            .collect::<String>();
        assert_eq!(text, &source[range]);
        assert!(clipped
            .iter()
            .any(|token| { matches!(token.kind, SyntaxTokenKind::String | SyntaxTokenKind::Comment) }));
    }
    assert_eq!(source, original);
}

#[test]
fn clipping_clamps_ranges_to_utf8_boundaries_and_handles_empty_ranges() {
    let source = "\"é\"";
    let full = tokenize_review_source(ReviewLanguage::Json, source);
    let clipped = clip_review_tokens(&full, source, 2..3);
    assert_eq!(clipped.len(), 1);
    assert_eq!(clipped[0].range, (1, 3));
    assert_eq!(clipped[0].kind, SyntaxTokenKind::String);
    assert_eq!(&source[clipped[0].range.0..clipped[0].range.1], "é");

    let clipped_end = clip_review_tokens(&full, source, 1..2);
    assert_eq!(clipped_end[0].range, (1, 3));

    let start = source.len();
    let end = start - 1;
    assert!(clip_review_tokens(&full, source, start..end).is_empty());
    assert!(clip_review_tokens(&full, source, usize::MAX..usize::MAX).is_empty());
    assert!(clip_review_tokens(&full, source, 0..0).is_empty());
}

#[test]
fn unterminated_and_malformed_inputs_never_panic_and_remain_covered() {
    for (language, source) in [
        (ReviewLanguage::Sql, "SELECT $$unfinished"),
        (ReviewLanguage::Sql, "/* outer /* inner */"),
        (ReviewLanguage::Rust, "/* outer /* inner */"),
        (ReviewLanguage::Rust, "let s = r#\"unfinished"),
        (ReviewLanguage::Rust, "let c = 'é; let x = 'not_a_char';"),
        (ReviewLanguage::Json, "{\"x\":\"unfinished"),
        (ReviewLanguage::Json, "{\"bad\":\"\\uZZZZ\",\"n\":1.2.3}"),
        (ReviewLanguage::Yaml, "key: 'unfinished"),
        (ReviewLanguage::Yaml, "flow: [unterminated\nnext: \"\\q\""),
    ] {
        assert_fully_covered(language, source);
    }
}

#[test]
fn empty_and_whitespace_only_sources_are_fully_covered() {
    for language in [
        ReviewLanguage::Sql,
        ReviewLanguage::Rust,
        ReviewLanguage::Json,
        ReviewLanguage::Yaml,
    ] {
        assert!(tokenize_review_source(language, "").is_empty());
        assert_fully_covered(language, " \t\r\n");
    }
}

fn collect_short_inputs(prefix: &mut String, remaining: usize, inputs: &mut Vec<String>) {
    if remaining == 0 {
        inputs.push(prefix.clone());
        return;
    }
    for character in SHORT_INPUT_ALPHABET {
        prefix.push(character);
        collect_short_inputs(prefix, remaining - 1, inputs);
        prefix.pop();
    }
}

#[test]
fn every_short_malformed_input_round_trips_without_panics() {
    let alphabet = SHORT_INPUT_ALPHABET;
    let mut inputs = vec![String::new()];
    for length in 1..=3 {
        let mut prefix = String::new();
        collect_short_inputs(&mut prefix, length, &mut inputs);
    }
    assert_eq!(
        inputs.len(),
        1 + alphabet.len() + alphabet.len().pow(2) + alphabet.len().pow(3)
    );

    for language in [
        ReviewLanguage::Sql,
        ReviewLanguage::Rust,
        ReviewLanguage::Json,
        ReviewLanguage::Yaml,
    ] {
        for source in &inputs {
            assert_fully_covered(language, source);
        }
    }
}

#[test]
fn tokenization_is_deterministic_and_exhaustively_covers_edge_inputs() {
    let sources = [
        "",
        " \t\r\n",
        "é🚀日本語",
        "{}[]():;,.+-*/%&|^~!=<>",
        "'single' \"double\" `backtick`",
        "// line\n/* block */\n# yaml comment",
        "0 1.2 1e-2 0xFF true false null ~",
        "\\ \" \0",
    ];
    for language in [
        ReviewLanguage::Sql,
        ReviewLanguage::Rust,
        ReviewLanguage::Json,
        ReviewLanguage::Yaml,
    ] {
        for source in sources {
            let first = tokenize_review_source(language, source);
            let second = tokenize_review_source(language, source);
            assert_eq!(first, second, "nondeterministic {language:?} tokens for {source:?}");
            assert_fully_covered(language, source);
        }
    }
}
