mod app;
mod connection_editor;
mod legacy_diagram_layout;
mod query_workbench;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    app::run()
}
