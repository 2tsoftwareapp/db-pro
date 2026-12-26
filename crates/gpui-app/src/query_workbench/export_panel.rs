//! State of the Export panel: what is exported, how, and where to.
//!
//! The panel belongs to one query tab or one open table and shows beside it. Nothing is written
//! before the user presses Export; see `export_run` for that part.

use std::path::PathBuf;

use db_pro_core::application::result_writer::{ExportDelimiter, ExportSettings};
use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::{UiCell, UiExportSource};
use gpui_kit::component::{
    input::{InputEvent, InputState},
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    IndexPath,
};
use gpui_kit::{App, AppContext as _, Context, Entity, FocusHandle, Subscription, Window};

use super::export::{ui_columns_to_export_columns, ui_rows_to_export_rows, ExportFormat, ExportNullMode};
use super::export_path::{default_folder, file_stem, home_folder, typed_path, unused_path, with_format_extension};
use super::export_rows::{in_screen_order, ExportRows, ExportScope};
use super::table_data_preview::TableDataPreview;
use super::table_tabs::TableTabKey;
use super::{driver_type, QueryWorkbench};
use crate::app::notifications::FeedbackLevel;

pub(super) type ChoiceSelect = Entity<SelectState<SearchableVec<String>>>;

const NULL_MODES: [(ExportNullMode, &str); 2] = [
    (ExportNullMode::PostgresSentinel, r"\N"),
    (ExportNullMode::EmptyString, "Empty field"),
];
const OPEN_TRANSACTION: &str = "Commit or roll back first. The export reads on its own connection.";
/// Long values make a preview slow to draw and hard to read.
const MAX_PREVIEW_CHARS: usize = 160;

/// The tab a panel or a running export belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ExportOrigin {
    Query(String),
    Table(TableTabKey),
}

pub(super) struct ExportPanel {
    pub(super) origin: ExportOrigin,
    pub(super) scope: ExportScope,
    pub(super) settings: ExportSettings,
    pub(super) formats: Vec<ExportFormat>,
    pub(super) format_select: ChoiceSelect,
    pub(super) delimiter_select: ChoiceSelect,
    pub(super) null_select: ChoiceSelect,
    pub(super) path: Entity<InputState>,
    /// Target of the SQL formats.
    pub(super) table_name: Entity<InputState>,
    /// The existing file that the user agreed to replace.
    pub(super) replace: Option<PathBuf>,
    /// The existing file that the user is being asked about.
    pub(super) asks_to_replace: Option<PathBuf>,
    pub(super) error: Option<String>,
    pub(super) written: Option<WrittenExport>,
    /// The last export was stopped by the user.
    pub(super) stopped: bool,
    pub(super) focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// A finished export, shown until the next change.
pub(super) struct WrittenExport {
    pub(super) path: PathBuf,
    pub(super) summary: String,
}

/// What the entry point already knows about the wanted export.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ExportRequest {
    pub(super) format: Option<ExportFormat>,
    pub(super) scope: Option<ExportScope>,
}

impl ExportPanel {
    /// The settings as they stand, with the text of the target table box.
    pub(super) fn current_settings(&self, cx: &App) -> ExportSettings {
        ExportSettings {
            table: self.table_name.read(cx).value().trim().to_owned(),
            ..self.settings.clone()
        }
    }

    /// Any change makes earlier answers and results out of date.
    pub(super) fn changed(&mut self) {
        self.error = None;
        self.asks_to_replace = None;
        self.written = None;
        self.stopped = false;
    }
}

/// `TSV` is CSV with tabs, so the panel offers it as a delimiter.
fn split_tsv(format: ExportFormat) -> (ExportFormat, ExportDelimiter) {
    match format {
        ExportFormat::Tsv => (ExportFormat::Csv, ExportDelimiter::Tab),
        format => (format, ExportDelimiter::default()),
    }
}

fn panel_formats(driver: DriverType) -> Vec<ExportFormat> {
    ExportFormat::offered(driver == DriverType::Postgres)
        .filter(|format| *format != ExportFormat::Tsv)
        .collect()
}

/// Lines of the preview; a JSON object or an INSERT needs more of them to show one row.
pub(super) fn preview_lines(format: ExportFormat) -> usize {
    match format {
        ExportFormat::Json => 8,
        ExportFormat::Markdown | ExportFormat::SqlInsert => 4,
        _ => 3,
    }
}

