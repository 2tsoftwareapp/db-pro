//! Tests for `../table_copy.rs` (moved out of the source file).
use std::sync::Mutex;

use super::*;
use crate::domain::query::{ColumnMeta, Row};

struct MemoryCopy {
    queries: Mutex<Vec<(String, String)>>,
    executes: Mutex<Vec<(String, String, Vec<String>)>>,
    transaction_batch_sizes: Mutex<Vec<usize>>,
    atomic_targets: Mutex<Vec<Vec<String>>>,
    target_validation_error: Option<String>,
}

impl MemoryCopy {
    fn new() -> Self {
        Self {
            queries: Mutex::new(Vec::new()),
            executes: Mutex::new(Vec::new()),
            transaction_batch_sizes: Mutex::new(Vec::new()),
            atomic_targets: Mutex::new(Vec::new()),
            target_validation_error: None,
        }
    }

    fn rejecting_target(error: &str) -> Self {
        Self {
            target_validation_error: Some(error.to_owned()),
            ..Self::new()
        }
    }
}

impl TableCopyConnector for MemoryCopy {
    fn quote(&self, _connection_id: &str, identifier: &str) -> Result<String, String> {
        Ok(format!("\"{}\"", identifier.replace('"', "\"\"")))
    }

    fn placeholder(&self, _connection_id: &str, index: usize) -> Result<String, String> {
        Ok(format!("${index}"))
    }

    fn validate_atomic_write_target(&self, _connection_id: &str, _table: &str) -> Result<(), String> {
        self.target_validation_error.clone().map_or(Ok(()), Err)
    }

    fn query(&self, connection_id: &str, sql: &str, params: &[QueryParam]) -> Result<QueryResult, String> {
        self.queries
            .lock()
            .expect("query log")
            .push((connection_id.to_owned(), sql.to_owned()));
        if sql.starts_with("SELECT COUNT(*)") {
            let rows = match connection_id {
                "prod" => vec![vec![text("1"), text("Alice")], vec![text("2"), text("Bob")]],
                "stage" => vec![vec![text("1")]],
                _ => return Err(format!("connection {connection_id} is not open")),
            };
            let count = rows
                .iter()
                .filter(|row| {
                    params
                        .iter()
                        .all(|param| row.iter().any(|cell| &cell_to_param(cell) == param))
                })
                .count();
            return Ok(result(&[("count", false)], vec![vec![CellValue::Int64(count as i64)]]));
        }
        if connection_id == "prod" {
            Ok(result(
                &[("id", false), ("name", true)],
                vec![vec![text("1"), text("Alice")], vec![text("2"), text("Bob")]],
            ))
        } else if connection_id == "stage" {
            Ok(result(&[("id", false)], vec![vec![text("1")]]))
        } else {
            Err(format!("connection {connection_id} is not open"))
        }
    }

    fn execute_transaction(
        &self,
        connection_id: &str,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        self.execute_transaction_with_atomic_targets(connection_id, Vec::new(), statements)
    }

    fn execute_transaction_with_atomic_targets(
        &self,
        connection_id: &str,
        targets: Vec<String>,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        self.atomic_targets.lock().expect("target log").push(targets);
        self.transaction_batch_sizes
            .lock()
            .expect("transaction log")
            .push(statements.len());
        let mut executes = self.executes.lock().expect("execute log");
        for statement in statements {
            let values = statement
                .params
                .iter()
                .map(|param| match param {
                    QueryParam::Text(value) => value.clone(),
                    other => format!("{other:?}"),
                })
                .collect();
            executes.push((connection_id.to_owned(), statement.sql, values));
        }
        Ok(())
    }
}

fn param_matches_cell(param: &QueryParam, cell: &CellValue, case_insensitive: bool) -> bool {
    if case_insensitive {
        if let (QueryParam::Text(expected), CellValue::Text(actual)) = (param, cell) {
            return expected.eq_ignore_ascii_case(actual);
        }
    }
    &cell_to_param(cell) == param
}

fn text(value: &str) -> CellValue {
    CellValue::Text(value.to_owned())
}

fn result(columns: &[(&str, bool)], rows: Vec<Vec<CellValue>>) -> QueryResult {
    let row_count = rows.len() as u64;
    QueryResult {
        columns: columns
            .iter()
            .map(|(name, nullable)| ColumnMeta {
                name: (*name).to_owned(),
                data_type: "text".into(),
                nullable: *nullable,
            })
            .collect(),
        rows: rows.into_iter().map(Row).collect(),
        row_count,
        duration_ms: 0,
    }
}

