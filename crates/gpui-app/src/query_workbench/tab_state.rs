use std::rc::Rc;

use db_pro_core::domain::{
    sql_syntax::{SqlLintRuleConfig, SqlSyntaxDialect},
    transaction_control::TransactionControl,
};
use db_pro_protocol::{RequestId, UiQueryExecutionOutput};
use gpui_kit::{
    component::{
        input::{
            language_config::LanguageConfig, set_language_config, EditorState, GoToDefinition, InputEvent, InputState,
            RangeDecorationCollection, TabSize,
        },
        resizable::ResizableState,
        searchable_list::SearchableVec,
        select::{SelectEvent, SelectState},
        table::TableState,
        ActiveTheme as _, IndexPath,
    },
    gpui::{KeyBinding, Subscription},
    App, AppContext as _, Context, Entity, Window,
};

use super::{
    completion::SqlCompletionProvider,
    extras::TabPlan,
    highlighter::{apply_sql_lint_decorations, build_sql_lint_decorations, sql_highlighter_factory, SqlLintIssue},
    keyboard::subscribe_editor,
    query_failure::StatementFailure,
    result_state::QueryMessage,
    results_view::ManualWidths,
    snippet_session::SnippetSession,
    statement_sections::{StatementRuns, StatementSection},
    view::QueryResultTable,
    PendingQuery, QueryParameters, QuerySchema, SqlDefinitionProvider, SqlHoverProvider,
};
use crate::app::preferences::AppSettings;

pub(super) struct QueryTab {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) pinned: bool,
    pub(super) editor_collapsed: bool,
    pub(super) editor_resizable: Entity<ResizableState>,
    pub(super) driver: String,
    clean_sql: String,
    pub(super) editor: Entity<EditorState>,
    pub(super) completion: Rc<SqlCompletionProvider>,
    pub(super) file_binding: super::sql_file::SqlFileBinding,
    _keyboard: Subscription,
    pub(super) lint_decorations: RangeDecorationCollection,
    /// Statements of the script; `sections_version` is the text they came from.
    pub(super) sections: Rc<Vec<StatementSection>>,
    pub(super) sections_version: Option<u64>,
    pub(super) runs: StatementRuns,
    /// Sections of the latest run, indexed like its output statements.
    pub(super) executed_sections: Vec<StatementSection>,
    pub(super) failure: Option<StatementFailure>,
    pub(super) plan: Option<TabPlan>,
    /// Result page to open once a larger fetch completes.
    pub(super) pending_result_page: Option<usize>,
    pub(super) text_version: u64,
    pub(super) pending_editor_jump: Option<std::ops::Range<usize>>,
    pub(super) clear_diagnostic_pending: bool,
    pub(super) lint_issues: Vec<SqlLintIssue>,
    pub(super) lint_counts: (usize, usize, usize),
    pub(super) snippet: Option<SnippetSession>,
    pub(super) last_known_sql: String,
    pub(super) suppress_change_hooks: bool,
    pub(super) applied_tab_width: u8,
    pub(super) query_parameters: QueryParameters,
    /// The saved query this tab last opened or saved, whose parameter values it remembers.
    pub(super) saved_query_id: Option<String>,
    pub(super) query_schema: QuerySchema,
    pub(super) running_request: Option<RequestId>,
    pub(super) running_text_version: Option<u64>,
    pub(super) running_query_origin: Option<super::query_origin::QueryOrigin>,
    pub(super) output: Option<Rc<UiQueryExecutionOutput>>,
    pub(super) output_request: Option<RequestId>,
    pub(super) selected_statement: usize,
    pub(super) result_table: Option<Entity<TableState<QueryResultTable>>>,
    pub(super) result_widths: std::collections::HashMap<usize, ManualWidths>,
    pub(super) result_table_key: Option<(RequestId, usize)>,
    pub(super) result_table_sub: Option<Subscription>,
    pub(super) selected_cell: Option<(usize, usize)>,
    pub(super) output_tab: super::OutputTab,
    pub(super) result_filter: Entity<InputState>,
    _result_filter_sub: Subscription,
    pub(super) error: Option<String>,
    pub(super) status: String,
    pub(super) destructive_confirmation: Option<PendingQuery>,
    pub(super) pending_transaction: Option<(RequestId, Vec<(usize, TransactionControl)>)>,
    pub(super) in_transaction: bool,
    pub(super) running_sql: String,
    pub(super) running_started_at: Option<std::time::Instant>,
    pub(super) statement_sql: Vec<String>,
    pub(super) result_names: Vec<Option<String>>,
    pub(super) last_run_was_script: bool,
    pub(super) messages: Vec<QueryMessage>,
    pub(super) pending_manual_query: Option<super::PendingQuery>,
    pub(super) pinned_results: Vec<PinnedResult>,
    pub(super) selected_pinned_result: Option<(RequestId, usize)>,
    pub(super) row_limit_selector: Entity<SelectState<SearchableVec<String>>>,
    _row_limit_subscription: Subscription,
    pub(super) query_row_limit: Option<u64>,
    pub(super) query_result_truncated: bool,
    /// Rows were dropped for the memory budget, so fetching more cannot show them.
    pub(super) result_capped: bool,
    pub(super) fetchable_query: Option<PendingQuery>,
    pub(super) fetch_page_size: Option<u64>,
    pub(super) pending_fetch_all: bool,
    pub(super) tx_ledger: super::recovery::TransactionLedger,
    pub(super) rollback_review_open: bool,
}

