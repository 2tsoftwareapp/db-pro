use db_pro_core::domain::connection::{ConnectionConfig, DriverType};
use db_pro_core::domain::query::QueryParam;
use db_pro_core::ports::DbConnector;
use db_pro_infrastructure::postgres::connector::PostgresConnector;
fn main(){tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
 let mut cfg=ConnectionConfig::default();cfg.driver=DriverType::Postgres;cfg.host="127.0.0.1".into();cfg.port=55439;cfg.username="reviewer".into();cfg.database="postgres".into();
 let pg=PostgresConnector::new();let h=pg.connect(&cfg, "").await.unwrap();
 for sql in ["SELECT $1::jsonb", "SELECT $1::json"] {
 let param=QueryParam::Json(r#"{"key": 1}"#.parse().unwrap());
 println!("JSON_BIND {sql:?}: {:?}",pg.query(&h,sql,&[param]).await);
 }
 for sql in ["ALTER ROLE demo PASSWORD E'fake_escape_secret'", "ALTER ROLE demo PASSWORD $$fake_dollar_secret$$", "SELECT dblink_connect('password=first password=second password=third')"] {
 println!("REDACTOR input={sql:?}: {:?}",db_pro_core::domain::audit::redact_secrets(sql));
 }
 pg.disconnect(&h).await.unwrap();
});}
