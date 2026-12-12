use gpui_kit::component::input::{
    EditorState, Enter, InputEvent, InputState, Position, RangeDecoration, RangeDecorationStyle,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::gpui::Subscription;
use gpui_kit::{App, AppContext as _, Context, Entity, KeyDownEvent, Window};

use super::comment::apply_toggle_comment;
use super::driver_type;
use super::snippet_session::{apply_mirror_replacements, insert_snippet, SnippetMove, SnippetSession};
use super::QueryWorkbench;

pub(super) fn subscribe_editor(
    editor: &Entity<EditorState>,
    tab_id: String,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) -> Subscription {
    cx.subscribe_in(
        editor,
        window,
        move |workbench, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter {
                secondary: true,
                shift: false,
            } => {
                workbench.run_tab(&tab_id, cx);
                cx.notify();
            }
            InputEvent::PressEnter {
                secondary: true,
                shift: true,
            } => {
                workbench.run_script_tab(&tab_id, cx);
                cx.notify();
            }
            InputEvent::Change => {
                workbench.on_editor_changed(&tab_id, window, cx);
            }
            _ => {}
        },
    )
}

pub(super) fn run_shortcut(cx: &App) -> &'static str {
    if cx.platform_info().is_mac() {
        "⌘↵"
    } else {
        "Ctrl+Enter"
    }
}

impl QueryWorkbench {
    pub(super) fn on_editor_changed(&mut self, tab_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tab_index(tab_id) else {
            return;
        };
        let tab = &mut self.tabs[index];
        if tab.suppress_change_hooks {
            return;
        }
        let current_sql = tab.editor.read(cx).value().to_string();
        if current_sql == tab.last_known_sql {
            return;
        }
        let mut mirror_edit = None;
        if let Some(session) = tab.snippet.as_mut() {
            if let Some((edit_start, old_end, new_end)) = compute_text_diff(&tab.last_known_sql, &current_sql) {
                let res = session.apply_text_change(edit_start, old_end, new_end, &current_sql);
                if !res.active {
                    tab.snippet = None;
                } else if !res.mirror_replacements.is_empty() {
                    mirror_edit = Some(res);
                }
            }
        }
        if let Some(edit) = mirror_edit {
            tab.suppress_change_hooks = true;
            tab.editor.update(cx, |editor, cx| {
                apply_mirror_replacements(editor, &edit, window, cx);
            });
            tab.suppress_change_hooks = false;
            tab.last_known_sql = tab.editor.read(cx).value().to_string();
        } else {
            tab.last_known_sql = current_sql;
        }
        tab.on_text_changed(cx);
        tab.refresh_lint(cx);
        cx.notify();
    }

    pub(super) fn refresh_statement_highlight(&mut self, tab_id: &str, cx: &mut App) {
        let Some(index) = self.tab_index(tab_id) else {
            return;
        };
        let tab = &mut self.tabs[index];
        let editor = tab.editor.clone();
        let state = editor.read(cx);
        let cursor = state.cursor();
        let selected = !state.selected_range().is_empty();
        let key = (cursor, tab.text_version, selected);
        if tab.statement_highlight_key == Some(key) {
            return;
        }
        tab.statement_highlight_key = Some(key);
        let range = if selected {
            None
        } else {
            let text = state.value().to_string();
            driver_type(&self.connection.driver)
                .filter(|driver| *driver != db_pro_core::domain::connection::DriverType::MongoDb)
                .and_then(|driver| db_pro_core::domain::safety::statement_range_at_byte_offset(&text, driver, cursor))
        };
        let decorations = range
            .filter(|range| range.start < range.end)
            .map(|range| {
                vec![RangeDecoration::new(range)
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(cx.theme().primary.opacity(0.12))]
            })
            .unwrap_or_default();
        tab.statement_decorations.set(decorations, cx);
    }

