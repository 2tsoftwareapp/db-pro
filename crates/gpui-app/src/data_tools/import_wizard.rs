//! Three-step CSV import wizard (Source File → Mapping & Validation →
//! Review & Run), modeled on the Stitch "Import" screens.
//!
//! Scope limits versus the Stitch design: CSV only (no XLSX/worksheets,
//! delimiter is always comma), and the write still goes out as one reviewed
//! `RunQueryMulti` INSERT script capped at [`MAX_WRITE_ROWS`] rows — there is
//! no COPY/batch streaming, pause/resume, or per-row retry. A failing row
//! fails the whole script, same as every other write in this panel.

use crate::app::tokens;
use crate::ui::scoped;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, Textarea},
    label::Label,
    stepper::{Stepper, StepperItem},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::plan::{self, MappingStatus};
use super::view::{muted, section, sql_preview_box};
use super::{DataToolsPanel, ImportStep, PendingWrite, MAX_WRITE_ROWS};

/// How much of a long sample value the mapping row shows before truncating.
const SAMPLE_PREVIEW_CHARS: usize = 24;

impl DataToolsPanel {
    pub(super) fn render_import(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut group = section("Import").child(muted(
            "CSV only — load a file, map columns, then review the exact INSERT script before writing.".to_owned(),
            cx,
        ));
        group = group.child(self.render_import_stepper(cx));
        let body = match self.import_step {
            ImportStep::Source => self.render_import_source(cx),
            ImportStep::Mapping => self.render_import_mapping(cx),
            ImportStep::Review => self.render_import_review(cx),
        };
        if let Some(error) = &self.import_error {
            group = group.child(Alert::error("dt-import-error", error.clone()).small());
        }
        group.child(body).into_any_element()
    }

    fn step_index(&self) -> usize {
        match self.import_step {
            ImportStep::Source => 0,
            ImportStep::Mapping => 1,
            ImportStep::Review => 2,
        }
    }

