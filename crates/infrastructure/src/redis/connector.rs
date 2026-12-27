use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;
use std::time::Duration;

use async_trait::async_trait;
use db_pro_core::domain::connection::{ConnectionEnvironment, ConnectionHandle};
use db_pro_core::domain::error::DbError;
use db_pro_core::ports::{
    authorize_redis_command, KeyValueConnector, RedisConnectionConfig, RedisKeyEntry, RedisScanPage, RedisValueType,
};
use futures_util::StreamExt;
use redis::aio::MultiplexedConnection;
use redis::{cmd, AsyncCommands, Client, ConnectionAddr, ConnectionInfo, RedisConnectionInfo};

const PREVIEW_MAX_LEN: usize = 2_048;
const PREVIEW_MAX_ITEMS: isize = 50;

#[derive(Clone)]
struct ActiveRedisClient {
    connection: MultiplexedConnection,
    timeout: Duration,
}

pub struct RedisConnector {
    clients: RwLock<HashMap<u64, ActiveRedisClient>>,
    next_id: AtomicU64,
}

impl Default for RedisConnector {
    fn default() -> Self {
        Self::new()
    }
}

impl RedisConnector {
    pub fn new() -> Self {
        Self {
            clients: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    fn client(&self, handle: &ConnectionHandle) -> Result<ActiveRedisClient, DbError> {
        self.clients
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&handle.0)
            .cloned()
            .ok_or_else(|| DbError::ConnectionFailed(format!("unknown Redis connection handle {}", handle.0)))
    }

    async fn open(config: &RedisConnectionConfig, password: &str) -> Result<MultiplexedConnection, DbError> {
        config.validate()?;
        let timeout = Duration::from_millis(config.timeout_ms);
        if timeout.is_zero() {
            return Err(DbError::Validation("Redis timeout must be greater than zero".into()));
        }
        if config.tls {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        }
        let addr = if config.tls {
            ConnectionAddr::TcpTls {
                host: config.host.clone(),
                port: config.port,
                insecure: false,
                tls_params: None,
            }
        } else {
            ConnectionAddr::Tcp(config.host.clone(), config.port)
        };
        let info = ConnectionInfo {
            addr,
            redis: RedisConnectionInfo {
                db: i64::from(config.database),
                username: config.username.clone(),
                password: (!password.is_empty()).then(|| password.to_owned()),
                protocol: Default::default(),
            },
        };
        let client =
            Client::open(info).map_err(|error| DbError::Validation(format!("invalid Redis endpoint: {error}")))?;
        let connection = tokio::time::timeout(
            timeout,
            client.get_multiplexed_tokio_connection_with_response_timeouts(timeout, timeout),
        )
        .await
        .map_err(|_| DbError::ConnectionTimeout("Redis connection timed out".into()))?
        .map_err(|error| DbError::ConnectionFailed(format!("could not connect to Redis: {error}")))?;
        Ok(connection)
    }

    async fn ping(connection: &mut MultiplexedConnection, timeout: Duration) -> Result<(), DbError> {
        tokio::time::timeout(timeout, cmd("PING").query_async::<String>(connection))
            .await
            .map_err(|_| DbError::ConnectionTimeout("Redis PING timed out".into()))?
            .map_err(|error| DbError::ConnectionFailed(format!("Redis PING failed: {error}")))?;
        Ok(())
    }

    async fn preview_for_type(
        connection: &mut MultiplexedConnection,
        key: &str,
        value_type: RedisValueType,
    ) -> Result<String, DbError> {
        let preview = match value_type {
            RedisValueType::String => {
                // Decode as `Vec<u8>`, not `String`: a non-UTF-8 binary payload
                // would otherwise error GET outright instead of previewing.
                let value: Option<Vec<u8>> = connection
                    .get(key)
                    .await
                    .map_err(|error| DbError::DataFailed(format!("GET failed: {error}")))?;
                value.map(|bytes| lossy(&bytes)).unwrap_or_default()
            }
            RedisValueType::Hash => {
                let fields: Vec<(Vec<u8>, Vec<u8>)> = connection
                    .hscan(key)
                    .await
                    .map_err(|error| DbError::DataFailed(format!("HSCAN failed: {error}")))?
                    .take(PREVIEW_MAX_ITEMS as usize)
                    .collect()
                    .await;
                let fields: Vec<(String, String)> = fields
                    .iter()
                    .map(|(field, value)| (lossy(field), lossy(value)))
                    .collect();
                format!("{fields:?}")
            }
            RedisValueType::List => {
                let items: Vec<Vec<u8>> = connection
                    .lrange(key, 0, PREVIEW_MAX_ITEMS - 1)
                    .await
                    .map_err(|error| DbError::DataFailed(format!("LRANGE failed: {error}")))?;
                let items: Vec<String> = items.iter().map(|item| lossy(item)).collect();
                format!("{items:?}")
            }
            RedisValueType::Set => {
                let items: Vec<Vec<u8>> = connection
                    .sscan(key)
                    .await
                    .map_err(|error| DbError::DataFailed(format!("SSCAN failed: {error}")))?
                    .take(PREVIEW_MAX_ITEMS as usize)
                    .collect()
                    .await;
                let items: Vec<String> = items.iter().map(|item| lossy(item)).collect();
                format!("{items:?}")
            }
            RedisValueType::ZSet => {
                let items: Vec<(Vec<u8>, f64)> = connection
                    .zrange_withscores(key, 0, PREVIEW_MAX_ITEMS - 1)
                    .await
                    .map_err(|error| DbError::DataFailed(format!("ZRANGE failed: {error}")))?;
                let items: Vec<(String, f64)> = items.iter().map(|(member, score)| (lossy(member), *score)).collect();
                format!("{items:?}")
            }
            RedisValueType::Stream | RedisValueType::Other => {
                return Err(DbError::Unsupported(format!(
                    "preview is not supported for this key's type ({key})"
                )));
            }
        };
        Ok(if preview.len() > PREVIEW_MAX_LEN {
            let boundary = (0..=PREVIEW_MAX_LEN)
                .rev()
                .find(|&i| preview.is_char_boundary(i))
                .unwrap_or(0);
            let mut truncated = preview;
            truncated.truncate(boundary);
            truncated.push('\u{2026}');
            truncated
        } else {
            preview
        })
    }
}

/// Keys can hold arbitrary bytes; previews show invalid UTF-8 as U+FFFD instead of failing.
fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[async_trait]
impl KeyValueConnector for RedisConnector {
    async fn connect(&self, config: &RedisConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError> {
        let timeout = Duration::from_millis(config.timeout_ms);
        let connection = Self::open(config, password).await?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.clients
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(id, ActiveRedisClient { connection, timeout });
        Ok(ConnectionHandle(id))
    }

    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError> {
        self.clients
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&handle.0);
        Ok(())
    }

