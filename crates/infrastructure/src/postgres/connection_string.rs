use db_pro_core::domain::connection::{ConnectionConfig, SslMode};
use db_pro_core::domain::error::DbError;
use sqlx::postgres::PgConnectOptions;

// cc-scan:allow LONG_FUNCTION — one assignment per connection-string field
pub fn build_options(config: &ConnectionConfig, password: &str) -> Result<PgConnectOptions, DbError> {
    let ssl_mode = match config.ssl_mode {
        SslMode::Disable => sqlx::postgres::PgSslMode::Disable,
        SslMode::Require => sqlx::postgres::PgSslMode::Require,
        SslMode::VerifyCa => sqlx::postgres::PgSslMode::VerifyCa,
        SslMode::VerifyFull => sqlx::postgres::PgSslMode::VerifyFull,
    };

    let mut options = PgConnectOptions::new()
        .host(&config.host)
        .port(config.port)
        .username(&config.username)
        .password(password)
        .database(&config.database)
        .ssl_mode(ssl_mode);

    if let Some(path) = config
        .ssl_root_cert_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        options = options.ssl_root_cert(path);
    }
    if let Some(path) = config
        .ssl_client_cert_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        options = options.ssl_client_cert(path);
    }
    if config.readonly {
        // Defense in depth for connector operations outside query(). Query reads
        // additionally establish their own READ ONLY transaction: this mutable
        // session default alone cannot enforce the policy against set_config().
        options = options.options(std::iter::once(("default_transaction_read_only", "on")));
    }

    if let Some(path) = config
        .ssl_client_key_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        options = options.ssl_client_key(path);
    }

    Ok(options)
}
