use clap::Parser;

use super::*;

#[derive(Parser)]
struct Harness {
    #[command(subcommand)]
    command: ProfileCommand,
}

#[test]
fn import_flags_are_parsed_and_conflicts_skip_by_default() {
    let command = |args: &[&str]| Harness::try_parse_from(args).expect("parses").command;
    let ProfileCommand::Import {
        on_conflict,
        resolve_env,
        preferences,
        dry_run,
        ..
    } = command(&["x", "import", "p.json", "--preferences", "--resolve-env", "--dry-run"])
    else {
        panic!("expected import");
    };
    assert!(matches!(on_conflict, Conflict::Skip));
    assert!(resolve_env && preferences && dry_run);
    assert!(Harness::try_parse_from(["x", "export"]).is_err());
}

#[test]
fn a_password_variable_is_named_as_read_or_as_unset() {
    let mut connection = ImportedConnection {
        name: "prod".to_owned(),
        action: ImportAction::Create,
        target: "db:5432/app".to_owned(),
        reads_variable: None,
        unset_variable: Some("PROD_PW".to_owned()),
        missing_secret: Some("env:PROD_PW".to_owned()),
        password_cleared: false,
        queries_added: 0,
    };
    let text = |connection: &ImportedConnection| {
        let mut out = Vec::new();
        write_connection(&mut out, connection).expect("written");
        String::from_utf8(out).expect("utf-8")
    };
    assert!(text(&connection).contains("$PROD_PW is not set"));
    assert!(!text(&connection).contains("reads $PROD_PW"));

    connection.reads_variable = connection.unset_variable.take();
    assert!(text(&connection).contains("reads $PROD_PW"));
}
