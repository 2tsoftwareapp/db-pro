use super::*;

#[test]
fn the_ending_follows_the_format_unless_it_was_chosen_by_hand() {
    assert_eq!(
        with_format_extension("/tmp/orders.csv", "json").as_deref(),
        Some("/tmp/orders.json")
    );
    assert_eq!(with_format_extension("/tmp/orders.csv", "csv"), None);
    assert_eq!(with_format_extension("/tmp/orders.txt", "json"), None);
    assert_eq!(with_format_extension("/tmp/orders", "json"), None);
}

#[test]
fn typed_paths_are_absolute_and_know_the_home_folder() {
    let home = std::env::temp_dir();
    assert_eq!(typed_path("~/a.csv", Some(&home)), Ok(home.join("a.csv")));
    let full = home.join("a.csv");
    assert_eq!(typed_path(&format!(" {} ", full.display()), None), Ok(full));
    assert!(typed_path("a.csv", Some(&home)).is_err());
    assert!(typed_path("  ", Some(&home)).is_err());
}

#[test]
fn a_default_name_never_points_at_an_existing_file() {
    let folder = std::env::temp_dir().join(format!("dbpro-export-path-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    assert_eq!(unused_path(&folder, "orders", "csv"), folder.join("orders.csv"));
    std::fs::write(folder.join("orders.csv"), "x").expect("file");
    assert_eq!(unused_path(&folder, "orders", "csv"), folder.join("orders-2.csv"));
    std::fs::remove_dir_all(&folder).expect("clean up");
}

#[test]
fn file_names_come_from_tab_and_table_names() {
    assert_eq!(file_stem("revenue_analytics.sql"), "revenue_analytics");
    assert_eq!(file_stem("Query 1"), "Query_1");
    assert_eq!(file_stem("../../etc/passwd"), "______etc_passwd");
    assert_eq!(file_stem("đơn hàng"), "đơn_hàng");
    assert_eq!(file_stem("///"), "result");
}
