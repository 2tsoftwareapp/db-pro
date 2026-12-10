use super::*;

#[test]
fn capabilities_gate_truncate_and_cascade_per_driver() {
    let pg = table_mutation_capabilities("postgresql");
    assert!(pg.truncate);
    assert!(pg.cascade);

    let sqlite = table_mutation_capabilities("sqlite");
    assert!(!sqlite.truncate);
    assert!(!sqlite.cascade);

    let mysql = table_mutation_capabilities("mysql");
    assert!(mysql.truncate);
    assert!(!mysql.cascade);

    let oracle = table_mutation_capabilities("oracle");
    assert!(oracle.truncate);
    assert!(!oracle.cascade);
}

#[test]
fn sqlite_rejects_truncate_and_supports_empty_table() {
    let err = generate_table_sql(
        "sqlite",
        "main",
        "orders",
        &["id", "total"],
        &["id"],
        TableSqlTemplateKind::Truncate,
    )
    .expect_err("SQLite must reject TRUNCATE");
    assert!(err.contains("TRUNCATE TABLE"));

    let empty = generate_table_sql(
        "sqlite",
        "main",
        "orders",
        &["id", "total"],
        &["id"],
        TableSqlTemplateKind::Empty,
    )
    .expect("empty SQL");
    assert_eq!(empty, "DELETE FROM \"main\".\"orders\";");
}

#[test]
fn select_insert_update_delete_quote_identifiers_across_dialects() {
    let pg_select = generate_table_sql(
        "postgres",
        "public",
        "order items",
        &["id", "unit price"],
        &["id"],
        TableSqlTemplateKind::Select,
    )
    .unwrap();
    assert_eq!(
        pg_select,
        "SELECT \"id\", \"unit price\"\nFROM \"public\".\"order items\"\nLIMIT 100;"
    );

    let oracle_select = generate_table_sql(
        "oracle",
        "APP",
        "ORDERS",
        &["ID"],
        &["ID"],
        TableSqlTemplateKind::Select,
    )
    .unwrap();
    assert!(oracle_select.contains("FETCH FIRST 100 ROWS ONLY;"));

    let mssql_select = generate_table_sql(
        "sqlserver",
        "dbo",
        "orders",
        &["id"],
        &["id"],
        TableSqlTemplateKind::Select,
    )
    .unwrap();
    assert_eq!(mssql_select, "SELECT TOP 100 [id]\nFROM [dbo].[orders];");

    let mysql_insert = generate_table_sql(
        "mysql",
        "shop",
        "orders",
        &["id", "status"],
        &["id"],
        TableSqlTemplateKind::Insert,
    )
    .unwrap();
    assert_eq!(
        mysql_insert,
        "INSERT INTO `shop`.`orders` (`id`, `status`)\nVALUES (:id, :status);"
    );

    let pg_update = generate_table_sql(
        "postgres",
        "public",
        "orders",
        &["id", "status", "total"],
        &["id"],
        TableSqlTemplateKind::Update,
    )
    .unwrap();
    assert_eq!(
        pg_update,
        "UPDATE \"public\".\"orders\"\nSET \"status\" = :status,\n    \"total\" = :total\nWHERE \"id\" = :id;"
    );

    let pg_delete = generate_table_sql(
        "postgres",
        "public",
        "orders",
        &["id", "status"],
        &["id"],
        TableSqlTemplateKind::Delete,
    )
    .unwrap();
    assert_eq!(pg_delete, "DELETE FROM \"public\".\"orders\"\nWHERE \"id\" = :id;");
}

#[test]
fn rename_handles_sqlserver_and_standard_dialects() {
    let pg = generate_table_sql("postgres", "public", "orders", &[], &[], TableSqlTemplateKind::Rename).unwrap();
    assert_eq!(pg, "ALTER TABLE \"public\".\"orders\" RENAME TO \"orders_renamed\";");

    let mssql = generate_table_sql("sqlserver", "dbo", "orders", &[], &[], TableSqlTemplateKind::Rename).unwrap();
    assert_eq!(mssql, "EXEC sp_rename N'dbo.orders', N'orders_renamed';");
}

#[test]
fn structure_formatters_emit_clean_tsv_and_markdown() {
    let cols = [
        TableStructureColumnRef {
            name: "id",
            data_type: "INTEGER",
            nullable: false,
            is_primary_key: true,
            is_foreign_key: false,
        },
        TableStructureColumnRef {
            name: "customer_id",
            data_type: "INTEGER",
            nullable: false,
            is_primary_key: false,
            is_foreign_key: true,
        },
        TableStructureColumnRef {
            name: "note",
            data_type: "TEXT",
            nullable: true,
            is_primary_key: false,
            is_foreign_key: false,
        },
    ];
    let tsv = format_table_structure_tsv("main", "orders", &cols);
    assert!(tsv.starts_with("table\tcolumn\ttype\tnullable\tkey\n"));
    assert!(tsv.contains("main.orders\tid\tINTEGER\tNO\tPK"));
    assert!(tsv.contains("main.orders\tcustomer_id\tINTEGER\tNO\tFK"));
    assert!(tsv.contains("main.orders\tnote\tTEXT\tYES\t"));

    let md = format_table_structure_markdown("main", "orders", &cols);
    assert!(md.starts_with("### `main.orders`\n\n| Column | Type | Nullable | Key |"));
    assert!(md.contains("| id | `INTEGER` | NO | PK |"));
    assert!(md.contains("| customer_id | `INTEGER` | NO | FK |"));
}

#[test]
fn maintenance_and_drop_index_are_capability_gated_and_quoted() {
    assert_eq!(
        generate_table_maintenance_sql("postgres", "public", "orders", TableMaintenanceKind::VacuumAnalyze).unwrap(),
        "VACUUM ANALYZE \"public\".\"orders\";"
    );
    assert_eq!(
        generate_table_maintenance_sql("sqlite", "main", "orders", TableMaintenanceKind::Vacuum).unwrap(),
        "VACUUM;"
    );
    assert!(generate_table_maintenance_sql("sqlite", "main", "orders", TableMaintenanceKind::Optimize).is_err());
    assert_eq!(
        generate_table_maintenance_sql("mysql", "shop", "orders", TableMaintenanceKind::Optimize).unwrap(),
        "OPTIMIZE TABLE `shop`.`orders`;"
    );
    assert_eq!(
        generate_table_maintenance_sql("mysql", "shop", "orders", TableMaintenanceKind::SetAutoIncrement).unwrap(),
        "ALTER TABLE `shop`.`orders` AUTO_INCREMENT = 1;"
    );
    assert_eq!(
        generate_drop_index_sql("postgres", "public", "orders", "idx_orders_status"),
        "DROP INDEX \"public\".\"idx_orders_status\";"
    );
    assert_eq!(
        generate_drop_index_sql("mysql", "shop", "orders", "idx_orders_status"),
        "DROP INDEX `idx_orders_status` ON `shop`.`orders`;"
    );
}
