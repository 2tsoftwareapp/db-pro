//! Toolbar above the editor: run, explain, format, schema and row limit, plus the
//! state of the latest run.

use db_pro_core::domain::sql_syntax::SqlLintSeverity;
use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        button::{Button, ButtonVariants},
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        popover::Popover,
        progress::Progress,
        scroll::ScrollableElement as _,
        select::Select,
        separator::Separator,
        spinner::Spinner,
        tag::Tag,
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    },
    div,
    gpui::prelude::FluentBuilder as _,
    px, Anchor, AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    WeakEntity, Window,
};

use super::{
    explain_view::plan_totals,
    highlighter::SqlLintIssue,
    keyboard::{run_all_hint, run_current_hint, run_shortcut},
    statement_sections::format_elapsed,
    OutputTab, QueryWorkbench,
};
use crate::app::tokens;

/// Below this pane width, secondary actions show their icon only.
const COMPACT_TOOLBAR_WIDTH: f32 = 1040.0;
/// Below this pane width, the run buttons drop their shortcut hints.
const NARROW_TOOLBAR_WIDTH: f32 = 860.0;

const SQL_SNIPPETS: [(&str, &str); 5] = [
    ("SELECT table", "SELECT ${1:*}\nFROM ${2:table_name}\nLIMIT ${3:100};"),
    (
        "WITH CTE",
        "WITH ${1:cte_name} AS (\n  SELECT ${2:*}\n  FROM ${3:table_name}\n)\nSELECT * FROM ${1:cte_name};",
    ),
    (
        "INSERT row",
        "INSERT INTO ${1:table_name} (${2:column_a}, ${3:column_b})\nVALUES (${4:$1}, ${5:$2});",
    ),
    (
        "UPDATE by PK",
        "UPDATE ${1:table_name}\nSET ${2:column_name} = ${3:value}\nWHERE ${4:id} = ${5:1};",
    ),
    (
        "DELETE with WHERE",
        "DELETE FROM ${1:table_name}\nWHERE ${2:id} = ${3:1};",
    ),
];

struct RunStatus {
    text: String,
    color: Hsla,
    running: bool,
}

impl QueryWorkbench {
    pub(super) fn render_header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = self.main_pane_width(window, cx);
        let compact = width < COMPACT_TOOLBAR_WIDTH;
        let hints = width >= NARROW_TOOLBAR_WIDTH;
        let running = self.active_tab().running_request.is_some();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .px_4()
            .py_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .map(|row| {
                        if running {
                            row.child(self.render_stop_action(cx))
                        } else {
                            row.child(self.render_run_all_action(hints, cx))
                                .child(self.render_run_current_action(hints, cx))
                        }
                    })
                    .child(Separator::vertical().h_4())
                    .child(self.render_explain_action(compact, cx))
                    .child(self.render_format_action(compact, cx))
                    .child(Separator::vertical().h_4())
                    .children(self.render_toolbar_schema_pill(cx))
                    .child(self.render_row_limit_selector())
                    .child(self.render_transaction_actions(cx))
                    .child(self.render_overflow_toolbar(cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap_1p5()
                    .children(self.render_environment_tag())
                    .child(self.render_lint_badge(cx))
                    .children(self.render_run_status(cx))
                    .child(self.render_editor_collapse_action(cx)),
            )
    }

    /// Bar under the toolbar while a script with several statements runs. One
    /// statement has no known length, so it gets no bar.
    pub(super) fn render_script_progress(&self) -> Option<AnyElement> {
        let (index, total) = self.active_tab().script_progress()?;
        if total < 2 {
            return None;
        }
        Some(
            Progress::new("query-script-progress")
                .xsmall()
                .value(index as f32 / total as f32 * 100.)
                .accessibility_label(format!("Statement {} of {total}", index + 1))
                .into_any_element(),
        )
    }

