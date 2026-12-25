use super::super::sidebar_fixture::summary;
use super::super::sidebar_nav::SidebarCursor;
use super::super::sidebar_objects::ObjectKind;
use super::*;

fn table(name: &str) -> SidebarMenuTarget {
    SidebarMenuTarget::Table {
        schema: "public".into(),
        name: name.into(),
    }
}

fn plan(driver: &str, targets: Vec<SidebarMenuTarget>) -> DestroyPlan {
    DestroyPlan {
        driver: driver.into(),
        targets,
    }
}

fn target(cursor: SidebarCursor) -> SidebarMenuTarget {
    SidebarMenuTarget::of(&cursor, &summary()).unwrap()
}

#[test]
fn tables_offer_what_the_engine_supports() {
    use DestroyAction as A;
    assert_eq!(
        plan("postgres", vec![table("orders")]).actions(),
        [A::Empty, A::Truncate, A::Drop]
    );
    assert_eq!(plan("sqlite", vec![table("orders")]).actions(), [A::Empty, A::Drop]);
    let sequence = target(SidebarCursor::ObjectItem {
        kind: ObjectKind::Sequences,
        index: 0,
    });
    assert_eq!(plan("postgres", vec![sequence]).actions(), [A::Drop]);
}

#[test]
fn postgres_changes_several_tables_in_one_statement() {
    let plan = plan("postgres", vec![table("orders"), table("we\"ird")]);
    assert_eq!(
        plan.sql(DestroyAction::Drop, false).unwrap(),
        "DROP TABLE \"public\".\"orders\", \"public\".\"we\"\"ird\";"
    );
    assert_eq!(
        plan.sql(DestroyAction::Truncate, true).unwrap(),
        "TRUNCATE TABLE \"public\".\"orders\", \"public\".\"we\"\"ird\" CASCADE;"
    );
}

#[test]
fn cascade_is_ignored_where_it_does_not_exist() {
    let sqlite = plan("sqlite", vec![table("orders")]);
    assert!(!sqlite.supports_cascade(DestroyAction::Drop));
    assert!(!sqlite.sql(DestroyAction::Drop, true).unwrap().contains("CASCADE"));
    let postgres = plan("postgres", vec![table("orders")]);
    assert!(!postgres.supports_cascade(DestroyAction::Empty));
    assert!(!postgres.sql(DestroyAction::Empty, true).unwrap().contains("CASCADE"));
}

#[test]
fn dialog_says_what_is_lost() {
    let one = plan("postgres", vec![table("orders")]);
    assert_eq!(one.subject(), "table public.orders");
    assert!(one.consequence(DestroyAction::Empty, false).contains("structure stay"));
    assert!(one.consequence(DestroyAction::Drop, true).contains("CASCADE"));
    assert_eq!(plan("postgres", vec![table("a"), table("b")]).subject(), "2 tables");
}

#[test]
fn owned_sequence_names_the_column_that_uses_it() {
    let sequence = target(SidebarCursor::ObjectItem {
        kind: ObjectKind::Sequences,
        index: 0,
    });
    assert_eq!(
        plan("postgres", vec![sequence]).owner_note(&summary()).as_deref(),
        Some("Used by public.orders.id.")
    );
    assert_eq!(plan("postgres", vec![table("orders")]).owner_note(&summary()), None);
}

#[test]
fn only_dropped_relations_close_their_tabs() {
    let orders = plan("postgres", vec![table("orders")]);
    assert!(orders.affects("public", "orders") && !orders.affects("public", "customers"));
    assert!(orders.removes_relations(DestroyAction::Drop));
    assert!(!orders.removes_relations(DestroyAction::Truncate));

    let column = target(SidebarCursor::Column {
        table_id: "public.orders".into(),
        column_index: 0,
    });
    let column = plan("postgres", vec![column]);
    assert!(column.affects("public", "orders"));
    assert!(!column.removes_relations(DestroyAction::Drop));

    let schema = target(SidebarCursor::Schema("public".into()));
    assert!(plan("postgres", vec![schema]).affects("public", "anything"));
}
