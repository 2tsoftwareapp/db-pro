use super::*;
use crate::test_check::evaluate::{not_evaluated, CheckOutcomeKind, CheckRunOutcome};
use crate::test_check::model::{Assertion, CheckParameter, ParamType, PassCondition, TestCheck};

fn check() -> TestCheck {
    TestCheck {
        id: "1".to_owned(),
        name: "orders_null_status_check".to_owned(),
        sql: "SELECT COUNT(*) AS invalid_count FROM orders WHERE batch_date = $1".to_owned(),
        parameters: vec![CheckParameter {
            token: "$1".to_owned(),
            name: "batch_date".to_owned(),
            param_type: ParamType::DateTime,
        }],
        assertion: Assertion {
            expected_column: "invalid_count".to_owned(),
            required_type: ParamType::Int64,
            condition: PassCondition::Equals,
            expected_value: "0".to_owned(),
        },
        created_at: "2026-12-21T00:00:00Z".to_owned(),
        updated_at: "2026-12-21T00:00:00Z".to_owned(),
    }
}

fn pass_outcome() -> CheckRunOutcome {
    CheckRunOutcome {
        kind: CheckOutcomeKind::Pass,
        reason: "invalid_count = 0 — equals 0 (satisfied)".to_owned(),
        observed_text: Some("0".to_owned()),
        elapsed_ms: 38,
    }
}

#[test]
fn full_evidence_never_includes_credentials_or_bind_values() {
    let value = build(
        &check(),
        &pass_outcome(),
        "qa-staging",
        "2026-12-21T21:07:03Z",
        EvidenceSections::default(),
    );
    let text = value.to_string();
    assert!(!text.contains("password"));
    assert!(text.contains("$1"));
    // A parameter entry carries only its declared token/name/type — `build` is never even
    // given a runtime bind value to leak.
    let parameter = value["parameters"][0].as_object().expect("parameter object");
    assert_eq!(parameter.len(), 3);
    assert_eq!(parameter["name"], "batch_date");
}

#[test]
fn excluded_section_is_left_out_of_the_json() {
    let sections = EvidenceSections {
        sql: false,
        ..EvidenceSections::default()
    };
    let value = build(
        &check(),
        &pass_outcome(),
        "qa-staging",
        "2026-12-21T21:07:03Z",
        sections,
    );
    assert!(value.get("sql").is_none());
    assert!(value.get("outcome").is_some());
}

#[test]
fn not_evaluated_outcome_still_reports_reason_without_an_observed_value() {
    let outcome = not_evaluated("statement timed out", 5_000);
    let value = build(
        &check(),
        &outcome,
        "qa-staging",
        "2026-12-21T21:05:48Z",
        EvidenceSections::default(),
    );
    assert_eq!(value["outcome"], "not_evaluated");
    assert!(value["observed_value"].is_null());
}
