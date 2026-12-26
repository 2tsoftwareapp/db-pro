use async_trait::async_trait;

use crate::domain::connection::{ConnectionEnvironment, ConnectionHandle};
use crate::domain::error::DbError;

/// Non-secret connection parameters for a standalone Redis endpoint.
/// Credentials are supplied separately via the secret store, as for every
/// other provider (see `KeyValueConnector::connect`'s `password` argument).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedisConnectionConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub database: u8,
    pub tls: bool,
    pub timeout_ms: u64,
}

impl RedisConnectionConfig {
    pub fn validate(&self) -> Result<(), DbError> {
        if self.host.trim().is_empty() {
            return Err(DbError::Validation("Redis host is required".into()));
        }
        if self.database > 15 {
            return Err(DbError::Validation(
                "Redis logical database must be between 0 and 15".into(),
            ));
        }
        Ok(())
    }
}

/// The value type reported by Redis `TYPE` for a scanned key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedisValueType {
    String,
    Hash,
    List,
    Set,
    ZSet,
    Stream,
    Other,
}

impl RedisValueType {
    pub fn from_type_reply(reply: &str) -> Self {
        match reply {
            "string" => Self::String,
            "hash" => Self::Hash,
            "list" => Self::List,
            "set" => Self::Set,
            "zset" => Self::ZSet,
            "stream" => Self::Stream,
            _ => Self::Other,
        }
    }
}

/// One key surfaced by a keyspace scan, with its type and remaining TTL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedisKeyEntry {
    pub key: String,
    pub value_type: RedisValueType,
    /// `None` means the key has no expiry (Redis `TTL` returned -1).
    pub ttl_ms: Option<i64>,
}

/// One page of a cursor-based `SCAN`. `cursor == 0` means the scan is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedisScanPage {
    pub cursor: u64,
    pub entries: Vec<RedisKeyEntry>,
}

/// Redis commands that mutate or discard data broadly enough to warrant the
/// same confirm-or-block treatment other drivers give destructive SQL.
/// Matched case-insensitively against the first word of a command line.
const DESTRUCTIVE_REDIS_COMMANDS: &[&str] = &[
    "DEL",
    "UNLINK",
    "FLUSHDB",
    "FLUSHALL",
    "CONFIG",
    "RENAME",
    "RENAMENX",
    "SHUTDOWN",
    "EVAL",
    "EVALSHA",
    "EVAL_RO",
    "EVALSHA_RO",
    "FCALL",
    "FCALL_RO",
    "FUNCTION",
    "SCRIPT",
    "SWAPDB",
    "DEBUG",
    "ACL",
    "REPLICAOF",
    "SLAVEOF",
    "MIGRATE",
    "RESTORE",
    "MOVE",
    "FAILOVER",
    "CLUSTER",
    "MODULE",
];

pub fn is_destructive_redis_command(command: &str) -> bool {
    DESTRUCTIVE_REDIS_COMMANDS
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(command.trim()))
}

/// Blocks a destructive command outright on a `prod`-tagged connection, and
/// otherwise requires the caller to have confirmed it. Non-destructive
/// commands always pass through untouched.
pub fn authorize_redis_command(
    args: &[String],
    environment: ConnectionEnvironment,
    confirmed: bool,
) -> Result<(), DbError> {
    let Some(command) = args.first() else {
        return Err(DbError::Validation("Redis command is empty".into()));
    };
    if command.trim().is_empty() {
        return Err(DbError::Validation("Redis command is empty".into()));
    }
    if !is_destructive_redis_command(command) {
        return Ok(());
    }
    if environment == ConnectionEnvironment::Production {
        return Err(DbError::PermissionDenied(format!(
            "{} is blocked on a Production-tagged connection",
            command.to_ascii_uppercase()
        )));
    }
    if !confirmed {
        return Err(DbError::Validation(format!(
            "{} requires explicit confirmation before it runs",
            command.to_ascii_uppercase()
        )));
    }
    Ok(())
}

/// Connector contract for Redis and other key-value stores. Kept separate
/// from `DbConnector` (SQL-shaped) and `DocumentConnector` (BSON-shaped):
/// a keyspace has no tables, rows, or documents, only keys, types, and TTLs.
#[async_trait]
pub trait KeyValueConnector: Send + Sync {
    async fn connect(&self, config: &RedisConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError>;
    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError>;
    async fn test_connection(&self, config: &RedisConnectionConfig, password: &str) -> Result<(), DbError>;

    /// One page of a cursor-based keyspace scan. Never uses `KEYS *`.
    /// `pattern` is a `SCAN MATCH` glob; `count` caps the page size hint.
    async fn scan(
        &self,
        handle: &ConnectionHandle,
        cursor: u64,
        pattern: &str,
        count: u32,
    ) -> Result<RedisScanPage, DbError>;

    /// Remaining TTL in milliseconds, or `None` if the key has no expiry.
    /// Returns `DbError::NotFound` if the key does not exist.
    async fn ttl_ms(&self, handle: &ConnectionHandle, key: &str) -> Result<Option<i64>, DbError>;

    /// A truncated, type-aware preview of a key's value for the browser.
    async fn preview_value(&self, handle: &ConnectionHandle, key: &str) -> Result<String, DbError>;

    /// Runs an arbitrary Redis command, gated by `authorize_redis_command`.
    /// `confirmed` reflects the caller's own confirmation UI/flow.
    async fn execute_command(
        &self,
        handle: &ConnectionHandle,
        environment: ConnectionEnvironment,
        confirmed: bool,
        args: &[String],
    ) -> Result<String, DbError>;
}

#[cfg(test)]
#[path = "tests/keyvalue_connector_tests.rs"]
mod tests;
