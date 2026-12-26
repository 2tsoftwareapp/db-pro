use super::{DataCapabilities, DatabaseCapabilities, FeatureCapabilities, QueryCapabilities, SchemaCapabilities};
use crate::domain::connection::DriverType;

impl DatabaseCapabilities {
    /// Returns the capabilities for the given driver type.
    pub fn for_driver(driver: DriverType) -> Self {
        match driver {
            DriverType::Postgres => Self::postgres(),
            DriverType::SQLite => Self::sqlite(),
            DriverType::Mysql => Self::mysql(),
            DriverType::SqlServer => Self::sql_server(),
            DriverType::Oracle => Self::oracle(),
            DriverType::MongoDb => Self::mongodb(),
            DriverType::DuckDb => Self::duckdb(),
        }
    }

    /// DuckDB (embedded/file analytics engine).
    pub fn duckdb() -> Self {
        Self {
            driver: DriverType::DuckDb,
            query: Self::duckdb_query(),
            schema: Self::duckdb_schema(),
            data: Self::duckdb_data(),
            features: Self::duckdb_features(),
        }
    }

    fn duckdb_query() -> QueryCapabilities {
        QueryCapabilities {
            multi_statement: true,
            explain: true,
            cancel: true,
            parameters: true,
            numbered_parameters: false,
            positional_parameters: true,
            ilike: true,
            glob: true,
            max_rows_limit: None,
        }
    }

    fn duckdb_schema() -> SchemaCapabilities {
        SchemaCapabilities {
            schemas: true,
            alter_column_type: false,
            add_column: true,
            drop_column: true,
            rename_column: true,
            transactional_ddl: true,
            foreign_keys: true,
            indexes: true,
            triggers: false,
            trigger_enable_disable: false,
            views: true,
            functions: false,
            sequences: true,
            enum_types: true,
            rename_objects: false,
            routine_debug: false,
        }
    }

    fn duckdb_data() -> DataCapabilities {
        DataCapabilities {
            insert: true,
            update: true,
            delete: true,
            composite_pk: true,
            no_pk_tables: true,
            json_type: true,
            uuid_type: true,
            blob_type: true,
            array_types: true,
            generated_columns: true,
        }
    }

    fn duckdb_features() -> FeatureCapabilities {
        FeatureCapabilities {
            server_sessions: false,
            partitions: false,
            tablespaces: false,
            object_dependencies: false,
            ssh_tunnel: false,
            backup: false,
            schema_diff: false,
            data_diff: false,
        }
    }

    pub fn mongodb() -> Self {
        Self {
            driver: DriverType::MongoDb,
            query: QueryCapabilities::default(),
            schema: SchemaCapabilities::default(),
            data: DataCapabilities::default(),
            features: FeatureCapabilities::default(),
        }
    }

    pub fn oracle() -> Self {
        Self {
            driver: DriverType::Oracle,
            query: Self::oracle_query(),
            schema: Self::oracle_schema(),
            data: Self::oracle_data(),
            features: Self::oracle_features(),
        }
    }

    fn oracle_query() -> QueryCapabilities {
        QueryCapabilities {
            multi_statement: false,
            explain: false,
            cancel: false,
            parameters: true,
            numbered_parameters: true,
            positional_parameters: false,
            ilike: false,
            glob: false,
            max_rows_limit: None,
        }
    }

    fn oracle_schema() -> SchemaCapabilities {
        SchemaCapabilities {
            // Oracle query schema selection uses ALL_TABLES and CURRENT_SCHEMA.
            schemas: true,
            alter_column_type: false,
            add_column: false,
            drop_column: false,
            rename_column: false,
            transactional_ddl: false,
            foreign_keys: false,
            indexes: false,
            triggers: false,
            trigger_enable_disable: false,
            views: false,
            functions: false,
            sequences: false,
            enum_types: false,
            rename_objects: false,
            routine_debug: false,
        }
    }

    fn oracle_data() -> DataCapabilities {
        DataCapabilities {
            insert: true,
            update: true,
            delete: true,
            composite_pk: false,
            no_pk_tables: false,
            json_type: false,
            uuid_type: false,
            blob_type: false,
            array_types: false,
            generated_columns: false,
        }
    }

    fn oracle_features() -> FeatureCapabilities {
        FeatureCapabilities {
            server_sessions: false,
            partitions: false,
            tablespaces: false,
            object_dependencies: false,
            ssh_tunnel: false,
            backup: false,
            schema_diff: false,
            data_diff: false,
        }
    }

