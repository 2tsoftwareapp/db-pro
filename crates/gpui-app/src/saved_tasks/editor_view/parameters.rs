//! Default values for the placeholders in a SQL task (#662).

use crate::ui::keyed_label;
use std::collections::HashMap;

use db_pro_core::domain::query::parameter_binding::{ParameterDefault, ParameterValueKind};
use db_pro_core::domain::query::sql_parameters::discover_sql_parameters_for_driver;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    label::Label,
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, App, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Window};

use super::{new_input, TaskEditor};
use crate::saved_tasks::view::TasksPanel;

pub(super) struct ParameterField {
    name: String,
    input: Entity<InputState>,
    kind: ParameterValueKind,
}

impl TaskEditor {
    /// Keeps one field per placeholder in the SQL, holding on to what was typed for a name that stays.
    pub(in crate::saved_tasks) fn sync_parameters(
        &mut self,
        seeds: &[ParameterDefault],
        window: &mut Window,
        cx: &mut App,
    ) {
        let connection_id = self.selected_connection_id(cx);
        let driver = self.connection_drivers.get(&connection_id).cloned().unwrap_or_default();
        let sql = self.sql_input.read(cx).value().to_string();
        let mut previous: HashMap<String, ParameterField> = std::mem::take(&mut self.parameters)
            .into_iter()
            .map(|field| (field.name.clone(), field))
            .collect();
        self.parameters = discover_sql_parameters_for_driver(&sql, &driver)
            .into_iter()
            .map(|parameter| {
                previous.remove(&parameter.name).unwrap_or_else(|| {
                    let seed = seeds.iter().find(|seed| seed.name == parameter.name);
                    let value = seed.map_or("", |seed| seed.value.as_str());
                    ParameterField {
                        input: new_input(window, cx, "Default value", value),
                        kind: seed.map(|seed| seed.kind).unwrap_or_default(),
                        name: parameter.name,
                    }
                })
            })
            .collect();
    }

    pub(super) fn parameter_values(&self, cx: &App) -> Vec<ParameterDefault> {
        self.parameters
            .iter()
            .map(|field| ParameterDefault {
                name: field.name.clone(),
                value: field.input.read(cx).value().to_string(),
                kind: field.kind,
            })
            .collect()
    }

    pub(super) fn render_parameter_fields(&self, cx: &mut Context<TasksPanel>) -> Option<AnyElement> {
        if self.parameters.is_empty() {
            return None;
        }
        let mut block = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Label::new("Parameter defaults").text_color(cx.theme().muted_foreground));
        for (index, field) in self.parameters.iter().enumerate() {
            block = block.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().w(px(140.)).child(keyed_label(field.name.clone())))
                    .child(
                        div()
                            .w(px(260.))
                            .child(Input::new(&field.input).disabled(field.kind == ParameterValueKind::Null)),
                    )
                    .child(
                        Button::new(("task-editor-parameter-kind", index))
                            .secondary()
                            .small()
                            .label(field.kind.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(field) =
                                    this.editor.as_mut().and_then(|editor| editor.parameters.get_mut(index))
                                {
                                    field.kind = field.kind.next();
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        Some(block.into_any_element())
    }
}
