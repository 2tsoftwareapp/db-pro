use std::{cell::RefCell, collections::HashSet, rc::Rc};

use db_pro_core::domain::{connection::DriverType, sql_error_fix::KnownSqlNames, sql_functions::sql_function_doc};
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::component::input::{CompletionProvider, Rope, RopeExt};
use gpui_kit::{App, Result, Task, Window};
use lsp_types::{CompletionContext, CompletionItem, CompletionResponse, CompletionTextEdit, Range, TextEdit};

use catalog::{
    extract_statement_refs, push_aliases, push_columns, push_ctes, push_fk_join_suggestions, push_functions,
    push_keywords, push_qualified_columns, push_referenced_columns, push_schemas, push_tables, StatementRefs,
    MAX_COMPLETIONS,
};
use lexical::{
    dot_qualifier, floor_char_boundary as floor_char_boundary_inner, identifier_prefix_start, is_in_string_or_comment,
    last_word,
};

mod catalog;
mod lexical;

#[derive(Default)]
pub(super) struct SqlCompletionProvider {
    catalog: RefCell<CompletionCatalog>,
}

#[derive(Default)]
struct CompletionCatalog {
    schema: Option<Rc<UiSchemaSummary>>,
    active_schema: Option<String>,
    driver: Option<DriverType>,
}

impl SqlCompletionProvider {
    pub(super) fn update(
        &self,
        driver: Option<DriverType>,
        schema: Option<Rc<UiSchemaSummary>>,
        active_schema: Option<String>,
    ) {
        *self.catalog.borrow_mut() = CompletionCatalog {
            schema,
            active_schema,
            driver,
        };
    }
}

pub(super) fn floor_char_boundary(source: &str, offset: usize) -> usize {
    floor_char_boundary_inner(source, offset)
}

pub(super) fn resolve_table_ref(statement: &str, identifier: &str) -> Option<(Option<String>, String)> {
    catalog::resolve_table_ref(statement, identifier)
}

/// Schema names a failed statement could have meant: any table of the active
/// schema, and the columns of the tables the statement reads.
pub(super) fn known_sql_names(provider: &SqlCompletionProvider, statement: &str) -> KnownSqlNames {
    let catalog = provider.catalog.borrow();
    let Some(schema) = catalog.schema.as_ref() else {
        return KnownSqlNames::default();
    };
    let in_active_schema = |name: &str| {
        catalog
            .active_schema
            .as_deref()
            .is_none_or(|active| active.eq_ignore_ascii_case(name))
    };
    let tables = schema.table_details.iter().map(|table| (&table.schema, &table.name));
    let views = schema.views.iter().map(|view| (&view.schema, &view.name));
    let refs = extract_statement_refs(statement);
    let columns = schema.table_details.iter().filter(|table| {
        refs.aliases.iter().any(|alias| {
            alias.table.eq_ignore_ascii_case(&table.name)
                && alias.schema.as_deref().map_or_else(
                    || in_active_schema(&table.schema),
                    |name| name.eq_ignore_ascii_case(&table.schema),
                )
        })
    });
    KnownSqlNames {
        tables: tables
            .chain(views)
            .filter(|(schema, _)| in_active_schema(schema))
            .map(|(_, name)| name.clone())
            .collect(),
        columns: columns
            .flat_map(|table| table.columns.iter().map(|column| column.name.clone()))
            .collect(),
    }
}

impl CompletionProvider for SqlCompletionProvider {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        trigger: CompletionContext,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let source = text.to_string();
        let offset = floor_char_boundary(&source, offset.min(source.len()));
        let mut items = self.complete(
            &source,
            offset,
            trigger.trigger_kind == lsp_types::CompletionTriggerKind::INVOKED,
        );
        // The editor inserts a bare `insert_text` at the caret, so a typed prefix would be
        // duplicated (`AP_IN` + `AP_INVOICES`). Each item must replace the prefix instead.
        let prefix = Range::new(
            text.offset_to_position(identifier_prefix_start(&source[..offset])),
            text.offset_to_position(offset),
        );
        for item in &mut items {
            let new_text = item.insert_text.take().unwrap_or_else(|| item.label.clone());
            item.text_edit = Some(CompletionTextEdit::Edit(TextEdit::new(prefix, new_text)));
        }
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        !new_text.is_empty()
    }
}

