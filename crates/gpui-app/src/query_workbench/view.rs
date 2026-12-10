use crate::app::tokens;
use db_pro_core::domain::sql_syntax::SqlLintSeverity;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants, DropdownButton},
    input::Editor,
    label::Label,
    menu::{PopupMenu, PopupMenuItem},
    popover::Popover,
    resizable::{h_resizable, resizable_panel, v_resizable},
    scroll::ScrollableElement as _,
    tag::Tag,
    toolbar::Toolbar,
    ActiveTheme as _, Selectable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Anchor, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Window,
};

use super::cell_inspector_view::{export_inspector_bytes_dialog, render_value_inspector_dialog, ValueInspectorEvent};
use super::highlighter::SqlLintIssue;
use super::tab_state::configured_editor_font_size;
use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;

pub(super) use super::results_view::QueryResultTable;

const SQL_EDITOR_MIN_HEIGHT: f32 = 100.;
const SQL_EDITOR_MAX_HEIGHT: f32 = 560.;
const SQL_EDITOR_VIEWPORT_SCALE: f32 = 0.32;
const PARAMETERIZED_EDITOR_HEIGHT_REDUCTION: f32 = 20.;

const SQL_SNIPPETS: [(&str, &str); 5] = [
    ("SELECT table", "SELECT ${1:*}\nFROM ${2:table_name}\nLIMIT ${3:100};"),
    (
        "WITH CTE",
        "WITH ${1:cte_name} AS (\n  SELECT ${2:*}\n  FROM ${3:table_name}\n)\nSELECT * FROM ${1:cte_name};",
    ),
    (
        "INSERT row",
        "INSERT INTO ${1:table_name} (${2:column_a}, ${3:column_b})\nVALUES (${4:$1}, ${5:$2});",
    ),
    (
        "UPDATE by PK",
        "UPDATE ${1:table_name}\nSET ${2:column_name} = ${3:value}\nWHERE ${4:id} = ${5:1};",
    ),
    (
        "DELETE with WHERE",
        "DELETE FROM ${1:table_name}\nWHERE ${2:id} = ${3:1};",
    ),
];

