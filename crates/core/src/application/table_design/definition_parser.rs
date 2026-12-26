//! Reads the parts of `CREATE INDEX`, `CREATE TRIGGER` and constraint text that a server returns.
//!
//! The text comes from the catalog, so its shape is known. Clauses the forms do not edit are kept
//! word for word, so changing one field never loses the others.

use crate::domain::table_properties::{ConstraintKind, ConstraintSpec, IndexSpec, TriggerMode, TriggerSpec};

/// The text inside the parentheses that open at `text[0]`, and what follows them.
fn balanced_group(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    for (at, character) in text.char_indices() {
        match (quote, character) {
            (Some(open), _) if open == character => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(character),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some((&text[1..at], &text[at + 1..]));
                }
            }
            (None, _) if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

/// Byte offset of `word` outside quotes and parentheses, matched as a whole word.
fn find_word(text: &str, word: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut previous = ' ';
    for (at, character) in text.char_indices() {
        if quote.is_none() && depth == 0 && !is_word(previous) && starts_with_word(&text[at..], word) {
            return Some(at);
        }
        match (quote, character) {
            (Some(open), _) if open == character => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(character),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            _ => {}
        }
        previous = character;
    }
    None
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn starts_with_word(text: &str, word: &str) -> bool {
    text.get(..word.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(word))
        && !text[word.len()..].chars().next().is_some_and(is_word)
}

fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let text = text.trim_start();
    starts_with_word(text, word).then(|| text[word.len()..].trim_start())
}

/// Removes parentheses that wrap the whole expression: `((a > 0))` becomes `a > 0`.
pub fn unwrap_expression(expression: &str) -> &str {
    let mut current = expression.trim();
    while let Some((inner, "")) = balanced_group(current) {
        current = inner.trim();
    }
    current
}

/// Splits a comma list, ignoring commas inside quotes and parentheses.
pub fn split_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    let mut quote: Option<char> = None;
    for (at, character) in text.char_indices() {
        match (quote, character) {
            (Some(open), _) if open == character => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(character),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts.retain(|part| !part.is_empty());
    parts
}

/// Column names in a comma list, with their quotes removed.
pub fn parse_name_list(text: &str) -> Vec<String> {
    split_top_level(text).into_iter().map(unquote).collect()
}

fn unquote(name: &str) -> String {
    match name.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(inner) => inner.replace("\"\"", "\""),
        None => name.to_owned(),
    }
}

/// Fills key list, options and predicate from `CREATE INDEX … ON t [USING m] (keys) … [WHERE p]`.
pub fn parse_index(name: &str, definition: &str) -> Option<IndexSpec> {
    let head = &definition[..find_word(definition, "ON")?];
    let after_on = &definition[head.len() + 2..];
    let (method, keys_at) = match find_word(after_on, "USING") {
        Some(at) => {
            let rest = after_on[at + 5..].trim_start();
            let end = rest.find(|c: char| !is_word(c))?;
            (rest[..end].to_owned(), rest[end..].trim_start())
        }
        None => ("btree".to_owned(), &after_on[first_open_parenthesis(after_on)?..]),
    };
    let (keys, tail) = balanced_group(keys_at)?;
    let tail = tail.trim().trim_end_matches(';').trim_end();
    let (options, predicate) = match find_word(tail, "WHERE") {
        Some(at) => (tail[..at].trim(), Some(unwrap_expression(&tail[at + 5..]).to_owned())),
        None => (tail, None),
    };
    Some(IndexSpec {
        name: name.to_owned(),
        method,
        keys: keys.trim().to_owned(),
        unique: find_word(head, "UNIQUE").is_some(),
        predicate,
        options: options.to_owned(),
        comment: None,
    })
}

/// First `(` outside quoted names.
fn first_open_parenthesis(text: &str) -> Option<usize> {
    let mut quoted = false;
    text.char_indices().find_map(|(at, character)| {
        if character == '"' {
            quoted = !quoted;
        }
        (character == '(' && !quoted).then_some(at)
    })
}

/// Reads `pg_get_constraintdef` text. Flags kept in catalog columns are set by the caller.
pub fn parse_constraint(name: &str, kind: ConstraintKind, definition: &str) -> Option<ConstraintSpec> {
    let mut body = strip_word(definition, kind.sql())?.trim_end();
    for flag in [" NOT VALID", " INITIALLY DEFERRED", " DEFERRABLE"] {
        body = body.strip_suffix(flag).unwrap_or(body);
    }
    let open = first_open_parenthesis(body)?;
    let modifier = body[..open].trim();
    let (inner, tail) = balanced_group(&body[open..])?;
    let mut spec = ConstraintSpec {
        name: name.to_owned(),
        kind,
        validated: true,
        options: tail.trim().to_owned(),
        ..ConstraintSpec::default()
    };
    match kind {
        ConstraintKind::PrimaryKey | ConstraintKind::Unique => {
            spec.columns = parse_name_list(inner);
            spec.modifier = modifier.to_owned();
        }
        ConstraintKind::Check => spec.expression = unwrap_expression(inner).to_owned(),
        ConstraintKind::Exclude => spec.expression = format!("{modifier} ({})", inner.trim()),
    }
    Some(spec)
}

/// Reads `CREATE TRIGGER name timing events ON t … EXECUTE FUNCTION f()` or `… BEGIN … END`.
///
/// `None` for text this form cannot represent, such as a constraint trigger.
pub fn parse_trigger(name: &str, definition: &str) -> Option<TriggerSpec> {
    let head_end = find_word(definition, "TRIGGER")?;
    if find_word(&definition[..head_end], "CONSTRAINT").is_some() {
        return None;
    }
    let after_name = skip_name(&definition[head_end + "TRIGGER".len()..])?;
    let on = find_word(after_name, "ON")?;
    let (timing, events) = split_timing(&after_name[..on]);
    let after_on = &after_name[on + 2..];
    let (clauses, action) = split_action(after_on)?;
    let (clauses, condition) = match find_word(clauses, "WHEN") {
        Some(at) => (&clauses[..at], Some(unwrap_expression(&clauses[at + 4..]).to_owned())),
        None => (clauses, None),
    };
    let level = find_word(clauses, "FOR");
    let for_each_row = level.is_none_or(|at| find_word(&clauses[at..], "ROW").is_some());
    let options = find_word(clauses, "REFERENCING")
        .map(|at| clauses[at..level.unwrap_or(clauses.len()).max(at)].trim())
        .unwrap_or_default();
    Some(TriggerSpec {
        name: name.to_owned(),
        timing,
        events,
        for_each_row,
        condition,
        action,
        options: options.to_owned(),
        mode: TriggerMode::Origin,
        comment: None,
    })
}

/// Text after an optional `IF NOT EXISTS` and one possibly qualified, possibly quoted name.
fn skip_name(text: &str) -> Option<&str> {
    let mut rest = text.trim_start();
    if let Some(after) = strip_word(rest, "IF") {
        rest = strip_word(strip_word(after, "NOT")?, "EXISTS")?;
    }
    let (mut quoted, close) = (false, "\"`]");
    let end = rest.find(|character: char| {
        if quoted {
            quoted = !close.contains(character);
        } else if "\"`[".contains(character) {
            quoted = true;
        }
        !quoted && character.is_whitespace()
    })?;
    Some(&rest[end..])
}

/// SQLite treats a missing timing as `BEFORE`.
fn split_timing(text: &str) -> (String, String) {
    for (words, timing) in [
        (&["BEFORE"][..], "BEFORE"),
        (&["AFTER"][..], "AFTER"),
        (&["INSTEAD", "OF"][..], "INSTEAD OF"),
    ] {
        let rest = words.iter().try_fold(text, |rest, word| strip_word(rest, word));
        if let Some(events) = rest {
            return (timing.to_owned(), events.trim().to_owned());
        }
    }
    ("BEFORE".to_owned(), text.trim().to_owned())
}

/// Separates the clauses after the table name from what the trigger runs.
fn split_action(text: &str) -> Option<(&str, String)> {
    if let Some(at) = find_word(text, "EXECUTE") {
        let call = strip_word(&text[at..], "EXECUTE")?;
        let call = strip_word(call, "FUNCTION").or_else(|| strip_word(call, "PROCEDURE"))?;
        return Some((&text[..at], call.trim().trim_end_matches(';').to_owned()));
    }
    let at = find_word(text, "BEGIN")?;
    let body = text[at + "BEGIN".len()..].trim().trim_end_matches(';').trim_end();
    let end = body.len().checked_sub("END".len())?;
    let tail = body.get(end..)?;
    tail.eq_ignore_ascii_case("END")
        .then(|| (&text[..at], body[..end].trim().to_owned()))
}

#[cfg(test)]
#[path = "tests/definition_parser_tests.rs"]
mod tests;
