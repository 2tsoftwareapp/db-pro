//! Tests for `../pg_dump.rs` (moved out of the source file).
use super::*;

/// Writes an executable script from a child process. If this process held the write handle, a
/// parallel test forking at that moment would inherit it and running the script would fail with
/// "Text file busy".
async fn write_fake_tool(path: &Path, script: &str) -> Result<(), Box<dyn std::error::Error>> {
    let status = Command::new("/bin/sh")
        .args(["-c", r#"printf '%s' "$2" > "$1" && chmod 700 "$1""#, "sh"])
        .arg(path)
        .arg(script)
        .status()
        .await?;
    assert!(status.success(), "failed to write {}", path.display());
    Ok(())
}

#[test]
fn psql_version_parser_requires_an_explicit_supported_major_and_minor() {
    assert_eq!(psql_version("psql (PostgreSQL) 17.12\n"), Some((17, 12)));
    assert_eq!(psql_version("psql (PostgreSQL) 18.0"), Some((18, 0)));
    assert_eq!(psql_version("psql (PostgreSQL) 16.15"), Some((16, 15)));
    assert_eq!(
        psql_version("psql (PostgreSQL) 18.7 (Debian 18.7-1.pgdg13+5)\n"),
        Some((18, 7))
    );
    assert_eq!(psql_version("psql (PostgreSQL) 17.12 (Homebrew)"), Some((17, 12)));
    assert_eq!(psql_version("psql (PostgreSQL) 17.11devel"), None);
    assert_eq!(psql_version("psql (PostgreSQL) 18.6rc1 (Debian 18.6~rc1-1)"), None);
    assert_eq!(psql_version("psql (PostgreSQL) 18.7 (Debian"), None);
    assert_eq!(psql_version("psql (PostgreSQL) 18.7 (Debian\nunexpected)"), None);
    assert_eq!(psql_version("psql (PostgreSQL) 17devel"), None);
    assert_eq!(psql_version("psql (PostgreSQL) 17"), None);
    assert_eq!(psql_version("psql (PostgreSQL) unknown"), None);
    assert_eq!(psql_version("not psql 17"), None);
    assert_eq!(psql_version(""), None);
}

#[tokio::test]
async fn plain_restore_tool_check_rejects_old_or_unrecognized_clients() -> Result<(), Box<dyn std::error::Error>> {
    for (version, exit_code, accepted) in [
        ("psql (PostgreSQL) 16.15", 0, false),
        ("psql (PostgreSQL) 17.0", 0, false),
        ("psql (PostgreSQL) 17.10", 0, false),
        ("psql (PostgreSQL) 17.11", 0, true),
        ("psql (PostgreSQL) 17.12", 0, true),
        ("psql (PostgreSQL) 18.1", 0, false),
        ("psql (PostgreSQL) 18.5", 0, false),
        ("psql (PostgreSQL) 18.6", 0, true),
        ("psql (PostgreSQL) 19.0", 0, true),
        ("psql (PostgreSQL) 18.7 (Ubuntu 18.7-0ubuntu0.26.04.1)", 0, true),
        ("psql (PostgreSQL) 18.3 (Ubuntu 18.3-1)", 0, false),
        ("psql (PostgreSQL) 17devel", 0, false),
        ("psql (PostgreSQL) 17.11devel", 0, false),
        ("psql (PostgreSQL) 18.6rc1", 0, false),
        ("psql (PostgreSQL) 17.11\nunexpected output", 0, false),
        ("psql (PostgreSQL) 17", 0, false),
        ("psql (PostgreSQL) unknown", 0, false),
        ("psql (PostgreSQL) 17.12", 1, false),
    ] {
        let path = std::env::temp_dir().join(format!("db-pro-psql-version-{}", uuid::Uuid::new_v4()));
        write_fake_tool(
            &path,
            &format!("#!/bin/sh\nprintf '%s\\n' '{version}'\nexit {exit_code}\n"),
        )
        .await?;
        let result = PgDumpEngine::check_plain_restore_tool(&path).await;
        tokio::fs::remove_file(path).await?;
        assert_eq!(result.is_ok(), accepted, "version {version:?}: {result:?}");
    }
    Ok(())
}

#[tokio::test]
async fn custom_restore_tool_check_requires_archive_validation_fix() -> Result<(), Box<dyn std::error::Error>> {
    for (version, exit_code, accepted) in [
        ("pg_restore (PostgreSQL) 16.16", 0, false),
        ("pg_restore (PostgreSQL) 17.11", 0, false),
        ("pg_restore (PostgreSQL) 17.12", 0, true),
        ("pg_restore (PostgreSQL) 18.6", 0, false),
        ("pg_restore (PostgreSQL) 18.7", 0, true),
        ("pg_restore (PostgreSQL) 19.0", 0, true),
        ("pg_restore (PostgreSQL) 18.7 (Ubuntu 18.7-0ubuntu0.26.04.1)", 0, true),
        ("pg_restore (PostgreSQL) 18.6 (Debian 18.6-1.pgdg13+1)", 0, false),
        ("pg_restore (PostgreSQL) 17.12devel", 0, false),
        ("pg_restore (PostgreSQL) 18.7devel", 0, false),
        ("pg_restore (PostgreSQL) 19.0devel", 0, false),
        ("pg_restore (PostgreSQL) 17.12rc1", 0, false),
        ("pg_restore (PostgreSQL) 18.7beta1", 0, false),
        ("pg_restore (PostgreSQL) 17.12 garbage", 0, false),
        ("pg_restore (PostgreSQL) 17.12\nunexpected output", 0, false),
        ("pg_restore (PostgreSQL) 17.12.1", 0, false),
        ("pg_restore (PostgreSQL) 17", 0, false),
        ("pg_restore (PostgreSQL) unknown", 0, false),
        ("pg_restore (PostgreSQL) 18.7", 1, false),
    ] {
        let path = std::env::temp_dir().join(format!("db-pro-pg-restore-version-{}", uuid::Uuid::new_v4()));
        write_fake_tool(
            &path,
            &format!("#!/bin/sh\nprintf '%s\\n' '{version}'\nexit {exit_code}\n"),
        )
        .await?;
        let result = PgDumpEngine::check_custom_restore_tool(&path).await;
        tokio::fs::remove_file(path).await?;
        assert_eq!(result.is_ok(), accepted, "version {version:?}: {result:?}");
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn custom_restore_preflight_rejects_old_tool_before_connection_side_effects(
) -> Result<(), Box<dyn std::error::Error>> {
    const CHILD_ENV: &str = "DB_PRO_RESTORE_PREFLIGHT_CHILD";
    const ROOT_ENV: &str = "DB_PRO_RESTORE_PREFLIGHT_ROOT";
    const TOOL_LOG_ENV: &str = "DB_PRO_RESTORE_PREFLIGHT_TOOL_LOG";
    const SSH_LOG_ENV: &str = "DB_PRO_RESTORE_PREFLIGHT_SSH_LOG";
    const TEST_NAME: &str =
        "backup::pg_dump::tests::custom_restore_preflight_rejects_old_tool_before_connection_side_effects";

    if std::env::var_os(CHILD_ENV).is_some() {
        let root_env = std::env::var(ROOT_ENV)?;
        let root = Path::new(&root_env);
        let config = ConnectionConfig {
            host: "db.invalid".to_owned(),
            port: 1,
            database: "dbpro_fixture".to_owned(),
            username: "dbpro".to_owned(),
            query_timeout_ms: 100,
            ssh_tunnel: Some(db_pro_core::domain::connection::SshTunnelConfig {
                host: "ssh.invalid".to_owned(),
                port: 22,
                user: "dbpro".to_owned(),
                private_key_path: String::new(),
                password: None,
            }),
            ..Default::default()
        };
        let options = RestoreOptions {
            connection_id: "c1".to_owned(),
            input_path: root.join("archive.dump").to_string_lossy().into_owned(),
            format: BackupFormat::Custom,
            max_input_bytes: None,
        };
        let error = PgDumpEngine::new(config)
            .restore(&options, "unused")
            .await
            .expect_err("an old pg_restore must be rejected");
        assert!(
            matches!(error, DbError::Validation(ref message) if message.contains("requires pg_restore 17.12+")),
            "unexpected preflight error: {error:?}"
        );
        return Ok(());
    }

    let root = std::env::temp_dir().join(format!("db-pro-restore-preflight-{}", uuid::Uuid::new_v4()));
    let bin = root.join("bin");
    let tmp = root.join("tmp");
    tokio::fs::create_dir_all(&bin).await?;
    tokio::fs::create_dir_all(&tmp).await?;
    tokio::fs::write(root.join("archive.dump"), b"fixture").await?;
    let pg_restore = bin.join("pg_restore");
    let ssh = bin.join("ssh");
    let tool_log = root.join("pg_restore.log");
    let ssh_log = root.join("ssh.log");
    write_fake_tool(
        &pg_restore,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"${TOOL_LOG_ENV}\"\nprintf '%s\\n' 'pg_restore (PostgreSQL) 17.11'\n"
        ),
    )
    .await?;
    write_fake_tool(
        &ssh,
        &format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"${SSH_LOG_ENV}\"\nexit 1\n"),
    )
    .await?;

    let output = Command::new(std::env::current_exe()?)
        .args(["--exact", TEST_NAME, "--nocapture"])
        .env(CHILD_ENV, "1")
        .env(ROOT_ENV, &root)
        .env(TOOL_LOG_ENV, &tool_log)
        .env(SSH_LOG_ENV, &ssh_log)
        .env("PG_RESTORE_PATH", &pg_restore)
        .env("PATH", &bin)
        .env("TMPDIR", &tmp)
        .output()
        .await?;
    assert!(
        output.status.success(),
        "preflight child failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(tokio::fs::read_to_string(&tool_log).await?, "--version\n");
    assert!(
        !ssh_log.exists(),
        "SSH must not start before the version gate accepts pg_restore"
    );
    let mut tmp_entries = tokio::fs::read_dir(&tmp).await?;
    assert_eq!(
        tmp_entries.next_entry().await?.map(|entry| entry.path()),
        None,
        "pgpass must not be created before the version gate accepts pg_restore"
    );
    tokio::fs::remove_dir_all(&root).await?;
    Ok(())
}

#[tokio::test]
async fn custom_restore_spool_enforces_limit_and_detaches_from_source_mutation(
) -> Result<(), Box<dyn std::error::Error>> {
    let source = std::env::temp_dir().join(format!("db-pro-custom-restore-source-{}", uuid::Uuid::new_v4()));
    tokio::fs::write(&source, b"archive").await?;

    let spool_path = {
        let spool = PgDumpEngine::prepare_custom_restore_input(&source, 7).await?;
        let spool_path = spool.path.clone();
        tokio::fs::write(&source, b"mutated source with a different size").await?;
        assert_eq!(tokio::fs::read(&spool_path).await?, b"archive");
        spool_path
    };
    assert!(
        !spool_path.exists(),
        "dropping the guard must remove the private archive"
    );

    let error = match PgDumpEngine::prepare_custom_restore_input(&source, 6).await {
        Ok(_) => return Err("an oversized custom restore was accepted".into()),
        Err(error) => error,
    };
    assert!(error.to_string().contains("exceeds the restore input limit"), "{error}");

    tokio::fs::remove_file(source).await?;
    Ok(())
}

#[test]
fn ensure_tool_available_rejects_missing_binary() {
    let err = PgDumpEngine::ensure_tool_available("db-pro-definitely-missing-tool-xyz").unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("not found on PATH"), "{msg}");
    assert!(msg.contains("Install PostgreSQL client tools"), "{msg}");
}

#[test]
fn ensure_tool_available_finds_common_unix_binary() {
    // `sh` is present on unix CI images; proves the PATH search path works.
    assert!(PgDumpEngine::ensure_tool_available("sh").is_ok());
}

/// #244 (E-2) asks for the argv shape to be asserted without a live server. This pins the
/// **chosen** behaviour (option (b) of the issue): the restore is not wrapped in a transaction,
/// so the app must say so on failure rather than silently implying an atomic restore.
#[test]
// cc-scan:allow HUGE_FUNCTION — argv-assertion test builds the full config inline; splitting fragments the scenario
fn restore_argv_has_no_transaction_boundary_and_is_documented_as_such() {
    let config = ConnectionConfig {
        name: "fixture".to_owned(),
        host: "127.0.0.1".to_owned(),
        port: 55432,
        database: "dbpro_fixture".to_owned(),
        username: "dbpro".to_owned(),
        driver: db_pro_core::domain::connection::DriverType::Postgres,
        // cc-scan:allow DUPLICATE_BLOCK — coincidental boilerplate, not a real clone
        ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: 500,
        color: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: false,
        mongo: None,
    };
    let plain = RestoreOptions {
        connection_id: "c1".to_owned(),
        input_path: "/tmp/dump.sql".to_owned(),
        format: BackupFormat::Plain,
        max_input_bytes: None,
    };
    let custom = RestoreOptions {
        connection_id: "c1".to_owned(),
        input_path: "/tmp/dump.dump".to_owned(),
        format: BackupFormat::Custom,
        max_input_bytes: None,
    };

    let pgpass_path = Path::new("/tmp/db-pro-pgpass-test");
    let psql_path = Path::new("/opt/postgresql/17/bin/psql");
    let pg_restore_path = Path::new("/opt/postgresql/17/bin/pg_restore");
    let plain_command = PgDumpEngine::restore_command(&plain, &config, pgpass_path, psql_path);
    let custom_command = PgDumpEngine::restore_command(&custom, &config, pgpass_path, pg_restore_path);
    assert_eq!(plain_command.as_std().get_program(), psql_path.as_os_str());
    assert_eq!(custom_command.as_std().get_program(), pg_restore_path.as_os_str());
    let plain_args = plain_command
        .as_std()
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let custom_args = custom_command
        .as_std()
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>();

    assert_eq!(plain_args.first().map(String::as_str), Some("-X"));
    assert!(!plain_args.iter().any(|arg| arg == "/tmp/dump.sql"), "{plain_args:?}");
    assert_eq!(custom_args.first().map(String::as_str), Some("/tmp/dump.dump"));
    for args in [&plain_args, &custom_args] {
        assert!(
            !args.iter().any(|arg| arg.contains("single-transaction")),
            "option (b) is chosen: the restore must not silently become transactional: {args:?}"
        );
        assert!(
            !args.iter().any(|arg| arg == "--exit-on-error"),
            "option (b) is chosen: no exit-on-error flag either: {args:?}"
        );
        assert!(args.windows(2).any(|pair| pair == ["-d", "dbpro_fixture"]), "{args:?}");
        assert!(
            !args.iter().any(|arg| arg.contains("pw")),
            "password must not appear in argv (it rides in PGPASSFILE instead): {args:?}"
        );
    }

    // #430: credentials go through a pgpass file, never the child's environment.
    let envs: Vec<(String, Option<String>)> = PgDumpEngine::restore_command(&plain, &config, pgpass_path, psql_path)
        .as_std()
        .get_envs()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect();
    assert_eq!(
        envs.iter()
            .find(|(key, _)| key == "PGPASSFILE")
            .and_then(|(_, v)| v.clone()),
        Some("/tmp/db-pro-pgpass-test".to_owned()),
        "PGPASSFILE must point at the pgpass file: {envs:?}"
    );
    assert!(
        !envs.iter().any(|(key, _)| key == "PGPASSWORD"),
        "PGPASSWORD must not reach the child environment: {envs:?}"
    );
}

#[tokio::test]
async fn unsafe_plain_restore_is_rejected_before_connection_setup() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("db-pro-unsafe-restore-{}.sql", uuid::Uuid::new_v4()));
    tokio::fs::write(&path, b"\\! touch /tmp/db-pro-should-not-run\n").await?;
    let config = ConnectionConfig {
        name: "fixture".to_owned(),
        host: "127.0.0.1".to_owned(),
        port: 1,
        database: "dbpro_fixture".to_owned(),
        username: "dbpro".to_owned(),
        driver: db_pro_core::domain::connection::DriverType::Postgres,
        ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 100,
        max_rows: 500,
        color: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: false,
        mongo: None,
    };
    let options = RestoreOptions {
        connection_id: "c1".to_owned(),
        input_path: path.to_string_lossy().into_owned(),
        format: BackupFormat::Plain,
        max_input_bytes: None,
    };

    let error = PgDumpEngine::new(config)
        .restore(&options, "unused")
        .await
        .expect_err("unsafe plain restore must be rejected");
    assert!(matches!(error, DbError::Validation(message) if message.contains("psql meta-command")));
    tokio::fs::remove_file(path).await?;
    Ok(())
}

