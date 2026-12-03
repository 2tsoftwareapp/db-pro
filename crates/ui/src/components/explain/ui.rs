// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
use egui::{CornerRadius, Id, Pos2, Rect, Response, RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};

use super::{config::*, handler::*};
use crate::{tokens::*, DbProTheme};

struct PlanRenderBudget {
    nodes_rendered: usize,
    truncation_notice_shown: bool,
}

pub struct ExplainPlanTree<'a> {
    root: &'a PlanNode,
    total_time_ms: f32,
    theme: DbProTheme,
    planning_time_ms: Option<f32>,
    has_runtime_stats: bool,
}

impl<'a> ExplainPlanTree<'a> {
    pub fn new(root: &'a PlanNode, total_time_ms: f32, theme: DbProTheme) -> Self {
        Self {
            root,
            total_time_ms,
            theme,
            planning_time_ms: None,
            has_runtime_stats: false,
        }
    }

    pub fn planning_time(mut self, time_ms: Option<f32>) -> Self {
        self.planning_time_ms = time_ms;
        self
    }

    pub fn has_runtime_stats(mut self, runtime: bool) -> Self {
        self.has_runtime_stats = runtime;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        // Seed semantic IDs once; descendant indices keep painter-only labels unique and stable per tree.
        let tree_id = ui.auto_id_with("explain_plan_tree");
        ui.skip_ahead_auto_ids(1);
        // Preserve PlanNode's public Vec<String> findings API; the shared sentinel prevents duplicate notices.
        let mut budget = PlanRenderBudget {
            nodes_rendered: 0,
            truncation_notice_shown: self
                .root
                .findings
                .iter()
                .any(|finding| finding == db_pro_core::domain::explain_plan::PLAN_TRUNCATION_MESSAGE),
        };
        let frame = egui::Frame::NONE
            .fill(self.theme.surface_panel)
            .stroke(Stroke::new(STROKE_THIN, self.theme.border_default))
            .corner_radius(CornerRadius::same(RADIUS_CARD as u8))
            .inner_margin(egui::Margin::same(SPACE_MD as i8));

        frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Header with high-tier summary stats (DataGrip/DBeaver parity)
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Execution Plan Analysis")
                            .size(FONT_SIZE_UI_LABEL)
                            .strong()
                            .color(self.theme.text_primary),
                    );

