use super::*;

#[test]
fn only_several_rows_need_the_typed_phrase() {
    assert_eq!(delete_phrase(1), None);
    assert_eq!(delete_phrase(12).as_deref(), Some("DELETE 12"));
}

#[test]
fn referencing_tables_are_named_up_to_a_limit() {
    assert_eq!(reference_warning(&[]), None);
    let one = reference_warning(&["public.orders".to_owned()]).unwrap();
    assert!(one.starts_with("Rows in public.orders may point at them."));

    let many: Vec<String> = (0..MAX_NAMED + 2).map(|index| format!("public.t{index}")).collect();
    let warning = reference_warning(&many).unwrap();
    assert!(warning.contains("public.t4 and 2 more"));
    assert!(!warning.contains("public.t5"));
}
