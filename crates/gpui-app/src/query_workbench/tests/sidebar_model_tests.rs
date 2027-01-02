use super::super::sidebar_filter::SidebarSearchMode;
use super::super::sidebar_fixture::{summary, table as schema_table};
use super::*;

fn table(name: &str, columns: &[&str]) -> UiTableSummary {
    schema_table("public", name, columns)
}

/// Owned inputs of an [`ExplorerTreeQuery`], with `public` open and nothing else touched.
struct Tree {
    summary: UiSchemaSummary,
    open_schemas: HashSet<String>,
    toggled_groups: HashSet<(String, ObjectKind)>,
    expanded_tables: HashSet<String>,
    collapsed_column_matches: HashSet<String>,
    expanded_sections: HashSet<String>,
    visible_kinds: HashSet<ObjectKind>,
    sort_order: SidebarSortOrder,
    filter: &'static str,
    persistent: SidebarTableNameFilter,
    active_schema: Option<&'static str>,
    hidden_table_ids: HashSet<String>,
}

impl Tree {
    fn new(summary: UiSchemaSummary) -> Self {
        Self {
            summary,
            open_schemas: HashSet::from(["public".to_owned()]),
            toggled_groups: HashSet::new(),
            expanded_tables: HashSet::new(),
            collapsed_column_matches: HashSet::new(),
            expanded_sections: HashSet::new(),
            visible_kinds: HashSet::new(),
            sort_order: SidebarSortOrder::Default,
            filter: "",
            persistent: SidebarTableNameFilter::default(),
            active_schema: None,
            hidden_table_ids: HashSet::new(),
        }
    }

    fn rows(&self) -> Vec<SidebarRow> {
        build_explorer_rows(&ExplorerTreeQuery {
            summary: &self.summary,
            open_schemas: &self.open_schemas,
            toggled_groups: &self.toggled_groups,
            expanded_tables: &self.expanded_tables,
            collapsed_column_matches: &self.collapsed_column_matches,
            expanded_sections: &self.expanded_sections,
            visible_kinds: &self.visible_kinds,
            sort_order: self.sort_order,
            matcher: &SidebarQueryMatcher::compile(self.filter, SidebarSearchMode::Contains),
            persistent: &self.persistent,
            active_schema: self.active_schema,
            hidden_table_ids: &self.hidden_table_ids,
        })
    }

    /// The visible rows as indented text, which keeps the expected trees readable.
    fn outline(&self) -> Vec<String> {
        let label = |row: &SidebarRow| match row {
            SidebarRow::Schema { name } => name.clone(),
            SidebarRow::ObjectGroup { kind, count, .. } => format!("{} {count}", kind.label()),
            SidebarRow::ObjectItem { kind, index } => kind.object_ref(&self.summary, *index).unwrap().name.to_owned(),
            SidebarRow::Table { index, .. } => self.summary.table_details[*index].name.clone(),
            SidebarRow::Column {
                table_index,
                column_index,
                ..
            } => self.summary.table_details[*table_index].columns[*column_index]
                .name
                .clone(),
            SidebarRow::TableSection { section, count, .. } => format!("{} {count}", section.label()),
            SidebarRow::Index { index_pos, .. } => self.summary.indexes[*index_pos].name.clone(),
            SidebarRow::ForeignKey {
                table_index, fk_index, ..
            } => self.summary.table_details[*table_index].foreign_keys[*fk_index]
                .name
                .clone(),
            SidebarRow::Trigger { trigger_index, .. } => self.summary.triggers[*trigger_index].name.clone(),
        };
        self.rows()
            .iter()
            .map(|row| format!("{}{}", "  ".repeat(row.depth()), label(row)))
            .collect()
    }
}

#[test]
fn object_kinds_have_distinct_icons() {
    let paths = ObjectKind::ALL.map(|kind| gpui_kit::assets::IconNamed::path(object_icon(kind)));
    for (index, path) in paths.iter().enumerate() {
        assert!(!paths[..index].contains(path));
    }
}

#[test]
fn column_badges_detect_pk_fk_and_nullable() {
    let column = UiSchemaColumn {
        name: "owner_id".into(),
        data_type: "integer".into(),
        nullable: true,
        is_primary_key: true,
    };
    assert_eq!(
        column_badges(&column, true),
        vec![ColumnBadge::Pk, ColumnBadge::Fk, ColumnBadge::Nullable]
    );
    assert_eq!(
        column_badges(&column, false),
        vec![ColumnBadge::Pk, ColumnBadge::Nullable]
    );
}

