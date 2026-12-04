use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum InputField {
    JoinLeft,
    JoinRight,
    Column,
    ColumnAlias,
    Aggregate,
    FilterLeft,
    FilterOperator,
    FilterValue,
    OrderBy,
    Limit,
    Offset,
}

impl InputField {
    const ALL: [(Self, &'static str); 11] = [
        (Self::JoinLeft, "left_alias.column"),
        (Self::JoinRight, "right_alias.column"),
        (Self::Column, "alias.column"),
        (Self::ColumnAlias, "AS alias (optional)"),
        (Self::Aggregate, "COUNT/SUM/AVG/MIN/MAX"),
        (Self::FilterLeft, "alias.column"),
        (Self::FilterOperator, "=, <>, LIKE, IS NULL"),
        (Self::FilterValue, "Value (text is quoted)"),
        (Self::OrderBy, "alias.column"),
        (Self::Limit, "LIMIT"),
        (Self::Offset, "OFFSET"),
    ];
}

#[derive(Default)]
pub(super) struct BuilderInputs {
    fields: HashMap<InputField, Entity<InputState>>,
    subscriptions: Vec<Subscription>,
}

impl BuilderInputs {
    pub(super) fn ensure(&mut self, window: &mut Window, cx: &mut Context<super::QueryBuilderPanel>) {
        for (field, placeholder) in InputField::ALL {
            if self.fields.contains_key(&field) {
                continue;
            }
            let state = cx.new(|cx| {
                let mut input = InputState::new(window, cx).placeholder(placeholder);
                match field {
                    InputField::FilterOperator => input.set_value("=", window, cx),
                    InputField::Limit => input.set_value("100", window, cx),
                    _ => {}
                }
                input
            });
            let subscription = cx.subscribe(&state, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            self.fields.insert(field, state);
            self.subscriptions.push(subscription);
        }
    }

    pub(super) fn entity(&self, field: InputField) -> Option<Entity<InputState>> {
        self.fields.get(&field).cloned()
    }

    pub(super) fn value(&self, field: InputField, cx: &App) -> String {
        self.fields
            .get(&field)
            .map(|state| state.read(cx).value().to_string())
            .unwrap_or_default()
    }
}
