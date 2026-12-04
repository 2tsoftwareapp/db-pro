//! Ctrl/⌘+K palette over the shell: sections, connections and global actions.

use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    command::{Command, CommandItem, CommandState},
    ActiveTheme as _, IndexPath,
};
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};

use super::snippets::SNIPPETS;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;
use crate::query_workbench::QueryWorkbench;

#[derive(Clone)]
enum PaletteAction {
    Section(WorkspaceSection),
    NewQuery,
    CloseQuery,
    ReopenQuery,
    Snippet(&'static str),
    RunQuery,
    FormatQuery,
    SaveQuery,
    NewConnection,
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
            if keystroke.key == "f5" && !keystroke.modifiers.modified() {
                shell.run_query_shortcut(PaletteAction::RunQuery, window, cx);
                return;
            }
            // Plain Ctrl+K deletes to the end of line in macOS text fields.
            let modifier = if cfg!(target_os = "macos") {
                keystroke.modifiers.platform
            } else {
                keystroke.modifiers.control
            };
            if !modifier {
                return;
            }
            let shift = keystroke.modifiers.shift;
            match keystroke.key.as_str() {
                "k" => shell.toggle_palette(window, cx),
                "t" if shift => shell.run_query_shortcut(PaletteAction::ReopenQuery, window, cx),
                "t" => shell.run_query_shortcut(PaletteAction::NewQuery, window, cx),
                "w" if !shift => shell.run_query_shortcut(PaletteAction::CloseQuery, window, cx),
                "f" if shift => shell.run_query_shortcut(PaletteAction::FormatQuery, window, cx),
                "s" if !shift => shell.run_query_shortcut(PaletteAction::SaveQuery, window, cx),
                // An open form keeps its unsaved input.
                "n" if !shift && shell.editor.is_none() && shell.palette.state.is_none() => {
                    shell.open_new_connection(window, cx)
                }
                _ => {}
            }
        }));
    }

    /// Tab shortcuts act only while the query section is on screen.
    fn run_query_shortcut(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        let on_query = self
            .active_workspace()
            .is_some_and(|workspace| workspace.section == WorkspaceSection::Query);
        if on_query && self.editor.is_none() && self.palette.state.is_none() {
            self.run_palette_action(action, window, cx);
        }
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
        let mut actions = vec![("New connection · Ctrl+N".to_owned(), PaletteAction::NewConnection)];
        if self.active_workspace().is_some() {
            actions.push(("New query tab · Ctrl+T".to_owned(), PaletteAction::NewQuery));
            actions.push(("Close query tab · Ctrl+W".to_owned(), PaletteAction::CloseQuery));
            actions.push((
                "Reopen closed tab · Ctrl+Shift+T".to_owned(),
                PaletteAction::ReopenQuery,
            ));
            actions.push(("Run script · F5".to_owned(), PaletteAction::RunQuery));
            actions.push(("Format SQL · Ctrl+Shift+F".to_owned(), PaletteAction::FormatQuery));
            actions.push(("Save query · Ctrl+S".to_owned(), PaletteAction::SaveQuery));
            for (name, sql) in SNIPPETS {
                actions.push((format!("Snippet: {name}"), PaletteAction::Snippet(sql)));
            }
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
            PaletteAction::NewQuery => self.with_query(window, cx, |query, window, cx| query.open_sql("", window, cx)),
            PaletteAction::Snippet(sql) => {
                self.with_query(window, cx, move |query, window, cx| query.open_sql(sql, window, cx))
            }
            PaletteAction::CloseQuery => self.with_query(window, cx, QueryWorkbench::request_close_active_tab),
            PaletteAction::ReopenQuery => self.with_query(window, cx, QueryWorkbench::reopen_closed_tab),
            PaletteAction::RunQuery => self.with_query(window, cx, |query, _, cx| query.run(cx)),
            PaletteAction::FormatQuery => self.with_query(window, cx, QueryWorkbench::format_active_query),
            PaletteAction::SaveQuery => self.with_query(window, cx, |query, _, cx| query.save_query(cx)),
            PaletteAction::NewConnection => self.open_new_connection(window, cx),
            PaletteAction::Connect(connection) => self.open_connection(connection, cx),
            PaletteAction::ToggleTheme => self.toggle_theme(window, cx),
        }
        cx.notify();
    }

    /// Runs a tab operation on the active workspace and brings its query section forward.
    fn with_query(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut QueryWorkbench, &mut Window, &mut Context<QueryWorkbench>),
    ) {
        let Some(workspace) = self.active_workspace() else {
            return;
        };
        let query = workspace.query.clone();
        query.update(cx, |query, cx| {
            run(query, window, cx);
            cx.notify();
        });
        self.show_section(WorkspaceSection::Query, cx);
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
