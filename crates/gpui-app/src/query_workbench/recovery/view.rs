//! Banners for a failed transaction / a lost session, and the rollback review dialog.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton,
    ParentElement as _, Styled as _,
};

use super::{shows_failed_transaction_banner, LostKind, LostSession};
use crate::app::tokens;
use crate::query_workbench::QueryWorkbench;

/// Banner above the editor: the open transaction's failure, or a lost session.
/// Only one shows at a time; a lost session takes priority because it blocks
/// every tab, not only the one that held the transaction.
pub(in crate::query_workbench) fn render_recovery_banner(
    workbench: &QueryWorkbench,
    cx: &mut Context<QueryWorkbench>,
) -> Option<AnyElement> {
    if shows_failed_transaction_banner(
        workbench.active_tab().tx_ledger.has_failed(),
        workbench.session_lost.is_some(),
    ) {
        return Some(render_failed_transaction_banner(workbench, cx));
    }
    workbench
        .session_lost
        .as_ref()
        .map(|lost| render_lost_session_banner(lost, cx))
}

fn banner_shell(accent: gpui_kit::Hsla, cx: &gpui_kit::App) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .mx_4()
        .my_2()
        .p_3()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(accent.opacity(0.5))
        .bg(accent.opacity(0.07))
}

fn render_failed_transaction_banner(workbench: &QueryWorkbench, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let accent = cx.theme().danger;
    let ledger = &workbench.active_tab().tx_ledger;
    let uncommitted = ledger.uncommitted_writes();
    let noun = if uncommitted == 1 { "update" } else { "updates" };
    banner_shell(accent, cx)
        .child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .text_color(accent)
                .child(Icon::new(LucideIcon::CircleAlert).small().mt_0p5())
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::MEDIUM)
                        .child("Transaction failed. Normal statements cannot proceed until recovery; no savepoint was established."),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "{uncommitted} uncommitted {noun} · Editor draft preserved"
                        )),
                )
                .child(
                    Button::new("recovery-review-rollback")
                        .danger()
                        .outline()
                        .small()
                        .icon(LucideIcon::Undo2)
                        .label("Review rollback")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_rollback_review();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

fn render_lost_session_banner(lost: &LostSession, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let accent = cx.theme().warning;
    let (title, hint) = lost_session_copy(lost);
    let body = banner_shell(accent, cx)
        .child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .text_color(accent)
                .child(Icon::new(LucideIcon::Unplug).small().mt_0p5())
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(title.to_owned())),
        )
        .child(
            div()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().muted_foreground)
                .child(lost.message.clone()),
        )
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(hint.to_owned()),
        )
        .children(lost.reconnect_error.as_ref().map(|error| {
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().danger)
                .child(format!("Reconnect failed: {error}"))
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(render_lost_session_status(lost, cx))
                .child(render_lost_session_actions(lost, cx)),
        );
    body.into_any_element()
}

/// Title and hint for the kind of loss, or for the reconnected-but-unverified state.
fn lost_session_copy(lost: &LostSession) -> (&'static str, &'static str) {
    match (lost.kind, lost.reconnected) {
        (LostKind::Dropped, false) => (
            "Connection dropped while a statement was in flight.",
            "Outcome unknown — verify before retrying. No automatic replay.",
        ),
        (LostKind::InFlight, false) => (
            "Connection dropped while a commit was in flight.",
            "The session ended before the server could confirm it. Outcome unknown — verify before retrying.",
        ),
        (LostKind::Idle, _) => (
            "Disconnected to free an idle session.",
            "Your tabs and drafts are unchanged. Reconnect to keep working.",
        ),
        (_, true) => (
            "New session · no statement from before the drop was replayed.",
            "Outcome unknown until verified. Re-fetch the row to see what the server actually holds.",
        ),
    }
}

/// The "Outcome unknown" / "Verified" pill, with a dismiss button once settled.
fn render_lost_session_status(lost: &LostSession, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .when(lost.kind != LostKind::Idle, |row| {
            row.child(Tag::warning().outline().xsmall().child(if lost.verified {
                "Verified"
            } else {
                "Outcome unknown"
            }))
        })
        .when(lost.verified, |row| {
            row.child(
                Button::new("recovery-dismiss")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::X)
                    .tooltip("Dismiss")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_session_lost();
                        cx.notify();
                    })),
            )
        })
        .into_any_element()
}

