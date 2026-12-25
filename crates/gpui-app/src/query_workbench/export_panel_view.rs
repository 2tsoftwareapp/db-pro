//! The Export panel beside a query result or an open table.

use db_pro_core::application::delimited_transfer::DelimitedSafety;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::Input,
    progress::Progress,
    radio::Radio,
    scroll::ScrollableElement as _,
    select::Select,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::export::ExportFormat;
use super::export_panel::{preview_lines, preview_text, ChoiceSelect, ExportOrigin, ExportPanel};
use super::export_rows::{rows_label, ExportRows, ExportScope};
use super::export_run::ExportRun;
use super::QueryWorkbench;
use crate::app::theme::{error_accent, surface_lowest};
use crate::app::tokens;

type PanelContext<'a> = Context<'a, QueryWorkbench>;

impl QueryWorkbench {
    /// The panel, when it belongs to the tab on screen.
    pub(super) fn render_export_panel(&self, cx: &PanelContext<'_>) -> Option<AnyElement> {
        let panel = self.visible_export_panel()?;
        let rows = self.export_rows(cx);
        let running = self.panel_export_running();
        let body = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_export_source(panel, cx))
            .children(rows.as_ref().map(|rows| render_scopes(panel, rows, running, cx)))
            .when(rows.is_none(), |body| {
                body.child(muted(
                    "The rows are not loaded. Run the query or refresh the table.",
                    cx,
                ))
            })
            .child(render_options(panel, running, cx))
            .child(render_destination(panel, running, cx))
            .children(rows.as_ref().map(|rows| render_preview(panel, rows, cx)));
        Some(
            div()
                .id("export-panel")
                .track_focus(&panel.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_export_panel(window, cx);
                        cx.stop_propagation();
                    }
                }))
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(tokens::export_panel_width())
                .h_full()
                .min_h_0()
                .border_l_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .text_size(tokens::text_caption())
                .child(render_header(panel, cx))
                .child(div().flex_1().min_h_0().overflow_y_scrollbar().p_3().child(body))
                .child(self.render_export_footer(panel, rows.as_ref(), cx))
                .into_any_element(),
        )
    }

    fn render_export_source(&self, panel: &ExportPanel, cx: &PanelContext<'_>) -> AnyElement {
        let (title, name, note) = match &panel.origin {
            ExportOrigin::Query(_) => {
                let tab = self.active_tab();
                let section = tab
                    .selected_pinned_result
                    .is_none()
                    .then(|| tab.executed_section_number(tab.selected_statement))
                    .flatten();
                let name = match section {
                    Some(section) => format!("{} · §{section}", tab.title),
                    None => tab.title.clone(),
                };
                (
                    "SOURCE QUERY",
                    name,
                    "Exports query result rows only (not a database backup).",
                )
            }
            ExportOrigin::Table((schema, table)) => {
                let name = if schema.is_empty() {
                    table.clone()
                } else {
                    format!("{schema}.{table}")
                };
                ("SOURCE TABLE", name, "Exports table rows only (not a database backup).")
            }
        };
        let staged = self
            .table_preview
            .as_ref()
            .map_or(0, |preview| preview.edit.staged_count());
        card(cx)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(section_title(title, cx))
                    .child(div().text_color(cx.theme().blue).child("Read-only")),
            )
            .child(
                div()
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(name),
            )
            .child(muted(note, cx))
            .when(staged > 0, |card| {
                let note = format!("{staged} staged changes are not in the database yet, so the file leaves them out.");
                card.child(div().text_color(cx.theme().warning).child(note))
            })
            .into_any_element()
    }

    fn render_export_footer(
        &self,
        panel: &ExportPanel,
        rows: Option<&ExportRows<'_>>,
        cx: &PanelContext<'_>,
    ) -> AnyElement {
        let footer = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(cx.theme().border);
        if let Some(run) = &self.export_run {
            let own = run.origin == panel.origin;
            return render_running(footer, run, own, cx).into_any_element();
        }
        if let Some(path) = &panel.asks_to_replace {
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            return render_replace_question(footer, &name, cx).into_any_element();
        }
        if let Some(written) = &panel.written {
            let path = written.path.clone();
            return footer
                .child(
                    div()
                        .flex()
                        .gap_1p5()
                        .text_color(cx.theme().success)
                        .child(Icon::new(LucideIcon::CircleCheck).small())
                        .child(written.summary.clone()),
                )
                .child(muted(written.path.display().to_string(), cx))
                .child(
                    action_row()
                        .child(
                            Button::new("export-reveal")
                                .outline()
                                .small()
                                .flex_1()
                                .icon(LucideIcon::FolderOpen)
                                .label("Show in folder")
                                .on_click(move |_, _, cx| cx.reveal_path(&path)),
                        )
                        .child(close_button("Done", cx)),
                )
                .into_any_element();
        }
        let blocker = rows.map_or(Some("There are no rows to export."), |rows| rows.blocker(panel.scope));
        let status = match (&panel.error, blocker, rows) {
            (Some(error), _, _) => div().text_color(error_accent(cx.theme())).child(error.clone()),
            (None, None, _) if panel.stopped => muted("Export stopped. No file was written.", cx),
            (None, None, Some(rows)) => muted(
                format!(
                    "Ready to export {} · Nothing has been written yet.",
                    rows.describe(panel.scope)
                ),
                cx,
            ),
            (None, blocker, _) => muted(blocker.unwrap_or_default(), cx),
        };
        let count = rows.and_then(|rows| rows.count(panel.scope));
        footer
            .child(status)
            .child(
                action_row()
                    .child(
                        Button::new("export-start")
                            .primary()
                            .small()
                            .flex_1()
                            .icon(LucideIcon::Download)
                            .label(count.map_or_else(
                                || "Export all rows".to_owned(),
                                |count| format!("Export {}", rows_label(count)),
                            ))
                            .disabled(blocker.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.start_export(cx))),
                    )
                    .child(close_button("Cancel", cx)),
            )
            .into_any_element()
    }
}

