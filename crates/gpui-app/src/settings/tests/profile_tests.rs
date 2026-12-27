use super::*;

fn connection() -> ImportedConnection {
    ImportedConnection {
        name: "prod".to_owned(),
        action: ImportAction::Create,
        target: "db:5432/app".to_owned(),
        reads_variable: None,
        unset_variable: None,
        missing_secret: Some("keyring:1".to_owned()),
        password_cleared: false,
        queries_added: 2,
    }
}

#[test]
fn the_preview_says_what_happens_and_which_password_is_missing() {
    let mut connection = connection();
    let (summary, secret) = describe(&connection);
    assert_eq!(summary, "prod · db:5432/app · create · 2 saved queries");
    assert_eq!(secret.as_deref(), Some("Password still to be entered."));

    connection.action = ImportAction::Overwrite;
    connection.password_cleared = true;
    assert!(describe(&connection).1.expect("warns").contains("removed"));
}
