// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
//! Saved-query library and local history sidebar rendering.
use super::sidebar_constants::{LOCAL_HISTORY_LIMIT, LOCAL_HISTORY_TITLE_CHARS};
use super::*;
use lucide_icons::Icon;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SidebarQueryLibraryAction {
    NewQuery,
    OpenQuery(String),
    InsertSql(String),
    CopySql { name: String, sql: String },
    Rename(UiSavedQuerySummary),
    RequestDelete(String),
    ConfirmDelete(String),
    CancelDelete,
    RequestDeleteFolder(Option<String>),
    OpenHistory(String),
}

pub(super) struct SidebarQueryLibraryContext<'a> {
    pub(super) theme: DbProTheme,
    pub(super) saved_queries: &'a [UiSavedQuerySummary],
    pub(super) query_folders: &'a [UiQueryFolderSummary],
    pub(super) history: &'a [String],
}

impl SidebarQueryLibraryContext<'_> {
    pub(super) fn draw_saved_queries(&self, ui: &mut egui::Ui) -> Vec<SidebarQueryLibraryAction> {
        if self.saved_queries.is_empty() {
            return self.draw_empty_saved_queries(ui);
        }

        // Group by folder name without cloning the summaries — the grouping
        // is per-frame view work, so it borrows.
        let unfiled = t!("sidebar.unfiled");
        let mut groups: Vec<(&str, Vec<&UiSavedQuerySummary>)> = Vec::new();
        for query in self.saved_queries {
            let folder = query.folder.as_deref().unwrap_or(unfiled.as_ref());
            if let Some((_, queries)) = groups.iter_mut().find(|(name, _)| *name == folder) {
                queries.push(query);
            } else {
                groups.push((folder, vec![query]));
            }
        }

        let mut actions = Vec::new();
        for (folder, queries) in groups {
            actions.extend(self.draw_saved_query_folder(ui, folder, queries));
        }
        actions
    }

    pub(super) fn draw_local_history(&self, ui: &mut egui::Ui) -> Vec<SidebarQueryLibraryAction> {
        if self.history.is_empty() {
            ui.label(
                RichText::new(t!("sidebar.no_ran_queries"))
                    .small()
                    .color(self.theme.text_muted),
            );
            return Vec::new();
        }

        let mut actions = Vec::new();
        for query in self.history.iter().rev().take(LOCAL_HISTORY_LIMIT) {
            let first_line = query.lines().next().unwrap_or("query").trim();
            let display = crate::components::truncate_ellipsis(first_line, LOCAL_HISTORY_TITLE_CHARS);
            if sidebar_item(ui, Icon::History, &display, false, self.theme)
                .on_hover_text(query)
                .clicked()
            {
                actions.push(SidebarQueryLibraryAction::OpenHistory(query.clone()));
            }
            ui.add_space(SPACE_XXS);
        }
        actions
    }

    pub(super) fn draw_delete_confirmation(
        &self,
        ui: &mut egui::Ui,
        query_id: &str,
    ) -> Option<SidebarQueryLibraryAction> {
        let mut action = None;
        ui.colored_label(self.theme.warning, t!("sidebar.delete_saved_prompt").as_ref());
        ui.horizontal(|ui| {
            if Button::new(self.theme)
                .text(t!("sidebar.confirm_delete").as_ref())
                .variant(ButtonVariant::Destructive)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
            {
                action = Some(SidebarQueryLibraryAction::ConfirmDelete(query_id.to_owned()));
            }
            if Button::new(self.theme)
                .text(t!("common.cancel"))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
            {
                action = Some(SidebarQueryLibraryAction::CancelDelete);
            }
        });
        action
    }

    fn draw_empty_saved_queries(&self, ui: &mut egui::Ui) -> Vec<SidebarQueryLibraryAction> {
        let mut actions = Vec::new();
        Card::new(self.theme).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(char::from(Icon::Bookmark).to_string())
                        .font(font_icon(ICON_DEFAULT))
                        .color(self.theme.accent),
                );
                ui.add_space(SPACE_XS);
                ui.label(RichText::new(t!("sidebar.no_saved")).strong());
                ui.label(
                    RichText::new(t!("sidebar.save_hint"))
                        .small()
                        .color(self.theme.text_muted),
                );
                ui.add_space(SPACE_SM);
                if Button::new(self.theme)
                    .icon(Icon::Plus)
                    .text(t!("sidebar.new_query").as_ref())
                    .variant(ButtonVariant::Secondary)
                    .size(ButtonSize::Sm)
                    .show(ui)
                    .clicked()
                {
                    actions.push(SidebarQueryLibraryAction::NewQuery);
                }
            });
        });
        actions
    }

    fn draw_saved_query_folder(
        &self,
        ui: &mut egui::Ui,
        folder: &str,
        queries: Vec<&UiSavedQuerySummary>,
    ) -> Vec<SidebarQueryLibraryAction> {
        let folder_id = self
            .query_folders
            .iter()
            .find(|item| item.name == folder)
            .map(|item| item.id.clone());
        let mut actions = Vec::new();
        let header = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            ui.make_persistent_id(("saved-query-folder", folder)),
            true,
        )
        .show_header(ui, |ui| {
            ui.label(icon_text(Icon::FolderOpen, folder, self.theme.text_primary));
            ui.label(
                RichText::new(t!("sidebar.folder_count", n = queries.len()))
                    .small()
                    .color(self.theme.text_muted),
            );
        });
        let (toggle_response, header_response, _) = header.body(|ui| {
            for query in queries {
                actions.extend(self.draw_saved_query_entry(ui, query));
            }
        });
        // The collapsing chevron reports an unnamed Click node to AccessKit —
        // label it after the fact so screen readers announce the folder (#344).
        toggle_response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), folder.to_owned()));
        let theme = self.theme;
        context_action_menu(ui, &header_response.response, theme, |ui, close_menu| {
            if folder_id.is_some()
                && ctx_menu_item(
                    ui,
                    Some(Icon::Trash2),
                    t!("sidebar.delete_folder").as_ref(),
                    None,
                    theme.danger,
                    theme,
                )
                .clicked()
            {
                actions.push(SidebarQueryLibraryAction::RequestDeleteFolder(folder_id.clone()));
                *close_menu = true;
            }
        });
        actions
    }

    fn draw_saved_query_entry(&self, ui: &mut egui::Ui, query: &UiSavedQuerySummary) -> Vec<SidebarQueryLibraryAction> {
        let response = sidebar_item(ui, Icon::FileCode2, &query.name, false, self.theme);
        let is_context_menu = is_context_menu_triggered(&response, ui);
        let mut actions = self.draw_saved_query_menu(ui, &response, query);
        if response.clicked() && !is_context_menu {
            actions.push(SidebarQueryLibraryAction::OpenQuery(query.sql.clone()));
        }
        actions
    }

    fn draw_saved_query_menu(
        &self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        query: &UiSavedQuerySummary,
    ) -> Vec<SidebarQueryLibraryAction> {
        let mut actions = Vec::new();
        context_action_menu(ui, response, self.theme, |ui, close_menu| {
            if ctx_menu_item(
                ui,
                Some(Icon::FileCode2),
                t!("sidebar.open_as_new").as_ref(),
                Some("⏎"),
                self.theme.text_primary,
                self.theme,
            )
            .clicked()
            {
                actions.push(SidebarQueryLibraryAction::OpenQuery(query.sql.clone()));
                *close_menu = true;
            }
            if ctx_menu_item(
                ui,
                Some(Icon::ArrowRight),
                t!("sidebar.insert_into_current").as_ref(),
                Some("⌥⏎"),
                self.theme.text_primary,
                self.theme,
            )
            .clicked()
            {
                actions.push(SidebarQueryLibraryAction::InsertSql(query.sql.clone()));
                *close_menu = true;
            }
            if ctx_menu_item(
                ui,
                Some(Icon::Copy),
                t!("sidebar.copy_sql").as_ref(),
                None,
                self.theme.text_primary,
                self.theme,
            )
            .clicked()
            {
                actions.push(SidebarQueryLibraryAction::CopySql {
                    name: query.name.clone(),
                    sql: query.sql.clone(),
                });
                *close_menu = true;
            }
            Separator::horizontal(self.theme).show(ui);
            if ctx_menu_item(
                ui,
                Some(Icon::Pencil),
                t!("sidebar.rename_query").as_ref(),
                None,
                self.theme.text_primary,
                self.theme,
            )
            .clicked()
            {
                actions.push(SidebarQueryLibraryAction::Rename(query.clone()));
                *close_menu = true;
            }
            if ctx_menu_item(
                ui,
                Some(Icon::Trash2),
                t!("sidebar.delete_query").as_ref(),
                None,
                self.theme.danger,
                self.theme,
            )
            .clicked()
            {
                actions.push(SidebarQueryLibraryAction::RequestDelete(query.id.clone()));
                *close_menu = true;
            }
        });
        actions
    }
}
