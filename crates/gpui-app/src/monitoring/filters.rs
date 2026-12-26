//! Session state filtering and lock blocking-chain analysis for the
//! Sessions & Locks panel (Stitch screens 68/69).
//!
//! Kept free of GPUI types so the logic is unit-testable without a window.

use std::collections::{HashMap, HashSet};

use db_pro_core::domain::monitoring::{MonitorLock, MonitorSession, MonitoringSnapshot};

/// Backend state buckets shown as a segmented filter above the session list.
///
/// `Active` and `WaitingOnLock` are mutually exclusive even though PostgreSQL
/// reports `state = 'active'` for a backend that is blocked on a heavyweight
/// lock: the lock snapshot (not the session row) is what tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SessionStateFilter {
    #[default]
    All,
    Active,
    IdleInTransaction,
    WaitingOnLock,
}

pub(super) const SESSION_STATE_FILTERS: [SessionStateFilter; 4] = [
    SessionStateFilter::All,
    SessionStateFilter::Active,
    SessionStateFilter::IdleInTransaction,
    SessionStateFilter::WaitingOnLock,
];

impl SessionStateFilter {
    pub(super) fn as_label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Active => "Active",
            Self::IdleInTransaction => "Idle in transaction",
            Self::WaitingOnLock => "Waiting on lock",
        }
    }

    pub(super) fn matches(self, session: &MonitorSession, waiting_backend_ids: &HashSet<i64>) -> bool {
        let waiting = waiting_backend_ids.contains(&session.backend_id);
        match self {
            Self::All => true,
            Self::Active => session.state.as_deref() == Some("active") && !waiting,
            Self::IdleInTransaction => session.idle_in_transaction,
            Self::WaitingOnLock => waiting,
        }
    }
}

/// Backend ids that currently hold an ungranted (waiting) lock.
pub(super) fn waiting_backend_ids(locks: &[MonitorLock]) -> HashSet<i64> {
    locks
        .iter()
        .filter(|lock| !lock.granted)
        .map(|lock| lock.locked_pid)
        .collect()
}

/// Session count per [`SESSION_STATE_FILTERS`] bucket, in the same order.
pub(super) fn state_counts(sessions: &[MonitorSession], waiting_backend_ids: &HashSet<i64>) -> [usize; 4] {
    let mut counts = [0usize; 4];
    for session in sessions {
        for (index, filter) in SESSION_STATE_FILTERS.iter().enumerate() {
            if filter.matches(session, waiting_backend_ids) {
                counts[index] += 1;
            }
        }
    }
    counts
}

/// If `backend_id` is itself waiting on a lock, the pid currently blocking it.
/// `backend_id` can have more than one ungranted lock (waiting on several
/// resources at once); `find_map` keeps looking past one whose `blocker_pid`
/// is not yet known instead of letting it shadow a later lock that does know
/// its blocker.
pub(super) fn blocker_of(snapshot: &MonitoringSnapshot, backend_id: i64) -> Option<i64> {
    snapshot
        .locks
        .iter()
        .filter(|lock| lock.locked_pid == backend_id && !lock.granted)
        .find_map(|lock| lock.blocker_pid)
}

/// Backend ids whose lock wait would be resolved by canceling/terminating `backend_id`.
/// Sorted and deduplicated so the same pid is never listed twice for multiple locks.
/// Only ungranted locks count — a *granted* lock's `blocker_pid` (if the field is ever
/// populated for one) does not describe an active wait on `backend_id`.
pub(super) fn blocked_by_backend(snapshot: &MonitoringSnapshot, backend_id: i64) -> Vec<i64> {
    let mut pids: Vec<i64> = snapshot
        .locks
        .iter()
        .filter(|lock| !lock.granted && lock.blocker_pid == Some(backend_id))
        .map(|lock| lock.locked_pid)
        .collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}

/// One link in a transitive blocking chain: `waiter` (identified by `lock.locked_pid`)
/// is waiting on `lock`, which is (at this link) blocked by `lock.blocker_pid`.
pub(super) struct BlockingLink<'a> {
    pub lock: &'a MonitorLock,
    pub waiter: Option<&'a MonitorSession>,
}

/// A chain of backends each waiting on the next, ending at `root_blocker_id`:
/// the pid that is blocking the chain but is not itself waiting on anything
/// in this snapshot (or `None` when the root could not be resolved).
pub(super) struct BlockingChain<'a> {
    pub links: Vec<BlockingLink<'a>>,
    pub root_blocker_id: Option<i64>,
}

/// Builds one chain per ungranted lock, walking from the waiter through every
/// blocker that is itself waiting, up to the backend that currently holds the
/// lock outright. Guards against cycles (which real `pg_locks` data should
/// never produce) by stopping once a pid is revisited.
pub(super) fn blocking_chains(snapshot: &MonitoringSnapshot) -> Vec<BlockingChain<'_>> {
    let waiting: Vec<&MonitorLock> = snapshot.locks.iter().filter(|lock| !lock.granted).collect();
    let waiting_by_pid: HashMap<i64, &MonitorLock> = waiting.iter().map(|lock| (lock.locked_pid, *lock)).collect();

    waiting
        .iter()
        .map(|&start| {
            let mut links = Vec::new();
            let mut visited = HashSet::new();
            let mut current = start;
            let mut cyclic = false;
            loop {
                if !visited.insert(current.locked_pid) {
                    cyclic = true;
                    break;
                }
                let waiter = snapshot.sessions.iter().find(|s| s.backend_id == current.locked_pid);
                links.push(BlockingLink { lock: current, waiter });
                match current.blocker_pid.and_then(|pid| waiting_by_pid.get(&pid)) {
                    Some(next) => current = next,
                    None => break,
                }
            }
            // On a cycle, the last link's blocker is itself waiting (it is already
            // in `visited`), so it is not a root blocker — `None` matches the
            // "not itself waiting" invariant documented on `BlockingChain`.
            let root_blocker_id = if cyclic {
                None
            } else {
                links.last().and_then(|link| link.lock.blocker_pid)
            };
            BlockingChain { links, root_blocker_id }
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/filters_tests.rs"]
mod tests;
