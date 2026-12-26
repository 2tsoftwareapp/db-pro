use super::super::fixture::orders;
use super::super::model::{server_spec, ObjectKey};
use super::*;

fn context(driver: DriverType) -> FormContext {
    FormContext {
        driver,
        tables: vec![
            ("public".to_owned(), "customers".to_owned()),
            ("Audit".to_owned(), "log.old".to_owned()),
        ],
        roles: vec!["reader".to_owned()],
        privileges: vec!["SELECT", "INSERT"],
    }
}

fn values(fields: &[Field]) -> FormValues {
    fields.iter().collect()
}

fn ids(fields: &[Field]) -> Vec<&'static str> {
    fields.iter().map(|field| field.id).collect()
}

/// Opening a form and staging it untouched must never produce a change.
#[test]
fn an_untouched_form_reads_back_the_same_definition() {
    let table = orders();
    let context = context(DriverType::Postgres);
    for (list, name) in [
        (ObjectList::Columns, "id"),
        (ObjectList::Constraints, "orders_pkey"),
        (ObjectList::ForeignKeys, "orders_customer_fkey"),
        (ObjectList::Indexes, "orders_status_idx"),
        (ObjectList::Triggers, "orders_touch"),
        (ObjectList::Grants, "reader"),
        (ObjectList::Policies, "own_rows"),
    ] {
        let spec = server_spec(&table, &ObjectKey::existing(list, name)).unwrap();
        let read = read(&spec, &values(&fields(&spec, false, &context)), &context);
        assert_eq!(read, Ok(spec), "{list:?}");
    }
}

#[test]
fn every_editable_list_can_start_a_new_object() {
    let context = context(DriverType::Postgres);
    for section in db_pro_core::domain::table_design::TableSection::ALL {
        for &list in ObjectList::of_section(section) {
            assert_eq!(blank(list).is_some(), list.noun().is_some());
            if let Some(spec) = blank(list) {
                assert!(!fields(&spec, true, &context).is_empty());
            }
        }
    }
}

#[test]
fn sqlite_can_only_rename_a_column_that_exists() {
    let context = context(DriverType::SQLite);
    let spec = blank(ObjectList::Columns).unwrap();
    let enabled = |is_new| {
        let fields = fields(&spec, is_new, &context);
        fields
            .into_iter()
            .filter(|field| field.enabled)
            .map(|field| field.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(enabled(false), ["name"]);
    assert_eq!(enabled(true), ["name", "data_type", "nullable", "default", "generated"]);
}

#[test]
fn sqlite_forms_leave_out_what_the_engine_lacks() {
    let context = context(DriverType::SQLite);
    let index = fields(&blank(ObjectList::Indexes).unwrap(), true, &context);
    assert_eq!(ids(&index), ["name", "keys", "predicate", "unique"]);
    let trigger = fields(&blank(ObjectList::Triggers).unwrap(), true, &context);
    assert!(!ids(&trigger).contains(&"mode"));
}

#[test]
fn a_foreign_key_needs_a_table_and_accepts_names_that_need_quotes() {
    let context = context(DriverType::Postgres);
    let spec = blank(ObjectList::ForeignKeys).unwrap();
    let mut form = values(&fields(&spec, true, &context));
    assert!(read(&spec, &form, &context).is_err());
    form.set("target", "\"Audit\".\"log.old\"".to_owned());
    let Ok(ObjectSpec::ForeignKey(key)) = read(&spec, &form, &context) else {
        panic!("the target table exists");
    };
    assert_eq!((key.ref_schema.as_str(), key.ref_table.as_str()), ("Audit", "log.old"));
}

#[test]
fn hidden_fields_do_not_reach_the_definition() {
    let context = context(DriverType::Postgres);
    let spec = blank(ObjectList::Policies).unwrap();
    let mut form = values(&fields(&spec, true, &context));
    form.set("policy_using", "a = 1".to_owned());
    form.set("policy_check", "b = 1".to_owned());
    form.set("command", "SELECT".to_owned());
    assert!(!is_visible("policy_check", &form));
    let Ok(ObjectSpec::Policy(policy)) = read(&spec, &form, &context) else {
        panic!("a policy form reads a policy");
    };
    assert_eq!(policy.using_expr.as_deref(), Some("a = 1"));
    assert_eq!(policy.check_expr, None);
}

#[test]
fn a_choice_keeps_a_value_it_does_not_know() {
    let field = Field::choice("method", "Method", "hnsw", &["btree"]);
    assert_eq!(
        field.kind,
        FieldKind::Choice(vec!["hnsw".to_owned(), "btree".to_owned()])
    );
}

#[test]
fn only_unusual_names_are_quoted() {
    assert_eq!(display_name("order_id2"), "order_id2");
    assert_eq!(display_name("Order Id"), "\"Order Id\"");
    assert_eq!(display_name("2nd"), "\"2nd\"");
    assert_eq!(display_name("a\"b"), "\"a\"\"b\"");
}
