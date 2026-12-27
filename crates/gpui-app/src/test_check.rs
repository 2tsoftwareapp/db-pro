//! Reusable, locally-saved parameterized assertion checks ("Test Check", Stitch screens 50-55):
//! define a named `$1`/`$2`-parameterized SQL statement and a single-row, single-column pass/fail
//! assertion once, then run it against this connection with fresh runtime inputs each time.
//!
//! Scope cuts from the Stitch design, documented here rather than scattered across the code:
//! - The check always runs against the workspace's own open connection — there is no separate
//!   "target environment" picker or a distinct database role/session mode. Re-open the check
//!   from a different connection's own workspace to run it there instead.
//! - A run's statement timeout comes from the connection's own query execution, not a
//!   check-specific override; "Not Evaluated" still covers a SQL error, a cancelled statement,
//!   a non-1-row result, a NULL value, or a declared-type mismatch, matching the Stitch
//!   "Not Evaluated (Never Pass)" contract.
//! - Saved checks are loaded from `test-checks.json` once per workspace; a save in one open
//!   workspace is not live-synced to another already-open workspace (reopen to pick it up).

use std::collections::HashMap;

use chrono::Utc;
use db_pro_core::domain::history::QuerySource;
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{AppContext as _, Context, Entity, Window};
use uuid::Uuid;

mod evaluate;
mod evidence;
mod model;
mod storage;
mod view;

use evaluate::CheckRunOutcome;
use evidence::EvidenceSections;
use model::{CheckParameter, ParamType, PassCondition, TestCheck};
use storage::TestCheckStore;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    List,
    Edit,
    Preflight,
    Outcome,
    Evidence,
}

pub(crate) fn connection_label(connection: &UiConnectionSummary) -> String {
    format!("{} ({})", connection.name, connection.driver)
}

struct CheckDraft {
    /// `None` for a new, unsaved check.
    id: Option<String>,
    created_at: String,
    name: Entity<InputState>,
    sql: Entity<TextareaState>,
    parameters: Vec<CheckParameter>,
    parameter_inputs: HashMap<String, Entity<InputState>>,
    assertion_column: Entity<InputState>,
    assertion_expected: Entity<InputState>,
    assertion_type: ParamType,
    assertion_condition: PassCondition,
    error: Option<String>,
    /// The SQL text last reconciled by [`Self::sync_parameters`]; lets the render loop skip
    /// rescanning when the editor text has not changed since the last redraw.
    last_synced_sql: Option<String>,
}

