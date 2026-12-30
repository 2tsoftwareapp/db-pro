use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        alert::Alert,
        button::{Button, ButtonVariants},
        input::{Editor, IndentInline, Input},
        label::Label,
        resizable::{h_resizable, resizable_panel, v_resizable},
        scroll::ScrollableElement as _,
        ActiveTheme as _,
    },
    div,
    gpui::prelude::FluentBuilder as _,
    px, AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _,
    Render, Styled as _, Window,
};

pub(super) use super::results_view::QueryResultTable;
use super::{
    cell_inspector_view::{export_inspector_bytes_dialog, render_value_inspector_dialog, ValueInspectorEvent},
    driver_type,
    statement_lens::LENS_GUTTER_WIDTH,
    tab_state::configured_editor_font_size,
    QueryWorkbench,
};
use crate::app::{notifications::FeedbackLevel, tokens};

const SQL_EDITOR_MIN_HEIGHT: f32 = 100.;
const SQL_EDITOR_MAX_HEIGHT: f32 = 720.;
const SQL_EDITOR_VIEWPORT_SCALE: f32 = 0.42;
const PARAMETERIZED_EDITOR_HEIGHT_REDUCTION: f32 = 20.;

impl QueryWorkbench {
    fn render_save_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.save_as_open && self.saved_queries_error.is_none() {
            return div().into_any_element();
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .mx_4()
            .my_2()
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
            .mx_4()
            .my_2()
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

    /// Errors raised before anything reached the database; the Errors tab has the rest.
    fn render_inline_error(&self) -> Option<AnyElement> {
        let tab = self.active_tab();
        let error = tab.error.as_ref().filter(|_| tab.failure.is_none())?;
        Some(
            div()
                .px_4()
                .py_2()
                .child(Alert::error("query-run-error", error.clone()))
                .into_any_element(),
        )
    }

    fn prepare_render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        self.sync_query_parameters(window, cx);
        let driver = self.connection.driver.clone();
        let tab = self.active_tab_mut();
        tab.set_driver(&driver, cx);
        tab.sync_editor_settings(cx);
        tab.query_schema.ensure_selector(&driver, window, cx);
        tab.query_schema.ensure_table_selector(window, cx);
        tab.completion.update(
            driver_type(&driver),
            tab.query_schema.summary.clone(),
            tab.query_schema.selected(cx),
        );
        tab.refresh_sections(cx);
        if tab.editor_collapsed {
            32.
        } else {
            query_editor_height(window, !tab.query_parameters.discovered().is_empty())
        }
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

/// The editor runs edge to edge; the other surfaces keep a margin.
fn padded_surface(content: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .px_2p5()
        .py_1p5()
        .child(content)
        .into_any_element()
}

impl Render for QueryWorkbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_pending_editor_location(window, cx);
        self.ensure_sidebar_filter(window, cx);
        self.open_loaded_ddl(window, cx);
        self.run_pending_export(window, cx);
        let driver = self.connection.driver.clone();
        let schema = &mut self.active_tab_mut().query_schema;
        schema.ensure_selector(&driver, window, cx);
        schema.ensure_table_selector(window, cx);
        self.keep_elapsed_time_moving(cx);
        let content = self.render_active_surface(window, cx);
        let workspace = self.render_workspace_panes(content, cx);
        let inspector = self.render_value_inspector_overlay(cx);
        let peek_structure = self.render_peek_structure_overlay(cx);
        let vgroup_dialog = self.render_vgroup_dialog_overlay(cx);
        let destroy_dialog = self.render_destroy_overlay(cx);
        let discard_dialog = self.render_table_discard_overlay(cx);
        let properties_review = self.render_properties_review(cx);
        let go_to_line = self.render_go_to_line_overlay(cx);
        let rollback_dialog = super::recovery::render_rollback_dialog(self, cx);
        let routines_browser = self.render_routines_browser_overlay(cx);
        let routine_run_dialog = self.render_routine_run_overlay(cx);

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(workspace)
            .children(inspector)
            .children(peek_structure)
            .children(vgroup_dialog)
            .children(destroy_dialog)
            .children(discard_dialog)
            .children(properties_review)
            .children(go_to_line)
            .children(rollback_dialog)
            .children(routines_browser)
            .children(routine_run_dialog)
    }
}