impl QueryWorkbench {
    fn render_run_action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.active_tab().running_request.is_some() {
            Button::new("cancel-query")
                .danger()
                .xsmall()
                .icon(LucideIcon::Square)
                .label("Cancel · Esc")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cancel();
                    cx.notify();
                }))
        } else {
            Button::new("run-query")
                .primary()
                .xsmall()
                .icon(LucideIcon::Play)
                .label(format!("Run · {}", super::keyboard::run_shortcut(cx)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run(cx);
                    cx.notify();
                }))
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .child(self.render_primary_toolbar(cx))
            .child(self.render_secondary_toolbar(cx))
    }

    fn render_primary_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let script_tooltip = if cfg!(target_os = "macos") {
            "Execute entire SQL script (⌘⇧↵)"
        } else {
            "Execute entire SQL script (Ctrl+Shift+Enter)"
        };
        let save_tooltip = if cfg!(target_os = "macos") {
            "Save query (⌘S / ⌘⇧S)"
        } else {
            "Save query (Ctrl+S / Ctrl+Shift+S)"
        };
        Toolbar::new("query-primary-actions")
            .content(self.render_run_action(cx))
            .content(
                Button::new("run-script")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::ScrollText)
                    .label("Run Script")
                    .tooltip(script_tooltip)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.run_script(cx);
                        cx.notify();
                    })),
            )
            .content(self.render_format_action(cx))
            .content(self.render_explain_action(cx))
            .content(self.render_prediction_action(cx))
            .content(self.render_snippets_action(cx))
            .content(
                Button::new("toolbar-save-as")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Save)
                    .label("Save")
                    .tooltip(save_tooltip)
                    .selected(self.save_as_open)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save_as_open = !this.save_as_open;
                        if this.save_as_open {
                            this.saved_query_name.update(cx, |input, cx| input.focus(window, cx));
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_secondary_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let saved_count = self.saved_queries.as_ref().map_or(0, Vec::len);
        let env_label = self.connection.environment.as_label();
        let env_tag = match env_label.to_ascii_lowercase().as_str() {
            "production" => Tag::danger().outline().xsmall().child("PROD"),
            "staging" => Tag::warning().outline().xsmall().child("STG"),
            "development" => Tag::success().outline().xsmall().child("DEV"),
            _ => Tag::secondary().outline().xsmall().child(env_label.to_owned()),
        };
        let saved_label = if saved_count > 0 {
            format!("Saved ({saved_count})")
        } else {
            "Saved".to_owned()
        };
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .child(env_tag)
            .when(self.active_tab().in_transaction, |row| {
                row.child(Tag::warning().outline().xsmall().child("TX OPEN"))
            })
            .child(self.render_lint_badge(cx))
            .child(
                Button::new("toolbar-toggle-saved")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Bookmark)
                    .label(saved_label)
                    .selected(self.saved_queries_expanded)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.saved_queries_expanded = !this.saved_queries_expanded;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("toolbar-toggle-history")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Clock)
                    .label("History")
                    .selected(self.query_history_expanded)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.query_history_expanded = !this.query_history_expanded;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_snippets_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        DropdownButton::new("sql-snippets-menu")
            .ghost()
            .xsmall()
            .button(
                Button::new("insert-default-snippet")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Code)
                    .label("Snippets")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.insert_snippet_template(SQL_SNIPPETS[0].1, window, cx);
                    })),
            )
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for (name, template) in SQL_SNIPPETS {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
                        let _ = view.update(cx, |this, cx| this.insert_snippet_template(template, window, cx));
                    }));
                }
                menu
            })
            .into_any_element()
    }

    fn render_lint_badge(&self, cx: &mut Context<Self>) -> AnyElement {
        let (errors, warnings, infos) = self.active_tab().lint_counts;
        let total = errors + warnings + infos;
        if total == 0 {
            return div().into_any_element();
        }
        let issues = self.active_tab().lint_issues.clone();
        let (icon, color) = if errors > 0 {
            (LucideIcon::CircleX, cx.theme().danger)
        } else if warnings > 0 {
            (LucideIcon::TriangleAlert, cx.theme().warning)
        } else {
            (LucideIcon::Info, cx.theme().info)
        };
        let label = if errors > 0 && warnings > 0 {
            format!("{errors}E · {warnings}W")
        } else if errors > 0 {
            format!("{errors} lint")
        } else if warnings > 0 {
            format!("{warnings} warn")
        } else {
            format!("{infos} hint")
        };

        Popover::new("sql-lint-popover")
            .anchor(Anchor::TopRight)
            .open(self.lint_popover_open)
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.lint_popover_open = *open;
                cx.notify();
            }))
            .trigger(
                Button::new("sql-lint-badge")
                    .ghost()
                    .xsmall()
                    .icon(icon)
                    .label(label)
                    .text_color(color),
            )
            .content(move |_, _, cx| render_lint_popover(&issues, cx))
            .into_any_element()
    }

    fn render_save_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.save_as_open && self.saved_queries_error.is_none() {
            return div().into_any_element();
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().group_box)
            .child(self.render_save_query(cx))
            .child(
                Button::new("close-save-bar")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::X)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_as_open = false;
                        this.saved_queries_error = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_destructive_confirmation(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(query) = self.active_tab().destructive_confirmation.as_ref() else {
            return div().into_any_element();
        };
        let sql = query.sql.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().danger)
            .bg(cx.theme().group_box)
            .child(Label::new(format!(
                "This script contains a destructive statement on {}. Review the exact SQL before continuing.",
                self.connection.name
            )))
            .child(div().max_h(px(100.)).overflow_y_scrollbar().child(Label::new(sql)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("confirm-destructive-query")
                            .danger()
                            .xsmall()
                            .label("Run destructive SQL")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_destructive();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("cancel-destructive-query")
                            .secondary()
                            .xsmall()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_tab_mut().destructive_confirmation = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_inline_error(&self, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.active_tab().error {
            Some(error) => div()
                .text_color(cx.theme().danger)
                .child(Label::new(error.clone()).text_color(cx.theme().danger))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn prepare_render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        self.sync_query_parameters(window, cx);
        let driver = self.connection.driver.clone();
        let tab = self.active_tab_mut();
        tab.set_driver(&driver, cx);
        tab.sync_editor_settings(cx);
        tab.query_schema.ensure_selector(&driver, window, cx);
        tab.query_schema.ensure_table_selector(window, cx);
        tab.completion
            .update(tab.query_schema.summary.clone(), tab.query_schema.selected(cx));
        query_editor_height(window, !tab.query_parameters.discovered().is_empty())
    }
}

fn render_lint_popover(issues: &[SqlLintIssue], cx: &gpui_kit::App) -> AnyElement {
    let list = issues
        .iter()
        .take(24)
        .enumerate()
        .fold(div().flex().flex_col().gap_1p5(), |col, (idx, issue)| {
            let color = match issue.severity {
                SqlLintSeverity::Error => cx.theme().danger,
                SqlLintSeverity::Warning => cx.theme().warning,
                SqlLintSeverity::Information | SqlLintSeverity::Hint => cx.theme().info,
            };
            col.child(
                div()
                    .id(("lint-issue-row", idx))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .p_1p5()
                    .rounded(tokens::radius_xs())
                    .bg(cx.theme().secondary)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(tokens::text_caption())
                                    .text_color(color)
                                    .child(issue.code.clone()),
                            )
                            .child(
                                div()
                                    .text_size(tokens::text_badge())
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("Ln {}, Col {}", issue.line, issue.column)),
                            ),
                    )
                    .child(div().text_size(tokens::text_caption()).child(issue.message.clone()))
                    .when_some(issue.fix.as_ref(), |box_el, fix| {
                        box_el.child(
                            div()
                                .text_size(tokens::text_badge())
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Tip: {fix}")),
                        )
                    }),
            )
        });
    div()
        .w(px(340.))
        .max_h(px(280.))
        .overflow_y_scrollbar()
        .child(list)
        .into_any_element()
}

