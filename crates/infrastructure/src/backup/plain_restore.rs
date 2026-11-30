use std::path::{Path, PathBuf};

use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use db_pro_core::domain::error::DbError;

const MAX_PSQL_COMMAND_BYTES: usize = 128;
const MAX_DOLLAR_TAG_BYTES: usize = 63;
const MAX_SQL_WORD_BYTES: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstWord {
    Copy,
    Other,
}

#[derive(Clone)]
enum State {
    Sql,
    PossibleLineComment,
    PossibleBlockComment,
    LineComment,
    BlockComment {
        depth: u32,
    },
    BlockCommentSlash {
        depth: u32,
    },
    BlockCommentStar {
        depth: u32,
    },
    SingleQuote {
        backslash: bool,
        escaped: bool,
        after_quote: bool,
    },
    DoubleQuote {
        after_quote: bool,
    },
    PossibleColon,
    DollarCandidate(Vec<u8>),
    DollarQuote {
        delimiter: Vec<u8>,
        matched: usize,
    },
    CopyData {
        line_len: usize,
        terminator: bool,
    },
    PsqlCommand(Vec<u8>),
}

pub(crate) struct PlainRestoreValidator {
    state: State,
    line_leading: bool,
    word: Vec<u8>,
    word_invalid: bool,
    escape_prefix: bool,
    first_word: Option<FirstWord>,
    copy_after_from: bool,
    seen_stdin: bool,
    paren_depth: u32,
    offset: u64,
    utf8_remaining: u8,
    utf8_codepoint: u32,
    utf8_minimum: u32,
}

impl Default for PlainRestoreValidator {
    fn default() -> Self {
        Self {
            state: State::Sql,
            line_leading: true,
            word: Vec::with_capacity(8),
            word_invalid: false,
            escape_prefix: false,
            first_word: None,
            copy_after_from: false,
            seen_stdin: false,
            paren_depth: 0,
            offset: 0,
            utf8_remaining: 0,
            utf8_codepoint: 0,
            utf8_minimum: 0,
        }
    }
}

impl PlainRestoreValidator {
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<(), DbError> {
        for &byte in bytes {
            self.offset += 1;
            self.validate_utf8_byte(byte)?;
            let line_leading = self.line_leading;
            if matches!(byte, b'\n' | b'\r') {
                self.line_leading = true;
            } else if !byte.is_ascii_whitespace() {
                self.line_leading = false;
            }
            self.dispatch(byte, line_leading)?;
        }
        Ok(())
    }

    pub(crate) fn finish(&mut self) -> Result<(), DbError> {
        if matches!(
            &self.state,
            State::Sql | State::PossibleLineComment | State::PossibleBlockComment
        ) {
            self.flush_word();
            self.validate_statement()?;
        }
        match &self.state {
            State::Sql
            | State::PossibleLineComment
            | State::PossibleBlockComment
            | State::LineComment
            | State::SingleQuote { after_quote: true, .. }
            | State::DoubleQuote { after_quote: true, .. }
            | State::CopyData {
                line_len: 2,
                terminator: true,
            }
            | State::CopyData {
                line_len: 3,
                terminator: true,
            } => {}
            State::PsqlCommand(command) => {
                if !safe_psql_command(command) {
                    return Err(self.error("unsupported psql meta-command"));
                }
            }
            State::CopyData { .. } => return Err(self.error("unterminated COPY data block")),
            _ => return Err(self.error("unterminated SQL quote or comment")),
        }
        if self.utf8_remaining != 0 {
            return Err(self.error("invalid UTF-8"));
        }
        Ok(())
    }

    fn dispatch(&mut self, byte: u8, line_leading: bool) -> Result<(), DbError> {
        match std::mem::replace(&mut self.state, State::Sql) {
            State::Sql => self.sql_byte(byte, line_leading),
            State::PossibleLineComment => self.possible_line_comment_byte(byte, line_leading),
            State::PossibleBlockComment => self.possible_block_comment_byte(byte, line_leading),
            State::LineComment => self.line_comment_byte(byte),
            State::BlockComment { depth } => self.block_comment_byte(byte, depth),
            State::BlockCommentSlash { depth } => self.block_comment_slash_byte(byte, depth),
            State::BlockCommentStar { depth } => self.block_comment_star_byte(byte, depth),
            State::SingleQuote {
                backslash,
                escaped,
                after_quote,
            } => self.single_quote_byte(byte, line_leading, backslash, escaped, after_quote),
            State::DoubleQuote { after_quote } => self.double_quote_byte(byte, line_leading, after_quote),
            State::PossibleColon => self.possible_colon_byte(byte, line_leading),
            State::DollarCandidate(tag) => self.dollar_candidate_byte(byte, line_leading, tag),
            State::DollarQuote { delimiter, matched } => self.dollar_quote_byte(byte, delimiter, matched),
            State::CopyData { line_len, terminator } => self.copy_data_byte(byte, line_len, terminator),
            State::PsqlCommand(command) => self.psql_command_byte(byte, command),
        }
    }

