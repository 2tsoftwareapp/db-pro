//! UI ↔ runtime command/event translation.
mod schema_diagram_layout;
#[path = "translate_cmd.rs"]
mod translate_cmd;
#[path = "translate_evt.rs"]
mod translate_evt;
#[path = "translate_map.rs"]
mod translate_map;

pub use translate_cmd::{draft_to_domain, translate_command};
pub use translate_evt::translate_event;
