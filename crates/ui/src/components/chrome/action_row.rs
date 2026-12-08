use super::config::TOOLBAR_ITEM_GAP;
use crate::components::responsive_layout::finite_nonnegative;

/// Minimum widths used to decide how an action row should adapt.
#[derive(Clone, Copy, Debug)]
pub struct ActionRowWidths {
    pub context: f32,
    pub input: f32,
    pub primary: f32,
    pub secondary: f32,
    pub overflow_trigger: f32,
    pub gap: f32,
}

impl Default for ActionRowWidths {
    fn default() -> Self {
        Self {
            context: 0.0,
            input: 0.0,
            primary: 0.0,
            secondary: 0.0,
            overflow_trigger: 0.0,
            gap: TOOLBAR_ITEM_GAP,
        }
    }
}

/// Layout decisions for the context, input, primary and secondary action groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionRowMetrics {
    pub context_wraps: bool,
    pub input_wraps: bool,
    pub primary_wraps: bool,
    pub secondary_overflow: bool,
}

/// Decide how ordered action groups adapt to the immediate parent's width.
///
/// Secondary actions move to caller-owned overflow first, then the input and
/// context groups wrap. Primary actions remain visible and wrap only when their
/// minimum width cannot fit alongside the overflow trigger.
pub fn action_row_metrics(available_width: f32, widths: ActionRowWidths) -> ActionRowMetrics {
    let available = finite_nonnegative(available_width);
    let context = finite_nonnegative(widths.context);
    let input = finite_nonnegative(widths.input);
    let primary = finite_nonnegative(widths.primary);
    let secondary = finite_nonnegative(widths.secondary);
    let overflow_trigger = finite_nonnegative(widths.overflow_trigger);
    let gap = finite_nonnegative(widths.gap);

    if groups_fit(available, &[context, input, primary, secondary], gap) {
        return ActionRowMetrics::default();
    }

    let secondary_overflow = secondary > 0.0;
    let overflow = if secondary_overflow { overflow_trigger } else { 0.0 };
    if groups_fit(available, &[context, input, primary, overflow], gap) {
        return ActionRowMetrics {
            secondary_overflow,
            ..ActionRowMetrics::default()
        };
    }

    let input_wraps = input > 0.0;
    if groups_fit(available, &[context, primary, overflow], gap) {
        return ActionRowMetrics {
            input_wraps,
            secondary_overflow,
            ..ActionRowMetrics::default()
        };
    }

    let context_wraps = context > 0.0;
    if groups_fit(available, &[primary, overflow], gap) {
        return ActionRowMetrics {
            context_wraps,
            input_wraps,
            secondary_overflow,
            ..ActionRowMetrics::default()
        };
    }

    ActionRowMetrics {
        context_wraps,
        input_wraps,
        primary_wraps: primary > 0.0,
        secondary_overflow,
    }
}

fn groups_fit(available_width: f32, groups: &[f32], gap: f32) -> bool {
    let visible_groups = groups.iter().copied().filter(|width| *width > 0.0);
    let (total_width, count) = visible_groups.fold((0.0, 0), |(total, count), width| (total + width, count + 1));
    count == 0 || total_width + gap * (count - 1) as f32 <= available_width
}

#[cfg(test)]
#[path = "tests/action_row_tests.rs"]
mod tests;
