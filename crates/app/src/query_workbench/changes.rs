use super::*;
use chrono::{DateTime, Utc};
use db_pro_core::domain::change_journal::{AuditFormat, ChangeCommand as Command, ChangeEvent, ChangeJournalEntry};
use db_pro_core::ports::DocumentResponse;

#[derive(Default)]
pub(super) struct Changes {
    connection: String,
    pub(super) pending: Option<RequestId>,
    pub(super) export: Option<(RequestId, String)>,
    entries: Vec<ChangeJournalEntry>,
    tab: usize,
    message: String,
    unlocked: Option<DateTime<Utc>>,
    preview: Option<ChangeEvent>,
    confirmation: String,
    preview_sql: String,
}

impl DbProApp {
    fn sync_changes(&mut self) {
        let id = self.active_query_connection_id().unwrap_or_default();
        if id != self.query.changes.connection {
            self.query.changes = Changes {
                connection: id.to_owned(),
                ..Default::default()
            };
        }
    }

    fn change_request(&mut self, command: Command) {
        if self.query.changes.pending.is_some() {
            return;
        }
        if self.query.changes.connection.is_empty() {
            self.query.changes.message = "Connect to a database first".into();
            return;
        }
        self.query.changes.message.clear();
        self.query.changes.preview = None;
        self.query.changes.confirmation.clear();
        if let Command::PreviewWrite(sql) = &command {
            self.query.changes.preview_sql = sql.clone();
        }
        let request_id = self.next_request_id();
        if self.dispatch_command(UiCommand::changes(
            request_id,
            self.query.changes.connection.clone(),
            command,
        )) {
            self.query.changes.pending = Some(request_id);
        }
    }

    pub(super) fn change_response(&mut self, connection: &str, response: Result<DocumentResponse, String>) {
        self.query.changes.pending = None;
        if self.active_query_connection_id() != Some(connection) || self.query.changes.connection != connection {
            return;
        }
        let event = response.and_then(|response| {
            let DocumentResponse::Documents(records) = response else {
                return Err("Unexpected change response".into());
            };
            let record = records.first().ok_or("Missing change response")?;
            serde_json::from_str::<ChangeEvent>(&record.extended_json).map_err(|e| e.to_string())
        });
        match event {
            Err(message) => self.query.changes.message = message,
            Ok(ChangeEvent::Entries(entries)) => self.query.changes.entries = entries,
            Ok(ChangeEvent::Exported(data)) => {
                let request_id = self.next_request_id();
                if self.dispatch_command(UiCommand::PickExportFile { request_id }) {
                    self.query.changes.export = Some((request_id, data));
                }
            }
            Ok(ChangeEvent::LockChanged(until)) => self.query.changes.unlocked = until,
            Ok(ChangeEvent::Executed(rows)) => {
                self.query.changes.message = format!("Committed · {rows} rows");
                self.query.changes.entries.clear();
                if self.query.changes.tab == 1 {
                    self.change_request(Command::List);
                }
            }
            Ok(preview) => self.query.changes.preview = Some(preview),
        }
    }

    pub(super) fn on_export_or_file_picked(&mut self, request_id: RequestId, kind: &str, path: Option<String>) {
        if self
            .query
            .changes
            .export
            .as_ref()
            .is_some_and(|(id, _)| *id == request_id)
        {
            self.save_changes(path);
        } else {
            self.on_file_picked(kind, path);
        }
    }

    fn save_changes(&mut self, path: Option<String>) {
        let Some((_, data)) = self.query.changes.export.take() else {
            return;
        };
        self.query.changes.message = match path {
            None => "Export cancelled".into(),
            Some(path) => match query_view::write_file_atomically(std::path::Path::new(&path), data.as_bytes()) {
                Ok(()) => format!("Saved to {path}"),
                Err(error) => format!("Export failed · {error}"),
            },
        };
    }

