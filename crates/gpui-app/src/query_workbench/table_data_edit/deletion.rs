use db_pro_protocol::UiTableMutation;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::super::QueryWorkbench;
use super::{RowKey, TableDataEdit};

/// Deleting more rows than this takes typing, not just a click.
const CLICK_LIMIT: usize = 1;

/// What has to be typed before `count` rows are deleted.
pub(in crate::query_workbench) fn delete_phrase(count: usize) -> Option<String> {
    (count > CLICK_LIMIT).then(|| format!("DELETE {count}"))
}

impl TableDataEdit {
    pub(in crate::query_workbench) fn staged_delete_count(&self) -> usize {
        self.staged_deletes.len()
    }

    pub(in crate::query_workbench) fn delete_confirmation_open(&self) -> bool {
        self.delete_confirmation_open
    }

    pub(in crate::query_workbench) fn open_delete_confirmation(&mut self) {
        self.delete_confirmation_open = true;
    }

    pub(in crate::query_workbench) fn close_delete_confirmation(&mut self) {
        self.return_focus |= self.delete_confirmation_open;
        self.delete_confirmation_open = false;
        self.delete_phrase_input = None;
        self._delete_phrase_typed = None;
    }

    pub(in crate::query_workbench) fn delete_phrase_input(&self) -> Option<&Entity<InputState>> {
        self.delete_phrase_input.as_ref()
    }

    /// Creates the box for the phrase once the question is on screen.
    pub(in crate::query_workbench) fn prepare_delete_confirmation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) {
        if !self.delete_confirmation_open || self.delete_phrase_input.is_some() {
            return;
        }
        if delete_phrase(self.staged_deletes.len()).is_some() {
            let input = cx.new(|cx| InputState::new(window, cx));
            input.update(cx, |input, cx| input.focus(window, cx));
            // The button is enabled by what is typed here.
            self._delete_phrase_typed = Some(cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }));
            self.delete_phrase_input = Some(input);
        }
    }

    pub(in crate::query_workbench) fn delete_is_confirmed(&self, cx: &App) -> bool {
        let Some(phrase) = delete_phrase(self.staged_deletes.len()) else {
            return true;
        };
        self.delete_phrase_input
            .as_ref()
            .is_some_and(|input| input.read(cx).value().trim() == phrase)
    }

    pub(super) fn is_key_delete_staged(&self, key: &RowKey) -> bool {
        self.staged_deletes.contains(key)
    }

    pub(super) fn delete_mutations(&self) -> Vec<UiTableMutation> {
        self.staged_deletes
            .iter()
            .map(|key| UiTableMutation::Delete {
                pk_columns: key.columns.clone(),
                pk_values: key.values.clone(),
                pk_data_types: key.data_types.clone(),
            })
            .collect()
    }

    pub(super) fn clear_deletes(&mut self) {
        self.staged_deletes.clear();
        self.close_delete_confirmation();
    }
}
