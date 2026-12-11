use std::path::PathBuf;

use db_pro_core::domain::backup::{BackupFormat, RestoreOptions};
use db_pro_core::domain::connection::{ConnectionConfig, DriverType, SslMode};
use db_pro_core::domain::query::CellValue;
use db_pro_core::ports::{BackupEngine, DbConnector};
use db_pro_infrastructure::backup::pg_dump::PgDumpEngine;
use db_pro_infrastructure::postgres::connector::PostgresConnector;

fn fixture() -> Option<(ConnectionConfig, String)> {
    let required = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    Some((
        ConnectionConfig {
            name: "plain-restore-security".to_owned(),
            host: required("DB_PRO_TEST_PG_HOST")?,
            port: required("DB_PRO_TEST_PG_PORT")?.parse().expect("valid PostgreSQL port"),
            database: required("DB_PRO_TEST_PG_DATABASE")?,
            username: required("DB_PRO_TEST_PG_USERNAME")?,
            driver: DriverType::Postgres,
            ssl_mode: SslMode::Disable,
            ssh_tunnel: None,
            ssh_profile_id: None,
            ssl_root_cert_path: None,
            ssl_client_cert_path: None,
            ssl_client_key_path: None,
            query_timeout_ms: 30_000,
            max_rows: 100,
            color: None,
            tags: Vec::new(),
            group: None,
            favorite: false,
            environment: Default::default(),
            readonly: false,
            create_if_missing: false,
            mongo: None,
        },
        required("DB_PRO_TEST_PG_PASSWORD")?,
    ))
}

