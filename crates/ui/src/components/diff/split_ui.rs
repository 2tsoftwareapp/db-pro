use std::sync::Arc;

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Response, Stroke, Ui, Vec2, WidgetInfo, WidgetType};

use super::{
    config::{
        DIFF_BOTTOM_PADDING_Y, DIFF_CONTENT_FONT_SIZE, DIFF_CORNER_RADIUS, DIFF_HEADER_HEIGHT,
        DIFF_HEADER_TITLE_LEFT_INSET, DIFF_LINE_HEIGHT, DIFF_LINE_NUM_CHAR_WIDTH, DIFF_LINE_NUM_COLUMN_GAP,
        DIFF_LINE_NUM_FONT_SIZE, DIFF_MARKER_COLUMN_WIDTH, DIFF_MARKER_FONT_SIZE, DIFF_OLD_NUM_INSET,
        DIFF_ROW_TEXT_TOP_OFFSET, DIFF_STATS_FONT_SIZE, DIFF_TITLE_FONT_SIZE, SPLIT_DIFF_MAX_HEIGHT,
        SPLIT_DIFF_MIN_PANE_WIDTH, SPLIT_DIFF_NAV_BUTTON_WIDTH, SPLIT_DIFF_NAV_GAP, SPLIT_DIFF_NAV_LABEL_WIDTH,
        SPLIT_DIFF_NAV_RIGHT_INSET, SPLIT_DIFF_PANE_GAP, SPLIT_DIFF_PANE_LABEL_HEIGHT, SPLIT_DIFF_STATUS_HEIGHT,
    },
    handler::{
        count_diff_changes, diff_line_visual, diff_stats_left_offset, format_diff_stats, format_line_num_col,
        DiffLineVisual,
    },
    model::{DiffLine, DiffStatus, UnifiedDiff},
    review_language_for_label,
    split::{build_split_diff, SplitDiff, SplitDiffRow},
    syntax::ReviewLanguage,
    ui::diff_content_job,
};
use crate::{
    components::{Button, ButtonSize, ButtonVariant, ScrollArea},
    tokens::STROKE_THIN,
    DbProTheme,
};

pub struct SplitDiffViewer<'a> {
    title: &'a str,
    diff: &'a UnifiedDiff,
    theme: DbProTheme,
    language: Option<ReviewLanguage>,
}

#[derive(Clone, Copy, Default)]
struct SplitDiffNavigation {
    selected_hunk: usize,
    jump_to: Option<usize>,
}

struct SplitPaneContent {
    line_number: Option<usize>,
    visual: DiffLineVisual,
    galley: Arc<egui::Galley>,
}

struct PreparedSplitRow {
    row: SplitDiffRow,
    old: Option<SplitPaneContent>,
    new: Option<SplitPaneContent>,
}

impl<'a> SplitDiffViewer<'a> {
    pub fn new(title: &'a str, diff: &'a UnifiedDiff, theme: DbProTheme) -> Self {
        Self {
            title,
            diff,
            theme,
            language: review_language_for_label(title),
        }
    }

    pub fn with_language(mut self, language: ReviewLanguage) -> Self {
        self.language = Some(language);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let frame = egui::Frame::NONE
            .fill(self.theme.surface_editor)
            .stroke(Stroke::new(STROKE_THIN, self.theme.border_default))
            .corner_radius(CornerRadius::same(DIFF_CORNER_RADIUS as u8))
            .inner_margin(egui::Margin::same(0));

        let response = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let message = split_viewer_message(self.diff);
                if let Some(message) = message {
                    show_split_status(ui, self.title, message, self.diff.status, self.theme);
                    return;
                }

                let split = build_split_diff(self.diff);
                let nav_id = ui.auto_id_with("split_diff_navigation");
                let mut navigation = ui
                    .ctx()
                    .memory(|memory| memory.data.get_temp::<SplitDiffNavigation>(nav_id))
                    .unwrap_or_default();
                navigation.selected_hunk = navigation.selected_hunk.min(split.hunk_row_starts.len() - 1);

                let (previous, next) = show_split_header(ui, self.title, self.diff, &navigation, self.theme);
                if previous.clicked() && navigation.selected_hunk > 0 {
                    navigation.selected_hunk -= 1;
                    navigation.jump_to = Some(navigation.selected_hunk);
                }
                if next.clicked() && navigation.selected_hunk + 1 < split.hunk_row_starts.len() {
                    navigation.selected_hunk += 1;
                    navigation.jump_to = Some(navigation.selected_hunk);
                }
                let jump_to = navigation.jump_to.take();
                ui.ctx()
                    .memory_mut(|memory| memory.data.insert_temp(nav_id, navigation));

                show_split_pane_labels(ui, self.theme);
                show_split_rows(ui, &split, self.language, jump_to, self.theme);
            })
            .response;
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, self.title));
        response
    }
}

