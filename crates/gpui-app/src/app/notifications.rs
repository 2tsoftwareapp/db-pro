//! Centralized toast notifications and bounded 50-entry feedback log.

use crate::app::tokens;
use crate::ui::scoped;
use std::collections::VecDeque;

use chrono::Local;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    label::Label,
    notification::Notification,
    popover::Popover,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Anchor, AnyElement, App, ClipboardItem, Context, IntoElement as _, ParentElement as _, Styled as _,
    WeakEntity, Window,
};

use super::i18n::tr;
use super::MigrationShell;

pub(crate) const MAX_FEEDBACK_ENTRIES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FeedbackLevel {
    Info,
    Success,
    Warning,
    Error,
}

impl FeedbackLevel {
    fn icon(self) -> LucideIcon {
        match self {
            Self::Info => LucideIcon::Info,
            Self::Success => LucideIcon::CircleCheck,
            Self::Warning => LucideIcon::TriangleAlert,
            Self::Error => LucideIcon::CircleX,
        }
    }

    fn color(self, cx: &App) -> gpui_kit::Hsla {
        match self {
            Self::Info => cx.theme().info,
            Self::Success => cx.theme().success,
            Self::Warning => cx.theme().warning,
            Self::Error => cx.theme().danger,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FeedbackEntry {
    pub(crate) id: u64,
    pub(crate) level: FeedbackLevel,
    pub(crate) title: String,
    pub(crate) detail: String,
    pub(crate) timestamp: String,
    pub(crate) unread: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToastAction {
    pub(crate) label: String,
    pub(crate) url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QueuedToast {
    pub(crate) level: FeedbackLevel,
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) action: Option<ToastAction>,
}

#[derive(Debug, Default)]
pub(crate) struct FeedbackLog {
    next_id: u64,
    entries: VecDeque<FeedbackEntry>,
}

impl FeedbackLog {
    pub(crate) fn push(&mut self, level: FeedbackLevel, title: impl Into<String>, detail: impl Into<String>) {
        let timestamp = Local::now().format("%H:%M:%S").to_string();
        self.record_with_timestamp(level, title, detail, timestamp);
    }

    fn push_read(&mut self, level: FeedbackLevel, title: impl Into<String>, detail: impl Into<String>) {
        self.push(level, title, detail);
        if let Some(entry) = self.entries.front_mut() {
            entry.unread = false;
        }
    }

    pub(crate) fn record_with_timestamp(
        &mut self,
        level: FeedbackLevel,
        title: impl Into<String>,
        detail: impl Into<String>,
        timestamp: impl Into<String>,
    ) {
        self.next_id += 1;
        if self.entries.len() >= MAX_FEEDBACK_ENTRIES {
            self.entries.pop_back();
        }
        self.entries.push_front(FeedbackEntry {
            id: self.next_id,
            level,
            title: title.into(),
            detail: detail.into(),
            timestamp: timestamp.into(),
            unread: true,
        });
    }

    pub(crate) fn unread_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.unread).count()
    }

    pub(crate) fn mark_all_read(&mut self) {
        for entry in &mut self.entries {
            entry.unread = false;
        }
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(crate) fn entries(&self) -> &VecDeque<FeedbackEntry> {
        &self.entries
    }

    pub(crate) fn latest(&self) -> Option<&FeedbackEntry> {
        self.entries.front()
    }
}

#[derive(Default)]
pub(crate) struct FeedbackState {
    log: FeedbackLog,
    pending_toasts: Vec<QueuedToast>,
    pub(super) popover_open: bool,
    pub(super) errors_only: bool,
}

impl FeedbackState {
    pub(crate) fn seed_capture_popover(&mut self) {
        self.log.clear();
        self.log.record_with_timestamp(
            FeedbackLevel::Success,
            "Connected",
            "Connected to Capture Sample (SQLite)",
            "22:51",
        );
        self.log.record_with_timestamp(
            FeedbackLevel::Info,
            "Locate table",
            "No active table found in the current tab or SQL editor.",
            "22:53",
        );
        self.popover_open = true;
    }

    pub(crate) fn notify_success(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.push_toast(FeedbackLevel::Success, title, message);
    }

    /// Records a routine success in the log & status bar without popping a floating toast.
    pub(crate) fn record_success(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.record(FeedbackLevel::Success, title, message);
    }

    fn record_error(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.record(FeedbackLevel::Error, title, message);
    }

    pub(super) fn notify_connection_outcome(
        &mut self,
        editor_open: bool,
        level: FeedbackLevel,
        title: &str,
        message: &str,
    ) {
        match (editor_open, level) {
            (true, FeedbackLevel::Success) => self.record_success(title, message),
            (true, FeedbackLevel::Error) => self.record_error(title, message),
            _ => self.push_toast(level, title, message),
        }
    }

    fn record(&mut self, level: FeedbackLevel, title: impl Into<String>, message: impl Into<String>) {
        if self.popover_open {
            self.log.push_read(level, title, message);
        } else {
            self.log.push(level, title, message);
        }
    }

    pub(crate) fn notify_error(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.push_toast(FeedbackLevel::Error, title, message);
    }

    pub(crate) fn notify_warning(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.push_toast(FeedbackLevel::Warning, title, message);
    }

    pub(crate) fn notify_info(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.push_toast(FeedbackLevel::Info, title, message);
    }

    pub(crate) fn notify_info_with_link(
        &mut self,
        title: impl Into<String>,
        message: impl Into<String>,
        action_label: impl Into<String>,
        url: impl Into<String>,
    ) {
        let title = title.into();
        let message = message.into();
        let url = url.into();
        let detail = format!("{message} ({url})");
        if self.popover_open {
            self.log.push_read(FeedbackLevel::Info, title.clone(), detail);
        } else {
            self.log.push(FeedbackLevel::Info, title.clone(), detail);
        }
        self.pending_toasts.push(QueuedToast {
            level: FeedbackLevel::Info,
            title,
            message,
            action: Some(ToastAction {
                label: action_label.into(),
                url,
            }),
        });
    }

    pub(crate) fn push_toast(&mut self, level: FeedbackLevel, title: impl Into<String>, message: impl Into<String>) {
        let title = title.into();
        let message = message.into();
        if self.popover_open {
            self.log.push_read(level, title.clone(), message.clone());
        } else {
            self.log.push(level, title.clone(), message.clone());
        }
        self.pending_toasts.push(QueuedToast {
            level,
            title,
            message,
            action: None,
        });
    }

    pub(crate) fn flush_toasts(&mut self, window: &mut Window, cx: &mut App) {
        for toast in self.pending_toasts.drain(..) {
            window.push_notification(build_notification(toast), cx);
        }
    }

    pub(crate) fn unread_count(&self) -> usize {
        self.log.unread_count()
    }

    pub(crate) fn latest(&self) -> Option<&FeedbackEntry> {
        self.log.latest()
    }

    pub(crate) fn set_popover_open(&mut self, open: bool) {
        self.popover_open = open;
        if open {
            self.log.mark_all_read();
        }
    }

    pub(crate) fn mark_all_read(&mut self) {
        self.log.mark_all_read();
    }

    pub(crate) fn clear(&mut self) {
        self.log.clear();
    }

    pub(crate) fn snapshot_entries(&self) -> Vec<FeedbackEntry> {
        self.log.entries().iter().cloned().collect()
    }
}

fn build_notification(toast: QueuedToast) -> Notification {
    let mut note = match toast.level {
        FeedbackLevel::Info => Notification::info(toast.message),
        FeedbackLevel::Success => Notification::success(toast.message),
        FeedbackLevel::Warning => Notification::warning(toast.message),
        FeedbackLevel::Error => Notification::error(toast.message),
    }
    .placement(Anchor::BottomRight);
    if !toast.title.is_empty() {
        note = note.title(toast.title);
    }
    if let Some(action) = toast.action {
        note = note.action(move |_, _, _| {
            let url = action.url.clone();
            Button::new("toast-open-url")
                .outline()
                .label(action.label.clone())
                .on_click(move |_, _, cx| cx.open_url(&url))
        });
    }
    note
}

impl MigrationShell {
    pub(super) fn render_notifications_bell(&self, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let unread = self.feedback.unread_count();
        let errors_only = self.feedback.errors_only;
        let entries = self.feedback.snapshot_entries();
        let shell = cx.weak_entity();
        let mut trigger = Button::new(id).ghost().xsmall().h(px(20.)).tooltip(if unread > 0 {
            format!("{unread} unread notifications")
        } else {
            tr("gpui.notifications_title")
        });
        if unread > 0 {
            let count_text = if unread > 9 {
                "9+".to_owned()
            } else {
                unread.to_string()
            };
            trigger = trigger.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(Icon::new(LucideIcon::Bell).size(px(13.)).text_color(cx.theme().warning))
                    .child(
                        div()
                            .px_1p5()
                            .h(px(15.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(tokens::radius_full())
                            .bg(cx.theme().danger)
                            .text_size(tokens::text_badge())
                            .font_bold()
                            .text_color(cx.theme().danger_foreground)
                            .child(count_text),
                    ),
            );
        } else {
            trigger = trigger.icon(Icon::new(LucideIcon::Bell).size(px(13.)).text_color(cx.theme().warning));
        }

        Popover::new(format!("{id}-popover"))
            .anchor(Anchor::TopRight)
            .open(self.feedback.popover_open)
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.feedback.set_popover_open(*open);
                cx.notify();
            }))
            .trigger(trigger)
            .content(move |_, _, cx| render_feedback_popover(&entries, unread, errors_only, shell.clone(), cx))
            .into_any_element()
    }
}

pub(crate) fn short_timestamp(timestamp: &str) -> &str {
    let trimmed = timestamp.trim();
    if trimmed.len() >= 5 && trimmed.as_bytes().get(2) == Some(&b':') {
        &trimmed[..5]
    } else {
        trimmed
    }
}

pub(crate) fn filter_visible_entries(entries: &[FeedbackEntry], errors_only: bool) -> Vec<&FeedbackEntry> {
    entries
        .iter()
        .filter(|entry| !errors_only || matches!(entry.level, FeedbackLevel::Error | FeedbackLevel::Warning))
        .collect()
}

fn render_feedback_popover(
    entries: &[FeedbackEntry],
    unread: usize,
    errors_only: bool,
    shell: WeakEntity<MigrationShell>,
    cx: &App,
) -> AnyElement {
    let visible = filter_visible_entries(entries, errors_only);
    let header = render_popover_header(entries.len(), unread, errors_only, shell, cx);
    let body = if visible.is_empty() {
        div()
            .py_6()
            .px_4()
            .flex()
            .items_center()
            .justify_center()
            .text_size(tokens::text_caption())
            .text_color(cx.theme().muted_foreground)
            .child(
                Label::new(tr(if errors_only {
                    "gpui.notifications_no_errors"
                } else {
                    "gpui.notifications_empty"
                }))
                .text_color(cx.theme().muted_foreground),
            )
            .into_any_element()
    } else {
        let mut list = div().flex().flex_col().gap_1().w_full();
        for entry in visible {
            list = list.child(scoped(("notification", entry.id), render_feedback_entry(entry, cx)));
        }
        div()
            .max_h(px(340.))
            .w_full()
            .overflow_y_scrollbar()
            .child(list)
            .into_any_element()
    };

    div()
        .w(px(400.))
        .flex()
        .flex_col()
        .gap_2()
        .child(header)
        .child(body)
        .into_any_element()
}

fn render_popover_header(
    count: usize,
    unread: usize,
    errors_only: bool,
    shell: WeakEntity<MigrationShell>,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .pb_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(tokens::text_ui())
                        .child(Label::new(tr("gpui.notifications_title")).font_semibold())
                        .when(unread > 0, |this| this.child(render_unread_badge(unread, cx)))
                        .when(unread == 0 && count > 0, |this| {
                            this.child(render_count_badge(count, cx))
                        }),
                )
                .child(render_popover_actions(shell.clone(), count > 0, unread > 0)),
        )
        .child(render_timeline_filter_row(errors_only, shell, cx))
        .into_any_element()
}