/// The first lines of the file, or `None` for a format without readable text.
pub(super) fn preview_text(rows: &ExportRows<'_>, scope: ExportScope, settings: &ExportSettings) -> Option<String> {
    if matches!(settings.format, ExportFormat::Excel | ExportFormat::Parquet) {
        return None;
    }
    let lines = preview_lines(settings.format);
    let sample: Vec<Vec<UiCell>> = rows
        .cells(scope)
        .take(lines)
        .map(|row| row.iter().map(shortened).collect())
        .collect();
    let columns = ui_columns_to_export_columns(&rows.result.columns);
    let bytes = db_pro_core::application::result_export::write_rows(
        &columns,
        &ui_rows_to_export_rows(&sample),
        settings.clone(),
    );
    let text = String::from_utf8(bytes.ok()?).ok()?;
    let shown: Vec<String> = text
        .lines()
        .take(lines)
        .map(|line| cut(line, MAX_PREVIEW_CHARS))
        .collect();
    Some(shown.join("\n"))
}

fn shortened(cell: &UiCell) -> UiCell {
    match cell {
        UiCell::Text(value) => UiCell::Text(cut(value, MAX_PREVIEW_CHARS)),
        UiCell::Bytes(value) => UiCell::Bytes(cut(value, MAX_PREVIEW_CHARS)),
        // Cutting these would make them invalid; the line itself is cut instead.
        other => other.clone(),
    }
}

fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

impl QueryWorkbench {
    /// The tab on screen that an export would read, whether or not it has rows.
    fn visible_export_origin(&self) -> Option<ExportOrigin> {
        if self.schema_diagram_focus.is_some() || self.show_schema_overview {
            return None;
        }
        Some(match self.active_table_key() {
            Some(key) => ExportOrigin::Table(key),
            None => ExportOrigin::Query(self.active_tab().id.clone()),
        })
    }

    pub(super) fn visible_export_panel(&self) -> Option<&ExportPanel> {
        self.export_panel
            .as_ref()
            .filter(|panel| self.visible_export_origin().as_ref() == Some(&panel.origin))
    }

    pub(super) fn export_panel_visible(&self) -> bool {
        self.visible_export_panel().is_some()
    }

    /// Rows of the open result or table.
    pub(super) fn export_rows<'a>(&'a self, cx: &'a App) -> Option<ExportRows<'a>> {
        match &self.table_preview {
            Some(preview) => table_export_rows(preview, self.holds_transaction(), cx),
            None => {
                let tab = self.active_tab();
                let table = tab.result_table.as_ref()?;
                let known = tab.selected_pinned_result.is_none() && !tab.query_result_truncated;
                let delegate = table.read(cx).delegate();
                let total = known.then(|| delegate.total_rows_count()).flatten();
                delegate.export_rows(total.map(|rows| rows as u64), self.complete_query())
            }
        }
    }

