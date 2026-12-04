//! CSV import and query export sections.

use super::masking::MaskChoice;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, Textarea},
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::DataToolsPanel;
use super::view::{muted, section};

const PREVIEW_LINES: usize = 200;

impl DataToolsPanel {
    pub(super) fn render_import(&self, cx: &mut Context<Self>) -> AnyElement {
        let writes_busy = self.write_request.is_some() || self.pending_write.is_some();
        let mut section = section("CSV import");
        section = section.child(muted(
            "Paste CSV content, preview the parsed rows, then confirm the exact INSERT script before anything is written."
                .to_owned(),
            cx,
        ));
        let mut row = div().flex().flex_wrap().items_end().gap_2();
        if let Some(input) = &self.import_table {
            row = row.child(div().w(px(220.)).child(Input::new(input)));
        }
        row = row.child(
            Checkbox::new("data-tools-import-header")
                .label("First row is a header")
                .checked(self.import_header)
                .on_change(cx.listener(|this, value, _, cx| {
                    this.import_header = *value;
                    cx.notify();
                })),
        );
        row = row.child(
            Button::new("data-tools-import-file")
                .secondary()
                .label("Load CSV file…")
                .on_click(cx.listener(|this, _, window, cx| this.load_csv_file(window, cx))),
        );
        section = section.child(row);
        if let Some(csv) = &self.import_csv {
            section = section.child(
                div()
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(Textarea::new(csv).h(px(96.)).w_full()),
            );
        }
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("data-tools-preview-import")
                        .secondary()
                        .label("Preview import")
                        .on_click(cx.listener(|this, _, _, cx| this.preview_import(cx))),
                )
                .child(
                    Button::new("data-tools-apply-import")
                        .danger()
                        .label("Apply import…")
                        .disabled(writes_busy || self.import_preview.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.prepare_apply_import(cx))),
                ),
        );
        if let Some(error) = &self.import_error {
            section = section.child(
                Label::new(error.clone())
                    .text_color(cx.theme().danger)
                    .into_any_element(),
            );
        }
        if let Some(preview) = &self.import_preview {
            section = section.child(muted(
                format!(
                    "{} rows → {} · columns: {}",
                    preview.rows.len(),
                    preview.target,
                    preview.columns.join(", ")
                ),
                cx,
            ));
            for (index, row) in preview.rows.iter().take(6).enumerate() {
                section = section.child(muted(format!("#{index}: {}", row.join(" | ")), cx));
            }
            if preview.rows.len() > 6 {
                section = section.child(muted(format!("… {} more rows", preview.rows.len() - 6), cx));
            }
        } else if self.import_error.is_none() {
            section = section.child(muted("No import staged yet.".to_owned(), cx));
        }
        section.into_any_element()
    }

    pub(super) fn render_export(&self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.export_query_request.is_some();
        let picking = self.export_path_request.is_some();
        let mut section = section("Query export");
        section = section.child(muted(
            "Run a read-only query, review the rendered output, then save it as CSV or JSONL.".to_owned(),
            cx,
        ));
        if let Some(sql) = &self.export_sql_input {
            section = section.child(
                div()
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(Textarea::new(sql).h(px(80.)).w_full()),
            );
        }
        let format_row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("data-tools-format-csv")
                    .when(self.export_format_csv, |button| button.primary())
                    .when(!self.export_format_csv, |button| button.secondary())
                    .label("CSV")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_format_csv = true;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("data-tools-format-jsonl")
                    .when(!self.export_format_csv, |button| button.primary())
                    .when(self.export_format_csv, |button| button.secondary())
                    .label("JSONL")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_format_csv = false;
                        cx.notify();
                    })),
            );
        section = section.child(format_row);
        let mut mask_row = div().flex().flex_wrap().items_center().gap_2();
        for choice in MaskChoice::ALL {
            let selected = self.mask_choice == choice;
            mask_row = mask_row.child(
                Button::new(format!("data-tools-mask-{}", choice.label()))
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .label(choice.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mask_choice = choice;
                        cx.notify();
                    })),
            );
        }
        let columns = self
            .mask_columns
            .as_ref()
            .filter(|_| self.mask_choice != MaskChoice::Off);
        mask_row = mask_row.children(columns.map(|columns| div().w(px(280.)).child(Input::new(columns))));
        section = section.child(mask_row);
        section = section.child(
            div()
                .flex()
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
                ),
        );
        if let Some(error) = &self.export_error {
            section = section.child(
                Label::new(error.clone())
                    .text_color(cx.theme().danger)
                    .into_any_element(),
            );
        }
        if self.export_truncated_transport {
            section = section.child(
                Label::new("Warning: some cells were truncated by the runtime transport cap — saved values are prefixes, not full data.")
                    .text_color(cx.theme().warning)
                    .into_any_element(),
            );
        }
        if !self.export_text.is_empty() {
            section = section.child(
                div()
                    .max_h(px(200.))
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scrollbar()
                    .child(Label::new(preview_head(&self.export_text)).text_color(cx.theme().foreground))
                    .into_any_element(),
            );
        } else if self.export_error.is_none() {
            section = section.child(muted("No export output yet.".to_owned(), cx));
        }
        section.into_any_element()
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
