//! Panel root, header, feedback and the synthetic seed section.

use crate::app::tokens;
use crate::ui::scoped;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    select::Select,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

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
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_write_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl DataToolsPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.schema_request.is_some();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_header_title(cx))
            .child(self.render_header_actions(loading, cx))
            .into_any_element()
    }

    fn render_header_title(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w(px(0.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .child(Label::new("Data tools")),
                    )
                    .child(
                        Tag::secondary()
                            .outline()
                            .xsmall()
                            .child(self.connection.driver.clone()),
                    ),
            )
            .child(muted(
                format!(
                    "{} · seed, import, export & cross-connection copy",
                    self.connection.name
                ),
                cx,
            ))
            .into_any_element()
    }

    fn render_header_actions(&self, loading: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .when(loading && self.schema.is_some(), |actions| {
                actions
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(muted("Refreshing…".to_owned(), cx))
            })
            .child(
                Button::new("data-tools-refresh-schema")
                    .secondary()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .label(if loading { "Loading…" } else { "Refresh schema" })
                    .disabled(loading || !self.supported_driver())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_attempted = true;
                        this.request_schema(true);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1p5();
        if !self.supported_driver() {
            let msg = format!(
                "Data tools support PostgreSQL and SQLite. {} is not supported.",
                self.connection.driver
            );
            feedback = feedback.child(Alert::warning("dt-unsupported", msg).small());
        } else if self.schema_request.is_some() && self.schema.is_none() {
            feedback = feedback.child(spinner_row("Loading tables…", cx));
        }
        if let Some(error) = &self.schema_error {
            feedback = feedback.child(Alert::error("dt-schema-error", error.clone()).small());
        }
        if let Some(error) = &self.error {
            feedback = feedback.child(Alert::error("dt-error", error.clone()).small());
        }
        if self.write_request.is_some() {
            feedback = feedback.child(spinner_row("Write running…", cx));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supported_driver() {
            return Empty::new()
                .min_h(px(180.))
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                                Icon::new(LucideIcon::ArrowLeftRight)
                                    .size(px(20.))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                        )
                        .title(EmptyTitle::new().child(Label::new("Data tools unavailable")))
                        .description(EmptyDescription::new().child(Label::new(
                            "Switch to a PostgreSQL or SQLite connection to seed, import, export, or copy data.",
                        ))),
                )
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .pr_2()
            .child(self.render_synthetic(cx))
            .child(self.render_import(cx))
            .child(self.render_export(cx))
            .child(self.render_copy(cx))
            .into_any_element()
    }

    fn render_synthetic(&self, cx: &mut Context<Self>) -> AnyElement {
        let writes_busy = self.write_request.is_some() || self.pending_write.is_some();
        let mut group = section("Synthetic data seed");
        group = self.append_synthetic_target(group, cx);
        group = group.child(self.render_synthetic_inputs(cx)).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("data-tools-preview-synthetic")
                        .secondary()
                        .small()
                        .label("Preview rows")
                        .on_click(cx.listener(|this, _, _, cx| this.preview_synthetic(cx))),
                )
                .child(
                    Button::new("data-tools-build-insert")
                        .secondary()
                        .small()
                        .label("Build INSERT SQL")
                        .on_click(cx.listener(|this, _, _, cx| this.build_insert_sql(cx))),
                ),
        );
        group = self.append_synthetic_outputs(group, cx);
        group
            .child(self.render_apply_controls(writes_busy, cx))
            .into_any_element()
    }

    fn append_synthetic_target(&self, group: GroupBox, cx: &Context<Self>) -> GroupBox {
        if let Some(selector) = &self.table_selector {
            return group.child(
                div().w(px(280.)).child(
                    Select::new(selector)
                        .placeholder("Select a target table")
                        .accessibility_label("Synthetic seed target table"),
                ),
            );
        }
        let msg = if self.schema.is_some() {
            "No tables were found in this schema."
        } else {
            "Load the schema to choose a target table."
        };
        group.child(muted(msg.to_owned(), cx))
    }

    fn render_synthetic_inputs(&self, cx: &Context<Self>) -> AnyElement {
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
        inputs.into_any_element()
    }

    fn append_synthetic_outputs(&self, mut group: GroupBox, cx: &Context<Self>) -> GroupBox {
        if let Some(error) = &self.synthetic_error {
            group = group.child(Alert::error("dt-synthetic-error", error.clone()).small());
        }
        if let Some(preview) = &self.synthetic_preview {
            let mut box_el = div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .font_family("monospace")
                .text_size(tokens::text_caption())
                .child(muted(preview.message.clone(), cx))
                .child(muted(preview.columns.join(" | "), cx));
            for (index, row) in preview.rows.iter().take(8).enumerate() {
                let line = muted(format!("#{index}: {}", row.join(" | ")), cx);
                box_el = box_el.child(scoped(("preview-row", index), line));
            }
            group = group.child(box_el);
        }
        if !self.insert_sql.is_empty() {
            group = group.child(self.render_sql_output(cx));
        }
        group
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
            .child(sql_preview_box(&self.insert_sql, px(168.), cx))
            .into_any_element()
    }

    fn render_apply_controls(&self, writes_busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let target_hint = if self.is_production() {
            "Production target — confirm before applying INSERT"
        } else {
            "Live target — confirm before applying INSERT"
        };
        let mut controls = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Alert::warning("dt-target-hint", target_hint).small())
            .child(self.render_live_confirm_checkbox(cx));
        if self.is_production() {
            controls = controls.child(self.render_prod_confirm_checkbox(cx));
        }
        controls
            .child(self.render_apply_button_row(writes_busy, cx))
            .into_any_element()
    }

    fn render_live_confirm_checkbox(&self, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("data-tools-live-target-confirm")
            .label("I confirm running INSERTs on this database")
            .checked(self.synth_live_confirm)
            .on_change(cx.listener(|this, value, _, cx| {
                this.synth_live_confirm = *value;
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_prod_confirm_checkbox(&self, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("data-tools-production-confirm")
            .label("I confirm seeding this Production database")
            .checked(self.synth_production_confirm)
            .on_change(cx.listener(|this, value, _, cx| {
                this.synth_production_confirm = *value;
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_apply_button_row(&self, writes_busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let apply_enabled = !writes_busy
            && !self.insert_sql.is_empty()
            && self.synth_live_confirm
            && (!self.is_production() || self.synth_production_confirm);
        div()
            .flex()
            .flex_wrap()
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
            })
            .into_any_element()
    }
}

fn spinner_row(text: &str, cx: &Context<DataToolsPanel>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(Spinner::new().xsmall().color(cx.theme().primary))
        .child(muted(text.to_owned(), cx))
        .into_any_element()
}

pub(super) fn section(title: &str) -> GroupBox {
    GroupBox::new().outline().title(title.to_owned())
}

/// Scrollable monospace SQL box shared by every "review before running" surface.
#[track_caller]
pub(super) fn sql_preview_box(sql: &str, max_h: gpui_kit::Pixels, cx: &Context<DataToolsPanel>) -> AnyElement {
    div()
        .max_h(max_h)
        .w_full()
        .p_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .overflow_y_scrollbar()
        .font_family("monospace")
        .text_size(tokens::text_caption())
        .child(Label::new(sql.to_owned()).text_color(cx.theme().foreground))
        .into_any_element()
}

#[track_caller]
pub(super) fn muted(text: String, cx: &Context<DataToolsPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
