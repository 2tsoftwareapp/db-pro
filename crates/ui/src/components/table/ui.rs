// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use lucide_icons::Icon;

use crate::components::table::{
    config::{
        CHECKBOX_SIZE, DIVIDER_STROKE_WIDTH, EMPTY_BODY_RECT_HEIGHT, EMPTY_BODY_TOP_SPACE, EMPTY_ICON_GAP,
        EMPTY_ICON_SIZE, EMPTY_TEXT_SIZE, HEADER_INNER_RADIUS, HEADER_TEXT_SIZE, INNER_PADDING_X, SORT_ICON_GAP,
        SORT_ICON_SIZE, TABLE_CORNER_RADIUS,
    },
    draw_crisp_checkmark, draw_crisp_minus,
    handler::{build_column_layout, column_offsets, select_all_state, SelectAllState, TableGeometry},
    Table, TableColumnAlign,
};

/// Grab band half-width around a header divider for column resizing.
const RESIZE_HANDLE_HALF_WIDTH: f32 = 4.0;
const RESIZE_COLUMN_MIN: f32 = 60.0;
const RESIZE_COLUMN_MAX: f32 = 1000.0;

impl<'a> Table<'a> {
    // allow: table widget receives distinct generic callbacks for each interaction (row selection,
    // sort, toggle) — bundling into an options struct would complicate generic lifetimes across all egui call sites.
    #[allow(clippy::too_many_arguments)]
    pub fn show<F>(
        self,
        ui: &mut Ui,
        row_count: usize,
        is_row_selected: impl Fn(usize) -> bool,
        mut on_toggle_all: impl FnMut(bool),
        mut on_toggle_row: impl FnMut(usize),
        mut on_sort: impl FnMut(usize),
        mut render_cell: F,
    ) where
        F: FnMut(&mut Ui, usize, usize),
    {
        let available_w = ui.available_width();
        let mut layout = build_column_layout(self.columns, available_w, self.selectable);
        if self.resizable {
            let key = ui.scope_id().with(("table_col_widths", self.resizable_id));
            if let Some(saved) = ui.data_mut(|d| d.get_persisted::<Vec<f32>>(key)) {
                if saved.len() == layout.widths.len() {
                    layout.widths = saved;
                    layout.offsets = column_offsets(&layout.widths);
                    layout.total_width = layout.checkbox_width + layout.widths.iter().sum::<f32>();
                }
            }
        }
        let geometry = TableGeometry::new(row_count, self.row_height);
        let checkbox_w = layout.checkbox_width;
        let total_cols_w = layout.total_width;
        let header_h = geometry.header_height;
        let total_rows_h = geometry.rows_height;
        let total_table_h = geometry.total_height;

        // Allocate entire table frame rect to guarantee rigid coordinate space
        Frame {
            fill: self.theme.surface_panel,
            stroke: Stroke::new(
                crate::components::table::config::DIVIDER_STROKE_WIDTH,
                self.theme.border_default,
            ),
            corner_radius: CornerRadius::same(TABLE_CORNER_RADIUS as u8),
            inner_margin: Margin::ZERO,
            ..Default::default()
        }
        .show(ui, |ui| {
            let table_min = ui.cursor().min;
            let mut table_w = ui.available_width().max(total_cols_w);
            let col_start_x = table_min.x + checkbox_w;

            // ── 1. Header Background ──────────────────────────────────
            let header_rect = Rect::from_min_size(table_min, Vec2::new(table_w, header_h));
            ui.painter().rect_filled(
                header_rect,
                CornerRadius {
                    nw: (HEADER_INNER_RADIUS) as u8,
                    ne: (HEADER_INNER_RADIUS) as u8,
                    sw: 0.0 as u8,
                    se: 0.0 as u8,
                },
                self.theme.surface_hover.linear_multiply(0.4),
            );

            // Select All Checkbox
            if self.selectable {
                let cb_rect = Rect::from_min_size(table_min, Vec2::new(checkbox_w, header_h));
                let resp = ui
                    .interact(cb_rect, ui.scope_id().with("select_all"), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::CheckBox, true, self.all_selected, "Select all rows")
                });
                let center = cb_rect.center();
                let box_rect = Rect::from_center_size(center, Vec2::splat(CHECKBOX_SIZE));

                if matches!(
                    select_all_state(self.all_selected, self.indeterminate),
                    SelectAllState::Checked
                ) {
                    let fill = if resp.hovered() {
                        self.theme.accent.linear_multiply(0.9)
                    } else {
                        self.theme.accent
                    };
                    ui.painter().rect_filled(
                        box_rect,
                        CornerRadius::same(crate::components::table::config::CHECKBOX_CORNER_RADIUS as u8),
                        fill,
                    );
                    draw_crisp_checkmark(ui.painter(), center, self.theme.accent_foreground);
                } else if matches!(
                    select_all_state(self.all_selected, self.indeterminate),
                    SelectAllState::Indeterminate
                ) {
                    let fill = if resp.hovered() {
                        self.theme.accent.linear_multiply(0.9)
                    } else {
                        self.theme.accent
                    };
                    ui.painter().rect_filled(
                        box_rect,
                        CornerRadius::same(crate::components::table::config::CHECKBOX_CORNER_RADIUS as u8),
                        fill,
                    );
                    draw_crisp_minus(ui.painter(), center, self.theme.accent_foreground);
                } else {
                    let border_color = if resp.hovered() {
                        self.theme.accent
                    } else {
                        self.theme.border_default
                    };
                    let fill = if resp.hovered() {
                        self.theme.surface_hover
                    } else {
                        self.theme.surface_editor
                    };
                    ui.painter().rect_filled(
                        box_rect,
                        CornerRadius::same(crate::components::table::config::CHECKBOX_CORNER_RADIUS as u8),
                        fill,
                    );
                    ui.painter().rect_stroke(
                        box_rect,
                        CornerRadius::same(crate::components::table::config::CHECKBOX_CORNER_RADIUS as u8),
                        Stroke::new(crate::components::table::config::CHECKBOX_STROKE_WIDTH, border_color),
                        egui::StrokeKind::Inside,
                    );
                }

                if resp.clicked() {
                    on_toggle_all(!self.all_selected);
                }
            }

            // Header Column Cells (rigorously placed at exact X coordinates)
            for (col_idx, col) in self.columns.iter().enumerate() {
                let col_x = col_start_x + layout.offsets[col_idx];
                let col_w = layout.widths[col_idx];
                let col_rect = Rect::from_min_size(Pos2::new(col_x, table_min.y), Vec2::new(col_w, header_h));
                let resp = ui.interact(
                    col_rect,
                    ui.scope_id().with(("header_col", col_idx)),
                    if col.sortable {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    },
                );
                if col.sortable {
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Sort by {}", col.title))
                    });
                }

