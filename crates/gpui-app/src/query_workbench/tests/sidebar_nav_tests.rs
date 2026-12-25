use super::*;

fn rows() -> Vec<SidebarRow> {
    let group = |kind, count| SidebarRow::ObjectGroup {
        schema: "public".into(),
        kind,
        count,
    };
    vec![
        SidebarRow::Schema { name: "public".into() },
        group(ObjectKind::Tables, 2),
        SidebarRow::Table {
            id: "public.orders".into(),
            index: 0,
        },
        SidebarRow::Column {
            table_id: "public.orders".into(),
            table_index: 0,
            column_index: 0,
        },
        SidebarRow::TableSection {
            table_id: "public.orders".into(),
            section: TableSectionKind::ForeignKeys,
            count: 1,
        },
        SidebarRow::ForeignKey {
            table_id: "public.orders".into(),
            table_index: 0,
            fk_index: 0,
        },
        SidebarRow::Table {
            id: "public.customers".into(),
            index: 1,
        },
        group(ObjectKind::Views, 1),
        SidebarRow::ObjectItem {
            kind: ObjectKind::Views,
            index: 0,
        },
        group(ObjectKind::Sequences, 1),
    ]
}

fn press(at: usize, key: SidebarKey) -> SidebarKeyEffect {
    let rows = rows();
    sidebar_key_effect(&rows, false, Some(&SidebarCursor::of(&rows[at])), key)
}

fn moved_to(index: usize) -> SidebarKeyEffect {
    SidebarKeyEffect::Move(SidebarCursor::of(&rows()[index]), index)
}

fn toggled(index: usize) -> SidebarKeyEffect {
    SidebarKeyEffect::Toggle(SidebarCursor::of(&rows()[index]))
}

#[test]
fn arrows_walk_rows_and_stop_at_the_ends() {
    assert_eq!(press(0, SidebarKey::Down), moved_to(1));
    assert_eq!(press(3, SidebarKey::Up), moved_to(2));
    assert_eq!(press(0, SidebarKey::Up), SidebarKeyEffect::None);
    assert_eq!(press(9, SidebarKey::Down), SidebarKeyEffect::None);
}

#[test]
fn right_opens_a_closed_row_then_enters_it() {
    assert_eq!(press(9, SidebarKey::Right), toggled(9));
    assert_eq!(press(6, SidebarKey::Right), toggled(6));
    assert_eq!(press(2, SidebarKey::Right), moved_to(3));
    assert_eq!(press(8, SidebarKey::Right), SidebarKeyEffect::None);
}

#[test]
fn left_closes_an_open_row_or_climbs_to_its_parent() {
    assert_eq!(press(2, SidebarKey::Left), toggled(2));
    assert_eq!(press(5, SidebarKey::Left), moved_to(4));
    assert_eq!(press(3, SidebarKey::Left), moved_to(2));
    assert_eq!(press(6, SidebarKey::Left), moved_to(1));
    assert_eq!(press(8, SidebarKey::Left), moved_to(7));
    assert_eq!(press(9, SidebarKey::Left), moved_to(0));
}

#[test]
fn left_only_climbs_while_a_search_keeps_rows_open() {
    let rows = rows();
    let cursor = SidebarCursor::of(&rows[2]);
    assert_eq!(
        sidebar_key_effect(&rows, true, Some(&cursor), SidebarKey::Left),
        moved_to(1)
    );
}

#[test]
fn enter_toggles_folders_and_activates_objects() {
    assert_eq!(press(1, SidebarKey::Enter), toggled(1));
    assert_eq!(press(4, SidebarKey::Enter), toggled(4));
    for object in [2, 3, 5, 8] {
        assert_eq!(
            press(object, SidebarKey::Enter),
            SidebarKeyEffect::Activate(SidebarCursor::of(&rows()[object]))
        );
    }
}

#[test]
fn stale_cursor_restarts_at_the_first_row() {
    let gone = SidebarCursor::Table("public.dropped".into());
    let press = |key| sidebar_key_effect(&rows(), false, Some(&gone), key);
    assert_eq!(press(SidebarKey::Down), moved_to(0));
    assert_eq!(press(SidebarKey::Enter), SidebarKeyEffect::None);
    assert_eq!(
        sidebar_key_effect(&[], false, None, SidebarKey::Down),
        SidebarKeyEffect::None
    );
    assert_eq!(SidebarKey::from_keystroke("enter"), Some(SidebarKey::Enter));
    assert_eq!(SidebarKey::from_keystroke("a"), None);
}

#[test]
fn only_cursors_with_a_name_survive_a_schema_reload() {
    let survives: Vec<bool> = rows()
        .iter()
        .map(|row| SidebarCursor::of(row).survives_reload())
        .collect();
    assert_eq!(
        survives,
        [true, true, true, false, true, false, true, true, false, true]
    );
}