    pub(super) fn production_bar(&mut self, ui: &mut egui::Ui) {
        self.sync_changes();
        let mut action = None;
        let state = &mut self.query.changes;
        let theme = self.theme;
        let busy = state.pending.is_some();
        ui.horizontal_wrapped(|ui| {
            Badge::new("Production", theme)
                .variant(BadgeVariant::Destructive)
                .show(ui);
            if let Some(until) = state.unlocked.filter(|time| *time > Utc::now()) {
                ui.ctx().request_repaint_after(Duration::from_secs(1));
                ui.label(format!("Unlocked until {} UTC", until.format("%H:%M:%S")));
                if button(ui, theme, "Lock", busy) {
                    action = Some(Command::Lock);
                }
                let sql = self.query.session.active_text().trim();
                if button(ui, theme, "Preview write", busy || sql.is_empty()) {
                    action = Some(Command::PreviewWrite(sql.into()));
                }
                if state.preview_sql != sql {
                    state.preview = None;
                }
                if let Some(ChangeEvent::WritePreview {
                    preview,
                    rows,
                    table,
                    require_name,
                }) = &state.preview
                {
                    ui.label(format!("{table} · {rows} rows"));
                    if *require_name {
                        Input::new(&mut state.confirmation, "Type table name", theme).show(ui);
                    }
                    let disabled = busy || (*require_name && state.confirmation != *table);
                    if Button::new(theme)
                        .text("Confirm write")
                        .variant(ButtonVariant::Destructive)
                        .size(ButtonSize::Sm)
                        .enabled(!disabled)
                        .show(ui)
                        .clicked()
                    {
                        action = Some(Command::ConfirmWrite {
                            preview: *preview,
                            table: state.confirmation.clone(),
                        });
                    }
                }
            } else {
                ui.label("Read-only");
                if button(ui, theme, "Unlock 10m", busy) {
                    action = Some(Command::Unlock);
                }
            }
            state.status(ui, theme);
        });
        if let Some(command) = action {
            self.change_request(command);
        }
    }

    pub(super) fn changes_pane(&mut self, ui: &mut egui::Ui) -> bool {
        self.sync_changes();
        let theme = self.theme;
        let state = &mut self.query.changes;
        let mut action = None;
        let busy = state.pending.is_some();
        ui.horizontal_wrapped(|ui| {
            let previous = state.tab;
            SegmentedTabs::new(&mut state.tab, &["Queries", "Changes"], theme).show(ui);
            if state.tab != 1 {
                return;
            }
            if button(ui, theme, "Refresh", busy) || previous != 1 {
                action = Some(Command::List);
            }
            for (label, format) in [("Export CSV", AuditFormat::Csv), ("Export JSON", AuditFormat::Json)] {
                if button(
                    ui,
                    theme,
                    label,
                    busy || state.entries.is_empty() || state.export.is_some(),
                ) {
                    action = Some(Command::Export(format));
                }
            }
            state.status(ui, theme);
        });
        if state.tab != 1 {
            return false;
        }
        if state.entries.is_empty() && !busy && action.is_none() && state.message.is_empty() {
            ui.label(RichText::new("No recorded changes on this connection").color(theme.text_muted));
        }
        ScrollArea::new(theme).max_height(ui.available_height()).show(ui, |ui| {
            for entry in &state.entries {
                ui.push_id(entry.id, |ui| {
                    draw_entry(ui, theme, entry, state, busy, &mut action);
                    ui.add_space(SPACE_SM);
                });
            }
        });
        if let Some(command) = action {
            self.change_request(command);
        }
        true
    }
}

fn button(ui: &mut egui::Ui, theme: DbProTheme, label: &str, disabled: bool) -> bool {
    Button::new(theme)
        .text(label)
        .variant(ButtonVariant::Secondary)
        .size(ButtonSize::Sm)
        .enabled(!disabled)
        .show(ui)
        .clicked()
}

impl Changes {
    fn status(&self, ui: &mut egui::Ui, theme: DbProTheme) {
        if self.pending.is_some() {
            ui.label("Working…");
        } else if !self.message.is_empty() {
            ui.label(RichText::new(&self.message).color(theme.warning));
        }
    }
}

