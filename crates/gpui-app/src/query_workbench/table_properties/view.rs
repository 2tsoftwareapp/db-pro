//! Lays out the Properties view.

use db_pro_core::domain::table_design::TableSection;
use db_pro_core::domain::table_properties::TableProperties;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    table::DataTable,
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, App, Context, Div, IntoElement as _, ParentElement as _, Styled as _, StyledText, Window,
};

use super::super::sidebar_destroy::notice;
use super::super::table_data_ddl_view::sql_highlights;
use super::facts::{facts, Fact};
use super::model::{section_label, ObjectList};
use super::rows::{rows, section_count};
use super::table_list::tone_color;
use super::{QueryWorkbench, TablePropertiesState};
use crate::app::{theme::surface_lowest, tokens};

impl QueryWorkbench {
    pub(in crate::query_workbench) fn render_table_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.prepare_table_properties(window, cx);
        let Some(preview) = &self.table_preview else {
            return div().into_any_element();
        };
        let state = &preview.properties;
        let Some(table) = state.loaded.clone() else {
            return render_unloaded(state, cx);
        };
        let wide = window.viewport_size().width >= tokens::properties_wide_window();
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(!wide, |main| {
                main.child(div().px_3().child(render_section_tabs(state, &table, cx)))
            })
            .children(
                state
                    .notice
                    .clone()
                    .map(|text| div().px_3().pt_2().child(notice(text, cx.theme().warning))),
            )
            .children(self.section_note(state).map(|text| {
                div()
                    .px_3()
                    .pt_2()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(text)
            }))
            .child(self.render_lists(state, &table, cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.render_properties_toolbar(state, cx))
            .child(render_facts(&facts(&table, state.section), cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(wide, |row| row.child(render_section_menu(state, &table, cx)))
                    .child(main)
                    .child(self.render_properties_inspector(state, &table, cx)),
            )
            .into_any_element()
    }

    /// Why this section cannot be changed, when it cannot.
    fn section_note(&self, state: &TablePropertiesState) -> Option<&'static str> {
        match self.properties_driver() {
            Some(driver) => state.section.edit_blocker(driver),
            None => Some("Table structure is shown read-only for this database engine."),
        }
    }

    fn render_lists(
        &self,
        state: &TablePropertiesState,
        table: &TableProperties,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The note above already says that this engine has no privileges.
        let lists = match state.section {
            TableSection::Permissions if table.access.is_none() => &[],
            section => ObjectList::of_section(section),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_3()
            .children(lists.iter().map(|&list| {
                let shown = state
                    .lists
                    .get(list)
                    .map_or(0, |entity| super::table_list::row_count(entity, cx));
                let total = rows(table, &state.staging, list).len();
                let body = match state.lists.get(list) {
                    Some(entity) if shown > 0 => DataTable::new(entity)
                        .small()
                        .stripe(false)
                        .bordered(true)
                        .into_any_element(),
                    _ => render_empty_list(list, total, cx),
                };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    // The table ends with its last row, and lists share the height when they are long.
                    .max_h(tokens::properties_row_height() * (shown.max(1) as f32 + 2.6))
                    .child(self.render_list_header(list, total, cx))
                    .child(div().flex_1().min_h_0().child(body))
            }))
            .into_any_element()
    }

    fn render_list_header(&self, list: ObjectList, total: usize, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(div().text_size(tokens::text_ui()).font_semibold().child(list.title()))
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(total.to_string()),
            )
            .when(list == ObjectList::Policies, |row| {
                row.child(div().flex_1()).children(self.render_row_security(cx))
            })
            .into_any_element()
    }

    fn render_row_security(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.table_preview.as_ref()?.properties;
        let security = state.staging.security(state.server_security()?);
        let locked = state.is_running();
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    Checkbox::new("properties-rls")
                        .small()
                        .label("Enable RLS")
                        .checked(security.enabled)
                        .disabled(locked)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            let checked = *checked;
                            this.stage_row_security(|security| security.enabled = checked, cx);
                        })),
                )
                .child(
                    Checkbox::new("properties-rls-force")
                        .small()
                        .label("Force on owner")
                        .checked(security.forced)
                        .disabled(locked)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            let checked = *checked;
                            this.stage_row_security(|security| security.forced = checked, cx);
                        })),
                )
                .into_any_element(),
        )
    }
}