    /// Tab in the SQL editor: accept the highlighted completion, or open completions for the
    /// word ending its line (never appending trailing spaces). Returns false when Tab should
    /// indent as usual.
    pub(super) fn complete_on_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let tab = self.active_tab();
        let (editor, completion) = (tab.editor.clone(), tab.completion.clone());
        editor.update(cx, |editor, cx| {
            if editor.completion_menu_state().open {
                return editor.route_overlay_action(
                    Box::new(Enter {
                        secondary: false,
                        shift: false,
                    }),
                    window,
                    cx,
                );
            }
            let text = editor.value().to_string();
            let cursor = editor.cursor();
            if !editor.selected_range().is_empty() || !super::editor_actions::tab_completes_word(&text, cursor) {
                return false;
            }
            if !completion.complete(&text, cursor, true).is_empty() {
                editor.show_completions(window, cx);
            }
            true
        })
    }

    pub(super) fn apply_editor_action(
        &mut self,
        transform: impl FnOnce(&str, std::ops::Range<usize>) -> (String, std::ops::Range<usize>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.active_tab().editor.clone();
        let (text, selection) = {
            let state = editor.read(cx);
            (state.value().to_string(), state.selected_range())
        };
        let (updated, selection) = transform(&text, selection);
        if updated == text {
            return;
        }

        self.active_tab_mut().suppress_change_hooks = true;
        editor.update(cx, |state, cx| {
            state.set_selected_range(0..text.len(), cx);
            state.replace(updated.clone(), window, cx);
            state.set_selected_range(selection, cx);
        });
        let tab = self.active_tab_mut();
        tab.suppress_change_hooks = false;
        tab.snippet = None;
        tab.last_known_sql = updated;
        tab.on_text_changed(cx);
        tab.refresh_lint(cx);
        cx.notify();
    }

    pub(super) fn open_go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Line number"));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.confirm_go_to_line(window, cx),
            InputEvent::Change => {
                this.go_to_line_error = None;
                cx.notify();
            }
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.go_to_line_input = Some(input);
        self.go_to_line_error = None;
        self._go_to_line_subscription = Some(subscription);
        cx.notify();
    }

    pub(super) fn confirm_go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.go_to_line_input.as_ref() else {
            return;
        };
        let line = input.read(cx).value().trim().parse::<usize>().ok();
        let editor = self.active_tab().editor.clone();
        let line_count = editor.read(cx).value().matches('\n').count() + 1;
        let Some(line) = line.filter(|line| (1..=line_count).contains(line)) else {
            self.go_to_line_error = Some(format!("Enter a line from 1 to {line_count}."));
            cx.notify();
            return;
        };
        editor.update(cx, |state, cx| {
            state.set_cursor_position(Position::new((line - 1) as u32, 0), window, cx);
            state.focus(window, cx);
        });
        self.go_to_line_input = None;
        self.go_to_line_error = None;
        self._go_to_line_subscription = None;
        cx.notify();
    }

    pub(super) fn close_go_to_line(&mut self, cx: &mut Context<Self>) {
        self.go_to_line_input = None;
        self.go_to_line_error = None;
        self._go_to_line_subscription = None;
        cx.notify();
    }

    pub(super) fn handle_editor_capture_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_snippet_active = self
            .active_tab()
            .snippet
            .as_ref()
            .is_some_and(SnippetSession::is_active);
        if !is_snippet_active {
            return false;
        }
        let mods = &event.keystroke.modifiers;
        if mods.control || mods.platform || mods.alt {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if key == "tab" {
            let move_result = self
                .active_tab_mut()
                .snippet
                .as_mut()
                .map_or(SnippetMove::Finished, |session| {
                    if mods.shift {
                        session.retreat_shift_tab()
                    } else {
                        session.advance_tab()
                    }
                });
            match move_result {
                SnippetMove::Select(start, end) => {
                    let editor = self.active_tab().editor.clone();
                    editor.update(cx, |editor, cx| editor.set_selected_range(start..end, cx));
                }
                SnippetMove::Finished => {
                    self.active_tab_mut().snippet = None;
                }
            }
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if key == "escape" {
            if let Some(session) = &mut self.active_tab_mut().snippet {
                session.exit();
            }
            self.active_tab_mut().snippet = None;
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        false
    }

    pub(crate) fn insert_snippet_template(&mut self, template: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_table_preview();
        if self.table_preview.is_some() {
            cx.notify();
            return;
        }
        self.show_schema_overview = false;
        self.schema_diagram_focus = None;

        let tab = self.active_tab_mut();
        let editor = tab.editor.clone();
        tab.suppress_change_hooks = true;
        let session = tab
            .editor
            .update(cx, |editor, cx| insert_snippet(editor, template, window, cx));
        tab.suppress_change_hooks = false;
        tab.snippet = session;
        tab.last_known_sql = tab.editor.read(cx).value().to_string();
        tab.on_text_changed(cx);
        tab.refresh_lint(cx);
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        cx.notify();
    }

    pub(super) fn toggle_comment_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.active_tab().editor.clone();
        self.active_tab_mut().suppress_change_hooks = true;
        let changed = editor.update(cx, |state, cx| apply_toggle_comment(state, window, cx));
        let tab = self.active_tab_mut();
        tab.suppress_change_hooks = false;
        if changed {
            tab.snippet = None;
            tab.last_known_sql = tab.editor.read(cx).value().to_string();
            tab.on_text_changed(cx);
            tab.refresh_lint(cx);
            cx.notify();
        }
    }

    pub(super) fn find_in_active_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.active_tab().editor.clone();
        editor.update(cx, |state, cx| {
            state.focus(window, cx);
            state.open_search(false, cx);
        });
        cx.notify();
    }
}

fn compute_text_diff(old_text: &str, new_text: &str) -> Option<(usize, usize, usize)> {
    if old_text == new_text {
        return None;
    }
    let mut prefix = old_text
        .bytes()
        .zip(new_text.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while prefix > 0 && (!old_text.is_char_boundary(prefix) || !new_text.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let mut suffix = old_text[prefix..]
        .bytes()
        .rev()
        .zip(new_text[prefix..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while suffix > 0
        && (!old_text.is_char_boundary(old_text.len() - suffix) || !new_text.is_char_boundary(new_text.len() - suffix))
    {
        suffix -= 1;
    }
    let old_end = old_text.len() - suffix;
    let new_end = new_text.len() - suffix;
    Some((prefix, old_end, new_end))
}