fn render_header(panel: &ExportPanel, cx: &PanelContext<'_>) -> Div {
    let title = match panel.origin {
        ExportOrigin::Query(_) => "Export Query Result",
        ExportOrigin::Table(_) => "Export Table Data",
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(tokens::text_ui())
                .font_semibold()
                .child(Icon::new(LucideIcon::Download).small().text_color(cx.theme().blue))
                .child(title),
        )
        .child(
            Button::new("export-close")
                .ghost()
                .small()
                .icon(LucideIcon::X)
                .tooltip("Close (Esc)")
                .on_click(cx.listener(|this, _, window, cx| this.close_export_panel(window, cx))),
        )
}

fn render_scopes(panel: &ExportPanel, rows: &ExportRows<'_>, running: bool, cx: &PanelContext<'_>) -> AnyElement {
    let cards: Vec<AnyElement> = rows
        .scopes()
        .into_iter()
        .map(|scope| render_scope(panel, rows, scope, running, cx))
        .collect();
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(section_title("EXPORT SCOPE", cx))
        .children(cards)
        .into_any_element()
}

fn render_scope(
    panel: &ExportPanel,
    rows: &ExportRows<'_>,
    scope: ExportScope,
    running: bool,
    cx: &PanelContext<'_>,
) -> AnyElement {
    let blocker = rows.blocker(scope);
    let chosen = panel.scope == scope;
    let enabled = blocker.is_none() && !running;
    let is_table = matches!(panel.origin, ExportOrigin::Table(_));
    let (id, label) = match scope {
        ExportScope::Selected => ("export-scope-selected", "Selected rows"),
        ExportScope::Matching => ("export-scope-matching", "Rows matching the search"),
        ExportScope::Loaded => ("export-scope-loaded", "Loaded rows"),
        ExportScope::Complete if is_table => ("export-scope-complete", "Complete table"),
        ExportScope::Complete => ("export-scope-complete", "Complete result"),
    };
    let count = match (blocker, rows.count(scope)) {
        (Some(_), _) if scope == ExportScope::Complete => "Unavailable".to_owned(),
        (_, Some(count)) => rows_label(count),
        (_, None) => "All rows".to_owned(),
    };
    let note = blocker.or((scope == ExportScope::Complete).then_some(if is_table {
        "Reads the table again with its WHERE filter and sort, without a row limit."
    } else {
        "Runs the query again without a row limit and writes rows as they arrive."
    }));
    let pick = move |this: &mut QueryWorkbench, cx: &mut PanelContext<'_>| {
        this.edit_export_panel(|panel| panel.scope = scope, cx);
    };
    card(cx)
        .id(id)
        .when(chosen, |card| {
            card.border_color(cx.theme().primary).bg(cx.theme().primary.alpha(0.12))
        })
        .when(enabled, |card| {
            card.cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| pick(this, cx)))
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    Radio::new((id, 0usize))
                        .label(label)
                        .checked(chosen)
                        .disabled(!enabled)
                        .on_change(cx.listener(move |this, _, _, cx| pick(this, cx))),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(if chosen {
                            cx.theme().blue
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(count),
                ),
        )
        .children(note.map(|note| div().pl_6().child(muted(note, cx))))
        .into_any_element()
}

