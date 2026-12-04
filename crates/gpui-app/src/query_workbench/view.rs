pub(super) use super::results_view::QueryResultTable;
use super::QueryWorkbench;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Editor,
    label::Label,
    resizable::{h_resizable, resizable_panel, v_resizable},
    scroll::ScrollableElement as _,
    toolbar::Toolbar,
    ActiveTheme as _,
};
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window,
};

const SIDEBAR_WIDTH: f32 = 260.;
const SQL_EDITOR_MIN_HEIGHT: f32 = 100.;
const SQL_EDITOR_MAX_HEIGHT: f32 = 420.;
const SQL_EDITOR_VIEWPORT_SCALE: f32 = 0.32;
const PARAMETERIZED_EDITOR_HEIGHT_REDUCTION: f32 = 20.;

impl QueryWorkbench {
    fn render_run_action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.active_tab().running_request.is_some() {
            Button::new("cancel-query")
                .danger()
                .label("Cancel · Esc")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cancel();
                    cx.notify();
                }))
        } else {
            Button::new("run-query")
                .primary()
                .label(if self.active_tab().query_parameters.discovered().is_empty() {
                    format!("Run script · {}", super::keyboard::run_shortcut(cx))
                } else {
                    format!("Run query · {}", super::keyboard::run_shortcut(cx))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run(cx);
                    cx.notify();
                }))
        }
    }
}

impl QueryWorkbench {
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .child(self.render_save_query(cx))
            .child(
                div().flex_shrink_0().child(
                    Toolbar::new("query-actions")
                        .content(Label::new(if self.active_tab().in_transaction {
                            "Transaction open".to_owned()
                        } else {
                            self.active_tab().status.clone()
                        }))
                        .content(self.render_format_action(cx))
                        .content(self.render_explain_action(cx))
                        .content(self.render_prediction_action(cx))
                        .content(self.render_run_action(cx)),
                ),
            )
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
            .border_1()
            .border_color(cx.theme().danger)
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
                            .label("Run destructive SQL")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_destructive();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("cancel-destructive-query")
                            .secondary()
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
        tab.query_schema.ensure_selector(&driver, window, cx);
        tab.query_schema.ensure_table_selector(window, cx);
        tab.completion
            .update(tab.query_schema.summary.clone(), tab.query_schema.selected(cx));
        query_editor_height(window, !tab.query_parameters.discovered().is_empty())
    }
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
        let content = if self.table_preview.is_some() {
            self.render_table_data_preview(window, cx).into_any_element()
        } else if self.schema_diagram_focus.is_some() {
            self.render_schema_diagram(cx).into_any_element()
        } else if self.show_schema_overview {
            self.render_schema_overview(cx).into_any_element()
        } else {
            self.render_query_surface(window, cx)
        };
        // The explorer stays put while the right side switches between query, data and diagram.
        div().flex_1().min_h(px(0.)).w_full().child(
            h_resizable("query-explorer")
                .child(
                    resizable_panel()
                        .size(px(SIDEBAR_WIDTH))
                        .size_range(px(200.)..px(420.))
                        .child(self.render_sidebar(cx)),
                )
                .child(
                    resizable_panel().child(
                        div()
                            .flex()
                            .flex_col()
                            .size_full()
                            .min_h(px(0.))
                            .min_w(px(0.))
                            .pl_2()
                            .child(content),
                    ),
                ),
        )
    }
}

impl QueryWorkbench {
    fn render_query_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let editor_height = self.prepare_render(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .child(self.render_query_tabs(cx))
            .child(self.render_header(cx))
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
                .child(
                    resizable_panel()
                        .size(px(editor_height))
                        .size_range(px(SQL_EDITOR_MIN_HEIGHT)..px(420.))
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
        div()
            .flex_shrink_0()
            .w_full()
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
                    .aria_label("SQL query editor"),
            )
    }
}