    fn possible_line_comment_byte(&mut self, byte: u8, line_leading: bool) -> Result<(), DbError> {
        if byte == b'-' {
            self.state = State::LineComment;
            Ok(())
        } else {
            self.sql_byte(byte, line_leading)
        }
    }

    fn possible_block_comment_byte(&mut self, byte: u8, line_leading: bool) -> Result<(), DbError> {
        if byte == b'*' {
            self.state = State::BlockComment { depth: 1 };
            Ok(())
        } else {
            self.sql_byte(byte, line_leading)
        }
    }

    fn line_comment_byte(&mut self, byte: u8) -> Result<(), DbError> {
        self.state = if matches!(byte, b'\n' | b'\r') {
            State::Sql
        } else {
            State::LineComment
        };
        Ok(())
    }

    fn block_comment_byte(&mut self, byte: u8, depth: u32) -> Result<(), DbError> {
        self.state = match byte {
            b'/' => State::BlockCommentSlash { depth },
            b'*' => State::BlockCommentStar { depth },
            _ => State::BlockComment { depth },
        };
        Ok(())
    }

    fn block_comment_slash_byte(&mut self, byte: u8, depth: u32) -> Result<(), DbError> {
        self.state = match byte {
            b'*' => State::BlockComment {
                depth: depth
                    .checked_add(1)
                    .ok_or_else(|| self.error("block comment nesting is too deep"))?,
            },
            b'/' => State::BlockCommentSlash { depth },
            _ => State::BlockComment { depth },
        };
        Ok(())
    }

    fn block_comment_star_byte(&mut self, byte: u8, depth: u32) -> Result<(), DbError> {
        self.state = if byte == b'/' {
            if depth == 1 {
                State::Sql
            } else {
                State::BlockComment { depth: depth - 1 }
            }
        } else if byte == b'*' {
            State::BlockCommentStar { depth }
        } else {
            State::BlockComment { depth }
        };
        Ok(())
    }

