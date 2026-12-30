//! Tests for `../table_data_filter.rs`.
use super::*;

#[test]
fn a_header_click_writes_the_sort_it_applies() {
    let sort = |descending| UiTableDataSort {
        column: "created at".to_owned(),
        descending,
    };
    assert_eq!(header_sort(Some(sort(false))), "\"created at\" ASC");
    assert_eq!(header_sort(Some(sort(true))), "\"created at\" DESC");
    assert_eq!(header_sort(None), "");
}

#[test]
fn the_primary_key_settles_every_order() {
    let sort = |column: &str, descending| UiTableDataSort {
        column: column.to_owned(),
        descending,
    };
    let key = ["tenant".to_owned(), "id".to_owned()];
    assert_eq!(settled_order(&[], &key), [sort("tenant", false), sort("id", false)]);
    assert_eq!(
        settled_order(&[sort("id", true)], &key),
        [sort("id", true), sort("tenant", false)]
    );
    assert!(settled_order(&[], &[]).is_empty());
}

#[test]
fn header_filter_quotes_the_column_and_preserves_the_where_expression() {
    use db_pro_core::domain::connection::DriverType;
    for driver in [DriverType::Postgres, DriverType::SQLite] {
        let name = "x\" OR 1=1 --";
        let schema = FilterSchema {
            driver,
            columns: vec![FilterColumn {
                name: name.into(),
                data_type: "text".into(),
                enum_labels: vec![],
            }],
        };
        let start = column_filter_prefix(&schema, "", name);
        assert_eq!(start, "\"x\"\" OR 1=1 --\" ");
        let text = format!("{start}= 'O''Brien'");
        let Some(UiRowCondition::Compare { column, value, .. }) = parse_where(&schema, &text).unwrap() else {
            panic!("expected one comparison")
        };
        assert_eq!(column.name, name);
        assert_eq!(value, "O'Brien");
        let existing = format!("{text} OR {text}");
        assert_eq!(
            column_filter_prefix(&schema, &existing, name),
            format!("({existing}) AND {start}")
        );
    }
}
