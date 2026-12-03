//! Table-index presentation.
use super::super::*;
use crate::components::table::{Table, TableColumn};
use crate::tokens::SPACE_SM;
use crate::UiTableIndex;
use egui::RichText;
use lucide_icons::Icon;

pub(super) struct TableIndexesContext<'a> {
    pub(super) theme: DbProTheme,
    pub(super) info: &'a UiTableInfo,
    pub(super) search: &'a mut String,
}

pub(super) fn draw_loading(theme: DbProTheme, ui: &mut egui::Ui) {
    ui.label(RichText::new("Table structure is still loading…").color(theme.text_muted));
}

impl TableIndexesContext<'_> {
    pub(super) fn draw(&mut self, ui: &mut egui::Ui) {
        Card::new(self.theme).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            self.draw_header(ui);
            ui.add_space(8.0);
            let matching_indexes = self.matching_indexes();
            if matching_indexes.is_empty() {
                EmptyState::new(
                    Icon::List,
                    &t!("table.no_indexes"),
                    "This table has no indexes defined or none match the search.",
                    self.theme,
                )
                .show(ui);
                return;
            }
            self.draw_table(ui, &matching_indexes);
        });
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let count = self.info.indexes.len();
        table_workspace_surface_view::draw_metadata_filter_header(
            ui,
            self.theme,
            "Indexes",
            self.search,
            "Filter indexes…",
            &format!("Total: {count} {}", if count == 1 { "index" } else { "indexes" }),
        );
    }

    fn matching_indexes(&self) -> Vec<&UiTableIndex> {
        let filter_lower = self.search.trim().to_lowercase();
        self.info
            .indexes
            .iter()
            .filter(|index| {
                filter_lower.is_empty()
                    || index.name.to_lowercase().contains(&filter_lower)
                    || index
                        .columns
                        .iter()
                        .any(|column| column.to_lowercase().contains(&filter_lower))
            })
            .collect()
    }

    fn draw_table(&self, ui: &mut egui::Ui, indexes: &[&UiTableIndex]) {
        ScrollArea::new(self.theme)
            .horizontal(true)
            .vertical(false)
            .id_salt("indexes-table-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let columns = index_columns(ui.available_width());
                Table::new(&columns, self.theme)
                    .resizable("indexes-table")
                    .row_height(34.0)
                    .show(
                        ui,
                        indexes.len(),
                        |_| false,
                        |_| {},
                        |_| {},
                        |_| {},
                        |ui, row_idx, col_idx| self.draw_cell(ui, indexes[row_idx], col_idx),
                    );
            });
    }

    fn draw_cell(&self, ui: &mut egui::Ui, index: &UiTableIndex, col_idx: usize) {
        match col_idx {
            0 => self.draw_name_cell(ui, index),
            1 => self.draw_text_cell(ui, index.columns.join(", ")),
            2 => self.draw_text_cell(ui, index.method.clone()),
            3 => self.draw_text_cell(
                ui,
                if index.include_columns.is_empty() {
                    "—".to_owned()
                } else {
                    index.include_columns.join(", ")
                },
            ),
            4 => {
                let pred_str = index.predicate.as_deref().unwrap_or("—");
                ui.add(
                    egui::Label::new(RichText::new(pred_str).monospace().color(self.theme.text_secondary)).truncate(),
                )
                .on_hover_text(format!("{}\n{}", index.name, index.definition));
            }
            5 => self.draw_status_cell(ui, index),
            _ => {}
        }
    }

    fn draw_name_cell(&self, ui: &mut egui::Ui, index: &UiTableIndex) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_SM;
            let icon = if index.unique { Icon::BadgeCheck } else { Icon::List };
            let color = if index.unique {
                self.theme.accent
            } else {
                self.theme.text_muted
            };
            ui.label(
                RichText::new(char::from(icon).to_string())
                    .font(font_icon(ICON_DEFAULT))
                    .color(color),
            );
            index_name_label(ui, index, self.theme);
        });
    }

    fn draw_text_cell(&self, ui: &mut egui::Ui, text: String) {
        ui.add(egui::Label::new(RichText::new(&text).monospace().color(self.theme.text_secondary)).truncate())
            .on_hover_text(&text);
    }

    fn draw_status_cell(&self, ui: &mut egui::Ui, index: &UiTableIndex) {
        let status = if index.unique {
            if index.primary {
                "PRIMARY KEY"
            } else {
                "Enforces uniqueness"
            }
        } else {
            "Active index"
        };
        ui.add(egui::Label::new(RichText::new(status).font(font_caption()).color(self.theme.text_muted)).truncate())
            .on_hover_text(status);
    }
}

fn index_name_label(ui: &mut egui::Ui, index: &UiTableIndex, theme: DbProTheme) -> egui::Response {
    let response = ui
        .add(
            egui::Label::new(RichText::new(&index.name).strong().color(theme.text_primary))
                .truncate()
                .sense(egui::Sense::hover())
                .selectable(false),
        )
        .on_hover_text(format!("{}\n{}", index.name, index.definition));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), &index.name));
    response
}

fn index_columns(available_width: f32) -> [TableColumn<'static>; 6] {
    let width = (available_width - 2.0).max(640.0);
    [
        TableColumn::new("Index Name").width(width * 0.20),
        TableColumn::new("Indexed Columns").width(width * 0.21),
        TableColumn::fixed("Method", width * 0.10),
        TableColumn::new("INCLUDE").width(width * 0.16),
        TableColumn::new("Predicate").width(width * 0.15),
        TableColumn::new("Status").width(width * 0.18),
    ]
}

#[cfg(test)]
#[path = "tests/table_indexes_surface_view_tests.rs"]
mod tests;
