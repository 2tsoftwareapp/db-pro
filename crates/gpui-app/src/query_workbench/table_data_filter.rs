use db_pro_protocol::{UiCell, UiSchemaColumn, UiTableDataFilter, UiTableFilterOperator};
use gpui_kit::component::{input::InputState, searchable_list::SearchableVec, select::SelectState};
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::QueryWorkbench;

const FILTER_OPERATORS: [(&str, UiTableFilterOperator); 11] = [
    ("=", UiTableFilterOperator::Equals),
    ("!=", UiTableFilterOperator::NotEquals),
    ("contains", UiTableFilterOperator::Contains),
    ("starts with", UiTableFilterOperator::StartsWith),
    ("ends with", UiTableFilterOperator::EndsWith),
    (">", UiTableFilterOperator::GreaterThan),
    (">=", UiTableFilterOperator::GreaterThanOrEqual),
    ("<", UiTableFilterOperator::LessThan),
    ("<=", UiTableFilterOperator::LessThanOrEqual),
    ("IS NULL", UiTableFilterOperator::IsNull),
    ("IS NOT NULL", UiTableFilterOperator::IsNotNull),
];

pub(super) fn operator_label(op: &UiTableFilterOperator) -> &'static str {
    FILTER_OPERATORS
        .iter()
        .find(|(_, candidate)| candidate == op)
        .map_or("contains", |(label, _)| *label)
}

fn operator_from_label(label: &str) -> UiTableFilterOperator {
    FILTER_OPERATORS
        .iter()
        .find(|(candidate, _)| *candidate == label)
        .map_or(UiTableFilterOperator::Equals, |(_, op)| op.clone())
}

pub(super) fn operator_needs_value(op: &UiTableFilterOperator) -> bool {
    !matches!(op, UiTableFilterOperator::IsNull | UiTableFilterOperator::IsNotNull)
}

pub(super) struct TableDataFilterState {
    columns: Vec<UiSchemaColumn>,
    selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    operator_selector: Entity<SelectState<SearchableVec<String>>>,
    input: Entity<InputState>,
    applied: Vec<UiTableDataFilter>,
}

impl TableDataFilterState {
    pub(super) fn new(columns: &[UiSchemaColumn], window: &mut Window, cx: &mut Context<QueryWorkbench>) -> Self {
        let columns = columns.to_vec();
        let selector = (!columns.is_empty()).then(|| {
            let names = columns.iter().map(|column| column.name.clone()).collect::<Vec<_>>();
            cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(names),
                    Some(gpui_kit::component::IndexPath::new(0)),
                    window,
                    cx,
                )
                .searchable(true)
            })
        });
        let op_labels = FILTER_OPERATORS
            .iter()
            .map(|(label, _)| (*label).to_owned())
            .collect::<Vec<_>>();
        let operator_selector = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(op_labels),
                Some(gpui_kit::component::IndexPath::new(0)),
                window,
                cx,
            )
        });
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter value…"));
        Self {
            columns,
            selector,
            operator_selector,
            input,
            applied: Vec::new(),
        }
    }

    pub(super) fn selector(&self) -> Option<&Entity<SelectState<SearchableVec<String>>>> {
        self.selector.as_ref()
    }

    /// Picks `column` in the filter bar and puts the caret in the value field.
    pub(super) fn focus_column(&self, column: &str, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        if let Some(selector) = &self.selector {
            selector.update(cx, |selector, cx| {
                selector.set_selected_value(&column.to_owned(), window, cx);
            });
        }
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(super) fn operator_selector(&self) -> &Entity<SelectState<SearchableVec<String>>> {
        &self.operator_selector
    }

    pub(super) fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub(super) fn selected_operator(&self, cx: &App) -> UiTableFilterOperator {
        self.operator_selector
            .read(cx)
            .selected_value()
            .map(|s| operator_from_label(s))
            .unwrap_or(UiTableFilterOperator::Equals)
    }

    pub(super) fn can_apply(&self, cx: &App) -> bool {
        if self.selected_column(cx).is_none() {
            return false;
        }
        let op = self.selected_operator(cx);
        !operator_needs_value(&op) || !self.input.read(cx).value().trim().is_empty()
    }

    pub(super) fn applied(&self) -> &[UiTableDataFilter] {
        &self.applied
    }

    pub(super) fn build_filter(&self, cx: &App) -> Option<UiTableDataFilter> {
        let column = self.selected_column(cx)?;
        let operator = self.selected_operator(cx);
        let value = if operator_needs_value(&operator) {
            let v = self.input.read(cx).value().to_string();
            if v.trim().is_empty() {
                return None;
            }
            v
        } else {
            String::new()
        };
        Some(UiTableDataFilter {
            column: column.name.clone(),
            data_type: column.data_type.clone(),
            operator,
            value,
        })
    }

    pub(super) fn push_applied(&mut self, filter: UiTableDataFilter) {
        if let Some(existing) = self
            .applied
            .iter_mut()
            .find(|f| f.column == filter.column && f.operator == filter.operator)
        {
            *existing = filter;
        } else {
            self.applied.push(filter);
        }
    }

    pub(super) fn remove_applied(&mut self, index: usize) -> bool {
        if index < self.applied.len() {
            self.applied.remove(index);
            true
        } else {
            false
        }
    }

    pub(super) fn clear(&mut self, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        self.applied.clear();
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn selected_column(&self, cx: &App) -> Option<&UiSchemaColumn> {
        let name = self.selector.as_ref()?.read(cx).selected_value()?;
        self.columns.iter().find(|column| column.name == *name)
    }
}

impl QueryWorkbench {
    pub(super) fn filter_table_preview_by_selected_value(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some((row, column)) = preview.edit.selected_cell() else {
            return;
        };
        let Some(column_meta) = preview.result.as_ref().and_then(|result| result.columns.get(column)) else {
            return;
        };
        let Some(cell) = preview
            .result
            .as_ref()
            .and_then(|result| result.rows.get(row))
            .and_then(|cells| cells.get(column))
        else {
            return;
        };
        let (operator, value) = if *cell == UiCell::Null {
            (UiTableFilterOperator::IsNull, String::new())
        } else {
            (
                UiTableFilterOperator::Equals,
                super::table_data_preview::preview_cell_text(cell),
            )
        };
        preview.filter.push_applied(UiTableDataFilter {
            column: column_meta.name.clone(),
            data_type: column_meta.data_type.clone(),
            operator,
            value,
        });
        preview.offset = 0;
        self.load_table_preview_page();
    }

    pub(super) fn apply_table_preview_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some(filter) = preview.filter.build_filter(cx) else {
            return;
        };
        preview.filter.push_applied(filter);
        preview
            .filter
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        preview.offset = 0;
        self.load_table_preview_page();
    }

    pub(super) fn remove_table_preview_filter(&mut self, index: usize) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.filter.remove_applied(index) {
            preview.offset = 0;
            self.load_table_preview_page();
        }
    }

    pub(super) fn clear_table_preview_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let had_filter = !preview.filter.applied().is_empty();
        preview.filter.clear(window, cx);
        if had_filter {
            preview.offset = 0;
            self.load_table_preview_page();
        }
    }
}
