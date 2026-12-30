use crate::app::tokens;
use db_pro_core::application::MigrationPlanner;
use db_pro_core::domain::migration::{MigrationPlan, MigrationRisk};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    v_virtual_list, ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, size, AnyElement, App, ClipboardItem, Context, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window,
};
use std::rc::Rc;

use gpui_kit::component::input::Input;

use super::report::ReportFormat;
use super::snapshot::{CategorySide, DiffState, ObjectCategory, ObjectDiff, SchemaComparison};
use super::{connection_label, provider, Confirmation, SchemaComparePanel, SchemaRequest};

impl Render for SchemaComparePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx));
        if provider(&self.connection).is_none() {
            let msg = format!(
                "Schema and row comparison are unavailable for {}. Use PostgreSQL or SQLite.",
                self.connection.driver
            );
            return root
                .child(Alert::warning("schema-compare-unsupported", msg).small())
                .child(render_unsupported_empty(cx));
        }
        self.ensure_data_inputs(window, cx);
        self.ensure_filter_input(window, cx);
        if let Some(confirmation) = self.render_confirmation(cx) {
            root = root.child(confirmation);
        }
        root.child(
            div().flex_1().min_w(px(0.)).min_h(px(0.)).overflow_y_scrollbar().child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .pr_2()
                    .child(self.render_schema(cx))
                    .child(
                        GroupBox::new()
                            .outline()
                            .title("Row comparison")
                            .child(self.render_data(cx)),
                    ),
            ),
        )
    }
}

