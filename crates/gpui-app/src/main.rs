rust_i18n::i18n!("locales", fallback = "en");

mod agent;
mod app;
mod backup;
mod connection_editor;
mod data_tools;
mod db_objects;
mod files;
mod legacy_diagram_layout;
mod mongodb_workbench;
mod monitoring;
mod query_builder;
mod query_workbench;
mod saved_tasks;
mod schema_compare;
mod security;
mod server_admin;
mod settings;
mod snapshot_compare;
mod table_copy_port;
mod test_check;
mod ui;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    app::run()
}

#[cfg(test)]
#[path = "tests/style_guard_tests.rs"]
mod style_guard_tests;
