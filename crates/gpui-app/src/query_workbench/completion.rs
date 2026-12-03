use std::{cell::RefCell, collections::HashSet, rc::Rc};

use db_pro_protocol::UiSchemaSummary;
use gpui_kit::component::input::{CompletionProvider, Rope};
use gpui_kit::{App, Result, Task, Window};
use lsp_types::{CompletionContext, CompletionItem, CompletionResponse};

mod catalog;
mod lexical;

use catalog::{
    MAX_COMPLETIONS, push_columns, push_functions, push_keywords, push_qualified_columns, push_schemas, push_tables,
};
use lexical::{dot_qualifier, floor_char_boundary, identifier_prefix_start, is_in_string_or_comment, last_word};

#[derive(Default)]
pub(super) struct SqlCompletionProvider {
    catalog: RefCell<CompletionCatalog>,
}

#[derive(Default)]
struct CompletionCatalog {
    schema: Option<Rc<UiSchemaSummary>>,
    active_schema: Option<String>,
}

impl SqlCompletionProvider {
    pub(super) fn update(&self, schema: Option<Rc<UiSchemaSummary>>, active_schema: Option<String>) {
        *self.catalog.borrow_mut() = CompletionCatalog { schema, active_schema };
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
        let items = self.complete(
            &source,
            offset,
            trigger.trigger_kind == lsp_types::CompletionTriggerKind::INVOKED,
        );
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        !new_text.is_empty()
    }
}

impl SqlCompletionProvider {
    fn complete(&self, source: &str, cursor: usize, manual: bool) -> Vec<CompletionItem> {
        if is_in_string_or_comment(source, cursor) {
            return Vec::new();
        }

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
                    push_qualified_columns(&mut items, &mut seen, schema, &qualifier, prefix);
                }
            }
        } else if let Some(schema) = catalog.schema.as_ref() {
            match context_word.as_str() {
                "FROM" | "JOIN" | "INTO" | "UPDATE" => {
                    push_tables(&mut items, &mut seen, schema, catalog.active_schema.as_deref(), prefix)
                }
                "SELECT" | "WHERE" | "ON" | "SET" | "BY" | "HAVING" | "RETURNING" => {
                    push_columns(&mut items, &mut seen, schema, catalog.active_schema.as_deref(), prefix)
                }
                _ => {}
            }
        }

        if let Some(schema) = catalog.schema.as_ref() {
            let table_context = matches!(context_word.as_str(), "FROM" | "JOIN" | "INTO" | "UPDATE");
            let column_context = matches!(
                context_word.as_str(),
                "SELECT" | "WHERE" | "ON" | "SET" | "BY" | "HAVING" | "RETURNING"
            );
            if table_context {
                push_schemas(&mut items, &mut seen, schema, prefix);
            } else if !prefix.is_empty() || manual || column_context {
                push_functions(&mut items, &mut seen, schema, catalog.active_schema.as_deref(), prefix);
            }
        }
        if !prefix.is_empty() || manual {
            push_keywords(&mut items, &mut seen, prefix);
        }
        items.truncate(MAX_COMPLETIONS);
        items
    }
}