    fn possible_colon_byte(&mut self, byte: u8, line_leading: bool) -> Result<(), DbError> {
        if byte == b':' {
            self.state = State::Sql;
            return Ok(());
        }
        if byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'\'' | b'"' | b'{') {
            return Err(self.error("psql variable interpolation is not allowed"));
        }
        self.state = State::Sql;
        self.sql_byte(byte, line_leading)
    }

    fn dollar_candidate_byte(&mut self, byte: u8, line_leading: bool, mut tag: Vec<u8>) -> Result<(), DbError> {
        if byte == b'$' {
            let mut delimiter = Vec::with_capacity(tag.len() + 2);
            delimiter.push(b'$');
            delimiter.append(&mut tag);
            delimiter.push(b'$');
            self.state = State::DollarQuote { delimiter, matched: 0 };
            Ok(())
        } else if (tag.is_empty() && (byte.is_ascii_alphabetic() || byte == b'_'))
            || (!tag.is_empty() && (byte.is_ascii_alphanumeric() || byte == b'_') && tag.len() < MAX_DOLLAR_TAG_BYTES)
        {
            tag.push(byte);
            self.state = State::DollarCandidate(tag);
            Ok(())
        } else if tag.is_empty() {
            self.sql_byte(byte, line_leading)
        } else {
            Err(self.error("invalid dollar-quote delimiter"))
        }
    }

    fn dollar_quote_byte(&mut self, byte: u8, delimiter: Vec<u8>, matched: usize) -> Result<(), DbError> {
        let matched = if matched < delimiter.len() && byte == delimiter[matched] {
            matched + 1
        } else if byte == delimiter[0] {
            1
        } else {
            0
        };
        self.state = if matched == delimiter.len() {
            State::Sql
        } else {
            State::DollarQuote { delimiter, matched }
        };
        Ok(())
    }

    fn psql_command_byte(&mut self, byte: u8, mut command: Vec<u8>) -> Result<(), DbError> {
        if matches!(byte, b'\n' | b'\r') {
            if !safe_psql_command(&command) {
                return Err(self.error("unsupported psql meta-command"));
            }
            self.state = State::Sql;
            self.reset_statement();
        } else {
            if command.len() >= MAX_PSQL_COMMAND_BYTES {
                return Err(self.error("psql meta-command is too long"));
            }
            command.push(byte);
            self.state = State::PsqlCommand(command);
        }
        Ok(())
    }

    fn sql_byte(&mut self, byte: u8, line_leading: bool) -> Result<(), DbError> {
        let escape_prefix = self.escape_prefix;
        self.escape_prefix = false;
        match byte {
            b'\'' | b'"' => self.quoted_sql_byte(byte, escape_prefix),
            b'$' => self.dollar_byte(),
            b':' | b'-' | b'/' => self.sql_marker_byte(byte),
            b'(' | b')' => self.parenthesis_byte(byte),
            b'\\' if line_leading => {
                self.flush_word();
                self.state = State::PsqlCommand(vec![byte]);
                Ok(())
            }
            b'\\' => Err(self.error("psql meta-commands are not allowed")),
            b';' => self.statement_byte(),
            byte if byte.is_ascii_whitespace() => {
                self.flush_word();
                Ok(())
            }
            byte if byte.is_ascii_alphanumeric() || byte == b'_' => self.sql_word_byte(byte),
            byte if !byte.is_ascii() => {
                self.push_word(byte);
                Ok(())
            }
            _ => {
                self.flush_word();
                Ok(())
            }
        }
    }

    fn quoted_sql_byte(&mut self, byte: u8, escape_prefix: bool) -> Result<(), DbError> {
        self.flush_word();
        self.state = if byte == b'\'' {
            State::SingleQuote {
                backslash: escape_prefix,
                escaped: false,
                after_quote: false,
            }
        } else {
            State::DoubleQuote { after_quote: false }
        };
        Ok(())
    }

    fn dollar_byte(&mut self) -> Result<(), DbError> {
        if !self.word.is_empty() || self.word_invalid {
            self.push_word(b'$');
        } else {
            self.flush_word();
            self.state = State::DollarCandidate(Vec::with_capacity(MAX_DOLLAR_TAG_BYTES));
        }
        Ok(())
    }

    fn sql_marker_byte(&mut self, byte: u8) -> Result<(), DbError> {
        self.flush_word();
        self.state = match byte {
            b':' => State::PossibleColon,
            b'-' => State::PossibleLineComment,
            b'/' => State::PossibleBlockComment,
            _ => unreachable!(),
        };
        Ok(())
    }

    fn parenthesis_byte(&mut self, byte: u8) -> Result<(), DbError> {
        self.flush_word();
        self.paren_depth = if byte == b'(' {
            self.paren_depth
                .checked_add(1)
                .ok_or_else(|| self.error("parenthesis nesting is too deep"))?
        } else {
            self.paren_depth
                .checked_sub(1)
                .ok_or_else(|| self.error("unbalanced closing parenthesis"))?
        };
        Ok(())
    }

    fn statement_byte(&mut self) -> Result<(), DbError> {
        self.flush_word();
        self.validate_statement()?;
        if self.first_word == Some(FirstWord::Copy) && self.seen_stdin && self.paren_depth == 0 {
            self.state = State::CopyData {
                line_len: 0,
                terminator: false,
            };
        } else {
            self.reset_statement();
        }
        Ok(())
    }

    fn sql_word_byte(&mut self, byte: u8) -> Result<(), DbError> {
        if matches!(byte, b'e' | b'E') && self.word.is_empty() && !self.word_invalid {
            self.escape_prefix = true;
        }
        self.push_word(byte);
        Ok(())
    }

    fn single_quote_byte(
        &mut self,
        byte: u8,
        line_leading: bool,
        backslash: bool,
        escaped: bool,
        after_quote: bool,
    ) -> Result<(), DbError> {
        if escaped {
            self.state = State::SingleQuote {
                backslash,
                escaped: false,
                after_quote: false,
            };
            return Ok(());
        }
        if after_quote {
            if byte == b'\'' {
                self.state = State::SingleQuote {
                    backslash,
                    escaped: false,
                    after_quote: false,
                };
            } else {
                self.state = State::Sql;
                self.sql_byte(byte, line_leading)?;
            }
            return Ok(());
        }
        if backslash && byte == b'\\' {
            self.state = State::SingleQuote {
                backslash,
                escaped: true,
                after_quote: false,
            };
        } else if byte == b'\'' {
            self.state = State::SingleQuote {
                backslash,
                escaped: false,
                after_quote: true,
            };
        } else {
            self.state = State::SingleQuote {
                backslash,
                escaped: false,
                after_quote: false,
            };
        }
        Ok(())
    }

    fn double_quote_byte(&mut self, byte: u8, line_leading: bool, after_quote: bool) -> Result<(), DbError> {
        if after_quote {
            if byte == b'"' {
                self.state = State::DoubleQuote { after_quote: false };
            } else {
                self.state = State::Sql;
                self.sql_byte(byte, line_leading)?;
            }
        } else {
            self.state = State::DoubleQuote {
                after_quote: byte == b'"',
            };
        }
        Ok(())
    }

    fn copy_data_byte(&mut self, byte: u8, line_len: usize, terminator: bool) -> Result<(), DbError> {
        if byte == b'\n' {
            if terminator && matches!(line_len, 2 | 3) {
                self.state = State::Sql;
                self.reset_statement();
            } else {
                self.state = State::CopyData {
                    line_len: 0,
                    terminator: false,
                };
            }
            return Ok(());
        }
        let terminator = match line_len {
            0 => byte == b'\\',
            1 => terminator && byte == b'.',
            2 => terminator && byte == b'\r',
            _ => false,
        };
        self.state = State::CopyData {
            line_len: line_len + 1,
            terminator,
        };
        Ok(())
    }

    fn push_word(&mut self, byte: u8) {
        if self.word_invalid {
            return;
        }
        if self.word.len() == MAX_SQL_WORD_BYTES {
            self.word.clear();
            self.word_invalid = true;
        } else {
            self.word.push(byte);
        }
    }

    fn flush_word(&mut self) {
        if self.word.is_empty() && !self.word_invalid {
            return;
        }
        if self.word_invalid {
            if self.first_word.is_none() {
                self.first_word = Some(FirstWord::Other);
            }
        } else {
            let word = std::mem::take(&mut self.word);
            if self.first_word.is_none() {
                self.first_word = Some(Self::classify_first_word(&word));
            }
            self.track_copy_keyword(&word);
        }
        self.word.clear();
        self.word_invalid = false;
    }

    fn classify_first_word(word: &[u8]) -> FirstWord {
        if word.eq_ignore_ascii_case(b"copy") {
            FirstWord::Copy
        } else {
            FirstWord::Other
        }
    }

    fn track_copy_keyword(&mut self, word: &[u8]) {
        if self.first_word != Some(FirstWord::Copy) || self.paren_depth != 0 {
            return;
        }
        if self.copy_after_from {
            if word.eq_ignore_ascii_case(b"stdin") {
                self.seen_stdin = true;
            }
            self.copy_after_from = false;
        } else if !self.seen_stdin && word.eq_ignore_ascii_case(b"from") {
            self.copy_after_from = true;
        }
    }

    fn validate_statement(&self) -> Result<(), DbError> {
        if self.paren_depth != 0 {
            return Err(self.error("unbalanced parentheses"));
        }
        Ok(())
    }

    fn reset_statement(&mut self) {
        self.word.clear();
        self.word_invalid = false;
        self.escape_prefix = false;
        self.first_word = None;
        self.copy_after_from = false;
        self.seen_stdin = false;
        self.paren_depth = 0;
    }

    fn validate_utf8_byte(&mut self, byte: u8) -> Result<(), DbError> {
        if self.utf8_remaining != 0 {
            if !(0x80..=0xbf).contains(&byte) {
                return Err(self.error("invalid UTF-8"));
            }
            self.utf8_codepoint = (self.utf8_codepoint << 6) | u32::from(byte & 0x3f);
            self.utf8_remaining -= 1;
            if self.utf8_remaining == 0
                && (self.utf8_codepoint < self.utf8_minimum
                    || self.utf8_codepoint > 0x10ffff
                    || (0xd800..=0xdfff).contains(&self.utf8_codepoint))
            {
                return Err(self.error("invalid UTF-8"));
            }
            return Ok(());
        }
        match byte {
            0x00 => Err(self.error("embedded NUL is not allowed")),
            0x01..=0x7f => Ok(()),
            0xc2..=0xdf => {
                self.utf8_remaining = 1;
                self.utf8_codepoint = u32::from(byte & 0x1f);
                self.utf8_minimum = 0x80;
                Ok(())
            }
            0xe0..=0xef => {
                self.utf8_remaining = 2;
                self.utf8_codepoint = u32::from(byte & 0x0f);
                self.utf8_minimum = 0x800;
                Ok(())
            }
            0xf0..=0xf4 => {
                self.utf8_remaining = 3;
                self.utf8_codepoint = u32::from(byte & 0x07);
                self.utf8_minimum = 0x10000;
                Ok(())
            }
            _ => Err(self.error("invalid UTF-8")),
        }
    }

    fn error(&self, message: &str) -> DbError {
        DbError::Validation(format!(
            "unsafe PostgreSQL plain restore at byte {}: {message}",
            self.offset
        ))
    }
}

