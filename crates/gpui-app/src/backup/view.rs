use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::{BackupOperation, BackupPanel, PickerTarget};

impl Render for BackupPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl BackupPanel {
    fn render_header(&self, cx: &Context<Self>) -> AnyElement {
        let title_row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(tokens::text_panel_title())
                    .font_semibold()
                    .child(Label::new("Backup and restore")),
            )
            .child(
                Tag::secondary()
                    .outline()
                    .xsmall()
                    .child(self.connection.driver.clone()),
            );
        let sub = muted(format!("{} · {}", self.connection.name, self.connection.database), cx);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .min_w(px(0.))
                    .child(title_row)
                    .child(sub),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1p5();
        if let Some((_, operation)) = self.pending {
            let msg = match operation {
                BackupOperation::Backup => "Creating backup…",
                BackupOperation::Restore => "Restoring database…",
            };
            feedback = feedback.child(spinner_row(msg, cx));
        }
        if let Some(target) = self.picker {
            let msg = match target {
                PickerTarget::Backup => "Opening save dialog…",
                PickerTarget::Restore => "Opening file dialog…",
            };
            feedback = feedback.child(spinner_row(msg, cx));
        }
        if let Some(error) = &self.error {
            feedback = feedback.child(Alert::error("backup-error", error.clone()).small());
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(Alert::success("backup-notice", notice.clone()).small());
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.restore_confirmation {
            return div().into_any_element();
        }
        let summary = format!(
            "Restore `{}` into {} ({})? This overwrites the target database.",
            self.restore_path, self.connection.name, self.connection.database,
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(Alert::warning("backup-restore-warn", summary).small())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("backup-confirm-restore")
                            .danger()
                            .small()
                            .label("Confirm restore")
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_restore(cx))),
                    )
                    .child(
                        Button::new("backup-cancel-restore")
                            .secondary()
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_restore_confirmation(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_backup_restore() {
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .child(Alert::warning("backup-unsupported", self.provider_hint()).small())
                .child(
                    Empty::new().min_h(px(180.)).header(
                        EmptyHeader::new()
                            .media(
                                EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                                    Icon::new(LucideIcon::Archive)
                                        .size(px(20.))
                                        .text_color(cx.theme().muted_foreground),
                                ),
                            )
                            .title(EmptyTitle::new().child(Label::new("Backup & restore unavailable")))
                            .description(EmptyDescription::new().child(Label::new(
                                "Switch to a PostgreSQL or SQLite connection to run backups or restores.",
                            ))),
                    ),
                )
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .pr_2()
            .child(Alert::info("backup-provider-hint", self.provider_hint()).small())
            .child(self.render_backup_form(cx))
            .child(self.render_restore_form(cx))
            .into_any_element()
    }

    fn render_backup_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.pending.is_some() || self.picker.is_some() || self.restore_confirmation;
        let creating = self
            .pending
            .is_some_and(|(_, operation)| operation == BackupOperation::Backup);
        GroupBox::new()
            .outline()
            .title("Backup destination")
            .child(path_box(
                &self.backup_path,
                "No destination selected. Choose a path to create a backup.",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("backup-pick-destination")
                            .secondary()
                            .small()
                            .icon(LucideIcon::FolderOpen)
                            .label(if self.picker == Some(PickerTarget::Backup) {
                                "Opening…"
                            } else {
                                "Choose path"
                            })
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.pick_path(PickerTarget::Backup, cx))),
                    )
                    .child(
                        Button::new("backup-create")
                            .primary()
                            .small()
                            .label(if creating { "Creating…" } else { "Create backup" })
                            .disabled(busy || self.backup_path.trim().is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.create_backup(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_restore_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.pending.is_some() || self.picker.is_some() || self.restore_confirmation;
        GroupBox::new()
            .outline()
            .title("Restore from backup")
            .child(path_box(
                &self.restore_path,
                "No backup file selected. Choose a file to restore.",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("backup-pick-restore-file")
                            .secondary()
                            .small()
                            .icon(LucideIcon::FolderOpen)
                            .label(if self.picker == Some(PickerTarget::Restore) {
                                "Opening…"
                            } else {
                                "Choose file"
                            })
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.pick_path(PickerTarget::Restore, cx))),
                    )
                    .child(
                        Button::new("backup-review-restore")
                            .danger()
                            .small()
                            .label("Restore database")
                            .disabled(busy || self.restore_path.trim().is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.request_restore_confirmation(cx))),
                    ),
            )
            .into_any_element()
    }
}

fn spinner_row(text: &str, cx: &Context<BackupPanel>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(Spinner::new().xsmall().color(cx.theme().primary))
        .child(muted(text.to_owned(), cx))
        .into_any_element()
}

fn path_box(path: &str, empty: &str, cx: &Context<BackupPanel>) -> AnyElement {
    if path.is_empty() {
        return muted(empty.to_owned(), cx);
    }
    div()
        .w_full()
        .px_2p5()
        .py_1p5()
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .truncate()
        .font_family("monospace")
        .text_size(tokens::text_caption())
        .child(Label::new(path.to_owned()))
        .into_any_element()
}

fn muted(text: String, cx: &Context<BackupPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
