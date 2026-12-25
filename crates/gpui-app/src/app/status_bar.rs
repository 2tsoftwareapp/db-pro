//! Bottom IDE StatusBar fed via a clean `StatusBarSnapshot`.

use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    spinner::Spinner,
    status_bar::StatusBar,
    ActiveTheme as _, Selectable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::command_palette::{PaletteMode, QuickOpenScope};
use super::i18n::tr;
use super::islands_welcome_center::shortcut_label;
use super::notifications::FeedbackLevel;
use super::query_view::shows_files_panel;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

#[derive(Debug, Clone)]
pub(crate) struct StatusBarSnapshot {
    pub(crate) connection_name: String,
    pub(crate) driver: String,
    pub(crate) database: String,
    pub(crate) readonly: bool,
    pub(crate) in_transaction: bool,
    pub(crate) session_lost_label: Option<&'static str>,
    pub(crate) is_running: bool,
    pub(crate) is_restoring: bool,
    pub(crate) last_feedback: Option<(FeedbackLevel, String)>,
    pub(crate) query_summary: Option<String>,
    pub(crate) cursor_position: Option<(usize, usize)>,
    /// `§n` of the statement under the cursor, when the script has several.
    pub(crate) cursor_statement: Option<usize>,
    pub(crate) schema_summary: Option<String>,
    /// Whether this section can show the files panel next to it.
    pub(crate) files_panel: bool,
    pub(crate) ui_zoom: f32,
}

impl MigrationShell {
    pub(super) fn status_bar_snapshot(&self, cx: &Context<Self>) -> Option<StatusBarSnapshot> {
        let workspace = self.active_workspace()?;
        let query = workspace.query.read(cx);
        let in_transaction = query.holds_transaction();
        let session_lost_label = query.session_lost_label();
        let is_running = self.pending_disconnect.is_some()
            || query.connection_close_blocker()
                == Some("Wait for running queries to finish before closing this connection.");
        let on_query = workspace.section == WorkspaceSection::Query;
        let subview_summary = on_query.then(|| query.subview_status_summary()).flatten();
        let on_sql_editor = on_query && workspace.mongodb.is_none() && subview_summary.is_none();
        let cursor_position = on_sql_editor.then(|| query.cursor_position(cx));
        let schema_summary = workspace
            .mongodb
            .is_none()
            .then(|| query.schema_status_summary(cx))
            .flatten();
        let export_summary = on_query.then(|| query.export_status_summary(cx)).flatten();
        let query_summary = if let Some(summary) = export_summary.or(subview_summary) {
            Some(summary)
        } else if on_sql_editor {
            self.last_query_summaries.get(&workspace.connection.id).cloned()
        } else {
            None
        };

        Some(StatusBarSnapshot {
            connection_name: workspace.connection.name.clone(),
            driver: workspace.connection.driver.clone(),
            database: workspace.connection.database.clone(),
            readonly: workspace.connection.readonly,
            in_transaction,
            session_lost_label,
            is_running,
            is_restoring: self.restoring_session.is_some(),
            last_feedback: self.status_feedback(),
            query_summary,
            cursor_position,
            cursor_statement: on_sql_editor.then(|| query.cursor_statement(cx)).flatten(),
            schema_summary,
            files_panel: shows_files_panel(workspace.section),
            ui_zoom: super::preferences::current_ui_zoom(cx),
        })
    }

    /// Latest notification; "Connected" is left out because the bar already shows it.
    fn status_feedback(&self) -> Option<(FeedbackLevel, String)> {
        self.feedback
            .latest()
            .filter(|entry| !(entry.level == FeedbackLevel::Success && entry.title.eq_ignore_ascii_case("Connected")))
            .map(|entry| (entry.level, format_feedback_summary(&entry.title, &entry.detail)))
    }

