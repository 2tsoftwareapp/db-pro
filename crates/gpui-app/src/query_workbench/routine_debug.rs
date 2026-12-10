//! Catalog-only check of whether PL/pgSQL debugging is possible on this server.

use crate::app::tokens;
use db_pro_core::domain::routine_debug::{RoutineDebugProbe, RoutineDebugState};
use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::QueryWorkbench;

const INSTALL_GUIDE: &str = "Manual setup (DBA): add plugin_debugger to shared_preload_libraries, restart \
PostgreSQL, then run CREATE EXTENSION plugin_debugger in the target database.";
const STEPPING_NOTE: &str = "Breakpoints, stepping and variable watch are not implemented.";

#[derive(Default)]
pub(super) struct RoutineDebug {
    request: Option<RequestId>,
    probe: Option<RoutineDebugProbe>,
    error: Option<String>,
}

/// State title, reason and, when the server needs preparing, the DBA instructions.
fn describe(probe: &RoutineDebugProbe) -> (&'static str, String, Option<&'static str>) {
    match probe.state {
        RoutineDebugState::UnsupportedDriver => (
            "Not supported",
            "This engine has no server-side PL/pgSQL debugger.".to_owned(),
            None,
        ),
        RoutineDebugState::ProbeFailed => (
            "Probe failed",
            format!(
                "The catalog probe could not read this server: {}",
                probe.probe_error.as_deref().unwrap_or("no detail")
            ),
            None,
        ),
        RoutineDebugState::ExtensionMissing => (
            "Extension missing",
            format!(
                "plugin_debugger (pldbgapi) is not installed on this PostgreSQL {} server.",
                probe.server_version
            ),
            Some(INSTALL_GUIDE),
        ),
        RoutineDebugState::ExtensionNotPreloaded => (
            "Not preloaded",
            "The extension is installed but plugin_debugger is not in shared_preload_libraries.".to_owned(),
            Some(INSTALL_GUIDE),
        ),
        RoutineDebugState::ServerReady => (
            "Server ready",
            "The server side is ready; DB Pro has no pldbgapi client yet.".to_owned(),
            None,
        ),
    }
}

impl QueryWorkbench {
    fn probe_routine_debug(&mut self, cx: &mut Context<Self>) {
        if self.routine_debug.request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let sent = self.bridge.send(UiCommand::ProbeRoutineDebug {
            request_id,
            connection_id: self.connection.id.clone(),
        });
        match sent {
            Ok(()) => {
                self.routine_debug.request = Some(request_id);
                self.routine_debug.error = None;
            }
            Err(_) => self.routine_debug.error = Some("Runtime command channel is closed".to_owned()),
        }
        cx.notify();
    }

    pub(super) fn on_routine_debug_event(&mut self, event: &UiEvent) -> bool {
        let debug = &mut self.routine_debug;
        match event {
            UiEvent::RoutineDebugProbeLoaded {
                request_id,
                connection_id,
                probe,
            } if debug.request == Some(*request_id) && connection_id == &self.connection.id => {
                debug.request = None;
                debug.probe = Some(probe.clone());
                true
            }
            UiEvent::QueryFailed { request_id, message } if debug.request == Some(*request_id) => {
                debug.request = None;
                debug.error = Some(message.clone());
                true
            }
            _ => false,
        }
    }

    pub(super) fn render_routine_debug(&self, cx: &mut Context<Self>) -> AnyElement {
        let debug = &self.routine_debug;
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let note = |text: String| {
            div()
                .text_size(tokens::text_caption())
                .text_color(muted)
                .child(Label::new(text).text_color(muted))
        };
        let label = if debug.request.is_some() {
            "Checking…"
        } else {
            "Check debug support"
        };
        let mut panel = div().flex().flex_col().gap_1().child(
            Button::new("routine-debug-probe")
                .secondary()
                .label(label)
                .disabled(debug.request.is_some())
                .on_click(cx.listener(|this, _, _, cx| this.probe_routine_debug(cx))),
        );
        if let Some(probe) = &debug.probe {
            let (title, reason, guide) = describe(probe);
            panel = panel.child(Label::new(title)).child(note(reason));
            if let Some(guide) = guide {
                panel = panel.child(note(guide.to_owned()));
            }
            panel = panel.child(note(STEPPING_NOTE.to_owned()));
        }
        if let Some(error) = &debug.error {
            panel = panel.child(Label::new(error.clone()).text_color(danger));
        }
        panel.into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/routine_debug_tests.rs"]
mod tests;
