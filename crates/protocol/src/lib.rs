//! Framework-neutral contract between native UI surfaces and the runtime.

#[path = "runtime_protocol.rs"]
mod protocol;
#[path = "runtime_connection_types.rs"]
mod runtime_connection_types;
#[path = "runtime_query_types.rs"]
mod runtime_query_types;
#[path = "runtime_schema_types.rs"]
mod runtime_schema_types;
#[path = "task_bridge.rs"]
mod task_bridge;

/// Direct request/reply contract for the runtime's subset clone endpoint.
pub use db_pro_core::domain::subset_clone::{
    SubsetCloneCommand, SubsetCloneEvent, SubsetCloneRecipe, SubsetRequest, SubsetTarget,
};
pub use db_pro_core::domain::transaction_control::SessionTransaction;
pub use protocol::{UiCommand, UiEvent};
pub use runtime_connection_types::*;
pub use runtime_query_types::*;
pub use runtime_schema_types::*;
pub use task_bridge::MAX_RUNTIME_EVENTS_PER_FRAME;
pub use task_bridge::{TaskBridge, TaskBridgeSender, UiSecretStorage};

#[cfg(test)]
#[path = "tests/mod_tests.rs"]
mod tests;