fn split_viewer_message(diff: &UnifiedDiff) -> Option<&'static str> {
    match diff.status {
        DiffStatus::StaleBase => Some("This diff is stale. Refresh the review before applying changes."),
        DiffStatus::Current if diff.hunks.is_empty() => Some("No changes to display."),
        DiffStatus::Current => None,
    }
}

fn show_split_status(ui: &mut Ui, title: &str, message: &str, status: DiffStatus, theme: DbProTheme) {
    let header = ui.allocate_space(Vec2::new(ui.available_width(), DIFF_HEADER_HEIGHT)).1;
    ui.painter()
        .rect_filled(header, CornerRadius::ZERO, theme.surface_panel);
    ui.painter().hline(
        header.x_range(),
        header.bottom(),
        Stroke::new(STROKE_THIN, theme.border_subtle),
    );
    let galley = ui.painter().layout_no_wrap(
        title.to_owned(),
        FontId::proportional(DIFF_TITLE_FONT_SIZE),
        theme.text_primary,
    );
    ui.painter().with_clip_rect(header).galley(
        Pos2::new(header.left() + DIFF_HEADER_TITLE_LEFT_INSET, header.center().y - 7.0),
        galley,
        Color32::PLACEHOLDER,
    );

    let (status_rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), SPLIT_DIFF_STATUS_HEIGHT),
        egui::Sense::hover(),
    );
    let color = if status == DiffStatus::StaleBase {
        theme.danger
    } else {
        theme.text_muted
    };
    let galley = ui
        .painter()
        .layout_no_wrap(message.to_owned(), FontId::proportional(DIFF_CONTENT_FONT_SIZE), color);
    ui.painter().with_clip_rect(status_rect).galley(
        Pos2::new(
            status_rect.center().x - galley.size().x * 0.5,
            status_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        Color32::PLACEHOLDER,
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, message));
}