fn shell_quote(path: &std::path::Path) -> String {
    let escaped = path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`");
    format!("\"{escaped}\"")
}

#[test]
fn shell_quote_escapes_paths_used_by_canary_commands() {
    let path = std::path::Path::new(r#"/tmp/a b"$`\c"#);
    assert_eq!(shell_quote(path), r#""/tmp/a b\"\$\`\\c""#);
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL 17 fixture and psql 17.11+, 18.6+, or 19+ on PATH"]
async fn plain_restore_blocks_client_commands_without_breaking_copy_data() -> Result<(), Box<dyn std::error::Error>> {
    let Some((config, password)) = fixture() else {
        eprintln!("skipping plain restore security: DB_PRO_TEST_PG_* fixture is not configured");
        return Ok(());
    };
    let canary_dir = PathBuf::from(
        std::env::var_os("DB_PRO_TEST_CANARY_DIR")
            .expect("DB_PRO_TEST_CANARY_DIR must name a shared temporary directory"),
    );
    tokio::fs::create_dir_all(&canary_dir).await?;
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let table = format!("dbpro_plain_restore_{suffix}");
    let normal_path = std::env::temp_dir().join(format!("db-pro-normal-restore-{suffix}.sql"));
    let attack_path = std::env::temp_dir().join(format!("db-pro-attack-restore-{suffix}.sql"));
    let direct_path = std::env::temp_dir().join(format!("db-pro-direct-attack-{suffix}.sql"));
    let failed_copy_path = std::env::temp_dir().join(format!("db-pro-failed-copy-{suffix}.sql"));
    let shell_canary = canary_dir.join(format!("shell-{suffix}"));
    let copy_canary = canary_dir.join(format!("copy-{suffix}"));
    let failed_copy_canary = canary_dir.join(format!("failed-copy-{suffix}"));
    let engine = PgDumpEngine::new(config.clone());
    let connector = PostgresConnector::new();
    let handle = connector.connect(&config, &password).await?;

    let result = async {
        tokio::fs::write(
            &normal_path,
            format!(
                "CREATE TABLE public.{table} (id integer PRIMARY KEY, note text);\n\
                 COPY public.{table} (id, note) FROM stdin;\n\
                 1\t\\\\!\n\
                 2\t\\\\copy public.{table} FROM PROGRAM 'literal data'\n\
                 \\.\n"
            ),
        )
        .await?;
        engine
            .restore(
                &RestoreOptions {
                    connection_id: "plain-restore-security".to_owned(),
                    input_path: normal_path.to_string_lossy().into_owned(),
                    format: BackupFormat::Plain,
                    max_input_bytes: None,
                },
                &password,
            )
            .await?;
        let restored = connector
            .query(&handle, &format!("SELECT id, note FROM public.{table} ORDER BY id"), &[])
            .await?;
        assert_eq!(restored.rows.len(), 2);
        assert!(matches!(restored.rows[0].0[0], CellValue::Int64(1)));
        assert!(matches!(&restored.rows[0].0[1], CellValue::Text(note) if note == "\\!"));
        assert!(matches!(restored.rows[1].0[0], CellValue::Int64(2)));
        assert!(matches!(&restored.rows[1].0[1], CellValue::Text(note) if note == &format!("\\copy public.{table} FROM PROGRAM 'literal data'")));

        tokio::fs::write(
            &direct_path,
            format!("\\copy public.{table} TO PROGRAM 'touch {}'\n", shell_quote(&copy_canary)),
        )
        .await?;
        let error = engine
            .restore(
                &RestoreOptions {
                    connection_id: "plain-restore-security".to_owned(),
                    input_path: direct_path.to_string_lossy().into_owned(),
                    format: BackupFormat::Plain,
                    max_input_bytes: None,
                },
                &password,
            )
            .await
            .expect_err("direct COPY PROGRAM must be rejected before psql starts");
        assert!(error.to_string().contains("psql meta-command"), "{error}");
        assert!(!copy_canary.exists());

        tokio::fs::write(
            &failed_copy_path,
            format!(
                "COPY public.{table}_missing FROM stdin;\n\\unrestrict `touch {}`\n\\.\nSELECT 1;\n",
                shell_quote(&failed_copy_canary)
            ),
        )
        .await?;
        engine
            .restore(
                &RestoreOptions {
                    connection_id: "plain-restore-security".to_owned(),
                    input_path: failed_copy_path.to_string_lossy().into_owned(),
                    format: BackupFormat::Plain,
                    max_input_bytes: None,
                },
                &password,
            )
            .await
            .expect("patched psql must discard inline data after a failed COPY");
        assert!(
            !failed_copy_canary.exists(),
            "failed COPY data was reparsed as an unrestricted psql command"
        );

        tokio::fs::write(
            &attack_path,
            format!(
                "DO $$ BEGIN EXECUTE 'SET standard_conforming_strings = off'; END $$;\n\
                 SELECT 'backslash \\'';\n\
                 \\! touch {}\n\
                 ';\n\
                 SELECT set_config('standard_conforming_strings', 'off', false);\n\
                 SELECT 'backslash \\'';\n\
                 \\! touch {}\n\
                 ';\n",
                shell_quote(&shell_canary),
                shell_quote(&shell_canary)
            ),
        )
        .await?;
        engine
            .restore(
                &RestoreOptions {
                    connection_id: "plain-restore-security".to_owned(),
                    input_path: attack_path.to_string_lossy().into_owned(),
                    format: BackupFormat::Plain,
                    max_input_bytes: None,
                },
                &password,
            )
            .await
            .expect("restricted-mode errors do not enable ON_ERROR_STOP");
        assert!(!shell_canary.exists(), "restricted psql executed a shell command");
        Ok::<(), Box<dyn std::error::Error>>(())
    }
    .await;

    let cleanup = connector
        .execute(&handle, &format!("DROP TABLE IF EXISTS public.{table}"), &[])
        .await;
    connector.disconnect(&handle).await?;
    tokio::fs::remove_file(&normal_path).await.ok();
    tokio::fs::remove_file(&attack_path).await.ok();
    tokio::fs::remove_file(&direct_path).await.ok();
    tokio::fs::remove_file(&failed_copy_path).await.ok();
    tokio::fs::remove_file(&shell_canary).await.ok();
    tokio::fs::remove_file(&copy_canary).await.ok();
    tokio::fs::remove_file(&failed_copy_canary).await.ok();
    cleanup?;
    result
}
