use super::*;

#[test]
fn view_definition_quotes_names_and_keeps_complete_text() {
    assert_eq!(
        view_definition("PAAS_DEV", "V\"X", Some(12), "SELECT 1 FROM DUAL\n"),
        "CREATE OR REPLACE VIEW \"PAAS_DEV\".\"V\"\"X\" AS\nSELECT 1 FROM DUAL"
    );
}

#[test]
fn view_definition_is_empty_when_text_vc_would_be_truncated_or_missing() {
    assert_eq!(view_definition("S", "V", Some(4001), "SELECT ..."), "");
    assert_eq!(view_definition("S", "V", None, "SELECT 1 FROM DUAL"), "");
    assert_eq!(view_definition("S", "V", Some(0), "  "), "");
}