    fn render_import_stepper(&self, cx: &mut Context<Self>) -> AnyElement {
        let step = self.step_index();
        Stepper::new("data-tools-import-stepper")
            .small()
            .selected_index(step)
            .item(StepperItem::new().child(Label::new("1. Source File")))
            .item(
                StepperItem::new()
                    .disabled(step < 1)
                    .child(Label::new("2. Mapping & Validation")),
            )
            .item(
                StepperItem::new()
                    .disabled(step < 2)
                    .child(Label::new("3. Review & Run")),
            )
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                let current = this.step_index();
                if *index > current {
                    return;
                }
                this.import_step = match *index {
                    0 => ImportStep::Source,
                    1 => ImportStep::Mapping,
                    _ => ImportStep::Review,
                };
                cx.notify();
            }))
            .into_any_element()
    }

    // ---- Step 1: Source File -------------------------------------------------

    fn render_import_source(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_2();
        let mut target_row = div().flex().flex_wrap().items_center().gap_2();
        if let Some(input) = &self.import_table {
            target_row = target_row.child(div().w(tokens::import_target_width()).child(Input::new(input)));
        }
        target_row = target_row
            .child(
                Checkbox::new("data-tools-import-header")
                    .label("First row is a header")
                    .checked(self.import_header)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.import_header = *value;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("data-tools-import-file")
                    .secondary()
                    .label("Load CSV file…")
                    .on_click(cx.listener(|this, _, window, cx| this.load_csv_file(window, cx))),
            );
        body = body.child(target_row);
        if let Some(csv) = &self.import_csv {
            body = body.child(
                div()
                    .p_1p5()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().colors.table)
                    .child(Textarea::new(csv).h(tokens::import_csv_height()).w_full()),
            );
        }
        body.child(
            div().flex().items_center().gap_2().child(
                Button::new("data-tools-import-next-mapping")
                    .primary()
                    .label("Next: Map Columns →")
                    .on_click(cx.listener(|this, _, _, cx| this.advance_to_mapping(cx))),
            ),
        )
        .into_any_element()
    }

    pub(super) fn advance_to_mapping(&mut self, cx: &mut Context<Self>) {
        let target = Self::input_value(&self.import_table, cx);
        let (schema, table) = plan::split_qualified(&target);
        if table.is_empty() {
            self.import_error = Some("enter a target table".to_owned());
            cx.notify();
            return;
        }
        let has_detail = self
            .table_details()
            .iter()
            .any(|detail| detail.name == table && (schema.is_empty() || detail.schema == schema));
        if !has_detail {
            self.import_error = Some("table metadata not loaded — load the schema or check the table name".to_owned());
            cx.notify();
            return;
        }
        let csv_text = Self::textarea_value(&self.import_csv, cx);
        let result = plan::parse_csv(&csv_text).and_then(|rows| {
            let (columns, skip) =
                plan::resolve_import_columns(self.import_header, &rows, &schema, &table, self.table_details())?;
            let data_rows: Vec<Vec<String>> = rows.into_iter().skip(skip).collect();
            if data_rows.is_empty() {
                return Err("no data rows to import".to_owned());
            }
            plan::validate_widths(&columns, &data_rows)?;
            if data_rows.len() > MAX_WRITE_ROWS {
                return Err(format!("import is limited to {MAX_WRITE_ROWS} rows per batch"));
            }
            Ok((columns, data_rows))
        });
        match result {
            Ok((columns, data_rows)) => {
                let detail = self
                    .table_details()
                    .iter()
                    .find(|detail| detail.name == table && (schema.is_empty() || detail.schema == schema))
                    .cloned();
                let Some(detail) = detail else {
                    self.import_error =
                        Some("table metadata not loaded — load the schema or check the table name".to_owned());
                    cx.notify();
                    return;
                };
                self.import_mapping = plan::build_mapping(&columns, data_rows.first().map(Vec::as_slice), &detail);
                self.import_data_rows = data_rows;
                self.import_target = target.trim().to_owned();
                self.import_error = None;
                self.import_step = ImportStep::Mapping;
            }
            Err(error) => self.import_error = Some(error),
        }
        cx.notify();
    }

    // ---- Step 2: Mapping & Validation ----------------------------------------

    fn target_detail(&self) -> Option<db_pro_protocol::UiTableSummary> {
        let (schema, table) = plan::split_qualified(&self.import_target);
        self.table_details()
            .iter()
            .find(|detail| detail.name == table && (schema.is_empty() || detail.schema == schema))
            .cloned()
    }

    fn render_import_mapping(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(detail) = self.target_detail() else {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(muted(
                    "The target table's metadata is no longer available — go back and parse again.".to_owned(),
                    cx,
                ))
                .child(self.render_back_button("data-tools-import-back-source", ImportStep::Source, cx))
                .into_any_element();
        };
        let statuses: Vec<MappingStatus> = plan::mapping_statuses(&self.import_mapping, &detail);
        let mapped = statuses.iter().filter(|s| **s == MappingStatus::Mapped).count();
        let ignored = statuses.iter().filter(|s| **s == MappingStatus::Ignored).count();
        let blocking = statuses
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    MappingStatus::TypeError(_) | MappingStatus::NullError(_) | MappingStatus::DuplicateTarget(_)
                )
            })
            .count();

        let mut body = div().flex().flex_col().gap_2();
        body = body.child(muted(
            format!("{mapped} mapped · {ignored} ignored · {blocking} errors blocking"),
            cx,
        ));
        body = body.child(self.render_mapping_table(&detail, &statuses, cx));
        let mut actions = div().flex().items_center().gap_2().child(self.render_back_button(
            "data-tools-import-back-source-2",
            ImportStep::Source,
            cx,
        ));
        actions = actions.child(
            Button::new("data-tools-import-next-review")
                .primary()
                .label("Next: Review & Run →")
                .disabled(blocking > 0 || mapped == 0)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.import_step = ImportStep::Review;
                    cx.notify();
                })),
        );
        body.child(actions).into_any_element()
    }

    fn render_mapping_table(
        &self,
        detail: &db_pro_protocol::UiTableSummary,
        statuses: &[MappingStatus],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut table = div()
            .flex()
            .flex_col()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .child(mapping_header_row(cx));
        for (index, entry) in self.import_mapping.iter().enumerate() {
            let status = &statuses[index];
            let target_type = entry
                .matched_target
                .as_ref()
                .and_then(|name| detail.columns.iter().find(|column| &column.name == name))
                .map(|column| column.data_type.clone())
                .unwrap_or_else(|| "—".to_owned());
            let row = self.render_mapping_row(index, entry, &target_type, status, cx);
            table = table.child(scoped(("import-mapping", index), row));
        }
        table.into_any_element()
    }

    fn render_mapping_row(
        &self,
        index: usize,
        entry: &plan::MappingEntry,
        target_type: &str,
        status: &MappingStatus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_include = entry.matched_target.is_some();
        div()
            .flex()
            .items_center()
            .gap_2()
            .p_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_size(tokens::text_caption())
            .child(
                Checkbox::new(("data-tools-import-map-include", index))
                    .checked(!entry.ignored && can_include)
                    .disabled(!can_include)
                    .on_change(cx.listener(move |this, value, _, cx| {
                        this.toggle_import_mapping(index, *value, cx);
                    })),
            )
            .child(
                div()
                    .w(tokens::import_mapping_col_width())
                    .font_family("monospace")
                    .child(Label::new(entry.source.clone())),
            )
            .child(
                div()
                    .w(tokens::import_mapping_sample_width())
                    .text_color(cx.theme().muted_foreground)
                    .font_family("monospace")
                    .child(Label::new(truncate(&entry.sample, SAMPLE_PREVIEW_CHARS))),
            )
            .child(
                div()
                    .w(tokens::import_mapping_col_width())
                    .font_family("monospace")
                    .child(Label::new(
                        entry
                            .matched_target
                            .clone()
                            .unwrap_or_else(|| "— (no match)".to_owned()),
                    )),
            )
            .child(
                div()
                    .w(tokens::import_mapping_type_width())
                    .font_family("monospace")
                    .child(Label::new(target_type.to_owned())),
            )
            .child(status_tag(status))
            .into_any_element()
    }

    pub(super) fn toggle_import_mapping(&mut self, index: usize, include: bool, cx: &mut Context<Self>) {
        if let Some(entry) = self.import_mapping.get_mut(index) {
            if entry.matched_target.is_some() {
                entry.ignored = !include;
            }
        }
        cx.notify();
    }

    // ---- Step 3: Review & Run -------------------------------------------------

    fn build_import_sql(&self) -> Result<(String, String, String, usize), String> {
        let (schema, table) = plan::split_qualified(&self.import_target);
        if table.is_empty() {
            return Err("enter a target table".to_owned());
        }
        let (targets, rows) = plan::project_mapped_rows(&self.import_mapping, &self.import_data_rows);
        if targets.is_empty() {
            return Err("map at least one column before running the import".to_owned());
        }
        let sql = plan::build_import_insert_sql(&schema, &table, &targets, &rows)?;
        let row_count = rows.len();
        Ok((schema, table, sql, row_count))
    }

    fn render_import_review(&self, cx: &mut Context<Self>) -> AnyElement {
        let writes_busy = self.write_request.is_some() || self.pending_write.is_some();
        let built = self.build_import_sql();
        let mut body = div().flex().flex_col().gap_2();
        match &built {
            Ok((schema, table, sql, row_count)) => {
                body = body
                    .child(muted(
                        format!("Target: {} · {row_count} rows ready", self.target_label(schema, table)),
                        cx,
                    ))
                    .child(sql_preview_box(sql, tokens::import_review_sql_height(), cx));
            }
            Err(error) => {
                body = body.child(Alert::error("dt-import-review-error", error.clone()).small());
            }
        }
        let mut actions = div().flex().items_center().gap_2().child(self.render_back_button(
            "data-tools-import-back-mapping",
            ImportStep::Mapping,
            cx,
        ));
        actions = actions.child(
            Button::new("data-tools-apply-import")
                .danger()
                .label("Apply import…")
                .disabled(writes_busy || built.is_err())
                .on_click(cx.listener(|this, _, _, cx| this.prepare_apply_import(cx))),
        );
        body.child(actions).into_any_element()
    }

    pub(super) fn prepare_apply_import(&mut self, cx: &mut Context<Self>) {
        match self.build_import_sql() {
            Ok((schema, table, sql, row_count)) => {
                self.pending_write = Some(PendingWrite {
                    kind_label: "CSV import INSERT",
                    target_label: self.target_label(&schema, &table),
                    row_count,
                    sql,
                });
                self.import_write_pending = true;
                self.import_error = None;
            }
            Err(error) => self.import_error = Some(error),
        }
        cx.notify();
    }

    fn render_back_button(&self, id: &'static str, target: ImportStep, cx: &mut Context<Self>) -> AnyElement {
        Button::new(id)
            .secondary()
            .label("← Back")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.import_step = target;
                cx.notify();
            }))
            .into_any_element()
    }

    /// Resets the wizard to a blank Source File step — used when a new file
    /// is loaded (the old parse no longer applies) and after a successful
    /// import write (the staged rows have already been written).
    pub(super) fn invalidate_import_parse(&mut self) {
        self.import_step = ImportStep::Source;
        self.import_data_rows.clear();
        self.import_mapping.clear();
        self.import_target.clear();
        self.import_error = None;
    }
}

