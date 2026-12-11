use db_pro_core::domain::connection::{ConnectionConfig, DriverType, MongoConnectionOptions};
use db_pro_core::ports::{
    DbConnector, DocumentConnectionConfig, DocumentConnector, DocumentFieldChange, DocumentNamespace,
    DocumentUpdateOutcome, FindDocuments, UpdateDocument,
};
use db_pro_infrastructure::connector::CompositeConnector;
use db_pro_infrastructure::mongodb::connector::MongoDbConnector;
use mongodb::bson::{self, doc, Bson, Document};

#[tokio::test]
async fn mongodb_document_flow() {
    let Ok(uri) = std::env::var("DB_PRO_TEST_MONGODB_URI") else {
        eprintln!("skipping MongoDB live test: DB_PRO_TEST_MONGODB_URI is unset");
        return;
    };
    let namespace = DocumentNamespace {
        database: format!("db_pro_test_{}", uuid::Uuid::new_v4().simple()),
        collection: "documents".into(),
    };
    let seed_client = mongodb::Client::with_uri_str(&uri).await.unwrap();
    let collection = seed_client
        .database(&namespace.database)
        .collection::<Document>(&namespace.collection);
    collection
        .insert_one(doc! {"_id": "one", "count": Bson::Int64(9_007_199_254_740_993), "name": "before"})
        .await
        .unwrap();

    let connector = MongoDbConnector::new();
    let config = DocumentConnectionConfig {
        uri: uri.clone(),
        username: None,
        default_database: Some(namespace.database.clone()),
        readonly: false,
        timeout_ms: 10_000,
    };
    connector.test_connection(&config, "").await.unwrap();
    let handle = connector.connect(&config, "").await.unwrap();
    assert!(connector
        .list_databases(&handle)
        .await
        .unwrap()
        .contains(&namespace.database));
    assert!(connector
        .list_collections(&handle, &namespace.database)
        .await
        .unwrap()
        .contains(&namespace.collection));
    let request = FindDocuments {
        namespace: namespace.clone(),
        filter: r#"{"name":"before"}"#.into(),
        sort: None,
        projection: None,
        limit: 10,
        skip: 0,
    };
    let records = connector.find(&handle, &request).await.unwrap();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    let bson_document: Document = bson::from_slice(&record.bson).unwrap();
    assert_eq!(bson_document.get_i64("count").unwrap(), 9_007_199_254_740_993);
    let expected = record.fields.iter().find(|field| field.name == "name").unwrap();
    let update = UpdateDocument {
        namespace: namespace.clone(),
        id_bson: record.id_bson.clone().unwrap(),
        changes: vec![DocumentFieldChange {
            field: "name".into(),
            expected_bson: Some(expected.bson.clone()),
            replacement_extended_json: Some(r#""after""#.into()),
        }],
    };
    assert_eq!(
        connector.update_one(&handle, &update).await.unwrap(),
        DocumentUpdateOutcome::Updated
    );
    assert_eq!(
        connector.update_one(&handle, &update).await.unwrap(),
        DocumentUpdateOutcome::Conflict
    );
    let results = connector
        .aggregate(&handle, &namespace, r#"[{"$match":{"name":"after"}}]"#, 10)
        .await
        .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(connector.find(&handle, &request).await.unwrap().len(), 0);
    assert!(connector
        .aggregate(&handle, &namespace, r#"[{"$out":"other"}]"#, 10)
        .await
        .is_err());
    connector.disconnect(&handle).await.unwrap();

    let readonly = MongoDbConnector::new();
    let readonly_handle = readonly
        .connect(
            &DocumentConnectionConfig {
                readonly: true,
                ..config
            },
            "",
        )
        .await
        .unwrap();
    assert!(readonly.update_one(&readonly_handle, &update).await.is_err());
    readonly.disconnect(&readonly_handle).await.unwrap();

    let composite = CompositeConnector::new();
    let composite_handle = DbConnector::connect(
        &composite,
        &ConnectionConfig {
            driver: DriverType::MongoDb,
            name: "MongoDB test".into(),
            database: namespace.database.clone(),
            mongo: Some(MongoConnectionOptions { uri }),
            ..ConnectionConfig::default()
        },
        "",
    )
    .await
    .unwrap();
    assert_eq!(
        composite
            .find(
                &composite_handle,
                &FindDocuments {
                    filter: r#"{"name":"after"}"#.into(),
                    ..request
                },
            )
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(composite.query(&composite_handle, "select 1", &[]).await.is_err());
    DbConnector::disconnect(&composite, &composite_handle).await.unwrap();
    seed_client.database(&namespace.database).drop().await.unwrap();
}

#[tokio::test]
async fn mongodb_separate_credentials_honor_auth_source() {
    let Ok(uri) = std::env::var("DB_PRO_TEST_MONGODB_ADMIN_URI") else {
        eprintln!("skipping MongoDB auth test: DB_PRO_TEST_MONGODB_ADMIN_URI is unset");
        return;
    };
    let admin = mongodb::Client::with_uri_str(&uri).await.unwrap();
    let username = format!("dbpro_{}", uuid::Uuid::new_v4().simple());
    let password = uuid::Uuid::new_v4().to_string();
    let database = format!("dbpro_auth_{}", uuid::Uuid::new_v4().simple());
    admin
        .database("admin")
        .run_command(doc! {
            "createUser": &username,
            "pwd": &password,
            "roles": [{"role": "readWrite", "db": &database}]
        })
        .await
        .unwrap();
    let connector = MongoDbConnector::new();
    let config = DocumentConnectionConfig {
        uri: format!("{uri}/?authSource=admin"),
        username: Some(username.clone()),
        default_database: Some(database.clone()),
        readonly: false,
        timeout_ms: 10_000,
    };
    let result = connector.test_connection(&config, &password).await;
    admin
        .database("admin")
        .run_command(doc! {"dropUser": &username})
        .await
        .unwrap();
    result.unwrap();
}
