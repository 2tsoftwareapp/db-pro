use super::*;

#[test]
fn sizes_use_the_largest_unit_that_fits() {
    assert_eq!(bytes(1023), "1023 B");
    assert_eq!(bytes(1024), "1.0 KB");
    assert_eq!(bytes(44_669_337), "42.6 MB");
    assert_eq!(bytes(5 << 50), "5120.0 TB");
}

#[test]
fn counts_group_thousands() {
    assert_eq!(count(0), "0");
    assert_eq!(count(999), "999");
    assert_eq!(count(14_820), "14,820");
    assert_eq!(count(1_000_000), "1,000,000");
    assert_eq!(estimate(-1.), "~0");
}

#[test]
fn ages_and_plurals_read_naturally() {
    assert_eq!(age(5), "just now");
    assert_eq!(age(7_200), "2h ago");
    assert_eq!(age(200_000), "2d ago");
    assert_eq!(plural(1, "index", "indexes"), "1 index");
    assert_eq!(plural(0, "index", "indexes"), "0 indexes");
}
