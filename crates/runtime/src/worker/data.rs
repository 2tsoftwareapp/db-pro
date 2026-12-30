use db_pro_core::application::sql_builder::{RowCondition, SortClause};
use db_pro_core::application::TableDataMutation;
use db_pro_core::domain::query::CellValue;

use super::*;

pub(super) struct LoadTableDataArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) limit: u64,
    pub(super) offset: u64,
    pub(super) condition: Option<RowCondition>,
    pub(super) sorts: Vec<SortClause>,
    pub(super) known_total: Option<u64>,
}

pub(super) struct UpdateTableRowArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) column: String,
    pub(super) value: CellValue,
    pub(super) pk_columns: Vec<String>,
    pub(super) pk_values: Vec<CellValue>,
}

pub(super) struct DeleteTableRowArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) pk_columns: Vec<String>,
    pub(super) pk_values: Vec<CellValue>,
}

pub(super) struct InsertTableRowArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) columns: Vec<String>,
    pub(super) values: Vec<CellValue>,
}

pub(super) struct ApplyTableChangesArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) changes: Vec<TableDataMutation>,
}

pub(super) struct DiffTableDataKeyedArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) source_id: String,
    pub(super) target_id: String,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) key_columns: Vec<String>,
    pub(super) sample_limit: Option<u64>,
}

impl Worker {
    pub(super) async fn load_table_data(&self, args: LoadTableDataArgs) {
        let LoadTableDataArgs {
            request_id,
            connection_id,
            schema,
            table,
            limit,
            offset,
            condition,
            sorts,
            known_total,
        } = args;
        let event = match self
            .runtime
            .table_data_api()
            .fetch_rows(
                &connection_id,
                &schema,
                &table,
                condition.as_ref(),
                &sorts,
                limit,
                offset,
                known_total,
            )
            .await
        {
            Ok((result, total_rows)) => RuntimeEvent::TableDataLoaded {
                request_id,
                result,
                total_rows,
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn update_table_row(&self, args: UpdateTableRowArgs) {
        let UpdateTableRowArgs {
            request_id,
            connection_id,
            schema,
            table,
            column,
            value,
            pk_columns,
            pk_values,
        } = args;
        let event = match self
            .runtime
            .table_data_api()
            .update_row(
                &connection_id,
                &schema,
                &table,
                &[column],
                &[value],
                &pk_columns,
                &pk_values,
            )
            .await
        {
            Ok(_) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "table-row.updated",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn delete_table_row(&self, args: DeleteTableRowArgs) {
        let DeleteTableRowArgs {
            request_id,
            connection_id,
            schema,
            table,
            pk_columns,
            pk_values,
        } = args;
        let event = match self
            .runtime
            .table_data_api()
            .delete_row(&connection_id, &schema, &table, &pk_columns, &pk_values)
            .await
        {
            Ok(_) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "table-row.deleted",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn insert_table_row(&self, args: InsertTableRowArgs) {
        let InsertTableRowArgs {
            request_id,
            connection_id,
            schema,
            table,
            columns,
            values,
        } = args;
        let event = match self
            .runtime
            .table_data_api()
            .insert_row(&connection_id, &schema, &table, &columns, &values)
            .await
        {
            Ok(_) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "table-row.inserted",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn apply_table_changes(&self, args: ApplyTableChangesArgs) {
        let ApplyTableChangesArgs {
            request_id,
            connection_id,
            schema,
            table,
            changes,
        } = args;
        let event = match self
            .runtime
            .table_data_api()
            .apply_mutations_detailed(&connection_id, &schema, &table, &changes)
            .await
        {
            Ok(_) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "table-changes.applied",
            },
            Err(failure) => RuntimeEvent::TableChangesFailed {
                request_id,
                code: failure.error.code.clone(),
                message: failure.error.message,
                statement_index: failure.statement_index,
                rolled_back: failure.rolled_back,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn preview_table_changes(&self, args: ApplyTableChangesArgs) {
        let ApplyTableChangesArgs {
            request_id,
            connection_id,
            schema,
            table,
            changes,
        } = args;
        let event = match self
            .runtime
            .table_data_api()
            .preview_mutations(&connection_id, &schema, &table, &changes)
        {
            Ok(statements) => RuntimeEvent::TableChangesPreviewed { request_id, statements },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) fn diff_table_data_keyed(&self, args: DiffTableDataKeyedArgs) {
        let DiffTableDataKeyedArgs {
            request_id,
            source_id,
            target_id,
            schema,
            table,
            key_columns,
            sample_limit,
        } = args;
        let data_diff_api = self.runtime.data_diff_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match data_diff_api
                .diff_table_data_keyed(&source_id, &target_id, &schema, &table, &key_columns, sample_limit)
                .await
            {
                Ok(diff) => RuntimeEvent::DataDiffLoaded {
                    request_id,
                    source_id,
                    target_id,
                    diff,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }
}