fn request(format: CopyFormat, conflict: TransferConflictPolicy) -> TableCopyRequest {
    TableCopyRequest {
        source_connection_id: "prod".into(),
        target_connection_id: "stage".into(),
        tables: vec!["public.orders".into()],
        format,
        conflict,
        columns: Vec::new(),
        key_columns: vec!["id".into()],
    }
}

struct FixtureCopy {
    source: QueryResult,
    target: QueryResult,
    executes: Mutex<Vec<ParameterizedTransactionStatement>>,
    case_insensitive: bool,
}

impl FixtureCopy {
    fn new(source: QueryResult, target: QueryResult) -> Self {
        Self {
            source,
            target,
            executes: Mutex::new(Vec::new()),
            case_insensitive: false,
        }
    }

    fn case_insensitive(source: QueryResult, target: QueryResult) -> Self {
        Self {
            source,
            target,
            executes: Mutex::new(Vec::new()),
            case_insensitive: true,
        }
    }
}

impl TableCopyConnector for FixtureCopy {
    fn quote(&self, _connection_id: &str, identifier: &str) -> Result<String, String> {
        Ok(format!("\"{}\"", identifier.replace('"', "\"\"")))
    }

    fn placeholder(&self, _connection_id: &str, index: usize) -> Result<String, String> {
        Ok(format!("${index}"))
    }

    fn query(&self, connection_id: &str, sql: &str, params: &[QueryParam]) -> Result<QueryResult, String> {
        if sql.starts_with("SELECT COUNT(*)") {
            let rows = match connection_id {
                "prod" => &self.source.rows,
                "stage" => &self.target.rows,
                _ => return Err(format!("connection {connection_id} is not open")),
            };
            let count = rows
                .iter()
                .filter(|row| {
                    params.iter().all(|param| {
                        row.0
                            .iter()
                            .any(|cell| param_matches_cell(param, cell, self.case_insensitive))
                    })
                })
                .count();
            return Ok(result(&[("count", false)], vec![vec![CellValue::Int64(count as i64)]]));
        }
        match connection_id {
            "prod" => Ok(self.source.clone()),
            "stage" => Ok(self.target.clone()),
            _ => Err(format!("connection {connection_id} is not open")),
        }
    }

    fn execute_transaction(
        &self,
        _connection_id: &str,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        self.executes.lock().expect("execute log").extend(statements);
        Ok(())
    }
}

#[test]
fn target_atomicity_is_validated_before_any_read_or_write() {
    let connector = MemoryCopy::rejecting_target("target table MyISAM is not transactional");

    let error = copy_tables(&connector, &request(CopyFormat::Csv, TransferConflictPolicy::Replace))
        .expect_err("nontransactional target must be rejected");

    assert!(error.contains("MyISAM"), "{error}");
    assert!(connector.queries.lock().expect("query log").is_empty());
    assert!(connector.executes.lock().expect("execute log").is_empty());
}

#[test]
fn copy_passes_all_target_tables_to_the_atomic_transaction_boundary() {
    let connector = MemoryCopy::new();
    let mut request = request(CopyFormat::Csv, TransferConflictPolicy::Skip);
    request.tables = vec!["public.orders".into(), "public.customers".into()];

    copy_tables(&connector, &request).expect("copy planned tables");

    assert_eq!(
        connector.atomic_targets.lock().expect("target log").as_slice(),
        &[vec!["public.orders".to_owned(), "public.customers".to_owned()]]
    );
}

#[test]
fn typed_values_and_null_binary_are_bound_without_text_coercion() {
    let source = result(
        &[
            ("id", false),
            ("active", false),
            ("amount", false),
            ("payload", true),
            ("note", true),
            ("created_at", false),
        ],
        vec![vec![
            CellValue::Int64(7),
            CellValue::Bool(true),
            CellValue::Decimal("123.4500".into()),
            CellValue::Bytes(vec![0, 255, 1]),
            CellValue::Null,
            CellValue::TimestampTz("2026-11-30T12:34:56.123456Z".into()),
        ]],
    );
    let target = result(&[("id", false)], Vec::new());
    let connector = FixtureCopy::new(source, target);

    copy_tables(&connector, &request(CopyFormat::Csv, TransferConflictPolicy::Abort)).expect("typed row copy");

    let executes = connector.executes.lock().expect("execute log");
    assert_eq!(executes.len(), 1, "{executes:?}");
    assert_eq!(
        executes[0].params,
        vec![
            QueryParam::Int64(7),
            QueryParam::Bool(true),
            QueryParam::Decimal("123.4500".into()),
            QueryParam::Bytes(vec![0, 255, 1]),
            QueryParam::Null,
            QueryParam::DateTime("2026-11-30T12:34:56.123456Z".into()),
        ]
    );
}

