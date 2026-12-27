//! Who started the running statement and whether they asked to stop it, visible to
//! query history for the current task.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::domain::history::QuerySource;

/// Shared by the task that runs a statement and the one that may cancel it.
#[derive(Debug, Clone)]
pub struct QueryRun {
    source: QuerySource,
    cancel_requested: Arc<AtomicBool>,
}

impl QueryRun {
    pub fn new(source: QuerySource) -> Self {
        Self {
            source,
            cancel_requested: Arc::default(),
        }
    }

    pub fn source(&self) -> QuerySource {
        self.source
    }

    /// Call before asking the database to stop: engines report an interrupted statement in
    /// different ways, and history must not list it as an ordinary failure.
    pub fn request_cancel(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
    }

    /// The database refused the cancel: the statement runs on, and a later failure is its own.
    pub fn withdraw_cancel(&self) {
        self.cancel_requested.store(false, Ordering::SeqCst);
    }

    pub fn is_cancel_requested(&self) -> bool {
        self.cancel_requested.load(Ordering::SeqCst)
    }
}

tokio::task_local! {
    static ACTIVE_QUERY_RUN: QueryRun;
}

pub fn active_query_run() -> Option<QueryRun> {
    ACTIVE_QUERY_RUN.try_with(Clone::clone).ok()
}

pub async fn with_query_run<T>(run: QueryRun, fut: impl std::future::Future<Output = T>) -> T {
    ACTIVE_QUERY_RUN.scope(run, fut).await
}

#[cfg(test)]
#[path = "tests/query_run_tests.rs"]
mod tests;
