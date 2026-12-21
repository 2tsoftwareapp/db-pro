use db_pro_core::domain::sql_syntax::SqlLintSeverity;
use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        button::{Button, ButtonVariants},
        input::{Editor, IndentInline, Input},
        label::Label,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        popover::Popover,
        resizable::{h_resizable, resizable_panel, v_resizable},
        scroll::ScrollableElement as _,
        select::Select,
        tag::Tag,
        toolbar::Toolbar,
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    },
    div,
    gpui::prelude::FluentBuilder as _,
    px, Anchor, AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, Render, Styled as _, Window,
};

pub(super) use super::results_view::QueryResultTable;
use super::{
    cell_inspector_view::{export_inspector_bytes_dialog, render_value_inspector_dialog, ValueInspectorEvent},
    highlighter::SqlLintIssue,
    tab_state::configured_editor_font_size,
    QueryWorkbench,
};
use crate::app::{notifications::FeedbackLevel, tokens};

const SQL_EDITOR_MIN_HEIGHT: f32 = 100.;
const SQL_EDITOR_MAX_HEIGHT: f32 = 720.;
const SQL_EDITOR_VIEWPORT_SCALE: f32 = 0.32;
const PARAMETERIZED_EDITOR_HEIGHT_REDUCTION: f32 = 20.;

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

