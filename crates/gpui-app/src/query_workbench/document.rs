//! Read and replace one tab's text on behalf of the Agent.

use gpui_kit::{App, Context, Window};

use super::QueryWorkbench;

impl QueryWorkbench {
    /// A tab holds or is opening a transaction, so other work on this connection must wait.
    pub(crate) fn holds_transaction(&self) -> bool {
        self.tabs
            .iter()
            .any(|tab| tab.in_transaction || tab.pending_transaction.is_some())
    }

    pub(crate) fn active_document(&self, cx: &App) -> (String, String) {
        let tab = self.active_tab();
        (tab.id.clone(), tab.editor.read(cx).value().to_string())
    }

    /// Replaces the text only if it still equals `expected`; the tab stays unsaved.
    pub(crate) fn replace_document(
        &mut self,
        tab_id: &str,
        expected: &str,
        sql: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self.tab_index(tab_id) else {
            return false;
        };
        let editor = self.tabs[index].editor.clone();
        if editor.read(cx).value() != expected {
            return false;
        }
        editor.update(cx, |editor, cx| editor.set_value(sql, window, cx));
        cx.notify();
        true
    }
}