fn show_split_header(
    ui: &mut Ui,
    title: &str,
    diff: &UnifiedDiff,
    navigation: &SplitDiffNavigation,
    theme: DbProTheme,
) -> (Response, Response) {
    let header = ui.allocate_space(Vec2::new(ui.available_width(), DIFF_HEADER_HEIGHT)).1;
    ui.painter().rect_filled(
        header,
        CornerRadius {
            nw: DIFF_CORNER_RADIUS as u8,
            ne: DIFF_CORNER_RADIUS as u8,
            sw: 0,
            se: 0,
        },
        theme.surface_panel,
    );
    ui.painter().hline(
        header.x_range(),
        header.bottom(),
        Stroke::new(STROKE_THIN, theme.border_subtle),
    );

    let hunk_count = diff.hunks.len();
    let (previous_rect, next_rect) = split_header_button_rects(header);
    let previous = ui.put(previous_rect, |ui: &mut Ui| {
        ui.set_width(previous_rect.width());
        Button::new(theme)
            .text("←")
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .enabled(navigation.selected_hunk > 0)
            .access_label("Previous diff hunk")
            .show(ui)
    });
    let next = ui.put(next_rect, |ui: &mut Ui| {
        ui.set_width(next_rect.width());
        Button::new(theme)
            .text("→")
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .enabled(navigation.selected_hunk + 1 < hunk_count)
            .access_label("Next diff hunk")
            .show(ui)
    });
    let nav_label = format!("{} / {}", navigation.selected_hunk + 1, hunk_count);
    let nav_galley =
        ui.painter()
            .layout_no_wrap(nav_label, FontId::monospace(DIFF_STATS_FONT_SIZE), theme.text_secondary);
    let nav_label_rect = split_header_nav_label_rect(header);
    ui.painter().with_clip_rect(nav_label_rect).galley(
        Pos2::new(
            nav_label_rect.center().x - nav_galley.size().x * 0.5,
            header.center().y - nav_galley.size().y * 0.5,
        ),
        nav_galley,
        Color32::PLACEHOLDER,
    );

    let lines = diff
        .hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .cloned()
        .collect::<Vec<_>>();
    let (added, removed) = count_diff_changes(&lines);
    let stats = format_diff_stats(added, removed);
    let stats_galley =
        ui.painter()
            .layout_no_wrap(stats, FontId::monospace(DIFF_STATS_FONT_SIZE), theme.text_secondary);
    let nav_left = previous_rect.left();
    let stats_left = diff_stats_left_offset(
        nav_left - DIFF_HEADER_TITLE_LEFT_INSET,
        stats_galley.size().x,
        SPLIT_DIFF_PANE_GAP,
    ) + DIFF_HEADER_TITLE_LEFT_INSET;
    let title_left = header.left() + DIFF_HEADER_TITLE_LEFT_INSET;
    let show_stats = stats_left > title_left + 80.0;
    let title_right = if show_stats {
        (stats_left - SPLIT_DIFF_PANE_GAP).max(title_left)
    } else {
        (nav_left - SPLIT_DIFF_PANE_GAP).max(title_left)
    };
    let title_galley = ui.painter().layout_no_wrap(
        title.to_owned(),
        FontId::proportional(DIFF_TITLE_FONT_SIZE),
        theme.text_primary,
    );
    ui.painter()
        .with_clip_rect(Rect::from_min_max(
            Pos2::new(title_left, header.top()),
            Pos2::new(title_right, header.bottom()),
        ))
        .galley(
            Pos2::new(title_left, header.center().y - 7.0),
            title_galley,
            Color32::PLACEHOLDER,
        );
    if show_stats {
        ui.painter().with_clip_rect(header).galley(
            Pos2::new(stats_left, header.center().y - stats_galley.size().y * 0.5),
            stats_galley,
            Color32::PLACEHOLDER,
        );
    }
    (previous, next)
}

fn show_split_pane_labels(ui: &mut Ui, theme: DbProTheme) {
    let label_rect = ui
        .allocate_space(Vec2::new(ui.available_width(), SPLIT_DIFF_PANE_LABEL_HEIGHT))
        .1;
    let row = Rect::from_min_size(label_rect.min, Vec2::new(label_rect.width(), DIFF_LINE_HEIGHT));
    let (old, new) = split_pane_rects(row, SPLIT_DIFF_PANE_GAP);
    paint_pane_label(ui, old, "BEFORE", theme);
    paint_pane_label(ui, new, "AFTER", theme);
}

fn paint_pane_label(ui: &mut Ui, rect: Rect, text: &str, theme: DbProTheme) {
    ui.painter().rect_filled(rect, CornerRadius::ZERO, theme.surface_panel);
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::proportional(DIFF_LINE_NUM_FONT_SIZE),
        theme.text_tertiary,
    );
    ui.painter().with_clip_rect(rect).galley(
        Pos2::new(
            rect.left() + DIFF_OLD_NUM_INSET,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        Color32::PLACEHOLDER,
    );
}

