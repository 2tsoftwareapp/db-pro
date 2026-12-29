use crate::app::tokens;
use crate::ui::keyed_label;
use crate::ui::scoped;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, Context, Div, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window,
};

use super::diff::RowDiffState;
use super::model::SnapshotMeta;
use super::{SnapshotComparePanel, Step};

impl Render for SnapshotComparePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        self.ensure_inputs(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_w(tokens::zero())
            .min_h(tokens::zero())
            .p_3()
            .gap_3()
            .child(render_header(self.step, cx))
            .child(
                div()
                    .flex_1()
                    .min_w(tokens::zero())
                    .min_h(tokens::zero())
                    .overflow_y_scrollbar()
                    .child(div().flex().flex_col().gap_4().pr_2().child(match self.step {
                        Step::Library => self.render_library(cx),
                        Step::Preflight => self.render_preflight(cx),
                        Step::Compare => self.render_compare(cx),
                    })),
            )
            .into_any_element()
    }
}

fn render_header(step: Step, cx: &Context<SnapshotComparePanel>) -> Div {
    let steps = [
        (Step::Library, "1 · Snapshots"),
        (Step::Preflight, "2 · Preflight"),
        (Step::Compare, "3 · Compare & Evidence"),
    ];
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
                .text_size(tokens::text_panel_title())
                .font_semibold()
                .child(Label::new("Snapshot Compare")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .children(steps.into_iter().map(|(s, label)| {
                    let text = if s == step {
                        format!("{label} · current")
                    } else {
                        label.to_owned()
                    };
                    Tag::secondary().outline().xsmall().child(text)
                })),
        )
}

fn section(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .w_full()
        .min_w(tokens::zero())
        .child(
            div()
                .text_size(tokens::text_body())
                .font_semibold()
                .child(Label::new(title).id(title)),
        )
}

fn labeled_input(label: &'static str, state: &Entity<gpui_kit::component::input::InputState>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w(tokens::import_target_width())
        .child(Label::new(label).id(label))
        .child(Input::new(state))
}