fn query_editor_height(window: &Window, has_parameters: bool) -> f32 {
    let viewport_height = f32::from(window.viewport_size().height);
    let height = (viewport_height * SQL_EDITOR_VIEWPORT_SCALE).clamp(SQL_EDITOR_MIN_HEIGHT, SQL_EDITOR_MAX_HEIGHT);
    if has_parameters {
        (height - PARAMETERIZED_EDITOR_HEIGHT_REDUCTION)
            .max(SQL_EDITOR_MIN_HEIGHT - PARAMETERIZED_EDITOR_HEIGHT_REDUCTION)
    } else {
        height
    }
}

impl Render for QueryWorkbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_sidebar_filter(window, cx);
        self.open_loaded_ddl(window, cx);
        let driver = self.connection.driver.clone();
        let schema = &mut self.active_tab_mut().query_schema;
        schema.ensure_selector(&driver, window, cx);
        schema.ensure_table_selector(window, cx);
        let content = self.render_active_surface(window, cx);
        let workspace = self.render_workspace_panes(content, cx);
        let inspector = self.render_value_inspector_overlay(cx);
        let peek_structure = self.render_peek_structure_overlay(cx);
        let filter_dialog = self.render_table_filter_dialog_overlay(cx);
        let vgroup_dialog = self.render_vgroup_dialog_overlay(cx);

        div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .child(workspace)
            .children(inspector)
            .children(peek_structure)
            .children(filter_dialog)
            .children(vgroup_dialog)
    }
}