fn mapping_header_row(cx: &Context<DataToolsPanel>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .p_1p5()
        .bg(cx.theme().colors.table)
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(div().w(tokens::import_mapping_check_width()).child(Label::new("")))
        .child(
            div()
                .w(tokens::import_mapping_col_width())
                .child(Label::new("Source column")),
        )
        .child(
            div()
                .w(tokens::import_mapping_sample_width())
                .child(Label::new("Sample")),
        )
        .child(
            div()
                .w(tokens::import_mapping_col_width())
                .child(Label::new("Target column")),
        )
        .child(
            div()
                .w(tokens::import_mapping_type_width())
                .child(Label::new("Target type")),
        )
        .child(div().flex_1().child(Label::new("Status")))
        .into_any_element()
}

fn status_tag(status: &MappingStatus) -> AnyElement {
    match status {
        MappingStatus::Mapped => Tag::success().xsmall().child("MAPPED").into_any_element(),
        MappingStatus::Ignored => Tag::secondary().outline().xsmall().child("IGNORED").into_any_element(),
        MappingStatus::TypeError(reason) => Tag::danger()
            .xsmall()
            .child(format!("TYPE ERROR — {reason}"))
            .into_any_element(),
        MappingStatus::NullError(reason) => Tag::danger()
            .xsmall()
            .child(format!("NULL ERROR — {reason}"))
            .into_any_element(),
        MappingStatus::DuplicateTarget(reason) => Tag::danger()
            .xsmall()
            .child(format!("DUPLICATE TARGET — {reason}"))
            .into_any_element(),
    }
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_owned();
    }
    let mut out: String = value.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}