    pub fn postgres() -> Self {
        Self {
            driver: DriverType::Postgres,
            query: Self::postgres_query(),
            schema: Self::postgres_schema(),
            data: Self::postgres_data(),
            features: Self::postgres_features(),
        }
    }

    fn postgres_query() -> QueryCapabilities {
        QueryCapabilities {
            multi_statement: true,
            explain: true,
            // `PostgresConnector::query` records `pg_backend_pid()` for the
            // fetch, and `cancel` calls `pg_cancel_backend` while that guard lives.
            cancel: true,
            parameters: true,
            numbered_parameters: true,
            positional_parameters: false,
            ilike: true,
            glob: false,
            max_rows_limit: None,
        }
    }

    fn postgres_schema() -> SchemaCapabilities {
        SchemaCapabilities {
            schemas: true,
            alter_column_type: true,
            add_column: true,
            drop_column: true,
            rename_column: true,
            transactional_ddl: true,
            foreign_keys: true,
            indexes: true,
            triggers: true,
            trigger_enable_disable: true,
            views: true,
            functions: true,
            sequences: true,
            enum_types: true,
            rename_objects: true,
            // PostgreSQL *could* have it, but only when the server has `plugin_debugger`
            // installed and preloaded — a live-probe answer, never a preset claim (#252).
            routine_debug: false,
        }
    }

    fn postgres_data() -> DataCapabilities {
        DataCapabilities {
            insert: true,
            update: true,
            delete: true,
            composite_pk: true,
            no_pk_tables: true,
            json_type: true,
            uuid_type: true,
            blob_type: true,
            array_types: true,
            generated_columns: true,
        }
    }

    fn postgres_features() -> FeatureCapabilities {
        FeatureCapabilities {
            server_sessions: true,
            partitions: true,
            tablespaces: true,
            object_dependencies: true,
            ssh_tunnel: true,
            backup: true,
            schema_diff: true,
            data_diff: true,
        }
    }

    pub fn sqlite() -> Self {
        Self {
            driver: DriverType::SQLite,
            query: Self::sqlite_query(),
            schema: Self::sqlite_schema(),
            data: Self::sqlite_data(),
            features: Self::sqlite_features(),
        }
    }

    fn sqlite_query() -> QueryCapabilities {
        QueryCapabilities {
            multi_statement: true,
            explain: true,
            // SQLite cancellation interrupts the active VM and waits for
            // the actor to acknowledge that it is ready for reuse.
            cancel: true,
            parameters: true,
            numbered_parameters: false,
            positional_parameters: true,
            ilike: false,
            glob: true,
            max_rows_limit: None,
        }
    }

    fn sqlite_schema() -> SchemaCapabilities {
        SchemaCapabilities {
            schemas: false,
            alter_column_type: false,
            add_column: true,
            drop_column: true,
            rename_column: true,
            transactional_ddl: true,
            foreign_keys: true,
            indexes: true,
            triggers: true,
            trigger_enable_disable: false,
            views: true,
            functions: false,
            sequences: false,
            enum_types: false,
            rename_objects: false,
            routine_debug: false,
        }
    }

    fn sqlite_data() -> DataCapabilities {
        DataCapabilities {
            insert: true,
            update: true,
            delete: true,
            composite_pk: true,
            no_pk_tables: true,
            json_type: true,
            uuid_type: false,
            blob_type: true,
            array_types: false,
            generated_columns: false,
        }
    }

    fn sqlite_features() -> FeatureCapabilities {
        FeatureCapabilities {
            server_sessions: false,
            partitions: false,
            tablespaces: false,
            object_dependencies: false,
            ssh_tunnel: false,
            backup: true,
            schema_diff: true,
            data_diff: true,
        }
    }

    /// MySQL 8 capabilities.
    ///
    /// A flag is `true` only when a shipping code path serves that capability for this
    /// driver. Where the engine could do the work but the product's only path rejects
    /// MySQL, the flag is `false`: a capability-driven consumer must not be told to offer
    /// an action the provider will refuse. Every corrected flag names the code path it was
    /// measured against.
    pub fn mysql() -> Self {
        Self {
            driver: DriverType::Mysql,
            query: Self::mysql_query(),
            schema: Self::mysql_schema(),
            data: Self::mysql_data(),
            features: Self::mysql_features(),
        }
    }

    fn mysql_query() -> QueryCapabilities {
        QueryCapabilities {
            multi_statement: true,
            explain: true,
            // `MySqlConnector::query` records `CONNECTION_ID()` for the fetch,
            // and `cancel` runs `KILL QUERY` while that id is tracked.
            cancel: true,
            // Positional `?` binding is served by `mysql/query_mapper::bind_params`
            // through `MySqlConnector::query`/`execute`.
            parameters: true,
            numbered_parameters: false,
            positional_parameters: true,
            ilike: false,
            glob: false,
            max_rows_limit: None,
        }
    }

