pub(super) fn identifier_prefix_start(before: &str) -> usize {
    before
        .char_indices()
        .rev()
        .find(|(_, ch)| !(ch.is_alphanumeric() || *ch == '_' || *ch == '$'))
        .map_or(0, |(index, ch)| index + ch.len_utf8())
}

pub(super) fn last_word(before: &str) -> &str {
    let end = before.trim_end().len();
    let trimmed = &before[..end];
    let start = trimmed
        .char_indices()
        .rev()
        .find(|(_, ch)| !(ch.is_alphanumeric() || *ch == '_' || *ch == '$'))
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    &trimmed[start..]
}

pub(super) fn dot_qualifier(before: &str) -> Option<String> {
    let trimmed = before.trim_end();
    let before_dot = trimmed.strip_suffix('.')?;
    let start = before_dot
        .char_indices()
        .rev()
        .find(|(_, ch)| !(ch.is_alphanumeric() || *ch == '_' || *ch == '$' || *ch == '.'))
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let qualifier = &before_dot[start..];
    if qualifier.is_empty() {
        return None;
    }
    Some(qualifier.to_owned())
}

pub(super) fn matches_prefix(value: &str, prefix: &str) -> bool {
    prefix.is_empty() || value.to_lowercase().starts_with(&prefix.to_lowercase())
}

pub(super) fn floor_char_boundary(text: &str, mut offset: usize) -> usize {
    while !text.is_char_boundary(offset) {
        offset = offset.saturating_sub(1);
    }
    offset
}

pub(super) fn is_in_string_or_comment(source: &str, cursor: usize) -> bool {
    let bytes = source.as_bytes();
    let mut state = LexicalState::Code;
    let mut index = 0;
    while index < cursor {
        let (next_state, skip_next) = state.advance(bytes[index], bytes.get(index + 1).copied());
        state = next_state;
        index += 1 + usize::from(skip_next);
    }
    !matches!(state, LexicalState::Code)
}

enum LexicalState {
    Code,
    SingleQuoted,
    DoubleQuoted,
    BacktickQuoted,
    LineComment,
    BlockComment,
}

impl LexicalState {
    fn advance(self, current: u8, next: Option<u8>) -> (Self, bool) {
        match self {
            Self::Code => match (current, next) {
                (b'-', Some(b'-')) => (Self::LineComment, true),
                (b'/', Some(b'*')) => (Self::BlockComment, true),
                (b'\'', _) => (Self::SingleQuoted, false),
                (b'"', _) => (Self::DoubleQuoted, false),
                (b'`', _) => (Self::BacktickQuoted, false),
                _ => (Self::Code, false),
            },
            Self::LineComment => (
                if current == b'\n' {
                    Self::Code
                } else {
                    Self::LineComment
                },
                false,
            ),
            Self::BlockComment => {
                if current == b'*' && next == Some(b'/') {
                    (Self::Code, true)
                } else {
                    (Self::BlockComment, false)
                }
            }
            Self::SingleQuoted => quoted_state(current, next, b'\'', Self::SingleQuoted),
            Self::DoubleQuoted => quoted_state(current, next, b'"', Self::DoubleQuoted),
            Self::BacktickQuoted => quoted_state(current, next, b'`', Self::BacktickQuoted),
        }
    }
}

fn quoted_state(current: u8, next: Option<u8>, delimiter: u8, state: LexicalState) -> (LexicalState, bool) {
    if current == delimiter && next == Some(delimiter) {
        (state, true)
    } else if current == delimiter {
        (LexicalState::Code, false)
    } else {
        (state, false)
    }
}
