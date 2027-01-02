//! State of the grid's WHERE and ORDER BY boxes.

use crate::app::notifications::FeedbackLevel;
use db_pro_core::application::driver_type_from_name;
use db_pro_protocol::{UiCell, UiRowCondition, UiSchemaColumn, UiTableColumn, UiTableDataSort};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::list::ListState;
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

use super::row_filter::{
    column_text, equals_text, order_text, parse_order, parse_where, with_predicate, FilterColumn, FilterError,
    FilterSchema,
};
use super::row_filter_list::{FilterBox, FilterSuggestions};
use super::QueryWorkbench;

pub(super) struct TableDataFilterState {
    schema: FilterSchema,
    /// Primary key columns, which settle the order of rows the user left unordered.
    key_columns: Vec<String>,
    pub(super) where_input: Entity<InputState>,
    pub(super) where_list: Entity<ListState<FilterSuggestions>>,
    pub(super) order_input: Entity<InputState>,
    pub(super) order_list: Entity<ListState<FilterSuggestions>>,
    /// The filter behind the rows on screen; the box can already hold newer text.
    applied_where: String,
    condition: Option<UiRowCondition>,
    sorts: Vec<UiTableDataSort>,
    pub(super) error: Option<(FilterBox, FilterError)>,
    _subscriptions: [Subscription; 2],
}

impl TableDataFilterState {
    pub(super) fn new(
        driver: &str,
        table: &str,
        columns: &[UiSchemaColumn],
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) -> Self {
        let schema = FilterSchema {
            driver: driver_type_from_name(driver),
            columns: columns
                .iter()
                .map(|column| FilterColumn {
                    name: column.name.clone(),
                    data_type: column.data_type.clone(),
                    enum_labels: Vec::new(),
                })
                .collect(),
        };
        let where_input = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. status = 'paid' AND total > 100"));
        let key_columns: Vec<String> = columns
            .iter()
            .filter(|column| column.is_primary_key)
            .map(|column| column.name.clone())
            .collect();
        let order_hint = if key_columns.is_empty() {
            "e.g. created_at DESC".to_owned()
        } else {
            format!("{} (default)", key_columns.join(", "))
        };
        let order_input = cx.new(|cx| InputState::new(window, cx).placeholder(order_hint));
        let mut suggestions = |filter_box, input: &Entity<InputState>| {
            let delegate = FilterSuggestions::new(filter_box, input.clone(), schema.clone(), table.to_owned());
            cx.new(|cx| ListState::new(delegate, window, cx))
        };
        let where_list = suggestions(FilterBox::Where, &where_input);
        let order_list = suggestions(FilterBox::OrderBy, &order_input);
        let subscriptions = [&where_input, &order_input]
            .map(|input| cx.subscribe_in(input, window, QueryWorkbench::on_table_filter_input_event));
        Self {
            schema,
            key_columns,
            where_input,
            where_list,
            order_input,
            order_list,
            applied_where: String::new(),
            condition: None,
            sorts: Vec::new(),
            error: None,
            _subscriptions: subscriptions,
        }
    }

    /// The loaded table structure also knows enum labels and columns the explorer lacked.
    pub(super) fn set_columns(&mut self, columns: &[UiTableColumn], cx: &mut App) {
        self.schema.columns = columns
            .iter()
            .map(|column| FilterColumn {
                name: column.name.clone(),
                data_type: column.data_type.clone(),
                enum_labels: column.enum_labels.clone(),
            })
            .collect();
        for list in [&self.where_list, &self.order_list] {
            let schema = self.schema.clone();
            list.update(cx, |list, _| list.delegate_mut().set_schema(schema));
        }
    }

    pub(super) fn condition(&self) -> Option<&UiRowCondition> {
        self.condition.as_ref()
    }

    pub(super) fn applied_where(&self) -> &str {
        &self.applied_where
    }

    pub(super) fn sorts(&self) -> &[UiTableDataSort] {
        &self.sorts
    }

    /// The order rows are loaded in. Without the key as the last word, a database may give
    /// the same row on two pages, or move a row away after an edit.
    pub(super) fn load_order(&self) -> Vec<UiTableDataSort> {
        settled_order(&self.sorts, &self.key_columns)
    }

    /// Whether the boxes hold text that is not behind the rows on screen.
    pub(super) fn has_unapplied_text(&self, cx: &App) -> bool {
        self.where_input.read(cx).value().trim() != self.applied_where
            || parse_order(&self.schema, &self.order_input.read(cx).value()).as_deref() != Ok(&self.sorts)
    }

    /// Reads both boxes. On an error nothing changes but the message.
    fn apply(&mut self, cx: &App) -> bool {
        let where_text = self.where_input.read(cx).value().trim().to_owned();
        let order = self.order_input.read(cx).value().to_string();
        let condition = match parse_where(&self.schema, &where_text) {
            Ok(condition) => condition,
            Err(error) => {
                self.error = Some((FilterBox::Where, error));
                return false;
            }
        };
        match parse_order(&self.schema, &order) {
            Ok(sorts) => self.sorts = sorts,
            Err(error) => {
                self.error = Some((FilterBox::OrderBy, error));
                return false;
            }
        }
        self.condition = condition;
        self.applied_where = where_text;
        self.error = None;
        true
    }

