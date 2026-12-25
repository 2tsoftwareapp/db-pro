//! Query export section. The CSV import wizard lives in `import_wizard.rs`.

use crate::app::tokens;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    group_box::GroupBox,
    input::{Input, Textarea},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::masking::MaskChoice;
use super::view::{muted, section};
use super::DataToolsPanel;

const PREVIEW_LINES: usize = 200;

impl DataToolsPanel {
    pub(super) fn render_export(&self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.export_query_request.is_some();
        let picking = self.export_path_request.is_some();
        let mut group = section("Query export").child(muted(
            "Run a read-only query, review the rendered output, then save it as CSV or JSONL.".to_owned(),
            cx,
        ));
        if let Some(sql) = &self.export_sql_input {
            group = group.child(
                div()
                    .p_1p5()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().colors.table)
                    .child(Textarea::new(sql).h(px(80.)).w_full()),
            );
        }
        group = group
            .child(self.render_export_format_tabs(cx))
            .child(self.render_export_mask_controls(cx))
            .child(self.render_export_actions(running, picking, cx));
        self.append_export_output(group, cx).into_any_element()
    }

    fn render_export_format_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = if self.export_format_csv { 0 } else { 1 };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(muted("Format:".to_owned(), cx))
            .child(
                TabBar::new("data-tools-export-format")
                    .segmented()
                    .selected_index(selected)
                    .children([Tab::new().label("CSV"), Tab::new().label("JSONL")])
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        this.export_format_csv = *index == 0;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_export_mask_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = MaskChoice::ALL
            .iter()
            .position(|choice| *choice == self.mask_choice)
            .unwrap_or(0);
        let mut row = div().flex().flex_wrap().items_center().gap_2().child(
            TabBar::new("data-tools-export-mask")
                .segmented()
                .selected_index(selected)
                .children(MaskChoice::ALL.iter().map(|choice| Tab::new().label(choice.label())))
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    if let Some(choice) = MaskChoice::ALL.get(*index) {
                        this.mask_choice = *choice;
                        cx.notify();
                    }
                })),
        );
        if let Some(columns) = self
            .mask_columns
            .as_ref()
            .filter(|_| self.mask_choice != MaskChoice::Off)
        {
            row = row.child(div().w(px(280.)).child(Input::new(columns)));
        }
        row.into_any_element()
    }

    fn render_export_actions(&self, running: bool, picking: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                Button::new("data-tools-run-export")
                    .primary()
                    .label(if running { "Running…" } else { "Run export query" })
                    .disabled(running)
                    .on_click(cx.listener(|this, _, _, cx| this.run_export(cx))),
            )
            .child(
                Button::new("data-tools-save-export")
                    .secondary()
                    .label(if picking { "Picking file…" } else { "Save to file…" })
                    .disabled(running || picking || self.export_text.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.save_export(cx))),
            );
        if running || picking {
            row = row.child(Spinner::new().xsmall().color(cx.theme().primary));
        }
        row.into_any_element()
    }

    fn append_export_output(&self, mut group: GroupBox, cx: &Context<Self>) -> GroupBox {
        if let Some(error) = &self.export_error {
            group = group.child(Alert::error("dt-export-error", error.clone()).small());
        }
        if self.export_truncated_transport {
            let msg = "Some cells were truncated by the runtime transport cap — saved values are prefixes.";
            group = group.child(Alert::warning("dt-export-truncated", msg).small());
        }
        if !self.export_text.is_empty() {
            group = group.child(
                div()
                    .max_h(px(200.))
                    .w_full()
                    .p_2p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scrollbar()
                    .font_family("monospace")
                    .text_size(tokens::text_caption())
                    .child(Label::new(preview_head(&self.export_text)).text_color(cx.theme().foreground)),
            );
        } else if self.export_error.is_none() {
            group = group.child(muted("No export output yet.".to_owned(), cx));
        }
        group
    }
}

/// Lays out only the first lines: the whole export is re-measured on every frame otherwise.
fn preview_head(text: &str) -> String {
    match text.match_indices('\n').nth(PREVIEW_LINES - 1) {
        Some((end, _)) if end + 1 < text.len() => format!(
            "{}… preview shows the first {PREVIEW_LINES} lines; the saved file has all of them.",
            &text[..=end]
        ),
        _ => text.to_owned(),
    }
}