    /// The query to read again for a complete export.
    fn complete_query(&self) -> Result<UiExportSource, &'static str> {
        let tab = self.active_tab();
        if tab.selected_pinned_result.is_some() {
            return Err("A pinned result keeps only its loaded rows. Run its query again first.");
        }
        if tab.running_request.is_some() {
            return Err("Wait for the running query to finish.");
        }
        if tab.in_transaction {
            return Err(OPEN_TRANSACTION);
        }
        let query = tab
            .fetchable_query
            .as_ref()
            .ok_or("Only a query run on its own that just reads can be run again.")?;
        Ok(UiExportSource::Query {
            sql: query.sql.clone(),
            params: query.params.clone(),
            schema: query.schema.clone(),
        })
    }

    pub(super) fn open_export_panel(&mut self, request: ExportRequest, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(origin), Some(driver)) = (self.visible_export_origin(), driver_type(&self.connection.driver)) else {
            return;
        };
        let origin_is_table = matches!(origin, ExportOrigin::Table(_));
        if origin_is_table && blocked_by_row_panel(self.table_preview.as_ref()) {
            self.push_toast(
                FeedbackLevel::Info,
                "Finish editing first",
                "Save or cancel the row panel before exporting.",
            );
            return;
        }
        let Some(scope) = self.export_rows(cx).map(|rows| initial_scope(&origin, &rows)) else {
            self.push_toast(
                FeedbackLevel::Info,
                "Nothing to export",
                "Run a query that returns rows first.",
            );
            return;
        };
        let scope = request.scope.unwrap_or(scope);
        if let Some(panel) = self.export_panel.as_mut().filter(|panel| panel.origin == origin) {
            panel.scope = scope;
            panel.changed();
            if let Some(format) = request.format {
                self.show_export_format(format, window, cx);
            }
        } else {
            let (format, delimiter) = split_tsv(request.format.unwrap_or_default());
            let (stem, schema, table) = self.export_names(&origin, cx);
            let settings = ExportSettings {
                delimiter,
                schema,
                ..ExportSettings::new(format, table, driver)
            };
            self.export_panel = Some(new_panel(origin, scope, settings, &stem, window, cx));
        }
        if let Some(panel) = &self.export_panel {
            panel.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// File name, schema and table that fit the exported rows.
    fn export_names(&self, origin: &ExportOrigin, cx: &App) -> (String, String, String) {
        match origin {
            ExportOrigin::Table((schema, table)) => (file_stem(table), schema.clone(), table.clone()),
            ExportOrigin::Query(_) => {
                let tab = self.active_tab();
                let table = tab.query_schema.selected_table(cx);
                let (schema, table) = table.map_or_else(
                    || (String::new(), "result".to_owned()),
                    |table| (table.schema.clone(), table.name.clone()),
                );
                (file_stem(&tab.title), schema, table)
            }
        }
    }

    pub(super) fn close_export_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_panel = None;
        self.focus_active_results(window, cx);
        cx.notify();
    }

    /// Changes the visible panel, unless its export is being written.
    pub(super) fn edit_export_panel(&mut self, edit: impl FnOnce(&mut ExportPanel), cx: &mut Context<Self>) {
        if self.panel_export_running() {
            return;
        }
        if let Some(panel) = &mut self.export_panel {
            panel.changed();
            edit(panel);
        }
        cx.notify();
    }

    /// Selects a format that was asked for outside the panel's own list.
    fn show_export_format(&mut self, format: ExportFormat, window: &mut Window, cx: &mut Context<Self>) {
        let (format, delimiter) = split_tsv(format);
        let Some(panel) = &mut self.export_panel else {
            return;
        };
        panel.settings.format = format;
        panel.settings.delimiter = delimiter;
        let format_row = panel.formats.iter().position(|offered| *offered == format);
        let delimiter_row = ExportDelimiter::ALL.iter().position(|offered| *offered == delimiter);
        for (select, row) in [
            (&panel.format_select, format_row),
            (&panel.delimiter_select, delimiter_row),
        ] {
            select.update(cx, |select, cx| {
                select.set_selected_index(row.map(IndexPath::new), window, cx)
            });
        }
        self.follow_export_format(window, cx);
    }

    fn follow_export_format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &self.export_panel else {
            return;
        };
        let renamed = with_format_extension(&panel.path.read(cx).value(), panel.settings.extension());
        if let Some(path) = renamed {
            panel.path.update(cx, |input, cx| input.set_value(path, window, cx));
        }
    }

    pub(super) fn browse_export_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.visible_export_panel() else {
            return;
        };
        let settings = &panel.settings;
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title("Export to")
            .add_filter(settings.format.label(), &[settings.extension()]);
        if let Ok(path) = typed_path(&panel.path.read(cx).value(), home_folder().as_deref()) {
            if let Some(name) = path.file_name() {
                dialog = dialog.set_file_name(name.to_string_lossy());
            }
            if let Some(folder) = path.parent().filter(|folder| folder.is_dir()) {
                dialog = dialog.set_directory(folder);
            }
        }
        let origin = panel.origin.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = dialog.save_file().await else {
                return;
            };
            let path = file.path().to_path_buf();
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(panel) = this.export_panel.as_mut().filter(|panel| panel.origin == origin) else {
                    return;
                };
                let text = path.display().to_string();
                panel.path.update(cx, |input, cx| input.set_value(text, window, cx));
                panel.changed();
                // The system dialog has already asked about an existing file.
                panel.replace = Some(path);
                cx.notify();
            });
        })
        .detach();
    }
}

/// The row panel (add, bulk edit or AI Fill) and the export panel would otherwise stack beside
/// the same grid.
fn blocked_by_row_panel(preview: Option<&TableDataPreview>) -> bool {
    preview.is_some_and(|preview| preview.edit.panel().is_some())
}

/// A complete export reads on its own connection, which does not see uncommitted changes.
fn outside_transaction(source: UiExportSource, in_transaction: bool) -> Result<UiExportSource, &'static str> {
    if in_transaction {
        return Err(OPEN_TRANSACTION);
    }
    Ok(source)
}

fn table_export_rows<'a>(preview: &'a TableDataPreview, in_transaction: bool, cx: &'a App) -> Option<ExportRows<'a>> {
    let result = preview.result.as_ref()?;
    // Rows that just arrived have no grid yet, and so no search over them either.
    let grid = preview.table_state.as_ref();
    let matching = grid.and_then(|grid| grid.read(cx).delegate().matching_rows());
    let source = UiExportSource::Table {
        schema: preview.schema.clone(),
        table: preview.table.clone(),
        condition: preview.filter.condition().cloned(),
        sorts: preview.filter.load_order(),
    };
    Some(ExportRows {
        result,
        order: None,
        matching,
        selected: in_screen_order(&preview.selection.picked_rows(), matching, result.rows.len()),
        explicit: !preview.selection.checked().is_empty(),
        total: Some(preview.total_rows),
        complete: outside_transaction(source, in_transaction),
    })
}

