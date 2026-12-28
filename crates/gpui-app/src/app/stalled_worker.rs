//! The banner shown while the runtime worker is stuck on one command.

use db_pro_protocol::{UiCommand, UiEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{div, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::MigrationShell;
use crate::ui::keyed_label;

impl MigrationShell {
    pub(super) fn handle_worker_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::WorkerStalled { operation } => self.stalled_operation = Some(operation.clone()),
            UiEvent::WorkerRecovered { operation, abandoned } => {
                self.stalled_operation = None;
                if *abandoned {
                    self.feedback.notify_warning(
                        "Stopped waiting",
                        format!("{operation} may or may not have taken effect. Check before retrying."),
                    );
                }
            }
            _ => return false,
        }
        true
    }

    fn abandon_stalled_command(&mut self) {
        let request_id = self.bridge.next_request_id();
        if self
            .bridge
            .send(UiCommand::AbandonStalledCommand { request_id })
            .is_err()
        {
            self.error = Some("Runtime command channel is closed".to_owned());
        }
    }

    pub(super) fn render_stalled_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let operation = self.stalled_operation.as_ref()?;
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .px_3()
                .py_1()
                .bg(cx.theme().warning.opacity(0.15))
                .child(keyed_label(format!(
                    "{operation} has not finished. Other actions are waiting for it."
                )))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Label::new("Stopping may leave it half done.").text_color(cx.theme().muted_foreground))
                        .child(
                            Button::new("stalled-worker-abandon")
                                .small()
                                .warning()
                                .label("Stop waiting")
                                .on_click(cx.listener(|this, _, _, _| this.abandon_stalled_command())),
                        ),
                )
                .into_any_element(),
        )
    }
}
