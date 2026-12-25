use super::*;

const PG: DriverType = DriverType::Postgres;

fn applied(affected: u64) -> StepOutcome {
    StepOutcome::Applied {
        affected: Some(affected),
    }
}

fn duplicate_key() -> StepOutcome {
    StepOutcome::Failed {
        reference: "23505".to_owned(),
    }
}

fn run(ledger: &mut TransactionLedger, open: bool, statements: &[(&str, StepOutcome)]) -> bool {
    statements.iter().fold(open, |open, (sql, outcome)| {
        ledger.record(sql, outcome.clone(), open, PG)
    })
}

#[test]
fn a_rollback_discards_successful_writes_but_not_reads_or_failures() {
    let mut ledger = TransactionLedger::default();
    let open = run(
        &mut ledger,
        false,
        &[
            ("BEGIN", applied(0)),
            ("UPDATE orders SET status = 'done' WHERE id = 1", applied(1)),
            ("SELECT * FROM orders", applied(1)),
            ("INSERT INTO orders (id) VALUES (1)", duplicate_key()),
        ],
    );
    assert!(open);
    assert_eq!(ledger.steps().len(), 4);
    let discarded = ledger.discarded_by_rollback(None);
    assert_eq!(discarded.iter().map(|step| step.number).collect::<Vec<_>>(), [2]);
    assert_eq!(ledger.uncommitted_writes(), 1);
}

#[test]
fn autocommit_statements_leave_no_trace() {
    let mut ledger = TransactionLedger::default();
    assert!(!run(
        &mut ledger,
        false,
        &[("DELETE FROM orders WHERE id = 1", applied(1))]
    ));
    assert!(ledger.steps().is_empty());
}

#[test]
fn returning_to_a_savepoint_keeps_the_earlier_work_and_recovers() {
    let mut ledger = TransactionLedger::default();
    run(
        &mut ledger,
        false,
        &[
            ("BEGIN", applied(0)),
            ("UPDATE orders SET total = 1 WHERE id = 1", applied(1)),
            ("SAVEPOINT items", applied(0)),
            ("UPDATE items SET qty = 2 WHERE id = 5", applied(1)),
            ("INSERT INTO items (id) VALUES (5)", duplicate_key()),
        ],
    );
    ledger.mark_failed(true);
    assert_eq!(ledger.savepoints().collect::<Vec<_>>(), ["items"]);
    assert_eq!(ledger.discarded_by_rollback(Some("items")).len(), 1);
    assert_eq!(ledger.discarded_by_rollback(None).len(), 2);

    assert!(ledger.record("ROLLBACK TO SAVEPOINT items", applied(0), true, PG));
    assert!(!ledger.has_failed());
    assert_eq!(ledger.steps().len(), 3);
    assert_eq!(ledger.savepoints().count(), 1, "the savepoint itself survives");
}

#[test]
fn a_released_savepoint_cannot_be_returned_to() {
    let mut ledger = TransactionLedger::default();
    run(
        &mut ledger,
        false,
        &[
            ("BEGIN", applied(0)),
            ("SAVEPOINT a", applied(0)),
            ("SAVEPOINT b", applied(0)),
            ("RELEASE SAVEPOINT a", applied(0)),
        ],
    );
    assert_eq!(ledger.savepoints().count(), 0);
}

#[test]
fn a_failed_commit_keeps_the_ledger_and_a_successful_one_empties_it() {
    let mut ledger = TransactionLedger::default();
    run(
        &mut ledger,
        false,
        &[("BEGIN", applied(0)), ("DELETE FROM a WHERE id = 1", applied(1))],
    );
    assert!(ledger.record("COMMIT", duplicate_key(), true, PG));
    assert_eq!(ledger.steps().len(), 3);
    assert_eq!(ledger.uncommitted_writes(), 1);
    assert!(!ledger.record("COMMIT", applied(0), true, PG));
    assert!(ledger.steps().is_empty());
}