    async fn test_connection(&self, config: &RedisConnectionConfig, password: &str) -> Result<(), DbError> {
        let timeout = Duration::from_millis(config.timeout_ms);
        let mut connection = Self::open(config, password).await?;
        Self::ping(&mut connection, timeout).await
    }

    async fn scan(
        &self,
        handle: &ConnectionHandle,
        cursor: u64,
        pattern: &str,
        count: u32,
    ) -> Result<RedisScanPage, DbError> {
        let active = self.client(handle)?;
        let mut connection = active.connection;
        let count = count.clamp(1, 1_000);
        let pattern = if pattern.trim().is_empty() { "*" } else { pattern };
        let (next_cursor, keys): (u64, Vec<String>) = tokio::time::timeout(
            active.timeout,
            cmd("SCAN")
                .arg(cursor)
                .arg("MATCH")
                .arg(pattern)
                .arg("COUNT")
                .arg(count)
                .query_async(&mut connection),
        )
        .await
        .map_err(|_| DbError::ConnectionTimeout("Redis SCAN timed out".into()))?
        .map_err(|error| DbError::DataFailed(format!("SCAN failed: {error}")))?;

        // TYPE and PTTL for the whole page travel in one pipeline: one round trip instead of
        // one per key, time-bounded like every other Redis call here.
        let mut metadata = redis::pipe();
        for key in &keys {
            metadata.cmd("TYPE").arg(key).cmd("PTTL").arg(key);
        }
        let replies: Vec<redis::Value> = if keys.is_empty() {
            Vec::new()
        } else {
            tokio::time::timeout(active.timeout, metadata.query_async(&mut connection))
                .await
                .map_err(|_| DbError::ConnectionTimeout("Redis TYPE/PTTL timed out".into()))?
                .map_err(|error| DbError::DataFailed(format!("TYPE/PTTL failed: {error}")))?
        };

        let mut entries = Vec::with_capacity(keys.len());
        for (key, reply) in keys.into_iter().zip(replies.as_chunks::<2>().0) {
            let decode_error = |error| DbError::DataFailed(format!("TYPE/PTTL reply was not understood: {error}"));
            let type_reply: String = redis::from_redis_value(&reply[0]).map_err(decode_error)?;
            let pttl: i64 = redis::from_redis_value(&reply[1]).map_err(decode_error)?;
            if type_reply == "none" || pttl == -2 {
                // The key expired or was deleted between SCAN and here; skip it.
                continue;
            }
            entries.push(RedisKeyEntry {
                key,
                value_type: RedisValueType::from_type_reply(&type_reply),
                ttl_ms: (pttl >= 0).then_some(pttl),
            });
        }

        Ok(RedisScanPage {
            cursor: next_cursor,
            entries,
        })
    }

