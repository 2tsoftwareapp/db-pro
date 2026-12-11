use super::*;

#[test]
fn find_rejects_unbounded_and_empty_namespace() {
    let request = FindDocuments {
        namespace: DocumentNamespace {
            database: String::new(),
            collection: "items".into(),
        },
        filter: "{}".into(),
        sort: None,
        projection: None,
        limit: 0,
        skip: 0,
    };
    assert!(request.validate().is_err());
    assert!(FindDocuments {
        namespace: DocumentNamespace {
            database: "db".into(),
            collection: "items".into()
        },
        limit: 10_001,
        ..request
    }
    .validate()
    .is_err());
}

#[test]
fn patch_rejects_id_and_unsafe_field_path() {
    for field in ["_id", "nested.path", "$unsafe", ""] {
        let request = UpdateDocument {
            namespace: DocumentNamespace {
                database: "db".into(),
                collection: "items".into(),
            },
            id_bson: vec![1],
            changes: vec![DocumentFieldChange {
                field: field.into(),
                expected_bson: None,
                replacement_extended_json: None,
            }],
        };
        assert!(request.validate().is_err(), "field: {field}");
    }
}
