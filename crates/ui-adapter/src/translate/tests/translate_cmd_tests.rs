use super::*;

#[test]
fn mongodb_uri_userinfo_becomes_separate_secret() {
    let draft = UiConnectionDraft {
        name: "Mongo".into(),
        database: "app".into(),
        driver: UiDriver::MongoDb,
        mongo_uri: "mongodb+srv://alice:p%40ss@cluster.example.com/app".into(),
        ..Default::default()
    };
    let (config, password) = draft_to_domain(draft).expect("MongoDB draft");
    assert_eq!(config.mongo.unwrap().uri, "mongodb+srv://cluster.example.com/app");
    assert_eq!(config.username, "alice");
    assert_eq!(password, "p@ss");
}

#[test]
fn mongodb_uri_and_field_credential_mismatch_is_rejected() {
    let draft = UiConnectionDraft {
        name: "Mongo".into(),
        database: "app".into(),
        driver: UiDriver::MongoDb,
        mongo_uri: "mongodb://alice:first@localhost/app".into(),
        password: "second".into(),
        ..Default::default()
    };
    assert!(draft_to_domain(draft).is_none());
}

fn tunneled_draft(driver: UiDriver) -> UiConnectionDraft {
    UiConnectionDraft {
        name: "tunnel regression".into(),
        driver,
        host: "database.internal".into(),
        port: "3306".into(),
        database: "app".into(),
        username: "app".into(),
        password: "database-secret".into(),
        ssh_tunnel_enabled: true,
        ssh_host: "bastion.example".into(),
        ssh_port: "2222".into(),
        ssh_user: "deploy".into(),
        ssh_private_key: "/tmp/key".into(),
        ..Default::default()
    }
}

#[test]
fn mysql_test_create_and_update_preserve_tunnel_intent() {
    let draft = tunneled_draft(UiDriver::Mysql);
    let request_id = RequestId(71);
    for command in [
        UiCommand::TestConnection {
            request_id,
            connection_id: Some("saved".into()),
            draft: draft.clone(),
        },
        UiCommand::CreateConnection {
            request_id,
            draft: draft.clone(),
        },
        UiCommand::UpdateConnection {
            request_id,
            connection_id: "saved".into(),
            draft,
        },
    ] {
        let config = match translate_command(command).expect("translated connection command") {
            RuntimeCommand::TestConnection { config, .. }
            | RuntimeCommand::CreateConnection { config, .. }
            | RuntimeCommand::UpdateConnection { config, .. } => config,
            _ => panic!("unexpected command family"),
        };
        assert!(config.validate().is_ok());
        let tunnel = config.ssh_tunnel.expect("MySQL must not silently connect directly");
        assert_eq!(tunnel.host, "bastion.example");
        assert_eq!(tunnel.port, 2222);
        assert_eq!(tunnel.user, "deploy");
        assert_eq!(config.host, "database.internal");
    }
}

#[test]
fn sqlserver_tunnel_reaches_explicit_domain_rejection_instead_of_direct_connect() {
    let draft = tunneled_draft(UiDriver::SqlServer);
    let request_id = RequestId(72);
    for command in [
        UiCommand::TestConnection {
            request_id,
            connection_id: Some("saved".into()),
            draft: draft.clone(),
        },
        UiCommand::CreateConnection {
            request_id,
            draft: draft.clone(),
        },
        UiCommand::UpdateConnection {
            request_id,
            connection_id: "saved".into(),
            draft,
        },
    ] {
        let config = match translate_command(command).expect("translated connection command") {
            RuntimeCommand::TestConnection { config, .. }
            | RuntimeCommand::CreateConnection { config, .. }
            | RuntimeCommand::UpdateConnection { config, .. } => config,
            _ => panic!("unexpected command family"),
        };
        assert!(config.ssh_tunnel.is_some());
        let errors = config.validate().expect_err("SQL Server SSH is unsupported");
        assert!(errors.iter().any(|error| error.field == "ssh_tunnel"));
    }
}

#[test]
fn disabled_network_tunnel_remains_direct() {
    for driver in [UiDriver::Postgres, UiDriver::Mysql, UiDriver::SqlServer] {
        let mut draft = tunneled_draft(driver);
        draft.ssh_tunnel_enabled = false;
        draft.ssh_port = "unused invalid port".into();
        let (config, _) = draft_to_domain(draft).unwrap();
        assert!(config.ssh_tunnel.is_none());
        assert!(config.validate().is_ok());
    }
}