    fn main_pane_width(&self, window: &Window, cx: &gpui_kit::App) -> f32 {
        let sidebar = if self.sidebar_collapsed { 0. } else { self.sidebar_width };
        let panel = if self.export_panel_visible() {
            f32::from(tokens::export_panel_width())
        } else {
            0.
        };
        f32::from(window.viewport_size().width - tokens::shell_rail_width(cx)) - sidebar - panel
    }

    fn render_run_all_action(&self, hint: bool, cx: &mut Context<Self>) -> Button {
        let blocked = self.recovery_run_blocker().is_some();
        Button::new("run-all-statements")
            .primary()
            .small()
            .icon(LucideIcon::Play)
            .label("Run All")
            .disabled(blocked)
            .when(blocked, |button| {
                button.tooltip("Run disabled until the failed transaction is rolled back.")
            })
            .when(hint, |button| {
                button.child(
                    div()
                        .opacity(0.7)
                        .text_size(tokens::text_badge())
                        .child(run_all_hint(cx)),
                )
            })
            .tooltip(format!("Run every statement ({})", run_all_hint(cx)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus_editor(window, cx);
                this.run_script(cx);
                cx.notify();
            }))
    }

    fn render_run_current_action(&self, hint: bool, cx: &mut Context<Self>) -> Button {
        let blocked = self.recovery_run_blocker().is_some();
        Button::new("run-query")
            .outline()
            .small()
            .icon(Icon::new(LucideIcon::CirclePlay).text_color(cx.theme().blue))
            .label("Run Current")
            .disabled(blocked)
            .when(hint, |button| {
                button.child(
                    div()
                        .opacity(0.7)
                        .text_size(tokens::text_badge())
                        .child(run_current_hint(cx)),
                )
            })
            .tooltip(format!(
                "Run the selection or the statement at the cursor ({})",
                run_shortcut(cx)
            ))
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus_editor(window, cx);
                this.run(cx);
                cx.notify();
            }))
    }

    fn render_stop_action(&self, cx: &mut Context<Self>) -> Button {
        Button::new("cancel-query")
            .danger()
            .outline()
            .small()
            .icon(LucideIcon::CircleStop)
            .label("Stop Query")
            .child(div().opacity(0.7).text_size(tokens::text_badge()).child("Esc"))
            .tooltip("Cancel the running query (Esc)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.cancel();
                cx.notify();
            }))
    }

    fn render_row_limit_selector(&self) -> AnyElement {
        div()
            .w(tokens::query_limit_width())
            .flex_shrink_0()
            .child(
                Select::new(&self.active_tab().row_limit_selector)
                    .title_prefix("Limit: ")
                    .accessibility_label("Row limit")
                    .small(),
            )
            .into_any_element()
    }

    fn run_status(&self, cx: &Context<Self>) -> Option<RunStatus> {
        let tab = self.active_tab();
        let theme = cx.theme();
        if tab.running_request.is_some() {
            let elapsed = tab
                .running_started_at
                .map_or_else(Default::default, |start| start.elapsed());
            return Some(RunStatus {
                text: format!("Running · {}", format_elapsed(elapsed)),
                color: theme.blue,
                running: true,
            });
        }
        if tab.output_tab == OutputTab::Plan {
            let plan = tab.plan.as_ref()?;
            let text = plan
                .parsed
                .as_ref()
                .map(|parsed| plan_totals(parsed))
                .unwrap_or_default();
            // The full totals stay on the plan tab; the pill keeps the first two.
            let text = text.split(" · ").take(2).collect::<Vec<_>>().join(" · ");
            return (!text.is_empty()).then(|| RunStatus {
                text,
                color: theme.magenta,
                running: false,
            });
        }
        if let Some(failure) = &tab.failure {
            return Some(RunStatus {
                text: format!("Failed · {}", format_elapsed(failure.elapsed)),
                color: theme.danger,
                running: false,
            });
        }
        let output = tab.output.as_ref()?;
        let rows: u64 = output
            .statements
            .iter()
            .filter_map(|statement| statement.result_set.as_ref())
            .map(|result| result.row_count)
            .sum();
        let elapsed = format_elapsed(std::time::Duration::from_millis(output.total_duration_ms));
        Some(RunStatus {
            text: format!("{elapsed} · {rows} rows"),
            color: theme.success,
            running: false,
        })
    }

    fn render_run_status(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let status = self.run_status(cx)?;
        Some(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .px_2()
                .py_0p5()
                .rounded(tokens::radius_xs())
                .bg(status.color.opacity(0.14))
                .text_color(status.color)
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .child(if status.running {
                    Spinner::new().xsmall().color(status.color).into_any_element()
                } else {
                    div().size_1p5().rounded_full().bg(status.color).into_any_element()
                })
                .child(status.text)
                .into_any_element(),
        )
    }

    /// Commit mode shows only when it is not the default, or a transaction is open.
    fn render_transaction_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let in_transaction = self.active_tab().in_transaction;
        let busy = self.active_tab().running_request.is_some();
        div()
            .flex()
            .items_center()
            .gap_1()
            .when(!self.auto_commit, |row| {
                row.child(
                    Button::new("query-auto-commit")
                        .ghost()
                        .small()
                        .label("Tx: Manual")
                        .tooltip("Data changes run in a transaction you commit or roll back. Click for auto-commit.")
                        .disabled(in_transaction || busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.auto_commit = true;
                            cx.notify();
                        })),
                )
            })
            .when(in_transaction, |row| {
                row.children(self.render_commit_rollback(busy, cx))
            })
    }

    /// Commit, plus either Rollback or, once the transaction has failed, Review rollback.
    fn render_commit_rollback(&self, busy: bool, cx: &mut Context<Self>) -> [Button; 2] {
        let failed = self.active_tab().tx_ledger.has_failed();
        let commit = Button::new("query-commit")
            .primary()
            .small()
            .label("Commit")
            .disabled(busy || failed)
            .tooltip(if failed {
                "Commit disabled until the failed transaction is rolled back."
            } else {
                "Commit the open transaction"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.run_transaction_control("COMMIT");
                cx.notify();
            }));
        let second = if failed {
            Button::new("query-review-rollback")
                .danger()
                .outline()
                .small()
                .icon(LucideIcon::Undo2)
                .label("Review rollback")
                .disabled(busy)
                .tooltip("Transaction failed · see what ROLLBACK discards")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_rollback_review();
                    cx.notify();
                }))
        } else {
            Button::new("query-rollback")
                .secondary()
                .small()
                .label("Rollback")
                .disabled(busy)
                .tooltip("Roll back the open transaction")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run_transaction_control("ROLLBACK");
                    cx.notify();
                }))
        };
        [commit, second]
    }

    /// Menu entry that switches the commit mode, with the reason when it cannot.
    fn commit_mode_menu_item(&self, cx: &Context<Self>) -> PopupMenuItem {
        let supported = super::driver_type(&self.connection.driver).is_some_and(super::supports_manual_transactions);
        let label = if !supported {
            "Manual transactions: not available for this engine"
        } else if self.auto_commit {
            "Use manual transactions"
        } else {
            "Use auto-commit"
        };
        let busy = self.active_tab().in_transaction || self.active_tab().running_request.is_some();
        let view = cx.weak_entity();
        PopupMenuItem::new(label)
            .icon(LucideIcon::GitCommitHorizontal)
            .disabled(!supported || busy)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.auto_commit = !this.auto_commit;
                    cx.notify();
                });
            })
    }

    fn render_overflow_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        Button::new("query-overflow-button")
            .ghost()
            .small()
            .icon(LucideIcon::Ellipsis)
            .tooltip("More query actions")
            .dropdown_menu(move |menu: PopupMenu, window, cx| {
                let [suggest_sql, file_actions @ ..] = overflow_actions();
                let menu = menu.item(suggest_sql.menu_item(&view));
                let snippets_view = view.clone();
                let menu = menu.submenu_with_icon(
                    Some(Icon::new(LucideIcon::Code)),
                    "Snippets",
                    window,
                    cx,
                    move |submenu, _, _| append_snippet_items(submenu, &snippets_view),
                );
                let commit_mode = view.update(cx, |this, cx| this.commit_mode_menu_item(cx));
                let menu = commit_mode.into_iter().fold(menu, |menu, item| menu.item(item));
                file_actions
                    .into_iter()
                    .fold(menu.separator(), |menu, action| menu.item(action.menu_item(&view)))
            })
            .into_any_element()
    }

    fn toggle_save_query_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_as_open = !self.save_as_open;
        if self.save_as_open {
            self.saved_query_name.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    /// Shared environments stay visible next to the run state.
    fn render_environment_tag(&self) -> Option<Tag> {
        match self.connection.environment.as_label().to_ascii_lowercase().as_str() {
            "production" => Some(Tag::danger().outline().xsmall().child("PROD")),
            "staging" => Some(Tag::warning().outline().xsmall().child("STG")),
            _ => None,
        }
    }

    fn render_toolbar_schema_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let query_schema = &self.active_tab().query_schema;
        let label = query_schema.active_schema_label(cx);
        if label.trim().is_empty() {
            return None;
        }
        let schemas = query_schema.available_schemas().to_vec();
        let current = query_schema.selected(cx);
        let has_selector = query_schema.selector.is_some() && !schemas.is_empty();
        let label = div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(div().text_color(cx.theme().muted_foreground).child("Schema:"))
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().foreground)
                    .child(label),
            );
        if !has_selector {
            return Some(
                Button::new("query-toolbar-schema-label")
                    .outline()
                    .small()
                    .disabled(true)
                    .tooltip("The schema list is not loaded")
                    .child(label)
                    .into_any_element(),
            );
        }
        let wb = cx.weak_entity();
        Some(
            Button::new("query-toolbar-schema-pill")
                .outline()
                .small()
                .dropdown_caret(true)
                .tooltip("Switch active schema (synced with Database Explorer)")
                .child(label)
                .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                    for schema in &schemas {
                        let target = schema.clone();
                        let wb_sel = wb.clone();
                        let mut item = PopupMenuItem::new(schema.clone());
                        if current.as_deref() == Some(schema.as_str()) {
                            item = item.icon(LucideIcon::Check);
                        }
                        menu = menu.item(item.on_click(move |_, window, cx| {
                            let _ = wb_sel.update(cx, |this, cx| {
                                this.active_tab().query_schema.set_selected_schema(&target, window, cx);
                                this.sidebar.expanded_schemas = None;
                                cx.notify();
                            });
                        }));
                    }
                    menu
                })
                .into_any_element(),
        )
    }

    fn render_editor_collapse_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.active_tab().editor_collapsed;
        Button::new("toggle-query-editor")
            .ghost()
            .small()
            .icon(if collapsed {
                LucideIcon::ChevronDown
            } else {
                LucideIcon::ChevronUp
            })
            .tooltip(if collapsed { "Expand editor" } else { "Collapse editor" })
            .on_click(cx.listener(|this, _, _, cx| {
                let collapsed = this.active_tab().editor_collapsed;
                this.active_tab_mut().editor_collapsed = !collapsed;
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_lint_badge(&self, cx: &mut Context<Self>) -> AnyElement {
        let (errors, warnings, infos) = self.active_tab().lint_counts;
        let total = errors + warnings + infos;
        if total == 0 {
            return div().into_any_element();
        }
        let issues = self.active_tab().lint_issues.clone();
        let (icon, color) = if errors > 0 {
            (LucideIcon::CircleX, cx.theme().danger)
        } else if warnings > 0 {
            (LucideIcon::TriangleAlert, cx.theme().warning)
        } else {
            (LucideIcon::Info, cx.theme().info)
        };
        let label = if errors > 0 && warnings > 0 {
            format!("{errors}E · {warnings}W")
        } else if errors > 0 {
            format!("{errors} lint")
        } else if warnings > 0 {
            format!("{warnings} warn")
        } else {
            format!("{infos} hint")
        };

        Popover::new("sql-lint-popover")
            .anchor(Anchor::TopRight)
            .open(self.lint_popover_open)
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.lint_popover_open = *open;
                cx.notify();
            }))
            .trigger(
                Button::new("sql-lint-badge")
                    .ghost()
                    .icon(icon)
                    .label(label)
                    .text_color(color),
            )
            .content(move |_, _, cx| render_lint_popover(&issues, cx))
            .into_any_element()
    }
}

