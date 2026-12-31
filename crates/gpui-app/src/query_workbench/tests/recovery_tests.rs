use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::error::{CONNECTION_LOST_CODE, CONNECTION_LOST_IN_FLIGHT_CODE};
use db_pro_protocol::{UiSchemaColumn, UiSchemaSummary, UiTableSummary};

use super::*;

#[test]
fn failed_transaction_banner_owns_rollback_unless_the_session_is_lost() {
    assert!(shows_failed_transaction_banner(true, false));
    assert!(!shows_failed_transaction_banner(true, true));
    assert!(!shows_failed_transaction_banner(false, false));
}

fn lost(kind: LostKind, verified: bool, reconnected: bool) -> LostSession {
    LostSession {
        kind,
        message: "boom".to_owned(),
        reconnect_request: None,
        reconnect_error: None,
        verify: None,
        verified,
        reconnected,
    }
}

#[test]
fn the_label_names_disconnected_then_new_session_then_nothing_once_verified() {
    assert_eq!(lost_session_label(None), None);
    assert_eq!(
        lost_session_label(Some(&lost(LostKind::Dropped, false, false))),
        Some("Disconnected")
    );
    assert_eq!(
        lost_session_label(Some(&lost(LostKind::Dropped, false, true))),
        Some("New session")
    );
    assert_eq!(lost_session_label(Some(&lost(LostKind::InFlight, true, true))), None);
}

#[test]
fn provider_codes_classify_as_dropped_or_in_flight() {
    assert_eq!(classify_lost_kind(CONNECTION_LOST_CODE), Some(LostKind::Dropped));
    assert_eq!(
        classify_lost_kind(CONNECTION_LOST_IN_FLIGHT_CODE),
        Some(LostKind::InFlight)
    );
    assert_eq!(
        classify_lost_kind("TRANSACTION_FINAL_OUTCOME_UNKNOWN"),
        Some(LostKind::InFlight)
    );
    assert_eq!(classify_lost_kind("SYNTAX_ERROR"), None);
}

fn orders_summary() -> UiSchemaSummary {
    UiSchemaSummary {
        table_details: vec![UiTableSummary {
            schema: "public".to_owned(),
            name: "orders".to_owned(),
            row_count: None,
            columns: vec![
                UiSchemaColumn {
                    name: "id".to_owned(),
                    data_type: "int4".to_owned(),
                    nullable: false,
                    is_primary_key: true,
                },
                UiSchemaColumn {
                    name: "status".to_owned(),
                    data_type: "text".to_owned(),
                    nullable: true,
                    is_primary_key: false,
                },
            ],
            foreign_keys: Vec::new(),
        }],
        ..Default::default()
    }
}

#[test]
fn an_update_by_primary_key_resolves_to_its_row() {
    let summary = orders_summary();
    let target = verify_target_for(
        "UPDATE public.orders SET status = 'done' WHERE id = 10482",
        DriverType::Postgres,
        &summary,
    )
    .expect("update by primary key resolves");
    assert_eq!(target.schema, "public");
    assert_eq!(target.table, "orders");
    assert_eq!(target.row_key, vec![("id".to_owned(), "10482".to_owned())]);
}

#[test]
fn a_write_with_no_literal_key_or_an_unknown_table_cannot_be_verified() {
    let summary = orders_summary();
    assert!(verify_target_for(
        "UPDATE public.orders SET status = 'done' WHERE id = next_id()",
        DriverType::Postgres,
        &summary,
    )
    .is_none());
    assert!(verify_target_for(
        "UPDATE public.unknown_table SET a = 1 WHERE id = 1",
        DriverType::Postgres,
        &summary,
    )
    .is_none());
}

#[test]
fn an_upsert_that_may_keep_the_existing_row_is_never_offered_for_verification() {
    let summary = orders_summary();
    assert!(verify_target_for(
        "INSERT INTO public.orders (id, status) VALUES (1, 'a') ON CONFLICT (id) DO UPDATE SET status = 'a'",
        DriverType::Postgres,
        &summary,
    )
    .is_none());
}
