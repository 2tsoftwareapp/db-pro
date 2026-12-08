//! Native shell statusbar rendering and intent collection.
use super::*;

/// Statusbar strip height.
const STATUSBAR_HEIGHT: f32 = 28.0;
/// Max width of the transient runtime-status message; longer text is
/// elided by the fixed-size label.
const STATUS_MESSAGE_W: f32 = 260.0;
const STATUS_MESSAGE_H: f32 = 18.0;
/// Maximum width for the schema segment before the status controls.
const STATUS_SCHEMA_MAX_WIDTH: f32 = 180.0;
/// Width reserved for the right-aligned group (toggle button + encoding +
/// context label) so a long identity/message run can never overlap it.
const STATUS_RIGHT_RESERVE: f32 = 210.0;

pub(super) enum ShellStatusbarAction {
    ToggleOutput,
}

pub(super) struct ShellStatusbarContext<'a> {
    pub(super) theme: DbProTheme,
    pub(super) icon: Icon,
    pub(super) icon_color: egui::Color32,
    pub(super) label: &'a str,
    pub(super) runtime_status: Option<(String, egui::Color32)>,
    pub(super) connected: bool,
    pub(super) connection_name: &'a str,
    pub(super) driver: &'a str,
    pub(super) database: Option<&'a str>,
    pub(super) schema: Option<&'a str>,
    pub(super) duration_ms: Option<u64>,
    pub(super) editor_status: bool,
    pub(super) cursor_line: usize,
    pub(super) cursor_column: usize,
    pub(super) context_label: &'a str,
}

impl ShellStatusbarContext<'_> {
    pub(super) fn draw(&self, ui: &mut egui::Ui) -> Option<ShellStatusbarAction> {
        let mut action = None;
        egui::Panel::bottom("statusbar")
            .exact_size(STATUSBAR_HEIGHT)
            .show_separator_line(false)
            .frame(shell_surface_frame(
                self.theme,
                ShellSurface::Panel,
                egui::Margin::symmetric(SPACE_MD as i8, SPACE_XXS as i8),
                false,
            ))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal_centered(|ui| {
                    self.draw_identity(ui);
                    self.draw_runtime_status(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if Button::new(self.theme)
                            .icon(Icon::PanelBottom)
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::IconSm)
                            .tooltip(t!("shell.toggle_output_panel"))
                            .access_label(t!("shell.toggle_output_panel"))
                            .show(ui)
                            .clicked()
                        {
                            action = Some(ShellStatusbarAction::ToggleOutput);
                        }
                        self.draw_editor_context(ui);
                    });
                });
            });
        action
    }

    fn draw_identity(&self, ui: &mut egui::Ui) {
        ui.add_space(SPACE_SM);
        ui.label(
            RichText::new(char::from(self.icon).to_string())
                .font(font_icon(ICON_DEFAULT))
                .color(self.icon_color),
        );
        ui.label(
            RichText::new(self.label)
                .font(font_caption())
                .color(self.theme.text_secondary),
        );
        ui.add_space(SPACE_SM);
        if self.connected {
            let name = crate::components::truncate_ellipsis(self.connection_name, 28);
            let response = ui.label(
                RichText::new(&name)
                    .font(font_caption())
                    .color(self.theme.text_secondary),
            );
            if name != self.connection_name {
                response.on_hover_text(self.connection_name);
            }
        }
        ui.label(
            RichText::new(self.driver)
                .font(font_caption())
                .color(self.theme.text_muted),
        );
        if let Some(database) = self.database {
            let shown = crate::components::truncate_ellipsis(database, 40);
            let response = ui.label(
                RichText::new(&shown)
                    .font(font_caption())
                    .color(self.theme.text_muted),
            );
            if shown != database {
                response.on_hover_text(database);
            }
        }
        if let Some(schema) = self.schema {
            crate::components::MetadataText::new(schema, self.theme)
                .max_width(STATUS_SCHEMA_MAX_WIDTH)
                .show(ui);
        }
        if let Some(duration_ms) = self.duration_ms {
            ui.label(
                RichText::new(t!("shell.ping_ms", n = duration_ms))
                    .font(font_mono_sm())
                    .color(self.theme.text_muted),
            );
        }
    }

    fn draw_runtime_status(&self, ui: &mut egui::Ui) {
        if let Some((message, message_color)) = &self.runtime_status {
            let width = (ui.available_width() - STATUS_RIGHT_RESERVE).min(STATUS_MESSAGE_W);
            if width >= 90.0 {
                ui.add_space(SPACE_SM);
                let response = ui.add_sized(
                    [width, STATUS_MESSAGE_H],
                    egui::Label::new(RichText::new(message).font(font_caption()).color(*message_color)).truncate(),
                );
                // The label elides to a fixed 260px slot; the tooltip is the only
                // way to read the full runtime message.
                response.on_hover_text(message);
            }
        }
    }

    fn draw_editor_context(&self, ui: &mut egui::Ui) {
        if self.editor_status {
            ui.label(RichText::new("UTF-8").font(font_mono_sm()).color(self.theme.text_muted));
            ui.label(
                RichText::new(t!("shell.ln_col", line = self.cursor_line, col = self.cursor_column))
                    .font(font_mono_sm())
                    .color(self.theme.text_muted),
            );
        } else {
            ui.label(RichText::new("UTF-8").font(font_mono_sm()).color(self.theme.text_muted));
            ui.label(
                RichText::new(self.context_label)
                    .font(font_caption())
                    .color(self.theme.text_muted),
            );
        }
    }
}