struct OverflowAction {
    label: &'static str,
    icon: LucideIcon,
    run: fn(&mut QueryWorkbench, &mut Window, &mut Context<QueryWorkbench>),
}

impl OverflowAction {
    fn menu_item(self, view: &WeakEntity<QueryWorkbench>) -> PopupMenuItem {
        let view = view.clone();
        PopupMenuItem::new(self.label)
            .icon(self.icon)
            .on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    (self.run)(this, window, cx);
                    cx.notify();
                });
            })
    }
}

/// Overflow menu actions in display order. The Snippets submenu sits after the first two.
fn overflow_actions() -> [OverflowAction; 7] {
    let is_macos = cfg!(target_os = "macos");
    let action = |label, icon, run| OverflowAction { label, icon, run };
    [
        action("Suggest SQL", LucideIcon::Sparkles, |this, _, cx| {
            this.request_prediction(cx);
        }),
        action(
            if is_macos {
                "Save query (⌘S / ⌘⇧S)"
            } else {
                "Save query (Ctrl+S / Ctrl+Shift+S)"
            },
            LucideIcon::Save,
            |this, window, cx| this.toggle_save_query_form(window, cx),
        ),
        action("Open SQL file…", LucideIcon::FolderOpen, |this, window, cx| {
            this.open_sql_file_dialog(window, cx);
        }),
        action("Save SQL file", LucideIcon::Save, |this, window, cx| {
            this.save_sql_file(window, cx);
        }),
        action("Save As file…", LucideIcon::FileOutput, |this, window, cx| {
            this.save_sql_file_as(window, cx);
        }),
        action("Saved queries", LucideIcon::Bookmark, |this, _, _| {
            this.saved_queries_expanded = !this.saved_queries_expanded;
        }),
        action("History", LucideIcon::Clock, |this, _, _| {
            this.query_history_expanded = !this.query_history_expanded;
        }),
    ]
}