fn show_split_rows(
    ui: &mut Ui,
    split: &SplitDiff,
    language: Option<ReviewLanguage>,
    jump_to: Option<usize>,
    theme: DbProTheme,
) {
    let line_chars = split_line_num_chars(split);
    let (rows, content_width) = prepare_split_rows(ui, split, language, line_chars, &theme);
    let content_height = (rows.len() as f32 * DIFF_LINE_HEIGHT + DIFF_BOTTOM_PADDING_Y).min(SPLIT_DIFF_MAX_HEIGHT);
    let (content_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), content_height), egui::Sense::hover());
    let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_rect));
    let mut scroll = ScrollArea::new(theme)
        .both()
        .auto_shrink([false, false])
        .max_height(SPLIT_DIFF_MAX_HEIGHT)
        .id_salt(ui.auto_id_with("split_diff_scroll"));
    if let Some(index) = jump_to {
        scroll = scroll.vertical_scroll_offset(hunk_scroll_offset(split, index));
    }
    scroll.show(&mut content_ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let row_width = ui.available_width().max(content_width);
        for (index, prepared) in rows.iter().enumerate() {
            let (row_rect, response) =
                ui.allocate_exact_size(Vec2::new(row_width, DIFF_LINE_HEIGHT), egui::Sense::hover());
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, split_row_label(&prepared.row)));
            if index > 0 && split.hunk_row_starts.contains(&index) {
                ui.painter().hline(
                    row_rect.x_range(),
                    row_rect.top(),
                    Stroke::new(STROKE_THIN, theme.border_default),
                );
            }
            let (old_rect, new_rect) = split_pane_rects(row_rect, SPLIT_DIFF_PANE_GAP);
            paint_split_pane(ui, old_rect, prepared.old.as_ref(), line_chars, &theme);
            paint_split_pane(ui, new_rect, prepared.new.as_ref(), line_chars, &theme);
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(old_rect.right(), row_rect.top()),
                    Pos2::new(new_rect.left(), row_rect.bottom()),
                ),
                CornerRadius::ZERO,
                theme.surface_editor,
            );
            ui.painter().vline(
                new_rect.left(),
                row_rect.y_range(),
                Stroke::new(STROKE_THIN, theme.border_subtle),
            );
        }
        ui.add_space(DIFF_BOTTOM_PADDING_Y);
    });
}

fn prepare_split_rows(
    ui: &mut Ui,
    split: &SplitDiff,
    language: Option<ReviewLanguage>,
    line_chars: usize,
    theme: &DbProTheme,
) -> (Vec<PreparedSplitRow>, f32) {
    let content_offset = split_content_offset(line_chars);
    let mut widest_pane = SPLIT_DIFF_MIN_PANE_WIDTH;
    let mut rows = Vec::with_capacity(split.rows.len());
    for row in &split.rows {
        let old = prepare_split_pane(
            ui,
            row.old.as_ref(),
            true,
            language,
            content_offset,
            theme,
            &mut widest_pane,
        );
        let new = prepare_split_pane(
            ui,
            row.new.as_ref(),
            false,
            language,
            content_offset,
            theme,
            &mut widest_pane,
        );
        rows.push(PreparedSplitRow {
            row: row.clone(),
            old,
            new,
        });
    }
    (rows, widest_pane * 2.0 + SPLIT_DIFF_PANE_GAP)
}

fn prepare_split_pane(
    ui: &mut Ui,
    line: Option<&DiffLine>,
    old_side: bool,
    language: Option<ReviewLanguage>,
    content_offset: f32,
    theme: &DbProTheme,
    widest_pane: &mut f32,
) -> Option<SplitPaneContent> {
    let line = line?;
    let visual = diff_line_visual(line.line_type, theme);
    let galley = ui
        .painter()
        .layout_job(diff_content_job(&line.content, language, visual.content_color, theme));
    *widest_pane = widest_pane.max(content_offset + galley.size().x + DIFF_OLD_NUM_INSET);
    Some(SplitPaneContent {
        line_number: if old_side { line.old_line_num } else { line.new_line_num },
        visual,
        galley,
    })
}

fn paint_split_pane(
    ui: &mut Ui,
    rect: Rect,
    content: Option<&SplitPaneContent>,
    line_chars: usize,
    theme: &DbProTheme,
) {
    let Some(content) = content else {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, theme.surface_panel);
        return;
    };
    if content.visual.bg_color != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, content.visual.bg_color);
    }
    let painter = ui.painter().with_clip_rect(rect);
    let line_num_width = line_chars as f32 * DIFF_LINE_NUM_CHAR_WIDTH;
    let number = format_line_num_col(content.line_number, line_chars);
    let number_galley = painter.layout_no_wrap(number, FontId::monospace(DIFF_LINE_NUM_FONT_SIZE), theme.text_tertiary);
    painter.galley(
        Pos2::new(
            rect.left() + DIFF_OLD_NUM_INSET + line_num_width - number_galley.size().x,
            rect.top() + DIFF_ROW_TEXT_TOP_OFFSET,
        ),
        number_galley,
        Color32::PLACEHOLDER,
    );
    let marker_x = rect.left() + DIFF_OLD_NUM_INSET + line_num_width + DIFF_LINE_NUM_COLUMN_GAP;
    let marker_galley = painter.layout_no_wrap(
        content.visual.marker.to_owned(),
        FontId::monospace(DIFF_MARKER_FONT_SIZE),
        content.visual.marker_color,
    );
    painter.galley(
        Pos2::new(marker_x, rect.top() + DIFF_ROW_TEXT_TOP_OFFSET),
        marker_galley,
        Color32::PLACEHOLDER,
    );
    painter.galley(
        Pos2::new(
            marker_x + DIFF_MARKER_COLUMN_WIDTH,
            rect.top() + DIFF_ROW_TEXT_TOP_OFFSET,
        ),
        Arc::clone(&content.galley),
        content.visual.content_color,
    );
}

