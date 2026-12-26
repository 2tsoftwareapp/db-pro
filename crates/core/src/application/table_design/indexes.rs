use super::cascade;
use super::sql_text::{clause, comment_statement, fragment, in_schema, quote, require_name, table};
use crate::domain::connection::DriverType;
use crate::domain::table_design::{ChangeOptions, DesignPlan, DesignTarget, ObjectChange};
use crate::domain::table_properties::IndexSpec;

/// PostgreSQL cuts identifiers at 63 bytes.
const MAX_IDENTIFIER_BYTES: usize = 63;
const REPLACEMENT_SUFFIX: &str = "_new";

pub(super) fn plan(
    target: &DesignTarget,
    change: &ObjectChange<IndexSpec>,
    options: &ChangeOptions,
) -> Result<DesignPlan, String> {
    let concurrently = options.concurrently && target.driver == DriverType::Postgres;
    match change {
        ObjectChange::Create(index) => {
            let mut statements = vec![create(target, index, &index.name, concurrently)?];
            statements.extend(comment(target, index, None));
            Ok(finish(statements, concurrently))
        }
        ObjectChange::Drop(index) => {
            let suffix = if concurrently || target.driver == DriverType::SQLite {
                ""
            } else {
                cascade(options)
            };
            Ok(finish(
                vec![format!("{}{suffix}", drop(target, &index.name, concurrently))],
                concurrently,
            ))
        }
        ObjectChange::Alter { from, to } => alter(target, from, to, concurrently),
    }
}

fn alter(target: &DesignTarget, from: &IndexSpec, to: &IndexSpec, concurrently: bool) -> Result<DesignPlan, String> {
    require_name(&to.name, "Index")?;
    let same_definition = IndexSpec {
        name: from.name.clone(),
        comment: from.comment.clone(),
        ..to.clone()
    } == *from;
    if same_definition && target.driver == DriverType::Postgres {
        let renamed = (from.name != to.name).then(|| rename(target, &from.name, &to.name));
        let statements = renamed.into_iter().chain(comment(target, to, from.comment.as_deref()));
        return Ok(finish(statements.collect(), false));
    }
    if !concurrently {
        let mut statements = vec![drop(target, &from.name, false), create(target, to, &to.name, false)?];
        statements.extend(comment(target, to, None));
        return Ok(finish(statements, false));
    }
    // The old index keeps serving queries until its replacement is ready.
    let building = if from.name == to.name {
        replacement_name(&to.name)
    } else {
        to.name.clone()
    };
    let mut statements = vec![create(target, to, &building, true)?, drop(target, &from.name, true)];
    if building != to.name {
        statements.push(rename(target, &building, &to.name));
    }
    statements.extend(comment(target, to, None));
    Ok(finish(statements, true))
}

fn finish(statements: Vec<String>, concurrently: bool) -> DesignPlan {
    if !concurrently {
        return DesignPlan {
            transactional: statements,
            ..DesignPlan::default()
        };
    }
    DesignPlan {
        standalone: statements,
        notes: vec![
            "Concurrent index statements run outside a transaction. If one fails, the earlier ones stay applied \
             and an invalid index can be left behind."
                .to_owned(),
        ],
        ..DesignPlan::default()
    }
}

fn replacement_name(name: &str) -> String {
    let mut end = name.len().min(MAX_IDENTIFIER_BYTES - REPLACEMENT_SUFFIX.len());
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{REPLACEMENT_SUFFIX}", &name[..end])
}

fn create(target: &DesignTarget, index: &IndexSpec, name: &str, concurrently: bool) -> Result<String, String> {
    require_name(name, "Index")?;
    let unique = if index.unique { "UNIQUE " } else { "" };
    let keys = fragment(target, &index.keys, "The key list")?;
    let predicate = match &index.predicate {
        Some(predicate) => format!(" WHERE {}", fragment(target, predicate, "The predicate")?),
        None => String::new(),
    };
    if target.driver == DriverType::SQLite {
        // SQLite puts the schema on the index and takes a bare table name.
        return Ok(format!(
            "CREATE {unique}INDEX {} ON {} ({keys}){predicate}",
            in_schema(target, name),
            quote(target, &target.table)
        ));
    }
    let method = index.method.trim();
    if method.is_empty() || !method.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("the access method must be a plain name such as btree or gin".to_owned());
    }
    let concurrently = if concurrently { "CONCURRENTLY " } else { "" };
    Ok(format!(
        "CREATE {unique}INDEX {concurrently}{} ON {} USING {method} ({keys}){}{predicate}",
        quote(target, name),
        table(target),
        clause(target, &index.options)?
    ))
}

fn drop(target: &DesignTarget, name: &str, concurrently: bool) -> String {
    // A column dropped in the same batch can have taken the index with it already.
    let concurrently = if concurrently { "CONCURRENTLY IF EXISTS " } else { "" };
    format!("DROP INDEX {concurrently}{}", in_schema(target, name))
}

fn rename(target: &DesignTarget, from: &str, to: &str) -> String {
    format!(
        "ALTER INDEX {} RENAME TO {}",
        in_schema(target, from),
        quote(target, to)
    )
}

fn comment(target: &DesignTarget, index: &IndexSpec, before: Option<&str>) -> Option<String> {
    if target.driver != DriverType::Postgres {
        return None;
    }
    let object = format!("INDEX {}", in_schema(target, &index.name));
    comment_statement(&object, before, index.comment.as_deref())
}
