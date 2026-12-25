//! The panel that shows and edits the selected object.

use db_pro_core::domain::table_properties::TableProperties;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, Textarea},
    scroll::ScrollableElement as _,
    select::Select,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, ClipboardItem, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::super::sidebar_destroy::notice;
use super::form_state::{Control, FormField, FormState};
use super::model::{object_locks, ObjectList, StagedKind};
use super::reports::{render_distribution, render_inbound};
use super::rows::{Cell, Tone};
use super::table_list::tone_tag;
use super::view::sql_box;
use super::{QueryWorkbench, TablePropertiesState};
use crate::app::{notifications::FeedbackLevel, theme::error_accent, tokens};

impl QueryWorkbench {
    pub(super) fn render_properties_inspector(
        &self,
        state: &TablePropertiesState,
        table: &TableProperties,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (body, footer) = match (&state.selected, &state.form) {
            (Some(key), _) if key.list == ObjectList::Statistics => (render_distribution(table, key, cx), None),
            (Some(key), _) if key.list == ObjectList::Inbound => (render_inbound(table, key, cx), None),
            (Some(_), Some(form)) => (
                self.render_object_form(state, form, cx),
                self.render_form_footer(state, table, form, cx),
            ),
            _ => (render_hint(cx), None),
        };
        div()
            .w(tokens::properties_inspector_width())
            .flex_none()
            .flex()
            .flex_col()
            .min_h_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(div().size_full().overflow_y_scrollbar().p_3().child(body)),
            )
            .children(footer.map(|footer| {
                div()
                    .flex_none()
                    .p_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(footer)
            }))
            .into_any_element()
    }

    fn render_object_form(&self, state: &TablePropertiesState, form: &FormState, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let locked = state
            .loaded
            .as_ref()
            .and_then(|table| object_locks(table, &form.key).edit);
        let fields: Vec<_> = form
            .visible_fields(cx)
            .into_iter()
            .map(|field| render_field(field, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(render_form_title(state, form))
            .children(locked.map(|reason| notice(reason, colors.muted_foreground)))
            .children(fields)
            .children(form.error.clone().map(|error| notice(error, error_accent(cx.theme()))))
            .children(self.render_object_sql(state, cx))
            .into_any_element()
    }

    fn render_object_sql(&self, state: &TablePropertiesState, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (title, sql) = state.inspector_sql(self.properties_driver()?, cx).ok()?;
        if sql.is_empty() {
            return None;
        }
        let copied = sql.clone();
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(field_label(title, cx))
                        .child(
                            Button::new("properties-copy-sql")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::Copy)
                                .label("Copy")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                                    this.push_toast(FeedbackLevel::Info, "Copied", "Copied the SQL to the clipboard.");
                                    cx.notify();
                                })),
                        ),
                )
                .child(sql_box(&sql, &self.connection.driver, cx))
                .into_any_element(),
        )
    }

    fn render_form_footer(
        &self,
        state: &TablePropertiesState,
        table: &TableProperties,
        form: &FormState,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        state
            .section
            .edit_blocker(self.properties_driver()?)
            .is_none()
            .then_some(())?;
        let locks = object_locks(table, &form.key);
        let staged = state.staging.get(&form.key).map(|edit| edit.kind());
        if locks.edit.is_some() && locks.drop.is_some() {
            return None;
        }
        let running = state.is_running();
        let grant = form.key.list == ObjectList::Grants;
        let undo = staged.is_some() && !form.is_dirty();
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .when(!form.key.is_new() && staged.is_none() && locks.drop.is_none(), |row| {
                    row.child(
                        Button::new("properties-stage-drop")
                            .danger()
                            .outline()
                            .small()
                            .icon(LucideIcon::Trash)
                            .label(if grant { "Stage Revoke" } else { "Stage Drop" })
                            .disabled(running || form.is_dirty())
                            .on_click(cx.listener(|this, _, _, cx| this.stage_properties_drop(cx))),
                    )
                })
                .when(undo, |row| {
                    row.child(
                        Button::new("properties-unstage")
                            .secondary()
                            .small()
                            .icon(LucideIcon::Undo2)
                            .label("Unstage")
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| this.unstage_properties_object(cx))),
                    )
                })
                .child(div().flex_1())
                .when(form.is_dirty() || (form.key.is_new() && staged.is_none()), |row| {
                    row.child(
                        Button::new("properties-reset")
                            .ghost()
                            .small()
                            .label(if form.key.is_new() && staged.is_none() {
                                "Cancel"
                            } else {
                                "Reset"
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.reset_properties_form(cx))),
                    )
                })
                .when(locks.edit.is_none() && staged != Some(StagedKind::Drop), |row| {
                    row.child(
                        Button::new("properties-stage")
                            .primary()
                            .small()
                            .label(stage_label(form, grant))
                            .disabled(running || !form.is_dirty())
                            .on_click(cx.listener(|this, _, _, cx| this.stage_properties_form(cx))),
                    )
                })
                .into_any_element(),
        )
    }
}

fn stage_label(form: &FormState, grant: bool) -> &'static str {
    match (form.key.is_new(), grant) {
        (true, true) => "Stage Grant",
        (true, false) => "Stage Create",
        (false, _) => "Stage Change",
    }
}

fn render_hint(cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child("Select a row to see its details.")
        .into_any_element()
}

fn render_form_title(state: &TablePropertiesState, form: &FormState) -> AnyElement {
    let noun = form.key.list.noun().unwrap_or_default();
    let title = if form.key.is_new() {
        format!("New {noun}")
    } else {
        form.base().name().to_owned()
    };
    let tag = match state.staging.get(&form.key).map(|edit| edit.kind()) {
        Some(StagedKind::Drop) => Cell::tag(StagedKind::Drop.label(form.key.list), Tone::Danger),
        Some(kind) => Cell::tag(kind.label(form.key.list), Tone::Warning),
        None => Cell::tag(noun.to_uppercase(), Tone::Primary),
    };
    inspector_title(title, &tag)
}

pub(super) fn inspector_title(title: String, tag: &Cell) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(tokens::text_ui())
                .font_semibold()
                .child(title),
        )
        .child(tone_tag(tag))
        .into_any_element()
}

pub(super) fn field_label(label: &'static str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(label)
        .into_any_element()
}

fn render_field(item: &FormField, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let field = &item.field;
    let control = match &item.control {
        Control::Check(checked) => {
            let id = field.id;
            return Checkbox::new(id)
                .small()
                .label(field.label)
                .checked(*checked)
                .disabled(!field.enabled)
                .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                    this.check_properties_field(id, *checked, cx);
                }))
                .into_any_element();
        }
        Control::Text(input) => Input::new(input).small().disabled(!field.enabled).into_any_element(),
        Control::Code(area) => Textarea::new(area)
            .h(tokens::properties_code_height())
            .disabled(!field.enabled)
            .into_any_element(),
        Control::Choice(select) => Select::new(select)
            .small()
            .disabled(!field.enabled)
            .accessibility_label(field.label)
            .into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(field_label(field.label, cx))
        .child(control)
        .into_any_element()
}
