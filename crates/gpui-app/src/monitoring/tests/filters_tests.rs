use std::collections::HashSet;

use db_pro_core::domain::monitoring::{MonitorLock, MonitorSession, MonitoringSnapshot};

use super::*;

fn session(backend_id: i64, state: &str, idle_in_transaction: bool) -> MonitorSession {
    MonitorSession {
        backend_id,
        database: Some("app".to_owned()),
        username: Some("app_user".to_owned()),
        application_name: Some("app".to_owned()),
        client_addr: Some("10.0.0.1".to_owned()),
        state: Some(state.to_owned()),
        wait_event_type: None,
        wait_event: None,
        query_text: Some("SELECT 1".to_owned()),
        query_duration_ms: Some(10),
        backend_start: Some("2026-01-01T00:00:00Z".to_owned()),
        xact_start: None,
        query_start: None,
        xact_age_ms: None,
        backend_age_ms: None,
        idle_in_transaction,
        is_current: false,
    }
}

fn lock(locked_pid: i64, blocker_pid: Option<i64>, granted: bool) -> MonitorLock {
    MonitorLock {
        locked_pid,
        blocker_pid,
        relation: Some("public.orders".to_owned()),
        lock_type: Some("relation".to_owned()),
        mode: Some("AccessExclusiveLock".to_owned()),
        granted,
        waiting_ms: Some(1_000),
    }
}

fn snapshot(sessions: Vec<MonitorSession>, locks: Vec<MonitorLock>) -> MonitoringSnapshot {
    MonitoringSnapshot {
        connection_id: "conn-1".to_owned(),
        driver: "PostgreSQL".to_owned(),
        sessions,
        locks,
        lock_error: None,
        relation_sizes: Vec::new(),
        server: None,
        local: None,
        workload: None,
        fetched_at_ms: 0,
        message: String::new(),
    }
}

#[test]
fn waiting_backend_ids_only_counts_ungranted_locks() {
    let locks = vec![lock(1, Some(2), false), lock(3, None, true)];
    let waiting = waiting_backend_ids(&locks);
    assert_eq!(waiting, HashSet::from([1]));
}

#[test]
fn active_filter_excludes_a_backend_that_is_waiting_on_a_lock() {
    let waiting = HashSet::from([48291]);
    let blocked = session(48291, "active", false);
    let truly_active = session(48305, "active", false);
    assert!(!SessionStateFilter::Active.matches(&blocked, &waiting));
    assert!(SessionStateFilter::Active.matches(&truly_active, &waiting));
    assert!(SessionStateFilter::WaitingOnLock.matches(&blocked, &waiting));
    assert!(!SessionStateFilter::WaitingOnLock.matches(&truly_active, &waiting));
}

#[test]
fn idle_in_transaction_filter_only_matches_that_flag() {
    let waiting = HashSet::new();
    let idle_tx = session(1, "idle in transaction", true);
    let plain_idle = session(2, "idle", false);
    assert!(SessionStateFilter::IdleInTransaction.matches(&idle_tx, &waiting));
    assert!(!SessionStateFilter::IdleInTransaction.matches(&plain_idle, &waiting));
}

#[test]
fn all_filter_matches_every_session() {
    let waiting = HashSet::new();
    for state in ["active", "idle", "idle in transaction"] {
        let s = session(1, state, state == "idle in transaction");
        assert!(SessionStateFilter::All.matches(&s, &waiting));
    }
}

#[test]
fn state_counts_match_the_stitch_sessions_68_fixture() {
    // Stitch screen 68: 6 backends, 2 active, 1 idle in transaction, 1 waiting on lock
    // (48104 idle in tx blocks 48291 active-but-waiting; 48305 is the only plain active
    // backend left once 48291 is excluded; 48012 is plain idle and uncategorized).
    let sessions = vec![
        session(48104, "idle in transaction", true),
        session(48291, "active", false),
        session(48305, "active", false),
        session(48012, "idle", false),
    ];
    let locks = vec![lock(48291, Some(48104), false)];
    let waiting = waiting_backend_ids(&locks);
    let counts = state_counts(&sessions, &waiting);
    assert_eq!(counts, [4, 1, 1, 1]); // All, Active, IdleInTransaction, WaitingOnLock
}

