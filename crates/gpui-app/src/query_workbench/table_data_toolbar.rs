//! View tabs of an open table, and the actions on its rows.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    popover::{Popover, PopoverState},
    separator::Separator,
    tab::{Tab, TabBar},
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
};
use gpui_kit::{div, Anchor, AnyElement, Context, Entity, IntoElement as _, ParentElement as _, Styled as _};

use db_pro_core::domain::schema::RelationKind;

use super::table_data_preview::{TableDataPreview, TablePreviewMode};
use super::QueryWorkbench;
use crate::app::tokens;

/// A tab above the table: one of its own views, or the diagram, which opens beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewTab {
    Mode(TablePreviewMode),
    Diagram,
}

/// Every table shows these; `kind` adds Definition (view/materialized view)
/// and Refresh (materialized view only) between Diagram and DDL. A base table
/// (`kind` is `None`) gets the editable Properties tab instead of the
/// read-only Structure tab that views and foreign tables use.
fn view_tabs(kind: Option<RelationKind>) -> Vec<ViewTab> {
    let structure_or_properties = if kind.is_none() {
        ViewTab::Mode(TablePreviewMode::Properties)
    } else {
        ViewTab::Mode(TablePreviewMode::Structure)
    };
    let mut tabs = vec![
        ViewTab::Mode(TablePreviewMode::Data),
        ViewTab::Mode(TablePreviewMode::Record),
        structure_or_properties,
        ViewTab::Diagram,
    ];
    if matches!(kind, Some(RelationKind::View | RelationKind::MaterializedView)) {
        tabs.push(ViewTab::Mode(TablePreviewMode::Definition));
    }
    if kind == Some(RelationKind::MaterializedView) {
        tabs.push(ViewTab::Mode(TablePreviewMode::Refresh));
    }
    tabs.push(ViewTab::Mode(TablePreviewMode::Ddl));
    tabs.push(ViewTab::Mode(TablePreviewMode::Profile));
    tabs
}

impl ViewTab {
    fn label(self) -> &'static str {
        match self {
            Self::Mode(mode) => mode.label(),
            Self::Diagram => "ER Diagram",
        }
    }

    fn icon(self) -> LucideIcon {
        match self {
            Self::Mode(TablePreviewMode::Data) => LucideIcon::Table,
            Self::Mode(TablePreviewMode::Record) => LucideIcon::Rows3,
            Self::Mode(TablePreviewMode::Structure) => LucideIcon::SlidersHorizontal,
            Self::Mode(TablePreviewMode::Properties) => LucideIcon::SlidersHorizontal,
            Self::Mode(TablePreviewMode::Ddl) => LucideIcon::Code,
            Self::Mode(TablePreviewMode::Profile) => LucideIcon::ChartPie,
            Self::Mode(TablePreviewMode::Definition) => LucideIcon::FileCode,
            Self::Mode(TablePreviewMode::Refresh) => LucideIcon::RefreshCw,
            Self::Diagram => LucideIcon::Workflow,
        }
    }
}

fn relation_kind_label(kind: Option<RelationKind>) -> &'static str {
    match kind {
        Some(RelationKind::View) => "View",
        Some(RelationKind::MaterializedView) => "Materialized View",
        Some(RelationKind::ForeignTable) => "Foreign Table",
        None => "Table",
    }
}

fn targets_label(verb: &str, rows: usize) -> String {
    format!("{verb} ({rows})")
}

fn save_shortcut() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘S"
    } else {
        "Ctrl+S"
    }
}

impl QueryWorkbench {
    fn open_view_tab(&mut self, tab: ViewTab) {
        match tab {
            ViewTab::Mode(mode) => self.set_table_preview_mode(mode),
            ViewTab::Diagram => {
                if let Some((schema, table)) = self.active_table_key() {
                    self.open_schema_diagram(schema, table);
                }
            }
        }
    }

