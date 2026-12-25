//! The panel beside the grid that adds one row, adds many, or changes the ticked ones.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, Textarea},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _};

use super::table_data_edit::batch::{BatchForm, GENERATED_ROW_COUNTS};
use super::table_data_edit::panel::{FillState, FillTarget, PanelForm, RowPanel};
use super::table_data_edit::row_form::{FieldMode, RowField, RowForm};
use super::table_data_preview::TableDataPreview;
use super::table_fill::egress_note;
use super::QueryWorkbench;
use crate::app::tokens;

const LISTED_ROWS: usize = 3;

/// `1 row`, `3 rows`.
pub(super) fn counted_rows(count: usize) -> String {
    format!("{count} row{}", if count == 1 { "" } else { "s" })
}

struct PanelText {
    icon: LucideIcon,
    title: String,
    subject: String,
    stage: String,
}

fn panel_text(form: &PanelForm) -> PanelText {
    match form {
        PanelForm::Batch(batch) => batch_text(batch),
        PanelForm::Row(form) => form
            .update_count()
            .map_or_else(new_row_text, |count| update_text(form, count)),
    }
}

fn batch_text(batch: &BatchForm) -> PanelText {
    let rows = match &batch.checked {
        Some(Ok(rows)) => counted_rows(*rows),
        _ => "rows".to_owned(),
    };
    PanelText {
        icon: LucideIcon::ListPlus,
        title: "Bulk Insert".to_owned(),
        subject: "new records".to_owned(),
        stage: format!("Stage {rows}"),
    }
}

fn new_row_text() -> PanelText {
    PanelText {
        icon: LucideIcon::SquarePlus,
        title: "Insert One Row".to_owned(),
        subject: "1 new record".to_owned(),
        stage: "Stage row".to_owned(),
    }
}

fn update_text(form: &RowForm, count: usize) -> PanelText {
    let mut subject = form.row_labels(LISTED_ROWS).join("; ");
    if count > LISTED_ROWS {
        subject.push_str(&format!(" and {} more", count - LISTED_ROWS));
    }
    PanelText {
        icon: LucideIcon::SquarePen,
        title: if count == 1 {
            "Update One Row".to_owned()
        } else {
            format!("Bulk Update {}", counted_rows(count))
        },
        subject,
        stage: format!("Stage update of {}", counted_rows(count)),
    }
}

/// Why the panel cannot be staged yet, for the tooltip.
fn stage_blocker(form: &PanelForm, is_filling: bool) -> Option<&'static str> {
    if is_filling {
        return Some("Wait for the suggestion, or stop it");
    }
    match form {
        PanelForm::Row(form) if !form.can_stage() => Some("Set at least one column"),
        PanelForm::Batch(batch) if !matches!(batch.checked, Some(Ok(_))) => Some("Enter valid rows first"),
        PanelForm::Row(_) | PanelForm::Batch(_) => None,
    }
}

impl QueryWorkbench {
    pub(super) fn render_row_panel(
        &self,
        preview: &TableDataPreview,
        panel: &RowPanel,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = panel_text(&panel.form);
        let body = match &panel.form {
            PanelForm::Row(form) => render_fields(form, &panel.fill, cx),
            PanelForm::Batch(batch) => render_batch(batch, cx),
        };
        div()
            .flex()
            .flex_col()
            .w(tokens::grid_row_panel_width())
            .flex_shrink_0()
            .min_h_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .text_size(tokens::text_caption())
            .child(render_heading(&text, preview, panel, cx))
            .child(
                div().flex_1().min_h_0().overflow_y_scrollbar().child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_3()
                        .child(body)
                        .child(render_fill_options(&panel.fill, cx)),
                ),
            )
            .children(preview.edit.error.as_ref().map(|error| {
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_color(cx.theme().danger)
                    .child(error.clone())
            }))
            .child(render_footer(text.stage, preview, panel, cx))
            .into_any_element()
    }
}

fn render_heading(
    text: &PanelText,
    preview: &TableDataPreview,
    panel: &RowPanel,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let table = format!("{}.{} · {}", preview.schema, preview.table, text.subject);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(Icon::new(text.icon).small().text_color(cx.theme().blue))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_semibold()
                        .text_size(tokens::text_ui())
                        .child(text.title.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .child(table),
                ),
        )
        .children(render_fill_all(panel, cx))
        .child(
            Button::new("close-row-panel")
                .ghost()
                .small()
                .icon(LucideIcon::X)
                .tooltip("Close without staging (Esc)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_row_panel();
                    cx.notify();
                })),
        )
        .into_any_element()
}