impl CheckDraft {
    fn new(check: Option<&TestCheck>, window: &mut Window, cx: &mut gpui_kit::App) -> Self {
        let name = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Check name");
            if let Some(check) = check {
                state.set_value(&check.name, window, cx);
            }
            state
        });
        let sql = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(8)
                .default_value(check.map(|check| check.sql.as_str()).unwrap_or_default())
        });
        let assertion_column = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Expected column name");
            if let Some(check) = check {
                state.set_value(&check.assertion.expected_column, window, cx);
            }
            state
        });
        let assertion_expected = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Expected value");
            if let Some(check) = check {
                state.set_value(&check.assertion.expected_value, window, cx);
            }
            state
        });
        let parameters = check.map(|check| check.parameters.clone()).unwrap_or_default();
        let parameter_inputs = parameters
            .iter()
            .map(|parameter| {
                let name = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("Parameter name")
                        .default_value(parameter.name.clone())
                });
                (parameter.token.clone(), name)
            })
            .collect();
        Self {
            id: check.map(|check| check.id.clone()),
            created_at: check.map_or_else(|| Utc::now().to_rfc3339(), |check| check.created_at.clone()),
            name,
            sql,
            parameters,
            parameter_inputs,
            assertion_column,
            assertion_expected,
            assertion_type: check.map_or(ParamType::Int64, |check| check.assertion.required_type),
            assertion_condition: check.map_or(PassCondition::Equals, |check| check.assertion.condition),
            error: None,
            last_synced_sql: None,
        }
    }

    /// Rescans the live SQL text for `$1`, `$2`, … and reconciles `parameters` /
    /// `parameter_inputs`, keeping an existing token's typed name entity and declared type.
    fn sync_parameters(&mut self, window: &mut Window, cx: &mut gpui_kit::App) {
        let sql = self.sql.read(cx).value().to_string();
        if self.last_synced_sql.as_deref() == Some(sql.as_str()) {
            return;
        }
        self.last_synced_sql = Some(sql.clone());
        let mut probe = TestCheck::new(String::new(), String::new());
        probe.sql = sql;
        probe.parameters = std::mem::take(&mut self.parameters);
        probe.sync_parameters();
        self.parameters = probe.parameters;
        self.parameter_inputs
            .retain(|token, _| self.parameters.iter().any(|parameter| &parameter.token == token));
        for parameter in &self.parameters {
            self.parameter_inputs.entry(parameter.token.clone()).or_insert_with(|| {
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("Parameter name")
                        .default_value(parameter.name.clone())
                })
            });
        }
    }

    fn to_check(&self, cx: &gpui_kit::App) -> Result<TestCheck, String> {
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return Err("Enter a check name.".to_owned());
        }
        let sql = self.sql.read(cx).value().trim().to_owned();
        if sql.is_empty() {
            return Err("Enter the SQL to run.".to_owned());
        }
        let expected_column = self.assertion_column.read(cx).value().trim().to_owned();
        if expected_column.is_empty() {
            return Err("Enter the expected column name.".to_owned());
        }
        let expected_value = self.assertion_expected.read(cx).value().trim().to_owned();
        if expected_value.is_empty() {
            return Err("Enter the expected value.".to_owned());
        }
        self.assertion_type
            .parse(&expected_value)
            .map_err(|error| format!("Expected value: {error}"))?;
        if matches!(
            self.assertion_condition,
            PassCondition::GreaterThan | PassCondition::LessThan
        ) && matches!(self.assertion_type, ParamType::Bool)
        {
            return Err("\"greater than\" / \"less than\" cannot be used with a bool column.".to_owned());
        }
        let mut parameters = Vec::with_capacity(self.parameters.len());
        for parameter in &self.parameters {
            let name = self
                .parameter_inputs
                .get(&parameter.token)
                .map(|input| input.read(cx).value().trim().to_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| parameter.token.trim_start_matches('$').to_owned());
            parameters.push(CheckParameter {
                token: parameter.token.clone(),
                name,
                param_type: parameter.param_type,
            });
        }
        let now = Utc::now().to_rfc3339();
        Ok(TestCheck {
            id: self.id.clone().unwrap_or_else(|| Uuid::new_v4().to_string()),
            name,
            sql,
            parameters,
            assertion: model::Assertion {
                expected_column,
                required_type: self.assertion_type,
                condition: self.assertion_condition,
                expected_value,
            },
            created_at: self.created_at.clone(),
            updated_at: now,
        })
    }
}

pub(crate) struct PreflightState {
    check_id: String,
    pub(crate) inputs: HashMap<String, Entity<InputState>>,
    pub(crate) error: Option<String>,
}

pub(crate) struct TestCheckPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    loaded: bool,
    store: TestCheckStore,
    store_path: Option<std::path::PathBuf>,
    store_error: Option<String>,
    screen: Screen,
    selected_id: Option<String>,
    draft: Option<CheckDraft>,
    preflight: Option<PreflightState>,
    run_request: Option<RequestId>,
    outcome: Option<(CheckRunOutcome, String, String)>,
    evidence_sections: EvidenceSections,
    evidence_notice: Option<String>,
    evidence_error: Option<String>,
    evidence_saving: bool,
}

