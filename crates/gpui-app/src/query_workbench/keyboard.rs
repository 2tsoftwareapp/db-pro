use gpui_kit::component::input::{EditorState, InputEvent};
use gpui_kit::gpui::Subscription;
use gpui_kit::{App, Context, Entity};

use super::QueryWorkbench;

pub(super) fn subscribe_editor(
    editor: &Entity<EditorState>,
    tab_id: String,
    cx: &mut Context<QueryWorkbench>,
) -> Subscription {
    cx.subscribe(editor, move |workbench, _, event: &InputEvent, cx| {
        if matches!(
            event,
            InputEvent::PressEnter {
                secondary: true,
                shift: false
            }
        ) {
            workbench.run_tab(&tab_id, cx);
            cx.notify();
        }
    })
}

pub(super) fn run_shortcut(cx: &App) -> &'static str {
    if cx.platform_info().is_mac() {
        "⌘↵"
    } else {
        "Ctrl+Enter"
    }
}