impl QueryTab {
    pub(super) fn new(
        id: String,
        title: String,
        sql: &str,
        window: &mut Window,
        cx: &mut Context<super::QueryWorkbench>,
    ) -> Self {
        let tab_width = configured_tab_width(cx);
        let editor_resizable = cx.new(|_| ResizableState::default());
        let (row_limit_selector, row_limit_subscription) = new_row_limit_selector(&id, Some(200), window, cx);
        let dialect = SqlSyntaxDialect::Generic;
        let completion = Rc::new(SqlCompletionProvider::default());
        let editor_completion = completion.clone();
        let hover_provider = Rc::new(SqlHoverProvider::new(completion.clone()));
        let definition_provider = Rc::new(SqlDefinitionProvider::new(completion.clone()));
        let workbench = cx.weak_entity();
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language(dialect_language_name(dialect))
                .tab_size(TabSize {
                    tab_size: tab_width as usize,
                    hard_tabs: false,
                })
                .placeholder("Write SQL. Ctrl/⌘+Space suggests SQL and schema names.")
                .default_value(sql);
            editor.lsp_mut().completion_provider = Some(editor_completion);
            editor.lsp_mut().hover_provider = Some(hover_provider);
            editor.lsp_mut().definition_provider = Some(definition_provider);
            editor.lsp_mut().show_document = Some(Rc::new(move |params, window, cx| {
                let Some(target) = super::sql_editor_features::table_target_from_uri(&params.uri) else {
                    return false;
                };
                workbench
                    .update(cx, |this, cx| {
                        this.apply_workbench_intent(
                            crate::app::keybindings::WorkbenchIntent::OpenTable {
                                schema: Some(target.schema),
                                name: Some(target.name),
                            },
                            window,
                            cx,
                        );
                        cx.notify();
                    })
                    .is_ok()
            }));
            editor.set_highlighter_factory(sql_highlighter_factory(dialect), cx);
            editor
        });
        let lint_decorations = editor.update(cx, |state, cx| {
            state.create_range_decorations_collection(Vec::new(), cx)
        });
        let keyboard = subscribe_editor(&editor, id.clone(), window, cx);
        let result_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter visible rows…"));
        let filter_tab_id = id.clone();
        let result_filter_sub = cx.subscribe(&result_filter, move |workbench, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                workbench.sync_result_filter(&filter_tab_id, cx);
                cx.notify();
            }
        });
        let mut tab = Self {
            id,
            title,
            pinned: false,
            editor_collapsed: false,
            editor_resizable,
            driver: String::new(),
            clean_sql: sql.to_owned(),
            editor,
            completion,
            file_binding: super::sql_file::SqlFileBinding::default(),
            _keyboard: keyboard,
            lint_decorations,
            sections: Rc::default(),
            sections_version: None,
            runs: StatementRuns::default(),
            executed_sections: Vec::new(),
            failure: None,
            plan: None,
            pending_result_page: None,
            text_version: 0,
            pending_editor_jump: None,
            clear_diagnostic_pending: false,
            lint_issues: Vec::new(),
            lint_counts: (0, 0, 0),
            snippet: None,
            last_known_sql: sql.to_owned(),
            suppress_change_hooks: false,
            applied_tab_width: tab_width,
            query_parameters: QueryParameters::default(),
            saved_query_id: None,
            query_schema: QuerySchema::default(),
            running_request: None,
            running_text_version: None,
            running_query_origin: None,
            output: None,
            output_request: None,
            selected_statement: 0,
            result_table: None,
            result_widths: Default::default(),
            result_table_key: None,
            result_table_sub: None,
            selected_cell: None,
            output_tab: super::OutputTab::Results,
            result_filter,
            _result_filter_sub: result_filter_sub,
            error: None,
            status: "Ready".to_owned(),
            destructive_confirmation: None,
            pending_transaction: None,
            in_transaction: false,
            running_sql: String::new(),
            running_started_at: None,
            statement_sql: Vec::new(),
            result_names: Vec::new(),
            last_run_was_script: false,
            messages: Vec::new(),
            pending_manual_query: None,
            pinned_results: Vec::new(),
            selected_pinned_result: None,
            row_limit_selector,
            _row_limit_subscription: row_limit_subscription,
            query_row_limit: Some(200),
            query_result_truncated: false,
            result_capped: false,
            fetchable_query: None,
            fetch_page_size: None,
            pending_fetch_all: false,
            tx_ledger: super::recovery::TransactionLedger::default(),
            rollback_review_open: false,
        };
        tab.refresh_lint(cx);
        tab
    }

    pub(super) fn set_query_row_limit(
        &mut self,
        limit: Option<u64>,
        window: &mut Window,
        cx: &mut Context<super::QueryWorkbench>,
    ) {
        let (selector, subscription) = new_row_limit_selector(&self.id, limit, window, cx);
        self.row_limit_selector = selector;
        self._row_limit_subscription = subscription;
        self.query_row_limit = limit;
    }

    pub(super) fn set_driver(&mut self, driver: &str, cx: &mut App) {
        if self.driver == driver {
            return;
        }
        self.driver = driver.to_owned();
        self.sections_version = None;
        let dialect = SqlSyntaxDialect::from_driver_name(driver);
        self.editor.update(cx, |editor, cx| {
            editor.set_highlighter_factory(sql_highlighter_factory(dialect), cx);
            editor.set_highlighter(dialect_language_name(dialect), cx);
        });
        self.refresh_lint(cx);
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.editor.read(cx).value() != self.clean_sql
    }

    pub(super) fn replace_sql(&mut self, sql: &str, window: &mut Window, cx: &mut Context<super::QueryWorkbench>) {
        self.snippet = None;
        // New content is not the saved query the tab held; opening one links it again afterwards.
        self.saved_query_id = None;
        self.suppress_change_hooks = true;
        self.editor.update(cx, |editor, cx| editor.set_value(sql, window, cx));
        self.suppress_change_hooks = false;
        self.last_known_sql = sql.to_owned();
        self.clean_sql = sql.to_owned();
        self.on_text_changed(cx);
        self.refresh_lint(cx);
    }

    pub(super) fn set_clean_sql(&mut self, sql: String) {
        self.clean_sql = sql;
    }

    pub(super) fn refresh_lint(&mut self, cx: &mut App) {
        let sql = self.editor.read(cx).value().to_string();
        let dialect = SqlSyntaxDialect::from_driver_name(&self.driver);
        let config = SqlLintRuleConfig::default();
        let built = build_sql_lint_decorations(&sql, dialect, &config, cx.theme());
        apply_sql_lint_decorations(&self.lint_decorations, &built, cx);
        self.lint_counts = built.severity_counts();
        self.lint_issues = built.issues;
    }

    pub(super) fn on_text_changed(&mut self, cx: &mut App) {
        self.text_version = self.text_version.wrapping_add(1);
        self.pending_editor_jump = None;
        self.clear_diagnostic_pending = false;
        self.editor.update(cx, |editor, _| {
            if let Some(diagnostics) = editor.diagnostics_mut() {
                diagnostics.clear();
            }
        });
    }

    pub(super) fn sync_editor_settings(&mut self, cx: &mut App) {
        let tab_width = configured_tab_width(cx);
        if self.applied_tab_width != tab_width {
            self.applied_tab_width = tab_width;
            self.editor.update(cx, |editor, cx| {
                editor.set_tab_size(
                    TabSize {
                        tab_size: tab_width as usize,
                        hard_tabs: false,
                    },
                    cx,
                );
            });
        }
    }

    /// Transaction recovery state: what the tab's open transaction has done,
    /// and whether reviewing its rollback is on screen.
    pub(super) fn settle_transaction(
        &mut self,
        request_id: RequestId,
        output: Option<&UiQueryExecutionOutput>,
        succeeded: bool,
    ) {
        let Some((pending_id, controls)) = self.pending_transaction.take() else {
            return;
        };
        if pending_id != request_id {
            self.pending_transaction = Some((pending_id, controls));
            return;
        }
        for (statement_index, control) in controls {
            let statement_succeeded = output.map_or(succeeded, |output| {
                output
                    .statements
                    .iter()
                    .find(|statement| statement.statement_index == statement_index)
                    .is_some_and(|statement| statement.error.is_none())
            });
            if statement_succeeded {
                self.in_transaction = match control {
                    TransactionControl::Begin => true,
                    TransactionControl::Commit | TransactionControl::Rollback => false,
                };
            }
        }
    }
}