/// Re-fetch / Reconnect / Mark verified, whichever apply to the current state.
fn render_lost_session_actions(lost: &LostSession, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let reconnecting = lost.reconnect_request.is_some();
    div()
        .flex()
        .items_center()
        .gap_2()
        .when(
            !reconnecting && lost.verify.is_some() && lost.reconnect_request.is_none(),
            |row| {
                row.child(
                    Button::new("recovery-verify-row")
                        .outline()
                        .small()
                        .icon(LucideIcon::Search)
                        .label("Re-fetch row")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.verify_lost_row(window, cx);
                            this.mark_outcome_verified();
                            cx.notify();
                        })),
                )
            },
        )
        .when(!lost.reconnected, |row| {
            row.child(
                Button::new("recovery-reconnect")
                    .primary()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .loading(reconnecting)
                    .disabled(reconnecting)
                    .label(if reconnecting {
                        "Reconnecting…"
                    } else {
                        "Reconnect to new session"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reconnect_connection();
                        cx.notify();
                    })),
            )
        })
        .when(lost.reconnected && !lost.verified && lost.verify.is_none(), |row| {
            row.child(
                Button::new("recovery-mark-verified")
                    .primary()
                    .small()
                    .label("Mark verified")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mark_outcome_verified();
                        cx.notify();
                    })),
            )
        })
        .into_any_element()
}

/// "Roll back failed transaction?" confirmation: what a `ROLLBACK` discards.
pub(in crate::query_workbench) fn render_rollback_dialog(
    workbench: &QueryWorkbench,
    cx: &mut Context<QueryWorkbench>,
) -> Option<AnyElement> {
    if !workbench.active_tab().rollback_review_open {
        return None;
    }
    let ledger = &workbench.active_tab().tx_ledger;
    let discarded = ledger.discarded_by_rollback(None);
    let savepoint_count = ledger.savepoints().count();
    let step_count = ledger.steps().len();
    let colors = cx.theme().colors;
    let card = div()
        .id("rollback-review-dialog")
        .flex()
        .flex_col()
        .gap_3()
        .w(tokens::grid_dialog_width())
        .max_w_full()
        .p_4()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(colors.border)
        .bg(colors.popover)
        .text_color(colors.popover_foreground)
        .text_size(tokens::text_ui())
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Icon::new(LucideIcon::TriangleAlert).small().text_color(colors.danger))
                .child(div().font_semibold().child("Roll back failed transaction?")),
        )
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(colors.muted_foreground)
                .child(format!(
                    "Sending ROLLBACK ends the current aborted manual transaction ({step_count} statement(s) \
                     since BEGIN) and discards all uncommitted work, including prior successful statements. \
                     Your SQL editor draft stays local."
                )),
        )
        .children((savepoint_count > 0).then(|| {
            div()
                .text_size(tokens::text_caption())
                .text_color(colors.muted_foreground)
                .child(format!(
                    "{savepoint_count} savepoint(s) were set in this transaction, but a full ROLLBACK \
                     clears them too; none was established before the failure itself."
                ))
        }))
        .child(
            div()
                .max_h(tokens::grid_dialog_list_height())
                .overflow_y_scrollbar()
                .rounded(tokens::radius_sm())
                .border_1()
                .border_color(colors.border)
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::text_caption())
                .children(discarded.iter().map(|step| {
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .border_b_1()
                        .border_color(colors.border)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(format!("Step {} · {}", step.number, step.summary())),
                        )
                        .child(div().flex_shrink_0().text_color(colors.danger).child("Discarded"))
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .child(div().min_w_0().truncate().child("Editor draft"))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(colors.muted_foreground)
                                .child("Stays local"),
                        ),
                ),
        )
        .child(
            div()
                .p_2()
                .rounded(tokens::radius_sm())
                .border_1()
                .border_color(colors.blue.alpha(0.4))
                .bg(colors.blue.alpha(0.08))
                .text_size(tokens::text_caption())
                .child(
                    "No savepoint was established, so this takes back every statement since BEGIN. Rolling back \
                     does not reverse external side effects or sequence increments.",
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("rollback-review-cancel")
                        .secondary()
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_rollback_review();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("rollback-review-confirm")
                        .danger()
                        .small()
                        .icon(LucideIcon::Undo2)
                        .label("Roll back transaction")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_rollback_review();
                            cx.notify();
                        })),
                ),
        );
    Some(
        div()
            .id("rollback-review-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(cx.theme().background.opacity(0.62))
            .occlude()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key.as_str() == "escape" {
                    this.close_rollback_review();
                }
                cx.stop_propagation();
            }))
            .child(card)
            .into_any_element(),
    )
}
