//! Bottom IDE StatusBar fed via a clean `StatusBarSnapshot`.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    spinner::Spinner,
    status_bar::StatusBar,
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::notifications::FeedbackLevel;
use super::theme::{driver_accent_color, driver_short_tag};
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

#[derive(Debug, Clone)]
pub(crate) struct StatusBarSnapshot {
    pub(crate) connection_name: String,
    pub(crate) driver: String,
    pub(crate) database: String,
    pub(crate) readonly: bool,
    pub(crate) section: WorkspaceSection,
    pub(crate) in_transaction: bool,
    pub(crate) is_running: bool,
    pub(crate) last_feedback: Option<(FeedbackLevel, String)>,
    pub(crate) query_summary: Option<String>,
    pub(crate) cursor_position: Option<(usize, usize)>,
    pub(crate) sidebar_collapsed: Option<bool>,
}

impl MigrationShell {
    pub(super) fn status_bar_snapshot(&self, cx: &Context<Self>) -> Option<StatusBarSnapshot> {
        let workspace = self.active_workspace()?;
        let query = workspace.query.read(cx);
        let in_transaction = query.holds_transaction();
        let is_running = self.pending_disconnect.is_some()
            || query.connection_close_blocker()
                == Some("Wait for running queries to finish before closing this connection.");
        let last_feedback = self
            .feedback
            .latest()
            .map(|entry| (entry.level, format!("{}: {}", entry.title, entry.detail)));
        let cursor_position = (workspace.section == WorkspaceSection::Query).then(|| query.cursor_position(cx));
        let sidebar_collapsed = (workspace.section == WorkspaceSection::Query).then(|| query.is_sidebar_collapsed());
        let query_summary = self.last_query_summaries.get(&workspace.connection.id).cloned();

        Some(StatusBarSnapshot {
            connection_name: workspace.connection.name.clone(),
            driver: workspace.connection.driver.clone(),
            database: workspace.connection.database.clone(),
            readonly: workspace.connection.readonly,
            section: workspace.section,
            in_transaction,
            is_running,
            last_feedback,
            query_summary,
            cursor_position,
            sidebar_collapsed,
        })
    }

    pub(super) fn render_status_bar(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        StatusBar::new()
            .h(px(26.))
            .px_3()
            .text_size(px(11.))
            .left(render_status_left(snapshot, cx))
            .child(self.render_status_center(snapshot, cx))
            .right(self.render_status_right(snapshot, cx))
            .into_any_element()
    }

    fn render_status_center(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        if snapshot.is_running {
            return div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child(div().text_color(cx.theme().foreground).child("Running…"))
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
                .label(label)
                .text_color(color)
                .tooltip("Open notifications log")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.feedback.set_popover_open(!this.feedback.popover_open);
                    cx.notify();
                }))
                .into_any_element();
        }
        div()
            .text_color(cx.theme().muted_foreground)
            .child(snapshot.section.label())
            .into_any_element()
    }
}

fn render_status_left(snapshot: &StatusBarSnapshot, cx: &gpui_kit::App) -> AnyElement {
    let status_dot = if snapshot.in_transaction {
        cx.theme().warning
    } else {
        cx.theme().success
    };
    let driver_color = driver_accent_color(&snapshot.driver, cx.theme());

    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().size(px(7.)).rounded(px(4.)).bg(status_dot))
        .child(
            div()
                .text_color(cx.theme().foreground)
                .child(snapshot.connection_name.clone()),
        )
        .child(render_status_pill(
            driver_short_tag(&snapshot.driver),
            driver_color,
            cx.theme().secondary,
        ))
        .when(!snapshot.database.is_empty(), |this| {
            this.child(
                div()
                    .max_w(px(200.))
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(snapshot.database.clone()),
            )
        })
        .when(snapshot.readonly, |this| {
            this.child(render_status_pill(
                "RO",
                cx.theme().muted_foreground,
                cx.theme().secondary,
            ))
        })
        .when(snapshot.in_transaction, |this| {
            this.child(render_status_pill("TX OPEN", cx.theme().warning, cx.theme().secondary))
        })
        .into_any_element()
}

impl MigrationShell {
    fn render_status_right(&self, snapshot: &StatusBarSnapshot, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .when_some(snapshot.query_summary.as_ref(), |this, summary| {
                this.child(div().text_color(cx.theme().muted_foreground).child(summary.clone()))
                    .child(render_status_sep(cx))
            })
            .when_some(snapshot.cursor_position, |this, (line, col)| {
                this.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Ln {line}, Col {col}")),
                )
                .child(render_status_sep(cx))
            })
            .child(div().text_color(cx.theme().muted_foreground).child("UTF-8"))
            .child(render_status_sep(cx))
            .child(
                Button::new("status-bar-sidebar-toggle")
                    .ghost()
                    .xsmall()
                    .h(px(20.))
                    .icon(LucideIcon::PanelLeft)
                    .tooltip(match snapshot.sidebar_collapsed {
                        Some(true) => "Show explorer sidebar (⌘B)",
                        _ => "Toggle explorer sidebar (⌘B)",
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_active_sidebar(cx);
                    })),
            )
            .into_any_element()
    }
}

fn render_status_pill(label: &str, text_color: gpui_kit::Hsla, bg: gpui_kit::Hsla) -> AnyElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded(px(4.))
        .bg(bg)
        .text_size(px(10.))
        .text_color(text_color)
        .child(label.to_owned())
        .into_any_element()
}

fn render_status_sep(cx: &gpui_kit::App) -> AnyElement {
    div().w(px(1.)).h(px(12.)).bg(cx.theme().border).into_any_element()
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
