use super::*;
use db_pro_core::domain::backup::DEFAULT_MAX_RESTORE_INPUT_BYTES;

fn validate(source: &str) -> Result<(), DbError> {
    let mut validator = PlainRestoreValidator::default();
    validator.push(source.as_bytes())?;
    validator.finish()
}

fn validate_bytes(bytes: &[u8]) -> Result<(), DbError> {
    let mut validator = PlainRestoreValidator::default();
    validator.push(bytes)?;
    validator.finish()
}

fn assert_rejected(source: &str, expected: &str) {
    let error = validate(source).expect_err(source);
    assert!(error.to_string().contains(expected), "{error}");
}

#[test]
fn accepts_regular_pg_dump_script_and_restrict_markers() {
    let source = r#"\restrict Ab12cd34
SET statement_timeout = 0;
SET lock_timeout = 0;
SET client_encoding = 'UTF8';
CREATE TABLE public.items (id integer, note text);
COPY public.items (id, note) FROM stdin;
1	hello
2	\!
3	\copy public.items FROM PROGRAM 'not a command in copy data'
\.
INSERT INTO public.items VALUES (4, 'it''s fine');
\unrestrict Ab12cd34
"#;
    assert!(validate(source).is_ok(), "{:?}", validate(source).unwrap_err());
}

#[test]
fn rejects_shell_and_copy_program_meta_commands() {
    for source in [
        "\\! touch /tmp/owned\n",
        "  \\!touch /tmp/owned\n",
        "\\copy public.items FROM PROGRAM 'touch /tmp/owned'\n",
        "\\copy public.items TO PROGRAM 'touch /tmp/owned'\n",
        "\\set x 'value'\n",
        "\\echo hello\n",
        "SELECT 1; \\! touch /tmp/owned\n",
    ] {
        assert_rejected(source, "psql meta-command");
    }
}

#[test]
fn dangerous_text_inside_sql_quotes_and_comments_is_data() {
    for source in [
        "SELECT '\\! touch /tmp/owned';\n",
        "SELECT 'it''s \\! still data';\n",
        "SELECT E'escaped \\' quote \\! still data';\n",
        "SELECT \"\\! identifier\";\n",
        "SELECT $$\\! dollar data$$;\n",
        "SELECT $tag$line one\n\\! line two\n$tag$;\n",
        "-- \\! touch /tmp/owned\nSELECT 1;\n",
        "/* outer \\! /* inner */ still comment */ SELECT 1;\n",
    ] {
        assert!(
            validate(source).is_ok(),
            "{source:?}: {:?}",
            validate(source).unwrap_err()
        );
    }
}

#[test]
fn standard_string_backslash_does_not_hide_a_following_meta_command() {
    assert_rejected("SELECT 'backslash \\\\';\n\\! touch /tmp/owned\n", "psql meta-command");
}

#[test]
fn copy_data_ends_only_on_an_exact_terminator_line() {
    let source =
        "COPY public.items FROM stdin;\nfirst\n\\. not a terminator\n\\! still data\nsecond\n\\.\r\nSELECT 1;\n";
    assert!(validate(source).is_ok(), "{:?}", validate(source).unwrap_err());
    assert_rejected("COPY public.items FROM stdin;\nrow\n", "unterminated COPY");
    assert_rejected("COPY public.items FROM stdin;\nrow\n\\.   \n", "unterminated COPY");
}

#[test]
fn accepts_copy_terminator_at_end_of_file() {
    assert!(validate("COPY public.items FROM stdin;\nrow\n\\.").is_ok());
}

#[test]
fn rejects_unterminated_quotes_comments_and_dollar_quotes() {
    for source in [
        "SELECT 'unfinished",
        "SELECT \"unfinished",
        "SELECT $$unfinished",
        "SELECT $tag$unfinished",
        "/* unfinished",
        "SELECT $not_closed",
    ] {
        assert_rejected(source, "unterminated");
    }
}

#[test]
fn reject_oversized_psql_commands_and_dollar_tags() {
    let command = format!("\\!{}\n", "x".repeat(MAX_PSQL_COMMAND_BYTES));
    assert_rejected(&command, "too long");
    let tag = "a".repeat(MAX_DOLLAR_TAG_BYTES + 1);
    assert_rejected(&format!("SELECT ${tag}$unfinished"), "invalid dollar-quote");
}

#[test]
fn adversarial_psql_lexical_bypasses_are_rejected() {
    for source in [
        "-- comment\r\\! touch /tmp/owned\r\n",
        "/* outer /* inner */ '\n */\n\\! touch /tmp/owned\n'\n",
        "COPY t FROM bogus stdin;\n\\! touch /tmp/owned\n\\.\n",
        "SELECT foo$tag$\n\\! touch /tmp/owned\n$tag$;\n",
        "SELECT 1 / 0;\nSELECT :LAST_ERROR_MESSAGE;\n",
        "COPY (SELECT 1 FROM stdin);\n\\! touch /tmp/owned\n\\.\n",
    ] {
        assert!(validate(source).is_err(), "accepted unsafe source: {source:?}");
    }
    assert!(
        validate_bytes(b"SELECT 1;\0'\n\\! touch /tmp/owned\n';").is_err(),
        "embedded NUL must be rejected"
    );
}