                if col.sortable && resp.hovered() {
                    ui.painter()
                        .rect_filled(col_rect, CornerRadius::ZERO, self.theme.surface_hover);
                }

                let is_sorted = self.sort_column == Some(col_idx);
                let text_color = if is_sorted {
                    self.theme.accent
                } else if resp.hovered() && col.sortable {
                    self.theme.text_primary
                } else {
                    self.theme.text_secondary
                };

                let icon = if is_sorted {
                    if self.sort_desc {
                        Icon::ArrowDown
                    } else {
                        Icon::ArrowUp
                    }
                } else {
                    Icon::ArrowUpDown
                };

                let icon_color = if is_sorted {
                    self.theme.accent
                } else {
                    self.theme
                        .text_muted
                        .linear_multiply(crate::components::table::config::SORT_ICON_FADE)
                };

                let inner_rect = col_rect.shrink2(Vec2::new(INNER_PADDING_X, 0.0));
                let align_layout = match col.align {
                    TableColumnAlign::Left => Layout::left_to_right(Align::Center),
                    TableColumnAlign::Center => Layout::centered_and_justified(egui::Direction::LeftToRight),
                    TableColumnAlign::Right => Layout::right_to_left(Align::Center),
                };

                let mut cell_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner_rect).layout(align_layout));
                cell_ui.set_clip_rect(cell_ui.clip_rect().intersect(inner_rect));
                {
                    let ui = &mut cell_ui;
                    {
                        // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                        // For right-aligned column headers, add sort icon first in right-to-left layout so it sits at far right
                        let show_sort = col.sortable && (is_sorted || resp.hovered());
                        if show_sort && col.align == TableColumnAlign::Right {
                            ui.label(
                                RichText::new(char::from(icon).to_string())
                                    .font(egui::FontId::new(
                                        SORT_ICON_SIZE,
                                        egui::FontFamily::Name("lucide".into()),
                                    ))
                                    .color(icon_color),
                            );
                            ui.add_space(SORT_ICON_GAP);
                        }

                        ui.label(
                            RichText::new(col.title)
                                .font(crate::DbProTheme::ui_medium_font(HEADER_TEXT_SIZE))
                                .color(text_color),
                        );

                        if show_sort && col.align != TableColumnAlign::Right {
                            ui.add_space(SORT_ICON_GAP);
                            ui.label(
                                RichText::new(char::from(icon).to_string())
                                    .font(egui::FontId::new(
                                        SORT_ICON_SIZE,
                                        egui::FontFamily::Name("lucide".into()),
                                    ))
                                    .color(icon_color),
                            );
                        }
                    }
                }

                if col.sortable && resp.clicked() {
                    on_sort(col_idx);
                }
            }

            // ── Header Bottom Divider ─────────────────────────────────
            let header_divider_y = table_min.y + header_h;
            ui.painter().hline(
                table_min.x..=table_min.x + table_w,
                header_divider_y,
                Stroke::new(DIVIDER_STROKE_WIDTH, self.theme.border_default),
            );

            // ── Column Resize Handles ───────────────────────────────────
            // Dragging a boundary resizes the column to its left; the last
            // column's right edge is resizable via the table edge (#363/#335).
            if self.resizable {
                let resize_key = ui.scope_id().with(("table_col_widths", self.resizable_id));
                let mut resized = false;
                for col_idx in 0..self.columns.len() {
                    let boundary_x = col_start_x + layout.offsets[col_idx] + layout.widths[col_idx];
                    let handle_rect = Rect::from_center_size(
                        Pos2::new(boundary_x, table_min.y + header_h * 0.5),
                        Vec2::new(RESIZE_HANDLE_HALF_WIDTH * 2.0, header_h),
                    );
                    let resp = ui
                        .interact(
                            handle_rect,
                            ui.scope_id().with(("col_resize", col_idx)),
                            egui::Sense::drag(),
                        )
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Splitter,
                            true,
                            format!("Resize column {}", self.columns[col_idx].title),
                        )
                    });
                    if resp.hovered() || resp.dragged() {
                        ui.painter().vline(
                            boundary_x,
                            table_min.y..=header_divider_y,
                            Stroke::new(crate::tokens::STROKE_THICK, self.theme.accent),
                        );
                    }
                    if resp.dragged() {
                        let next =
                            (layout.widths[col_idx] + resp.drag_delta().x).clamp(RESIZE_COLUMN_MIN, RESIZE_COLUMN_MAX);
                        if next != layout.widths[col_idx] {
                            layout.widths[col_idx] = next;
                            resized = true;
                        }
                    }
                }
                if resized {
                    layout.offsets = column_offsets(&layout.widths);
                    layout.total_width = layout.checkbox_width + layout.widths.iter().sum::<f32>();
                    ui.data_mut(|d| d.insert_persisted(resize_key, layout.widths.clone()));
                    table_w = ui.available_width().max(layout.total_width);
                }
            }

            // ── 2. Data Rows (Rigorously placed at exact X coordinates) ─
            let body_start_y = header_divider_y + DIVIDER_STROKE_WIDTH;

            if row_count == 0 {
                let empty_rect = Rect::from_min_size(
                    Pos2::new(table_min.x, body_start_y),
                    Vec2::new(table_w, EMPTY_BODY_RECT_HEIGHT),
                );
                let mut empty_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(empty_rect)
                        .layout(Layout::top_down(Align::Center)),
                );
                empty_ui.set_clip_rect(empty_ui.clip_rect().intersect(empty_rect));
                {
                    let ui = &mut empty_ui;
                    ui.add_space(EMPTY_BODY_TOP_SPACE);
                    ui.label(
                        RichText::new(char::from(Icon::Inbox).to_string())
                            .font(egui::FontId::new(
                                EMPTY_ICON_SIZE,
                                egui::FontFamily::Name("lucide".into()),
                            ))
                            .color(self.theme.text_muted),
                    );
                    ui.add_space(EMPTY_ICON_GAP);
                    ui.label(
                        RichText::new("No matching rows found.")
                            .size(EMPTY_TEXT_SIZE)
                            .color(self.theme.text_secondary),
                    );
                }
            } else {
                for row_idx in 0..row_count {
                    let row_y = body_start_y + (row_idx as f32 * self.row_height);
                    let row_rect =
                        Rect::from_min_size(Pos2::new(table_min.x, row_y), Vec2::new(table_w, self.row_height));

                    // Viewport culling (virtualization): skip offscreen rows to maintain 60/120 FPS at scale
                    if !ui.is_rect_visible(row_rect) {
                        continue;
                    }

                    let is_selected = is_row_selected(row_idx);
                    let row_resp = ui
                        .interact(row_rect, ui.scope_id().with(("row", row_idx)), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if let Some(row_label) = self.row_label {
                        row_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Row, true, row_label(row_idx)));
                    }

                    let hover_t = crate::components::animation::hover_t(
                        ui.ctx(),
                        row_resp.id.with("row_hover"),
                        row_resp.hovered() && !is_selected,
                    );
                    let select_t =
                        crate::components::animation::hover_t(ui.ctx(), row_resp.id.with("row_sel"), is_selected);

                    // Alternating row stripes (Ant Design style)
                    if row_idx % 2 == 1 {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::ZERO,
                            self.theme.surface_hover.linear_multiply(0.25),
                        );
                    }

                    if select_t > 0.001 {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::ZERO,
                            crate::components::animation::lerp_color(
                                Color32::TRANSPARENT,
                                self.theme.accent_soft,
                                select_t,
                            ),
                        );
                    } else if hover_t > 0.001 {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::ZERO,
                            crate::components::animation::lerp_color(
                                Color32::TRANSPARENT,
                                self.theme.surface_hover,
                                hover_t,
                            ),
                        );
                    }

                    // Checkbox cell
                    if self.selectable {
                        let cb_rect =
                            Rect::from_min_size(Pos2::new(table_min.x, row_y), Vec2::new(checkbox_w, self.row_height));
                        let cb_resp = ui
                            .interact(cb_rect, ui.scope_id().with(("row_cb", row_idx)), egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        cb_resp.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::CheckBox,
                                true,
                                is_selected,
                                format!("Select row {}", row_idx + 1),
                            )
                        });
                        let center = cb_rect.center();
                        let box_rect = Rect::from_center_size(center, Vec2::splat(CHECKBOX_SIZE));

                        if is_selected {
                            let fill = if cb_resp.hovered() {
                                self.theme.accent.linear_multiply(0.9)
                            } else {
                                self.theme.accent
                            };
                            ui.painter().rect_filled(
                                box_rect,
                                CornerRadius::same(crate::components::table::config::CHECKBOX_CORNER_RADIUS as u8),
                                fill,
                            );
                            draw_crisp_checkmark(ui.painter(), center, self.theme.accent_foreground);
                        } else {
                            let border_color = if cb_resp.hovered() {
                                self.theme.accent
                            } else {
                                self.theme.border_default
                            };
                            let fill = if cb_resp.hovered() {
                                self.theme.surface_hover
                            } else {
                                self.theme.surface_editor
                            };
                            ui.painter().rect_filled(
                                box_rect,
                                CornerRadius::same(crate::components::table::config::CHECKBOX_CORNER_RADIUS as u8),
                                fill,
                            );
                            ui.painter().rect_stroke(
                                box_rect,
                                CornerRadius::same(crate::components::table::config::CHECKBOX_CORNER_RADIUS as u8),
                                Stroke::new(crate::components::table::config::CHECKBOX_STROKE_WIDTH, border_color),
                                egui::StrokeKind::Inside,
                            );
                        }

                        if cb_resp.clicked() {
                            on_toggle_row(row_idx);
                        }
                    }

                    // Data cells (EXACT same X coordinates and padding as Header!)
                    for (col_idx, col) in self.columns.iter().enumerate() {
                        let col_x = col_start_x + layout.offsets[col_idx];
                        let col_w = layout.widths[col_idx];
                        let cell_rect = Rect::from_min_size(Pos2::new(col_x, row_y), Vec2::new(col_w, self.row_height));
                        let inner_rect = cell_rect.shrink2(Vec2::new(INNER_PADDING_X, 0.0));

                        let align_layout = match col.align {
                            TableColumnAlign::Left => Layout::left_to_right(Align::Center),
                            TableColumnAlign::Center => Layout::centered_and_justified(egui::Direction::LeftToRight),
                            TableColumnAlign::Right => Layout::right_to_left(Align::Center),
                        };

                        let mut cell_ui =
                            ui.new_child(egui::UiBuilder::new().max_rect(inner_rect).layout(align_layout));
                        // Allow widget strokes into cell padding without leaking into neighboring cells.
                        cell_ui.set_clip_rect(
                            cell_ui
                                .clip_rect()
                                .intersect(inner_rect.expand(1.0).intersect(cell_rect)),
                        );
                        render_cell(&mut cell_ui, row_idx, col_idx);
                    }

                    // Row horizontal divider
                    if row_idx < row_count - 1 {
                        let div_y = row_y + self.row_height;
                        ui.painter().hline(
                            table_min.x..=table_min.x + table_w,
                            div_y,
                            Stroke::new(DIVIDER_STROKE_WIDTH, self.theme.border_subtle),
                        );
                    }
                }
            }

            // ── 3. Vertical Column Gridlines (Crisp vertical alignment) ──
            if self.show_vertical_grid {
                let grid_bottom = body_start_y + total_rows_h;

                // Line between checkbox and first column
                if self.selectable {
                    ui.painter().vline(
                        col_start_x,
                        table_min.y..=grid_bottom,
                        Stroke::new(DIVIDER_STROKE_WIDTH, self.theme.border_subtle),
                    );
                }

                // Lines between each column
                for &offset in layout.offsets.iter().skip(1).take(self.columns.len().saturating_sub(1)) {
                    let col_x = col_start_x + offset;
                    ui.painter().vline(
                        col_x,
                        table_min.y..=grid_bottom,
                        Stroke::new(DIVIDER_STROKE_WIDTH, self.theme.border_subtle),
                    );
                }
            }

            // Advance cursor past the entire table height
            ui.advance_cursor_after_rect(Rect::from_min_size(table_min, Vec2::new(table_w, total_table_h)));
        });
    }
}