    pub(super) fn render_table_view_tabs(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.preview_relation_kind();
        let view_tabs = view_tabs(kind);
        let selected = view_tabs
            .iter()
            .position(|tab| *tab == ViewTab::Mode(preview.mode))
            .unwrap_or(0);
        let tabs = view_tabs.iter().map(|tab| {
            Tab::new()
                .label(tab.label())
                .prefix(Icon::new(tab.icon()).xsmall().ml_2())
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .gap_4()
            .px_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                TabBar::new("table-view-tabs")
                    .underline()
                    .small()
                    .selected_index(selected)
                    .children(tabs)
                    .on_click(cx.listener(move |this, index: &usize, _, cx| {
                        if let Some(tab) = view_tabs.get(*index) {
                            this.open_view_tab(*tab);
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(tokens::text_caption())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "Object: {}.{} ({})",
                        preview.schema,
                        preview.table,
                        relation_kind_label(kind)
                    )),
            )
            .into_any_element()
    }

    pub(super) fn render_table_toolbar(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_nowrap()
            .items_center()
            .flex_shrink_0()
            .gap_1p5()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .children(self.render_save_actions(preview, cx))
            .child(Separator::vertical().h_4())
            .child(self.render_add_row(preview, cx))
            .child(Separator::vertical().h_4())
            .child(self.render_refresh_action(preview, cx))
            .children(
                preview
                    .result
                    .is_some()
                    .then(|| self.render_export_action(|menu, _| menu, cx)),
            )
            .child(self.render_more_menu(cx))
            .child(div().flex_1())
            .child(self.render_inspector_toggle(cx))
            .into_any_element()
    }

    fn render_save_actions(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let edit = &preview.edit;
        let count = edit.staged_count();
        let blocked = count == 0 || edit.is_pending();
        let save = Button::new("save-table-changes")
            .small()
            .icon(LucideIcon::Save)
            .label(format!("Save ({count})"))
            .tooltip(if edit.review_open {
                format!("Submit the reviewed changes ({})", save_shortcut())
            } else {
                format!("Review the changes before saving ({})", save_shortcut())
            })
            .loading(edit.is_pending())
            .disabled(blocked || !edit.accepts_changes() || self.connection.readonly)
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_table_preview_edits();
                cx.notify();
            }));
        let save = if count > 0 { save.primary() } else { save.outline() };
        // After an unknown outcome the rows have to be read again first.
        let must_refresh = edit.outcome_unknown && !edit.refreshed_after_unknown;
        let revert = Button::new("revert-table-changes")
            .outline()
            .small()
            .icon(LucideIcon::Undo2)
            .label("Revert")
            .tooltip("Take back every staged change")
            .disabled(blocked || must_refresh)
            .on_click(cx.listener(|this, _, window, cx| this.open_table_discard_dialog(false, window, cx)));
        [save.into_any_element(), revert.into_any_element()]
    }