fn append_snippet_items(menu: PopupMenu, view: &WeakEntity<QueryWorkbench>) -> PopupMenu {
    SQL_SNIPPETS.iter().fold(menu, |menu, &(name, template)| {
        let view = view.clone();
        menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
            let _ = view.update(cx, |this, cx| this.insert_snippet_template(template, window, cx));
        }))
    })
}

fn render_lint_popover(issues: &[SqlLintIssue], cx: &gpui_kit::App) -> AnyElement {
    let list = issues
        .iter()
        .take(24)
        .enumerate()
        .fold(div().flex().flex_col().gap_1p5(), |col, (idx, issue)| {
            let color = match issue.severity {
                SqlLintSeverity::Error => cx.theme().danger,
                SqlLintSeverity::Warning => cx.theme().warning,
                SqlLintSeverity::Information | SqlLintSeverity::Hint => cx.theme().info,
            };
            col.child(
                div()
                    .id(("lint-issue-row", idx))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .p_1p5()
                    .rounded(tokens::radius_xs())
                    .bg(cx.theme().secondary)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(tokens::text_caption())
                                    .text_color(color)
                                    .child(issue.code.clone()),
                            )
                            .child(
                                div()
                                    .text_size(tokens::text_badge())
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("Ln {}, Col {}", issue.line, issue.column)),
                            ),
                    )
                    .child(div().text_size(tokens::text_caption()).child(issue.message.clone()))
                    .when_some(issue.fix.as_ref(), |box_el, fix| {
                        box_el.child(
                            div()
                                .text_size(tokens::text_badge())
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Tip: {fix}")),
                        )
                    }),
            )
        });
    div()
        .w(px(340.))
        .max_h(px(280.))
        .overflow_y_scrollbar()
        .child(list)
        .into_any_element()
}