#[test]
fn backup_staging_path_is_unpredictable_sibling() {
    let output = Path::new("/tmp/dumps/nightly.dump");
    let first = PgDumpEngine::backup_staging_path(output);
    let second = PgDumpEngine::backup_staging_path(output);

    assert_ne!(first, second, "each run must pick a fresh name");
    assert_eq!(
        first.parent(),
        output.parent(),
        "staging must share the destination directory"
    );
    assert_ne!(first, output, "pg_dump must never see the caller-visible path");
    assert!(
        first.file_name().unwrap().to_string_lossy().contains("pgdump-tmp"),
        "staging name must be recognizable for cleanup: {}",
        first.display()
    );
}

#[tokio::test]
async fn pgpass_file_is_owner_only_and_removed_on_drop() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt as _;

    let config = ConnectionConfig {
        name: "fixture".to_owned(),
        host: "db.internal".to_owned(),
        port: 5432,
        database: "dbpro:fixture".to_owned(),
        username: "dbpro".to_owned(),
        driver: db_pro_core::domain::connection::DriverType::Postgres,
        ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: 500,
        color: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: false,
        mongo: None,
    };

    let path = {
        let guard = PgPassFile::create(&config, "p\\a:ss").await?;
        let contents = tokio::fs::read_to_string(&guard.path).await?;
        assert_eq!(
            contents, "db.internal:5432:dbpro\\:fixture:dbpro:p\\\\a\\:ss\n",
            "pgpass fields must backslash-escape `:` and `\\`: {contents}"
        );
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(&guard.path)?.permissions().mode() & 0o777,
            0o600,
            "libpq rejects pgpass files others can read"
        );
        guard.path.clone()
    };
    assert!(!path.exists(), "drop must remove the credential file");
    Ok(())
}

