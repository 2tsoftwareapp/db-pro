use db_pro_protocol::{UiSchemaColumn, UiTableDataFilter, UiTableFilterOperator};
use gpui_kit::component::{input::InputState, searchable_list::SearchableVec, select::SelectState};
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::QueryWorkbench;

pub(super) struct TableDataFilterState {
    columns: Vec<UiSchemaColumn>,
    selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    input: Entity<InputState>,
    applied: Option<UiTableDataFilter>,
}

impl TableDataFilterState {
    pub(super) fn new(columns: &[UiSchemaColumn], window: &mut Window, cx: &mut Context<QueryWorkbench>) -> Self {
        let columns = columns
            .iter()
            .filter(|column| is_text_type(&column.data_type))
            .cloned()
            .collect::<Vec<_>>();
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
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Contains text"));
        Self {
            columns,
            selector,
            input,
            applied: None,
        }
    }

    pub(super) fn selector(&self) -> Option<&Entity<SelectState<SearchableVec<String>>>> {
        self.selector.as_ref()
    }

    pub(super) fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub(super) fn can_apply(&self, cx: &App) -> bool {
        self.selected_column(cx).is_some() && !self.input.read(cx).value().trim().is_empty()
    }

    pub(super) fn applied(&self) -> Option<&UiTableDataFilter> {
        self.applied.as_ref()
    }

    pub(super) fn build_filter(&self, cx: &App) -> Option<UiTableDataFilter> {
        let column = self.selected_column(cx)?;
        let value = self.input.read(cx).value().to_string();
        (!value.trim().is_empty()).then(|| UiTableDataFilter {
            column: column.name.clone(),
            data_type: column.data_type.clone(),
            operator: UiTableFilterOperator::Contains,
            value,
        })
    }

    pub(super) fn set_applied(&mut self, filter: Option<UiTableDataFilter>) {
        self.applied = filter;
    }

    pub(super) fn clear(&mut self, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        self.applied = None;
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn selected_column(&self, cx: &App) -> Option<&UiSchemaColumn> {
        let name = self.selector.as_ref()?.read(cx).selected_value()?;
        self.columns.iter().find(|column| column.name == *name)
    }
}

fn is_text_type(data_type: &str) -> bool {
    let normalized = data_type.to_ascii_lowercase();
    ["char", "text", "clob", "string"]
        .iter()
        .any(|kind| normalized.contains(kind))
}

impl QueryWorkbench {
    pub(super) fn apply_table_preview_filter(&mut self, cx: &App) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some(filter) = preview.filter.build_filter(cx) else {
            return;
        };
        preview.filter.set_applied(Some(filter));
        preview.offset = 0;
        self.load_table_preview_page();
    }

    pub(super) fn clear_table_preview_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let had_filter = preview.filter.applied().is_some();
        preview.filter.clear(window, cx);
        if had_filter {
            preview.offset = 0;
            self.load_table_preview_page();
        }
    }
}
