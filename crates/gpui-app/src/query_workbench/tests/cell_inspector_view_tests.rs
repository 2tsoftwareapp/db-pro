use super::*;

fn col(name: &str, data_type: &str) -> UiColumn {
    UiColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        nullable: true,
    }
}

#[test]
fn classify_and_default_mode_detect_json_bytes_and_long_text() {
    let json_state = ValueInspectorState::open(0, 0, &col("meta", "jsonb"), UiCell::Json("{\"a\":1}".into()), false);
    assert_eq!(json_state.kind, ValueInspectorKind::Json);
    assert_eq!(json_state.mode, ValueInspectorMode::PrettyJson);

    let bytes_state = ValueInspectorState::open(
        0,
        1,
        &col("payload", "bytea"),
        UiCell::Bytes("\\xdeadbeef".into()),
        false,
    );
    assert_eq!(bytes_state.kind, ValueInspectorKind::Bytes);
    assert_eq!(bytes_state.mode, ValueInspectorMode::Hex);

    let long = "x".repeat(150);
    let text_state = ValueInspectorState::open(0, 2, &col("notes", "text"), UiCell::Text(long), false);
    assert_eq!(text_state.kind, ValueInspectorKind::Text);
    assert_eq!(text_state.mode, ValueInspectorMode::Raw);
}

#[test]
fn json_pretty_and_tree_format_nested_payloads() {
    let raw = r#"{"user":{"id":7,"tags":["db","sql"]}}"#;
    let pretty = pretty_json(raw).expect("pretty json");
    assert!(pretty.contains('\n'));
    let tree = json_tree_lines(raw, 20);
    assert_eq!(
        tree,
        vec![
            "user.id = 7".to_owned(),
            "user.tags[0] = \"db\"".to_owned(),
            "user.tags[1] = \"sql\"".to_owned(),
        ]
    );
}

#[test]
fn bytes_hex_and_base64_roundtrip_and_block_truncated() {
    let decoded = decode_bytes_payload("\\x48656c6c6f").expect("hex decode");
    assert_eq!(decoded, b"Hello");
    assert_eq!(encode_hex(&decoded), "\\x48656c6c6f");
    assert_eq!(encode_base64(&decoded), "SGVsbG8=");

    let mut truncated_state =
        ValueInspectorState::open(1, 0, &col("blob", "bytea"), UiCell::Bytes("\\x4865".into()), true);
    assert!(truncated_state.truncated);
    assert!(truncated_state.decoded_bytes().is_err());
    truncated_state.mode = ValueInspectorMode::Hex;
    assert!(truncated_state.displayed_text().contains("truncated"));
    truncated_state.mode = ValueInspectorMode::Base64;
    assert!(truncated_state.displayed_text().contains("truncated"));
}

#[test]
fn scalar_text_does_not_base64_decode_or_enable_byte_export() {
    let mut scalar = ValueInspectorState::open(0, 0, &col("name", "text"), UiCell::Text("test".into()), false);
    assert_eq!(scalar.kind, ValueInspectorKind::Scalar);
    assert!(scalar.decoded_bytes().is_err());

    scalar.mode = ValueInspectorMode::Hex;
    assert_eq!(scalar.displayed_text(), "\\x74657374");

    scalar.mode = ValueInspectorMode::Base64;
    assert_eq!(scalar.displayed_text(), "dGVzdA==");
}