    fn render_add_row(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        let blocker = self.row_edit_blocker(preview);
        Button::new("insert-table-row")
            .ghost()
            .small()
            .icon(LucideIcon::SquarePlus)
            .label("Add row")
            .tooltip(blocker.unwrap_or("Fill in a new row"))
            .disabled(blocker.is_some() || preview.edit.has_open_draft())
            .on_click(cx.listener(|this, _, window, cx| {
                this.begin_table_preview_insert(window, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_more_menu(&self, cx: &Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        Popover::new("table-more-popover")
            .anchor(Anchor::TopRight)
            .trigger(
                Button::new("table-more")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Ellipsis)
                    .accessibility_label("More row actions and columns")
                    .tooltip("More row actions and columns"),
            )
            .content(move |_, _, cx| {
                let menu = cx.entity();
                div().children(view.upgrade().and_then(|view| {
                    view.update(cx, |this, cx| {
                        this.table_preview
                            .as_ref()
                            .map(|preview| this.render_more_actions(preview, menu, cx))
                    })
                }))
            })
            .into_any_element()
    }

    fn render_more_actions(
        &self,
        preview: &TableDataPreview,
        menu: Entity<PopoverState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let blocker = self.row_edit_blocker(preview);
        let blocked = blocker.is_some() || preview.edit.has_open_draft();
        let targets = preview.selection.target_rows().len();
        let button =
            |id: &'static str, icon: LucideIcon, label: String| Button::new(id).ghost().small().icon(icon).label(label);
        let insert_menu = menu.clone();
        let insert_many = button("insert-table-rows", LucideIcon::ListPlus, "Bulk insert".to_owned())
            .tooltip(blocker.unwrap_or("Add many rows from JSON, or let AI generate them"))
            .disabled(blocked)
            .on_click(cx.listener(move |this, _, window, cx| {
                insert_menu.update(cx, |menu, cx| menu.dismiss(window, cx));
                this.begin_batch_insert(window, cx);
                cx.notify();
            }));
        let update_menu = menu.clone();
        let needs_row = blocker.or((targets == 0).then_some("Tick or select rows first"));
        let update = button(
            "update-table-rows",
            LucideIcon::SquarePen,
            targets_label("Update", targets),
        )
        .tooltip(needs_row.unwrap_or("Set columns of the ticked rows, or of the selected ones when none is ticked"))
        .disabled(blocked || targets == 0)
        .on_click(cx.listener(move |this, _, window, cx| {
            update_menu.update(cx, |menu, cx| menu.dismiss(window, cx));
            this.begin_rows_update(window, cx);
            cx.notify();
        }));
        let delete = button("delete-table-row", LucideIcon::Trash, targets_label("Delete", targets))
            .tooltip(needs_row.unwrap_or("Stage these rows for deletion, or take that back"))
            .disabled(blocked || targets == 0)
            .on_click(cx.listener(move |this, _, window, cx| {
                menu.update(cx, |menu, cx| menu.dismiss(window, cx));
                this.toggle_target_rows_delete();
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(insert_many)
            .child(update)
            .child(delete)
            .child(Separator::horizontal())
            .children(
                (preview.result.is_some() && !preview.edit.has_open_draft())
                    .then(|| self.render_columns_list(preview, cx)),
            )
            .into_any_element()
    }

    /// Why rows cannot be changed now, for tooltips.
    pub(super) fn row_edit_blocker(&self, preview: &TableDataPreview) -> Option<&'static str> {
        if self.connection.readonly {
            return Some("This connection is read-only");
        }
        let Some(info) = &preview.table_info else {
            return Some("The table structure is not loaded yet");
        };
        if info.primary_key.as_ref().is_none_or(Vec::is_empty) {
            return Some("Rows cannot be changed here: the table has no primary key");
        }
        if preview.edit.conflict().is_some() {
            return Some("Settle the conflict first");
        }
        (!preview.edit.accepts_changes() || preview.request_id.is_some())
            .then_some("Wait for the current work to finish")
    }

    fn render_refresh_action(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        let busy = preview.request_id.is_some() || preview.table_info_request.is_some() || preview.edit.is_pending();
        Button::new("refresh-table-rows")
            .ghost()
            .small()
            .icon(LucideIcon::RefreshCw)
            .label("Refresh")
            .tooltip("Read the rows again; staged changes stay")
            .loading(busy)
            .disabled(busy || preview.edit.has_open_draft())
            .on_click(cx.listener(|this, _, _, cx| {
                this.reload_table_preview();
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_inspector_toggle(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("toggle-table-inspector")
            .outline()
            .small()
            .icon(LucideIcon::PanelRight)
            .label("Inspector")
            .selected(self.table_inspector_open && !self.export_panel_visible())
            .on_click(cx.listener(|this, _, window, cx| {
                // Both use the space beside the grid.
                if this.export_panel_visible() {
                    this.close_export_panel(window, cx);
                    this.table_inspector_open = true;
                } else {
                    this.table_inspector_open = !this.table_inspector_open;
                }
                cx.notify();
            }))
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/table_data_toolbar_tests.rs"]
mod tests;
