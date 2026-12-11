use db_pro_core::domain::backup::{BackupFormat, BackupOptions, RestoreOptions};
use db_pro_core::domain::connection::{ConnectionConfig, DriverType, SslMode};
use db_pro_core::domain::query::CellValue;
use db_pro_core::ports::{BackupEngine, DbConnector};
use db_pro_infrastructure::backup::pg_dump::PgDumpEngine;
use db_pro_infrastructure::postgres::connector::PostgresConnector;

fn fixture() -> Option<(ConnectionConfig, String)> {
    let required = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    Some((
        ConnectionConfig {
            name: "custom-restore-runtime".to_owned(),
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

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL 17 fixture and pg_dump/pg_restore 17.12+, 18.7+, or 19+ on PATH"]
async fn custom_restore_round_trips_typed_values_through_pg_restore() -> Result<(), Box<dyn std::error::Error>> {
    let Some((config, password)) = fixture() else {
        eprintln!("skipping custom restore runtime: DB_PRO_TEST_PG_* fixture is not configured");
        return Ok(());
    };
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let table = format!("dbpro_custom_restore_{suffix}");
    let archive = std::env::temp_dir().join(format!("db-pro-custom-restore-{suffix}.dump"));
    let engine = PgDumpEngine::new(config.clone());
    let connector = PostgresConnector::new();
    let handle = connector.connect(&config, &password).await?;

    let result = async {
        connector
            .execute(
                &handle,
                &format!(
                    "CREATE TABLE public.{table} (id integer PRIMARY KEY, note text, amount numeric(20,4), payload bytea)"
                ),
                &[],
            )
            .await?;
        connector
            .execute(
                &handle,
                &format!(
                    "INSERT INTO public.{table} VALUES (1, 'custom restore', 12345.6789, decode('00ff', 'hex'))"
                ),
                &[],
            )
            .await?;
        engine
            .backup(
                &BackupOptions {
                    connection_id: "custom-restore-runtime".to_owned(),
                    output_path: archive.to_string_lossy().into_owned(),
                    format: BackupFormat::Custom,
                    schemas: Vec::new(),
                    tables: vec![table.clone()],
                },
                &password,
            )
            .await?;
        assert!(tokio::fs::metadata(&archive).await?.len() > 0);
        connector
            .execute(&handle, &format!("DROP TABLE public.{table}"), &[])
            .await?;
        engine
            .restore(
                &RestoreOptions {
                    connection_id: "custom-restore-runtime".to_owned(),
                    input_path: archive.to_string_lossy().into_owned(),
                    format: BackupFormat::Custom,
                    max_input_bytes: None,
                },
                &password,
            )
            .await?;
        let restored = connector
            .query(
                &handle,
                &format!(
                    "SELECT id, note, amount::text, encode(payload, 'hex') FROM public.{table}"
                ),
                &[],
            )
            .await?;
        assert_eq!(restored.rows.len(), 1);
        assert!(matches!(restored.rows[0].0[0], CellValue::Int64(1)));
        assert!(matches!(&restored.rows[0].0[1], CellValue::Text(note) if note == "custom restore"));
        assert!(matches!(&restored.rows[0].0[2], CellValue::Text(amount) if amount == "12345.6789"));
        assert!(matches!(&restored.rows[0].0[3], CellValue::Text(payload) if payload == "00ff"));
        Ok::<(), Box<dyn std::error::Error>>(())
    }
    .await;

    let cleanup = connector
        .execute(&handle, &format!("DROP TABLE IF EXISTS public.{table}"), &[])
        .await;
    connector.disconnect(&handle).await?;
    tokio::fs::remove_file(&archive).await.ok();
    cleanup?;
    result
}
