//! 1-click Demo SQLite creation, seeding, and auto-connect for the Islands Welcome UX.

use std::path::PathBuf;

use db_pro_core::domain::history::QuerySource;
use db_pro_protocol::{UiCommand, UiConnectionDraft, UiDriver, UiSslMode};
use gpui_kit::{Context, Window};

use super::capture::CAPTURE_SAMPLE_QUERY_SQL;
use super::MigrationShell;

const DEMO_CONNECTION_NAME: &str = "Demo SQLite";

const DEMO_SEED_SQL: &str = "\
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS customers (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE,
    tier TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS orders (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    status TEXT NOT NULL,
    total_cents INTEGER NOT NULL,
    ordered_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS order_items (
    id INTEGER PRIMARY KEY,
    order_id INTEGER NOT NULL REFERENCES orders(id),
    sku TEXT NOT NULL,
    product_name TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    unit_price_cents INTEGER NOT NULL
);
INSERT OR IGNORE INTO customers (id, name, email, tier, created_at) VALUES
    (1, 'Ada Lovelace', 'ada@analytical.org', 'Enterprise', '2026-01-12'),
    (2, 'Grace Hopper', 'grace@compiler.io', 'Enterprise', '2026-01-18'),
    (3, 'Margaret Hamilton', 'margaret@apollo.dev', 'Pro', '2026-02-04'),
    (4, 'Barbara Liskov', 'barbara@clutype.edu', 'Pro', '2026-02-19'),
    (5, 'Alan Turing', 'alan@bletchley.uk', 'Starter', '2026-03-01'),
    (6, 'Edsger Dijkstra', 'edsger@shortest.nl', 'Starter', '2026-03-09');
INSERT OR IGNORE INTO orders (id, customer_id, status, total_cents, ordered_at) VALUES
    (101, 1, 'paid', 48900, '2026-04-01'),
    (102, 1, 'paid', 31200, '2026-04-14'),
    (103, 2, 'paid', 62500, '2026-04-03'),
    (104, 2, 'shipped', 28400, '2026-04-19'),
    (105, 3, 'paid', 41500, '2026-04-06'),
    (106, 3, 'pending', 19800, '2026-04-21'),
    (107, 4, 'paid', 36900, '2026-04-08'),
    (108, 4, 'paid', 15400, '2026-04-22'),
    (109, 5, 'paid', 22800, '2026-04-11'),
    (110, 6, 'shipped', 17500, '2026-04-15');
INSERT OR IGNORE INTO order_items (id, order_id, sku, product_name, quantity, unit_price_cents) VALUES
    (1001, 101, 'DBX-ENT', 'DB Pro Enterprise Seat', 2, 24450),
    (1002, 102, 'SQL-OPT', 'Query Optimizer Pack', 1, 31200),
    (1003, 103, 'DBX-ENT', 'DB Pro Enterprise Seat', 2, 24450),
    (1004, 103, 'ER-MOD', 'Schema Modeling Suite', 1, 13600),
    (1005, 104, 'MIG-PRO', 'Migration Runner Pro', 2, 14200),
    (1006, 105, 'DBX-PRO', 'DB Pro Team Seat', 3, 13833),
    (1007, 106, 'ER-MOD', 'Schema Modeling Suite', 1, 19800),
    (1008, 107, 'SQL-OPT', 'Query Optimizer Pack', 1, 36900),
    (1009, 108, 'AUD-LOG', 'Audit Retention Addon', 2, 7700),
    (1010, 109, 'DBX-STD', 'DB Pro Solo Seat', 2, 11400),
    (1011, 110, 'DBX-STD', 'DB Pro Solo Seat', 1, 17500);";

pub(super) fn demo_sqlite_path() -> PathBuf {
    db_pro_runtime::resolve_data_dir().join("demo-sqlite.db")
}

pub(crate) fn scratches_dir_path() -> PathBuf {
    db_pro_runtime::resolve_data_dir().join("scratches")
}

pub(crate) fn list_scratch_files() -> Vec<String> {
    let dir = scratches_dir_path();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            path.is_file()
                .then(|| path.file_name().and_then(|n| n.to_str()).map(str::to_owned))
                .flatten()
        })
        .collect();
    names.sort();
    names
}

pub(crate) fn create_new_scratch_file() -> Option<PathBuf> {
    let dir = scratches_dir_path();
    std::fs::create_dir_all(&dir).ok()?;
    let existing = list_scratch_files().len();
    let path = dir.join(format!("console_{}.sql", existing + 1));
    if !path.exists() {
        let _ = std::fs::write(&path, "-- DB Pro Scratch Console\nSELECT 1;\n");
    }
    Some(path)
}

impl MigrationShell {
    /// Launches or connects to the built-in Demo SQLite database with pre-seeded sample tables.
    pub(super) fn launch_demo_sqlite(&mut self, cx: &mut Context<Self>) {
        if let Some(existing) = self
            .connections
            .as_ref()
            .and_then(|list| list.iter().find(|c| c.name == DEMO_CONNECTION_NAME))
            .cloned()
        {
            self.pending_demo_seed_connection = Some(existing.id.clone());
            self.open_connection(existing, cx);
            return;
        }

        let db_path = demo_sqlite_path();
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let draft = UiConnectionDraft {
            name: DEMO_CONNECTION_NAME.to_owned(),
            driver: UiDriver::Sqlite,
            database: db_path.to_string_lossy().into_owned(),
            ssl_mode: UiSslMode::Disable,
            create_if_missing: true,
            tags: "demo".to_owned(),
            group: "Demo".to_owned(),
            ..UiConnectionDraft::default()
        };
        let request_id = self.bridge.next_request_id();
        self.pending_demo_create_request = Some(request_id);
        if self
            .bridge
            .send(UiCommand::CreateConnection { request_id, draft })
            .is_err()
        {
            self.pending_demo_create_request = None;
            self.error = Some("Runtime command channel is closed".to_owned());
        }
        cx.notify();
    }

    /// Seeds the Demo SQLite tables and opens a sample query tab once the workspace connects.
    pub(super) fn maybe_seed_demo_workspace(
        &mut self,
        connection_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending_demo_seed_connection.as_deref() != Some(connection_id) {
            return;
        }
        self.pending_demo_seed_connection = None;
        let request_id = self.bridge.next_request_id();
        let _ = self.bridge.send(UiCommand::RunQueryMulti {
            request_id,
            connection_id: connection_id.to_owned(),
            sql: DEMO_SEED_SQL.to_owned(),
            schema: None,
            session_id: None,
            source: QuerySource::App,
        });
        let refresh_id = self.bridge.next_request_id();
        let _ = self.bridge.send(UiCommand::IntrospectSchema {
            request_id: refresh_id,
            connection_id: connection_id.to_owned(),
            force_refresh: true,
            invalidate_cache: true,
        });
        if let Some(ws) = self.workspaces.iter().find(|ws| ws.connection.id == connection_id) {
            ws.query
                .update(cx, |query, cx| query.open_sql(CAPTURE_SAMPLE_QUERY_SQL, window, cx));
        }
    }
}