                    if self.has_runtime_stats {
                        let badge_galley = ui.painter().layout_no_wrap(
                            "EXPLAIN ANALYZE".to_owned(),
                            font_caption(),
                            self.theme.warning,
                        );
                        let badge_rect = Rect::from_min_size(
                            Pos2::new(ui.cursor().min.x, ui.cursor().min.y + EXPLAIN_BADGE_PAD_Y),
                            Vec2::new(badge_galley.size().x + EXPLAIN_BADGE_PAD_X, EXPLAIN_BADGE_HEIGHT),
                        );
                        ui.painter().rect_filled(
                            badge_rect,
                            CornerRadius::same(RADIUS_XS as u8),
                            self.theme.warning_soft(),
                        );
                        ui.painter().galley(
                            Pos2::new(
                                badge_rect.left() + EXPLAIN_BADGE_TEXT_PAD_X,
                                badge_rect.top() + EXPLAIN_BADGE_TEXT_TOP_OFFSET,
                            ),
                            badge_galley,
                            self.theme.warning,
                        );
                        label_painted_badge(ui, badge_rect, tree_id.with("analyze_badge"), "EXPLAIN ANALYZE");
                        ui.add_space(badge_rect.width() + SPACE_XS);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.has_runtime_stats {
                            format!("Total Exec: {:.2}ms", self.total_time_ms)
                        } else {
                            format!("Total Cost: {:.2}", self.total_time_ms)
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(label)
                                    .size(FONT_SIZE_CAPTION)
                                    .monospace()
                                    .strong()
                                    .color(self.theme.text_primary),
                            )
                            .truncate(),
                        );
                        if let Some(plan_time) = self.planning_time_ms {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("Planning: {:.2}ms · ", plan_time))
                                        .size(FONT_SIZE_CAPTION)
                                        .monospace()
                                        .color(self.theme.text_secondary),
                                )
                                .truncate(),
                            );
                        }
                    });
                });

                ui.add_space(SPACE_SM);

                egui::ScrollArea::both()
                    .id_salt(tree_id)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.render_node(ui, self.root, 0, tree_id, &mut budget));
            })
            .response
    }

    fn render_node(&self, ui: &mut Ui, node: &PlanNode, depth: usize, node_id: Id, budget: &mut PlanRenderBudget) {
        if budget.nodes_rendered >= db_pro_core::domain::explain_plan::MAX_EXPLAIN_PLAN_NODES {
            return;
        }
        budget.nodes_rendered += 1;
        let indent = depth as f32 * EXPLAIN_ROW_INDENT;

        // Calculate cost / time percentage for Flame Tree bar
        let node_val = if self.has_runtime_stats {
            node.actual_time_ms
        } else {
            node.cost_estimate
        };
        let metrics = flame_bar_metrics(node_val, self.total_time_ms, node.is_bottleneck, &self.theme);

        ui.horizontal(|ui| {
            if indent > 0.0 {
                ui.add_space(indent);
            }

            // Node Icon
            let (icon, icon_color) = node_icon_and_color(
                node.is_bottleneck,
                node.relation.is_some(),
                node.index_name.is_some(),
                &self.theme,
            );

            ui.label(
                RichText::new(char::from(icon).to_string())
                    .font(font_icon(ICON_SM))
                    .color(icon_color),
            );

            // Node title & relation/index
            ui.label(
                RichText::new(&node.node_type)
                    .size(FONT_SIZE_BODY_SM)
                    .strong()
                    .color(self.theme.text_primary),
            );

            if let Some(rel) = &node.relation {
                // Truncate with ellipsis instead of clipping mid-glyph; the
                // full name stays readable on hover (#355).
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("on {rel}"))
                            .size(FONT_SIZE_CAPTION)
                            .color(self.theme.text_secondary),
                    )
                    .truncate(),
                )
                .on_hover_text(rel);
            }

            if let Some(idx) = &node.index_name {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("using {idx}"))
                            .size(FONT_SIZE_CAPTION)
                            .monospace()
                            .color(self.theme.accent),
                    )
                    .truncate(),
                )
                .on_hover_text(idx);
            }

            // Visual Cost/Time Flame Bar
            let (bar_rect, bar_response) =
                ui.allocate_exact_size(Vec2::new(EXPLAIN_BAR_WIDTH, EXPLAIN_BAR_HEIGHT), Sense::hover());
            let metric_label = if self.has_runtime_stats {
                "Actual time share"
            } else {
                "Estimated cost share"
            };
            let accessible_bar_label = format!("{metric_label}: {:.0}%", metrics.percentage * 100.0);
            bar_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &accessible_bar_label));
            ui.painter().rect_filled(
                bar_rect,
                CornerRadius::same(EXPLAIN_BAR_ROUNDING as u8),
                self.theme.surface_active,
            );
            if should_render_flame_bar(metrics.percentage) {
                let fill_rect = Rect::from_min_size(
                    bar_rect.min,
                    Vec2::new(EXPLAIN_BAR_WIDTH * metrics.percentage, EXPLAIN_BAR_HEIGHT),
                );
                ui.painter()
                    .rect_filled(fill_rect, CornerRadius::same(EXPLAIN_BAR_ROUNDING as u8), metrics.color);
            }

            // Bottleneck badge
            if node.is_bottleneck {
                ui.add_space(SPACE_XXS);
                let badge_galley = ui
                    .painter()
                    .layout_no_wrap("Hotspot".to_owned(), font_caption(), self.theme.danger);
                let badge_rect = Rect::from_min_size(
                    Pos2::new(ui.cursor().min.x, ui.cursor().min.y + EXPLAIN_BADGE_PAD_Y),
                    Vec2::new(badge_galley.size().x + EXPLAIN_BADGE_PAD_X, EXPLAIN_BADGE_HEIGHT),
                );
                let fill = self.theme.danger_soft();
                ui.painter()
                    .rect_filled(badge_rect, CornerRadius::same(RADIUS_XS as u8), fill);
                ui.painter().galley(
                    Pos2::new(
                        badge_rect.left() + EXPLAIN_BADGE_TEXT_PAD_X,
                        badge_rect.top() + EXPLAIN_BADGE_TEXT_TOP_OFFSET,
                    ),
                    badge_galley,
                    self.theme.danger,
                );
                label_painted_badge(ui, badge_rect, node_id.with("hotspot_badge"), "Hotspot");
                ui.add_space(badge_rect.width() + SPACE_XS);
            }

            // Estimate skew warning badge (Actual rows vs Planned rows mismatch)
            if let Some(skew_text) = calculate_row_skew(node.rows_planned, node.rows_actual) {
                let badge_galley = ui
                    .painter()
                    .layout_no_wrap(skew_text.clone(), font_caption(), self.theme.warning);
                let badge_rect = Rect::from_min_size(
                    Pos2::new(ui.cursor().min.x, ui.cursor().min.y + EXPLAIN_BADGE_PAD_Y),
                    Vec2::new(badge_galley.size().x + EXPLAIN_SKEW_BADGE_PAD_X, EXPLAIN_BADGE_HEIGHT),
                );
                ui.painter().rect_filled(
                    badge_rect,
                    CornerRadius::same(RADIUS_XS as u8),
                    self.theme.warning_soft(),
                );
                ui.painter().galley(
                    Pos2::new(
                        badge_rect.left() + EXPLAIN_SKEW_BADGE_TEXT_PAD_X,
                        badge_rect.top() + EXPLAIN_BADGE_TEXT_TOP_OFFSET,
                    ),
                    badge_galley,
                    self.theme.warning,
                );
                label_painted_badge(ui, badge_rect, node_id.with("skew_badge"), &skew_text);
                ui.add_space(badge_rect.width() + SPACE_XS);
            }

            // Time & rows on right; reserve at least the measured stat width so narrow rows widen the
            // ScrollArea content instead of letting the right-aligned label slide under the badges.
            let stat_str = if self.has_runtime_stats {
                node_runtime_stat_text(
                    node.actual_time_ms,
                    metrics.percentage,
                    node.rows_actual,
                    node.actual_loops,
                )
            } else {
                node_stat_text(
                    false,
                    node.actual_time_ms,
                    node.cost_estimate,
                    metrics.percentage,
                    node.rows_actual,
                )
            };
            let stat_font = egui::FontId::monospace(FONT_SIZE_CAPTION);
            let stat_width = ui
                .painter()
                .layout_no_wrap(stat_str.clone(), stat_font, self.theme.text_tertiary)
                .size()
                .x;
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width().max(stat_width), ui.available_height()),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(stat_str)
                            .size(FONT_SIZE_CAPTION)
                            .monospace()
                            .color(self.theme.text_tertiary),
                    );
                },
            );
        });

        // Findings / advice for this specific node
        for finding in &node.findings {
            ui.horizontal(|ui| {
                ui.add_space(indent + EXPLAIN_FINDING_INDENT_OFFSET);
                ui.label(
                    RichText::new(format!("↳ {finding}"))
                        .size(FONT_SIZE_CAPTION)
                        .color(self.theme.warning),
                );
            });
        }

        ui.add_space(SPACE_XXS);

        for (child_index, child) in node.children.iter().enumerate() {
            if depth + 1 >= db_pro_core::domain::explain_plan::MAX_EXPLAIN_PLAN_DEPTH
                || budget.nodes_rendered >= db_pro_core::domain::explain_plan::MAX_EXPLAIN_PLAN_NODES
            {
                if !budget.truncation_notice_shown {
                    ui.horizontal(|ui| {
                        ui.add_space(indent + EXPLAIN_FINDING_INDENT_OFFSET);
                        ui.label(
                            RichText::new(db_pro_core::domain::explain_plan::PLAN_TRUNCATION_MESSAGE)
                                .size(FONT_SIZE_CAPTION)
                                .color(self.theme.text_tertiary),
                        );
                    });
                    budget.truncation_notice_shown = true;
                }
                return;
            }
            self.render_node(ui, child, depth + 1, node_id.with(child_index), budget);
        }
    }
}

fn label_painted_badge(ui: &mut Ui, rect: Rect, id: Id, label: &str) {
    // Painter-only text is not exposed to accessibility, so register a hover-only label on the same bounds.
    ui.interact(rect, id, Sense::hover())
        .widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
}

#[cfg(test)]
#[path = "tests/ui_tests.rs"]
mod tests;