    pub(super) fn render_status_bar(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        StatusBar::new()
            .h(tokens::shell_status_bar_height(cx))
            .px_4()
            .text_size(tokens::shell_caption(cx))
            .font_family(cx.theme().mono_font_family.clone())
            .left(self.render_status_left(snapshot, cx))
            .child(self.render_status_center(snapshot, cx))
            .right(self.render_status_right(snapshot, cx))
            .into_any_element()
    }

    fn render_status_center(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        if snapshot.is_restoring {
            return div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child(
                    div()
                        .text_color(cx.theme().foreground)
                        .child(tr("gpui.status_restoring")),
                )
                .into_any_element();
        }
        if snapshot.is_running {
            return div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child(div().text_color(cx.theme().foreground).child(tr("gpui.status_running")))
                .into_any_element();
        }
        if let Some((level, message)) = &snapshot.last_feedback {
            let color = match level {
                FeedbackLevel::Error => cx.theme().danger,
                FeedbackLevel::Warning => cx.theme().warning,
                FeedbackLevel::Success => cx.theme().success,
                FeedbackLevel::Info => cx.theme().muted_foreground,
            };
            let label = truncate_status(message, 68);
            return Button::new("status-bar-feedback-trigger")
                .ghost()
                .xsmall()
                .h(px(20.))
                .min_w_0()
                .flex_shrink_1()
                .child(div().min_w_0().truncate().child(label))
                .text_color(color)
                .tooltip(tr("gpui.notifications_title"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.feedback.set_popover_open(!this.feedback.popover_open);
                    cx.notify();
                }))
                .into_any_element();
        }
        div().into_any_element()
    }

    fn render_status_left(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        let location = [
            Some(compact_database_label(&snapshot.database)).filter(|label| !label.is_empty()),
            snapshot.schema_summary.clone(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");

        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap_3()
            .child(self.render_connection_state(snapshot, cx))
            .child(self.render_connection_trigger(&connection_label(&snapshot.connection_name, &snapshot.driver), cx))
            .when(snapshot.readonly, |this| {
                this.child(render_status_pill(
                    "RO",
                    cx.theme().muted_foreground,
                    cx.theme().secondary,
                ))
            })
            .when(!location.is_empty(), |this| {
                this.child(div().min_w_0().truncate().child(location))
            })
            .child(ui_font(self.render_version_control_trigger(cx), cx))
            .into_any_element()
    }

    /// `Connected`, or a link back to the editor while a transaction is open.
    fn render_connection_state(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        let color = if snapshot.session_lost_label.is_some() {
            cx.theme().danger
        } else if snapshot.in_transaction {
            cx.theme().warning
        } else {
            cx.theme().success
        };
        let state = if let Some(label) = snapshot.session_lost_label {
            div().text_color(color).child(label).into_any_element()
        } else if snapshot.in_transaction {
            self.render_tx_open_button(cx).into_any_element()
        } else {
            div()
                .text_color(color)
                .child(tr("gpui.status_connected"))
                .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .child(div().size_1p5().rounded_full().bg(color))
            .child(state)
            .into_any_element()
    }

    fn render_connection_trigger(&self, name: &str, cx: &mut Context<Self>) -> Button {
        Button::new("status-bar-switch-connection")
            .ghost()
            .xsmall()
            .h(px(20.))
            .child(div().text_size(tokens::shell_caption(cx)).child(name.to_owned()))
            .tooltip(tr("gpui.connections_open_hub"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_palette_mode(
                    PaletteMode::QuickOpen {
                        scope: QuickOpenScope::Connections,
                    },
                    window,
                    cx,
                );
            }))
    }

    fn render_tx_open_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("status-bar-tx-open")
            .ghost()
            .xsmall()
            .h(px(20.))
            .label(tr("gpui.status_tx_open"))
            .text_color(cx.theme().warning)
            .on_click(cx.listener(|this, _, _, cx| this.show_section(WorkspaceSection::Query, cx)))
    }
}