impl SchemaComparePanel {
    fn render_header(&self, cx: &Context<Self>) -> AnyElement {
        let title_row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(tokens::text_panel_title())
                    .font_semibold()
                    .child(Label::new("Schema compare")),
            )
            .child(
                Tag::secondary()
                    .outline()
                    .xsmall()
                    .child(self.connection.driver.clone()),
            );
        let sub = Label::new(connection_label(&self.connection)).text_color(cx.theme().muted_foreground);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .min_w(px(0.))
                    .child(title_row)
                    .child(div().text_size(tokens::text_caption()).child(sub)),
            )
            .into_any_element()
    }

    fn render_schema(&self, cx: &mut Context<Self>) -> AnyElement {
        let locked = self.schema_request.is_some() || self.confirmation.is_some();
        let mut group = GroupBox::new()
            .outline()
            .title("Schema snapshot")
            .child(self.render_schema_controls(locked, cx));
        group = self.append_schema_status(group, cx);
        let mut column = div().flex().flex_col().gap_4().child(group);
        if let Some(comparison) = &self.comparison {
            column = column
                .child(self.render_scope_panel(comparison, locked, cx))
                .child(self.render_diff_table(comparison, locked, cx));
            if let Some(detail) = self.render_object_detail(comparison, cx) {
                column = column.child(detail);
            }
        }
        if let Some(migration) = self.render_migration(cx) {
            column = column.child(migration);
        }
        if self.comparison.is_some() {
            column = column.child(
                GroupBox::new()
                    .outline()
                    .title("Export report")
                    .child(self.render_report_panel(cx)),
            );
        }
        column.into_any_element()
    }

    fn render_scope_panel(&self, comparison: &SchemaComparison, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut group = GroupBox::new().outline().title("Comparison scope");
        let toggles: [(&'static str, ObjectCategory, bool); 4] = [
            (
                "schema-scope-constraints",
                ObjectCategory::ConstraintsFks,
                self.scope.constraints_fks,
            ),
            ("schema-scope-views", ObjectCategory::Views, self.scope.views),
            ("schema-scope-indexes", ObjectCategory::Indexes, self.scope.indexes),
            (
                "schema-scope-triggers",
                ObjectCategory::TriggersFunctions,
                self.scope.triggers_functions,
            ),
        ];
        let mut row = action_row().child(
            Tag::secondary()
                .outline()
                .xsmall()
                .child(format!("{} · always compared", ObjectCategory::TablesColumns.label())),
        );
        for (id, category, checked) in toggles {
            let button = Button::new(id)
                .ghost()
                .small()
                .selected(checked)
                .icon(if checked { LucideIcon::Check } else { LucideIcon::X })
                .label(category.label())
                .disabled(locked)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut scope = this.scope;
                    match category {
                        ObjectCategory::ConstraintsFks => scope.constraints_fks = !scope.constraints_fks,
                        ObjectCategory::Views => scope.views = !scope.views,
                        ObjectCategory::Indexes => scope.indexes = !scope.indexes,
                        ObjectCategory::TriggersFunctions => scope.triggers_functions = !scope.triggers_functions,
                        ObjectCategory::TablesColumns => {}
                    }
                    this.set_scope(scope);
                    cx.notify();
                }));
            row = row.child(button);
        }
        group = group.child(row).child(render_preflight_table(comparison, cx));
        group.into_any_element()
    }

    fn render_schema_controls(&self, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut controls = action_row()
            .child(
                Button::new("schema-compare-snapshot")
                    .secondary()
                    .small()
                    .icon(LucideIcon::Camera)
                    .label(if self.snapshot.is_some() {
                        "Replace snapshot"
                    } else {
                        "Take snapshot"
                    })
                    .disabled(locked || self.schema.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_snapshot();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("schema-compare-against-snapshot")
                    .primary()
                    .icon(LucideIcon::GitCompare)
                    .label("Compare with live schema")
                    .disabled(locked || self.snapshot.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_schema(SchemaRequest::Compare);
                        cx.notify();
                    })),
            );
        if self.schema_error.is_some() && self.schema.is_none() {
            controls = controls.child(
                Button::new("schema-compare-retry")
                    .secondary()
                    .label("Retry schema load")
                    .disabled(locked)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_schema(SchemaRequest::Load);
                        cx.notify();
                    })),
            );
        }
        controls.into_any_element()
    }

    fn append_schema_status(&self, mut group: GroupBox, cx: &Context<Self>) -> GroupBox {
        if let Some((_, request)) = self.schema_request {
            let message = match request {
                SchemaRequest::Load => "Loading schema…",
                SchemaRequest::Compare => "Refreshing live schema for comparison…",
            };
            group = group.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(Label::new(message).text_color(cx.theme().muted_foreground)),
            );
        }
        if let Some(error) = &self.schema_error {
            group = group.child(Alert::error("schema-compare-error", error.clone()).small());
        }
        if let Some(snapshot) = &self.snapshot {
            group = group.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(Tag::info().outline().xsmall().child("Snapshot"))
                    .child(
                        Label::new(format!(
                            "Captured {} · {} tables",
                            snapshot.captured_at,
                            snapshot.schema.table_details.len()
                        ))
                        .text_color(cx.theme().muted_foreground),
                    ),
            );
        } else if self.schema.is_some() {
            group = group.child(
                Label::new("Take a snapshot to compare against a fresh live schema.")
                    .text_color(cx.theme().muted_foreground),
            );
        }
        group
    }

    fn render_diff_table(&self, diff: &SchemaComparison, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let query = self
            .object_filter
            .as_ref()
            .map(|state| state.read(cx).value().trim().to_ascii_lowercase())
            .unwrap_or_default();
        let indices: Vec<usize> = diff
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| self.diff_filter.is_none_or(|state| object.state == state))
            .filter(|(_, object)| query.is_empty() || object.object.to_ascii_lowercase().contains(&query))
            .map(|(index, _)| index)
            .collect();

        let mut group = GroupBox::new().outline().title("Review schema differences");
        if diff.objects.is_empty() {
            return group
                .child(Alert::success("schema-diff-clean", "No schema differences found.").small())
                .into_any_element();
        }
        group = group.child(self.render_diff_filters(diff, cx));
        if let Some(input) = &self.object_filter {
            group = group.child(Input::new(input));
        }
        if let Some(blocker) = &diff.migration_blocker {
            group = group.child(Alert::warning("schema-diff-blocker", blocker.clone()).small());
        }
        if indices.is_empty() {
            group = group.child(Label::new("No objects match this filter.").text_color(cx.theme().muted_foreground));
        } else {
            group = group.child(render_diff_rows(indices, cx));
        }
        group
            .child(
                div().flex().child(
                    Button::new("schema-compare-plan")
                        .secondary()
                        .small()
                        .label("Generate migration plan")
                        .disabled(locked || diff.migration_blocker.is_some())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.generate_migration();
                            cx.notify();
                        })),
                ),
            )
            .into_any_element()
    }

    fn render_diff_filters(&self, diff: &SchemaComparison, cx: &mut Context<Self>) -> Div {
        let mut filters = action_row();
        let all_button = Button::new("schema-diff-filter-all")
            .small()
            .label(format!("All ({})", diff.objects.len()));
        let all_button = if self.diff_filter.is_none() {
            all_button.secondary()
        } else {
            all_button.ghost()
        };
        filters = filters.child(all_button.on_click(cx.listener(|this, _, _, cx| {
            this.diff_filter = None;
            cx.notify();
        })));
        for state in DiffState::ALL {
            let count = diff.count(state);
            let button = Button::new(("schema-diff-filter", state as usize))
                .small()
                .label(format!("{} ({count})", state.label()));
            let button = if self.diff_filter == Some(state) {
                button.secondary()
            } else {
                button.ghost()
            };
            filters = filters.child(button.on_click(cx.listener(move |this, _, _, cx| {
                this.diff_filter = Some(state);
                cx.notify();
            })));
        }
        filters
    }

    fn render_object_detail(&self, diff: &SchemaComparison, cx: &mut Context<Self>) -> Option<AnyElement> {
        let index = self.selected_object?;
        let object = diff.objects.get(index)?;
        let mut body = section("Object detail")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(Tag::secondary().outline().xsmall().child(object.kind.clone()))
                    .child(Label::new(object.object.clone()).font_family(cx.theme().mono_font_family.clone()))
                    .child(diff_state_tag(object.state)),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(
                        Label::new(format!("Baseline · {}", object.baseline)).text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Label::new(format!("Candidate · {}", object.candidate)).text_color(cx.theme().muted_foreground),
                    ),
            );
        if object.attributes.is_empty() {
            body = body.child(
                Label::new("No attribute-level detail is available for this object.")
                    .text_color(cx.theme().muted_foreground),
            );
        } else {
            body = body.child(render_attribute_table(object, cx));
        }
        Some(
            GroupBox::new()
                .outline()
                .title("Inspect object difference")
                .child(body)
                .into_any_element(),
        )
    }

    fn render_report_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Label::new("Local file only — no network export. Secrets and connection strings are never included.")
                    .text_color(cx.theme().muted_foreground),
            )
            .child(self.render_report_format_row(cx))
            .child(
                Button::new("schema-report-matched")
                    .ghost()
                    .small()
                    .selected(self.report.include_matched)
                    .icon(if self.report.include_matched {
                        LucideIcon::Check
                    } else {
                        LucideIcon::Square
                    })
                    .label("Include matched rows")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_report_matched();
                        cx.notify();
                    })),
            );
        if let Some(error) = &self.report.error {
            body = body.child(Alert::error("schema-report-error", error.clone()).small());
        }
        if let Some(notice) = &self.report.notice {
            body = body.child(Label::new(notice.clone()).text_color(cx.theme().success));
        }
        body.child(self.render_report_actions(cx)).into_any_element()
    }

    fn render_report_format_row(&self, cx: &mut Context<Self>) -> Div {
        action_row()
            .child(format_button(
                "schema-report-format-md",
                ReportFormat::Markdown,
                self.report.format == ReportFormat::Markdown,
                cx,
            ))
            .child(format_button(
                "schema-report-format-json",
                ReportFormat::Json,
                self.report.format == ReportFormat::Json,
                cx,
            ))
    }

    fn render_report_actions(&self, cx: &mut Context<Self>) -> Div {
        action_row()
            .child(
                Button::new("schema-report-copy")
                    .secondary()
                    .small()
                    .icon(LucideIcon::Copy)
                    .label("Copy report")
                    .disabled(self.comparison.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.copy_report(cx))),
            )
            .child(
                Button::new("schema-report-save")
                    .primary()
                    .small()
                    .icon(LucideIcon::Save)
                    .label(if self.report.saving {
                        "Saving…"
                    } else {
                        "Save report…"
                    })
                    .disabled(self.comparison.is_none() || self.report.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.save_report(cx))),
            )
    }

    fn render_migration(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let plan = self.migration.as_ref()?;
        let mut body =
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_size(tokens::text_body())
                        .font_semibold()
                        .child(Label::new("Migration plan")),
                )
                .child(Label::new(format!(
                    "Restore snapshot on {}",
                    connection_label(&self.connection)
                )))
                .child(
                    Label::new(format!("{} operations · {}", plan.operations.len(), plan.fingerprint))
                        .text_color(cx.theme().muted_foreground),
                )
                .children(plan.warnings.iter().enumerate().map(|(index, warning)| {
                    Alert::warning(("schema-migration-warning", index), warning.clone()).small()
                }));
        if plan.operations.is_empty() {
            return Some(
                body.child(Label::new("No migration SQL available.").text_color(cx.theme().muted_foreground))
                    .into_any_element(),
            );
        }
        body = append_migration_operations(body, plan, cx);
        Some(self.append_migration_actions(body, plan, cx))
    }

    fn append_migration_actions(&self, body: Div, plan: &MigrationPlan, cx: &mut Context<Self>) -> AnyElement {
        let can_send = self.migration_sql().is_some();
        body.child(sql_preview(
            "schema-migration-preview",
            MigrationPlanner::preview_sql(plan, true),
            cx,
        ))
        .when(!can_send, |body| {
            body.child(
                Label::new("No supported, complete migration SQL is available for the editor.")
                    .text_color(cx.theme().muted_foreground),
            )
        })
        .child(
            action_row()
                .child(
                    Button::new("schema-compare-copy-migration")
                        .secondary()
                        .small()
                        .icon(LucideIcon::Copy)
                        .label("Copy SQL")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(plan) = &this.migration {
                                cx.write_to_clipboard(ClipboardItem::new_string(MigrationPlanner::preview_sql(
                                    plan, true,
                                )));
                            }
                        })),
                )
                .child(
                    Button::new("schema-compare-use-migration")
                        .primary()
                        .small()
                        .icon(LucideIcon::Code)
                        .label("Open in Query Console")
                        .disabled(!can_send || self.confirmation.is_some())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_migration_sql();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let confirmation = self.confirmation?;
        let (prompt, confirm_label) = self.confirmation_copy(confirmation)?;
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(Label::new(prompt).text_color(cx.theme().warning));
        if confirmation == Confirmation::MigrationSql {
            body = body.child(self.destructive_sql_preview(cx)?);
        }
        Some(
            body.child(
                action_row()
                    .child(
                        Button::new("schema-compare-confirm")
                            .danger()
                            .label(confirm_label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.accept_confirmation(confirmation);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("schema-compare-cancel")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirmation = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element(),
        )
    }

    fn confirmation_copy(&self, confirmation: Confirmation) -> Option<(String, &'static str)> {
        Some(match confirmation {
            Confirmation::ReplaceSnapshot => (
                format!(
                    "Replace the snapshot from {} for {}?",
                    self.snapshot.as_ref()?.captured_at,
                    connection_label(&self.connection)
                ),
                "Replace snapshot",
            ),
            Confirmation::MigrationSql => (
                format!(
                    "Send destructive migration SQL targeting {} to the editor?",
                    connection_label(&self.connection)
                ),
                "Send migration SQL",
            ),
            Confirmation::DataSql => (
                format!(
                    "Send sync SQL that may modify {} to the editor?",
                    self.data_sql_target()?
                ),
                "Send sync SQL",
            ),
        })
    }

    fn destructive_sql_preview(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let plan = self.migration.as_ref()?;
        let targets = plan
            .operations
            .iter()
            .filter(|op| op.provider_supported && op.risk == MigrationRisk::Destructive)
            .map(|op| op.sql.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        Some(
            div()
                .max_h(px(120.))
                .overflow_y_scrollbar()
                .child(sql_preview("schema-confirm-sql-preview", targets, cx))
                .into_any_element(),
        )
    }
}

fn render_unsupported_empty(cx: &Context<SchemaComparePanel>) -> AnyElement {
    Empty::new()
        .min_h(px(180.))
        .header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                        Icon::new(LucideIcon::GitCompare)
                            .size(px(20.))
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
                .title(EmptyTitle::new().child(Label::new("Comparison unavailable")))
                .description(EmptyDescription::new().child(Label::new(
                    "Schema and row comparison require a PostgreSQL or SQLite connection.",
                ))),
        )
        .into_any_element()
}

fn diff_state_tag(state: DiffState) -> Tag {
    match state {
        DiffState::Changed => Tag::warning(),
        DiffState::OnlyBaseline => Tag::danger(),
        DiffState::OnlyCandidate => Tag::success(),
        DiffState::Matched => Tag::secondary(),
        DiffState::Unknown => Tag::warning(),
    }
    .outline()
    .xsmall()
    .child(state.label())
}

/// Per-category scope summary: whether it is included in this comparison and
/// how many compared objects (both sides) fell in it.
fn render_preflight_table(diff: &SchemaComparison, cx: &Context<SchemaComparePanel>) -> AnyElement {
    let header = preflight_row(["Category", "Status", "Baseline", "Candidate"], true, cx);
    let rows = ObjectCategory::ALL.iter().map(|&category| {
        let included = match category {
            ObjectCategory::TablesColumns => true,
            ObjectCategory::ConstraintsFks => diff.scope.constraints_fks,
            ObjectCategory::Views => diff.scope.views,
            ObjectCategory::Indexes => diff.scope.indexes,
            ObjectCategory::TriggersFunctions => diff.scope.triggers_functions,
        };
        let status = if included { "Included" } else { "Excluded" };
        preflight_row(
            [
                category.label().to_owned(),
                status.to_owned(),
                diff.category_count(category, CategorySide::Baseline).to_string(),
                diff.category_count(category, CategorySide::Candidate).to_string(),
            ],
            false,
            cx,
        )
        .into_any_element()
    });
    div().flex().flex_col().child(header).children(rows).into_any_element()
}

fn preflight_row<const N: usize>(cells: [impl Into<String>; N], header: bool, cx: &Context<SchemaComparePanel>) -> Div {
    let mut row = div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_size(tokens::text_caption());
    if header {
        row = row.font_semibold().text_color(cx.theme().muted_foreground);
    }
    for cell in cells {
        row = row.child(div().flex_1().min_w_0().truncate().child(cell.into()));
    }
    row
}

fn render_diff_rows(indices: Vec<usize>, cx: &mut Context<SchemaComparePanel>) -> AnyElement {
    // A virtual list has no content height of its own, so it needs an explicit one.
    let row_count = indices.len() + 1;
    let list_height = (row_count as f32 * 28.).min(320.);
    let item_sizes = Rc::new(vec![size(px(0.), px(28.)); row_count]);
    v_virtual_list(
        cx.entity(),
        "schema-diff-rows",
        item_sizes,
        move |this, range, _, cx| {
            range
                .filter_map(|position| {
                    if position == 0 {
                        return Some(
                            diff_row(["Object", "Type", "State", "Baseline", "Candidate"], true, None, cx)
                                .into_any_element(),
                        );
                    }
                    let index = *indices.get(position - 1)?;
                    let object = &this.comparison.as_ref()?.objects[index];
                    let is_selected = this.selected_object == Some(index);
                    Some(
                        diff_row(
                            [
                                object.object.clone(),
                                object.kind.clone(),
                                object.state.label().to_owned(),
                                object.baseline.clone(),
                                object.candidate.clone(),
                            ],
                            false,
                            Some(object.state),
                            cx,
                        )
                        .id(("schema-diff-row", index))
                        .cursor_pointer()
                        .when(is_selected, |row| row.bg(cx.theme().primary.alpha(0.14)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_object(index);
                            cx.notify();
                        }))
                        .into_any_element(),
                    )
                })
                .collect::<Vec<_>>()
        },
    )
    .w_full()
    .h(px(list_height))
    .into_any_element()
}

fn diff_row<const N: usize>(
    cells: [impl Into<String>; N],
    header: bool,
    state: Option<DiffState>,
    cx: &Context<SchemaComparePanel>,
) -> Div {
    let mut row = div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::text_caption());
    if header {
        row = row.font_semibold().text_color(cx.theme().muted_foreground);
    }
    let text_color = state.map(|state| match state {
        DiffState::Changed => cx.theme().warning,
        DiffState::OnlyBaseline => cx.theme().danger,
        DiffState::OnlyCandidate => cx.theme().success,
        DiffState::Matched => cx.theme().muted_foreground,
        DiffState::Unknown => cx.theme().warning,
    });
    for cell in cells {
        let mut div = div().flex_1().min_w_0().truncate().child(cell.into());
        if let Some(color) = text_color {
            div = div.text_color(color);
        }
        row = row.child(div);
    }
    row
}

