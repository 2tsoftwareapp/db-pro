use std::rc::Rc;

use db_pro_core::domain::sql_functions::SqlFunctionDoc;
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::component::input::{DefinitionProvider, HoverProvider, Rope};
use gpui_kit::{App, Result, Task, Window};
use lsp_types::{Hover, HoverContents, LocationLink, MarkupContent, MarkupKind, Position, Range, Uri};

use super::completion::{current_statement_slice, floor_char_boundary, resolve_table_ref, SqlCompletionProvider};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TableTarget {
    pub(super) schema: String,
    pub(super) name: String,
}

pub(super) fn identifier_at_offset(source: &str, offset: usize) -> Option<(usize, usize, String)> {
    if source.is_empty() {
        return None;
    }
    let offset = floor_char_boundary(source, offset.min(source.len()));
    let is_ident = |ch: char| ch.is_alphanumeric() || ch == '_' || ch == '$';
    let mut start = offset;
    while start > 0 {
        let previous = source[..start].char_indices().next_back()?;
        if !is_ident(previous.1) {
            break;
        }
        start = previous.0;
    }
    let mut end = offset;
    while end < source.len() {
        let ch = source[end..].chars().next()?;
        if !is_ident(ch) {
            break;
        }
        end += ch.len_utf8();
    }
    (start < end).then(|| (start, end, source[start..end].to_owned()))
}

pub(super) fn resolve_table_target(
    source: &str,
    offset: usize,
    active_schema: Option<&str>,
    schema: &UiSchemaSummary,
) -> Option<TableTarget> {
    let (_, _, ident) = identifier_at_offset(source, offset)?;
    if let Some((alias_schema, alias_table)) = resolve_table_ref(current_statement_slice(source, offset), &ident) {
        return resolve_object(schema, alias_schema.as_deref(), &alias_table, active_schema);
    }

    let before = &source[..floor_char_boundary(source, offset.min(source.len()))];
    let qualifier = before
        .trim_end()
        .strip_suffix('.')
        .and_then(|before_dot| {
            before_dot
                .rsplit(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '$'))
                .next()
        })
        .filter(|name| !name.is_empty());
    resolve_object(schema, qualifier, &ident, active_schema)
}

fn resolve_object(
    catalog: &UiSchemaSummary,
    schema_name: Option<&str>,
    object_name: &str,
    active_schema: Option<&str>,
) -> Option<TableTarget> {
    let mut candidates = catalog
        .table_details
        .iter()
        .filter(|table| {
            table.name.eq_ignore_ascii_case(object_name)
                && schema_name.is_none_or(|name| table.schema.eq_ignore_ascii_case(name))
        })
        .map(|table| TableTarget {
            schema: table.schema.clone(),
            name: table.name.clone(),
        })
        .chain(
            catalog
                .views
                .iter()
                .filter(|view| {
                    view.name.eq_ignore_ascii_case(object_name)
                        && schema_name.is_none_or(|name| view.schema.eq_ignore_ascii_case(name))
                })
                .map(|view| TableTarget {
                    schema: view.schema.clone(),
                    name: view.name.clone(),
                }),
        )
        .collect::<Vec<_>>();
    // The active schema wins when it has a match; otherwise any unique match does.
    if let Some(active_schema) = active_schema {
        let in_active_schema = candidates
            .iter()
            .filter(|target| target.schema.eq_ignore_ascii_case(active_schema))
            .cloned()
            .collect::<Vec<_>>();
        if !in_active_schema.is_empty() {
            candidates = in_active_schema;
        }
    }
    (candidates.len() == 1).then(|| candidates.remove(0))
}

pub(super) fn table_hover_markdown(schema: &UiSchemaSummary, target: &TableTarget) -> Option<String> {
    if let Some(table) = schema.table_details.iter().find(|table| {
        table.schema.eq_ignore_ascii_case(&target.schema) && table.name.eq_ignore_ascii_case(&target.name)
    }) {
        let mut markdown = format!("**Table**\n\n`{}.{}`", table.schema, table.name);
        if !table.columns.is_empty() {
            markdown.push_str("\n\n| Column | Type | Flags |\n|---|---|---|");
            for column in table.columns.iter().take(25) {
                let mut flags = Vec::new();
                if column.is_primary_key {
                    flags.push("PK");
                }
                flags.push(if column.nullable { "NULL" } else { "NOT NULL" });
                markdown.push_str(&format!(
                    "\n| `{}` | `{}` | {} |",
                    column.name,
                    column.data_type,
                    flags.join(", ")
                ));
            }
            if table.columns.len() > 25 {
                markdown.push_str(&format!("\n\n…{} more", table.columns.len() - 25));
            }
        }
        return Some(markdown);
    }
    schema
        .views
        .iter()
        .any(|view| view.schema.eq_ignore_ascii_case(&target.schema) && view.name.eq_ignore_ascii_case(&target.name))
        .then(|| format!("**View**\n\n`{}.{}`", target.schema, target.name))
}

