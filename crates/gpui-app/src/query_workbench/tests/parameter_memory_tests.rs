use db_pro_core::domain::query::parameter_binding::ParameterValueKind;
use uuid::Uuid;

use super::*;

fn value(value: &str) -> Vec<ParameterDefault> {
    vec![ParameterDefault {
        name: ":id".to_owned(),
        value: value.to_owned(),
        kind: ParameterValueKind::Number,
    }]
}

fn scratch_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dbpro-parameters-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn values_survive_a_new_reader_until_the_query_is_forgotten() {
    let dir = scratch_dir();
    let memory = ParameterMemory::new(&dir);
    memory.remember("q1", value("7")).unwrap();
    ParameterMemory::new(&dir).remember("q2", value("8")).unwrap();

    assert_eq!(memory.get("q1"), Ok(value("7")));
    assert_eq!(memory.get("q2"), Ok(value("8")));

    memory.forget("q1").unwrap();
    assert_eq!(ParameterMemory::new(&dir).get("q1"), Ok(Vec::new()));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unreadable_file_is_reported_rather_than_replaced() {
    let dir = scratch_dir();
    std::fs::write(dir.join(FILE_NAME), "not json").unwrap();

    assert!(ParameterMemory::new(&dir).remember("q1", value("7")).is_err());
    assert_eq!(std::fs::read_to_string(dir.join(FILE_NAME)).unwrap(), "not json");
    std::fs::remove_dir_all(&dir).unwrap();
}
