use super::*;

const DIALECTS: [(&str, DriverType, [&str; 2]); 3] = [
    ("postgresql", DriverType::Postgres, ["$1", "$2"]),
    ("mysql", DriverType::Mysql, ["?", "?"]),
    ("sqlite", DriverType::SQLite, ["?", "?"]),
];

fn values(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn every_dialect_binds_each_placeholder_spelling() {
    for name in [":id", "{{id}}", "$1"] {
        for (driver_name, driver, [first, second]) in DIALECTS {
            let sql = format!("SELECT {name}, ':id $1 {{{{id}}}}' -- {name}\n/* {name} */ WHERE a = {name}");
            let kinds = HashMap::from([(name.to_owned(), ParameterValueKind::Number)]);
            let (bound, params) =
                bind_sql_parameters(&sql, driver_name, driver, &values(&[(name, "7")]), &kinds).unwrap();

            let expected = format!("SELECT {first}, ':id $1 {{{{id}}}}' -- {name}\n/* {name} */ WHERE a = {second}");
            assert_eq!(bound, expected, "{driver_name} {name}");
            assert_eq!(params, vec![QueryParam::Int64(7), QueryParam::Int64(7)]);
        }
    }
}

#[test]
fn null_needs_no_value_and_a_missing_value_is_named() {
    let (driver_name, driver, _) = DIALECTS[0];
    let nothing = HashMap::new();
    let null = HashMap::from([(":id".to_owned(), ParameterValueKind::Null)]);

    let (_, params) = bind_sql_parameters("SELECT :id", driver_name, driver, &nothing, &null).unwrap();
    assert_eq!(params, vec![QueryParam::Null]);

    let error = bind_sql_parameters("SELECT :id", driver_name, driver, &nothing, &HashMap::new()).unwrap_err();
    assert!(error.contains(":id"), "{error}");
}

#[test]
fn parameterized_scripts_are_refused() {
    for (driver_name, driver, _) in DIALECTS {
        let result = bind_sql_parameters(
            "SELECT :id; SELECT 2",
            driver_name,
            driver,
            &values(&[(":id", "1")]),
            &HashMap::new(),
        );
        assert!(result.is_err(), "{driver_name}");
    }
}

#[test]
fn an_empty_text_parameter_binds_an_empty_string_without_a_value() {
    let kinds = HashMap::from([(":note".to_owned(), ParameterValueKind::Empty)]);
    let (_, params) = bind_sql_parameters(
        "SELECT :note",
        "postgresql",
        DriverType::Postgres,
        &HashMap::new(),
        &kinds,
    )
    .expect("bound");
    assert_eq!(params, [QueryParam::Text(String::new())]);
}

#[test]
fn unknown_kind_from_a_newer_build_loads_as_text() {
    let parsed: ParameterValueKind = serde_json::from_str("\"geometry\"").unwrap();
    assert_eq!(parsed, ParameterValueKind::Text);
}

#[test]
fn every_known_kind_round_trips() {
    for kind in [
        ParameterValueKind::Text,
        ParameterValueKind::Number,
        ParameterValueKind::Date,
        ParameterValueKind::Null,
        ParameterValueKind::Empty,
    ] {
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(serde_json::from_str::<ParameterValueKind>(&json).unwrap(), kind);
    }
}