fn new_row_limit_selector(
    tab_id: &str,
    limit: Option<u64>,
    window: &mut Window,
    cx: &mut Context<super::QueryWorkbench>,
) -> (Entity<SelectState<SearchableVec<String>>>, Subscription) {
    let options: Vec<String> = super::fetch::ROW_LIMIT_OPTIONS
        .iter()
        .map(|limit| limit.map_or_else(|| "No limit".to_owned(), |value| value.to_string()))
        .collect();
    let selected = super::fetch::row_limit_index(limit);
    let selector =
        cx.new(|cx| SelectState::new(SearchableVec::new(options), Some(IndexPath::new(selected)), window, cx));
    let observed_tab_id = tab_id.to_owned();
    let subscription = cx.subscribe(
        &selector,
        move |workbench, state, _: &SelectEvent<SearchableVec<String>>, cx| {
            let selected = state.read(cx).selected_index(cx).map(|path| path.row).unwrap_or(1);
            let limit = super::fetch::ROW_LIMIT_OPTIONS.get(selected).copied().flatten();
            if let Some(tab) = workbench.tabs.iter_mut().find(|tab| tab.id == observed_tab_id) {
                tab.query_row_limit = limit;
            }
            cx.notify();
        },
    );
    (selector, subscription)
}

pub(super) struct PinnedResult {
    pub(super) request_id: RequestId,
    pub(super) statement_index: usize,
    pub(super) label: String,
    pub(super) sql: String,
    pub(super) output: Rc<UiQueryExecutionOutput>,
}

