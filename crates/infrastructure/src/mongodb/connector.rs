use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;
use std::time::Duration;

use async_trait::async_trait;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::ports::{
    DocumentConnectionConfig, DocumentConnector, DocumentField, DocumentNamespace, DocumentRecord,
    DocumentUpdateOutcome, FindDocuments, UpdateDocument,
};
use futures_util::TryStreamExt;
use mongodb::bson::{self, doc, Bson, Document};
use mongodb::error::{Error as MongoError, ErrorKind};
use mongodb::options::{ClientOptions, ConnectionString};
use mongodb::Client;

const MAX_JSON_DEPTH: usize = 128;

#[derive(Clone)]
struct ActiveMongoClient {
    client: Client,
    readonly: bool,
    timeout: Duration,
}

pub struct MongoDbConnector {
    clients: RwLock<HashMap<u64, ActiveMongoClient>>,
    next_id: AtomicU64,
}

impl MongoDbConnector {
    pub fn new() -> Self {
        Self {
            clients: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    fn client(&self, handle: &ConnectionHandle) -> Result<ActiveMongoClient, DbError> {
        self.clients
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&handle.0)
            .cloned()
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown MongoDB connection handle {}", handle.0)))
    }

    async fn open(config: &DocumentConnectionConfig, password: &str) -> Result<Client, DbError> {
        validate_uri(&config.uri)?;
        let timeout = Duration::from_millis(config.timeout_ms);
        if timeout.is_zero() {
            return Err(DbError::Validation("MongoDB timeout must be greater than zero".into()));
        }
        if config.username.as_deref().is_none_or(str::is_empty) && !password.is_empty() {
            return Err(DbError::Validation("MongoDB password requires a username".into()));
        }
        let parse_uri = uri_with_username(&config.uri, config.username.as_deref())?;
        let mut options = tokio::time::timeout(timeout, ClientOptions::parse(&parse_uri))
            .await
            .map_err(|_| DbError::ConnectionTimeout("MongoDB URI resolution timed out".into()))?
            .map_err(|_| DbError::ConnectionFailed("could not resolve MongoDB URI".into()))?;
        options.server_selection_timeout = Some(timeout);
        if config.username.is_some() {
            let credential = options.credential.as_mut().ok_or_else(|| {
                DbError::ConnectionFailed("MongoDB URI did not produce authentication options".into())
            })?;
            credential.password = Some(password.to_owned());
        }
        let client = Client::with_options(options)
            .map_err(|_| DbError::ConnectionFailed("invalid MongoDB client options".into()))?;
        tokio::time::timeout(timeout, client.database("admin").run_command(doc! {"ping": 1}))
            .await
            .map_err(|_| DbError::ConnectionTimeout("MongoDB ping timed out".into()))?
            .map_err(|_| DbError::ConnectionFailed("MongoDB server selection or ping failed".into()))?;
        Ok(client)
    }
}

fn uri_with_username(uri: &str, username: Option<&str>) -> Result<String, DbError> {
    let Some(username) = username else {
        return Ok(uri.to_owned());
    };
    if username.is_empty() {
        return Err(DbError::Validation("MongoDB username cannot be empty".into()));
    }
    let (scheme, authority) = uri
        .split_once("://")
        .ok_or_else(|| DbError::Validation("invalid MongoDB URI".into()))?;
    let encoded = percent_encoding::utf8_percent_encode(username, percent_encoding::NON_ALPHANUMERIC);
    Ok(format!("{scheme}://{encoded}@{authority}"))
}

impl Default for MongoDbConnector {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl DocumentConnector for MongoDbConnector {
    async fn connect(&self, config: &DocumentConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError> {
        let client = Self::open(config, password).await?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.clients
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                id,
                ActiveMongoClient {
                    client,
                    readonly: config.readonly,
                    timeout: Duration::from_millis(config.timeout_ms),
                },
            );
        Ok(ConnectionHandle(id))
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.clients
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&handle.0)
            .map(|_| ())
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown MongoDB connection handle {}", handle.0)))
    }

    async fn test_connection(&self, config: &DocumentConnectionConfig, password: &str) -> Result<(), DbError> {
        Self::open(config, password).await.map(|_| ())
    }