impl SnapshotComparePanel {
    fn render_library(&mut self, cx: &mut Context<Self>) -> Div {
        let mut body = section("Capture a test snapshot")
            .child(
                Label::new(
                    "Import a CSV export of a query result (Query Editor → Export). Snapshots are local files — \
                     nothing is re-run and nothing leaves this machine.",
                )
                .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_2()
                    .children(self.import_path.clone().map(|s| labeled_input("CSV file path", &s)))
                    .child(
                        Button::new("snapshot-browse-csv")
                            .secondary()
                            .icon(LucideIcon::FolderOpen)
                            .label("Browse…")
                            .on_click(cx.listener(|this, _, window, cx| this.browse_csv(window, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_2()
                    .children(self.import_name.clone().map(|s| labeled_input("Snapshot name", &s)))
                    .children(
                        self.import_source_label
                            .clone()
                            .map(|s| labeled_input("Source label (env · connection · query)", &s)),
                    )
                    .children(
                        self.import_key_columns
                            .clone()
                            .map(|s| labeled_input("Key column(s), comma-separated", &s)),
                    ),
            )
            .child(
                Button::new("snapshot-import")
                    .primary()
                    .label("Load file")
                    .on_click(cx.listener(|this, _, _, cx| this.do_import(cx))),
            );
        if let Some(error) = &self.import_error {
            body = body.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let Some(preview) = &self.import_preview {
            body = body.child(self.render_import_preview(preview, cx));
        }
        let mut root = div().flex().flex_col().gap_4().child(body);
        if let Some(error) = &self.list_error {
            root = root.child(Alert::warning("snapshot-list-error", error.clone()).small());
        }
        root = root.child(self.render_snapshot_list(cx));
        root
    }

    fn render_import_preview(&self, preview: &super::model::SnapshotRecord, cx: &Context<Self>) -> Div {
        let key_valid = preview.is_key_valid();
        let issues = preview.validate_key();
        let mut card = section("Resolve snapshot capture issues").child(Label::new(format!(
            "{} rows · {} columns · key ({})",
            preview.rows.len(),
            preview.columns.len(),
            preview.key_columns.join(", ")
        )));
        if preview.truncated {
            card = card.child(
                Label::new("Row limit reached — unloaded rows are unknown, not absent.").text_color(cx.theme().warning),
            );
        }
        if preview.key_columns.is_empty() {
            card =
                card.child(Label::new("Choose at least one key column before saving.").text_color(cx.theme().danger));
        } else if key_valid {
            card = card.child(Label::new("Key validated: non-NULL and unique.").text_color(cx.theme().success));
        } else if issues.is_empty() {
            // Not a per-row problem: the key names a column this CSV doesn't have.
            card = card.child(
                Label::new(format!(
                    "Key column(s) not found among this file's columns: {}",
                    preview.key_columns.join(", ")
                ))
                .text_color(cx.theme().danger),
            );
        } else {
            for issue in &issues {
                let text = match issue {
                    super::model::KeyIssue::Duplicate { key, row_indexes } => {
                        format!("Duplicate key '{key}' on rows {row_indexes:?}.")
                    }
                    super::model::KeyIssue::Null { row_index } => format!("NULL key on row {row_index}."),
                };
                card = card.child(keyed_label(text).text_color(cx.theme().danger));
            }
            card = card.child(
                Label::new("Saving is blocked until the key is unique and non-NULL on every row.")
                    .text_color(cx.theme().danger),
            );
        }
        card.child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("snapshot-save")
                        .primary()
                        .label("Save snapshot locally")
                        .disabled(!key_valid)
                        .on_click(cx.listener(|this, _, window, cx| this.confirm_import(window, cx))),
                )
                .child(
                    Button::new("snapshot-cancel-import")
                        .ghost()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_import(cx))),
                ),
        )
    }

    fn render_snapshot_list(&self, cx: &mut Context<Self>) -> Div {
        let mut list = section("Choose test snapshots");
        if self.snapshots.is_empty() {
            return list.child(
                Empty::new().header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new()
                                .with_variant(EmptyMediaVariant::Icon)
                                .child(Icon::new(LucideIcon::Camera)),
                        )
                        .title(EmptyTitle::new().child("No snapshots yet"))
                        .description(
                            EmptyDescription::new().child("Import a CSV export above to save your first snapshot."),
                        ),
                ),
            );
        }
        if let (Some(expected), Some(actual)) = (&self.expected, &self.actual) {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Tag::success().xsmall().child(format!("Expected · {}", expected.name)))
                    .child(Tag::secondary().xsmall().child(format!("Actual · {}", actual.name)))
                    .child(
                        Button::new("snapshot-swap")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::ArrowLeftRight)
                            .label("Swap")
                            .on_click(cx.listener(|this, _, _, cx| this.swap(cx))),
                    ),
            );
        }
        for (index, meta) in self.snapshots.clone().into_iter().enumerate() {
            list = list.child(scoped(
                ("snapshot-row", index),
                self.render_snapshot_row(index, &meta, cx),
            ));
        }
        list
    }

    fn render_snapshot_row(&self, index: usize, meta: &SnapshotMeta, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .p_2()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .child(render_snapshot_row_info(index, meta, cx))
            .child(self.render_snapshot_row_actions(index, meta, cx))
    }

    fn render_snapshot_row_actions(&self, index: usize, meta: &SnapshotMeta, cx: &mut Context<Self>) -> Div {
        let is_expected = self.expected_path.as_ref() == Some(&meta.path);
        let is_actual = self.actual_path.as_ref() == Some(&meta.path);
        let path_for_expected = meta.path.clone();
        let path_for_actual = meta.path.clone();
        let path_for_delete = meta.path.clone();
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new(("snapshot-pick-expected", index))
                    .small()
                    .selected(is_expected)
                    .label("Expected")
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(path_for_expected.clone(), true, cx))),
            )
            .child(
                Button::new(("snapshot-pick-actual", index))
                    .small()
                    .selected(is_actual)
                    .label("Actual")
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(path_for_actual.clone(), false, cx))),
            )
            .child(
                Button::new(("snapshot-delete", index))
                    .ghost()
                    .small()
                    .icon(LucideIcon::Trash)
                    .on_click(cx.listener(move |this, _, _, cx| this.delete(path_for_delete.clone(), cx))),
            )
    }

    fn render_preflight(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(preflight) = self.preflight.clone() else {
            return section("Comparison preflight").child(Label::new("Choose Expected and Actual snapshots first."));
        };
        let mut body = section("Comparison preflight");
        if preflight.is_blocked() {
            for (index, blocker) in preflight.blockers.iter().enumerate() {
                let label = keyed_label(blocker.clone()).text_color(cx.theme().danger);
                body = body.child(scoped(("snapshot-blocker", index), label));
            }
        } else {
            body = body.child(
                Label::new("Key validated on both sides — ready for a keyed comparison.")
                    .text_color(cx.theme().success),
            );
        }
        for (index, warning) in preflight.warnings.iter().enumerate() {
            let label = keyed_label(warning.clone()).text_color(cx.theme().warning);
            body = body.child(scoped(("snapshot-warning", index), label));
        }
        body = body.child(Label::new(format!(
            "Shared columns compared: {}",
            preflight.shared_columns.join(", ")
        )));
        body.child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("snapshot-back-to-library")
                        .ghost()
                        .label("Back / refine")
                        .on_click(cx.listener(|this, _, _, cx| this.back_to_library(cx))),
                )
                .child(
                    Button::new("snapshot-continue-compare")
                        .primary()
                        .label("Compare observed rows")
                        .disabled(preflight.is_blocked())
                        .on_click(cx.listener(|this, _, _, cx| this.continue_to_compare(cx))),
                ),
        )
    }

    fn render_compare(&mut self, cx: &mut Context<Self>) -> Div {
        let counts = |state: RowDiffState| self.diffs.iter().filter(|d| d.state == state).count();
        let mut filter_row = div().flex().flex_wrap().items_center().gap_2().child(filter_button(
            0,
            "All",
            None,
            self.diff_filter,
            self.diffs.len(),
            cx,
        ));
        for (index, state) in RowDiffState::ALL.into_iter().enumerate() {
            filter_row = filter_row.child(filter_button(
                index + 1,
                state.label(),
                Some(state),
                self.diff_filter,
                counts(state),
                cx,
            ));
        }
        let mut body = section("Compare test results").child(filter_row);
        let filtered: Vec<(usize, super::diff::RowDiff)> = self
            .diffs
            .iter()
            .enumerate()
            .filter(|(_, row)| self.diff_filter.is_none_or(|f| row.state == f))
            .map(|(i, row)| (i, row.clone()))
            .collect();
        if filtered.is_empty() {
            body = body.child(Label::new("No rows match this filter.").text_color(cx.theme().muted_foreground));
        }
        for (index, row) in &filtered {
            body = body.child(self.render_diff_row(*index, row, cx));
        }
        body = body.child(self.render_evidence_panel(cx));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Button::new("snapshot-back-to-preflight")
                    .ghost()
                    .small()
                    .label("Back to preflight")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.step = Step::Preflight;
                        cx.notify();
                    })),
            )
            .child(body)
    }

    fn render_diff_row(&self, index: usize, row: &super::diff::RowDiff, cx: &mut Context<Self>) -> impl IntoElement {
        let (label, color) = match row.state {
            RowDiffState::Changed => ("Changed", cx.theme().warning),
            RowDiffState::OnlyExpected => ("Only Expected", cx.theme().danger),
            RowDiffState::OnlyActual => ("Only Actual", cx.theme().danger),
            RowDiffState::Matched => ("Matched", cx.theme().success),
        };
        let selected = self.selected_row == Some(index);
        let mut card = div()
            .id(("snapshot-diff-row", index))
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .rounded(cx.theme().radius)
            .on_click(cx.listener(move |this, _, _, cx| this.select_row(index, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Tag::secondary().xsmall().child(label))
                    .child(Label::new(format!("Key · {}", row.key.replace('\u{1f}', " | "))).text_color(color)),
            );
        if selected {
            let mut seen_columns: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
            for field in &row.fields {
                if row.state == RowDiffState::Matched && !field.changed {
                    continue;
                }
                let occurrence = seen_columns.entry(field.column.as_str()).or_insert(0);
                let scope_id = diff_field_scope_id(&field.column, *occurrence);
                *occurrence += 1;
                let text = format!(
                    "{} · expected {} · actual {}",
                    field.column,
                    display_cell(&field.expected),
                    display_cell(&field.actual)
                );
                let color = if field.changed {
                    cx.theme().warning
                } else {
                    cx.theme().muted_foreground
                };
                card = card.child(scoped(scope_id, keyed_label(text).text_color(color)));
            }
        }
        card
    }

    fn render_evidence_panel(&self, cx: &mut Context<Self>) -> Div {
        let (Some(expected), Some(_actual), Some(preflight)) = (&self.expected, &self.actual, &self.preflight) else {
            return div();
        };
        // Key columns must be unmaskable too — the evidence key is redacted
        // by default just like any other field (see `evidence::mask_key`),
        // and with no checkbox for it a user could never reveal it.
        let mut columns: Vec<String> = preflight
            .shared_columns
            .iter()
            .chain(expected.key_columns.iter())
            .cloned()
            .collect();
        columns.sort();
        columns.dedup();
        let mut body = GroupBox::new()
            .outline()
            .title("Review test evidence")
            .child(
                Label::new(
                    "Every field below is masked by default. Check a field to include it unmasked in the export.",
                )
                .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(columns.into_iter().enumerate().map(|(i, column)| {
                        let checked = self.unmasked_columns.contains(&column);
                        let for_toggle = column.clone();
                        Checkbox::new(("snapshot-unmask", i))
                            .label(column)
                            .checked(checked)
                            .on_change(cx.listener(move |this, _, _, cx| this.toggle_unmask(for_toggle.clone(), cx)))
                    })),
            )
            .child(
                Checkbox::new("snapshot-include-matched")
                    .label("Include matched rows in evidence")
                    .checked(self.include_matched_in_evidence)
                    .on_change(cx.listener(|this, _, _, cx| this.toggle_include_matched(cx))),
            );
        if let Some(note) = &self.tester_note {
            body = body.child(div().w_full().child(Input::new(note)));
        }
        body = body.child(
            Button::new("snapshot-export-evidence")
                .primary()
                .label("Export locally")
                .on_click(cx.listener(|this, _, _, cx| this.export_evidence(cx))),
        );
        match &self.export_result {
            Some(Ok(path)) => {
                body = body.child(Label::new(format!("Saved · {}", path.display())).text_color(cx.theme().success))
            }
            Some(Err(error)) => body = body.child(Label::new(error.clone()).text_color(cx.theme().danger)),
            None => {}
        }
        div().w_full().child(body)
    }
}

