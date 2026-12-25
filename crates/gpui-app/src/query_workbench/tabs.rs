use super::{QueryTab, QueryWorkbench};

const MAX_QUERY_TABS: usize = 50;
const MAX_CLOSED_TABS: usize = 10;

#[derive(Clone, Copy)]
pub(super) enum CloseTabScope {
    Others,
    ToTheRight,
}

pub(super) fn ordered_tab_indices(pinned: impl IntoIterator<Item = bool>) -> Vec<usize> {
    let mut indices = pinned.into_iter().enumerate().collect::<Vec<_>>();
    indices.sort_by_key(|(_, is_pinned)| !is_pinned);
    indices.into_iter().map(|(index, _)| index).collect()
}

pub(super) fn close_tab_indices(active: usize, len: usize, scope: CloseTabScope) -> Vec<usize> {
    match scope {
        CloseTabScope::Others => (0..len).filter(|index| *index != active).collect(),
        CloseTabScope::ToTheRight => ((active + 1)..len).collect(),
    }
}

impl QueryWorkbench {
    pub(super) fn add_query_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        if !self.park_table_preview("Stage, save, or discard table changes before opening a query tab") {
            return;
        }
        if self.tabs.len() >= MAX_QUERY_TABS {
            self.active_tab_mut().error = Some(format!("Close a query tab before opening more than {MAX_QUERY_TABS}."));
            return;
        }
        self.history.step_back();
        let request_id = self.bridge.next_request_id();
        let tab = QueryTab::new(
            format!("query-{}", request_id.0),
            format!("Query {}", self.tabs.len() + 1),
            "",
            window,
            cx,
        );
        self.tabs.push(tab);
        self.active_tab_index = self.tabs.len() - 1;
        self.record_inspector_row = None;
        let bridge = self.bridge.clone();
        let connection = self.connection.clone();
        let tab = self.active_tab_mut();
        tab.query_schema.load(&bridge, &connection);
    }

    pub(super) fn select_query_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.history.step_back();
            if self.active_tab_index != index {
                self.record_inspector_row = None;
            }
            self.active_tab_index = index;
        }
    }

    pub(super) fn begin_rename_query_tab(
        &mut self,
        index: usize,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(index) else { return };
        self.rename_query_name.update(cx, |input, cx| {
            input.set_value(&tab.title, window, cx);
            input.focus(window, cx);
        });
        self.rename_tab_id = Some(tab.id.clone());
        self.rename_saved_query_id = None;
        self.select_query_tab(index);
    }

    pub(super) fn finish_rename_query_tab(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let Some(id) = self.rename_tab_id.take() else { return };
        let name = self.rename_query_name.read(cx).value().trim().to_owned();
        if !name.is_empty() {
            if let Some(index) = self.tab_index(&id) {
                self.tabs[index].title = name;
            }
        }
    }

    pub(super) fn duplicate_query_tab(
        &mut self,
        index: usize,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let Some((sql, title)) = self
            .tabs
            .get(index)
            .map(|tab| (tab.editor.read(cx).value().to_string(), tab.title.clone()))
        else {
            return;
        };
        let existing = self.tabs.len();
        self.open_sql(&sql, window, cx);
        if self.tabs.len() > existing {
            self.active_tab_mut().title = format!("{title} copy");
        }
    }

    pub(super) fn active_tab(&self) -> &QueryTab {
        &self.tabs[self.active_tab_index]
    }

    pub(super) fn active_tab_mut(&mut self) -> &mut QueryTab {
        &mut self.tabs[self.active_tab_index]
    }

    pub(super) fn tab_index(&self, id: &str) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    pub(super) fn run_tab(&mut self, id: &str, cx: &gpui_kit::App) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        let previous_index = self.active_tab_index;
        self.active_tab_index = index;
        self.run(cx);
        self.active_tab_index = previous_index;
    }

    /// Closes the history or the table on screen if there is one, otherwise the active query tab.
    pub(crate) fn request_close_active_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        if self.shows_history() {
            self.close_history();
            return;
        }
        if let Some(table_key) = self.active_table_key() {
            self.request_close_table_tab(&table_key, window, cx);
            return;
        }
        self.request_close_query_tab(window, cx);
    }

    /// Closes the selected query tab even while a table tab is in front.
    pub(super) fn request_close_query_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        let (id, running, transaction, dirty) = {
            let tab = self.active_tab();
            (
                tab.id.clone(),
                tab.running_request.is_some(),
                tab.in_transaction || tab.pending_transaction.is_some(),
                tab.is_dirty(cx),
            )
        };
        if running {
            self.active_tab_mut().error = Some("Wait for the query to finish before closing this tab.".to_owned());
        } else if transaction {
            self.active_tab_mut().error =
                Some("Commit or roll back this tab's transaction before closing it.".to_owned());
        } else if dirty {
            self.close_confirmation = Some(id);
        } else {
            self.remove_query_tab(&id, cx);
            if self.tabs.is_empty() {
                self.add_query_tab(window, cx);
            }
        }
    }

    pub(super) fn confirm_close_query_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        let Some(id) = self.close_confirmation.take() else {
            return;
        };
        if let Some(index) = self.tab_index(&id) {
            let tab = &mut self.tabs[index];
            if tab.running_request.is_some() || tab.in_transaction || tab.pending_transaction.is_some() {
                tab.error = Some("This tab became busy and cannot be closed yet.".to_owned());
            } else {
                self.remove_query_tab(&id, cx);
            }
        } else {
            self.close_next_pending_tab(window, cx);
            return;
        }
        self.close_next_pending_tab(window, cx);
        if self.tabs.is_empty() {
            self.add_query_tab(window, cx);
        }
    }

    pub(super) fn cancel_close_query_tab(&mut self) {
        self.close_confirmation = None;
        self.pending_close_ids.clear();
        self.record_inspector_row = None;
    }

    pub(super) fn close_query_tabs(
        &mut self,
        ids: Vec<String>,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        self.pending_close_ids = ids;
        self.close_next_pending_tab(window, cx);
    }

    fn close_next_pending_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        while let Some(id) = self.pending_close_ids.first().cloned() {
            self.pending_close_ids.remove(0);
            let Some(index) = self.tab_index(&id) else { continue };
            let tab = &self.tabs[index];
            if tab.running_request.is_some() || tab.in_transaction || tab.pending_transaction.is_some() {
                self.tabs[index].error =
                    Some("Wait for this query or transaction to finish before closing the tab.".to_owned());
                continue;
            }
            if tab.is_dirty(cx) {
                self.close_confirmation = Some(id);
                return;
            }
            self.remove_query_tab(&id, cx);
        }
        if self.tabs.is_empty() {
            self.add_query_tab(window, cx);
        }
    }

    /// Opens the most recently closed text in a new tab.
    pub(crate) fn reopen_closed_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        let Some(sql) = self.closed_tabs.pop() else {
            return;
        };
        let tabs = self.tabs.len();
        self.open_sql(&sql, window, cx);
        if self.tabs.len() == tabs {
            self.closed_tabs.push(sql);
        }
    }

    fn remove_query_tab(&mut self, id: &str, cx: &gpui_kit::App) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        let sql = self.tabs[index].editor.read(cx).value().to_string();
        if !sql.trim().is_empty() {
            self.closed_tabs.push(sql);
            if self.closed_tabs.len() > MAX_CLOSED_TABS {
                self.closed_tabs.remove(0);
            }
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active_tab_index = 0;
        } else if index < self.active_tab_index {
            self.active_tab_index -= 1;
        } else if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len() - 1;
        }
        self.close_confirmation = None;
        self.rename_tab_id = None;
        self.record_inspector_row = None;
    }
}

#[cfg(test)]
#[path = "tests/tabs_tests.rs"]
mod tests;