impl QueryWorkbench {
    fn render_active_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.table_preview.is_some() {
            self.render_table_data_preview(window, cx).into_any_element()
        } else if self.schema_diagram_focus.is_some() {
            self.render_schema_diagram(cx).into_any_element()
        } else if self.show_schema_overview {
            self.render_schema_overview(cx).into_any_element()
        } else {
            self.render_query_surface(window, cx)
        }
    }

    fn render_workspace_panes(&self, content: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let right = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .min_w(px(0.))
            .when(!self.sidebar_collapsed, |pane| pane.pl_2())
            .child(content);
        if self.sidebar_collapsed {
            return right.into_any_element();
        }
        h_resizable("query-explorer")
            .with_state(&self.sidebar_resizable)
            .child(
                resizable_panel()
                    .size(px(self.sidebar_width))
                    .size_range(px(200.)..px(420.))
                    .child(self.render_sidebar(cx)),
            )
            .child(resizable_panel().child(right))
            .into_any_element()
    }

    fn render_value_inspector_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let state = self.value_inspector.as_ref()?;
        let weak = cx.weak_entity();
        let dialog = render_value_inspector_dialog(
            state,
            move |event, window, cx| {
                let _ = weak.update(cx, |this, cx| match event {
                    ValueInspectorEvent::SetMode(mode) => {
                        if let Some(inspector) = &mut this.value_inspector {
                            inspector.set_mode(mode, window, cx);
                        }
                        cx.notify();
                    }
                    ValueInspectorEvent::Copied => {
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied inspected cell value.");
                        cx.notify();
                    }
                    ValueInspectorEvent::ExportBytes(bytes, name) => {
                        export_inspector_bytes_dialog(bytes, name);
                        this.push_toast(
                            FeedbackLevel::Info,
                            "Exporting bytes",
                            "Opened save dialog for cell bytes.",
                        );
                        cx.notify();
                    }
                    ValueInspectorEvent::Close => {
                        this.value_inspector = None;
                        cx.notify();
                    }
                });
            },
            cx,
        );
        Some(dialog)
    }

    fn render_query_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let editor_height = self.prepare_render(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_1p5()
            .child(self.render_query_tabs(cx))
            .child(self.render_header(cx))
            .child(self.render_save_bar(cx))
            .child(self.render_query_library(cx))
            .child(self.render_close_confirmation(cx))
            .child(self.render_prediction(cx))
            .child(self.render_query_editor_results(editor_height, window, cx))
            .into_any_element()
    }

    fn render_query_editor_results(
        &mut self,
        editor_height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div().flex_1().min_h(px(0.)).w_full().child(
            v_resizable("query-editor-results")
                .with_state(&self.editor_resizable)
                .child(
                    resizable_panel()
                        .size(px(editor_height))
                        .size_range(px(SQL_EDITOR_MIN_HEIGHT)..px(SQL_EDITOR_MAX_HEIGHT))
                        .child(self.render_query_editor(cx)),
                )
                .child(
                    resizable_panel().size_range(px(140.)..px(900.)).child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.))
                            .gap_2()
                            .child(self.render_query_parameters(cx))
                            .child(self.render_inline_error(cx))
                            .child(self.render_destructive_confirmation(cx))
                            .child(self.render_results(window, cx)),
                    ),
                ),
        )
    }

    fn render_query_editor(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let font_size = configured_editor_font_size(cx);
        div()
            .flex_shrink_0()
            .w_full()
            .h_full()
            .capture_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                this.handle_editor_capture_key_down(event, window, cx);
            }))
            .on_key_down(cx.listener(|this, event: &gpui_kit::gpui::KeyDownEvent, window, cx| {
                let modifiers = &event.keystroke.modifiers;
                let completion_shortcut =
                    matches!(event.keystroke.key.as_str(), " " | "space") && (modifiers.control || modifiers.platform);
                if completion_shortcut {
                    let editor = this.active_tab().editor.clone();
                    editor.update(cx, |editor, cx| editor.show_completions(window, cx));
                    window.prevent_default();
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.active_tab().running_request.is_some() {
                    this.cancel();
                    cx.notify();
                }
            }))
            .child(
                Editor::new(&self.active_tab().editor)
                    .h_full()
                    .w_full()
                    .text_size(px(font_size))
                    .aria_label("SQL query editor"),
            )
    }
}