#[test]
fn null_or_duplicate_conflict_keys_are_rejected_before_writing() {
    let null_key = FixtureCopy::new(
        result(&[("id", false)], vec![vec![CellValue::Null]]),
        result(&[("id", false)], Vec::new()),
    );
    let error = copy_tables(&null_key, &request(CopyFormat::Csv, TransferConflictPolicy::Abort))
        .expect_err("NULL cannot identify a conflict key");
    assert!(error.contains("NULL"), "{error}");
    assert!(null_key.executes.lock().expect("execute log").is_empty());

    let duplicate_key = FixtureCopy::new(
        result(
            &[("id", false)],
            vec![vec![CellValue::Int64(1)], vec![CellValue::Int64(1)]],
        ),
        result(&[("id", false)], Vec::new()),
    );
    let error = copy_tables(&duplicate_key, &request(CopyFormat::Csv, TransferConflictPolicy::Abort))
        .expect_err("duplicate source keys are ambiguous");
    assert!(error.contains("duplicate"), "{error}");
    assert!(duplicate_key.executes.lock().expect("execute log").is_empty());
}

#[test]
fn composite_key_can_be_non_leading_and_replace_uses_full_predicate() {
    let source = result(
        &[("id", false), ("tenant", false), ("name", false)],
        vec![
            vec![CellValue::Int64(1), text("a"), text("New A")],
            vec![CellValue::Int64(1), text("b"), text("New B")],
        ],
    );
    let target = result(
        &[("tenant", false), ("id", false)],
        vec![vec![text("b"), CellValue::Int64(1)]],
    );
    let connector = FixtureCopy::new(source, target);
    let mut request = request(CopyFormat::Csv, TransferConflictPolicy::Replace);
    request.columns = vec!["id".into(), "tenant".into(), "name".into()];
    request.key_columns = vec!["tenant".into(), "id".into()];

    let output = copy_tables(&connector, &request).expect("composite-key replace");

    assert_eq!(output.rows_written, 2);
    let executes = connector.executes.lock().expect("execute log");
    assert_eq!(executes.len(), 2, "{executes:?}");
    assert_eq!(
        executes[0].params,
        vec![
            QueryParam::Int64(1),
            QueryParam::Text("a".into()),
            QueryParam::Text("New A".into())
        ]
    );
    assert_eq!(
        executes[1].sql,
        "UPDATE \"public\".\"orders\" SET \"name\" = $1 WHERE \"tenant\" = $2 AND \"id\" = $3"
    );
    assert_eq!(
        executes[1].params,
        vec![
            QueryParam::Text("New B".into()),
            QueryParam::Text("b".into()),
            QueryParam::Int64(1)
        ]
    );
    assert!(executes[1].expect_affected_rows);
    assert_eq!(executes[1].max_affected_rows, Some(1));
}

#[test]
fn key_only_replace_preserves_existing_key_and_requires_exactly_one_row() {
    let source = result(&[("id", false)], vec![vec![text("a")]]);
    let target = result(&[("id", false)], vec![vec![text("A")]]);
    let connector = FixtureCopy::case_insensitive(source, target);
    let mut copy_request = request(CopyFormat::Csv, TransferConflictPolicy::Replace);
    copy_request.columns = vec!["id".into()];

    copy_tables(&connector, &copy_request).expect("key-only copy");

    let executes = connector.executes.lock().expect("execute log");
    assert_eq!(executes.len(), 1);
    assert_eq!(
        executes[0].sql,
        "UPDATE \"public\".\"orders\" SET \"id\" = \"id\" WHERE \"id\" = $1"
    );
    assert_eq!(executes[0].params, vec![QueryParam::Text("a".into())]);
    assert!(executes[0].expect_affected_rows);
    assert_eq!(executes[0].max_affected_rows, Some(1));
}

