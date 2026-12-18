use egui::{Response, RichText, Role, Ui, Vec2, WidgetInfo};

use crate::{
    components::{overlay::Tooltip, responsive_layout::finite_nonnegative},
    tokens::font_body,
    DbProTheme,
};

/// Single-line metadata text that exposes its full value when visually truncated.
pub struct MetadataText<'a> {
    text: &'a str,
    max_width: Option<f32>,
    theme: DbProTheme,
}

impl<'a> MetadataText<'a> {
    pub fn new(text: &'a str, theme: DbProTheme) -> Self {
        Self {
            text,
            max_width: None,
            theme,
        }
    }

    pub fn max_width(mut self, points: f32) -> Self {
        self.max_width = Some(points);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let available_width = finite_nonnegative(ui.available_width());
        let width = self
            .max_width
            .map(finite_nonnegative)
            .unwrap_or(available_width)
            .min(available_width);
        let font = font_body();
        let theme = self.theme;
        let text = self.text;
        let (displayed, display_width) = ui.fonts_mut(|fonts| {
            let displayed = truncate_to_width(text, width, |candidate| {
                fonts
                    .layout_no_wrap(candidate.to_owned(), font.clone(), theme.text_primary)
                    .size()
                    .x
            });
            let display_width = fonts
                .layout_no_wrap(displayed.clone(), font.clone(), theme.text_primary)
                .size()
                .x
                .min(width);
            (displayed, display_width)
        });

        let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let response = ui.add_sized(
            Vec2::new(display_width, height),
            egui::Label::new(RichText::new(displayed.as_str()).font(font).color(theme.text_primary)).truncate(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
        if let Some(full_value) = tooltip_text(text, &displayed) {
            Tooltip::new(full_value, theme).show(&response);
        }
        response
    }
}

fn truncate_to_width(text: &str, max_width: f32, mut measure: impl FnMut(&str) -> f32) -> String {
    let max_width = finite_nonnegative(max_width);
    if measure(text) <= max_width {
        return text.to_owned();
    }
    if max_width == 0.0 || measure("…") > max_width {
        return String::new();
    }

    let char_count = text.chars().count();
    let mut low = 0;
    let mut high = char_count;
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let candidate = ellipsized_prefix(text, middle);
        if measure(&candidate) <= max_width {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    ellipsized_prefix(text, low)
}

fn ellipsized_prefix(text: &str, chars: usize) -> String {
    let mut displayed: String = text.chars().take(chars).collect();
    displayed.push('…');
    displayed
}

fn tooltip_text<'a>(original: &'a str, displayed: &str) -> Option<&'a str> {
    (original != displayed).then_some(original)
}

#[cfg(test)]
#[path = "tests/ui_tests.rs"]
mod tests;
