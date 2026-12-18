//! Conservative hints for flat SELECTs. Never copy SQL fragments into DDL.
use super::{tokenize_sql, Candidate, DriverType, SqlSyntaxDialect, SqlTokenKind};

pub(super) fn tokens(sql: &str, driver: DriverType) -> Vec<String> {
    let mut result = Vec::new();
    let mut previous = "";
    for token in tokenize_sql(sql, SqlSyntaxDialect::from_driver(driver)) {
        let raw = &sql[token.range.0..token.range.1];
        let word = match token.kind {
            SqlTokenKind::Whitespace | SqlTokenKind::Comment => continue,
            SqlTokenKind::Number if matches!(previous, "$" | "?") => continue,
            SqlTokenKind::Number | SqlTokenKind::String | SqlTokenKind::DollarQuote => "?".into(),
            _ if raw == "$" => "?".into(),
            _ if raw.starts_with(['"', '`', '[']) => raw.to_owned(),
            _ => raw.to_ascii_lowercase(),
        };
        result.push(word);
        previous = raw;
    }
    if result.last().is_some_and(|word| word == ";") {
        result.pop();
    }
    result
}

fn ident(raw: &str) -> Option<String> {
    if let Some(name) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Some(name.replace("\"\"", "\""));
    }
    if raw.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && !matches!(
            raw,
            "and"
                | "or"
                | "on"
                | "as"
                | "where"
                | "order"
                | "by"
                | "group"
                | "limit"
                | "offset"
                | "join"
                | "left"
                | "right"
                | "inner"
                | "full"
                | "outer"
                | "cross"
                | "is"
                | "null"
                | "true"
                | "false"
                | "not"
                | "asc"
                | "desc"
                | "having"
                | "from"
        )
    {
        return Some(raw.to_owned());
    }
    None
}

struct Relation {
    alias: String,
    key: Candidate,
    range: Vec<String>,
    projected: Vec<String>,
}

fn relation(words: &[String]) -> Option<Relation> {
    let mut table = ident(words.first()?)?;
    let mut schema = String::new();
    let mut pos = 1;
    if words.get(pos)? == "." {
        schema = table;
        table = ident(words.get(2)?)?;
        pos = 3;
    }
    if words.get(pos).is_some_and(|w| w == "as") {
        pos += 1;
    }
    let alias = words
        .get(pos)
        .and_then(|word| ident(word))
        .unwrap_or_else(|| table.clone());
    Some(Relation {
        alias,
        key: Candidate {
            schema,
            table,
            columns: vec![],
            include: vec![],
            null_filter: None,
        },
        range: vec![],
        projected: vec![],
    })
}

fn add_column(list: &mut Vec<String>, name: String) {
    if !list.contains(&name) {
        list.push(name);
    }
}

fn record(rel: &mut Relation, name: String, clause: &str, before: &str, next: &[String], allow_partial: bool) {
    let after = next.first().map(String::as_str).unwrap_or("");
    match clause {
        "select" if matches!(after, "," | "from") && rel.projected.len() < 2 => add_column(&mut rel.projected, name),
        "order" if matches!(after, "" | "," | "asc" | "desc" | "limit" | "offset") => add_column(&mut rel.range, name),
        "where" | "on" if before == "=" || matches!(after, "=" | "in") => add_column(&mut rel.key.columns, name),
        "where" | "on" if matches!(after, "<" | ">" | "<=" | ">=" | "between") => add_column(&mut rel.range, name),
        "where" if after == "is" && next.get(1).is_some_and(|s| s == "null") => {
            if allow_partial {
                rel.key.null_filter = Some(name);
            } else {
                add_column(&mut rel.key.columns, name);
            }
        }
        _ => {}
    }
}

fn extract(words: &[String], relations: &mut [Relation]) {
    let mut clause = "";
    let partial = !words.iter().any(|w| matches!(w.as_str(), "or" | "not"));
    for (pos, word) in words.iter().enumerate() {
        if matches!(
            word.as_str(),
            "select" | "on" | "where" | "order" | "from" | "join" | "group" | "limit" | "having"
        ) {
            clause = word;
            continue;
        }
        let Some(name) = ident(word) else {
            continue;
        };
        let mut start = pos;
        let index = if pos >= 2 && words[pos - 1] == "." {
            start -= 2;
            let qualifier = ident(&words[start]);
            relations.iter().position(|r| Some(&r.alias) == qualifier.as_ref())
        } else {
            (relations.len() == 1).then_some(0)
        };
        let Some(index) = index else {
            continue;
        };
        let before = start.checked_sub(1).map(|i| words[i].as_str()).unwrap_or("");
        if words.get(pos + 1).is_some_and(|w| w == "." || w == "(") {
            continue;
        }
        record(&mut relations[index], name, clause, before, &words[pos + 1..], partial);
    }
}

pub fn candidates(sql: &str, driver: DriverType) -> Vec<Candidate> {
    extract_candidates(sql, driver, |_| true)
}

pub fn sqlite_scan_candidates(sql: &str, scans: &[&str]) -> Vec<Candidate> {
    extract_candidates(sql, DriverType::SQLite, |alias| {
        scans.iter().any(|name| name.eq_ignore_ascii_case(alias))
    })
}

fn extract_candidates(sql: &str, driver: DriverType, include: impl Fn(&str) -> bool) -> Vec<Candidate> {
    let words = tokens(sql, driver);
    if words.iter().filter(|word| word.as_str() == "select").count() != 1 {
        return vec![];
    }
    let mut relations: Vec<_> = words
        .iter()
        .enumerate()
        .filter(|(_, w)| matches!(w.as_str(), "from" | "join"))
        .filter_map(|(i, _)| relation(&words[i + 1..]))
        .take(8)
        .collect();
    extract(&words, &mut relations);
    let mut keys = Vec::new();
    for rel in relations.into_iter().filter(|rel| include(&rel.alias)) {
        let mut key = rel.key;
        for name in rel.range {
            add_column(&mut key.columns, name);
        }
        if key.columns.is_empty() {
            if let Some(name) = key.null_filter.take() {
                key.columns.push(name);
            }
        }
        if driver == DriverType::Postgres {
            key.include = rel
                .projected
                .into_iter()
                .filter(|name| !key.columns.contains(name))
                .collect();
        }
        if !key.columns.is_empty() && key.columns.len() <= 6 && !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

#[cfg(test)]
#[path = "tests/index_predicates_tests.rs"]
mod tests;