fn split_row_label(row: &SplitDiffRow) -> String {
    match (&row.old, &row.new) {
        (Some(old), Some(new)) => format!(
            "line {}: {} | {}: {}",
            old.old_line_num.unwrap_or(0),
            old.content,
            new.new_line_num.unwrap_or(0),
            new.content
        ),
        (Some(old), None) => format!("removed line {}: {}", old.old_line_num.unwrap_or(0), old.content),
        (None, Some(new)) => format!("added line {}: {}", new.new_line_num.unwrap_or(0), new.content),
        (None, None) => "Empty diff row".to_owned(),
    }
}

fn split_pane_rects(row: Rect, gap: f32) -> (Rect, Rect) {
    let pane_width = ((row.width() - gap) * 0.5).max(0.0);
    let old = Rect::from_min_size(row.min, Vec2::new(pane_width, row.height()));
    let new = Rect::from_min_size(
        Pos2::new(old.right() + gap, row.top()),
        Vec2::new(pane_width, row.height()),
    );
    (old, new)
}

fn split_header_button_rects(header: Rect) -> (Rect, Rect) {
    let height = DIFF_HEADER_HEIGHT - 8.0;
    let group_width = SPLIT_DIFF_NAV_BUTTON_WIDTH * 2.0 + SPLIT_DIFF_NAV_LABEL_WIDTH + SPLIT_DIFF_NAV_GAP * 2.0;
    let group_left = (header.right() - SPLIT_DIFF_NAV_RIGHT_INSET - group_width).max(header.left());
    let top = header.top() + (DIFF_HEADER_HEIGHT - height) * 0.5;
    let previous = Rect::from_min_size(
        Pos2::new(group_left, top),
        Vec2::new(SPLIT_DIFF_NAV_BUTTON_WIDTH, height),
    );
    let next = Rect::from_min_size(
        Pos2::new(
            header.right() - SPLIT_DIFF_NAV_RIGHT_INSET - SPLIT_DIFF_NAV_BUTTON_WIDTH,
            top,
        ),
        Vec2::new(SPLIT_DIFF_NAV_BUTTON_WIDTH, height),
    );
    (previous, next)
}

fn split_header_nav_label_rect(header: Rect) -> Rect {
    let (previous, next) = split_header_button_rects(header);
    Rect::from_min_max(
        Pos2::new(previous.right() + SPLIT_DIFF_NAV_GAP, header.top()),
        Pos2::new(next.left() - SPLIT_DIFF_NAV_GAP, header.bottom()),
    )
}

fn split_line_num_chars(split: &SplitDiff) -> usize {
    split
        .rows
        .iter()
        .flat_map(|row| [&row.old, &row.new])
        .flatten()
        .flat_map(|line| [line.old_line_num, line.new_line_num])
        .flatten()
        .map(|number| number.to_string().len())
        .max()
        .unwrap_or(3)
        .max(3)
}

fn split_content_offset(line_chars: usize) -> f32 {
    DIFF_OLD_NUM_INSET
        + line_chars as f32 * DIFF_LINE_NUM_CHAR_WIDTH
        + DIFF_LINE_NUM_COLUMN_GAP
        + DIFF_MARKER_COLUMN_WIDTH
}

fn hunk_scroll_offset(split: &SplitDiff, index: usize) -> f32 {
    let row = split
        .hunk_row_starts
        .get(index)
        .or_else(|| split.hunk_row_starts.last())
        .copied()
        .unwrap_or(0);
    let target = row as f32 * DIFF_LINE_HEIGHT;
    (target - DIFF_LINE_HEIGHT * 2.0).max(0.0)
}

#[cfg(test)]
#[path = "tests/split_ui_tests.rs"]
mod tests;
