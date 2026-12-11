use std::path::Path;

use super::{decode_sql_file, sql_file_title, SqlFileBinding};

#[test]
fn file_binding_round_trips_session_path_and_uses_filename_as_title() {
    let mut binding = SqlFileBinding::default();
    let title = binding.bind(Path::new("/tmp/reports/monthly.sql").to_path_buf());
    assert_eq!(title, "monthly.sql");
    let restored = SqlFileBinding::restore(binding.saved_path().as_deref());
    assert_eq!(restored, binding);
}

#[test]
fn sql_file_title_has_a_fallback_for_path_without_a_filename() {
    assert_eq!(sql_file_title(Path::new("/")), "SQL file");
}

#[test]
fn sql_file_decode_requires_utf8() {
    assert_eq!(decode_sql_file(b"SELECT 1".to_vec()).unwrap(), "SELECT 1");
    assert!(decode_sql_file(vec![0xff]).is_err());
}
