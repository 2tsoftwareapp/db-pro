use super::*;

#[test]
fn accepts_standard_and_srv_uris() {
    assert!(validate_uri("mongodb://localhost:27017/").is_ok());
    assert!(validate_uri("mongodb+srv://cluster.example.com/").is_ok());
}

#[test]
fn rejects_credentials_in_uri() {
    assert!(validate_uri("mongodb://alice:secret@localhost/").is_err());
    assert!(validate_uri("mongodb://localhost/?tlsCertificateKeyFilePassword=secret").is_err());
}

#[test]
fn rejects_write_and_unclassified_aggregation_stages() {
    assert!(parse_read_pipeline(r#"[{"$match":{}},{"$limit":2}]"#).is_ok());
    for pipeline in [
        r#"[{"$out":"other"}]"#,
        r#"[{"$merge":"other"}]"#,
        r#"[{"$unknown":{}}]"#,
    ] {
        assert!(parse_read_pipeline(pipeline).is_err(), "{pipeline}");
    }
}

#[test]
fn canonical_extended_json_preserves_bson_id_and_int64() {
    let document =
        parse_document(r#"{"_id":{"$oid":"507f1f77bcf86cd799439011"},"count":{"$numberLong":"9007199254740993"}}"#)
            .unwrap();
    assert!(matches!(document.get("_id"), Some(Bson::ObjectId(_))));
    assert_eq!(document.get_i64("count").unwrap(), 9_007_199_254_740_993);
    let encoded = bson::to_vec(&document).unwrap();
    let decoded: Document = bson::from_slice(&encoded).unwrap();
    assert_eq!(decoded, document);
}

#[test]
fn mongo_json_parsers_reject_excessive_nesting() {
    const EXCESSIVE_DEPTH: usize = 220;
    let nested_array = format!("{}0{}", "[".repeat(EXCESSIVE_DEPTH), "]".repeat(EXCESSIVE_DEPTH));
    let nested_object = format!(
        "{}0{}",
        r#"{"child":"#.repeat(EXCESSIVE_DEPTH),
        "}".repeat(EXCESSIVE_DEPTH)
    );
    let errors = [
        parse_document(&nested_object).unwrap_err(),
        parse_value(&nested_array).unwrap_err(),
        parse_read_pipeline(&format!(r#"[{{"$match":{{"a":{nested_array}}}}}]"#)).unwrap_err(),
    ];
    for error in errors {
        assert!(matches!(error, DbError::Validation(message) if message.contains("maximum depth")));
    }
}

#[test]
fn json_depth_ignores_string_delimiters_and_counts_only_open_containers() {
    let brackets = "[".repeat(MAX_JSON_DEPTH + 1);
    let siblings = ["{}"; MAX_JSON_DEPTH + 1].join(",");
    let input = format!(r#"{{"text":"\"{brackets}\\","items":[{siblings}]}}"#);
    let document = parse_document(&input).unwrap();
    assert_eq!(document.get_str("text").unwrap(), format!("\"{brackets}\\"));
    assert_eq!(document.get_array("items").unwrap().len(), MAX_JSON_DEPTH + 1);
}

#[test]
fn canonical_value_wrapper_preserves_null_and_missing_distinction() {
    let bytes = bson::to_vec(&doc! {"value": Bson::Null}).unwrap();
    assert_eq!(decode_value(&bytes).unwrap(), Bson::Null);
    assert!(decode_value(&bson::to_vec(&doc! {}).unwrap()).is_err());
}

#[test]
fn edited_extended_json_value_retains_bson_type() {
    let value = parse_value(r#"{"$numberLong":"9007199254740993"}"#).unwrap();
    assert_eq!(value, Bson::Int64(9_007_199_254_740_993));
    let encoded = encode_value(&value).unwrap();
    assert_eq!(decode_value(&encoded).unwrap(), value);
}

#[tokio::test]
async fn uri_username_keeps_auth_source_without_embedding_password() {
    let uri = uri_with_username("mongodb://localhost/app?authSource=admin", Some("a@b")).unwrap();
    assert_eq!(uri, "mongodb://a%40b@localhost/app?authSource=admin");
    let options = ClientOptions::parse(&uri).await.unwrap();
    let credential = options.credential.unwrap();
    assert_eq!(credential.username.as_deref(), Some("a@b"));
    assert_eq!(credential.source.as_deref(), Some("admin"));
    assert!(credential.password.is_none());
}
