//! Native sidebar chrome: connection launcher and primary query action.
use super::sidebar_constants::{MIN_SELECTOR_W, NEW_QUERY_HEIGHT, PLUS_SLOT_W, SEARCH_SLOT_W, SELECTOR_H};
use super::*;
use crate::components::feedback::{KBD_COMBO_GAP, KBD_FONT_SIZE, KBD_PAD_X, KBD_PAD_Y};
use egui::{vec2, Align2, CornerRadius, Pos2, Rect, Sense};
use lucide_icons::Icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SidebarChromeAction {
    OpenCommandPalette,
    NewConnection,
    NewQuery,
}

pub(super) struct SidebarChromeContext<'a> {
    pub(super) theme: DbProTheme,
    pub(super) active_name: &'a str,
    pub(super) command_palette_shortcut: &'a str,
    pub(super) new_connection_shortcut: &'a str,
    pub(super) new_query_shortcuts: &'a [String],
    pub(super) show_new_query: bool,
}

impl SidebarChromeContext<'_> {
    pub(super) fn draw(&self, ui: &mut egui::Ui) -> Vec<SidebarChromeAction> {
        let mut actions = self.draw_connection_launcher(ui);
        ui.add_space(SPACE_XS);
        if self.show_new_query {
            actions.extend(self.draw_new_query(ui));
        }
        actions
    }

    fn draw_connection_launcher(&self, ui: &mut egui::Ui) -> Vec<SidebarChromeAction> {
        let mut actions = Vec::new();
        ui.add_space(SPACE_SM);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(SPACE_XS, 0.0);
            let selector_w = (ui.available_width() - PLUS_SLOT_W - ui.spacing().item_spacing.x).max(MIN_SELECTOR_W);
            let (selector_rect, selector_response) =
                ui.allocate_exact_size(vec2(selector_w, SELECTOR_H), Sense::click());
            selector_response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    ui.is_enabled(),
                    format!(
                        "{} — {}",
                        self.active_name,
                        t!("sidebar.command_palette_tip", key = self.command_palette_shortcut)
                    ),
                )
            });
            if selector_response.hovered() {
                ui.painter().rect_filled(
                    selector_rect,
                    CornerRadius::same(RADIUS_SM as u8),
                    self.theme.surface_hover,
                );
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            self.paint_selector_label(ui, selector_rect, SEARCH_SLOT_W);
            if selector_response.has_focus() {
                crate::components::interact::paint_focus_ring(ui, selector_rect, RADIUS_SM, self.theme);
            }
            let selector_keyboard = selector_response.has_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            if selector_response.clicked() || selector_keyboard {
                actions.push(SidebarChromeAction::OpenCommandPalette);
            }
            selector_response.on_hover_text(format!(
                "{}\n{}",
                self.active_name,
                t!("sidebar.command_palette_tip", key = self.command_palette_shortcut)
            ));

            if Button::new(self.theme)
                .icon(Icon::Plus)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::IconSm)
                .tooltip(t!("sidebar.new_connection_tip", key = self.new_connection_shortcut).into_owned())
                .access_label(t!("sidebar.new_connection_tip", key = self.new_connection_shortcut).into_owned())
                .show(ui)
                .clicked()
            {
                actions.push(SidebarChromeAction::NewConnection);
            }
        });
        actions
    }

    fn paint_selector_label(&self, ui: &mut egui::Ui, selector_rect: Rect, search_slot_width: f32) {
        let search_galley = ui.painter().layout_no_wrap(
            char::from(Icon::Search).to_string(),
            font_icon(ICON_XS),
            self.theme.text_secondary,
        );
        let name_max = (selector_rect.width() - SPACE_XS * 2.0 - search_slot_width - SPACE_XS).max(SPACE_2XL);
        let name_galley = ui.painter().layout_job({
            let mut job = egui::text::LayoutJob::single_section(
                self.active_name.to_owned(),
                egui::TextFormat {
                    font_id: font_ui_label(),
                    color: self.theme.text_primary,
                    ..Default::default()
                },
            );
            job.wrap = egui::text::TextWrapping {
                max_width: name_max,
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            job
        });
        ui.painter().galley(
            Pos2::new(
                selector_rect.left() + SPACE_XS,
                selector_rect.center().y - name_galley.size().y * 0.5,
            ),
            name_galley,
            self.theme.text_primary,
        );
        ui.painter().galley(
            Pos2::new(
                selector_rect.right() - SPACE_XS - search_galley.size().x,
                selector_rect.center().y - search_galley.size().y * 0.5,
            ),
            search_galley,
            self.theme.text_secondary,
        );
    }

    fn draw_new_query(&self, ui: &mut egui::Ui) -> Vec<SidebarChromeAction> {
        let mut actions = Vec::new();
        let button_rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), NEW_QUERY_HEIGHT));
        let response = ui.allocate_rect(button_rect, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                ui.is_enabled(),
                t!("sidebar.new_query_a11y").into_owned(),
            )
        });
        if response.has_focus() {
            crate::components::interact::paint_focus_ring(ui, button_rect, RADIUS_MD, self.theme);
        }
        self.paint_new_query_button(ui, button_rect, response.hovered());
        let keyboard_activated =
            response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
        if response.clicked() || keyboard_activated {
            actions.push(SidebarChromeAction::NewQuery);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
        actions
    }

    fn paint_new_query_button(&self, ui: &mut egui::Ui, button_rect: Rect, hovered: bool) {
        ui.painter().rect_filled(
            button_rect,
            CornerRadius::same(RADIUS_MD as u8),
            if hovered {
                self.theme.surface_hover
            } else {
                self.theme.surface_elevated
            },
        );
        let left_center = Pos2::new(button_rect.left() + SPACE_MD, button_rect.center().y);
        ui.painter().text(
            left_center,
            Align2::LEFT_CENTER,
            char::from(Icon::SquarePen).to_string(),
            font_icon(ICON_SM),
            self.theme.text_primary,
        );
        ui.painter().text(
            Pos2::new(left_center.x + SPACE_LG + SPACE_XXS, left_center.y),
            Align2::LEFT_CENTER,
            t!("sidebar.new_query").as_ref(),
            font_caption(),
            self.theme.text_primary,
        );
        self.paint_shortcut_chips(ui, button_rect.right() - SPACE_MD, left_center.y);
    }

    fn paint_shortcut_chips(&self, ui: &egui::Ui, right_x: f32, center_y: f32) {
        let parts = self.new_query_shortcuts;
        let theme = self.theme;
        if parts.is_empty() {
            return;
        }
        let painter = ui.painter();
        // Same visual contract as `kbd_badge`/`kbd_combo` (feedback/config.rs):
        // medium ui font at KBD size, symmetric padding, `+` separator.
        let font = DbProTheme::ui_medium_font(KBD_FONT_SIZE);
        let chip_pad_x = KBD_PAD_X;
        let chip_pad_y = KBD_PAD_Y;
        let plus_gap = KBD_COMBO_GAP;
        let galleys: Vec<_> = parts
            .iter()
            .map(|part| painter.layout_no_wrap(part.clone(), font.clone(), theme.text_muted))
            .collect();
        let plus_galley = painter.layout_no_wrap("+".to_owned(), font.clone(), theme.text_muted);
        let mut total_w = galleys
            .iter()
            .map(|galley| chip_pad_x * 2.0 + galley.size().x)
            .sum::<f32>();
        if galleys.len() > 1 {
            total_w += (galleys.len() - 1) as f32 * (plus_gap * 2.0 + plus_galley.size().x);
        }
        let mut x = right_x - total_w;
        for (index, galley) in galleys.iter().enumerate() {
            if index > 0 {
                x += plus_gap;
                painter.galley(
                    Pos2::new(x, center_y - plus_galley.size().y * 0.5),
                    plus_galley.clone(),
                    theme.text_muted,
                );
                x += plus_galley.size().x + plus_gap;
            }
            let chip_w = galley.size().x + chip_pad_x * 2.0;
            let chip_h = galley.size().y + chip_pad_y * 2.0;
            let chip = Rect::from_min_size(Pos2::new(x, center_y - chip_h * 0.5), vec2(chip_w, chip_h));
            painter.rect_filled(chip, CornerRadius::same(RADIUS_XS as u8), theme.surface_hover);
            painter.galley(
                Pos2::new(chip.left() + chip_pad_x, center_y - galley.size().y * 0.5),
                std::sync::Arc::clone(galley),
                theme.text_muted,
            );
            x += chip_w;
        }
    }
}
