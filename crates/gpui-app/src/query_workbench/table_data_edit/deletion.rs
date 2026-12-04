use db_pro_protocol::{UiQueryResult, UiTableInfo, UiTableMutation};

use super::{RowKey, TableDataEdit, identity::row_key};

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
        self.delete_confirmation_open = false;
    }

    pub(in crate::query_workbench) fn is_row_delete_staged(
        &self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        row: usize,
    ) -> bool {
        row_key(result, info, row).is_ok_and(|key| self.staged_deletes.contains(&key))
    }

    pub(in crate::query_workbench) fn toggle_row_delete(
        &mut self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        row: usize,
    ) -> Result<(), String> {
        let key = row_key(result, info, row)?;
        if let Some(index) = self.staged_deletes.iter().position(|staged| staged == &key) {
            self.staged_deletes.remove(index);
        } else {
            if self.staged.iter().any(|change| change.key == key) {
                return Err("Discard staged cell edits for this row before staging its deletion".to_owned());
            }
            self.staged_deletes.push(key);
        }
        self.delete_confirmation_open = false;
        self.error = None;
        Ok(())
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
        self.delete_confirmation_open = false;
    }
}
