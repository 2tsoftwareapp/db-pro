//! Where a connector delivers rows it reads one at a time.

use std::sync::{Arc, Mutex};

use crate::domain::error::DbError;
use crate::domain::query::{ColumnMeta, Row};

/// Receives one result set row by row. An error stops the read.
pub trait RowSink: Send {
    /// Called once, before the first row, also when the result is empty.
    fn begin(&mut self, columns: &[ColumnMeta]) -> Result<(), DbError>;

    fn row(&mut self, row: &Row) -> Result<(), DbError>;
}

/// Shared so a connector can move the sink onto the thread that owns its session.
#[derive(Clone)]
pub struct SharedRowSink(Arc<Mutex<dyn RowSink>>);

impl SharedRowSink {
    pub fn new(sink: Arc<Mutex<dyn RowSink>>) -> Self {
        Self(sink)
    }

    pub fn begin(&self, columns: &[ColumnMeta]) -> Result<(), DbError> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .begin(columns)
    }

    pub fn row(&self, row: &Row) -> Result<(), DbError> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).row(row)
    }
}
