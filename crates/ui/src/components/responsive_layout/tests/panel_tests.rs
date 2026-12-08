use super::*;

#[test]
fn panel_policy_uses_inline_when_both_minimums_fit() {
    let metrics = PanelPolicy::new(500.0, 250.0).resolve(1_000.0, true);

    assert_eq!(metrics.presentation, PanelPresentation::Inline);
    assert_eq!(metrics.primary_width, 550.0);
    assert_eq!(metrics.panel_width, 450.0);
}

#[test]
fn panel_policy_respects_maximum_fraction() {
    let metrics = PanelPolicy::new(700.0, 200.0)
        .max_panel_fraction(0.25)
        .resolve(1_200.0, true);

    assert_eq!(metrics.presentation, PanelPresentation::Inline);
    assert_eq!(metrics.panel_width, 300.0);
    assert_eq!(metrics.primary_width + metrics.panel_width, 1_200.0);
}

#[test]
fn panel_policy_uses_overlay_when_inline_does_not_fit() {
    let metrics = PanelPolicy::new(400.0, 200.0).resolve(500.0, true);

    assert_eq!(metrics.presentation, PanelPresentation::Overlay);
    assert_eq!(metrics.primary_width, 500.0);
    assert_eq!(metrics.panel_width, 225.0);
}

#[test]
fn panel_policy_collapses_when_overlay_minimum_does_not_fit() {
    let metrics = PanelPolicy::new(300.0, 200.0).resolve(320.0, true);

    assert_eq!(metrics.presentation, PanelPresentation::Collapsed);
    assert_eq!(metrics.primary_width, 320.0);
    assert_eq!(metrics.panel_width, 0.0);
}

#[test]
fn panel_policy_normalizes_invalid_widths() {
    let metrics = PanelPolicy::new(f32::NAN, f32::INFINITY).resolve(f32::INFINITY, true);

    assert_eq!(metrics.presentation, PanelPresentation::Collapsed);
    assert_eq!(metrics.primary_width, 0.0);
    assert_eq!(metrics.panel_width, 0.0);
}

#[test]
fn panel_policy_collapses_when_not_requested_visible() {
    let metrics = PanelPolicy::new(500.0, 250.0).resolve(1_000.0, false);

    assert_eq!(metrics.presentation, PanelPresentation::Collapsed);
    assert_eq!(metrics.primary_width, 1_000.0);
    assert_eq!(metrics.panel_width, 0.0);
}
