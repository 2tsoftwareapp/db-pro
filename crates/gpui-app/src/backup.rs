use db_pro_core::domain::{capabilities::DatabaseCapabilities, connection::DriverType};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::{Context, Task};

mod view;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

#[derive(Clone, Copy, PartialEq, Eq)]
enum BackupOperation {
    Backup,
    Restore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickerTarget {
    Backup,
    Restore,
}

pub(crate) struct BackupPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    backup_path: String,
    restore_path: String,
    pending: Option<(RequestId, BackupOperation)>,
    picker: Option<PickerTarget>,
    picker_task: Option<Task<()>>,
    restore_confirmation: bool,
    notice: Option<String>,
    error: Option<String>,
}

impl BackupPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            backup_path: String::new(),
            restore_path: String::new(),
            pending: None,
            picker: None,
            picker_task: None,
            restore_confirmation: false,
            notice: None,
            error: None,
        }
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn ensure_loaded(&mut self, _cx: &mut Context<Self>) {}

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::BackupCompleted {
                request_id,
                output_path,
                size_bytes,
            } if self.pending == Some((*request_id, BackupOperation::Backup)) => {
                self.pending = None;
                self.backup_path = output_path.clone();
                self.notice = Some(format!(
                    "Backup created at {output_path} ({})",
                    format_bytes(*size_bytes)
                ));
                self.error = None;
                true
            }
            UiEvent::OperationCompleted { request_id, .. }
                if self.pending == Some((*request_id, BackupOperation::Restore)) =>
            {
                self.pending = None;
                self.restore_confirmation = false;
                self.notice = Some("Database restored successfully.".to_owned());
                self.error = None;
                true
            }
            // A restore reports its end as progress, not as a completed operation.
            UiEvent::OperationProgress { request_id, status, .. }
                if self.pending == Some((*request_id, BackupOperation::Restore)) =>
            {
                let Some(notice) = restore_notice(status) else {
                    return false;
                };
                self.pending = None;
                self.restore_confirmation = false;
                self.notice = Some(notice.to_owned());
                self.error = None;
                true
            }
            UiEvent::QueryFailed { request_id, message } => self.on_failure(*request_id, message),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    fn on_failure(&mut self, request_id: RequestId, message: &str) -> bool {
        if !self.pending.is_some_and(|(pending_id, _)| pending_id == request_id) {
            return false;
        }
        self.pending = None;
        self.restore_confirmation = false;
        self.error = Some(message.to_owned());
        true
    }

    fn supports_backup_restore(&self) -> bool {
        self.driver_type()
            .is_some_and(|driver| DatabaseCapabilities::for_driver(driver).features.backup)
    }

    fn driver_type(&self) -> Option<DriverType> {
        match self.connection.driver.trim().to_ascii_lowercase().as_str() {
            "postgres" | "postgresql" => Some(DriverType::Postgres),
            "sqlite" => Some(DriverType::SQLite),
            "mysql" => Some(DriverType::Mysql),
            "sql server" | "sqlserver" => Some(DriverType::SqlServer),
            "oracle" => Some(DriverType::Oracle),
            _ => None,
        }
    }

    fn provider_hint(&self) -> String {
        match self.connection.driver.trim().to_ascii_lowercase().as_str() {
            "sqlite" => "SQLite uses VACUUM INTO for consistent snapshots, including WAL. Disconnect before restoring.".to_owned(),
            "postgres" | "postgresql" => "PostgreSQL backups require pg_dump on PATH. Restores use psql for plain SQL or pg_restore for custom archives.".to_owned(),
            "mysql" => "MySQL backup and restore are not available yet.".to_owned(),
            _ => format!("Backup and restore are unavailable for {}.", self.connection.driver),
        }
    }

    fn pick_path(&mut self, target: PickerTarget, cx: &mut Context<Self>) {
        if self.pending.is_some() || self.picker.is_some() || self.restore_confirmation {
            return;
        }
        if !self.supports_backup_restore() {
            return;
        }
        self.picker = Some(target);
        self.error = None;
        self.notice = None;
        self.picker_task = Some(cx.spawn(async move |this, cx| {
            let dialog = rfd::AsyncFileDialog::new()
                .set_title(match target {
                    PickerTarget::Backup => "Choose backup destination",
                    PickerTarget::Restore => "Choose backup file",
                })
                .add_filter("Database backups", &["sql", "dump", "backup"]);
            let file = match target {
                PickerTarget::Backup => dialog.set_file_name("backup.sql").save_file().await,
                PickerTarget::Restore => dialog.pick_file().await,
            };
            let selected_path = file.map(|file| file.path().to_string_lossy().into_owned());
            let _ = this.update(cx, move |this, cx| {
                this.picker = None;
                this.picker_task = None;
                if let Some(path) = selected_path {
                    match target {
                        PickerTarget::Backup => this.backup_path = path,
                        PickerTarget::Restore => {
                            this.restore_path = path;
                            this.restore_confirmation = false;
                        }
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn create_backup(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() || self.picker.is_some() || self.restore_confirmation {
            return;
        }
        if self.backup_path.trim().is_empty() {
            self.error = Some("Choose a backup destination first.".to_owned());
            cx.notify();
            return;
        }
        if !self.supports_backup_restore() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::Backup {
            request_id,
            connection_id: self.connection.id.clone(),
            output_path: self.backup_path.clone(),
            custom_format: is_custom_dump_path(&self.backup_path),
        };
        self.error = None;
        self.notice = None;
        match self.bridge.send(command) {
            Ok(()) => self.pending = Some((request_id, BackupOperation::Backup)),
            Err(_) => self.error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    fn request_restore_confirmation(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() || self.picker.is_some() {
            return;
        }
        if self.restore_path.trim().is_empty() {
            self.error = Some("Choose a backup file to restore first.".to_owned());
        } else if self.supports_backup_restore() {
            self.error = None;
            self.notice = None;
            self.restore_confirmation = true;
        }
        cx.notify();
    }

    fn confirm_restore(&mut self, cx: &mut Context<Self>) {
        if !self.restore_confirmation || self.pending.is_some() {
            return;
        }
        if self.restore_path.trim().is_empty() {
            self.error = Some("Choose a backup file to restore first.".to_owned());
            cx.notify();
            return;
        }
        if !self.supports_backup_restore() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::Restore {
            request_id,
            connection_id: self.connection.id.clone(),
            input_path: self.restore_path.clone(),
            custom_format: is_custom_dump_path(&self.restore_path),
        };
        self.error = None;
        self.notice = None;
        match self.bridge.send(command) {
            Ok(()) => self.pending = Some((request_id, BackupOperation::Restore)),
            Err(_) => self.error = Some(CHANNEL_CLOSED.to_owned()),
        }
        self.restore_confirmation = false;
        cx.notify();
    }

    fn dismiss_restore_confirmation(&mut self, cx: &mut Context<Self>) {
        self.restore_confirmation = false;
        cx.notify();
    }
}

fn is_custom_dump_path(path: &str) -> bool {
    let path = path.trim();
    path.ends_with(".dump") || path.ends_with(".backup")
}

pub(crate) fn format_bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut size = value as f64;
    let mut unit = 0;
    while size >= 1024. && unit < UNITS.len() - 1 {
        size /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{value} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

fn restore_notice(status: &str) -> Option<&'static str> {
    match status {
        "completed" => Some("Database restored successfully."),
        "cancelled" => Some("Restore cancelled."),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/backup_tests.rs"]
mod tests;
