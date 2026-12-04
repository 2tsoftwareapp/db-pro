//! Lazily created input entities for the data tools panel.

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{searchable_list::SearchableVec, select::SelectState, IndexPath};
use gpui_kit::{App, AppContext as _, Context, Window};

use super::DataToolsPanel;

impl DataToolsPanel {
    pub(super) fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.synth_rows.is_none() {
            self.synth_rows = Some(self.new_input(window, cx, "Rows", "100"));
        }
        if self.synth_seed.is_none() {
            self.synth_seed = Some(self.new_input(window, cx, "Seed", "42"));
        }
        if self.synth_null_pct.is_none() {
            self.synth_null_pct = Some(self.new_input(window, cx, "Null %", "0"));
        }
        if self.import_table.is_none() {
            self.import_table = Some(self.new_input(window, cx, "schema.table", ""));
        }
        if self.import_csv.is_none() {
            self.import_csv = Some(self.new_textarea(window, cx, "Paste CSV content here…"));
        }
        if self.mask_columns.is_none() {
            self.mask_columns = Some(self.new_input(window, cx, "Columns to mask (empty = detect)", ""));
        }
        if self.copy.tables.is_none() {
            self.copy.tables = Some(self.new_input(window, cx, "Tables (comma, schema.table)", ""));
        }
        if self.copy.key_columns.is_none() {
            self.copy.key_columns = Some(self.new_input(window, cx, "Key columns (comma)", ""));
        }
        if self.export_sql_input.is_none() {
            self.export_sql_input = Some(self.new_textarea(window, cx, "SELECT …"));
        }
    }

    fn new_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        placeholder: &'static str,
        initial: &'static str,
    ) -> gpui_kit::Entity<InputState> {
        let state = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder(placeholder);
            if !initial.is_empty() {
                input.set_value(initial, window, cx);
            }
            input
        });
        let subscription = cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.input_subscriptions.push(subscription);
        state
    }

    fn new_textarea(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        placeholder: &'static str,
    ) -> gpui_kit::Entity<TextareaState> {
        // Height is fixed at the render site; no auto-grow, so the two layout
        // directions cannot fight each other.
        let state = cx.new(|cx| TextareaState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.input_subscriptions.push(subscription);
        state
    }

    pub(super) fn input_value(input: &Option<gpui_kit::Entity<InputState>>, cx: &App) -> String {
        input
            .as_ref()
            .map(|state| state.read(cx).value().to_string())
            .unwrap_or_default()
    }

    pub(super) fn textarea_value(input: &Option<gpui_kit::Entity<TextareaState>>, cx: &App) -> String {
        input
            .as_ref()
            .map(|state| state.read(cx).value().to_string())
            .unwrap_or_default()
    }

    /// Qualified `schema.table` options for the synthetic seed target picker.
    pub(super) fn ensure_table_selector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.table_selector.is_some() {
            return;
        }
        let Some(schema) = &self.schema else {
            return;
        };
        if schema.table_details.is_empty() {
            return;
        }
        let options = schema
            .table_details
            .iter()
            .map(|table| {
                if table.schema.is_empty() {
                    table.name.clone()
                } else {
                    format!("{}.{}", table.schema, table.name)
                }
            })
            .collect::<Vec<_>>();
        self.table_selector =
            Some(cx.new(|cx| {
                SelectState::new(SearchableVec::new(options), None::<IndexPath>, window, cx).searchable(true)
            }));
    }

    pub(super) fn selected_table(&self, cx: &App) -> Option<String> {
        self.table_selector.as_ref()?.read(cx).selected_value().cloned()
    }
}
