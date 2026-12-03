// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
use egui::{Align2, Color32, CornerRadius, Pos2, Response, RichText, Sense, Stroke, Ui, Vec2};

use super::{
    config::{
        ACTIVITY_ACCENT_RADIUS, ACTIVITY_BAR_ITEMS, CONNECTION_DOT_BOX_SIZE, CONNECTION_DOT_RADIUS,
        STATUS_BAR_ICON_SLOT_WIDTH,
    },
    handler::{
        activity_accent_rect, activity_item_rect, activity_item_start_y, connection_health_label, is_latency_warning,
        left_status_items_limit, next_activity_item_y, next_status_item_cursor, right_status_block_width,
        right_status_item_start, status_item_width, status_text_top, ActivityBarItemKind, ConnectionHealth,
        StatusBarItem,
    },
};
use crate::{tokens::*, DbProTheme};

// ── StatusBar Component ──────────────────────────────────────────────────────

pub struct StatusBar<'a> {
    left_items: &'a [StatusBarItem],
    right_items: &'a [StatusBarItem],
    theme: DbProTheme,
}

impl<'a> StatusBar<'a> {
    pub fn new(left_items: &'a [StatusBarItem], right_items: &'a [StatusBarItem], theme: DbProTheme) -> Self {
        Self {
            left_items,
            right_items,
            theme,
        }
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), STATUS_BAR_HEIGHT), Sense::hover());

        // Background & border top
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, self.theme.surface_panel);
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            Stroke::new(STROKE_THIN, self.theme.border_subtle),
        );

        // The right block is measured before painting so left items can stop at its left edge
        // instead of colliding with it; clipped left items collapse into a "…" indicator.
        let right_block_width = right_status_block_width(
            &self
                .right_items
                .iter()
                .map(|item| self.measure_status_item(ui, item))
                .collect::<Vec<_>>(),
        );
        let left_limit =
            left_status_items_limit(rect.right() - SPACE_MD, right_block_width, !self.right_items.is_empty());

        // Left items
        let mut x_cursor = rect.left() + SPACE_MD;
        let center_y = rect.center().y;

        for (index, item) in self.left_items.iter().enumerate() {
            let item_w = self.measure_status_item(ui, item);
            if x_cursor + item_w > left_limit {
                self.paint_status_overflow(ui, x_cursor, center_y, &self.left_items[index..]);
                break;
            }
            let item_w =
                self.paint_status_item(ui, item, x_cursor, center_y, ui.scope_id().with(("left-status", index)));
            x_cursor = next_status_item_cursor(x_cursor, item_w);
        }

        // Right items
        let mut r_cursor = rect.right() - SPACE_MD;
        for (index, item) in self.right_items.iter().enumerate().rev() {
            let item_w = self.measure_status_item(ui, item);
            r_cursor = right_status_item_start(r_cursor, item_w);
            if r_cursor < rect.left() + SPACE_MD {
                break;
            }
            self.paint_status_item(
                ui,
                item,
                r_cursor,
                center_y,
                ui.scope_id().with(("right-status", index)),
            );
            r_cursor -= SPACE_MD;
        }

        resp
    }

    fn paint_status_overflow(&self, ui: &mut Ui, x: f32, center_y: f32, remaining: &[StatusBarItem]) {
        let galley = ui
            .painter()
            .layout_no_wrap("…".to_owned(), font_caption(), self.theme.text_tertiary);
        let width = galley.size().x;
        ui.painter().galley(
            Pos2::new(x, status_text_top(center_y, galley.size().y)),
            galley,
            Color32::PLACEHOLDER,
        );
        let hit_rect = egui::Rect::from_min_size(
            Pos2::new(x, center_y - STATUS_BAR_HEIGHT * 0.5),
            Vec2::new(width, STATUS_BAR_HEIGHT),
        );
        let response = ui.interact(hit_rect, ui.scope_id().with("left-status-overflow"), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "…"));
        let hidden = remaining
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        response.on_hover_text(format!("More: {hidden}"));
    }

    fn measure_status_item(&self, ui: &Ui, item: &StatusBarItem) -> f32 {
        let text_galley = ui
            .painter()
            .layout_no_wrap(item.text.clone(), font_caption(), self.theme.text_secondary);
        status_item_width(text_galley.size().x, item.icon.is_some())
    }

    fn paint_status_item(&self, ui: &mut Ui, item: &StatusBarItem, x: f32, center_y: f32, id: egui::Id) -> f32 {
        let mut cur_x = x;
        let color = if item.is_accent {
            self.theme.accent
        } else {
            self.theme.text_secondary
        };

        if let Some(icon) = item.icon {
            ui.painter().text(
                Pos2::new(cur_x, center_y),
                Align2::LEFT_CENTER,
                char::from(icon).to_string(),
                font_icon(ICON_XS),
                color,
            );
            cur_x += STATUS_BAR_ICON_SLOT_WIDTH;
        }

        let galley = ui.painter().layout_no_wrap(item.text.clone(), font_caption(), color);
        let w = galley.size().x;
        ui.painter().galley(
            Pos2::new(cur_x, status_text_top(center_y, galley.size().y)),
            galley,
            Color32::PLACEHOLDER,
        );
        cur_x += w;

        let width = cur_x - x;
        let hit_rect = egui::Rect::from_min_size(
            Pos2::new(x, center_y - STATUS_BAR_HEIGHT * 0.5),
            Vec2::new(width, STATUS_BAR_HEIGHT),
        );
        let response = ui.interact(hit_rect, id, Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &item.text));
        if let Some(tooltip) = &item.tooltip {
            response.on_hover_text(tooltip);
        }
        width
    }
}

