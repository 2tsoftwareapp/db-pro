//! Query History: the statements the user ran on this connection, as a tab of the workbench.
//!
//! Selecting an entry only shows it. SQL reaches an editor through "Insert into editor" or
//! "Open as new tab", and neither runs it.

use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::component::{
    input::{InputEvent, InputState},
    resizable::ResizableState,
    VirtualListScrollHandle,
};
use gpui_kit::{AppContext as _, Context, Entity, FocusHandle, KeyDownEvent, ScrollStrategy, Subscription, Window};

use super::{driver_type, QueryWorkbench};
use crate::app::notifications::FeedbackLevel;

mod details;
mod model;
mod view;

use model::{insert_statement, matching_rows, HistoryRow};

const QUERY_HISTORY_LIMIT: u32 = 500;
/// Rows that Page Up and Page Down move over.
const PAGE_ROWS: isize = 12;

pub(super) struct QueryHistory {
    rows: Option<Vec<HistoryRow>>,
    /// Positions in `rows` that match the search.
    matches: Vec<usize>,
    selected: Option<String>,
    request: Option<RequestId>,
    error: Option<String>,
    search: Entity<InputState>,
    search_text: String,
    _search_sub: Subscription,
    /// Whether the history has a tab, and whether that tab is the chosen one.
    is_open: bool,
    is_chosen: bool,
    details_hidden: bool,
    split: Entity<ResizableState>,
    scroll: VirtualListScrollHandle,
    focus: FocusHandle,
    /// Opening from the rail has no window; the next render moves the focus.
    focus_pending: bool,
}

impl QueryHistory {
    pub(super) fn new(window: &mut Window, cx: &mut Context<QueryWorkbench>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search SQL or outcome…"));
        let search_sub = cx.subscribe_in(&search, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                this.apply_history_search(cx);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.history.focus.focus(window, cx),
            _ => {}
        });
        Self {
            rows: None,
            matches: Vec::new(),
            selected: None,
            request: None,
            error: None,
            search,
            search_text: String::new(),
            _search_sub: search_sub,
            is_open: false,
            is_chosen: false,
            details_hidden: false,
            split: cx.new(|_| ResizableState::default()),
            scroll: VirtualListScrollHandle::new(),
            focus: cx.focus_handle(),
            focus_pending: false,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.is_open
    }

    /// Another tab was chosen; the history keeps its own tab.
    pub(super) fn step_back(&mut self) {
        self.is_chosen = false;
    }

    fn selected_row(&self) -> Option<&HistoryRow> {
        let id = self.selected.as_ref()?;
        self.rows.as_ref()?.iter().find(|row| row.entry.id == *id)
    }

    /// Position of the selected row in the table.
    fn selected_position(&self) -> Option<usize> {
        let (rows, id) = (self.rows.as_ref()?, self.selected.as_ref()?);
        self.matches.iter().position(|&index| rows[index].entry.id == *id)
    }

    fn select_position(&mut self, position: usize) {
        let row = self.rows.as_ref().zip(self.matches.get(position));
        if let Some((rows, &index)) = row {
            self.selected = Some(rows[index].entry.id.clone());
        }
    }

    fn refresh_matches(&mut self) {
        self.matches = self
            .rows
            .as_ref()
            .map(|rows| matching_rows(rows, &self.search_text))
            .unwrap_or_default();
        if !self.is_open || self.selected_position().is_none() {
            self.selected = None;
            self.select_position(0);
        }
    }
}

impl QueryWorkbench {
    /// Whether the history is what the user sees; tables and diagrams cover it.
    pub(super) fn shows_history(&self) -> bool {
        self.history.is_chosen
            && self.table_preview.is_none()
            && self.schema_diagram_focus.is_none()
            && !self.show_schema_overview
    }

    pub(super) fn open_history(&mut self) {
        self.close_table_preview();
        // A table with staged edits refuses to be hidden and explains why itself.
        if self.table_preview.is_some() {
            return;
        }
        self.schema_diagram_focus = None;
        self.show_schema_overview = false;
        // A new tab starts at the latest query; an open one keeps its selection.
        if !self.history.is_open {
            self.history.selected = None;
        }
        self.history.is_open = true;
        self.history.is_chosen = true;
        self.history.focus_pending = true;
        self.reload_query_history();
    }

    pub(super) fn close_history(&mut self) {
        self.history.is_open = false;
        self.history.is_chosen = false;
    }

    pub(super) fn focus_history_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.history.search.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(super) fn on_query_history_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::QueryHistoryLoaded { request_id, entries } if self.history.request == Some(*request_id) => {
                let driver = &self.connection.driver;
                let rows = entries.iter().map(|entry| HistoryRow::new(entry.clone(), driver));
                self.history.rows = Some(rows.collect());
                self.history.request = None;
                self.history.error = None;
                self.history.refresh_matches();
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.history.request == Some(*request_id) => {
                self.history.request = None;
                self.history.error = Some(message.clone());
                true
            }
            _ => false,
        }
    }

    pub(super) fn reload_query_history(&mut self) {
        let request_id = self.bridge.next_request_id();
        self.history.request = Some(request_id);
        self.history.error = None;
        if self
            .bridge
            .send(UiCommand::LoadQueryHistory {
                request_id,
                connection_id: self.connection.id.clone(),
                limit: QUERY_HISTORY_LIMIT,
            })
            .is_err()
        {
            self.history.request = None;
            self.history.error = Some("Runtime command channel is closed".to_owned());
        }
    }

    fn apply_history_search(&mut self, cx: &Context<Self>) {
        self.history.search_text = self.history.search.read(cx).value().to_string();
        self.history.refresh_matches();
    }

    fn clear_history_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.history
            .search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.apply_history_search(cx);
        self.focus_history_search(window, cx);
        cx.notify();
    }

    fn handle_history_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = &event.keystroke.modifiers;
        let last = self.history.matches.len().saturating_sub(1);
        if modifiers.control || modifiers.platform || modifiers.alt || self.history.matches.is_empty() {
            return;
        }
        let current = self.history.selected_position().unwrap_or(0);
        let position = match event.keystroke.key.as_str() {
            "up" => current.saturating_sub(1),
            "down" => current + 1,
            "pageup" => current.saturating_add_signed(-PAGE_ROWS),
            "pagedown" => current.saturating_add_signed(PAGE_ROWS),
            "home" => 0,
            "end" => last,
            "enter" => {
                self.insert_history_entry(window, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        }
        .min(last);
        self.history.select_position(position);
        self.history.scroll.scroll_to_item(position, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }

    /// Adds the selected SQL to the editor of the last used query tab, without running it.
    fn insert_history_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sql) = self.history.selected_row().map(|row| row.entry.sql.clone()) else {
            return;
        };
        let driver = driver_type(&self.connection.driver);
        self.apply_editor_action(
            |buffer, selection| insert_statement(buffer, selection.end, &sql, driver),
            window,
            cx,
        );
        self.history.step_back();
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn open_history_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sql) = self.history.selected_row().map(|row| row.entry.sql.clone()) else {
            return;
        };
        let tabs = self.tabs.len();
        self.open_sql(&sql, window, cx);
        if self.tabs.len() > tabs {
            self.focus_active_editor(window, cx);
        } else {
            self.push_toast(
                FeedbackLevel::Warning,
                "No new tab",
                "Close a query tab first, or insert the SQL into the current editor.",
            );
        }
    }

    fn focus_active_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.active_tab().editor.clone();
        editor.update(cx, |editor, cx| editor.focus(window, cx));
    }
}