impl TestCheckPanel {
    pub(crate) fn is_busy(&self) -> bool {
        self.run_request.is_some()
    }

    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            loaded: false,
            store: TestCheckStore::new(),
            store_path: None,
            store_error: None,
            screen: Screen::List,
            selected_id: None,
            draft: None,
            preflight: None,
            run_request: None,
            outcome: None,
            evidence_sections: EvidenceSections::default(),
            evidence_notice: None,
            evidence_error: None,
            evidence_saving: false,
        }
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let data_dir = db_pro_runtime::resolve_data_dir();
        match storage::load(&data_dir) {
            Ok((store, path)) => {
                self.store = store;
                self.store_path = Some(path);
            }
            Err(error) => {
                // Keep a path even on load failure (e.g. corrupt JSON) so a subsequent save
                // can still persist instead of silently doing nothing for the rest of the
                // session. Back up the corrupt file first so a later save doesn't overwrite
                // the only copy of whatever the user had hand-edited.
                let path = storage::checks_file_path(&data_dir);
                storage::backup_corrupt(&path);
                self.store_path = Some(path);
                self.store_error = Some(error);
            }
        }
        cx.notify();
    }

    fn save_store(&mut self) {
        let Some(path) = &self.store_path else { return };
        if let Err(error) = storage::save(path, &self.store) {
            self.store_error = Some(error);
        } else {
            self.store_error = None;
        }
    }

    fn selected_check(&self) -> Option<&TestCheck> {
        let id = self.selected_id.as_ref()?;
        self.store.checks.iter().find(|check| &check.id == id)
    }

    fn open_new_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = Some(CheckDraft::new(None, window, cx));
        self.screen = Screen::Edit;
        cx.notify();
    }

    fn open_edit_check(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(check) = self.store.checks.iter().find(|check| check.id == id) else {
            return;
        };
        self.draft = Some(CheckDraft::new(Some(check), window, cx));
        self.screen = Screen::Edit;
        cx.notify();
    }

    fn save_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.draft else { return };
        draft.sync_parameters(window, cx);
        match draft.to_check(cx) {
            Ok(check) => {
                if let Some(existing) = self.store.checks.iter_mut().find(|existing| existing.id == check.id) {
                    *existing = check;
                } else {
                    self.store.checks.push(check);
                }
                self.save_store();
                self.draft = None;
                self.screen = Screen::List;
            }
            Err(error) => {
                if let Some(draft) = &mut self.draft {
                    draft.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    fn cancel_draft(&mut self, cx: &mut Context<Self>) {
        self.draft = None;
        self.screen = Screen::List;
        cx.notify();
    }

    fn delete_check(&mut self, id: String, cx: &mut Context<Self>) {
        self.store.checks.retain(|check| check.id != id);
        self.save_store();
        cx.notify();
    }

    fn open_preflight(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(check) = self.store.checks.iter().find(|check| check.id == id).cloned() else {
            return;
        };
        let inputs = check
            .parameters
            .iter()
            .map(|parameter| {
                let placeholder = format!("{} ({})", parameter.name, parameter.param_type.label());
                (
                    parameter.token.clone(),
                    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder)),
                )
            })
            .collect();
        self.selected_id = Some(id.clone());
        self.preflight = Some(PreflightState {
            check_id: id,
            inputs,
            error: None,
        });
        self.outcome = None;
        self.screen = Screen::Preflight;
        cx.notify();
    }

    fn run_once(&mut self, cx: &mut Context<Self>) {
        if self.run_request.is_some() {
            return;
        }
        let Some(preflight) = &mut self.preflight else { return };
        let Some(check) = self.store.checks.iter().find(|check| check.id == preflight.check_id) else {
            return;
        };
        let mut params = Vec::with_capacity(check.parameters.len());
        for parameter in &check.parameters {
            let raw = preflight
                .inputs
                .get(&parameter.token)
                .map(|input| input.read(cx).value().to_string())
                .unwrap_or_default();
            match parameter.param_type.parse(&raw) {
                Ok(value) => params.push(value),
                Err(error) => {
                    preflight.error = Some(format!("{} ({}): {error}", parameter.name, parameter.token));
                    cx.notify();
                    return;
                }
            }
        }
        preflight.error = None;
        let request_id = self.bridge.next_request_id();
        let sql = check.sql.clone();
        match self.bridge.send(UiCommand::RunQuery {
            request_id,
            connection_id: self.connection.id.clone(),
            sql,
            params,
            max_rows: Some(2),
            schema: None,
            session_id: None,
            source: QuerySource::DataTools,
        }) {
            Ok(()) => self.run_request = Some(request_id),
            Err(_) => {
                if let Some(preflight) = &mut self.preflight {
                    preflight.error = Some(CHANNEL_CLOSED.to_owned());
                }
            }
        }
        cx.notify();
    }

    fn back_to_preflight(&mut self, cx: &mut Context<Self>) {
        self.outcome = None;
        self.screen = Screen::Preflight;
        cx.notify();
    }

    fn open_evidence(&mut self, cx: &mut Context<Self>) {
        self.evidence_notice = None;
        self.evidence_error = None;
        self.screen = Screen::Evidence;
        cx.notify();
    }

    fn evidence_json(&self) -> Option<String> {
        let (outcome, target_label, executed_at) = self.outcome.as_ref()?;
        let check = self.selected_check()?;
        let value = evidence::build(check, outcome, target_label, executed_at, self.evidence_sections);
        serde_json::to_string_pretty(&value).ok()
    }

    fn save_evidence(&mut self, cx: &mut Context<Self>) {
        let Some(json) = self.evidence_json() else { return };
        if self.evidence_saving {
            return;
        }
        self.evidence_saving = true;
        self.evidence_notice = None;
        self.evidence_error = None;
        let file_name = self
            .selected_check()
            .map(|check| slugify(&check.name))
            .map(|slug| format!("check-evidence-{slug}-{}.json", Utc::now().format("%Y%m%d-%H%M%S")))
            .unwrap_or_else(|| "check-evidence.json".to_owned());
        cx.spawn(async move |this, cx| {
            let outcome = pick_and_write_evidence(json, file_name, cx).await;
            let _ = this.update(cx, move |this, cx| {
                this.evidence_saving = false;
                match outcome {
                    Ok(Some(path)) => this.evidence_notice = Some(format!("Evidence saved to {}.", path.display())),
                    Ok(None) => this.evidence_notice = Some("Save cancelled — no file chosen.".to_owned()),
                    Err(error) => this.evidence_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A failed, cancelled, or detailed-failed run carries no server-measured duration (unlike a
    /// completed one, which reports `result.duration_ms`), so its outcome shows an elapsed time
    /// of 0 — documented in the module's scope-cut notes above.
    fn not_evaluated_outcome(&mut self, reason: impl Into<String>) {
        self.outcome = Some((
            evaluate::not_evaluated(reason, 0),
            connection_label(&self.connection),
            Utc::now().to_rfc3339(),
        ));
        self.screen = Screen::Outcome;
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::QueryCompleted { request_id, result, .. } if self.run_request == Some(*request_id) => {
                self.run_request = None;
                if let Some(check) = self.selected_check() {
                    let outcome = evaluate::evaluate(&check.assertion, result, result.duration_ms);
                    self.outcome = Some((outcome, connection_label(&self.connection), Utc::now().to_rfc3339()));
                }
                self.screen = Screen::Outcome;
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.run_request == Some(*request_id) => {
                self.run_request = None;
                self.not_evaluated_outcome(message.clone());
                true
            }
            UiEvent::QueryFailedDetailed {
                request_id, message, ..
            } if self.run_request == Some(*request_id) => {
                self.run_request = None;
                self.not_evaluated_outcome(message.clone());
                true
            }
            UiEvent::QueryCancelled { request_id } if self.run_request == Some(*request_id) => {
                self.run_request = None;
                self.not_evaluated_outcome("The run was cancelled");
                true
            }
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }
}

fn slugify(name: &str) -> String {
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_owned();
    if slug.is_empty() {
        "check".to_owned()
    } else {
        slug
    }
}

async fn pick_and_write_evidence(
    json: String,
    file_name: String,
    cx: &gpui_kit::AsyncApp,
) -> Result<Option<std::path::PathBuf>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Save test check evidence")
        .add_filter("json", &["json"])
        .set_file_name(&file_name)
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    let write_path = path.clone();
    cx.background_executor()
        .spawn(async move {
            crate::server_admin::audit_export::write_file_atomically(&write_path, json.as_bytes())
                .map(|()| path)
                .map_err(|error| format!("Evidence write failed for {}: {error}", write_path.display()))
        })
        .await
        .map(Some)
}
