//! Export and import of the workspace profile: connections and saved queries, never passwords.

use std::path::PathBuf;
use std::sync::Arc;

use db_pro_runtime::{
    export_profile, import_profile, parse_profile, write_profile, DbProRuntime, ImportAction, ImportOptions,
    ImportedConnection, OnConflict, WorkspaceProfile,
};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::label::Label;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
};
use gpui_kit::{div, AnyElement, Context, Global, IntoElement, ParentElement as _, Styled as _};

use super::{SettingsEvent, SettingsPanel};
use crate::app::tokens;
use crate::ui::{keyed_label, scoped};

const CONFLICT_CHOICES: [(&str, OnConflict, &str); 3] = [
    ("profile-conflict-skip", OnConflict::Skip, "Skip"),
    ("profile-conflict-overwrite", OnConflict::Overwrite, "Overwrite"),
    ("profile-conflict-rename", OnConflict::Rename, "Rename"),
];

/// Gives Settings the runtime that profiles are read from and written to.
pub(crate) struct ProfilePort(pub(crate) Arc<DbProRuntime>);

impl Global for ProfilePort {}

#[derive(Default)]
pub(in crate::settings) struct ProfileState {
    busy: bool,
    status: Option<Result<String, String>>,
    pending: Option<PendingImport>,
}

/// A profile that was read, and what importing it would do.
struct PendingImport {
    profile: Arc<WorkspaceProfile>,
    on_conflict: OnConflict,
    preview: Vec<ImportedConnection>,
}

/// What will happen to one connection, and the password it still needs.
fn describe(connection: &ImportedConnection) -> (String, Option<String>) {
    let action = match &connection.action {
        ImportAction::Create => "create".to_owned(),
        ImportAction::CreateAs(name) => format!("create as \"{name}\""),
        ImportAction::Overwrite => "overwrite".to_owned(),
        ImportAction::Skip => "skip, the name is taken".to_owned(),
    };
    let mut summary = format!("{} · {} · {action}", connection.name, connection.target);
    if connection.queries_added > 0 {
        summary.push_str(&format!(" · {} saved queries", connection.queries_added));
    }
    let secret = if connection.password_cleared {
        Some("Points somewhere else: its stored passwords are removed and must be entered again.".to_owned())
    } else {
        connection
            .missing_secret
            .as_ref()
            .map(|_| "Password still to be entered.".to_owned())
    };
    (summary, secret)
}

impl SettingsPanel {
    fn require_profile_runtime(&mut self, cx: &mut Context<Self>) -> Option<Arc<DbProRuntime>> {
        if let Some(port) = cx.try_global::<ProfilePort>() {
            return Some(Arc::clone(&port.0));
        }
        self.profile.status = Some(Err("Workspace profile service is unavailable.".to_owned()));
        cx.notify();
        None
    }

