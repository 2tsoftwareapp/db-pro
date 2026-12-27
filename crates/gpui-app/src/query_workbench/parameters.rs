use std::collections::{HashMap, HashSet};

use db_pro_core::domain::{
    connection::DriverType,
    query::{
        parameter_binding::{bind_sql_parameters, ParameterDefault},
        sql_parameters::{discover_sql_parameters_for_driver, DiscoveredParameter},
    },
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

pub(super) use db_pro_core::domain::query::parameter_binding::ParameterValueKind as ValueKind;

use super::query_origin::QueryOrigin;
use super::PendingQuery;

#[derive(Default)]
pub(super) struct QueryParameters {
    discovered: Vec<DiscoveredParameter>,
    inputs: HashMap<String, Entity<InputState>>,
    values: HashMap<String, String>,
    kinds: HashMap<String, ValueKind>,
    subscriptions: HashMap<String, Subscription>,
}

impl QueryParameters {
    pub(super) fn sync(
        &mut self,
        sql: &str,
        driver: &str,
        tab_id: String,
        window: &mut Window,
        cx: &mut Context<super::QueryWorkbench>,
    ) {
        self.discovered = discover_sql_parameters_for_driver(sql, driver);
        let active: HashSet<_> = self.discovered.iter().map(|parameter| parameter.name.clone()).collect();
        self.inputs.retain(|name, _| active.contains(name));
        self.values.retain(|name, _| active.contains(name));
        self.kinds.retain(|name, _| active.contains(name));
        self.subscriptions.retain(|name, _| active.contains(name));

        for parameter in &self.discovered {
            if self.inputs.contains_key(&parameter.name) {
                continue;
            }
            let name = parameter.name.clone();
            let subscription_tab_id = tab_id.clone();
            let value = self.values.get(&parameter.name).cloned();
            let state = cx.new(|cx| {
                let mut input = InputState::new(window, cx).placeholder("Value");
                if let Some(value) = value {
                    input.set_value(value, window, cx);
                }
                input
            });
            let subscription = cx.subscribe(&state, move |this, state, event, cx| match event {
                InputEvent::Change => {
                    if let Some(tab) = this.tabs.iter_mut().find(|tab| tab.id == subscription_tab_id) {
                        tab.query_parameters
                            .set_value(name.clone(), state.read(cx).value().to_string());
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.run(cx);
                    cx.notify();
                }
                _ => {}
            });
            self.inputs.insert(parameter.name.clone(), state);
            self.subscriptions.insert(parameter.name.clone(), subscription);
        }
    }

    /// What is filled in now, to be remembered with a saved query.
    pub(super) fn filled(&self) -> Vec<ParameterDefault> {
        self.discovered
            .iter()
            .filter(|parameter| self.values.contains_key(&parameter.name) || self.kinds.contains_key(&parameter.name))
            .map(|parameter| ParameterDefault {
                name: parameter.name.clone(),
                value: self.values.get(&parameter.name).cloned().unwrap_or_default(),
                kind: self.kind(&parameter.name),
            })
            .collect()
    }

    /// Puts remembered values back; the next `sync` shows them in new fields.
    pub(super) fn restore(&mut self, remembered: &[ParameterDefault]) {
        for parameter in remembered {
            self.inputs.remove(&parameter.name);
            self.subscriptions.remove(&parameter.name);
            self.values.insert(parameter.name.clone(), parameter.value.clone());
            self.kinds.insert(parameter.name.clone(), parameter.kind);
        }
    }

    pub(super) fn discovered(&self) -> &[DiscoveredParameter] {
        &self.discovered
    }

    pub(super) fn input(&self, name: &str) -> Option<&Entity<InputState>> {
        self.inputs.get(name)
    }

    pub(super) fn set_value(&mut self, name: String, value: String) {
        self.values.insert(name, value);
    }

    pub(super) fn kind(&self, name: &str) -> ValueKind {
        self.kinds.get(name).copied().unwrap_or_default()
    }

    pub(super) fn cycle_kind(&mut self, name: &str) {
        self.kinds.insert(name.to_owned(), self.kind(name).next());
    }

    /// Binds parameters found in the executed text only, not the whole buffer.
    pub(super) fn prepare(
        &self,
        origin: QueryOrigin,
        driver_name: &str,
        driver: DriverType,
    ) -> Result<PendingQuery, String> {
        let (sql, params) = bind_sql_parameters(&origin.sql, driver_name, driver, &self.values, &self.kinds)?;
        Ok(PendingQuery {
            sql,
            origin,
            params,
            schema: None,
        })
    }
}

#[cfg(test)]
#[path = "tests/parameters_tests.rs"]
mod tests;