fn render_attribute_table(object: &ObjectDiff, cx: &Context<SchemaComparePanel>) -> AnyElement {
    let header = diff_row(["Attribute", "Baseline", "Candidate", "Status"], true, None, cx);
    let rows = object.attributes.iter().enumerate().map(|(index, attribute)| {
        let status = if attribute.changed { "Changed" } else { "Matched" };
        diff_row(
            [
                attribute.attribute.to_owned(),
                attribute.baseline.clone(),
                attribute.candidate.clone(),
                status.to_owned(),
            ],
            false,
            attribute.changed.then_some(DiffState::Changed),
            cx,
        )
        .id(("schema-attribute-row", index))
        .into_any_element()
    });
    div().flex().flex_col().child(header).children(rows).into_any_element()
}

fn append_migration_operations(mut body: Div, plan: &MigrationPlan, cx: &Context<SchemaComparePanel>) -> Div {
    body = body.children(plan.operations.iter().enumerate().map(|(index, op)| {
        let tag = match op.risk {
            MigrationRisk::Safe => Tag::success().outline().xsmall().child("Safe"),
            MigrationRisk::Mutating => Tag::warning().outline().xsmall().child("Mutating"),
            MigrationRisk::Destructive => Tag::danger().outline().xsmall().child("Destructive"),
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(tag)
            .child(
                div()
                    .font_family("monospace")
                    .text_size(tokens::text_caption())
                    .child(Label::new(format!("{} · {}", op.id, op.sql)).id(("schema-migration-operation", index))),
            )
    }));
    body
}

fn format_button(
    id: &'static str,
    format: ReportFormat,
    selected: bool,
    cx: &mut Context<SchemaComparePanel>,
) -> Button {
    let button = Button::new(id).small().label(format.label()).selected(selected);
    let button = if selected { button.secondary() } else { button.ghost() };
    button.on_click(cx.listener(move |this, _, _, cx| {
        this.set_report_format(format);
        cx.notify();
    }))
}

pub(super) fn section(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .w_full()
        .min_w(px(0.))
        .child(
            div()
                .text_size(tokens::text_body())
                .font_semibold()
                .child(Label::new(title).id(title)),
        )
}

pub(super) fn action_row() -> Div {
    div().flex().flex_wrap().items_end().gap_2()
}

pub(super) fn sql_preview(id: &'static str, sql: String, cx: &App) -> Div {
    div()
        .w_full()
        .min_w(px(0.))
        .p_2p5()
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .child(
            Label::new(sql)
                .id(id)
                .font_family("monospace")
                .text_size(tokens::text_caption())
                .text_color(cx.theme().foreground),
        )
}