fn render_unloaded(state: &TablePropertiesState, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let centered = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .gap_2();
    let Some(error) = &state.error else {
        return centered
            .child(Spinner::new().color(cx.theme().muted_foreground))
            .child(Label::new("Loading table properties…"))
            .into_any_element();
    };
    centered
        .child(
            Alert::error("table-properties-error", error.clone())
                .title("Could not load table properties")
                .max_w(tokens::explorer_dialog_width()),
        )
        .child(
            Button::new("table-properties-retry")
                .secondary()
                .small()
                .label("Try Again")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_table_properties();
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_facts(facts: &[Fact], cx: &App) -> AnyElement {
    let colors = cx.theme().colors;
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .gap_x_6()
        .gap_y_1()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(colors.border)
        .bg(surface_lowest(cx.theme()))
        .text_size(tokens::text_caption())
        .children(facts.iter().map(|fact| {
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(div().text_color(colors.muted_foreground).child(fact.label))
                .child(
                    div()
                        .truncate()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(tone_color(fact.tone, cx))
                        .child(fact.value.clone()),
                )
        }))
        .into_any_element()
}

fn section_icon(section: TableSection) -> LucideIcon {
    match section {
        TableSection::Columns => LucideIcon::Columns3,
        TableSection::Constraints => LucideIcon::ShieldCheck,
        TableSection::ForeignKeys => LucideIcon::Link,
        TableSection::Indexes => LucideIcon::Zap,
        TableSection::Triggers => LucideIcon::Workflow,
        TableSection::Statistics => LucideIcon::ChartColumn,
        TableSection::Permissions => LucideIcon::KeyRound,
    }
}

/// The number of objects, with a dot while some of them have staged changes.
fn section_badge(state: &TablePropertiesState, table: &TableProperties, section: TableSection) -> String {
    let count = section_count(table, section).map(|count| count.to_string());
    let staged = (state.staging.count_in(section) > 0).then(|| "●".to_owned());
    staged.into_iter().chain(count).collect::<Vec<_>>().join(" ")
}

fn render_section_menu(
    state: &TablePropertiesState,
    table: &TableProperties,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let items = TableSection::ALL.map(|section| {
        let staged = state.staging.count_in(section) > 0;
        let badge = div()
            .text_color(if staged {
                cx.theme().warning
            } else {
                cx.theme().muted_foreground
            })
            .child(section_badge(state, table, section));
        Button::new(section_label(section))
            .ghost()
            .small()
            .w_full()
            .selected(section == state.section)
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .child(Icon::new(section_icon(section)).small())
                    .child(div().flex_1().child(section_label(section)))
                    .child(badge),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.set_properties_section(section, cx)))
    });
    div()
        .w(tokens::properties_nav_width())
        .flex_none()
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .border_r_1()
        .border_color(cx.theme().border)
        .children(items)
        .into_any_element()
}

fn render_section_tabs(
    state: &TablePropertiesState,
    table: &TableProperties,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let selected = TableSection::ALL
        .iter()
        .position(|section| *section == state.section)
        .unwrap_or_default();
    TabBar::new("properties-sections")
        .underline()
        .small()
        .selected_index(selected)
        .children(TableSection::ALL.map(|section| {
            let badge = section_badge(state, table, section);
            Tab::new().label(format!("{} {badge}", section_label(section)).trim_end().to_owned())
        }))
        .on_click(cx.listener(|this, index: &usize, _, cx| {
            if let Some(section) = TableSection::ALL.get(*index) {
                this.set_properties_section(*section, cx);
            }
        }))
        .into_any_element()
}

fn render_empty_list(list: ObjectList, total: usize, cx: &App) -> AnyElement {
    let text = match list {
        _ if total > 0 => "Nothing matches the filter.",
        ObjectList::Statistics => "No planner statistics yet. Run ANALYZE to collect them.",
        ObjectList::Inbound => "No other table references this one.",
        _ => "None on this table.",
    };
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

/// Highlighted SQL that scrolls inside the height the caller allows.
pub(super) fn sql_box(sql: &str, driver: &str, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
        .child(
            div()
                .min_h_0()
                .overflow_y_scrollbar()
                .p_2()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::text_caption())
                .child(StyledText::new(sql.to_owned()).with_highlights(sql_highlights(sql, driver, cx))),
        )
}