#[test]
fn replace_detects_target_conflicts_with_database_collation() {
    let source = result(
        &[("id", false), ("name", true)],
        vec![vec![text("a"), text("Replacement")]],
    );
    let target = result(&[("id", false)], vec![vec![text("A")]]);
    let connector = FixtureCopy::case_insensitive(source, target);

    copy_tables(&connector, &request(CopyFormat::Csv, TransferConflictPolicy::Replace))
        .expect("case-insensitive target conflict must be replaced");

    let executes = connector.executes.lock().expect("execute log");
    assert_eq!(executes.len(), 1, "{executes:?}");
    assert_eq!(
        executes[0].sql,
        "UPDATE \"public\".\"orders\" SET \"name\" = $1 WHERE \"id\" = $2"
    );
    assert_eq!(
        executes[0].params,
        vec![QueryParam::Text("Replacement".into()), QueryParam::Text("a".into())]
    );
}

#[test]
fn duplicate_source_keys_are_rejected_with_database_collation() {
    let source = result(&[("id", false)], vec![vec![text("A")], vec![text("a")]]);
    let target = result(&[("id", false)], Vec::new());
    let connector = FixtureCopy::case_insensitive(source, target);

    let error = copy_tables(&connector, &request(CopyFormat::Csv, TransferConflictPolicy::Abort))
        .expect_err("case-insensitive duplicate source keys are ambiguous");

    assert!(error.contains("duplicate"), "{error}");
    assert!(connector.executes.lock().expect("execute log").is_empty());
}

#[test]
fn empty_missing_or_duplicate_key_columns_are_rejected_before_writing() {
    let source = result(
        &[("id", false), ("name", true)],
        vec![vec![CellValue::Int64(1), text("A")]],
    );
    let target = result(&[("id", false)], Vec::new());

    let empty = FixtureCopy::new(source.clone(), target.clone());
    let mut empty_request = request(CopyFormat::Csv, TransferConflictPolicy::Abort);
    empty_request.key_columns.clear();
    let error = copy_tables(&empty, &empty_request).expect_err("empty key list");
    assert!(error.contains("at least one conflict key"), "{error}");
    assert!(empty.executes.lock().expect("execute log").is_empty());

    let missing = FixtureCopy::new(source.clone(), target.clone());
    let mut missing_request = request(CopyFormat::Csv, TransferConflictPolicy::Abort);
    missing_request.columns = vec!["name".into()];
    let error = copy_tables(&missing, &missing_request).expect_err("missing selected key");
    assert!(error.contains("not selected for copy"), "{error}");
    assert!(missing.executes.lock().expect("execute log").is_empty());

    let duplicate = FixtureCopy::new(source, target);
    let mut duplicate_request = request(CopyFormat::Csv, TransferConflictPolicy::Abort);
    duplicate_request.key_columns = vec!["id".into(), "id".into()];
    let error = copy_tables(&duplicate, &duplicate_request).expect_err("duplicate key column");
    assert!(error.contains("duplicate conflict key column"), "{error}");
    assert!(duplicate.executes.lock().expect("execute log").is_empty());
}

#[test]
fn copy_reads_source_and_target_and_applies_conflict() {
    let connector = MemoryCopy::new();
    let skipped = copy_tables(&connector, &request(CopyFormat::Csv, TransferConflictPolicy::Skip)).unwrap();
    assert_eq!(skipped.source_connection_id, "prod");
    assert_eq!(skipped.target_connection_id, "stage");
    assert_eq!(skipped.rows_written, 1);
    assert_eq!(skipped.rows_skipped, 1);
    assert!(skipped.body.starts_with("id,name\n"), "{}", skipped.body);
    assert!(skipped.body.contains("2,Bob"), "{}", skipped.body);
    assert!(!skipped.body.contains("1,Alice"), "{}", skipped.body);

    let queries = connector.queries.lock().expect("query log");
    assert!(
        queries
            .iter()
            .any(|(id, sql)| id == "prod" && sql.contains("SELECT * FROM \"public\".\"orders\"")),
        "{queries:?}"
    );
    assert!(
        queries
            .iter()
            .any(|(id, sql)| id == "stage" && sql.contains("SELECT COUNT(*) FROM \"public\".\"orders\"")),
        "{queries:?}"
    );
    drop(queries);
    let executes = connector.executes.lock().expect("execute log");
    assert_eq!(executes.len(), 1, "{executes:?}");
    assert_eq!(executes[0].0, "stage");
    assert!(executes[0].1.starts_with("INSERT INTO"), "{}", executes[0].1);
    assert_eq!(executes[0].2, vec!["2".to_owned(), "Bob".to_owned()]);

    let connector = MemoryCopy::new();
    let json = copy_tables(&connector, &request(CopyFormat::Json, TransferConflictPolicy::Replace)).unwrap();
    assert!(json.body.contains("\"name\":\"Alice\""), "{}", json.body);
    assert!(json.body.contains("\"name\":\"Bob\""), "{}", json.body);
    assert_eq!(json.rows_written, 2);
    let executes = connector.executes.lock().expect("execute log");
    assert!(
        executes.iter().any(|(_, sql, _)| sql.starts_with("UPDATE ")),
        "{executes:?}"
    );
    assert!(executes
        .iter()
        .any(|(_, _, params)| params == &vec!["2".to_owned(), "Bob".to_owned()]));

    let connector = MemoryCopy::new();
    let error = copy_tables(&connector, &request(CopyFormat::Csv, TransferConflictPolicy::Abort)).unwrap_err();
    assert!(error.contains("conflict on key 1"), "{error}");
    assert!(connector.executes.lock().expect("execute log").is_empty());
}

