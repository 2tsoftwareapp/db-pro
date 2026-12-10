use super::*;

#[test]
fn virtual_group_crud_and_membership_preserve_tables() {
    let mut cfg = SidebarVirtualGroupConfig::default();
    assert!(create_virtual_group(&mut cfg, "   ").is_none());

    let core_id = create_virtual_group(&mut cfg, "Core").expect("group id");
    let billing_id = create_virtual_group(&mut cfg, "Billing").expect("group id");
    assert!(cfg.enabled);
    assert_eq!(cfg.groups.len(), 2);

    let tables = vec!["public.orders".to_owned(), "public.payments".to_owned()];
    assign_tables_to_group(&mut cfg, &core_id, &tables);
    assert_eq!(cfg.groups[0].tables.len(), 2);

    // Moving to another group automatically removes from the old group (no duplicates).
    assign_tables_to_group(&mut cfg, &billing_id, &["public.payments".to_owned()]);
    assert_eq!(cfg.groups[0].tables, vec!["public.orders"]);
    assert_eq!(cfg.groups[1].tables, vec!["public.payments"]);

    remove_tables_from_groups(&mut cfg, &["public.orders".to_owned()]);
    assert!(cfg.groups[0].tables.is_empty());

    assert!(delete_virtual_group(&mut cfg, &billing_id));
    assert_eq!(cfg.groups.len(), 1);
}

#[test]
fn display_table_name_strips_matching_prefix_safely() {
    let prefixes = vec!["tbl_".to_owned(), "app_".to_owned()];
    assert_eq!(display_table_name("tbl_orders", &prefixes), "orders");
    assert_eq!(display_table_name("app_users", &prefixes), "users");
    // Never collapses a table name to empty.
    assert_eq!(display_table_name("tbl_", &prefixes), "tbl_");
    assert_eq!(display_table_name("customers", &prefixes), "customers");
}