/// An update changes only the columns that were chosen, so there it is filled field by field.
fn render_fill_all(panel: &RowPanel, cx: &mut Context<QueryWorkbench>) -> Option<AnyElement> {
    let (label, tooltip, target) = match &panel.form {
        PanelForm::Row(form) if form.update_count().is_some() => return None,
        PanelForm::Row(_) => (
            "AI Fill All",
            "Suggest a value for every field that is empty or NULL",
            FillTarget::EmptyFields,
        ),
        PanelForm::Batch(batch) if batch.checked.is_some() => {
            ("Regenerate", "Replace the rows below with new ones", FillTarget::Batch)
        }
        PanelForm::Batch(_) => ("AI Generate", "Suggest rows for this table", FillTarget::Batch),
    };
    let is_filling = panel.fill.pending.is_some();
    Some(
        Button::new("ai-fill-all")
            .outline()
            .small()
            .icon(Icon::new(LucideIcon::Sparkles).text_color(cx.theme().magenta))
            .label(label)
            .tooltip(tooltip)
            .loading(is_filling)
            .disabled(is_filling)
            .on_click(cx.listener(move |this, _, _, cx| this.request_table_fill(target.clone(), cx)))
            .into_any_element(),
    )
}

fn render_fields(form: &RowForm, fill: &FillState, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    if form.fields().is_empty() {
        return div()
            .text_color(cx.theme().muted_foreground)
            .child("The database fills in every column of this table.")
            .into_any_element();
    }
    let fields: Vec<AnyElement> = form
        .fields()
        .iter()
        .enumerate()
        .map(|(index, field)| render_field(index, field, fill, cx))
        .collect();
    div().flex().flex_wrap().gap_3().children(fields).into_any_element()
}

/// Whether the values are too long for half the panel.
fn is_wide(field: &RowField) -> bool {
    let kind = field.column.data_type.to_ascii_lowercase();
    kind.contains("json") || kind.contains("bytea") || kind.contains("blob")
}

fn choices(field: &RowField) -> Vec<String> {
    if field.column.data_type.to_ascii_lowercase().contains("bool") {
        vec!["true".to_owned(), "false".to_owned()]
    } else {
        field.column.enum_labels.clone()
    }
}

fn render_field(index: usize, field: &RowField, fill: &FillState, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let item = div().flex().flex_col().gap_1();
    let item = if is_wide(field) {
        item.w_full()
    } else {
        item.w(tokens::grid_field_width())
    };
    item.child(render_field_name(index, field, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(field.mode != FieldMode::Value, |input| input.opacity(0.6))
                        .child(
                            Input::new(&field.input)
                                .small()
                                .when(!choices(field).is_empty(), |input| {
                                    input.suffix(render_choices(index, field, cx))
                                }),
                        ),
                )
                .child(render_fill_field(index, &field.column.name, fill, cx)),
        )
        .into_any_element()
}