impl SqlCompletionProvider {
    pub(super) fn complete(&self, source: &str, cursor: usize, manual: bool) -> Vec<CompletionItem> {
        if is_in_string_or_comment(source, cursor) {
            return Vec::new();
        }

        let statement = current_statement_slice(source, cursor);
        let refs = extract_statement_refs(statement);
        let before = &source[..cursor];
        let prefix_start = identifier_prefix_start(before);
        let prefix = &before[prefix_start..];
        let before_prefix = &before[..prefix_start];
        let context_word = last_word(before_prefix).to_ascii_uppercase();
        let catalog = self.catalog.borrow();
        let mut items = Vec::new();
        let mut seen = HashSet::new();

        if let Some(qualifier) = dot_qualifier(before_prefix) {
            if let Some(schema) = catalog.schema.as_ref() {
                if schema.schemas.iter().any(|name| name.eq_ignore_ascii_case(&qualifier)) {
                    push_tables(&mut items, &mut seen, schema, Some(&qualifier), prefix);
                } else {
                    push_qualified_columns(&mut items, &mut seen, schema, &refs, &qualifier, prefix);
                }
            }
        } else if let Some(schema) = catalog.schema.as_ref() {
            let ctx = CompletionCtx {
                schema,
                active_schema: catalog.active_schema.as_deref(),
                refs: &refs,
                context_word: &context_word,
                prefix,
            };
            push_context_completions(&mut items, &mut seen, &ctx);
        }

        if !prefix.is_empty() || manual {
            push_keywords(&mut items, &mut seen, prefix);
        }
        items.truncate(MAX_COMPLETIONS);
        items
    }

    pub(super) fn table_target_at(
        &self,
        source: &str,
        offset: usize,
    ) -> Option<super::sql_editor_features::TableTarget> {
        let catalog = self.catalog.borrow();
        super::sql_editor_features::resolve_table_target(
            source,
            offset,
            catalog.active_schema.as_deref(),
            catalog.schema.as_deref()?,
        )
    }

    pub(super) fn hover_at(&self, source: &str, offset: usize) -> Option<String> {
        if is_in_string_or_comment(source, floor_char_boundary(source, offset.min(source.len()))) {
            return None;
        }
        let catalog = self.catalog.borrow();
        if let Some(name) = super::sql_editor_features::called_function_at(source, offset) {
            return super::sql_editor_features::function_hover_markdown(
                catalog.schema.as_deref(),
                catalog.active_schema.as_deref(),
                catalog.driver.and_then(|driver| sql_function_doc(driver, &name)),
                &name,
            );
        }
        let target = super::sql_editor_features::resolve_table_target(
            source,
            offset,
            catalog.active_schema.as_deref(),
            catalog.schema.as_deref()?,
        )?;
        super::sql_editor_features::table_hover_markdown(catalog.schema.as_deref()?, &target)
    }
}

struct CompletionCtx<'a> {
    schema: &'a UiSchemaSummary,
    active_schema: Option<&'a str>,
    refs: &'a StatementRefs,
    context_word: &'a str,
    prefix: &'a str,
}

fn push_context_completions(items: &mut Vec<CompletionItem>, seen: &mut HashSet<String>, ctx: &CompletionCtx<'_>) {
    match ctx.context_word {
        "FROM" | "JOIN" | "INTO" | "UPDATE" => {
            if ctx.context_word == "JOIN" {
                push_fk_join_suggestions(items, seen, ctx.schema, ctx.refs, false, ctx.prefix);
            }
            push_ctes(items, seen, ctx.refs, ctx.prefix);
            push_tables(items, seen, ctx.schema, ctx.active_schema, ctx.prefix);
            push_schemas(items, seen, ctx.schema, ctx.prefix);
        }
        "SELECT" | "WHERE" | "ON" | "SET" | "BY" | "HAVING" | "RETURNING" | "AND" | "OR" => {
            if ctx.context_word == "ON" {
                push_fk_join_suggestions(items, seen, ctx.schema, ctx.refs, true, ctx.prefix);
            }
            push_aliases(items, seen, ctx.refs, ctx.prefix);
            push_referenced_columns(items, seen, ctx.schema, ctx.refs, ctx.prefix);
            push_columns(items, seen, ctx.schema, ctx.active_schema, ctx.prefix);
            push_functions(items, seen, ctx.schema, ctx.active_schema, ctx.prefix);
        }
        _ => {
            push_aliases(items, seen, ctx.refs, ctx.prefix);
            push_ctes(items, seen, ctx.refs, ctx.prefix);
            if !ctx.prefix.is_empty() {
                push_referenced_columns(items, seen, ctx.schema, ctx.refs, ctx.prefix);
                push_functions(items, seen, ctx.schema, ctx.active_schema, ctx.prefix);
            }
        }
    }
}

pub(super) fn current_statement_slice(source: &str, cursor: usize) -> &str {
    let before = &source[..cursor];
    let after = &source[cursor..];
    let start = before.rfind(';').map_or(0, |idx| idx + 1);
    let end = after.find(';').map_or(source.len(), |idx| cursor + idx);
    &source[start..end]
}

#[cfg(test)]
#[path = "tests/completion_tests.rs"]
mod tests;