    async fn list_databases(&self, handle: &ConnectionHandle) -> Result<Vec<String>, DbError> {
        let active = self.client(handle)?;
        tokio::time::timeout(active.timeout, active.client.list_database_names())
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: active.timeout.as_millis() as u64,
            })?
            .map_err(|_| DbError::PermissionDenied("cannot list MongoDB databases".into()))
    }

    async fn list_collections(&self, handle: &ConnectionHandle, database: &str) -> Result<Vec<String>, DbError> {
        if database.is_empty() || database.contains('\0') {
            return Err(DbError::Validation("invalid MongoDB database name".into()));
        }
        let active = self.client(handle)?;
        tokio::time::timeout(active.timeout, active.client.database(database).list_collection_names())
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: active.timeout.as_millis() as u64,
            })?
            .map_err(|_| DbError::PermissionDenied("cannot list MongoDB collections".into()))
    }

    async fn find(&self, handle: &ConnectionHandle, request: &FindDocuments) -> Result<Vec<DocumentRecord>, DbError> {
        request.validate()?;
        let filter = parse_document(&request.filter)?;
        if contains_server_javascript(&Bson::Document(filter.clone())) {
            return Err(DbError::Unsupported("server-side JavaScript is not supported".into()));
        }
        let active = self.client(handle)?;
        let collection = active
            .client
            .database(&request.namespace.database)
            .collection::<Document>(&request.namespace.collection);
        let mut action = collection
            .find(filter)
            .limit(i64::from(request.limit))
            .skip(request.skip);
        if let Some(sort) = &request.sort {
            action = action.sort(parse_document(sort)?);
        }
        if let Some(projection) = &request.projection {
            action = action.projection(parse_document(projection)?);
        }
        tokio::time::timeout(active.timeout, async {
            let mut cursor = action
                .await
                .map_err(|_| DbError::QueryFailed("MongoDB find failed".into()))?;
            collect_documents(&mut cursor, request.limit).await
        })
        .await
        .map_err(|_| DbError::QueryTimeout {
            timeout_ms: active.timeout.as_millis() as u64,
        })?
    }

    async fn aggregate(
        &self,
        handle: &ConnectionHandle,
        namespace: &DocumentNamespace,
        pipeline: &str,
        limit: u32,
    ) -> Result<Vec<DocumentRecord>, DbError> {
        namespace.validate()?;
        if !(1..=10_000).contains(&limit) {
            return Err(DbError::Validation("document limit must be between 1 and 10000".into()));
        }
        let mut stages = parse_read_pipeline(pipeline)?;
        stages.push(doc! {"$limit": i64::from(limit)});
        let active = self.client(handle)?;
        let collection = active
            .client
            .database(&namespace.database)
            .collection::<Document>(&namespace.collection);
        tokio::time::timeout(active.timeout, async {
            let mut cursor = collection
                .aggregate(stages)
                .await
                .map_err(|_| DbError::QueryFailed("MongoDB aggregation failed".into()))?;
            collect_documents(&mut cursor, limit).await
        })
        .await
        .map_err(|_| DbError::QueryTimeout {
            timeout_ms: active.timeout.as_millis() as u64,
        })?
    }

    async fn update_one(
        &self,
        handle: &ConnectionHandle,
        request: &UpdateDocument,
    ) -> Result<DocumentUpdateOutcome, DbError> {
        request.validate()?;
        let active = self.client(handle)?;
        if active.readonly {
            return Err(DbError::Unsupported("connection is read-only".into()));
        }
        let id = decode_value(&request.id_bson)?;
        let mut filter = doc! {"_id": id.clone()};
        let mut set = Document::new();
        let mut unset = Document::new();
        for change in &request.changes {
            let expected = match &change.expected_bson {
                Some(bytes) => doc! {"$exists": true, "$eq": decode_value(bytes)?},
                None => doc! {"$exists": false},
            };
            filter.insert(&change.field, expected);
            match &change.replacement_extended_json {
                Some(value) => {
                    set.insert(&change.field, parse_value(value)?);
                }
                None => {
                    unset.insert(&change.field, "");
                }
            }
        }
        let mut update = Document::new();
        if !set.is_empty() {
            update.insert("$set", set);
        }
        if !unset.is_empty() {
            update.insert("$unset", unset);
        }
        let collection = active
            .client
            .database(&request.namespace.database)
            .collection::<Document>(&request.namespace.collection);
        let result = match tokio::time::timeout(active.timeout, collection.update_one(filter, update)).await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) if write_outcome_unknown(&error) => return Ok(DocumentUpdateOutcome::Unknown),
            Ok(Err(error)) => return Err(map_write_error(&error)),
            Err(_) => return Ok(DocumentUpdateOutcome::Unknown),
        };
        if result.matched_count == 1 {
            return Ok(DocumentUpdateOutcome::Updated);
        }
        let exists = tokio::time::timeout(active.timeout, collection.find_one(doc! {"_id": id}))
            .await
            .map_err(|_| DbError::QueryTimeout {
                timeout_ms: active.timeout.as_millis() as u64,
            })?
            .map_err(|_| DbError::QueryFailed("MongoDB conflict lookup failed".into()))?;
        Ok(if exists.is_some() {
            DocumentUpdateOutcome::Conflict
        } else {
            DocumentUpdateOutcome::NotFound
        })
    }
}

fn write_outcome_unknown(error: &MongoError) -> bool {
    error.contains_label("RetryableWriteError")
        || matches!(
            error.kind.as_ref(),
            ErrorKind::Io(_)
                | ErrorKind::ConnectionPoolCleared { .. }
                | ErrorKind::InvalidResponse { .. }
                | ErrorKind::ServerSelection { .. }
        )
}