fn safe_psql_command(command: &[u8]) -> bool {
    let command = command.strip_suffix(b"\r").unwrap_or(command);
    let mut parts = command.split(|byte| byte.is_ascii_whitespace());
    matches!(parts.next(), Some(b"\\restrict" | b"\\unrestrict"))
        && parts
            .next()
            .is_some_and(|token| !token.is_empty() && token.iter().all(u8::is_ascii_alphanumeric))
        && parts.next().is_none()
}

pub(crate) struct ValidatedPlainRestore {
    pub(crate) file: File,
    _cleanup: SpoolPathGuard,
}

struct SpoolPathGuard {
    path: Option<PathBuf>,
}

impl Drop for SpoolPathGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            if let Err(error) = std::fs::remove_file(path) {
                tracing::warn!(%error, "failed to remove validated PostgreSQL restore spool");
            }
        }
    }
}

pub(crate) async fn open_validated_plain_restore(
    path: &Path,
    max_input_bytes: u64,
) -> Result<ValidatedPlainRestore, DbError> {
    let mut source = tokio::fs::File::open(path)
        .await
        .map_err(|error| DbError::Validation(format!("failed to open plain restore {}: {error}", path.display())))?;
    let input_size = source
        .metadata()
        .await
        .map_err(|error| DbError::Validation(format!("failed to inspect plain restore {}: {error}", path.display())))?
        .len();
    if input_size > max_input_bytes {
        return Err(DbError::Validation(format!(
            "plain restore {} exceeds the restore input limit of {max_input_bytes} bytes",
            path.display()
        )));
    }
    let spool_path = std::env::temp_dir().join(format!("db-pro-plain-restore-{}.sql", uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut spool = options.open(&spool_path).await.map_err(|error| {
        DbError::Validation(format!(
            "failed to create plain restore spool {}: {error}",
            spool_path.display()
        ))
    })?;
    let mut cleanup = SpoolPathGuard {
        path: Some(spool_path.clone()),
    };
    tokio::fs::remove_file(&spool_path)
        .await
        .map_err(|error| DbError::Validation(format!("failed to unlink plain restore spool: {error}")))?;
    cleanup.path = None;

    let restrict_key = uuid::Uuid::new_v4().simple().to_string();
    spool
        .write_all(format!("\\restrict {restrict_key}\nSET standard_conforming_strings = on;\n").as_bytes())
        .await
        .map_err(|error| DbError::Validation(format!("failed to initialize plain restore spool: {error}")))?;

    let mut validator = PlainRestoreValidator::default();
    let mut buffer = [0u8; 64 * 1024];
    let mut input_bytes = 0u64;
    loop {
        let read = source.read(&mut buffer).await.map_err(|error| {
            DbError::Validation(format!("failed to read plain restore {}: {error}", path.display()))
        })?;
        if read == 0 {
            break;
        }
        input_bytes = input_bytes.checked_add(read as u64).ok_or_else(|| {
            DbError::Validation("plain restore input size overflowed the restore input limit".to_owned())
        })?;
        if input_bytes > max_input_bytes {
            return Err(DbError::Validation(format!(
                "plain restore {} exceeds the restore input limit of {max_input_bytes} bytes",
                path.display()
            )));
        }
        validator.push(&buffer[..read])?;
        spool
            .write_all(&buffer[..read])
            .await
            .map_err(|error| DbError::Validation(format!("failed to write plain restore spool: {error}")))?;
    }
    validator.finish()?;
    spool
        .flush()
        .await
        .map_err(|error| DbError::Validation(format!("failed to flush plain restore spool: {error}")))?;
    spool
        .rewind()
        .await
        .map_err(|error| DbError::Validation(format!("failed to rewind plain restore spool: {error}")))?;
    Ok(ValidatedPlainRestore {
        file: spool,
        _cleanup: cleanup,
    })
}

#[cfg(test)]
#[path = "tests/plain_restore_tests.rs"]
mod tests;
