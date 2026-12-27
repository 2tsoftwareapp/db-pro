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

/// How the text typed for a parameter is bound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ValueKind {
    #[default]
    Text,
    Number,
    Date,
    Null,
}

impl ValueKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Number => "Number",
            Self::Date => "Date",
            Self::Null => "NULL",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Text => Self::Number,
            Self::Number => Self::Date,
            Self::Date => Self::Null,
            Self::Null => Self::Text,
        }
    }

    fn bind(self, name: &str, value: String) -> Result<QueryParam, String> {
        match self {
            Self::Text => Ok(QueryParam::Text(value)),
            Self::Null => Ok(QueryParam::Null),
            Self::Number => bind_number(name, value.trim()),
            Self::Date => chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
                .map(|_| QueryParam::DateTime(value.trim().to_owned()))
                .map_err(|_| format!("{name} needs a date as YYYY-MM-DD.")),
        }
    }
}

/// Anything that is not an `i64` stays in its written form, so that no digit is lost to `f64`.
fn bind_number(name: &str, value: &str) -> Result<QueryParam, String> {
    if let Ok(integer) = value.parse::<i64>() {
        return Ok(QueryParam::Int64(integer));
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let decimal = [whole, fraction]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    if decimal {
        Ok(QueryParam::Decimal(value.to_owned()))
    } else {
        Err(format!("{name} needs a number."))
    }
}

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
            let state = cx.new(|cx| InputState::new(window, cx).placeholder("Value"));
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

        // NULL needs no typed value.
        let mut values = self.values.clone();
        for (name, kind) in &self.kinds {
            if *kind == ValueKind::Null {
                values.entry(name.clone()).or_default();
            }
        }
        let prepared = prepare_bound_sql(sql, &values, placeholder_style_for_driver(driver_name))
            .map_err(|name| format!("Enter a value for {name} before running the query."))?;
        let params = prepared
            .names
            .iter()
            .zip(prepared.values)
            .map(|(name, value)| self.kind(name).bind(name, value))
            .collect::<Result<_, _>>()?;
        Ok(PendingQuery {
            sql: prepared.sql,
            origin,
            params,
            schema: None,
        })
    }
}

#[cfg(test)]
#[path = "tests/parameters_tests.rs"]
mod tests;