    /// Starts the tab with a filter already in place.
    pub(super) fn open_with(&mut self, filter: &str, window: &mut Window, cx: &mut App) {
        self.set_where_text(filter, window, cx);
        self.apply(cx);
    }

    fn set_where_text(&self, text: &str, window: &mut Window, cx: &mut App) {
        self.where_input
            .update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
    }

    fn set_order_text(&self, text: &str, window: &mut Window, cx: &mut App) {
        self.order_input
            .update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
    }

    /// Starts a condition on `column` after the filter already in the box.
    pub(super) fn focus_column(&self, column: &str, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        let text = self.where_input.read(cx).value().trim().to_owned();
        let text = column_filter_prefix(&self.schema, &text, column);
        let end = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
        self.where_input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.set_cursor_position(gpui_kit::component::input::Position::new(0, end), window, cx);
        });
    }

    fn column(&self, name: &str) -> Option<&FilterColumn> {
        self.schema.column(name, true)
    }
}

fn column_filter_prefix(schema: &FilterSchema, text: &str, column: &str) -> String {
    let predicate = format!("{} ", column_text(column));
    with_predicate(schema, text, &predicate)
}

fn settled_order(sorts: &[UiTableDataSort], key_columns: &[String]) -> Vec<UiTableDataSort> {
    let missing = key_columns
        .iter()
        .filter(|key| !sorts.iter().any(|sort| sort.column == **key));
    let missing = missing.map(|column| UiTableDataSort {
        column: column.clone(),
        descending: false,
    });
    sorts.iter().cloned().chain(missing).collect()
}

/// The sort after clicking a header: that column alone, as the box then shows.
fn header_sort(sort: Option<UiTableDataSort>) -> String {
    order_text(&sort.into_iter().collect::<Vec<_>>())
}

impl QueryWorkbench {
    fn on_table_filter_input_event(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => self.apply_table_preview_filter(cx),
            InputEvent::Change => {
                if let Some(preview) = &mut self.table_preview {
                    preview.filter.error = None;
                }
                cx.notify();
            }
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    pub(super) fn apply_table_preview_filter(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.edit.blocks_reload() {
            if preview.edit.has_open_draft() {
                self.push_toast(
                    FeedbackLevel::Info,
                    "Finish editing first",
                    "Save or cancel the open edit.",
                );
                cx.notify();
            }
            return;
        }
        let previous_condition = preview.filter.condition().cloned();
        if preview.filter.apply(cx) {
            if preview.filter.condition() != previous_condition.as_ref() {
                preview.cached_total = None;
            }
            preview.offset = 0;
            self.load_table_preview_page();
        }
        cx.notify();
    }

    /// Replaces the filter text and reloads the rows.
    pub(super) fn set_table_preview_filter(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = &self.table_preview {
            preview.filter.set_where_text(text, window, cx);
        }
        self.apply_table_preview_filter(cx);
    }

    pub(super) fn clear_table_preview_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_table_preview_filter("", window, cx);
    }

    pub(super) fn focus_table_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = &self.table_preview {
            preview
                .filter
                .where_input
                .update(cx, |input, cx| input.focus(window, cx));
        }
    }

    pub(super) fn sort_table_preview(
        &mut self,
        sort: Option<UiTableDataSort>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(preview) = &self.table_preview {
            preview.filter.set_order_text(&header_sort(sort), window, cx);
        }
        self.apply_table_preview_filter(cx);
    }

    pub(super) fn filter_table_preview_by_selected_value(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &self.table_preview else {
            return;
        };
        let selected = preview.edit.selected_cell().and_then(|(row, column)| {
            let result = preview.result.as_ref()?;
            Some((result.columns.get(column)?, result.rows.get(row)?.get(column)?))
        });
        let Some((column, cell)) = selected else {
            return;
        };
        let Some(column) = preview.filter.column(&column.name) else {
            return;
        };
        let value = match cell {
            UiCell::Null => None,
            _ if cell.is_truncated() => return,
            cell => Some(super::table_data_preview::preview_cell_text(cell)),
        };
        let predicate = equals_text(column, value.as_deref());
        let text = with_predicate(&preview.filter.schema, preview.filter.applied_where(), &predicate);
        self.set_table_preview_filter(&text, window, cx);
    }

    /// Puts the unsupported filter into a query tab, where any SQL is allowed.
    pub(super) fn open_table_filter_as_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &self.table_preview else {
            return;
        };
        let dialect = db_pro_core::application::DriverDialect::from_name(&self.connection.driver);
        let target = db_pro_core::application::sql_builder::qualify(&dialect, &preview.schema, &preview.table);
        let filter = preview.filter.where_input.read(cx).value().trim().to_owned();
        let order = preview.filter.order_input.read(cx).value().trim().to_owned();
        let mut sql = format!("SELECT *\nFROM {target}");
        if !filter.is_empty() {
            sql.push_str(&format!("\nWHERE {filter}"));
        }
        if !order.is_empty() {
            sql.push_str(&format!("\nORDER BY {order}"));
        }
        sql.push(';');
        self.open_sql(&sql, window, cx);
    }
}

#[cfg(test)]
#[path = "tests/table_data_filter_tests.rs"]
mod tests;
