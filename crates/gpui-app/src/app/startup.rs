//! Process startup: runtime, settings, window.

use std::error::Error;

use db_pro_protocol::TaskBridge;
use db_pro_runtime::{resolve_data_dir, spawn_worker, DbProRuntime};
use db_pro_ui_adapter::{spawn_command_pump, spawn_event_pump};
use gpui_kit::*;
use tokio::runtime::Builder;

use super::{preferences, MigrationShell};

pub(crate) fn run() -> Result<(), Box<dyn Error>> {
    init_tracing();
    let runtime = Builder::new_multi_thread().enable_all().build()?;
    let data_dir = resolve_data_dir();
    let db_runtime = runtime.block_on(DbProRuntime::new(data_dir.clone()))?;
    match runtime.block_on(crate::legacy_diagram_layout::import(
        &db_runtime.schema_diagram_layout_api(),
    )) {
        Ok(0) => {}
        Ok(count) => tracing::info!(count, "imported legacy ER layout snapshots"),
        Err(error) => tracing::warn!(%error, "could not import legacy ER layouts"),
    }
    let settings_store = preferences::SettingsStore {
        repository: db_runtime.meta_store(),
        handle: runtime.handle().clone(),
    };
    let settings = runtime
        .block_on(settings_store.repository.load())
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "could not load settings; using defaults");
            Default::default()
        });
    let copy_port = crate::table_copy_port::live(db_runtime.clone(), runtime.handle().clone());
    let (runtime_tx, runtime_rx) = runtime.block_on(async { spawn_worker(db_runtime, 64) });
    let (bridge, command_rx, event_tx) = TaskBridge::with_channels();
    spawn_command_pump(command_rx, runtime_tx, runtime.handle().clone());
    spawn_event_pump(runtime_rx, event_tx, runtime.handle().clone());

    application().with_assets(assets::Assets).run(move |cx| {
        init(cx);
        cx.set_global(copy_port);
        preferences::apply_theme(&settings, cx);
        cx.set_global(preferences::AppSettings(settings.clone()));
        let (width, height) = window_size();
        if let Err(error) = open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(width), px(height)), cx)),
                ..WindowOptions::default()
            },
            cx,
            move |window, cx| {
                cx.new(|cx| {
                    let mut shell = MigrationShell::new(bridge, runtime, window, cx);
                    shell.default_connection_id = settings.default_connection_id.clone();
                    shell.settings_store = Some(settings_store);
                    shell.saved_tasks.update(cx, |tasks, _| tasks.load(&data_dir));
                    shell
                })
            },
        ) {
            tracing::error!(%error, "failed to open DB Pro GPUI window");
            cx.quit();
        }
    });
    Ok(())
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "db_pro_runtime=info".to_owned()))
        .try_init();
}

fn window_size() -> (f32, f32) {
    std::env::var("DB_PRO_WINDOW_SIZE")
        .ok()
        .and_then(|raw| {
            let (width, height) = raw.split_once('x')?;
            let width = width.parse::<f32>().ok()?;
            let height = height.parse::<f32>().ok()?;
            (width.is_finite() && height.is_finite() && width >= 800.0 && height >= 560.0).then_some((width, height))
        })
        .unwrap_or((1000.0, 700.0))
}