impl QueryWorkbench {
    fn render_run_action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.active_tab().running_request.is_some() {
            Button::new("cancel-query")
                .ghost()
                .small()
                .icon(Icon::new(LucideIcon::Square).text_color(cx.theme().danger))
                .label("Stop")
                .tooltip("Cancel query (Esc)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cancel();
                    cx.notify();
                }))
        } else {
            Button::new("run-query")
                .ghost()
                .small()
                .icon(Icon::new(LucideIcon::Play).text_color(cx.theme().success))
                .tooltip(format!("Run query ({})", super::keyboard::run_shortcut(cx)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run(cx);
                    cx.notify();
                }))
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap_1()
                    .child(self.render_primary_toolbar(cx))
                    .child(self.render_overflow_toolbar(cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap_1()
                    .child(self.render_editor_collapse_action(cx))
                    .child(self.render_secondary_toolbar(cx)),
            )
    }

    fn render_primary_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        Toolbar::new("query-primary-actions")
            .content(self.render_run_action(cx))
            .content(self.render_row_limit_selector(cx))
            .content(div().w(px(1.)).h(px(16.)).mx_0p5().bg(cx.theme().border))
            .content(self.render_explain_action(cx))
            .content(self.render_format_action(cx))
            .content(self.render_history_toolbar_action(cx))
            .content(self.render_transaction_actions(cx))
            .into_any_element()
    }

    fn render_history_toolbar_action(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("query-toolbar-history")
            .ghost()
            .small()
            .icon(LucideIcon::Clock)
            .tooltip("Toggle Query History")
            .when(self.query_history_expanded, |btn| btn.text_color(cx.theme().primary))
            .on_click(cx.listener(|this, _, _, cx| {
                this.query_history_expanded = !this.query_history_expanded;
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_row_limit_selector(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new("Max rows").text_color(cx.theme().muted_foreground)),
            )
            .child(
                div()
                    .w(px(76.))
                    .child(Select::new(&self.active_tab().row_limit_selector).small()),
            )
            .into_any_element()
    }

    fn render_transaction_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let supported = super::driver_type(&self.connection.driver).is_some_and(super::supports_manual_transactions);
        let switch_tooltip = if supported {
            "Auto-commit on: each statement commits. Off: data changes run in a transaction you commit or roll back."
        } else if self.connection.driver.eq_ignore_ascii_case("oracle") {
            "Manual transactions are not available for Oracle yet: transaction semantics are unverified"
        } else {
            "Manual transactions are unavailable for this provider"
        };
        let in_transaction = self.active_tab().in_transaction;
        let transaction_busy = self.active_tab().running_request.is_some();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("query-auto-commit")
                    .ghost()
                    .small()
                    .label(if self.auto_commit { "Tx: Auto" } else { "Tx: Manual" })
                    .tooltip(switch_tooltip)
                    .disabled(!supported || in_transaction || self.active_tab().running_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.auto_commit = !this.auto_commit;
                        cx.notify();
                    })),
            )
            .when(in_transaction, |row| {
                row.child(
                    Button::new("query-commit")
                        .primary()
                        .small()
                        .label("Commit")
                        .disabled(transaction_busy)
                        .tooltip("Commit the open transaction")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.run_transaction_control("COMMIT");
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("query-rollback")
                        .secondary()
                        .small()
                        .label("Rollback")
                        .disabled(transaction_busy)
                        .tooltip("Roll back the open transaction")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.run_transaction_control("ROLLBACK");
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    fn render_overflow_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        let script_label = if cfg!(target_os = "macos") {
            "Run Script (⌘⇧↵)"
        } else {
            "Run Script (Ctrl+Shift+Enter)"
        };
        let save_label = if cfg!(target_os = "macos") {
            "Save query (⌘S / ⌘⇧S)"
        } else {
            "Save query (Ctrl+S / Ctrl+Shift+S)"
        };
        Button::new("query-overflow-button")
            .ghost()
            .small()
            .icon(LucideIcon::Ellipsis)
            .tooltip("More query actions")
            .dropdown_menu(move |mut menu: PopupMenu, window, cx| {
                let script_view = view.clone();
                menu = menu.item(PopupMenuItem::new(script_label).icon(LucideIcon::ScrollText).on_click(
                    move |_, _, cx| {
                        let _ = script_view.update(cx, |this, cx| {
                            this.run_script(cx);
                            cx.notify();
                        });
                    },
                ));
                let prediction_view = view.clone();
                menu = menu.item(PopupMenuItem::new("Suggest SQL").icon(LucideIcon::Sparkles).on_click(
                    move |_, _, cx| {
                        let _ = prediction_view.update(cx, |this, cx| {
                            this.request_prediction(cx);
                            cx.notify();
                        });
                    },
                ));
                let snippets_view = view.clone();
                menu = menu.submenu_with_icon(
                    Some(Icon::new(LucideIcon::Code)),
                    "Snippets",
                    window,
                    cx,
                    move |mut submenu, _, _| {
                        for (name, template) in SQL_SNIPPETS {
                            let snippet_view = snippets_view.clone();
                            submenu = submenu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
                                let _ = snippet_view
                                    .update(cx, |this, cx| this.insert_snippet_template(template, window, cx));
                            }));
                        }
                        submenu
                    },
                );
                let save_view = view.clone();
                menu = menu.item(PopupMenuItem::new(save_label).icon(LucideIcon::Save).on_click(
                    move |_, window, cx| {
                        let _ = save_view.update(cx, |this, cx| {
                            this.save_as_open = !this.save_as_open;
                            if this.save_as_open {
                                this.saved_query_name.update(cx, |input, cx| input.focus(window, cx));
                            }
                            cx.notify();
                        });
                    },
                ));
                let open_file_view = view.clone();
                menu = menu.item(
                    PopupMenuItem::new("Open SQL file…")
                        .icon(LucideIcon::FolderOpen)
                        .on_click(move |_, window, cx| {
                            let _ = open_file_view.update(cx, |this, cx| this.open_sql_file_dialog(window, cx));
                        }),
                );
                let save_file_view = view.clone();
                menu = menu.item(PopupMenuItem::new("Save SQL file").icon(LucideIcon::Save).on_click(
                    move |_, window, cx| {
                        let _ = save_file_view.update(cx, |this, cx| this.save_sql_file(window, cx));
                    },
                ));
                let save_file_as_view = view.clone();
                menu = menu.item(
                    PopupMenuItem::new("Save As file…")
                        .icon(LucideIcon::FileOutput)
                        .on_click(move |_, window, cx| {
                            let _ = save_file_as_view.update(cx, |this, cx| this.save_sql_file_as(window, cx));
                        }),
                );
                let saved_view = view.clone();
                menu = menu.item(PopupMenuItem::new("Saved queries").icon(LucideIcon::Bookmark).on_click(
                    move |_, _, cx| {
                        let _ = saved_view.update(cx, |this, cx| {
                            this.saved_queries_expanded = !this.saved_queries_expanded;
                            cx.notify();
                        });
                    },
                ));
                let history_view = view.clone();
                menu.item(
                    PopupMenuItem::new("History")
                        .icon(LucideIcon::Clock)
                        .on_click(move |_, _, cx| {
                            let _ = history_view.update(cx, |this, cx| {
                                this.query_history_expanded = !this.query_history_expanded;
                                cx.notify();
                            });
                        }),
                )
            })
            .into_any_element()
    }

    fn render_secondary_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let env_label = self.connection.environment.as_label();
        let env_tag = match env_label.to_ascii_lowercase().as_str() {
            "production" => Tag::danger().outline().xsmall().child("PROD"),
            "staging" => Tag::warning().outline().xsmall().child("STG"),
            "development" => Tag::success().outline().xsmall().child("DEV"),
            _ => Tag::secondary().outline().xsmall().child(env_label.to_owned()),
        };
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .children(self.render_toolbar_schema_pill(cx))
            .child(env_tag)
            .when(self.active_tab().in_transaction, |row| {
                row.child(Tag::warning().outline().xsmall().child("Transaction open"))
            })
            .child(self.render_lint_badge(cx))
            .into_any_element()
    }

    fn render_toolbar_schema_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let label = self.toolbar_db_schema_label(cx)?;
        let query_schema = &self.active_tab().query_schema;
        let schemas = query_schema.available_schemas().to_vec();
        let current = query_schema.selected(cx);
        let has_selector = query_schema.selector.is_some() && !schemas.is_empty();
        let pill = div()
            .flex()
            .items_center()
            .gap_1()
            .text_size(tokens::text_caption())
            .text_color(cx.theme().foreground)
            .child(
                Icon::new(LucideIcon::Database)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(label)
            .when(has_selector, |el| {
                el.child(
                    Icon::new(LucideIcon::ChevronDown)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                )
            });
        if !has_selector {
            return Some(Tag::secondary().outline().xsmall().child(pill).into_any_element());
        }
        let wb = cx.weak_entity();
        Some(
            Button::new("query-toolbar-schema-pill")
                .outline()
                .xsmall()
                .tooltip("Switch active schema (synced with Database Explorer)")
                .child(pill)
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

    fn toolbar_db_schema_label(&self, cx: &Context<Self>) -> Option<String> {
        let schema = self.active_tab().query_schema.active_schema_label(cx);
        let schema = (!schema.trim().is_empty()).then_some(schema);
        let db = self.connection.database.trim();
        let short_db = std::path::Path::new(db)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(db);
        match (short_db.is_empty(), schema) {
            (false, Some(s)) => Some(format!("{short_db}.{s}")),
            (false, None) => Some(short_db.to_owned()),
            (true, Some(s)) => Some(s),
            (true, None) => None,
        }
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

    fn render_save_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.save_as_open && self.saved_queries_error.is_none() {
            return div().into_any_element();
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().group_box)
            .child(self.render_save_query(cx))
            .child(
                Button::new("close-save-bar")
                    .ghost()
                    .icon(LucideIcon::X)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_as_open = false;
                        this.saved_queries_error = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_destructive_confirmation(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(query) = self.active_tab().destructive_confirmation.as_ref() else {
            return div().into_any_element();
        };
        let sql = query.sql.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().danger)
            .bg(cx.theme().group_box)
            .child(Label::new(format!(
                "This script contains a destructive statement on {}. Review the exact SQL before continuing.",
                self.connection.name
            )))
            .child(div().max_h(px(100.)).overflow_y_scrollbar().child(Label::new(sql)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("confirm-destructive-query")
                            .danger()
                            .label("Run destructive SQL")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_destructive();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("cancel-destructive-query")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_tab_mut().destructive_confirmation = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_inline_error(&self, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.active_tab().error {
            Some(error) => div()
                .text_color(cx.theme().danger)
                .child(Label::new(error.clone()).text_color(cx.theme().danger))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn prepare_render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        self.sync_query_parameters(window, cx);
        let driver = self.connection.driver.clone();
        let tab = self.active_tab_mut();
        tab.set_driver(&driver, cx);
        tab.sync_editor_settings(cx);
        tab.query_schema.ensure_selector(&driver, window, cx);
        tab.query_schema.ensure_table_selector(window, cx);
        tab.completion
            .update(tab.query_schema.summary.clone(), tab.query_schema.selected(cx));
        if tab.editor_collapsed {
            32.
        } else {
            query_editor_height(window, !tab.query_parameters.discovered().is_empty())
        }
    }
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

fn query_editor_height(window: &Window, has_parameters: bool) -> f32 {
    let viewport_height = f32::from(window.viewport_size().height);
    let height = (viewport_height * SQL_EDITOR_VIEWPORT_SCALE).clamp(SQL_EDITOR_MIN_HEIGHT, SQL_EDITOR_MAX_HEIGHT);
    if has_parameters {
        (height - PARAMETERIZED_EDITOR_HEIGHT_REDUCTION)
            .max(SQL_EDITOR_MIN_HEIGHT - PARAMETERIZED_EDITOR_HEIGHT_REDUCTION)
    } else {
        height
    }
}

impl Render for QueryWorkbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_pending_editor_location(window, cx);
        self.ensure_sidebar_filter(window, cx);
        self.open_loaded_ddl(window, cx);
        let driver = self.connection.driver.clone();
        let schema = &mut self.active_tab_mut().query_schema;
        schema.ensure_selector(&driver, window, cx);
        schema.ensure_table_selector(window, cx);
        let content = self.render_active_surface(window, cx);
        let workspace = self.render_workspace_panes(content, cx);
        let inspector = self.render_value_inspector_overlay(cx);
        let peek_structure = self.render_peek_structure_overlay(cx);
        let vgroup_dialog = self.render_vgroup_dialog_overlay(cx);
        let go_to_line = self.render_go_to_line_overlay(cx);

        div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .child(workspace)
            .children(inspector)
            .children(peek_structure)
            .children(vgroup_dialog)
            .children(go_to_line)
    }
}

impl QueryWorkbench {
    fn render_go_to_line_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let input = self.go_to_line_input.as_ref()?.clone();
        let error = self.go_to_line_error.clone();
        let card = div()
            .id("go-to-line-dialog")
            .w(px(360.))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(Label::new("Go to Line").text_size(tokens::text_ui()))
            .child(Input::new(&input))
            .when_some(error, |card, error| {
                card.child(Label::new(error).text_color(cx.theme().danger))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("go-to-line-cancel")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.close_go_to_line(cx))),
                    )
                    .child(
                        Button::new("go-to-line-submit")
                            .primary()
                            .label("Go")
                            .on_click(cx.listener(|this, _, window, cx| this.confirm_go_to_line(window, cx))),
                    ),
            );
        Some(
            div()
                .id("go-to-line-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().background.opacity(0.62))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_go_to_line(cx)),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_go_to_line(cx);
                        cx.stop_propagation();
                    }
                }))
                .child(card)
                .into_any_element(),
        )
    }

    fn render_active_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.schema_diagram_focus.is_some() {
            return self.render_schema_diagram(cx).into_any_element();
        }
        if self.show_schema_overview {
            return self.render_schema_overview(cx).into_any_element();
        }
        let body = if self.table_preview.is_some() {
            self.render_table_data_preview(window, cx).into_any_element()
        } else {
            self.render_query_surface(window, cx)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_1p5()
            .child(self.render_query_tabs(cx))
            .child(body)
            .into_any_element()
    }

    fn render_workspace_panes(&self, content: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let palette = crate::app::theme::islands_palette(cx.theme());
        let center_island = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .min_w(px(0.))
            .rounded(px(10.))
            .bg(palette.island_bg)
            .border_1()
            .border_color(palette.island_border)
            .overflow_hidden()
            .px_2p5()
            .py_1p5()
            .child(content);
        if self.sidebar_collapsed {
            return center_island.into_any_element();
        }
        let left_island = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .min_w(px(0.))
            .rounded(px(10.))
            .bg(palette.island_bg)
            .border_1()
            .border_color(palette.island_border)
            .overflow_hidden()
            .px_1p5()
            .py_1()
            .child(self.render_sidebar(cx));
        h_resizable("query-explorer")
            .with_state(&self.sidebar_resizable)
            .child(
                resizable_panel()
                    .size(px(self.sidebar_width.max(250.)))
                    .size_range(px(250.)..px(420.))
                    .child(div().size_full().pr(px(3.)).child(left_island)),
            )
            .child(resizable_panel().child(div().size_full().pl(px(3.)).child(center_island)))
            .into_any_element()
    }

    fn render_value_inspector_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let state = self.value_inspector.as_ref()?;
        let weak = cx.weak_entity();
        let dialog = render_value_inspector_dialog(
            state,
            move |event, window, cx| {
                let _ = weak.update(cx, |this, cx| match event {
                    ValueInspectorEvent::SetMode(mode) => {
                        if let Some(inspector) = &mut this.value_inspector {
                            inspector.set_mode(mode, window, cx);
                        }
                        cx.notify();
                    }
                    ValueInspectorEvent::Copied => {
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied inspected cell value.");
                        cx.notify();
                    }
                    ValueInspectorEvent::ExportBytes(bytes, name) => {
                        export_inspector_bytes_dialog(bytes, name);
                        this.push_toast(
                            FeedbackLevel::Info,
                            "Exporting bytes",
                            "Opened save dialog for cell bytes.",
                        );
                        cx.notify();
                    }
                    ValueInspectorEvent::Close => {
                        this.value_inspector = None;
                        cx.notify();
                    }
                });
            },
            cx,
        );
        Some(dialog)
    }

    fn render_query_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let editor_height = self.prepare_render(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_1p5()
            .child(self.render_header(cx))
            .child(self.render_save_bar(cx))
            .child(self.render_query_library(cx))
            .child(self.render_close_confirmation(cx))
            .child(self.render_prediction(cx))
            .child(self.render_query_editor_results(editor_height, window, cx))
            .into_any_element()
    }

    fn render_query_editor_results(
        &mut self,
        editor_height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div().flex_1().min_h(px(0.)).w_full().child(
            v_resizable("query-editor-results")
                .with_state(&self.active_tab().editor_resizable)
                .child(
                    resizable_panel()
                        .size(px(editor_height))
                        .size_range(
                            px(if self.active_tab().editor_collapsed {
                                32.
                            } else {
                                SQL_EDITOR_MIN_HEIGHT
                            })..px(SQL_EDITOR_MAX_HEIGHT),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .w_full()
                                .min_w(px(0.))
                                .h_full()
                                .when(!self.active_tab().editor_collapsed, |panel| {
                                    panel.child(self.render_query_editor(cx))
                                }),
                        ),
                )
                .child(
                    resizable_panel().size_range(px(140.)..px(900.)).child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.))
                            .gap_2()
                            .child(self.render_query_parameters(cx))
                            .child(self.render_inline_error(cx))
                            .child(self.render_destructive_confirmation(cx))
                            .child(self.render_fetch_all_confirmation(cx))
                            .child(self.render_results(window, cx)),
                    ),
                ),
        )
    }

    fn render_query_editor(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let font_size = configured_editor_font_size(cx);
        div()
            .flex_shrink_0()
            .w_full()
            .h_full()
            .capture_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                this.handle_editor_capture_key_down(event, window, cx);
            }))
            .on_key_down(cx.listener(|this, event: &gpui_kit::gpui::KeyDownEvent, window, cx| {
                let modifiers = &event.keystroke.modifiers;
                let completion_shortcut =
                    matches!(event.keystroke.key.as_str(), " " | "space") && (modifiers.control || modifiers.platform);
                if completion_shortcut {
                    let editor = this.active_tab().editor.clone();
                    editor.update(cx, |editor, cx| editor.show_completions(window, cx));
                    window.prevent_default();
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape" && this.active_tab().running_request.is_some() {
                    this.cancel();
                    cx.notify();
                }
            }))
            // The kit binds only Enter to the completion menu; Tab would otherwise indent.
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                // Explicit both ways: the kit's menu handler calls `propagate` even when it
                // consumes the action, which would let Tab indent after accepting.
                if this.complete_on_tab(window, cx) {
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            }))
            .child(
                Editor::new(&self.active_tab().editor)
                    .h_full()
                    .w_full()
                    .text_size(px(font_size))
                    .aria_label("SQL query editor"),
            )
    }
}