#[test]
fn pin_toggle_and_locate_table_in_sql_work() {
    let mut pins = Vec::new();
    assert!(toggle_pinned_table(&mut pins, "main.orders"));
    assert_eq!(pins, vec!["main.orders"]);
    assert!(!toggle_pinned_table(&mut pins, "main.orders"));
    assert!(pins.is_empty());

    let tables = [table("customers", &["id"]), table("orders", &["id", "customer_id"])];
    let sql = "SELECT * FROM public.orders o JOIN customers c ON o.customer_id = c.id";
    // Cursor on "customers"
    let cust_pos = sql.find("customers").unwrap() + 3;
    assert_eq!(
        locate_table_in_sql(sql, cust_pos, &tables),
        Some("public.customers".into())
    );
    // Cursor on "SELECT" falls back to first referenced table ("public.orders")
    assert_eq!(locate_table_in_sql(sql, 2, &tables), Some("public.orders".into()));
    assert_eq!(locate_table_in_sql("", 0, &tables), None);
}

#[test]
fn schema_lists_every_group_with_counts_and_design_defaults() {
    assert_eq!(
        Tree::new(summary()).outline(),
        [
            "public",
            "  Tables 2",
            "    orders",
            "    customers",
            "  Views 1",
            "    active_orders",
            "  Functions 1",
            "    calc_tax",
            "  Triggers 1",
            "  Sequences 1",
            "  Indexes 1",
            "audit",
        ]
    );
}

#[test]
fn toggled_groups_flip_their_default_for_one_schema_only() {
    let mut tree = Tree::new(summary());
    tree.toggled_groups = HashSet::from([
        ("public".to_owned(), ObjectKind::Tables),
        ("public".to_owned(), ObjectKind::Sequences),
        ("audit".to_owned(), ObjectKind::Views),
    ]);
    let outline = tree.outline();
    assert!(!outline.contains(&"    orders".to_owned()));
    assert!(outline.contains(&"    orders_id_seq".to_owned()));
    assert!(outline.contains(&"    active_orders".to_owned()));
}

#[test]
fn empty_schema_still_shows_that_it_has_no_tables() {
    let mut tree = Tree::new(summary());
    tree.open_schemas = HashSet::from(["audit".to_owned()]);
    assert_eq!(tree.outline(), ["public", "audit", "  Tables 0"]);
}

#[test]
fn expanded_table_lists_columns_then_closed_member_sections() {
    let mut tree = Tree::new(summary());
    tree.visible_kinds = HashSet::from([ObjectKind::Tables]);
    tree.active_schema = Some("public");
    tree.expanded_tables = HashSet::from(["public.orders".to_owned()]);
    tree.expanded_sections = HashSet::from([
        TableSectionKind::Indexes.key_for("public.orders"),
        TableSectionKind::Triggers.key_for("public.orders"),
    ]);
    assert_eq!(
        tree.outline(),
        [
            "public",
            "  Tables 2",
            "    orders",
            "      id",
            "      customer_id",
            "      Indexes 1",
            "        orders_customer_idx",
            "      Foreign Keys 1",
            "      Triggers 1",
            "        orders_touch",
            "    customers",
        ]
    );
    let rows = tree.rows();
    assert!(is_open_row(&rows, 2));
    assert!(!is_open_row(&rows, 7));
    assert!(!is_open_row(&rows, rows.len() - 1));
}

#[test]
fn filter_opens_matching_groups_and_drops_schemas_without_a_match() {
    let mut tree = Tree::new(summary());
    tree.open_schemas.clear();
    tree.filter = "ORDERS_";
    assert_eq!(
        tree.outline(),
        [
            "public",
            "  Triggers 1",
            "    orders_touch",
            "  Sequences 1",
            "    orders_id_seq",
            "  Indexes 1",
            "    orders_customer_idx",
        ]
    );
}

#[test]
fn column_match_keeps_its_table_and_hides_the_other_columns() {
    let mut tree = Tree::new(summary());
    tree.filter = "email";
    assert_eq!(tree.outline(), ["public", "  Tables 1", "    customers", "      email"]);
}