fn render_timeline_filter_row(errors_only: bool, shell: WeakEntity<MigrationShell>, cx: &App) -> AnyElement {
    let all_shell = shell.clone();
    let issues_shell = shell;
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child("Timeline"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("notifications-filter-all")
                        .xsmall()
                        .when(errors_only, |button| button.ghost())
                        .when(!errors_only, |button| button.secondary())
                        .label(tr("gpui.notifications_all"))
                        .on_click(move |_, _, cx| {
                            let _ = all_shell.update(cx, |this, cx| {
                                this.feedback.errors_only = false;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    Button::new("notifications-filter-errors")
                        .xsmall()
                        .when(errors_only, |button| button.secondary())
                        .when(!errors_only, |button| button.ghost())
                        .label(tr("gpui.notifications_errors"))
                        .on_click(move |_, _, cx| {
                            let _ = issues_shell.update(cx, |this, cx| {
                                this.feedback.errors_only = true;
                                cx.notify();
                            });
                        }),
                ),
        )
        .into_any_element()
}

fn render_unread_badge(unread: usize, cx: &App) -> AnyElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded(tokens::radius_full())
        .bg(cx.theme().primary)
        .text_size(tokens::text_badge())
        .font_semibold()
        .text_color(cx.theme().primary_foreground)
        .child(format!("{unread} new"))
        .into_any_element()
}

fn render_count_badge(count: usize, cx: &App) -> AnyElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded(tokens::radius_xs())
        .bg(cx.theme().secondary)
        .text_size(tokens::text_badge())
        .text_color(cx.theme().muted_foreground)
        .child(format!("{count}"))
        .into_any_element()
}

fn render_popover_actions(shell: WeakEntity<MigrationShell>, has_entries: bool, has_unread: bool) -> AnyElement {
    let read_shell = shell.clone();
    let clear_shell = shell;
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            Button::new("notifications-mark-read")
                .ghost()
                .xsmall()
                .icon(LucideIcon::CheckCheck)
                .label("Mark all read")
                .disabled(!has_unread && !has_entries)
                .on_click(move |_, _, cx| {
                    let _ = read_shell.update(cx, |this, cx| {
                        this.feedback.mark_all_read();
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::new("notifications-clear")
                .ghost()
                .xsmall()
                .label("Clear all")
                .disabled(!has_entries)
                .on_click(move |_, _, cx| {
                    let _ = clear_shell.update(cx, |this, cx| {
                        this.feedback.clear();
                        cx.notify();
                    });
                }),
        )
        .into_any_element()
}

fn render_feedback_entry(entry: &FeedbackEntry, cx: &App) -> AnyElement {
    let accent = entry.level.color(cx);
    div()
        .flex()
        .items_start()
        .gap_2()
        .p_2()
        .rounded(tokens::radius_sm())
        .when(entry.unread, |this| this.bg(cx.theme().list_active))
        .child(
            div()
                .pt_0p5()
                .child(Icon::new(entry.level.icon()).size(px(14.)).text_color(accent)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap_0p5()
                .child(render_entry_header(entry, cx))
                .when(!entry.detail.is_empty(), |this| {
                    this.child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(entry.detail.clone()),
                    )
                }),
        )
        .into_any_element()
}

fn render_entry_header(entry: &FeedbackEntry, cx: &App) -> AnyElement {
    let copy_payload = if entry.detail.is_empty() {
        entry.title.clone()
    } else {
        format!("{}: {}", entry.title, entry.detail)
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_size(tokens::text_caption())
                .child(Label::new(entry.title.clone()).font_semibold()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .text_size(tokens::text_badge())
                        .text_color(cx.theme().muted_foreground)
                        .child(short_timestamp(&entry.timestamp).to_owned()),
                )
                .child(
                    Button::new(("notifications-copy", entry.id))
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::Copy)
                        .tooltip(tr("gpui.notifications_copy"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_payload.clone()));
                        }),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/notifications_tests.rs"]
mod tests;