/// Name of the function call under `offset`: an identifier directly followed by `(`.
pub(super) fn called_function_at(source: &str, offset: usize) -> Option<String> {
    let (_, end, name) = identifier_at_offset(source, offset)?;
    source[end..].trim_start().starts_with('(').then_some(name)
}

/// Hover card for a call. A routine of the open schema wins over the built-in
/// reference, because it is what the engine would run first by name.
pub(super) fn function_hover_markdown(
    schema: Option<&UiSchemaSummary>,
    active_schema: Option<&str>,
    built_in: Option<&SqlFunctionDoc>,
    name: &str,
) -> Option<String> {
    let routine = schema.and_then(|schema| {
        schema.functions.iter().find(|function| {
            function.name.eq_ignore_ascii_case(name)
                && active_schema.is_none_or(|active| function.schema.eq_ignore_ascii_case(active))
        })
    });
    if let Some(routine) = routine {
        let returns = if routine.data_type.trim().is_empty() {
            String::new()
        } else {
            format!(" → `{}`", routine.data_type)
        };
        let mut facts = vec![routine.routine_type.to_lowercase()];
        facts.extend(
            [&routine.language, &routine.volatility]
                .into_iter()
                .filter(|fact| !fact.trim().is_empty())
                .map(|fact| fact.to_lowercase()),
        );
        return Some(format!(
            "`{}.{}({})`{returns}\n\n{}",
            routine.schema,
            routine.name,
            routine.identity_arguments,
            facts.join(" · ")
        ));
    }
    built_in.map(|doc| format!("`{}` → `{}`\n\n{}", doc.signature, doc.returns, doc.summary))
}

pub(super) fn table_target_uri(target: &TableTarget) -> Uri {
    format!(
        "dbpro://table/{}/{}",
        encode_component(&target.schema),
        encode_component(&target.name)
    )
    .parse()
    .expect("fixed dbpro URI scheme is valid")
}

pub(super) fn table_target_from_uri(uri: &Uri) -> Option<TableTarget> {
    let mut segments = uri.as_str().strip_prefix("dbpro://table/")?.split('/');
    Some(TableTarget {
        schema: decode_component(segments.next()?)?,
        name: decode_component(segments.next()?)?,
    })
}

fn encode_component(value: &str) -> String {
    value.as_bytes().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn decode_component(value: &str) -> Option<String> {
    if !value.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16).ok())
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
}

#[derive(Clone)]
pub(super) struct SqlHoverProvider {
    completion: Rc<SqlCompletionProvider>,
}

impl SqlHoverProvider {
    pub(super) fn new(completion: Rc<SqlCompletionProvider>) -> Self {
        Self { completion }
    }
}

impl HoverProvider for SqlHoverProvider {
    fn hover(&self, text: &Rope, offset: usize, _: &mut Window, _: &mut App) -> Task<Result<Option<Hover>>> {
        let markdown = self.completion.hover_at(&text.to_string(), offset);
        Task::ready(Ok(markdown.map(|value| Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value,
            }),
            range: None,
        })))
    }
}

#[derive(Clone)]
pub(super) struct SqlDefinitionProvider {
    completion: Rc<SqlCompletionProvider>,
}

impl SqlDefinitionProvider {
    pub(super) fn new(completion: Rc<SqlCompletionProvider>) -> Self {
        Self { completion }
    }
}

impl DefinitionProvider for SqlDefinitionProvider {
    fn definitions(&self, text: &Rope, offset: usize, _: &mut Window, _: &mut App) -> Task<Result<Vec<LocationLink>>> {
        let links = self
            .completion
            .table_target_at(&text.to_string(), offset)
            .map(|target| {
                let zero = Position::new(0, 0);
                vec![LocationLink {
                    origin_selection_range: None,
                    target_uri: table_target_uri(&target),
                    target_range: Range::new(zero, zero),
                    target_selection_range: Range::new(zero, zero),
                }]
            })
            .unwrap_or_default();
        Task::ready(Ok(links))
    }
}

#[cfg(test)]
#[path = "tests/sql_editor_features_tests.rs"]
mod tests;
