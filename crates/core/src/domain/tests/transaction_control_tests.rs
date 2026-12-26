//! Tests for `../transaction_control.rs` (moved out of the source file).
use super::{
    manages_transaction_only, recovers_failed_transaction, savepoint_control, transaction_control, SavepointControl,
    TransactionControl,
};

#[test]
fn simple_controls_and_begin_modes_are_recognized() {
    assert_eq!(transaction_control("BEGIN"), Some(TransactionControl::Begin));
    assert_eq!(transaction_control("  begin ; "), Some(TransactionControl::Begin));
    assert_eq!(
        transaction_control("START TRANSACTION"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("BEGIN ISOLATION LEVEL SERIALIZABLE"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(transaction_control("COMMIT WORK"), Some(TransactionControl::Commit));
    assert_eq!(transaction_control("ROLLBACK"), Some(TransactionControl::Rollback));
}

#[test]
fn savepoints_and_chained_commit_are_not_session_edges() {
    assert_eq!(transaction_control("ROLLBACK TO SAVEPOINT s"), None);
    assert_eq!(transaction_control("COMMIT AND CHAIN"), None);
    assert_eq!(transaction_control("SELECT 1"), None);
}

#[test]
fn start_transaction_modes_are_recognized() {
    assert_eq!(
        transaction_control("START TRANSACTION READ ONLY"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("START TRANSACTION READ ONLY;"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("START TRANSACTION READ WRITE"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("START TRANSACTION READ WRITE;"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("START TRANSACTION ISOLATION LEVEL SERIALIZABLE"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("START TRANSACTION ISOLATION LEVEL SERIALIZABLE;"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("start transaction isolation level repeatable read, read only"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("START TRANSACTION ISOLATION LEVEL SERIALIZABLE, READ ONLY, DEFERRABLE;"),
        Some(TransactionControl::Begin)
    );
}

#[test]
fn begin_commit_and_rollback_variants_preserve_classification() {
    assert_eq!(transaction_control("BEGIN WORK"), Some(TransactionControl::Begin));
    assert_eq!(
        transaction_control("BEGIN TRANSACTION"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(transaction_control("BEGIN READ ONLY"), Some(TransactionControl::Begin));
    assert_eq!(transaction_control("BEGIN READ WRITE"), Some(TransactionControl::Begin));
    assert_eq!(
        transaction_control("begin read write;"),
        Some(TransactionControl::Begin)
    );
    assert_eq!(
        transaction_control("start transaction;"),
        Some(TransactionControl::Begin)
    );

    assert_eq!(transaction_control("COMMIT"), Some(TransactionControl::Commit));
    assert_eq!(transaction_control("COMMIT WORK"), Some(TransactionControl::Commit));
    assert_eq!(
        transaction_control("COMMIT TRANSACTION"),
        Some(TransactionControl::Commit)
    );
    assert_eq!(transaction_control("END"), Some(TransactionControl::Commit));
    assert_eq!(transaction_control("END WORK"), Some(TransactionControl::Commit));
    assert_eq!(transaction_control("END TRANSACTION"), Some(TransactionControl::Commit));
    assert_eq!(transaction_control("commit;"), Some(TransactionControl::Commit));
    assert_eq!(transaction_control("commit work;"), Some(TransactionControl::Commit));
    assert_eq!(
        transaction_control("commit transaction;"),
        Some(TransactionControl::Commit)
    );
    assert_eq!(transaction_control("end;"), Some(TransactionControl::Commit));
    assert_eq!(transaction_control("end work;"), Some(TransactionControl::Commit));
    assert_eq!(
        transaction_control("end transaction;"),
        Some(TransactionControl::Commit)
    );

    assert_eq!(transaction_control("ROLLBACK"), Some(TransactionControl::Rollback));
    assert_eq!(transaction_control("ROLLBACK WORK"), Some(TransactionControl::Rollback));
    assert_eq!(
        transaction_control("ROLLBACK TRANSACTION"),
        Some(TransactionControl::Rollback)
    );
    assert_eq!(transaction_control("ABORT"), Some(TransactionControl::Rollback));
    assert_eq!(transaction_control("ABORT WORK"), Some(TransactionControl::Rollback));
    assert_eq!(transaction_control("rollback;"), Some(TransactionControl::Rollback));
    assert_eq!(
        transaction_control("rollback work;"),
        Some(TransactionControl::Rollback)
    );
    assert_eq!(
        transaction_control("rollback transaction;"),
        Some(TransactionControl::Rollback)
    );
    assert_eq!(transaction_control("abort;"), Some(TransactionControl::Rollback));
    assert_eq!(transaction_control("abort work;"), Some(TransactionControl::Rollback));
}

#[test]
fn savepoint_statements_name_the_savepoint_as_typed() {
    let create = |name: &str| Some(SavepointControl::Create(name.to_owned()));
    let release = |name: &str| Some(SavepointControl::Release(name.to_owned()));
    let back_to = |name: &str| Some(SavepointControl::RollbackTo(name.to_owned()));
    assert_eq!(savepoint_control("SAVEPOINT Before_Items;"), create("Before_Items"));
    assert_eq!(savepoint_control("save transaction sp1"), create("sp1"));
    assert_eq!(savepoint_control("RELEASE SAVEPOINT sp1"), release("sp1"));
    assert_eq!(savepoint_control("release sp1"), release("sp1"));
    assert_eq!(savepoint_control("ROLLBACK TO SAVEPOINT sp1;"), back_to("sp1"));
    assert_eq!(savepoint_control("rollback work to sp1"), back_to("sp1"));
    assert_eq!(savepoint_control("ROLLBACK TRANSACTION sp1"), back_to("sp1"));
}

#[test]
fn other_transaction_statements_are_not_savepoints() {
    for sql in [
        "ROLLBACK",
        "ROLLBACK TRANSACTION",
        "ROLLBACK AND CHAIN",
        "COMMIT",
        "SELECT 1",
        "",
    ] {
        assert_eq!(savepoint_control(sql), None, "{sql}");
    }
}

#[test]
fn only_rollbacks_recover_a_failed_transaction() {
    for sql in ["ROLLBACK", "rollback to savepoint sp1", "ABORT;"] {
        assert!(recovers_failed_transaction(sql), "{sql}");
        assert!(manages_transaction_only(sql), "{sql}");
    }
    for sql in ["COMMIT", "SELECT 1", "SAVEPOINT sp1", "UPDATE rollback SET a = 1"] {
        assert!(!recovers_failed_transaction(sql), "{sql}");
    }
    assert!(manages_transaction_only("SAVEPOINT sp1"));
    assert!(!manages_transaction_only("SELECT 1"));
}
