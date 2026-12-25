use super::*;

#[test]
fn record_constraints_only_show_not_null_for_required_columns() {
    assert!(record_constraints(false, false, true).is_empty());
    assert_eq!(record_constraints(false, false, false), vec![RecordConstraint::NotNull]);
    assert_eq!(
        record_constraints(true, true, true),
        vec![RecordConstraint::PrimaryKey, RecordConstraint::ForeignKey]
    );
    assert_eq!(
        record_constraints(true, true, false),
        vec![
            RecordConstraint::PrimaryKey,
            RecordConstraint::ForeignKey,
            RecordConstraint::NotNull
        ]
    );
}

#[test]
fn record_steps_stop_at_the_ends() {
    let first = RecordNavigation::new(0, 3);
    assert_eq!(RecordStep::Previous.target(first), None);
    assert_eq!(RecordStep::Next.target(first), Some(1));
    assert_eq!(RecordStep::Last.target(first), Some(2));

    let last = RecordNavigation::new(2, 3);
    assert_eq!(RecordStep::First.target(last), Some(0));
    assert_eq!(RecordStep::Next.target(last), None);
}
