use super::*;

#[test]
fn endpoint_shows_the_typed_values() {
    assert_eq!(
        endpoint_label("db.internal", "5432", "sales"),
        "db.internal:5432 / sales"
    );
}

#[test]
fn endpoint_names_blank_values_instead_of_leaving_gaps() {
    assert_eq!(endpoint_label(" ", "3306", ""), "<host>:3306 / <database>");
}