// ── ActivityBar Component ───────────────────────────────────────────────────

pub struct ActivityBar {
    selected: ActivityBarItemKind,
    theme: DbProTheme,
}

impl ActivityBar {
    pub fn new(selected: ActivityBarItemKind, theme: DbProTheme) -> Self {
        Self { selected, theme }
    }

    pub fn show(self, ui: &mut Ui) -> Option<ActivityBarItemKind> {
        let mut clicked = None;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ACTIVITY_BAR_WIDTH, ui.available_height()), Sense::hover());

        // Sidebar background
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, self.theme.surface_editor);
        ui.painter().vline(
            rect.right(),
            rect.y_range(),
            Stroke::new(STROKE_THIN, self.theme.border_subtle),
        );

        let mut y = activity_item_start_y(rect.top());
        for item in ACTIVITY_BAR_ITEMS {
            let is_selected = self.selected == item.kind;
            let item_rect = activity_item_rect(rect.left(), y);
            let resp = ui.interact(item_rect, ui.scope_id().with(item.tooltip), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, item.tooltip));
            let has_focus = resp.has_focus();

            if (resp.hovered() || has_focus) && !is_selected {
                ui.painter()
                    .rect_filled(item_rect, CornerRadius::same(RADIUS_SM as u8), self.theme.surface_hover);
            }

            if is_selected {
                ui.painter().rect_filled(
                    item_rect,
                    CornerRadius::same(RADIUS_SM as u8),
                    self.theme.surface_active,
                );
                // Left accent bar
                ui.painter().rect_filled(
                    activity_accent_rect(rect.left(), y),
                    CornerRadius::same(ACTIVITY_ACCENT_RADIUS as u8),
                    self.theme.accent,
                );
            }
            if has_focus {
                crate::components::interact::paint_focus_ring(ui, item_rect, RADIUS_SM, self.theme);
            }

            let icon_color = if is_selected {
                self.theme.accent
            } else if resp.hovered() || has_focus {
                self.theme.text_primary
            } else {
                self.theme.text_secondary
            };

            ui.painter().text(
                item_rect.center(),
                Align2::CENTER_CENTER,
                char::from(item.icon).to_string(),
                font_icon(ICON_TOOLBAR),
                icon_color,
            );

            if resp.clicked() {
                clicked = Some(item.kind);
            }

            y = next_activity_item_y(y);
        }

        clicked
    }
}

// ── ConnectionIndicator Component ───────────────────────────────────────────

pub struct ConnectionIndicator<'a> {
    name: &'a str,
    driver: &'a str,
    health: ConnectionHealth,
    latency_ms: Option<u32>,
    theme: DbProTheme,
}

impl<'a> ConnectionIndicator<'a> {
    pub fn new(name: &'a str, driver: &'a str, health: ConnectionHealth, theme: DbProTheme) -> Self {
        Self {
            name,
            driver,
            health,
            latency_ms: None,
            theme,
        }
    }

    pub fn latency(mut self, latency_ms: u32) -> Self {
        self.latency_ms = Some(latency_ms);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let health_label = connection_health_label(self.health);
        let accessible_label = match self.latency_ms {
            Some(latency_ms) => format!(
                "{}, {}, {}, {} milliseconds",
                self.name, self.driver, health_label, latency_ms
            ),
            None => format!("{}, {}, {}", self.name, self.driver, health_label),
        };
        let dot_color = match self.health {
            ConnectionHealth::Healthy => self.theme.success,
            ConnectionHealth::Degraded => self.theme.warning,
            ConnectionHealth::Disconnected => self.theme.danger,
        };

        let frame = egui::Frame::NONE
            .fill(self.theme.surface_panel)
            .stroke(Stroke::new(STROKE_THIN, self.theme.border_default))
            .corner_radius(CornerRadius::same(RADIUS_MD as u8))
            .inner_margin(egui::Margin::symmetric(SPACE_MD as i8, SPACE_SM as i8));

        let response = frame
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Dot
                    let (dot_rect, _) = ui.allocate_exact_size(
                        Vec2::new(CONNECTION_DOT_BOX_SIZE, CONNECTION_DOT_BOX_SIZE),
                        Sense::hover(),
                    );
                    ui.painter()
                        .circle_filled(dot_rect.center(), CONNECTION_DOT_RADIUS, dot_color);
                    ui.add_space(SPACE_XS);

                    // Name
                    ui.label(
                        RichText::new(self.name)
                            .size(FONT_SIZE_UI_LABEL)
                            .strong()
                            .color(self.theme.text_primary),
                    );

                    // Driver tag
                    ui.add_space(SPACE_XS);
                    ui.label(
                        RichText::new(format!("[{}]", self.driver))
                            .size(FONT_SIZE_CAPTION)
                            .monospace()
                            .color(self.theme.text_tertiary),
                    );

                    // Latency
                    if let Some(ms) = self.latency_ms {
                        ui.add_space(SPACE_SM);
                        ui.label(RichText::new(format!("{}ms", ms)).size(FONT_SIZE_CAPTION).color(
                            if is_latency_warning(ms) {
                                self.theme.warning
                            } else {
                                self.theme.text_secondary
                            },
                        ));
                    }
                });
            })
            .response;
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &accessible_label));
        response
    }
}