/// A table is exported whole unless rows were picked; a query as it is on screen.
fn initial_scope(origin: &ExportOrigin, rows: &ExportRows<'_>) -> ExportScope {
    let is_table = matches!(origin, ExportOrigin::Table(_));
    // Even a single ticked checkbox is a deliberate choice, unlike a lone focused cell.
    if rows.explicit && !rows.selected.is_empty() {
        return ExportScope::Selected;
    }
    // One focused cell in a table is where the cursor is, not a choice of rows.
    let picked = if is_table { 2 } else { 1 };
    if rows.selected.len() >= picked {
        ExportScope::Selected
    } else if rows.matching.is_some() {
        ExportScope::Matching
    } else if is_table && rows.total.is_some_and(|total| total > rows.result.rows.len() as u64) {
        ExportScope::Complete
    } else {
        ExportScope::Loaded
    }
}

fn new_panel(
    origin: ExportOrigin,
    scope: ExportScope,
    settings: ExportSettings,
    stem: &str,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) -> ExportPanel {
    let formats = panel_formats(settings.driver);
    let format_row = formats.iter().position(|format| *format == settings.format);
    let format_select = choice_select(formats.iter().map(|format| format.label()), format_row, window, cx);
    let delimiter_row = ExportDelimiter::ALL
        .iter()
        .position(|delimiter| *delimiter == settings.delimiter);
    let delimiter_labels = ExportDelimiter::ALL.iter().map(|delimiter| delimiter.label());
    let delimiter_select = choice_select(delimiter_labels, delimiter_row, window, cx);
    let null_select = choice_select(NULL_MODES.iter().map(|(_, label)| *label), Some(0), window, cx);
    let destination = default_folder()
        .map(|folder| unused_path(&folder, stem, settings.extension()).display().to_string())
        .unwrap_or_default();
    let path = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("Full path of the new file")
            .default_value(destination)
    });
    let table_name = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("Table name")
            .default_value(settings.table.clone())
    });
    let subscriptions = vec![
        watch_choice(&format_select, window, cx, |panel, row| {
            if let Some(format) = panel.formats.get(row) {
                panel.settings.format = *format;
            }
        }),
        watch_choice(&delimiter_select, window, cx, |panel, row| {
            if let Some(delimiter) = ExportDelimiter::ALL.get(row) {
                panel.settings.delimiter = *delimiter;
            }
        }),
        watch_choice(&null_select, window, cx, |panel, row| {
            if let Some((mode, _)) = NULL_MODES.get(row) {
                panel.settings.null_mode = *mode;
            }
        }),
        watch_text(&path, window, cx),
        watch_text(&table_name, window, cx),
    ];
    ExportPanel {
        origin,
        scope,
        settings,
        formats,
        format_select,
        delimiter_select,
        null_select,
        path,
        table_name,
        replace: None,
        asks_to_replace: None,
        error: None,
        written: None,
        stopped: false,
        focus: cx.focus_handle(),
        _subscriptions: subscriptions,
    }
}

fn choice_select(
    labels: impl Iterator<Item = &'static str>,
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) -> ChoiceSelect {
    let labels: Vec<String> = labels.map(str::to_owned).collect();
    cx.new(|cx| SelectState::new(SearchableVec::new(labels), selected.map(IndexPath::new), window, cx))
}

fn watch_choice(
    select: &ChoiceSelect,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
    apply: fn(&mut ExportPanel, usize),
) -> Subscription {
    cx.subscribe_in(
        select,
        window,
        move |this, select, _: &SelectEvent<SearchableVec<String>>, window, cx| {
            let Some(row) = select.read(cx).selected_index(cx).map(|path| path.row) else {
                return;
            };
            this.edit_export_panel(|panel| apply(panel, row), cx);
            this.follow_export_format(window, cx);
        },
    )
}

fn watch_text(input: &Entity<InputState>, window: &mut Window, cx: &mut Context<QueryWorkbench>) -> Subscription {
    cx.subscribe_in(input, window, |this, _, event: &InputEvent, _, cx| match event {
        InputEvent::Change => this.edit_export_panel(|_| {}, cx),
        InputEvent::PressEnter { .. } => this.start_export(cx),
        _ => {}
    })
}

#[cfg(test)]
#[path = "tests/export_panel_tests.rs"]
mod tests;