fn map_write_error(error: &MongoError) -> DbError {
    match error.kind.as_ref() {
        ErrorKind::Authentication { .. } => DbError::AuthFailed("MongoDB authentication failed".into()),
        ErrorKind::InvalidArgument { .. } => DbError::Validation("MongoDB update arguments are invalid".into()),
        ErrorKind::Command(_) => DbError::DataFailed("MongoDB rejected the document update".into()),
        _ => DbError::DataFailed("MongoDB document update failed".into()),
    }
}

async fn collect_documents(cursor: &mut mongodb::Cursor<Document>, limit: u32) -> Result<Vec<DocumentRecord>, DbError> {
    let mut records = Vec::new();
    while (records.len() as u32) < limit {
        let Some(document) = cursor
            .try_next()
            .await
            .map_err(|_| DbError::QueryFailed("MongoDB cursor failed".into()))?
        else {
            break;
        };
        let bson = bson::to_vec(&document).map_err(|_| DbError::DataFailed("cannot encode BSON document".into()))?;
        let id_bson = document.get("_id").map(encode_value).transpose()?;
        let fields = document
            .iter()
            .map(|(name, value)| {
                Ok(DocumentField {
                    name: name.clone(),
                    bson: encode_value(value)?,
                    extended_json: value.clone().into_canonical_extjson().to_string(),
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        let extended_json = Bson::Document(document).into_canonical_extjson().to_string();
        records.push(DocumentRecord {
            bson,
            extended_json,
            id_bson,
            fields,
        });
    }
    Ok(records)
}

fn check_json_depth(input: &str) -> Result<(), DbError> {
    let mut depth = 0;
    let mut in_string = false;
    let mut bytes = input.bytes();

    // Count containers before deserialization. Serde still validates JSON syntax.
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' if in_string => {
                bytes.next();
            }
            b'"' => in_string = !in_string,
            _ if in_string => {}
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_JSON_DEPTH {
                    return Err(DbError::Validation(format!(
                        "MongoDB JSON nesting exceeds the maximum depth of {MAX_JSON_DEPTH}"
                    )));
                }
            }
            b'}' | b']' if depth > 0 => depth -= 1,
            _ => {}
        }
    }
    Ok(())
}

fn parse_document(input: &str) -> Result<Document, DbError> {
    check_json_depth(input)?;
    serde_json::from_str(input).map_err(|e| DbError::Validation(format!("invalid Extended JSON document: {e}")))
}

fn decode_value(input: &[u8]) -> Result<Bson, DbError> {
    let wrapper: Document =
        bson::from_slice(input).map_err(|_| DbError::Validation("invalid BSON field value".into()))?;
    wrapper
        .get("value")
        .cloned()
        .ok_or_else(|| DbError::Validation("BSON field value is missing".into()))
}

fn encode_value(value: &Bson) -> Result<Vec<u8>, DbError> {
    bson::to_vec(&doc! {"value": value.clone()})
        .map_err(|_| DbError::DataFailed("cannot encode BSON field value".into()))
}

fn parse_value(input: &str) -> Result<Bson, DbError> {
    check_json_depth(input)?;
    serde_json::from_str(input).map_err(|e| DbError::Validation(format!("invalid Extended JSON value: {e}")))
}

pub fn validate_uri(uri: &str) -> Result<(), DbError> {
    let parsed = ConnectionString::parse(uri).map_err(|_| DbError::Validation("invalid MongoDB URI".into()))?;
    if parsed.credential.is_some() {
        return Err(DbError::Validation(
            "MongoDB URI must not contain credentials; use the separate username and password fields".into(),
        ));
    }
    Ok(())
}

pub fn parse_read_pipeline(pipeline: &str) -> Result<Vec<Document>, DbError> {
    check_json_depth(pipeline)?;
    let stages: Vec<Document> =
        serde_json::from_str(pipeline).map_err(|e| DbError::Validation(format!("invalid MongoDB pipeline: {e}")))?;
    if stages.is_empty() {
        return Err(DbError::Validation("aggregation pipeline is empty".into()));
    }
    for stage in &stages {
        if stage.len() != 1 {
            return Err(DbError::Validation(
                "each aggregation stage must have exactly one operator".into(),
            ));
        }
        let name = stage.keys().next().expect("one stage key");
        if !matches!(
            name.as_str(),
            "$match" | "$project" | "$sort" | "$limit" | "$skip" | "$group" | "$unwind" | "$count"
        ) {
            return Err(DbError::Unsupported(format!(
                "aggregation stage {name} is not enabled for read-only use"
            )));
        }
        if stage.values().any(contains_server_javascript) {
            return Err(DbError::Unsupported("server-side JavaScript is not supported".into()));
        }
    }
    Ok(stages)
}

fn contains_server_javascript(value: &Bson) -> bool {
    match value {
        Bson::Document(document) => document.iter().any(|(key, value)| {
            matches!(key.as_str(), "$where" | "$function" | "$accumulator") || contains_server_javascript(value)
        }),
        Bson::Array(items) => items.iter().any(contains_server_javascript),
        Bson::JavaScriptCode(_) | Bson::JavaScriptCodeWithScope(_) => true,
        _ => false,
    }
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;