fn draw_diff(ui: &mut egui::Ui, theme: DbProTheme, entry: &ChangeJournalEntry) {
    let Some(image) = entry.after_image_json.as_ref().or(entry.before_image_json.as_ref()) else {
        return;
    };
    for name in image.keys() {
        let before = entry.before_image_json.as_ref().and_then(|row| row.get(name));
        let after = entry.after_image_json.as_ref().and_then(|row| row.get(name));
        let text = if before != after {
            format!("{name}   {}  →  {}", display(before), display(after))
        } else if entry.primary_key_json.contains_key(name) {
            format!("{name}   {}", display(after))
        } else {
            continue;
        };
        ui.label(RichText::new(text).monospace().color(theme.text_secondary));
    }
}

fn display(value: Option<&db_pro_core::domain::query::QueryParam>) -> String {
    use db_pro_core::domain::query::QueryParam;
    let text = match value {
        None => return "—".into(),
        Some(QueryParam::Null) => return "NULL".into(),
        Some(QueryParam::Text(s)) => format!("{s:?}"),
        Some(QueryParam::Int64(i)) => i.to_string(),
        Some(QueryParam::Bytes(bytes)) => return format!("{} bytes", bytes.len()),
        Some(other) => format!("{other:?}"),
    };
    if text.chars().count() > 120 {
        format!("{}…", text.chars().take(120).collect::<String>())
    } else {
        text
    }
}

fn draw_entry(
    ui: &mut egui::Ui,
    theme: DbProTheme,
    entry: &ChangeJournalEntry,
    state: &Changes,
    busy: bool,
    action: &mut Option<Command>,
) {
    ui.horizontal_wrapped(|ui| {
        Badge::new(format!("{:?}", entry.operation), theme).show(ui);
        ui.label(RichText::new(&entry.table_name).strong());
        ui.label(entry.timestamp_utc.format("%Y-%m-%d %H:%M UTC").to_string());
        if entry.undone_at.is_some() {
            ui.label("Undone");
        } else {
            if button(ui, theme, "Preview Undo", busy) {
                *action = Some(Command::PreviewUndo(entry.id));
            }
            if button(ui, theme, "Undo", busy) {
                *action = Some(Command::Undo(entry.id));
            }
        }
    });
    if let Some(ChangeEvent::UndoPlan { id, sql }) = &state.preview {
        if *id == entry.id {
            ui.label(RichText::new(sql).monospace());
        }
    }
    draw_diff(ui, theme, entry);
}

impl DbProApp {
    pub(super) fn seed_changes_capture(&mut self, state: &str) {
        use db_pro_core::domain::{
            change_journal::{Operation, RowImage},
            connection::{ConnectionEnvironment, ConnectionId},
            query::QueryParam,
        };
        use uuid::Uuid;
        let light = std::env::var_os("DB_PRO_CAPTURE_QUERY_LIGHT").is_some();
        self.preferences.dark_mode = !light;
        self.theme = if light { DbProTheme::light() } else { DbProTheme::dark() };
        if let Some(mut connection) = self.connection.catalog.get(0).cloned() {
            connection.environment = ConnectionEnvironment::Production;
            connection.name = "Orders".into();
            self.connection.catalog.replace(vec![connection]);
        }
        self.sync_changes();
        let changes = &mut self.query.changes;
        changes.tab = 1;
        match state {
            "loading" => changes.pending = Some(RequestId(1000)),
            "error" => changes.message = "Undo conflict · Row changed since commit".into(),
            "empty" => {}
            _ => {
                let key = RowImage::from([("id".into(), QueryParam::Int64(1204))]);
                let mut before = key.clone();
                before.insert("status".into(), QueryParam::Text("open".into()));
                let mut after = key.clone();
                after.insert("status".into(), QueryParam::Text("paid".into()));
                changes.entries.push(ChangeJournalEntry {
                    id: Uuid::new_v4(),
                    connection_id: ConnectionId::new(),
                    schema: "public".into(),
                    table_name: "orders".into(),
                    primary_key_json: key,
                    operation: Operation::Update,
                    before_image_json: Some(before),
                    after_image_json: Some(after),
                    executed_sql: "UPDATE orders SET status=$1 WHERE id=$2".into(),
                    timestamp_utc: Utc::now(),
                    transaction_id: Uuid::new_v4(),
                    undone_at: None,
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/changes_tests.rs"]
mod tests;
