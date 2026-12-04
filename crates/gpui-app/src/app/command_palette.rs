//! Ctrl/⌘+K palette over the shell: sections, connections and global actions.

use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    ActiveTheme as _, IndexPath,
    command::{Command, CommandItem, CommandState},
};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};

use super::MigrationShell;
use super::workspace_section::WorkspaceSection;

#[derive(Clone)]
enum PaletteAction {
    Section(WorkspaceSection),
    NewQuery,
    Connect(UiConnectionSummary),
    ToggleTheme,
}

#[derive(Default)]
pub(super) struct Palette {
    state: Option<Entity<CommandState>>,
    _shortcut: Option<Subscription>,
}

impl MigrationShell {
    pub(super) fn bind_palette_shortcut(&mut self, cx: &mut Context<Self>) {
        self.palette._shortcut = Some(cx.observe_keystrokes(|shell, event, window, cx| {
            let keystroke = &event.keystroke;
            // Plain Ctrl+K deletes to the end of line in macOS text fields.
            let modifier = if cfg!(target_os = "macos") {
                keystroke.modifiers.platform
            } else {
                keystroke.modifiers.control
            };
            if keystroke.key == "k" && modifier {
                shell.toggle_palette(window, cx);
            }
        }));
    }

    fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.state.take().is_none() && self.editor.is_none() {
            let state = cx.new(|cx| CommandState::new(window, cx));
            state.update(cx, |state, cx| state.focus(window, cx));
            self.palette.state = Some(state);
        }
        cx.notify();
    }

    fn palette_actions(&self) -> Vec<(String, PaletteAction)> {
        let mut actions = Vec::new();
        if self.active_workspace().is_some() {
            actions.push(("New query tab".to_owned(), PaletteAction::NewQuery));
            for section in WorkspaceSection::ALL {
                actions.push((format!("Go to {}", section.label()), PaletteAction::Section(section)));
            }
        }
        for connection in self.connections.iter().flatten() {
            let label = format!("Open connection {}", connection.name);
            actions.push((label, PaletteAction::Connect(connection.clone())));
        }
        actions.push(("Toggle light/dark theme".to_owned(), PaletteAction::ToggleTheme));
        actions
    }

    fn run_palette_action(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        self.palette.state = None;
        match action {
            PaletteAction::Section(section) => self.show_section(section, cx),
            PaletteAction::NewQuery => {
                if let Some(workspace) = self.active_workspace() {
                    let query = workspace.query.clone();
                    query.update(cx, |query, cx| query.open_sql("", window, cx));
                    self.show_section(WorkspaceSection::Query, cx);
                }
            }
            PaletteAction::Connect(connection) => self.open_connection(connection, cx),
            PaletteAction::ToggleTheme => self.toggle_theme(window, cx),
        }
        cx.notify();
    }

    pub(super) fn render_palette(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.palette.state.as_ref()?;
        let actions = self.palette_actions();
        let items = actions
            .iter()
            .map(|(label, _)| CommandItem::new().label(label.clone()))
            .collect::<Vec<_>>();
        let confirm = cx.weak_entity();
        let cancel = cx.weak_entity();
        let command = Command::new(state)
            .items(items)
            .placeholder("Type a command…")
            .max_h(px(360.))
            .bordered(true)
            .on_confirm(move |index: IndexPath, window, cx| {
                let Some((_, action)) = actions.get(index.row).cloned() else {
                    return;
                };
                let _ = confirm.update(cx, |shell, cx| shell.run_palette_action(action, window, cx));
            })
            .on_cancel(move |_, cx| {
                let _ = cancel.update(cx, |shell, cx| {
                    shell.palette.state = None;
                    cx.notify();
                });
            });
        Some(
            div()
                .id("command-palette-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .justify_center()
                .items_start()
                .pt(px(96.))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.palette.state = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("command-palette")
                        .w(px(520.))
                        .bg(cx.theme().popover)
                        .shadow_lg()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(command),
                )
                .into_any_element(),
        )
    }
}
