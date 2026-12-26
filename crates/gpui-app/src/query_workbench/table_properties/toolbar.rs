//! Filters on the left, actions on the right.

use db_pro_core::domain::table_design::TableSection;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::Input,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::super::WorkbenchEvent;
use super::model::{section_label, ObjectList};
use super::rows::{groups, rows};
use super::{QueryWorkbench, TablePropertiesState};
use crate::app::tokens;

impl QueryWorkbench {
    pub(super) fn render_properties_toolbar(&self, state: &TablePropertiesState, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(render_filters(state, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .children(self.render_section_actions(state, cx))
                    .child(self.render_properties_refresh_action(state, cx))
                    .children(render_staged_actions(state, cx)),
            )
            .into_any_element()
    }

    fn render_section_actions(&self, state: &TablePropertiesState, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut actions = Vec::new();
        match state.section {
            TableSection::Constraints | TableSection::Indexes => actions.push(
                Button::new("properties-ask-ai")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Sparkles)
                    .label("Ask AI")
                    .on_click(cx.listener(|this, _, _, cx| this.ask_about_properties(cx)))
                    .into_any_element(),
            ),
            TableSection::ForeignKeys => actions.push(
                Button::new("properties-open-er")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Workflow)
                    .label("Open in ER")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some((schema, table)) = this.active_table_key() {
                            this.open_schema_diagram(schema, table);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            TableSection::Statistics => actions.push(self.render_analyze_action(state, cx)),
            _ => {}
        }
        let editable = self
            .properties_driver()
            .is_some_and(|driver| state.section.edit_blocker(driver).is_none());
        if editable {
            let creatable = ObjectList::of_section(state.section).iter();
            actions.extend(creatable.filter_map(|&list| {
                let label = format!("New {}", list.noun()?);
                Some(
                    Button::new(label.clone())
                        .secondary()
                        .small()
                        .icon(LucideIcon::Plus)
                        .label(label)
                        .disabled(state.is_running())
                        .on_click(cx.listener(move |this, _, _, cx| this.new_properties_object(list, cx)))
                        .into_any_element(),
                )
            }));
        }
        actions
    }

    fn render_analyze_action(&self, state: &TablePropertiesState, cx: &mut Context<Self>) -> AnyElement {
        let blocker = self
            .analyze_plan()
            .err()
            .or_else(|| self.properties_apply_blocker().map(str::to_owned));
        let running = state.run.is_some_and(|run| run.analyze);
        Button::new("properties-analyze")
            .primary()
            .small()
            .icon(LucideIcon::ChartColumn)
            .label("Run ANALYZE")
            .loading(running)
            .disabled(blocker.is_some())
            .when_some(blocker.filter(|_| !running), |button, reason| button.tooltip(reason))
            .on_click(cx.listener(|this, _, _, cx| this.run_table_analyze(cx)))
            .into_any_element()
    }

    fn render_properties_refresh_action(&self, state: &TablePropertiesState, cx: &mut Context<Self>) -> AnyElement {
        let unsaved = state.has_unsaved_changes();
        Button::new("properties-refresh")
            .secondary()
            .small()
            .icon(LucideIcon::RefreshCw)
            .label("Refresh")
            .loading(state.request.is_some())
            .disabled(unsaved || state.request.is_some())
            .when(unsaved, |button| button.tooltip("Apply or discard the changes first"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.load_table_properties();
                cx.notify();
            }))
            .into_any_element()
    }

    /// Hands the definitions of the section to the agent, with a question to start from.
    fn ask_about_properties(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &self.table_preview else {
            return;
        };
        let state = &preview.properties;
        let Some(table) = &state.loaded else {
            return;
        };
        let question = if state.section == TableSection::Indexes {
            "Which indexes are missing, redundant or unused, and why?"
        } else {
            "Which constraints are missing or could be stricter, and why?"
        };
        let lines: Vec<_> = [ObjectList::Columns, ObjectList::Constraints, ObjectList::Indexes]
            .into_iter()
            .flat_map(|list| {
                let objects = rows(table, &state.staging, list).into_iter().map(|row| {
                    let cells: Vec<_> = row.cells.into_iter().map(|cell| cell.text).collect();
                    format!("- {}", cells.join(" | "))
                });
                std::iter::once(format!("{}:", list.title())).chain(objects.collect::<Vec<_>>())
            })
            .collect();
        let prompt = format!(
            "Review the {} of table {}.{}. {question}\n\n{}",
            section_label(state.section).to_lowercase(),
            preview.schema,
            preview.table,
            lines.join("\n")
        );
        cx.emit(WorkbenchEvent::AskAgent(prompt));
    }
}

fn render_filters(state: &TablePropertiesState, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let chips = state.loaded.as_ref().map_or_else(Vec::new, |table| {
        let lists = ObjectList::of_section(state.section).iter();
        let all: Vec<_> = lists.flat_map(|&list| rows(table, &state.staging, list)).collect();
        let mut chips = vec![(None, all.len())];
        chips.extend(groups(&all).into_iter().map(|(name, count)| (Some(name), count)));
        chips
    });
    // One group would select the same rows as "All".
    let staged = state.staging.count_in(state.section) > 0;
    let useful = chips.len() > 2 || staged || state.group.is_some();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .children(chips.into_iter().filter(|_| useful).map(|(group, count)| {
            let name = group.clone().unwrap_or_else(|| "All".to_owned());
            Button::new(format!("properties-group-{name}"))
                .ghost()
                .xsmall()
                .selected(group == state.group)
                .label(format!("{name} ({count})"))
                .on_click(cx.listener(move |this, _, _, cx| this.set_properties_group(group.clone(), cx)))
        }))
        .children(state.filter.as_ref().map(|(input, _)| {
            div().w(tokens::properties_filter_width()).child(
                Input::new(input)
                    .small()
                    .cleanable(true)
                    .prefix(gpui_kit::component::Icon::new(LucideIcon::ListFilter).xsmall()),
            )
        }))
        .into_any_element()
}

fn render_staged_actions(state: &TablePropertiesState, cx: &mut Context<QueryWorkbench>) -> Vec<AnyElement> {
    let count = state.staged_count();
    if count == 0 {
        return Vec::new();
    }
    let running = state.is_running();
    vec![
        Tag::warning()
            .outline()
            .small()
            .child(format!("{count} Staged"))
            .into_any_element(),
        Button::new("properties-discard")
            .secondary()
            .small()
            .label("Discard")
            .disabled(running)
            .on_click(cx.listener(|this, _, _, cx| this.discard_properties_changes(cx)))
            .into_any_element(),
        Button::new("properties-preview-sql")
            .secondary()
            .small()
            .label("Preview SQL")
            .on_click(cx.listener(|this, _, window, cx| this.open_properties_review(true, window, cx)))
            .into_any_element(),
        Button::new("properties-review-apply")
            .primary()
            .small()
            .icon(LucideIcon::ListChecks)
            .label(format!("Review & Apply ({count})"))
            .loading(running)
            .on_click(cx.listener(|this, _, window, cx| this.open_properties_review(false, window, cx)))
            .into_any_element(),
    ]
}
