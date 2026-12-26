use std::{fs, io::Read, path::PathBuf};

use gpui_kit::{Context, Window};

use super::sql_file::{decode_sql_file, is_sql_path, MAX_SQL_FILE_BYTES};
use super::QueryWorkbench;

fn read_sql_file(path: &PathBuf) -> Result<String, String> {
    let metadata = fs::metadata(path).map_err(|error| format!("Could not open {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("Could not open {}: it is not a file.", path.display()));
    }
    if metadata.len() > MAX_SQL_FILE_BYTES as u64 {
        return Err("The SQL file is larger than 64 MiB.".to_owned());
    }
    let file = fs::File::open(path).map_err(|error| format!("Could not open {}: {error}", path.display()))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take((MAX_SQL_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    decode_sql_file(bytes)
}

fn write_bound_sql_file(path: &PathBuf, contents: &str) -> Result<(), String> {
    let metadata = fs::metadata(path).map_err(|error| format!("Could not save {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("Could not save {}: it is not a file.", path.display()));
    }
    fs::write(path, contents).map_err(|error| format!("Could not save {}: {error}", path.display()))
}

impl QueryWorkbench {
    pub(super) fn open_sql_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab_id = self.active_tab().id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Open SQL file")
                .add_filter("SQL", &["sql"])
                .pick_file()
                .await;
            let Some(file) = file else { return };
            let path = file.path().to_path_buf();
            let contents = decode_sql_file(file.read().await);
            let _ = this.update_in(cx, |this, window, cx| {
                if this.tab_index(&tab_id).is_none() {
                    return;
                }
                match contents {
                    Ok(sql) => this.open_sql_file(&path, &sql, window, cx),
                    Err(error) => {
                        if let Some(index) = this.tab_index(&tab_id) {
                            this.tabs[index].error = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_workspace_sql_path(&mut self, path: String, cx: &mut Context<Self>) {
        let path = PathBuf::from(path);
        if !is_sql_path(&path) {
            self.active_tab_mut().error = Some("Only .sql files can be opened in the query editor.".to_owned());
            cx.notify();
            return;
        }
        let tab_id = self.active_tab().id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { read_sql_file(&path).map(|sql| (path, sql)) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok((path, sql)) => {
                    this.open_sql_file(&path, &sql, window, cx);
                }
                Err(error) => {
                    if let Some(index) = this.tab_index(&tab_id) {
                        this.tabs[index].error = Some(error);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn open_sql_file(
        &mut self,
        path: &std::path::Path,
        sql: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab_count = self.tabs.len();
        self.open_sql(sql, window, cx);
        if self.tabs.len() > tab_count {
            let title = self.active_tab_mut().file_binding.bind(path.to_path_buf());
            self.active_tab_mut().title = title;
        }
    }

    pub(super) fn save_sql_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.active_tab().file_binding.path.clone() else {
            self.save_sql_file_as(window, cx);
            return;
        };
        let tab_id = self.active_tab().id.clone();
        let sql = self.active_tab().editor.read(cx).value().to_string();
        let save_sql = sql.clone();
        let task = cx
            .background_executor()
            .spawn(async move { write_bound_sql_file(&path, &save_sql) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(index) = this.tab_index(&tab_id) {
                    match result {
                        Ok(()) => {
                            this.tabs[index].error = None;
                            this.tabs[index].set_clean_sql(sql);
                        }
                        Err(error) => this.tabs[index].error = Some(error),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn save_sql_file_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab_id = self.active_tab().id.clone();
        let sql = self.active_tab().editor.read(cx).value().to_string();
        let save_sql = sql.clone();
        cx.spawn_in(window, async move |this, cx| {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Save SQL file")
                .add_filter("SQL", &["sql"])
                .set_file_name("query.sql")
                .save_file()
                .await;
            let Some(file) = file else { return };
            let path = file.path().to_path_buf();
            let result = file.write(save_sql.as_bytes()).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(index) = this.tab_index(&tab_id) {
                    match result {
                        Ok(()) => {
                            let tab = &mut this.tabs[index];
                            tab.title = tab.file_binding.bind(path);
                            tab.error = None;
                            tab.set_clean_sql(sql);
                        }
                        Err(error) => this.tabs[index].error = Some(format!("Could not save SQL file: {error}")),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn save_current_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_history() {
            return;
        }
        if self.active_tab().file_binding.path.is_some() {
            self.save_sql_file(window, cx);
        } else {
            self.save_query(cx);
        }
    }
}