fn render_field_name(index: usize, field: &RowField, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let kind = if field.column.enum_labels.is_empty() {
        field.column.data_type.to_ascii_lowercase()
    } else {
        "enum".to_owned()
    };
    let is_written = matches!(field.mode, FieldMode::Value | FieldMode::Null);
    let mode_color = if is_written {
        cx.theme().warning
    } else {
        cx.theme().muted_foreground
    };
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .font_family(cx.theme().mono_font_family.clone())
        .child(
            div()
                .flex_shrink_0()
                .max_w_2_3()
                .truncate()
                .child(field.column.name.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(cx.theme().muted_foreground)
                .child(kind),
        )
        .child(render_mode(index, field.mode, mode_color, cx))
        .into_any_element()
}

fn render_fill_field(index: usize, name: &str, fill: &FillState, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let target = FillTarget::Field(name.to_owned());
    let is_target = fill.pending.as_ref().is_some_and(|pending| pending.target == target);
    Button::new(("ai-fill-field", index))
        .outline()
        .small()
        .icon(Icon::new(LucideIcon::Sparkles).text_color(cx.theme().magenta))
        .tooltip("Suggest a value for this column")
        .loading(is_target)
        .disabled(fill.pending.is_some())
        .on_click(cx.listener(move |this, _, _, cx| this.request_table_fill(target.clone(), cx)))
        .into_any_element()
}

fn render_mode(index: usize, mode: FieldMode, color: Hsla, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    Button::new(("field-mode", index))
        .ghost()
        .xsmall()
        .child(div().text_color(color).child(mode.label()))
        .tooltip("Switch between a value and what else this column can take")
        .on_click(cx.listener(move |this, _, _, cx| {
            this.cycle_field_mode(index);
            cx.notify();
        }))
        .into_any_element()
}

fn render_choices(index: usize, field: &RowField, cx: &Context<QueryWorkbench>) -> AnyElement {
    let choices = choices(field);
    let input = field.input.clone();
    let workbench = cx.weak_entity();
    Button::new(("field-choices", index))
        .ghost()
        .xsmall()
        .icon(LucideIcon::ChevronDown)
        .tooltip("Choose a value")
        .dropdown_menu(move |menu: PopupMenu, _, _| {
            choices.iter().fold(menu, |menu, choice| {
                let (input, choice, workbench) = (input.clone(), choice.clone(), workbench.clone());
                menu.item(PopupMenuItem::new(choice.clone()).on_click(move |_, window, cx| {
                    input.update(cx, |input, cx| input.set_value(choice.clone(), window, cx));
                    let _ = workbench.update(cx, |this, cx| {
                        this.use_typed_field_value(index, &input);
                        cx.notify();
                    });
                }))
            })
        })
        .into_any_element()
}

fn render_batch(batch: &BatchForm, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let (message, color) = match &batch.checked {
        None => (
            "Paste a JSON array, or let AI generate rows. Columns you leave out get their default.".to_owned(),
            cx.theme().muted_foreground,
        ),
        Some(Ok(rows)) => (format!("{} ready to stage", counted_rows(*rows)), cx.theme().success),
        Some(Err(error)) => (error.clone(), cx.theme().danger),
    };
    let count = batch.count;
    let workbench = cx.weak_entity();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div().flex().items_center().gap_2().child("Rows to generate:").child(
                Button::new("generated-row-count")
                    .outline()
                    .small()
                    .label(counted_rows(count))
                    .dropdown_caret(true)
                    .dropdown_menu(move |menu: PopupMenu, _, _| {
                        GENERATED_ROW_COUNTS.iter().fold(menu, |menu, &choice| {
                            let workbench = workbench.clone();
                            menu.item(
                                PopupMenuItem::new(counted_rows(choice))
                                    .checked(choice == count)
                                    .on_click(move |_, _, cx| {
                                        let _ = workbench.update(cx, |this, cx| {
                                            this.set_generated_row_count(choice);
                                            cx.notify();
                                        });
                                    }),
                            )
                        })
                    }),
            ),
        )
        .child(
            Textarea::new(&batch.input)
                .h(tokens::grid_batch_height())
                .font_family(cx.theme().mono_font_family.clone()),
        )
        .child(div().text_color(color).child(message))
        .into_any_element()
}

fn render_fill_options(fill: &FillState, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let colors = cx.theme().colors;
    let mut options = div()
        .flex()
        .flex_col()
        .gap_2()
        .p_2()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(colors.magenta.alpha(0.35))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .font_semibold()
                .child(Icon::new(LucideIcon::Sparkles).xsmall().text_color(colors.magenta))
                .child("AI Fill"),
        )
        .child(Input::new(&fill.instructions).small())
        .child(
            Checkbox::new("ai-fill-examples")
                .small()
                .label("Use loaded rows as examples")
                .checked(fill.sends_rows)
                .disabled(fill.pending.is_some())
                .on_click(cx.listener(|this, sends_rows: &bool, _, cx| {
                    this.toggle_example_rows(*sends_rows);
                    cx.notify();
                })),
        )
        .child(
            div()
                .text_color(colors.muted_foreground)
                .child(egress_note(fill.sends_rows)),
        );
    if let Some(error) = &fill.error {
        options = options.child(div().text_color(colors.danger).child(error.clone()));
    }
    let stop = |label: &'static str| {
        Button::new("stop-ai-fill")
            .outline()
            .small()
            .label(label)
            .on_click(cx.listener(|this, _, _, cx| this.stop_table_fill(cx)))
    };
    if fill.pending.is_some() {
        options = options.child(div().flex().child(stop("Stop")));
    } else if fill.asking.is_some() {
        options = options.child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("allow-ai-fill")
                        .primary()
                        .small()
                        .label("Send to AI provider")
                        .on_click(cx.listener(|this, _, _, cx| this.allow_table_fill(cx))),
                )
                .child(stop("Not now")),
        );
    }
    options.into_any_element()
}

fn render_footer(
    stage: String,
    preview: &TableDataPreview,
    panel: &RowPanel,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let blocker = stage_blocker(&panel.form, panel.fill.pending.is_some());
    let locked = preview.request_id.is_some() || !preview.edit.accepts_changes();
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_2()
        .px_3()
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(cx.theme().muted_foreground)
                .child("Next: review the SQL. Nothing is saved yet."),
        )
        .child(
            Button::new("cancel-row-panel")
                .outline()
                .small()
                .label("Cancel")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_row_panel();
                    cx.notify();
                })),
        )
        .child(
            Button::new("stage-row-panel")
                .primary()
                .small()
                .label(stage)
                .tooltip(blocker.unwrap_or("Add to the staged changes and open the review"))
                .disabled(locked || blocker.is_some())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stage_row_panel(cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/table_row_panel_view_tests.rs"]
mod tests;
