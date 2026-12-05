use super::{QueryTab, QueryWorkbench};

const MAX_QUERY_TABS: usize = 50;
const MAX_CLOSED_TABS: usize = 10;

impl QueryWorkbench {
    pub(super) fn add_query_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        if self.tabs.len() >= MAX_QUERY_TABS {
            self.active_tab_mut().error = Some(format!("Close a query tab before opening more than {MAX_QUERY_TABS}."));
            return;
        }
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
            if self.active_tab_index != index {
                self.record_inspector_row = None;
            }
            self.active_tab_index = index;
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

    pub(crate) fn request_close_active_tab(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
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
                return;
            }
        }
        self.remove_query_tab(&id, cx);
        if self.tabs.is_empty() {
            self.add_query_tab(window, cx);
        }
    }

    pub(super) fn cancel_close_query_tab(&mut self) {
        self.close_confirmation = None;
        self.record_inspector_row = None;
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
        self.record_inspector_row = None;
    }
}