fn render_options(panel: &ExportPanel, running: bool, cx: &PanelContext<'_>) -> AnyElement {
    let settings = &panel.settings;
    let delimited = settings.format == ExportFormat::Csv;
    let choice = |label: &'static str, select: &ChoiceSelect| {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(label)
            .child(Select::new(select).accessibility_label(label).small().disabled(running))
    };
    let selects = div()
        .flex()
        .gap_2()
        .child(choice("Format", &panel.format_select))
        .when(delimited, |row| row.child(choice("Delimiter", &panel.delimiter_select)));
    let header = (delimited || settings.format == ExportFormat::Excel).then(|| {
        Checkbox::new("export-header")
            .label("Include column header row")
            .checked(settings.header)
            .disabled(running)
            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                let header = *checked;
                this.edit_export_panel(|panel| panel.settings.header = header, cx);
            }))
    });
    let guard = delimited.then(|| {
        Checkbox::new("export-formula-guard")
            .label("Keep spreadsheets from running values as formulas")
            .checked(settings.safety == DelimitedSafety::ExcelSafe)
            .disabled(running)
            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                let safety = if *checked {
                    DelimitedSafety::ExcelSafe
                } else {
                    DelimitedSafety::Raw
                };
                this.edit_export_panel(|panel| panel.settings.safety = safety, cx);
            }))
    });
    let is_sql = matches!(settings.format, ExportFormat::SqlInsert | ExportFormat::SqlCopy);
    let target = is_sql.then(|| {
        let label = if settings.schema.is_empty() {
            "Target table".to_owned()
        } else {
            format!("Target table in {}", settings.schema)
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label)
            .child(Input::new(&panel.table_name).small().disabled(running))
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(section_title("FORMAT & OPTIONS", cx))
        .child(selects)
        .children(delimited.then(|| choice("NULL is written as", &panel.null_select)))
        .children(header)
        .children(guard)
        .children(target)
        .into_any_element()
}

fn render_destination(panel: &ExportPanel, running: bool, cx: &PanelContext<'_>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(section_title("LOCAL DESTINATION", cx))
        .child(
            div()
                .flex()
                .gap_1p5()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&panel.path).small().disabled(running)),
                )
                .child(
                    Button::new("export-browse")
                        .outline()
                        .small()
                        .label("Browse")
                        .disabled(running)
                        .on_click(cx.listener(|this, _, window, cx| this.browse_export_path(window, cx))),
                ),
        )
        .into_any_element()
}

fn render_preview(panel: &ExportPanel, rows: &ExportRows<'_>, cx: &PanelContext<'_>) -> AnyElement {
    let settings = panel.current_settings(cx);
    let title = format!(
        "{} PREVIEW (FIRST {} LINES)",
        settings.format.label().to_uppercase(),
        preview_lines(settings.format)
    );
    let content = match preview_text(rows, panel.scope, &settings) {
        Some(text) => div()
            .id("export-preview")
            .overflow_x_scroll()
            .font_family(cx.theme().mono_font_family.clone())
            .children(
                text.lines()
                    .map(|line| div().whitespace_nowrap().child(line.to_owned())),
            )
            .into_any_element(),
        None => muted(
            format!(
                "One sheet with {} columns. The header stays in view while scrolling.",
                rows.result.columns.len()
            ),
            cx,
        )
        .into_any_element(),
    };
    let title = if settings.format == ExportFormat::Excel {
        "EXCEL WORKBOOK".to_owned()
    } else {
        title
    };
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(section_title(title, cx))
        .child(card(cx).bg(surface_lowest(cx.theme())).child(content))
        .into_any_element()
}

fn render_running(footer: Div, run: &ExportRun, own: bool, cx: &PanelContext<'_>) -> Div {
    let share = run
        .total
        .filter(|total| *total > 0)
        .map(|total| (run.rows as f32 / total as f32 * 100.).min(100.));
    let progress = Progress::new("export-progress");
    let progress = match share {
        Some(share) if run.reads_database => progress.value(share),
        _ => progress.loading(true),
    };
    footer
        .child(run.progress_label())
        .when(!own, |footer| {
            footer.child(muted("Another tab is exporting. One export runs at a time.", cx))
        })
        .child(progress)
        .when(run.reads_database, |footer| {
            footer.child(
                action_row().child(
                    Button::new("export-stop")
                        .outline()
                        .small()
                        .flex_1()
                        .icon(LucideIcon::Square)
                        .label("Stop export")
                        .disabled(run.stopping)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_export();
                            cx.notify();
                        })),
                ),
            )
        })
}

fn render_replace_question(footer: Div, name: &str, cx: &PanelContext<'_>) -> Div {
    footer
        .child(
            div()
                .text_color(cx.theme().warning)
                .child(format!("{name} already exists. Replace it?")),
        )
        .child(
            action_row()
                .child(
                    Button::new("export-replace")
                        .danger()
                        .small()
                        .flex_1()
                        .label("Replace file")
                        .on_click(cx.listener(|this, _, _, cx| this.replace_and_export(cx))),
                )
                .child(
                    Button::new("export-keep")
                        .outline()
                        .small()
                        .label("Keep it")
                        .on_click(cx.listener(|this, _, _, cx| this.edit_export_panel(|_| {}, cx))),
                ),
        )
}

fn close_button(label: &'static str, cx: &PanelContext<'_>) -> Button {
    Button::new("export-cancel")
        .outline()
        .small()
        .label(label)
        .on_click(cx.listener(|this, _, window, cx| this.close_export_panel(window, cx)))
}

fn action_row() -> Div {
    div().flex().gap_2()
}

fn card(cx: &PanelContext<'_>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
}

fn section_title(title: impl Into<gpui_kit::SharedString>, cx: &PanelContext<'_>) -> Div {
    div()
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(title.into())
}

fn muted(text: impl Into<gpui_kit::SharedString>, cx: &PanelContext<'_>) -> Div {
    div().text_color(cx.theme().muted_foreground).child(text.into())
}
