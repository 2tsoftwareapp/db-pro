use super::*;

#[test]
fn asset_is_chosen_per_platform() {
    let linux = asset_for("linux", "x86_64").expect("supported");
    assert_eq!((linux.platform, linux.library), ("linux-amd64", "libduckdb.so"));
    assert_eq!(asset_for("freebsd", "x86_64"), None);
}

#[test]
fn install_rejects_a_wrong_checksum_without_writing() {
    let dir = std::env::temp_dir().join(format!("db-pro-duckdb-test-{}", uuid::Uuid::new_v4()));
    let error = install(b"tampered", "00", "libduckdb.so", &dir).expect_err("checksum differs");
    assert!(error.to_string().contains("checksum mismatch"));
    assert!(!dir.exists());
}