#[test]
fn collapsing_a_column_match_keeps_its_table_in_the_filtered_tree() {
    let mut tree = Tree::new(summary());
    tree.filter = "email";
    tree.collapsed_column_matches.insert("public.customers".into());

    assert_eq!(tree.outline(), ["public", "  Tables 1", "    customers"]);
}

#[test]
fn sort_order_applies_inside_a_group() {
    let mut tree = Tree::new(summary());
    tree.visible_kinds = HashSet::from([ObjectKind::Tables]);
    tree.active_schema = Some("public");
    tree.sort_order = SidebarSortOrder::Asc;
    assert_eq!(tree.outline()[2..], ["    customers", "    orders"]);
    tree.sort_order = SidebarSortOrder::Desc;
    assert_eq!(tree.outline()[2..], ["    orders", "    customers"]);
}

#[test]
fn grouped_tables_leave_the_tree_until_a_search_looks_for_them() {
    let mut tree = Tree::new(summary());
    tree.hidden_table_ids = HashSet::from(["public.orders".to_owned()]);
    let outline = tree.outline();
    assert!(outline.contains(&"  Tables 1".to_owned()));
    assert!(!outline.contains(&"    orders".to_owned()));
    tree.filter = "orders";
    assert!(tree.outline().contains(&"    orders".to_owned()));
}

#[test]
fn excluded_table_names_also_hide_the_members_of_those_tables() {
    let mut tree = Tree::new(summary());
    tree.persistent.exclude = vec!["orders".into()];
    let outline = tree.outline();
    assert!(outline.contains(&"  Tables 1".to_owned()));
    assert!(!outline
        .iter()
        .any(|row| row.contains("Indexes") || row.contains("Triggers")));
    assert!(outline.contains(&"  Sequences 1".to_owned()));
}

#[test]
fn objects_of_an_unlisted_schema_are_not_lost() {
    let mut tree = Tree::new(summary());
    tree.summary.schemas.clear();
    assert_eq!(tree.outline()[..2], ["public", "  Tables 2"]);
}

#[test]
fn row_counts_are_shortened_like_the_design() {
    for (count, text) in [
        (0, "0"),
        (940, "940"),
        (1_000, "1k"),
        (48_213, "48.2k"),
        (194_800, "194k"),
        (2_450_000, "2.4m"),
    ] {
        assert_eq!(compact_count(count), text);
    }
}

#[test]
fn large_schema_five_thousand_tables_builds_and_filters_fast() {
    let mut tree = Tree::new(UiSchemaSummary {
        table_details: (0..5_000)
            .map(|i| schema_table(&format!("schema_{}", i % 10), &format!("tbl_record_{i:04}"), &["id"]))
            .collect(),
        ..Default::default()
    });
    tree.filter = "record_499";
    let started = std::time::Instant::now();
    let rows = tree.rows();
    let elapsed = started.elapsed();
    assert!(rows
        .iter()
        .any(|row| matches!(row, SidebarRow::Table { id, .. } if id.ends_with("tbl_record_4999"))));
    assert!(elapsed.as_millis() < 500, "5k table filter took {elapsed:?}");
}

/// Timing probe, not a pass/fail check. Run with `cargo test --release -- --ignored perf_ --nocapture`.
#[test]
#[ignore]
fn perf_explorer_rows() {
    let columns = [
        "id",
        "customer_id",
        "created_at",
        "status",
        "total",
        "note",
        "updated_at",
        "owner",
    ];
    for count in [1_000usize, 10_000] {
        let mut schema = summary();
        schema.table_details = (0..count).map(|i| table(&format!("table_{i}"), &columns)).collect();
        schema.tables = (0..count).map(|i| format!("public.table_{i}")).collect();
        let mut tree = Tree::new(schema);
        tree.filter = "table_1";
        let start = std::time::Instant::now();
        for _ in 0..20 {
            std::hint::black_box(tree.rows());
        }
        println!(
            "explorer rows, {count} tables, filtered: {:?} per rebuild",
            start.elapsed() / 20
        );
        tree.filter = "";
        let start = std::time::Instant::now();
        for _ in 0..20 {
            std::hint::black_box(tree.rows());
        }
        println!(
            "explorer rows, {count} tables, unfiltered: {:?} per rebuild",
            start.elapsed() / 20
        );
    }
}
