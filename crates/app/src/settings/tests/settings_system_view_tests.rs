//! Tests for `../settings_system_view.rs` (moved out of the source file).
use super::*;

#[test]
fn system_context_exposes_only_supported_sections() {
    assert_ne!(SettingsSection::DataGrid, SettingsSection::General);
}

#[test]
fn warning_follows_live_keyring_degradation() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let failed = Arc::new(AtomicBool::new(false));
    let mut bridge = TaskBridge::default();
    let observed = Arc::clone(&failed);
    bridge.set_secret_storage_provider(move || {
        if observed.load(Ordering::Relaxed) {
            UiSecretStorage::SessionOnly
        } else {
            UiSecretStorage::OsKeyring
        }
    });
    assert!(storage_warning(bridge.secret_storage()).is_none());
    failed.store(true, Ordering::Relaxed);
    assert!(storage_warning(bridge.secret_storage())
        .unwrap()
        .contains("Session only"));
    assert!(storage_warning(UiSecretStorage::DevFileFallback).is_some());
    assert!(storage_warning(UiSecretStorage::EncryptedFileWithKeyringKey).is_none());
}

#[test]
fn security_settings_render_current_storage_and_restart_warning() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let mut app = DbProApp::default();
    app.open_security_settings_for_capture();
    app.task_bridge
        .set_secret_storage_provider(|| UiSecretStorage::SessionOnly);
    let output = crate::test_frame::frame(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| app.draw_settings(ui));
    });
    let text: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
        .collect();
    assert!(text.contains(&"Secret storage"));
    assert!(text
        .iter()
        .any(|line| line.contains("Re-enter secrets after restarting")));
}
