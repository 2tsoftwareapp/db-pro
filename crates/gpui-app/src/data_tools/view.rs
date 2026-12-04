//! Panel root, header, feedback and the synthetic seed section.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    select::Select,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};

use super::DataToolsPanel;

impl Render for DataToolsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        self.ensure_inputs(window, cx);
        self.ensure_table_selector(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_write_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl DataToolsPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().text_size(px(16.)).child(Label::new("Data tools")))
            .child(Label::new(self.connection.name.clone()).text_color(cx.theme().muted_foreground))
            .when(self.schema_request.is_some() && self.schema.is_some(), |header| {
                header.child(Label::new("Refreshing schema…").text_color(cx.theme().muted_foreground))
            })
            .child(
                Button::new("data-tools-refresh-schema")
                    .secondary()
                    .label(if self.schema_request.is_some() {
                        "Loading…"
                    } else {
                        "Refresh schema"
                    })
                    .disabled(self.schema_request.is_some() || !self.supported_driver())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_attempted = true;
                        this.request_schema(true);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
        if !self.supported_driver() {
            feedback = feedback.child(
                Label::new(format!(
                    "Data tools support PostgreSQL and SQLite. {} is not supported.",
                    self.connection.driver
                ))
                .text_color(cx.theme().warning),
            );
        } else if self.schema_request.is_some() && self.schema.is_none() {
            feedback = feedback.child(Label::new("Loading tables…").text_color(cx.theme().muted_foreground));
        }
        if let Some(error) = &self.schema_error {
            feedback = feedback.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let Some(error) = &self.error {
            feedback = feedback.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if self.write_request.is_some() {
            feedback = feedback.child(Label::new("Write running…").text_color(cx.theme().muted_foreground));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground));
        }
        feedback.into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supported_driver() {
            return div().into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_synthetic(cx))
            .child(self.render_import(cx))
            .child(self.render_export(cx))
            .child(self.render_copy(cx))
            .into_any_element()
    }

    fn render_synthetic(&self, cx: &mut Context<Self>) -> AnyElement {
        let writes_busy = self.write_request.is_some() || self.pending_write.is_some();
        let mut section = section("Synthetic data seed");
        if let Some(selector) = &self.table_selector {
            section = section.child(
                Select::new(selector)
                    .placeholder("Select a target table")
                    .accessibility_label("Synthetic seed target table"),
            );
        } else if self.schema.is_some() {
            section = section.child(muted("No tables were found in this schema.".to_owned(), cx));
        } else {
            section = section.child(muted("Load the schema to choose a target table.".to_owned(), cx));
        }
        let mut inputs = div().flex().flex_wrap().items_end().gap_2();
        for (label, input) in [
            ("Rows", &self.synth_rows),
            ("Seed", &self.synth_seed),
            ("Null %", &self.synth_null_pct),
        ] {
            let Some(input) = input else {
                continue;
            };
            inputs = inputs.child(
                div()
                    .w(px(110.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(muted(label.to_owned(), cx))
                    .child(Input::new(input)),
            );
        }
        section = section.child(inputs);
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("data-tools-preview-synthetic")
                        .secondary()
                        .label("Preview rows")
                        .on_click(cx.listener(|this, _, _, cx| this.preview_synthetic(cx))),
                )
                .child(
                    Button::new("data-tools-build-insert")
                        .secondary()
                        .label("Build INSERT SQL")
                        .on_click(cx.listener(|this, _, _, cx| this.build_insert_sql(cx))),
                ),
        );
        if let Some(error) = &self.synthetic_error {
            section = section.child(
                Label::new(error.clone())
                    .text_color(cx.theme().danger)
                    .into_any_element(),
            );
        }
        if let Some(preview) = &self.synthetic_preview {
            section = section.child(muted(preview.message.clone(), cx));
            section = section.child(muted(preview.columns.join(" | "), cx));
            for (index, row) in preview.rows.iter().take(8).enumerate() {
                section = section.child(muted(format!("#{index}: {}", row.join(" | ")), cx));
            }
        }
        if !self.insert_sql.is_empty() {
            section = section.child(self.render_sql_output(cx));
        }
        section = section.child(self.render_apply_controls(writes_busy, cx));
        section.into_any_element()
    }

    fn render_sql_output(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(muted(
                format!(
                    "Exact INSERT script ({} rows) — reviewed before applying",
                    self.sql_output_rows
                ),
                cx,
            ))
            .child(
                div()
                    .max_h(px(168.))
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scrollbar()
                    .child(Label::new(self.insert_sql.clone()).text_color(cx.theme().foreground)),
            )
            .into_any_element()
    }

    fn render_apply_controls(&self, writes_busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut controls = div().flex().flex_col().gap_2();
        let target_hint = if self.is_production() {
            "Production target — confirm before applying INSERT"
        } else {
            "Live target — confirm before applying INSERT"
        };
        controls = controls.child(
            Label::new(target_hint)
                .text_color(cx.theme().warning)
                .into_any_element(),
        );
        controls = controls.child(
            Checkbox::new("data-tools-live-target-confirm")
                .label("I confirm running INSERTs on this database")
                .checked(self.synth_live_confirm)
                .on_change(cx.listener(|this, value, _, cx| {
                    this.synth_live_confirm = *value;
                    cx.notify();
                }))
                .into_any_element(),
        );
        if self.is_production() {
            controls = controls.child(
                Checkbox::new("data-tools-production-confirm")
                    .label("I confirm seeding this Production database")
                    .checked(self.synth_production_confirm)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.synth_production_confirm = *value;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let apply_enabled = !writes_busy
            && !self.insert_sql.is_empty()
            && self.synth_live_confirm
            && (!self.is_production() || self.synth_production_confirm);
        controls = controls.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("data-tools-apply-synthetic")
                        .danger()
                        .label("Apply INSERT…")
                        .disabled(!apply_enabled)
                        .on_click(cx.listener(|this, _, _, cx| this.prepare_apply_synthetic(cx))),
                )
                .when(!apply_enabled && !self.insert_sql.is_empty(), |row| {
                    row.child(muted("Check the confirmation boxes to enable applying".to_owned(), cx))
                }),
        );
        controls.into_any_element()
    }
}

pub(super) fn section(title: &str) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

pub(super) fn muted(text: String, cx: &Context<DataToolsPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
