use std::collections::{HashMap, HashSet};

use db_pro_core::domain::{
    connection::DriverType,
    query::{
        sql_parameters::{
            discover_sql_parameters_for_driver, placeholder_style_for_driver, prepare_bound_sql, DiscoveredParameter,
        },
        QueryParam,
    },
    safety::split_statements_for_driver,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

use super::query_origin::QueryOrigin;
use super::PendingQuery;

#[derive(Default)]
pub(super) struct QueryParameters {
    discovered: Vec<DiscoveredParameter>,
    inputs: HashMap<String, Entity<InputState>>,
    values: HashMap<String, String>,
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
        self.subscriptions.retain(|name, _| active.contains(name));

        for parameter in &self.discovered {
            if self.inputs.contains_key(&parameter.name) {
                continue;
            }
            let name = parameter.name.clone();
            let subscription_tab_id = tab_id.clone();
            let state = cx.new(|cx| InputState::new(window, cx).placeholder("Value"));
            let subscription = cx.subscribe(&state, move |this, state, event, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(tab) = this.tabs.iter_mut().find(|tab| tab.id == subscription_tab_id) {
                        tab.query_parameters
                            .set_value(name.clone(), state.read(cx).value().to_string());
                    }
                    cx.notify();
                }
            });
            self.inputs.insert(parameter.name.clone(), state);
            self.subscriptions.insert(parameter.name.clone(), subscription);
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

    /// Binds parameters found in the executed text only, not the whole buffer.
    pub(super) fn prepare(
        &self,
        origin: QueryOrigin,
        driver_name: &str,
        driver: DriverType,
    ) -> Result<PendingQuery, String> {
        let sql = origin.sql.as_str();
        if discover_sql_parameters_for_driver(sql, driver_name).is_empty() {
            return Ok(PendingQuery {
                sql: sql.to_owned(),
                origin,
                params: Vec::new(),
                schema: None,
            });
        }
        if split_statements_for_driver(sql, driver).len() != 1 {
            return Err("Parameterized scripts are not supported yet. Run one SQL statement at a time.".to_owned());
        }

        let prepared = prepare_bound_sql(sql, &self.values, placeholder_style_for_driver(driver_name))
            .map_err(|name| format!("Enter a value for {name} before running the query."))?;
        Ok(pending_query(prepared, origin))
    }
}

fn pending_query(
    prepared: db_pro_core::domain::query::sql_parameters::PreparedSql,
    origin: QueryOrigin,
) -> PendingQuery {
    PendingQuery {
        sql: prepared.sql,
        origin,
        params: prepared.values.into_iter().map(QueryParam::Text).collect(),
        schema: None,
    }
}
