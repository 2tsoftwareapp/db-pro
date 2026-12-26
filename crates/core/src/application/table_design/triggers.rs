use super::cascade;
use super::definition_parser::parse_name_list;
use super::sql_text::{
    clause, comment_statement, fragment, in_schema, keyword, quote, require_name, table, table_columns,
};
use crate::domain::connection::DriverType;
use crate::domain::table_design::{ChangeOptions, DesignPlan, DesignTarget, ObjectChange};
use crate::domain::table_properties::{TriggerMode, TriggerSpec};

pub(super) fn plan(
    target: &DesignTarget,
    change: &ObjectChange<TriggerSpec>,
    options: &ChangeOptions,
) -> Result<DesignPlan, String> {
    let sqlite = target.driver == DriverType::SQLite;
    let transactional = match change {
        ObjectChange::Create(trigger) => create(target, trigger)?,
        ObjectChange::Drop(trigger) => {
            let suffix = if sqlite { "" } else { cascade(options) };
            vec![format!("{}{suffix}", drop(target, &trigger.name))]
        }
        ObjectChange::Alter { from, to } => alter(target, from, to)?,
    };
    Ok(DesignPlan {
        transactional,
        ..DesignPlan::default()
    })
}

fn alter(target: &DesignTarget, from: &TriggerSpec, to: &TriggerSpec) -> Result<Vec<String>, String> {
    require_name(&to.name, "Trigger")?;
    let same_definition = TriggerSpec {
        name: from.name.clone(),
        mode: from.mode,
        comment: from.comment.clone(),
        ..to.clone()
    } == *from;
    if !same_definition || target.driver == DriverType::SQLite {
        let mut statements = vec![drop(target, &from.name)];
        statements.extend(create(target, to)?);
        return Ok(statements);
    }
    let mut statements = Vec::new();
    if from.name != to.name {
        statements.push(format!(
            "ALTER TRIGGER {} ON {} RENAME TO {}",
            quote(target, &from.name),
            table(target),
            quote(target, &to.name)
        ));
    }
    if from.mode != to.mode {
        statements.push(mode(target, to));
    }
    statements.extend(comment(target, to, from.comment.as_deref()));
    Ok(statements)
}

fn create(target: &DesignTarget, trigger: &TriggerSpec) -> Result<Vec<String>, String> {
    let name = require_name(&trigger.name, "Trigger")?;
    let timing = keyword(&trigger.timing, &["BEFORE", "AFTER", "INSTEAD OF"], "Timing")?;
    let events = events(target, &trigger.events)?;
    let condition = match &trigger.condition {
        Some(condition) => fragment(target, condition, "The condition")?,
        None => "",
    };
    if target.driver == DriverType::SQLite {
        return create_sqlite(target, trigger, &format!("{timing} {events}"), condition).map(|sql| vec![sql]);
    }
    let condition = if condition.is_empty() {
        String::new()
    } else {
        format!(" WHEN ({condition})")
    };
    let level = if trigger.for_each_row { "ROW" } else { "STATEMENT" };
    let action = fragment(target, &trigger.action, "The function call")?;
    if !action.ends_with(')') {
        return Err("the function call needs parentheses, for example set_updated_at()".to_owned());
    }
    let mut statements = vec![format!(
        "CREATE TRIGGER {} {timing} {events} ON {}{} FOR EACH {level}{condition} EXECUTE FUNCTION {action}",
        quote(target, name),
        table(target),
        clause(target, &trigger.options)?
    )];
    if trigger.mode != TriggerMode::Origin {
        statements.push(mode(target, trigger));
    }
    statements.extend(comment(target, trigger, None));
    Ok(statements)
}

fn create_sqlite(target: &DesignTarget, trigger: &TriggerSpec, when: &str, condition: &str) -> Result<String, String> {
    let body = trigger.action.trim();
    if body.is_empty() {
        return Err("the trigger needs at least one statement".to_owned());
    }
    let separator = if body.ends_with(';') { "" } else { ";" };
    let condition = if condition.is_empty() {
        String::new()
    } else {
        format!(" WHEN {condition}")
    };
    Ok(format!(
        "CREATE TRIGGER {} {when} ON {} FOR EACH ROW{condition} BEGIN {body}{separator} END",
        in_schema(target, &trigger.name),
        quote(target, &target.table)
    ))
}

/// Checks `INSERT OR UPDATE OF a, b` and writes it back with quoted columns.
fn events(target: &DesignTarget, text: &str) -> Result<String, String> {
    let text = fragment(target, text, "The event")?;
    let mut events = Vec::new();
    for event in split_on_or(text) {
        let (verb, rest) = first_word(event);
        let verb = keyword(verb, &["INSERT", "UPDATE", "DELETE", "TRUNCATE"], "The event")?;
        events.push(match first_word(rest) {
            ("", _) => verb.to_owned(),
            (of, columns) if verb == "UPDATE" && of.eq_ignore_ascii_case("OF") && !columns.is_empty() => {
                format!("UPDATE OF {}", table_columns(target, &parse_name_list(columns))?)
            }
            _ => return Err(format!("{event} is not a trigger event")),
        });
    }
    if target.driver == DriverType::SQLite && (events.len() > 1 || events[0] == "TRUNCATE") {
        return Err("a SQLite trigger runs on one of INSERT, UPDATE or DELETE".to_owned());
    }
    Ok(events.join(" OR "))
}

/// The first word, and what follows it without the space between.
fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim();
    text.split_once(char::is_whitespace)
        .map_or((text, ""), |(word, rest)| (word, rest.trim_start()))
}

/// Splits on the word `OR` outside quoted names.
fn split_on_or(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (at, character) in text.char_indices() {
        if character == '"' {
            quoted = !quoted;
        }
        let rest = &text[at..];
        // Bytes, because a column name may put a wide character across the third byte.
        let separates = character.is_whitespace()
            && matches!(rest.trim_start().as_bytes(), [b'O' | b'o', b'R' | b'r', space, ..] if space.is_ascii_whitespace());
        if !quoted && separates && at >= start {
            parts.push(text[start..at].trim());
            start = text.len() - rest.trim_start().len() + 3;
        }
    }
    parts.push(text[start..].trim());
    parts
}

fn drop(target: &DesignTarget, name: &str) -> String {
    if target.driver == DriverType::SQLite {
        return format!("DROP TRIGGER {}", in_schema(target, name));
    }
    format!("DROP TRIGGER {} ON {}", quote(target, name), table(target))
}

fn mode(target: &DesignTarget, trigger: &TriggerSpec) -> String {
    let action = match trigger.mode {
        TriggerMode::Origin => "ENABLE",
        TriggerMode::Disabled => "DISABLE",
        TriggerMode::Replica => "ENABLE REPLICA",
        TriggerMode::Always => "ENABLE ALWAYS",
    };
    format!(
        "ALTER TABLE {} {action} TRIGGER {}",
        table(target),
        quote(target, &trigger.name)
    )
}

fn comment(target: &DesignTarget, trigger: &TriggerSpec, before: Option<&str>) -> Option<String> {
    let object = format!("TRIGGER {} ON {}", quote(target, &trigger.name), table(target));
    comment_statement(&object, before, trigger.comment.as_deref())
}
