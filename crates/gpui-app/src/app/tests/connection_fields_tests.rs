use super::*;

#[test]
fn missing_sqlite_path_requires_creation_and_write_access() {
    let missing = std::env::current_exe().unwrap().join("missing.sqlite");
    let mut draft = UiConnectionDraft {
        name: "SQLite profile".into(),
        database: missing.to_string_lossy().into_owned(),
        driver: UiDriver::Sqlite,
        ..Default::default()
    };
    for (create_if_missing, readonly) in [(false, false), (false, true), (true, true)] {
        draft.create_if_missing = create_if_missing;
        draft.readonly = readonly;
        let error = validate_connection_draft(&draft).unwrap_err();
        assert!(error.contains("Choose an existing file or turn on \"Create SQLite database file if missing\""));
    }
    draft.readonly = false;
    assert!(validate_connection_draft(&draft).is_ok());
}

#[test]
fn sqlite_path_validation_preserves_existing_files_and_special_targets() {
    let mut draft = UiConnectionDraft {
        name: "SQLite profile".into(),
        driver: UiDriver::Sqlite,
        ..Default::default()
    };
    assert_eq!(
        validate_connection_draft(&draft).unwrap_err(),
        "Database name or file path is required"
    );
    for target in [" :memory: ", "MEMORY:", "file:missing.sqlite?mode=ro"] {
        draft.database = target.into();
        assert!(validate_connection_draft(&draft).is_ok(), "{target}");
    }
    draft.database = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    assert!(validate_connection_draft(&draft).is_ok());
}

#[test]
fn no_password_hides_the_password_field_only() {
    let mut draft = UiConnectionDraft::default();
    assert!(field_visible(FieldKey::Password, &draft));
    draft.auth_kind = "none".into();
    assert!(!field_visible(FieldKey::Password, &draft));
    assert!(field_visible(FieldKey::Username, &draft));
}