    async fn ttl_ms(&self, handle: &ConnectionHandle, key: &str) -> Result<Option<i64>, DbError> {
        let active = self.client(handle)?;
        let mut connection = active.connection;
        // A single PTTL avoids the EXISTS+TTL TOCTOU race (the key can expire
        // between the two calls) and reports millisecond precision directly.
        let pttl: i64 = tokio::time::timeout(active.timeout, connection.pttl(key))
            .await
            .map_err(|_| DbError::ConnectionTimeout("Redis PTTL timed out".into()))?
            .map_err(|error| DbError::DataFailed(format!("PTTL failed: {error}")))?;
        if pttl == -2 {
            return Err(DbError::NotFound(format!("key not found: {key}")));
        }
        Ok((pttl >= 0).then_some(pttl))
    }

    async fn preview_value(&self, handle: &ConnectionHandle, key: &str) -> Result<String, DbError> {
        let active = self.client(handle)?;
        let mut connection = active.connection;
        let type_reply: String = tokio::time::timeout(active.timeout, connection.key_type(key))
            .await
            .map_err(|_| DbError::ConnectionTimeout("Redis TYPE timed out".into()))?
            .map_err(|error| DbError::DataFailed(format!("TYPE failed: {error}")))?;
        let value_type = RedisValueType::from_type_reply(&type_reply);
        if value_type == RedisValueType::Other && type_reply != "none" {
            return Err(DbError::Unsupported(format!("unsupported Redis type: {type_reply}")));
        }
        if type_reply == "none" {
            return Err(DbError::NotFound(format!("key not found: {key}")));
        }
        tokio::time::timeout(active.timeout, Self::preview_for_type(&mut connection, key, value_type))
            .await
            .map_err(|_| DbError::ConnectionTimeout("Redis preview timed out".into()))?
    }

    async fn execute_command(
        &self,
        handle: &ConnectionHandle,
        environment: ConnectionEnvironment,
        confirmed: bool,
        args: &[String],
    ) -> Result<String, DbError> {
        authorize_redis_command(args, environment, confirmed)?;
        let active = self.client(handle)?;
        let mut connection = active.connection;
        let Some((name, rest)) = args.split_first() else {
            return Err(DbError::Validation("Redis command is empty".into()));
        };
        // Send the name the policy judged: `authorize_redis_command` compares it trimmed.
        let name = name.trim();
        let mut redis_cmd = cmd(name);
        for arg in rest {
            redis_cmd.arg(arg);
        }
        let reply: redis::Value = tokio::time::timeout(active.timeout, redis_cmd.query_async(&mut connection))
            .await
            .map_err(|_| DbError::ConnectionTimeout("Redis command timed out".into()))?
            .map_err(|error| DbError::DataFailed(format!("{} failed: {error}", name.to_ascii_uppercase())))?;
        Ok(format!("{reply:?}"))
    }
}

#[cfg(test)]
#[path = "tests/connector_tests.rs"]
mod tests;