impl QueryWorkbench {
    fn render_go_to_line_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let input = self.go_to_line_input.as_ref()?.clone();
        let error = self.go_to_line_error.clone();
        let card = div()
            .id("go-to-line-dialog")
            .w(px(360.))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(Label::new("Go to Line").text_size(tokens::text_ui()))
            .child(Input::new(&input))
            .when_some(error, |card, error| {
                card.child(Label::new(error).text_color(cx.theme().danger))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("go-to-line-cancel")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.close_go_to_line(cx))),
                    )
                    .child(
                        Button::new("go-to-line-submit")
                            .primary()
                            .label("Go")
                            .on_click(cx.listener(|this, _, window, cx| this.confirm_go_to_line(window, cx))),
                    ),
            );
        Some(
            div()
                .id("go-to-line-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().background.opacity(0.62))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_go_to_line(cx)),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_go_to_line(cx);
                        cx.stop_propagation();
                    }
                }))
                .child(card)
                .into_any_element(),
        )
    }

    fn render_active_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.schema_diagram_focus.is_some() {
            return padded_surface(self.render_schema_diagram(cx).into_any_element());
        }
        if self.show_schema_overview {
            return padded_surface(self.render_schema_overview(cx).into_any_element());
        }
        let body = if self.table_preview.is_some() {
            self.render_table_data_preview(window, cx).into_any_element()
        } else if self.shows_history() {
            self.render_history(window, cx)
        } else {
            self.render_query_surface(window, cx)
        };
        let surface = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.render_query_tabs(cx))
            .child(body);
        let Some(panel) = self.render_export_panel(cx) else {
            return surface.into_any_element();
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(surface)
            .child(panel)
            .into_any_element()
    }

    fn render_workspace_panes(&self, content: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let center = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(cx.theme().background)
            .overflow_hidden()
            .child(content);
        if self.sidebar_collapsed {
            return center.into_any_element();
        }
        let sidebar = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(cx.theme().sidebar)
            .overflow_hidden()
            .px_1p5()
            .py_1()
            .child(self.render_sidebar(cx));
        // The resize handle between the panels draws the 1px divider.
        h_resizable("query-explorer")
            .with_state(&self.sidebar_resizable)
            .child(
                resizable_panel()
                    .size(px(self.sidebar_width.max(250.)))
                    .size_range(px(250.)..px(420.))
                    .child(sidebar),
            )
            .child(resizable_panel().child(center))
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
            .on_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.has_running_work() {
                    this.cancel();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.render_header(window, cx))
            .children(self.render_script_progress())
            .children(super::recovery::render_recovery_banner(self, cx))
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
        div().flex_1().min_h_0().w_full().child(
            v_resizable("query-editor-results")
                .with_state(&self.active_tab().editor_resizable)
                .child(
                    resizable_panel()
                        .size(px(editor_height))
                        .size_range(
                            px(if self.active_tab().editor_collapsed {
                                32.
                            } else {
                                SQL_EDITOR_MIN_HEIGHT
                            })..px(SQL_EDITOR_MAX_HEIGHT),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .w_full()
                                .min_w_0()
                                .h_full()
                                .when(!self.active_tab().editor_collapsed, |panel| {
                                    panel.child(self.render_query_editor(cx))
                                }),
                        ),
                )
                .child(
                    resizable_panel().size_range(px(140.)..px(900.)).child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(self.render_query_parameters(cx))
                            .children(self.render_inline_error())
                            .child(self.render_destructive_confirmation(cx))
                            .child(self.render_fetch_all_confirmation(cx))
                            .child(self.render_results(window, cx)),
                    ),
                ),
        )
    }

    fn render_query_editor(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let font_size = configured_editor_font_size(cx);
        let lenses = self.render_statement_lenses(cx);
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h_full()
            .when(lenses.is_some(), |panel| panel.pr(LENS_GUTTER_WIDTH))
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
                }
            }))
            // The kit binds only Enter to the completion menu; Tab would otherwise indent.
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                // Explicit both ways: the kit's menu handler calls `propagate` even when it
                // consumes the action, which would let Tab indent after accepting.
                if this.complete_on_tab(window, cx) {
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            }))
            .child(
                Editor::new(&self.active_tab().editor)
                    .appearance(false)
                    .h_full()
                    .w_full()
                    .text_size(px(font_size))
                    .aria_label("SQL query editor"),
            )
            .children(lenses)
    }
}
