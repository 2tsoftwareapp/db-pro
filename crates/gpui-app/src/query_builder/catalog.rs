use db_pro_protocol::{UiSchemaColumn, UiSchemaSummary};
use gpui_kit::component::{searchable_list::SearchableVec, select::SelectState, IndexPath};
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

#[derive(Clone, Debug)]
pub(super) struct CatalogChoice {
    pub(super) label: String,
    pub(super) schema: String,
    pub(super) name: String,
}

pub(super) fn choices(schema: &UiSchemaSummary) -> Vec<CatalogChoice> {
    let mut choices = schema
        .table_details
        .iter()
        .map(|table| CatalogChoice {
            label: format!("Table: {}", qualify(&table.schema, &table.name)),
            schema: table.schema.clone(),
            name: table.name.clone(),
        })
        .collect::<Vec<_>>();
    choices.extend(schema.views.iter().map(|view| CatalogChoice {
        label: format!("View: {}", qualify(&view.schema, &view.name)),
        schema: view.schema.clone(),
        name: view.name.clone(),
    }));
    choices
}

pub(super) fn ensure_selector(
    choices: &[CatalogChoice],
    selector: &mut Option<Entity<SelectState<SearchableVec<String>>>>,
    window: &mut Window,
    cx: &mut Context<super::QueryBuilderPanel>,
) {
    if selector.is_some() || choices.is_empty() {
        return;
    }
    let options = choices.iter().map(|choice| choice.label.clone()).collect::<Vec<_>>();
    *selector = Some(
        cx.new(|cx| SelectState::new(SearchableVec::new(options), None::<IndexPath>, window, cx).searchable(true)),
    );
}

pub(super) fn selected_choice(
    choices: &[CatalogChoice],
    selector: &Option<Entity<SelectState<SearchableVec<String>>>>,
    cx: &App,
) -> Option<CatalogChoice> {
    let selected = selector.as_ref()?.read(cx).selected_value()?.clone();
    choices.iter().find(|choice| choice.label == selected).cloned()
}

fn qualify(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        name.to_owned()
    } else {
        format!("{schema}.{name}")
    }
}

/// Columns of the table or view at `table_schema.table_name`, for the
/// tick-to-select list on its table card. Empty when introspection has not
/// reported that relation (e.g. a view without column metadata).
pub(super) fn columns_for<'schema>(
    schema: &'schema UiSchemaSummary,
    table_schema: &str,
    table_name: &str,
) -> &'schema [UiSchemaColumn] {
    schema
        .table_details
        .iter()
        .find(|table| table.name == table_name && (table_schema.is_empty() || table.schema == table_schema))
        .map(|table| table.columns.as_slice())
        .unwrap_or(&[])
}
