
use db_pro_core::domain as domain;
use db_pro_core::application::query_service::QueryService;
use db_pro_core::application::registry::ConnectionRegistry;
use db_pro_core::domain::connection::{Connection, ConnectionConfig, DriverType, SslMode};
use db_pro_core::ports::{DbConnector, ConnectionRepository};
use db_pro_infrastructure::postgres::connector::PostgresConnector;
use db_pro_infrastructure::sqlite::connector::SQLiteConnector;
use db_pro_infrastructure::meta::store::SQLiteMetaStore;
use std::sync::Arc;
fn main() {
 tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
  let mut cfg=ConnectionConfig::default(); cfg.driver=DriverType::SQLite; cfg.database=":memory:".into();
  let conn=Connection::new(cfg.clone());
  let sqlite=SQLiteConnector::new(); let h=sqlite.connect(&cfg, "").await.unwrap();
  let store=SQLiteMetaStore::new(":memory:").await.unwrap(); store.save(&conn).await.unwrap();
  let registry=Arc::new(ConnectionRegistry::new()); registry.register(conn.id,h);
  let service=QueryService::new(Box::new(sqlite),Box::new(store.clone()),Box::new(store.clone()),Box::new(store.clone()),registry,Box::new(store));
  for sql in ["SELECT 1; SELECT 2", "select 1; select 2", "with t(n) as (select 1) select n from t"] {
   let r=service.execute_multi(&conn.id,sql,None,None).await.unwrap();
   println!("RUN_ALL {sql:?}: kinds={:?}, rows={:?}, error={:?}",r.result_kinds,r.results.iter().map(|r|&r.rows).collect::<Vec<_>>(),r.error);
  }
  cfg.driver=DriverType::Postgres; cfg.host="127.0.0.1".into();cfg.port=55439;cfg.username="reviewer".into();cfg.database="postgres".into();cfg.ssl_mode=SslMode::Disable;
  let pg=PostgresConnector::new();let h=pg.connect(&cfg, "").await.unwrap();
  for sql in ["SELECT ARRAY[1,2] AS a", "SELECT ARRAY[-1] AS a", "SELECT ARRAY[]::text[] AS a", "SELECT ARRAY[['a','b'],['c','d']] AS a", "SELECT ARRAY[' leading','trailing '] AS a"] {
   println!("PG_ARRAY {sql:?}: {:?}",pg.query(&h,sql,&[]).await);
  }
  pg.execute(&h,"CREATE TABLE review_writes_b(id integer)",&[]).await.unwrap();
  pg.execute(&h,"CREATE FUNCTION review_writer_b() RETURNS integer LANGUAGE plpgsql AS $$ BEGIN INSERT INTO review_writes_b VALUES(1); RETURN 1; END $$",&[]).await.unwrap();
  cfg.readonly=true;let ro=pg.connect(&cfg, "").await.unwrap();
  for sql in ["SELECT review_writer_b()", "SELECT set_config('default_transaction_read_only','off',false)", "SELECT current_setting('default_transaction_read_only'), pg_backend_pid()", "SELECT set_config('default_transaction_read_only','off',false)", "SELECT current_setting('default_transaction_read_only'), pg_backend_pid()", "SELECT review_writer_b()", "SELECT count(*) FROM review_writes_b"] {
   println!("PG_READONLY policy={:?} sql={sql:?}: {:?}",domain::safety::validate_against_policy(sql,&domain::safety::ConnectionSafetyPolicy::read_only()),pg.query(&ro,sql,&[]).await); tokio::time::sleep(std::time::Duration::from_millis(100)).await;
  }
  pg.disconnect(&ro).await.unwrap();pg.disconnect(&h).await.unwrap();
 });
}
