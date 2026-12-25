//! Observer for the statement a script is running, visible to the driver for this task.
//!
//! A batch goes to the connector as one call, so the caller cannot see which
//! statement is running. The connector reports each start through this scope.
//! It only observes: it never changes how a batch runs or commits.

use std::sync::Arc;

/// Called with the zero-based index of the statement that starts.
pub type QueryProgress = Arc<dyn Fn(usize) + Send + Sync>;

tokio::task_local! {
    static ACTIVE_QUERY_PROGRESS: QueryProgress;
}

/// Observer for this task. Capture it before handing work to another thread.
pub fn active_query_progress() -> Option<QueryProgress> {
    ACTIVE_QUERY_PROGRESS.try_with(Arc::clone).ok()
}

/// Report that the statement at `index` starts, when someone is watching.
pub fn report_statement_started(index: usize) {
    if let Some(progress) = active_query_progress() {
        progress(index);
    }
}

pub async fn with_query_progress<T>(progress: QueryProgress, fut: impl std::future::Future<Output = T>) -> T {
    ACTIVE_QUERY_PROGRESS.scope(progress, fut).await
}

#[cfg(test)]
#[path = "tests/query_progress_tests.rs"]
mod tests;