fn render_snapshot_row_info(index: usize, meta: &SnapshotMeta, cx: &Context<SnapshotComparePanel>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .min_w(tokens::zero())
        .child(
            Label::new(meta.name.clone())
                .id(("snapshot-name", index))
                .font_semibold(),
        )
        .child(
            Label::new(format!(
                "{} · {} rows{} · key ({}){}",
                meta.source_label,
                meta.row_count,
                if meta.truncated { " (truncated)" } else { "" },
                meta.key_columns.join(", "),
                if meta.key_valid { "" } else { " · KEY INVALID" }
            ))
            .text_color(if meta.key_valid {
                cx.theme().muted_foreground
            } else {
                cx.theme().danger
            }),
        )
}

fn display_cell(value: &Option<String>) -> String {
    match value {
        None => "NULL".to_owned(),
        Some(text) if text.is_empty() => "\"\" (empty)".to_owned(),
        Some(text) => text.clone(),
    }
}

fn filter_button(
    index: usize,
    label: &'static str,
    state: Option<RowDiffState>,
    selected: Option<RowDiffState>,
    count: usize,
    cx: &mut Context<SnapshotComparePanel>,
) -> Button {
    let is_selected = selected == state;
    let button = Button::new(("snapshot-diff-filter", index))
        .small()
        .label(format!("{label} · {count}"));
    let button = if is_selected {
        button.secondary()
    } else {
        button.ghost()
    };
    button.on_click(cx.listener(move |this, _, _, cx| this.set_diff_filter(state, cx)))
}

fn diff_field_scope_id(column: &str, occurrence: usize) -> gpui_kit::ElementId {
    let key = if occurrence == 0 {
        column.to_owned()
    } else {
        format!("{column}#{occurrence}")
    };
    (gpui_kit::ElementId::from("snapshot-diff-field"), key).into()
}

#[cfg(test)]
#[path = "tests/view_tests.rs"]
mod tests;