/// #587: INSERT and DELETE values must use their declared column types instead
/// of content sniffing, so a TEXT key holding a UUID stays text.
#[test]
fn table_mutations_type_pk_and_insert_values_587() {
    use db_pro_core::application::TableDataMutation;
    use db_pro_core::domain::query::CellValue;

    let delete = map_table_mutation(UiTableMutation::Delete {
        pk_columns: vec!["external_id".to_owned()],
        pk_values: vec![UiCell::Text("2f1c0a52-3d8f-4c1a-9a2f-2f9d0c7b1e11".to_owned())],
        pk_data_types: vec!["text".to_owned()],
    })
    .expect("delete maps");
    let TableDataMutation::Delete { pk_values, .. } = delete else {
        panic!("expected delete");
    };
    assert_eq!(
        pk_values[0],
        CellValue::Text("2f1c0a52-3d8f-4c1a-9a2f-2f9d0c7b1e11".to_owned()),
        "text PK must not be sniffed into a UUID"
    );

    let insert = map_table_mutation(UiTableMutation::Insert {
        columns: vec!["amount".to_owned(), "note".to_owned()],
        data_types: vec!["numeric".to_owned(), "text".to_owned()],
        values: vec![
            UiCell::Number("1234567890.123456789".to_owned()),
            UiCell::Text("kept as text".to_owned()),
        ],
    })
    .expect("insert maps");
    let TableDataMutation::Insert { values, .. } = insert else {
        panic!("expected insert");
    };
    assert_eq!(
        values[0],
        CellValue::Decimal("1234567890.123456789".to_owned()),
        "numeric keeps full precision"
    );
    assert_eq!(values[1], CellValue::Text("kept as text".to_owned()));

    // A caller without types keeps the historical content-based inference.
    let untyped = map_table_mutation(UiTableMutation::Insert {
        columns: vec!["copied".to_owned()],
        data_types: Vec::new(),
        values: vec![UiCell::Number("42".to_owned())],
    })
    .expect("insert maps");
    let TableDataMutation::Insert { values, .. } = untyped else {
        panic!("expected insert");
    };
    assert_eq!(values[0], CellValue::Int64(42));
}

#[test]
fn table_update_maps_original_values_with_declared_types() {
    use db_pro_core::application::TableDataMutation;
    use db_pro_core::domain::query::CellValue;

    let update = map_table_mutation(UiTableMutation::Update {
        columns: vec!["payload".to_owned()],
        data_types: vec!["JSON".to_owned()],
        values: vec![UiCell::Json("{\"new\":true}".to_owned())],
        original_values: vec![UiCell::Json("{\"old\":true}".to_owned())],
        pk_columns: vec!["id".to_owned()],
        pk_values: vec![UiCell::Number("7".to_owned())],
        pk_data_types: vec!["integer".to_owned()],
    })
    .expect("update maps");

    let TableDataMutation::Update {
        data_types,
        values,
        original_values,
        pk_values,
        ..
    } = update
    else {
        panic!("expected update");
    };
    assert_eq!(data_types, ["JSON"]);
    assert_eq!(values, [CellValue::Text("{\"new\":true}".to_owned())]);
    assert_eq!(original_values, [CellValue::Text("{\"old\":true}".to_owned())]);
    assert_eq!(pk_values, [CellValue::Int64(7)]);
}

#[test]
fn an_export_keeps_its_rows_options_and_leave_to_replace() {
    use db_pro_core::application::result_export::ExportFormat;
    use db_pro_core::application::result_writer::ExportSettings;
    use db_pro_core::application::sql_builder::SortDir;
    use db_pro_core::application::ExportSource;
    use db_pro_core::domain::connection::DriverType;

    let settings = ExportSettings::new(ExportFormat::Json, "orders", DriverType::Postgres);
    let command = map_export_command(UiCommand::ExportRows {
        request_id: RequestId(9),
        connection_id: "shop".into(),
        source: UiExportSource::Table {
            schema: "public".into(),
            table: "orders".into(),
            condition: None,
            sorts: vec![UiTableDataSort {
                column: "id".into(),
                descending: true,
            }],
        },
        settings: Box::new(settings.clone()),
        path: "/tmp/orders.json".into(),
        replace: true,
    });
    let Some(RuntimeCommand::ExportRows {
        source: ExportSource::Table { table, sorts, .. },
        settings: sent,
        replace,
        ..
    }) = command
    else {
        panic!("an export command");
    };
    assert_eq!(table, "orders");
    assert_eq!((sorts[0].column.as_str(), &sorts[0].direction), ("id", &SortDir::Desc));
    assert_eq!(*sent, settings);
    assert!(replace);

    let stop = map_export_command(UiCommand::CancelExport {
        request_id: RequestId(9),
    });
    assert!(matches!(stop, Some(RuntimeCommand::CancelOperation { request_id }) if request_id.0 == 9));
}

#[test]
fn duckdb_file_draft_accepts_blank_port_and_ignores_network_secrets() {
    let draft = UiConnectionDraft {
        driver: UiDriver::DuckDb,
        database: "local.duckdb".into(),
        password: "unused".into(),
        ssh_tunnel_enabled: true,
        ..Default::default()
    };
    let (config, password) = draft_to_domain(draft).expect("DuckDB accepts a file path");
    assert_eq!(config.port, 0);
    assert!(config.ssh_tunnel.is_none());
    assert!(password.is_empty());
}

#[test]
fn connection_color_is_mapped_to_profile() {
    let draft = UiConnectionDraft {
        driver: UiDriver::Sqlite,
        tags: "work, db-pro:color:teal".into(),
        ..Default::default()
    };
    let (config, _) = draft_to_domain(draft).unwrap();
    assert_eq!(config.color.as_deref(), Some("teal"));
}
