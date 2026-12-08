use super::*;

#[test]
fn action_row_keeps_all_groups_inline_when_width_fits() {
    let metrics = action_row_metrics(
        600.0,
        ActionRowWidths {
            context: 100.0,
            input: 150.0,
            primary: 180.0,
            secondary: 90.0,
            overflow_trigger: 24.0,
            gap: 8.0,
        },
    );

    assert_eq!(metrics, ActionRowMetrics::default());
}

#[test]
fn action_row_overflows_secondary_before_wrapping_inputs() {
    let metrics = action_row_metrics(
        300.0,
        ActionRowWidths {
            context: 100.0,
            input: 180.0,
            primary: 160.0,
            secondary: 120.0,
            overflow_trigger: 24.0,
            gap: 8.0,
        },
    );

    assert!(metrics.secondary_overflow);
    assert!(metrics.input_wraps);
    assert!(!metrics.context_wraps);
    assert!(!metrics.primary_wraps);
}

#[test]
fn action_row_wraps_context_before_primary_actions() {
    let metrics = action_row_metrics(
        160.0,
        ActionRowWidths {
            context: 100.0,
            input: 0.0,
            primary: 120.0,
            secondary: 0.0,
            overflow_trigger: 24.0,
            gap: 8.0,
        },
    );

    assert!(metrics.context_wraps);
    assert!(!metrics.primary_wraps);
}

#[test]
fn action_row_never_hides_primary_actions() {
    let metrics = action_row_metrics(
        100.0,
        ActionRowWidths {
            context: 0.0,
            input: 80.0,
            primary: 120.0,
            secondary: 90.0,
            overflow_trigger: 24.0,
            gap: 8.0,
        },
    );

    assert!(metrics.secondary_overflow);
    assert!(metrics.primary_wraps);
}
