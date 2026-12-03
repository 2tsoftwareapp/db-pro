use super::*;
use std::collections::HashMap;

#[derive(Default)]
struct MemoryStorage(HashMap<String, String>);

impl eframe::Storage for MemoryStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

fn capture_app() -> CaptureApp {
    let (screenshot_tx, screenshot_rx) = mpsc::channel();
    CaptureApp {
        inner: DbProApp::default(),
        path: PathBuf::new(),
        screenshot_tx,
        screenshot_rx,
        settle: 0,
        frames: 0,
        requested_at: None,
        opened_dialog: false,
        prepared_loading: false,
        pinned: None,
        #[cfg(debug_assertions)]
        audit: false,
        #[cfg(debug_assertions)]
        audit_done: false,
        #[cfg(debug_assertions)]
        pending_review: None,
    }
}

#[test]
fn capture_app_save_forwards_theme_and_query_history() {
    let mut app = capture_app();
    let mut storage = MemoryStorage::default();
    eframe::App::save(&mut app, &mut storage);
    assert!(
        storage.0.contains_key("dbpro.native.dark-mode"),
        "CaptureApp::save must forward to DbProApp so capture Close persists theme"
    );
    assert!(
        storage.0.contains_key("dbpro.native.query-history-v1"),
        "CaptureApp::save must forward query history"
    );
}