#[test]
fn safe_lexical_edges_remain_accepted() {
    for source in [
        "/* outer /* inner */ ' \\! still comment */ SELECT 1;\n",
        "SELECT 1 + $tag$\\! dollar data$tag$;\n",
        "SELECT café$tag$ FROM identifiers;\n",
        "SELECT éE'\\\n\\! touch /tmp/owned\n';\n",
        "SET standard_conforming_strings = on;\nSELECT 'backslash \\\\';\n",
        "SELECT 1::integer;\n",
        "COPY public.items (id, note) FROM stdin;\n1\tvalue\n\\.\n",
        "SET standard_conforming_strings TO on;\nSELECT 1;\n",
        "SET LOCAL standard_conforming_strings = on;\nSELECT 1;\n",
        "SELECT 1;\r\n\\restrict Key123\r\nSELECT 2;\r\n\\unrestrict Key123\r\n",
        "CREATE TABLE public.set_config (standard_conforming_strings text);\n",
        "SELECT \"set_config\" FROM \"standard_conforming_strings\";\n",
        "DO $$ BEGIN EXECUTE 'SET standard_conforming_strings = off'; END $$;\nSELECT 1;\n",
    ] {
        assert!(
            validate(source).is_ok(),
            "{source:?}: {:?}",
            validate(source).unwrap_err()
        );
    }
}

#[test]
fn chunk_boundaries_do_not_change_validation() {
    let source = "\\restrict Key123\nSELECT E'café \\' \\! data', $tag$🚀\n\\!$tag$;\nCOPY t FROM stdin;\n\\.\n\\unrestrict Key123\n";
    for split in 0..=source.len() {
        let mut validator = PlainRestoreValidator::default();
        validator
            .push(&source.as_bytes()[..split])
            .unwrap_or_else(|error| panic!("split {split}: {error}"));
        validator
            .push(&source.as_bytes()[split..])
            .unwrap_or_else(|error| panic!("split {split}: {error}"));
        validator
            .finish()
            .unwrap_or_else(|error| panic!("split {split}: {error}"));
    }

    let mut validator = PlainRestoreValidator::default();
    for &byte in source.as_bytes() {
        validator.push(&[byte]).expect("bytewise validation");
    }
    validator.finish().expect("bytewise finish");
}

#[test]
fn rejects_invalid_utf8_even_across_chunks() {
    for bytes in [
        vec![0xff],
        vec![0xc3],
        vec![0xc3, b'('],
        vec![0xe0, 0x80, 0x80],
        vec![0xed, 0xa0, 0x80],
        vec![0xf4, 0x90, 0x80, 0x80],
    ] {
        for split in 0..=bytes.len() {
            let mut validator = PlainRestoreValidator::default();
            let result = validator
                .push(&bytes[..split])
                .and_then(|()| validator.push(&bytes[split..]))
                .and_then(|()| validator.finish());
            assert!(result.is_err(), "accepted invalid UTF-8 {bytes:?} at split {split}");
        }
    }
}

#[test]
fn long_copy_lines_are_streamed_without_line_buffering() {
    let source = format!("COPY t FROM stdin;\n{}\n\\.\nSELECT 1;\n", "x".repeat(100_000));
    assert!(validate(&source).is_ok());
}

#[test]
fn malformed_short_inputs_fail_closed_without_panicking() {
    const ALPHABET: [u8; 13] = [
        b'\\', b'\'', b'"', b'$', b'/', b'*', b'-', b'.', b'\n', b'\r', b'a', b'0', 0xff,
    ];

    fn visit(input: &mut Vec<u8>, remaining: usize) {
        let _ = validate_bytes(input);
        if remaining == 0 {
            return;
        }
        for &byte in &ALPHABET {
            input.push(byte);
            visit(input, remaining - 1);
            input.pop();
        }
    }

    visit(&mut Vec::new(), 3);
}

#[tokio::test]
async fn validated_spool_is_rewound_restricted_and_detached_from_source() -> Result<(), Box<dyn std::error::Error>> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};

    let path = std::env::temp_dir().join(format!("db-pro-plain-restore-{}.sql", uuid::Uuid::new_v4()));
    tokio::fs::write(&path, b"SELECT 1;\n").await?;
    let mut validated = open_validated_plain_restore(&path, DEFAULT_MAX_RESTORE_INPUT_BYTES).await?;
    tokio::fs::write(&path, b"\\! touch /tmp/db-pro-source-mutation\n").await?;

    let position = validated.file.stream_position().await?;
    assert_eq!(position, 0);
    let mut contents = String::new();
    validated.file.read_to_string(&mut contents).await?;

    let mut lines = contents.lines();
    let restrict = lines.next().ok_or("missing restricted-mode prefix")?;
    let key = restrict
        .strip_prefix("\\restrict ")
        .ok_or("restricted-mode prefix must use \\restrict")?;
    assert!(!key.is_empty());
    assert!(key.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    assert_eq!(lines.next(), Some("SET standard_conforming_strings = on;"));
    assert_eq!(lines.next(), Some("SELECT 1;"));
    assert_eq!(lines.next(), None);

    validated.file.rewind().await?;
    let mut after_mutation = String::new();
    validated.file.read_to_string(&mut after_mutation).await?;
    assert_eq!(
        after_mutation, contents,
        "source mutation must not alter validated stdin"
    );
    drop(validated);
    tokio::fs::remove_file(path).await?;
    Ok(())
}

#[tokio::test]
async fn validated_spool_enforces_the_source_byte_limit() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("db-pro-plain-restore-limit-{}", uuid::Uuid::new_v4()));
    let source = b"SELECT 1;\n";
    tokio::fs::write(&path, source).await?;

    let accepted = open_validated_plain_restore(&path, source.len() as u64).await?;
    drop(accepted);
    let error = match open_validated_plain_restore(&path, source.len() as u64 - 1).await {
        Ok(_) => return Err("input above the configured byte limit was accepted".into()),
        Err(error) => error,
    };
    assert!(error.to_string().contains("exceeds the restore input limit"), "{error}");

    tokio::fs::remove_file(path).await?;
    Ok(())
}