#[tokio::test]
async fn external_command_timeout_returns_query_timeout() {
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 1"]);

    let error = PgDumpEngine::run_command(&mut command, 50, "test command")
        .await
        .expect_err("a sleeping command must exceed the test timeout");

    assert!(matches!(error, DbError::QueryTimeout { timeout_ms: 50 }));
}

#[tokio::test]
async fn backup_output_reservation_rejects_existing_file() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("db-pro-pg-backup-{}.dump", uuid::Uuid::new_v4()));
    tokio::fs::write(&path, b"existing backup").await?;

    let error = match PgDumpEngine::reserve_backup_output(&path).await {
        Ok(()) => return Err("existing backup output was reserved".into()),
        Err(error) => error,
    };

    assert!(matches!(error, DbError::Validation(message) if message.contains("already exists")));
    tokio::fs::remove_file(path).await?;
    Ok(())
}

#[test]
fn failed_pgpass_write_removes_the_partial_file() {
    // #483: when write_all fails, `create` returns before the `PgPassFile` guard exists, so
    // the credential file the OpenOptions call already made must be unlinked here.
    struct Failing;
    impl std::io::Write for Failing {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "disk full"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let path = std::env::temp_dir().join(format!("db-pro-pgpass-test-{}", uuid::Uuid::new_v4()));
    std::fs::write(&path, b"").expect("fixture file");
    assert!(path.exists());

    let error = write_pgpass(Failing, &path, b"h:5432:d:u:p\n").expect_err("failing sink must error");
    assert!(matches!(error, DbError::Internal(_)), "{error:?}");
    assert!(!path.exists(), "partial credential file must be removed");
}

#[test]
fn successful_pgpass_write_leaves_file_for_guard() {
    let path = std::env::temp_dir().join(format!("db-pro-pgpass-test-{}", uuid::Uuid::new_v4()));
    let file = std::fs::File::create(&path).expect("fixture file");

    write_pgpass(file, &path, b"h:5432:d:u:p\n").expect("write succeeds");
    assert_eq!(std::fs::read(&path).expect("read back"), b"h:5432:d:u:p\n");
    std::fs::remove_file(path).expect("cleanup fixture");
}