pub(super) fn configured_editor_font_size(cx: &App) -> f32 {
    let base = cx
        .try_global::<AppSettings>()
        .map_or(14.0, |settings| settings.0.editor_font_size)
        .clamp(10.0, 28.0);
    let zoom = crate::app::preferences::current_ui_zoom(cx);
    (base * zoom).clamp(10.0, 36.0)
}

fn configured_tab_width(cx: &App) -> u8 {
    cx.try_global::<AppSettings>()
        .map_or(2, |settings| settings.0.tab_width)
        .clamp(1, 8)
}

/// Registers bracket matching and auto-closing pairs (skipped inside strings and
/// comments) for every SQL editor language. Language configs are app-global.
pub(crate) fn register_sql_editor_languages(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("f3", GoToDefinition, Some("Input"))]);
    for dialect in [
        SqlSyntaxDialect::Generic,
        SqlSyntaxDialect::Postgres,
        SqlSyntaxDialect::SQLite,
    ] {
        set_language_config(dialect_language_name(dialect), LanguageConfig::default(), cx);
    }
}

pub(super) fn dialect_language_name(dialect: SqlSyntaxDialect) -> &'static str {
    match dialect {
        SqlSyntaxDialect::Postgres => "postgres",
        SqlSyntaxDialect::SQLite => "sqlite",
        SqlSyntaxDialect::Generic => "sql",
    }
}