impl MigrationShell {
    fn render_status_right(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        let reset_zoom_shortcut = if cfg!(target_os = "macos") { "⌘0" } else { "Ctrl+0" };
        let show_zoom = (snapshot.ui_zoom - super::theme::DEFAULT_UI_ZOOM).abs() > 0.005;
        div()
            .flex()
            .items_center()
            .gap_2()
            .when_some(snapshot.query_summary.as_ref(), |this, summary| {
                this.child(div().text_color(cx.theme().muted_foreground).child(summary.clone()))
                    .child(render_status_sep(cx))
            })
            .when_some(snapshot.cursor_position, |this, (line, col)| {
                let statement = snapshot
                    .cursor_statement
                    .map_or_else(String::new, |number| format!("§{number} · "));
                this.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{statement}Ln {line}, Col {col}")),
                )
                .child(render_status_sep(cx))
            })
            .when(show_zoom, |this| {
                this.child(
                    Button::new("status-bar-zoom-reset")
                        .ghost()
                        .xsmall()
                        .h(px(20.))
                        .label(format!("{:.0}%", snapshot.ui_zoom * 100.0))
                        .tooltip(format!("Reset zoom to 100% ({reset_zoom_shortcut})"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.reset_zoom(window, cx);
                        })),
                )
                .child(render_status_sep(cx))
            })
            .child(div().text_color(cx.theme().muted_foreground).child("UTF-8"))
            .child(render_status_sep(cx))
            .child(self.render_panel_toggles(snapshot, cx))
            .child(render_status_sep(cx))
            .child(ui_font(self.render_notifications_bell("workspace-status-bell", cx), cx))
            .into_any_element()
    }

    fn render_panel_toggles(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .child(
                Button::new("status-bar-services")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::PanelBottom)
                    .selected(self.services_open)
                    .tooltip(format!(
                        "{} ({})",
                        tr("gpui.toggle_services"),
                        shortcut_label("view.toggle_services", cx)
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.services_open = !this.services_open;
                        cx.notify();
                    })),
            )
            .when(snapshot.files_panel, |this| {
                this.child(
                    Button::new("status-bar-files")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::PanelRight)
                        .selected(self.workspace_files_open)
                        .tooltip(tr("gpui.toggle_files"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.workspace_files_open = !this.workspace_files_open;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }
}

/// `name (driver)`, unless the user already put the driver in the name.
fn connection_label(name: &str, driver: &str) -> String {
    if name.to_lowercase().contains(&driver.to_lowercase()) {
        name.to_owned()
    } else {
        format!("{name} ({driver})")
    }
}

fn compact_database_label(database: &str) -> String {
    if database.contains('/') || database.contains('\\') {
        std::path::Path::new(database)
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| database.to_owned())
    } else {
        database.to_owned()
    }
}

fn render_status_pill(label: &str, text_color: gpui_kit::Hsla, bg: gpui_kit::Hsla) -> AnyElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded(tokens::radius_xs())
        .bg(bg)
        .text_size(tokens::text_badge())
        .text_color(text_color)
        .child(label.to_owned())
        .into_any_element()
}

/// Popovers inherit the font of their trigger; keep the bar's monospace out of them.
fn ui_font(trigger: AnyElement, cx: &gpui_kit::App) -> AnyElement {
    div()
        .font_family(cx.theme().font_family.clone())
        .child(trigger)
        .into_any_element()
}

fn render_status_sep(cx: &gpui_kit::App) -> AnyElement {
    div().w(px(1.)).h(px(12.)).bg(cx.theme().border).into_any_element()
}

fn format_feedback_summary(title: &str, detail: &str) -> String {
    let title = title.trim();
    let detail = detail.trim();
    if detail.is_empty() {
        return title.to_owned();
    }
    if title.is_empty() || detail.to_ascii_lowercase().starts_with(&title.to_ascii_lowercase()) {
        return detail.to_owned();
    }
    format!("{title}: {detail}")
}

fn truncate_status(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

#[cfg(test)]
#[path = "tests/status_bar_tests.rs"]
mod tests;