    fn export_workspace_profile(&mut self, cx: &mut Context<Self>) {
        let Some(runtime) = self.require_profile_runtime(cx) else {
            return;
        };
        let handle = self.runtime_handle.clone();
        self.profile.busy = true;
        self.profile.status = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Export Workspace Profile")
                .set_file_name("db-pro-profile.json")
                .add_filter("Profile", &["json"])
                .save_file()
                .await;
            let status = match file {
                Some(file) => {
                    let path: PathBuf = file.path().to_path_buf();
                    let written = handle.spawn(async move {
                        let profile = export_profile(&runtime).await.map_err(|error| error.to_string())?;
                        // The save dialog has already asked about replacing the file.
                        write_profile(&path, &profile, true).map_err(|error| error.to_string())?;
                        Ok::<_, String>(format!(
                            "Exported {} connection(s) to {}. Saved query text is written as it is.",
                            profile.connections.len(),
                            path.display()
                        ))
                    });
                    Some(written.await.unwrap_or_else(|error| Err(error.to_string())))
                }
                None => None,
            };
            let shown = this.update(cx, |panel, cx| {
                panel.profile.busy = false;
                panel.profile.status = status;
                cx.notify();
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "settings closed before the profile export finished");
            }
        })
        .detach();
    }

    fn choose_profile_to_import(&mut self, cx: &mut Context<Self>) {
        if self.require_profile_runtime(cx).is_none() {
            return;
        }
        self.profile.busy = true;
        self.profile.status = None;
        self.profile.pending = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Import Workspace Profile")
                .add_filter("Profile", &["json"])
                .pick_file()
                .await;
            let parsed = match file {
                Some(file) => {
                    let text = String::from_utf8(file.read().await).map_err(|error| error.to_string());
                    Some(text.and_then(|text| parse_profile(&text).map_err(|error| error.to_string())))
                }
                None => None,
            };
            let shown = this.update(cx, |panel, cx| {
                panel.profile.busy = false;
                match parsed {
                    Some(Ok(profile)) => panel.preview_profile(Arc::new(profile), OnConflict::Skip, cx),
                    Some(Err(message)) => panel.profile.status = Some(Err(message)),
                    None => {}
                }
                cx.notify();
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "settings closed before the profile was read");
            }
        })
        .detach();
    }

    fn preview_profile(&mut self, profile: Arc<WorkspaceProfile>, on_conflict: OnConflict, cx: &mut Context<Self>) {
        self.run_profile_import(profile, on_conflict, true, cx);
    }

    fn run_profile_import(
        &mut self,
        profile: Arc<WorkspaceProfile>,
        on_conflict: OnConflict,
        dry_run: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(runtime) = self.require_profile_runtime(cx) else {
            return;
        };
        let options = ImportOptions {
            on_conflict,
            dry_run,
            ..Default::default()
        };
        let source = Arc::clone(&profile);
        let run = self.runtime_handle.spawn(async move {
            import_profile(&runtime, &source, options)
                .await
                .map_err(|error| error.to_string())
        });
        self.profile.busy = true;
        self.profile.status = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let report = run.await.unwrap_or_else(|error| Err(error.to_string()));
            let shown = this.update(cx, |panel, cx| {
                panel.profile.busy = false;
                match report {
                    Ok(preview) if dry_run => {
                        panel.profile.pending = Some(PendingImport {
                            profile,
                            on_conflict,
                            preview,
                        });
                    }
                    Ok(report) => {
                        panel.profile.pending = None;
                        let imported = report.iter().filter(|c| c.action != ImportAction::Skip).count();
                        let waiting = report.iter().filter(|c| c.missing_secret.is_some()).count();
                        panel.profile.status = Some(Ok(format!(
                            "Imported {imported} connection(s); {waiting} still need a password."
                        )));
                        cx.emit(SettingsEvent::ProfileImported);
                    }
                    Err(message) => {
                        // Some connections may already be in place.
                        panel.profile.pending = None;
                        panel.profile.status = Some(Err(message));
                        cx.emit(SettingsEvent::ProfileImported);
                    }
                }
                cx.notify();
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "settings closed before the profile import finished");
            }
        })
        .detach();
    }

    pub(in crate::settings) fn render_workspace_profile(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut group = GroupBox::new()
            .outline()
            .title("Workspace profile")
            .child(
                Label::new("Move connections and saved queries to another machine. Passwords are never exported.")
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("settings-profile-export")
                            .secondary()
                            .label("Export Profile…")
                            .disabled(self.profile.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.export_workspace_profile(cx))),
                    )
                    .child(
                        Button::new("settings-profile-import")
                            .secondary()
                            .label("Import Profile…")
                            .disabled(self.profile.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.choose_profile_to_import(cx))),
                    ),
            );
        if let Some(pending) = &self.profile.pending {
            group = group.child(self.render_import_preview(pending, cx));
        }
        match &self.profile.status {
            Some(Ok(message)) => group = group.child(Label::new(message.clone())),
            Some(Err(message)) => group = group.child(Label::new(message.clone()).text_color(cx.theme().danger)),
            None => {}
        }
        group.into_any_element()
    }

    fn render_import_preview(&self, pending: &PendingImport, cx: &mut Context<Self>) -> AnyElement {
        let mut choices = div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new("When a name is taken"));
        for (id, on_conflict, label) in CONFLICT_CHOICES {
            let profile = Arc::clone(&pending.profile);
            choices = choices.child(
                Button::new(id)
                    .small()
                    .label(label)
                    .selected(pending.on_conflict == on_conflict)
                    .disabled(self.profile.busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.preview_profile(Arc::clone(&profile), on_conflict, cx);
                    })),
            );
        }
        let mut list = div().flex().flex_col().gap_2().child(choices);
        for (index, connection) in pending.preview.iter().enumerate() {
            let (summary, secret) = describe(connection);
            let mut row = div().flex().flex_col().child(keyed_label(summary));
            if let Some(secret) = secret {
                row = row.child(keyed_label(secret).text_color(cx.theme().warning));
            }
            list = list.child(scoped(("profile-preview", index), row));
        }
        let (profile, on_conflict) = (Arc::clone(&pending.profile), pending.on_conflict);
        let changes = pending.preview.iter().any(|c| c.action != ImportAction::Skip);
        list.child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("settings-profile-apply")
                        .primary()
                        .label("Import")
                        .disabled(self.profile.busy || !changes)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.run_profile_import(Arc::clone(&profile), on_conflict, false, cx);
                        })),
                )
                .child(
                    Button::new("settings-profile-cancel")
                        .ghost()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.profile.pending = None;
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/profile_tests.rs"]
mod tests;
