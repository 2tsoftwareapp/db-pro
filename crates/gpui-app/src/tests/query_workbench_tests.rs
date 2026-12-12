use super::*;

#[test]
fn script_rejects_bound_parameters_but_single_statement_run_keeps_them() {
    assert!(script_bind_error(true, 1).is_some());
    assert_eq!(script_bind_error(true, 0), None);
    assert_eq!(script_bind_error(false, 1), None);
}
