use db_pro_core::application::AuditService;
use gpui_kit::Context;
use std::io::Write as _;

use super::ServerAdminPanel;

impl ServerAdminPanel {
    pub(super) fn toggle_audit_event_selection(&mut self, event_id: String, cx: &mut Context<Self>) {
        if !self.audit_selected.remove(&event_id) {
            self.audit_selected.insert(event_id);
        }
        cx.notify();
    }

    pub(super) fn toggle_audit_event_bookmark(&mut self, event_id: String, cx: &mut Context<Self>) {
        if !self.audit_bookmarks.remove(&event_id) {
            self.audit_bookmarks.insert(event_id);
        }
        cx.notify();
    }

    pub(super) fn audit_exportable_count(&self) -> usize {
        self.audit_page
            .as_ref()
            .map(|page| {
                page.events
                    .iter()
                    .filter(|event| self.audit_selected.contains(&event.id) || self.audit_bookmarks.contains(&event.id))
                    .count()
            })
            .unwrap_or(0)
    }

    pub(super) fn export_selected_audit_events(&mut self, cx: &mut Context<Self>) {
        if self.audit_export_pending {
            return;
        }
        let (selected, export_warning) = match self.collect_selected_audit_events() {
            Ok(pair) => pair,
            Err(message) => {
                self.audit_error = Some(message);
                cx.notify();
                return;
            }
        };
        let csv = AuditService::export_selected(&selected);
        self.audit_export_pending = true;
        self.audit_error = None;
        self.notice = Some(format!(
            "Audit export · {} row(s) · {} — choose a destination file",
            selected.len(),
            export_warning,
        ));
        cx.spawn(async move |this, cx| {
            let outcome = pick_and_write_audit_csv(csv, cx).await;
            let _ = this.update(cx, move |this, cx| {
                this.apply_audit_export_outcome(outcome);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn collect_selected_audit_events(&self) -> Result<(Vec<db_pro_core::domain::audit::AuditEvent>, String), String> {
        let Some(page) = self.audit_page.as_ref() else {
            return Err("Load audit events before exporting them.".to_owned());
        };
        let selected: Vec<_> = page
            .events
            .iter()
            .filter(|event| self.audit_selected.contains(&event.id) || self.audit_bookmarks.contains(&event.id))
            .cloned()
            .collect();
        if selected.is_empty() {
            return Err("Select or bookmark events to export.".to_owned());
        }
        Ok((selected, page.export_warning.clone()))
    }

    fn apply_audit_export_outcome(&mut self, outcome: Result<Option<std::path::PathBuf>, String>) {
        self.audit_export_pending = false;
        match outcome {
            Ok(Some(path)) => {
                self.audit_error = None;
                self.notice = Some(format!("Audit export written to {}.", path.display()));
            }
            Ok(None) => {
                self.notice = Some("Audit export cancelled — no file chosen.".to_owned());
            }
            Err(error) => {
                self.audit_error = Some(error);
                self.notice = None;
            }
        }
    }
}

async fn pick_and_write_audit_csv(csv: String, cx: &gpui_kit::AsyncApp) -> Result<Option<std::path::PathBuf>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Export audit events as CSV")
        .add_filter("CSV", &["csv"])
        .set_file_name("audit-events.csv")
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    let write_path = path.clone();
    cx.background_executor()
        .spawn(async move {
            write_file_atomically(&write_path, csv.as_bytes())
                .map(|()| path)
                .map_err(|error| format!("Audit export write failed for {}: {error}", write_path.display()))
        })
        .await
        .map(Some)
}

pub(crate) fn write_file_atomically(path: &std::path::Path, contents: &[u8]) -> std::io::Result<()> {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => std::path::Path::new("."),
    };
    let Some(file_name) = path.file_name() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "export path has no file name",
        ));
    };
    let temp_path = parent.join(format!(
        ".{}.tmp.{}.{}",
        file_name.to_string_lossy(),
        std::process::id(),
        SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    ));

    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp_path, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
    result
}
