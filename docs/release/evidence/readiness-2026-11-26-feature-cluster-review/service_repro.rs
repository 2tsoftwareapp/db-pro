
use db_pro_core::application::query_service::QueryService;
use db_pro_core::application::registry::ConnectionRegistry;
use db_pro_core::domain::connection::{Connection, ConnectionConfig, DriverType};
use db_pro_core::ports::{DbConnector, ConnectionRepository, QueryHistoryRepository};
use db_pro_infrastructure::postgres::connector::PostgresConnector;
use db_pro_infrastructure::meta::store::SQLiteMetaStore;
use std::sync::Arc;
fn main() {tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
 let mut cfg=ConnectionConfig::default(); cfg.driver=DriverType::Postgres;cfg.host="127.0.0.1".into();cfg.port=55439;cfg.username="reviewer".into();cfg.database="postgres".into();
 let pg=PostgresConnector::new();let h=pg.connect(&cfg, "").await.unwrap();
 pg.execute(&h,"CREATE ROLE review_history_target",&[]).await.unwrap();
 let conn=Connection::new(cfg);let store=SQLiteMetaStore::new(":memory:").await.unwrap();ConnectionRepository::save(&store,&conn).await.unwrap();
 let registry=Arc::new(ConnectionRegistry::new());registry.register(conn.id,h);
 let service=QueryService::new(Box::new(pg),Box::new(store.clone()),Box::new(store.clone()),Box::new(store.clone()),registry,Box::new(store.clone()));
 for sql in ["SELECT 1; SELECT 2","select 1; select 2"] {
  let r=service.execute_multi(&conn.id,sql,None,None).await.unwrap();
  println!("PG_RUN_ALL {sql:?}: kinds={:?} rows={:?} error={:?}",r.result_kinds,r.results.iter().map(|r|&r.rows).collect::<Vec<_>>(),r.error);
 }
 let sql="ALTER ROLE review_history_target PASSWORD E'fake_escape_secret'";
 println!("HISTORY_EXECUTE {:?}",service.execute(&conn.id,sql,&[],None,None).await);
 let history=QueryHistoryRepository::list(&store,&conn.id,10).await.unwrap();
 for row in history { if row.sql.contains("PASSWORD") {println!("PERSISTED_HISTORY sql={:?} success={}",row.sql,row.success);} }
});}
