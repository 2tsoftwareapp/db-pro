//! Builds the local-only JSON evidence for a check run: observed outcome, assertion contract,
//! execution context, and declared parameter names/types. Never includes credentials, a
//! connection DSN, or any runtime bind value — only `$1`/`$2` placeholder tokens, names, and
//! declared types are written, matching what the check definition itself saves to disk.

use serde_json::{json, Value};

use super::evaluate::{CheckOutcomeKind, CheckRunOutcome};
use super::model::TestCheck;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EvidenceSections {
    pub(crate) outcome: bool,
    pub(crate) assertion_contract: bool,
    pub(crate) execution_context: bool,
    pub(crate) parameter_types: bool,
    pub(crate) sql: bool,
}

impl Default for EvidenceSections {
    fn default() -> Self {
        Self {
            outcome: true,
            assertion_contract: true,
            execution_context: true,
            parameter_types: true,
            sql: true,
        }
    }
}

fn outcome_label(kind: CheckOutcomeKind) -> &'static str {
    match kind {
        CheckOutcomeKind::Pass => "pass",
        CheckOutcomeKind::Fail => "fail",
        CheckOutcomeKind::NotEvaluated => "not_evaluated",
    }
}

pub(crate) fn build(
    check: &TestCheck,
    run: &CheckRunOutcome,
    target_label: &str,
    executed_at: &str,
    sections: EvidenceSections,
) -> Value {
    let mut body = serde_json::Map::new();
    body.insert("check".to_owned(), json!(check.name));
    if sections.outcome {
        body.insert("outcome".to_owned(), json!(outcome_label(run.kind)));
        body.insert("observed_value".to_owned(), json!(run.observed_text));
        body.insert("reason".to_owned(), json!(run.reason));
    }
    if sections.assertion_contract {
        body.insert(
            "assertion".to_owned(),
            json!({
                "expected_column": check.assertion.expected_column,
                "required_type": check.assertion.required_type.label(),
                "condition": check.assertion.condition.label(),
                "expected_value": check.assertion.expected_value,
            }),
        );
    }
    if sections.execution_context {
        body.insert(
            "execution_context".to_owned(),
            json!({
                "target": target_label,
                "executed_at": executed_at,
                "elapsed_ms": run.elapsed_ms,
            }),
        );
    }
    if sections.parameter_types {
        body.insert(
            "parameters".to_owned(),
            json!(check
                .parameters
                .iter()
                .map(|parameter| json!({
                    "token": parameter.token,
                    "name": parameter.name,
                    "type": parameter.param_type.label(),
                }))
                .collect::<Vec<_>>()),
        );
    }
    if sections.sql {
        body.insert("sql".to_owned(), json!(check.sql));
    }
    body.insert(
        "excluded".to_owned(),
        json!(["credentials", "connection_dsn", "runtime_bind_values"]),
    );
    Value::Object(body)
}

#[cfg(test)]
#[path = "tests/evidence_tests.rs"]
mod tests;