#[test]
fn blocker_of_returns_none_when_the_backend_is_not_waiting() {
    let snap = snapshot(Vec::new(), vec![lock(1, Some(2), false)]);
    assert_eq!(blocker_of(&snap, 2), None);
    assert_eq!(blocker_of(&snap, 1), Some(2));
}

#[test]
fn blocked_by_backend_lists_sorted_deduplicated_waiters() {
    let snap = snapshot(
        Vec::new(),
        vec![
            lock(10, Some(5), false),
            lock(11, Some(5), false),
            lock(10, Some(5), false), // duplicate relation lock, same waiter
            lock(12, Some(7), false), // different blocker
        ],
    );
    assert_eq!(blocked_by_backend(&snap, 5), vec![10, 11]);
    assert_eq!(blocked_by_backend(&snap, 7), vec![12]);
    assert!(blocked_by_backend(&snap, 999).is_empty());
}

#[test]
fn blocking_chains_walks_transitive_waits_to_the_non_waiting_root() {
    // 30 waits on 20, which itself waits on 10 (10 is not in the lock list as a waiter).
    let sessions = vec![session(30, "active", false), session(20, "active", false)];
    let locks = vec![lock(30, Some(20), false), lock(20, Some(10), false)];
    let snap = snapshot(sessions, locks);

    let chains = blocking_chains(&snap);
    assert_eq!(chains.len(), 2); // one chain rooted at each waiting lock

    let chain_from_30 = chains
        .iter()
        .find(|c| c.links.first().map(|l| l.lock.locked_pid) == Some(30))
        .expect("chain starting at pid 30");
    let pids: Vec<i64> = chain_from_30.links.iter().map(|l| l.lock.locked_pid).collect();
    assert_eq!(pids, vec![30, 20]);
    assert_eq!(chain_from_30.root_blocker_id, Some(10));
    assert_eq!(chain_from_30.links[0].waiter.map(|s| s.backend_id), Some(30));
}

#[test]
fn blocking_chains_ignores_granted_locks() {
    let snap = snapshot(Vec::new(), vec![lock(1, Some(2), true)]);
    assert!(blocking_chains(&snap).is_empty());
}

#[test]
fn blocking_chains_guards_against_a_cycle() {
    // Pathological input that should never come from real pg_locks data: two
    // waiters pointing at each other. The walk must still terminate.
    let locks = vec![lock(1, Some(2), false), lock(2, Some(1), false)];
    let snap = snapshot(Vec::new(), locks);
    let chains = blocking_chains(&snap);
    assert_eq!(chains.len(), 2);
    for chain in &chains {
        assert!(chain.links.len() <= 2);
        // The cyclic pid is itself waiting (it has an ungranted lock), so it
        // cannot be reported as a non-waiting root blocker.
        assert_eq!(chain.root_blocker_id, None);
    }
}

#[test]
fn blocker_of_skips_an_ungranted_lock_with_no_known_blocker_yet() {
    // backend 1 has two ungranted locks: one whose blocker is not yet known
    // (e.g. the catalog row arrived before the blocking session's), and one
    // that does know its blocker. The unresolved lock must not shadow it.
    let snap = snapshot(Vec::new(), vec![lock(1, None, false), lock(1, Some(9), false)]);
    assert_eq!(blocker_of(&snap, 1), Some(9));
}

#[test]
fn blocked_by_backend_ignores_a_granted_lock_naming_the_same_pid() {
    let snap = snapshot(
        Vec::new(),
        vec![
            lock(10, Some(5), false),
            lock(11, Some(5), true), // granted: not an active wait on backend 5
        ],
    );
    assert_eq!(blocked_by_backend(&snap, 5), vec![10]);
}