#[test]
fn copies_multiple_tables_in_one_target_transaction() {
    let mut request = request(CopyFormat::Csv, TransferConflictPolicy::Skip);
    request.tables.push("public.items".into());
    let connector = MemoryCopy::new();

    copy_tables(&connector, &request).expect("copy both tables");

    assert_eq!(
        *connector.transaction_batch_sizes.lock().expect("transaction log"),
        vec![2],
        "all target statements across selected tables must share one transaction"
    );
}

struct ReplaceFailureCopy {
    target: Mutex<Vec<(String, String)>>,
}

impl ReplaceFailureCopy {
    fn new() -> Self {
        Self {
            target: Mutex::new(vec![("1".into(), "Existing".into())]),
        }
    }
}

impl TableCopyConnector for ReplaceFailureCopy {
    fn quote(&self, _connection_id: &str, identifier: &str) -> Result<String, String> {
        Ok(format!("\"{}\"", identifier.replace('"', "\"\"")))
    }

    fn placeholder(&self, _connection_id: &str, index: usize) -> Result<String, String> {
        Ok(format!("${index}"))
    }

    fn query(&self, connection_id: &str, sql: &str, params: &[QueryParam]) -> Result<QueryResult, String> {
        if sql.starts_with("SELECT COUNT(*)") {
            let key = params.first().and_then(|param| match param {
                QueryParam::Text(value) => Some(value.as_str()),
                _ => None,
            });
            let count = if connection_id == "prod" {
                i64::from(key == Some("1"))
            } else {
                self.target
                    .lock()
                    .expect("target rows")
                    .iter()
                    .filter(|(id, _)| Some(id.as_str()) == key)
                    .count() as i64
            };
            return Ok(result(&[("count", false)], vec![vec![CellValue::Int64(count)]]));
        }
        if connection_id == "prod" {
            return Ok(result(
                &[("id", false), ("name", true)],
                vec![vec![text("1"), text("Replacement")]],
            ));
        }
        let rows = self
            .target
            .lock()
            .expect("target rows")
            .iter()
            .map(|(id, _)| vec![text(id)])
            .collect();
        Ok(result(&[("id", false)], rows))
    }

    fn execute_transaction(
        &self,
        _connection_id: &str,
        statements: Vec<ParameterizedTransactionStatement>,
    ) -> Result<(), String> {
        let mut target = self.target.lock().expect("target rows");
        let mut pending = target.clone();
        for statement in statements {
            let key = match statement.params.first() {
                Some(QueryParam::Text(value)) => value,
                _ => return Err("expected text key".into()),
            };
            if statement.sql.starts_with("DELETE FROM") {
                pending.retain(|(id, _)| id != key);
            } else if statement.sql.starts_with("UPDATE ") {
                return Err("injected replacement update failure".into());
            } else {
                return Err(format!("unexpected statement: {}", statement.sql));
            }
        }
        *target = pending;
        Ok(())
    }
}

#[test]
fn replace_failure_preserves_the_existing_target_row() {
    let connector = ReplaceFailureCopy::new();
    let error = copy_tables(&connector, &request(CopyFormat::Csv, TransferConflictPolicy::Replace))
        .expect_err("the injected replacement update must fail");

    assert!(error.contains("injected replacement update failure"), "{error}");
    assert_eq!(
        *connector.target.lock().expect("target rows"),
        vec![("1".into(), "Existing".into())],
        "a failed replacement must not delete the pre-existing target row"
    );
}