    fn mysql_schema() -> SchemaCapabilities {
        SchemaCapabilities {
            schemas: true,
            alter_column_type: true,
            add_column: true,
            drop_column: true,
            rename_column: true,
            transactional_ddl: false,
            foreign_keys: true,
            indexes: true,
            triggers: true,
            trigger_enable_disable: false,
            views: true,
            functions: true,
            sequences: false,
            enum_types: true,
            rename_objects: false,
            routine_debug: false,
        }
    }

    fn mysql_data() -> DataCapabilities {
        DataCapabilities {
            insert: true,
            update: true,
            delete: true,
            composite_pk: true,
            no_pk_tables: true,
            json_type: true,
            uuid_type: false,
            blob_type: true,
            array_types: false,
            generated_columns: true,
        }
    }

    fn mysql_features() -> FeatureCapabilities {
        FeatureCapabilities {
            // `UserService` rejects every driver except PostgreSQL
            // (`application/user_service.rs`, `ensure_server_sessions_config`).
            server_sessions: false,
            // `PostgresApi::partitions` resolves a PostgreSQL handle and rejects
            // anything else (`runtime/src/api.rs`); no MySQL partition path exists.
            partitions: false,
            tablespaces: false,
            object_dependencies: false,
            ssh_tunnel: false,
            // `BackupService::backup`/`restore` return a validation error for MySQL
            // (`application/backup_service.rs`).
            backup: false,
            // Introspection-based, so it needs no provider-specific path
            // (`application/schema_diff.rs` compares two `IntrospectResult`s).
            schema_diff: true,
            // `DataDiffService` quotes identifiers through the connector dialect; MySQL now
            // has a dialect arm, so the shared path works.
            data_diff: true,
        }
    }

    /// SQL Server capabilities. The adapter deliberately advertises only paths
    /// implemented by the TDS provider; PostgreSQL-only services stay gated.
    pub fn sql_server() -> Self {
        Self {
            driver: DriverType::SqlServer,
            query: Self::sql_server_query(),
            schema: Self::sql_server_schema(),
            data: Self::sql_server_data(),
            features: Self::sql_server_features(),
        }
    }

    fn sql_server_query() -> QueryCapabilities {
        QueryCapabilities {
            multi_statement: true,
            explain: true,
            // `SqlServerConnector::query` publishes the session's `@@SPID` under an
            // active-statement guard, and `cancel` runs out-of-band `KILL <spid>`
            // while that guard lives (live evidence: `sqlserver_integration.rs`).
            cancel: true,
            parameters: true,
            numbered_parameters: false,
            positional_parameters: false,
            ilike: false,
            glob: false,
            max_rows_limit: None,
        }
    }

    fn sql_server_schema() -> SchemaCapabilities {
        SchemaCapabilities {
            schemas: true,
            alter_column_type: true,
            add_column: true,
            drop_column: true,
            rename_column: true,
            transactional_ddl: true,
            foreign_keys: true,
            indexes: true,
            triggers: true,
            trigger_enable_disable: false,
            views: true,
            functions: true,
            // SQL Server has `sys.sequences`, but the TDS introspection never
            // queries them (`crates/infrastructure/src/sqlserver/` has no
            // sequence path), so the provider cannot serve the feature yet.
            sequences: false,
            enum_types: false,
            rename_objects: true,
            routine_debug: false,
        }
    }

    fn sql_server_data() -> DataCapabilities {
        DataCapabilities {
            insert: true,
            update: true,
            delete: true,
            composite_pk: true,
            no_pk_tables: true,
            json_type: true,
            uuid_type: true,
            blob_type: true,
            array_types: false,
            generated_columns: true,
        }
    }

    fn sql_server_features() -> FeatureCapabilities {
        FeatureCapabilities {
            server_sessions: false,
            // `PostgresApi::partitions` resolves a PostgreSQL handle and rejects
            // anything else (`runtime/src/api.rs`); no SQL Server partition path exists.
            partitions: false,
            tablespaces: false,
            // `PostgresApi::object_dependencies` resolves a PostgreSQL handle
            // (`runtime/src/api.rs`, `postgres_handle()`); SQL Server has no
            // dependency-catalog adapter.
            object_dependencies: false,
            ssh_tunnel: false,
            backup: false,
            schema_diff: true,
            data_diff: true,
        }
    }
}
