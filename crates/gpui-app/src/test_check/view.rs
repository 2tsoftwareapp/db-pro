use crate::ui::keyed_label;
use crate::ui::scoped;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants as _},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::{Input, Textarea},
    label::Label,
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::InteractiveElement as _;
use gpui_kit::SharedString;
use gpui_kit::{div, AnyElement, App, Context, Div, IntoElement, ParentElement as _, Render, Styled as _, Window};

use crate::app::tokens;

use super::evaluate::CheckOutcomeKind;
use super::model::TestCheck;
use super::{connection_label, PreflightState, Screen, TestCheckPanel};

#[track_caller]
fn section(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_2()
        .w_full()
        .min_w(tokens::flex_min_cross_axis())
        .child(
            div()
                .text_size(tokens::text_body())
                .font_semibold()
                .child(Label::new(title)),
        )
}

#[track_caller]
fn code_block(text: impl Into<String>, cx: &App) -> impl IntoElement {
    div()
        .w_full()
        .min_w(tokens::flex_min_cross_axis())
        .p_2p5()
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .overflow_y_scrollbar()
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::text_caption())
        .child(Label::new(text.into()))
}

impl Render for TestCheckPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        if let Some(mut draft) = self.draft.take() {
            draft.sync_parameters(window, cx);
            self.draft = Some(draft);
        }
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_w(tokens::flex_min_cross_axis())
            .min_h(tokens::flex_min_cross_axis())
            .p_3()
            .gap_3();
        if let Some(error) = &self.store_error {
            root = root.child(Alert::error("test-check-store-error", error.clone()).small());
        }
        root.child(
            div()
                .flex_1()
                .min_w(tokens::flex_min_cross_axis())
                .min_h(tokens::flex_min_cross_axis())
                .child(match self.screen {
                    Screen::List => self.render_list(cx),
                    Screen::Edit => self.render_edit(window, cx),
                    Screen::Preflight => self.render_preflight(cx),
                    Screen::Outcome => self.render_outcome(cx),
                    Screen::Evidence => self.render_evidence(cx),
                }),
        )
    }
}

fn parameter_summary(check: &TestCheck) -> String {
    if check.parameters.is_empty() {
        "No placeholders".to_owned()
    } else {
        check
            .parameters
            .iter()
            .map(|parameter| {
                format!(
                    "{} {} ({})",
                    parameter.token,
                    parameter.name,
                    parameter.param_type.label()
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

fn preflight_inputs(check: &TestCheck, preflight: &PreflightState, cx: &App) -> Div {
    if check.parameters.is_empty() {
        return div().child(Label::new("No runtime inputs required.").text_color(cx.theme().muted_foreground));
    }
    let mut rows = div().flex().flex_col().gap_2().w_full();
    for parameter in &check.parameters {
        let Some(input) = preflight.inputs.get(&parameter.token) else {
            continue;
        };
        let label = format!(
            "{} {} ({})",
            parameter.token,
            parameter.name,
            parameter.param_type.label()
        );
        rows = rows.child(labeled_input(&label, input));
    }
    rows
}

fn render_check_card(check: &TestCheck, cx: &mut Context<TestCheckPanel>) -> impl IntoElement {
    let (id_run, id_edit, id_delete) = (check.id.clone(), check.id.clone(), check.id.clone());
    GroupBox::new().outline().title(check.name.clone()).child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Label::new(parameter_summary(check)).text_color(cx.theme().muted_foreground))
            .child(
                Label::new(format!(
                    "Assertion: {} {} {}",
                    check.assertion.expected_column,
                    check.assertion.condition.label(),
                    check.assertion.expected_value
                ))
                .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new((gpui_kit::ElementId::from("test-check-run"), check.id.clone()))
                            .primary()
                            .label("Run")
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.open_preflight(id_run.clone(), window, cx)),
                            ),
                    )
                    .child(
                        Button::new((gpui_kit::ElementId::from("test-check-edit"), check.id.clone()))
                            .secondary()
                            .label("Edit")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_edit_check(id_edit.clone(), window, cx)
                            })),
                    )
                    .child(
                        Button::new((gpui_kit::ElementId::from("test-check-delete"), check.id.clone()))
                            .ghost()
                            .label("Delete")
                            .on_click(cx.listener(move |this, _, _, cx| this.delete_check(id_delete.clone(), cx))),
                    ),
            ),
    )
}

impl TestCheckPanel {
    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let root = section("Test Check")
            .child(
                Label::new("Reusable, locally-saved assertions you run against this connection.")
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                Button::new("test-check-new")
                    .primary()
                    .label("New check")
                    .on_click(cx.listener(|this, _, window, cx| this.open_new_check(window, cx))),
            );
        if self.store.checks.is_empty() {
            return root
                .child(Label::new("No saved checks yet.").text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        let mut list = div().flex().flex_col().gap_2().w_full();
        for (index, check) in self.store.checks.iter().enumerate() {
            list = list.child(scoped(("test-check", index), render_check_card(check, cx)));
        }
        root.child(list).into_any_element()
    }

    fn render_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(draft) = &self.draft else {
            return div().into_any_element();
        };
        let title = if draft.id.is_some() { "Edit check" } else { "New check" };
        let mut group = section(title)
            .child(
                Label::new(
                    "SQL is saved locally as placeholders only ($1, $2, …) — never a runtime value or credential.",
                )
                .text_color(cx.theme().muted_foreground),
            )
            .child(labeled_input("Check name", &draft.name))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(Label::new("Parameterized SQL ($1, $2, …)"))
                    .child(div().w_full().child(Textarea::new(&draft.sql))),
            )
            .child(self.render_edit_parameters(cx))
            .child(self.render_edit_assertion(cx));
        if let Some(error) = &self.draft.as_ref().and_then(|draft| draft.error.clone()) {
            group = group.child(Alert::error("test-check-draft-error", error.clone()).small());
        }
        let _ = window;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(group)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("test-check-save")
                            .primary()
                            .label("Save locally")
                            .on_click(cx.listener(|this, _, window, cx| this.save_draft(window, cx))),
                    )
                    .child(
                        Button::new("test-check-cancel")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_draft(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_edit_parameters(&self, cx: &mut Context<Self>) -> Div {
        let Some(draft) = &self.draft else { return div() };
        if draft.parameters.is_empty() {
            return div().child(
                Label::new("No `$1`/`$2` placeholders detected in the SQL yet.")
                    .text_color(cx.theme().muted_foreground),
            );
        }
        let mut rows = div().flex().flex_col().gap_2().w_full();
        for parameter in &draft.parameters {
            let Some(input) = draft.parameter_inputs.get(&parameter.token) else {
                continue;
            };
            let token = parameter.token.clone();
            let type_label = parameter.param_type.label();
            rows = rows.child(
                div()
                    .id(SharedString::from(token.clone()))
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(
                        div()
                            .min_w(tokens::flex_min_cross_axis())
                            .child(Label::new(parameter.token.clone()).text_color(cx.theme().muted_foreground)),
                    )
                    .child(labeled_input("Parameter name", input))
                    .child(
                        Button::new((gpui_kit::ElementId::from("test-check-param-type"), token.clone()))
                            .secondary()
                            .small()
                            .label(type_label)
                            .on_click(cx.listener(move |this, _, _, cx| this.cycle_parameter_type(&token, cx))),
                    ),
            );
        }
        rows
    }

    fn render_edit_assertion(&self, cx: &mut Context<Self>) -> Div {
        let Some(draft) = &self.draft else { return div() };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .mt_2()
                    .text_size(tokens::text_body())
                    .font_semibold()
                    .child(Label::new("Assertion (single row, single column)")),
            )
            .child(labeled_input("Expected column name", &draft.assertion_column))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(
                        Button::new("test-check-assertion-type")
                            .secondary()
                            .small()
                            .label(draft.assertion_type.label())
                            .on_click(cx.listener(|this, _, _, cx| this.cycle_assertion_type(cx))),
                    )
                    .child(
                        Button::new("test-check-assertion-condition")
                            .secondary()
                            .small()
                            .label(draft.assertion_condition.label())
                            .on_click(cx.listener(|this, _, _, cx| this.cycle_assertion_condition(cx))),
                    )
                    .child(labeled_input("Expected value", &draft.assertion_expected)),
            )
    }

    fn render_preflight(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(check) = self.selected_check().cloned() else {
            return div().into_any_element();
        };
        let Some(preflight) = &self.preflight else {
            return div().into_any_element();
        };
        let running = self.run_request.is_some();
        let mut group = section("Run Test Check — Preflight")
            .child(
                Label::new(format!("Target: {}", connection_label(&self.connection)))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                Alert::warning(
                    "test-check-preflight-note",
                    "Runtime values below are bound for this run only and are never persisted.",
                )
                .small(),
            )
            .child(code_block(check.sql.clone(), cx))
            .child(preflight_inputs(&check, preflight, cx));
        if let Some(error) = &preflight.error {
            group = group.child(Alert::error("test-check-preflight-error", error.clone()).small());
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(group)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("test-check-run-once")
                            .primary()
                            .label(if running { "Running…" } else { "Run once" })
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| this.run_once(cx))),
                    )
                    .child(
                        Button::new("test-check-back-to-list")
                            .secondary()
                            .label("Back")
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.preflight = None;
                                this.screen = Screen::List;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_outcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some((outcome, target_label, _executed_at)) = &self.outcome else {
            return div().into_any_element();
        };
        let (tag, alert): (AnyElement, AnyElement) = match outcome.kind {
            CheckOutcomeKind::Pass => (
                Tag::success().outline().small().child("PASS").into_any_element(),
                Alert::success("test-check-outcome", outcome.reason.clone())
                    .small()
                    .into_any_element(),
            ),
            CheckOutcomeKind::Fail => (
                Tag::danger().outline().small().child("FAIL").into_any_element(),
                Alert::error("test-check-outcome", outcome.reason.clone())
                    .small()
                    .into_any_element(),
            ),
            CheckOutcomeKind::NotEvaluated => (
                Tag::warning()
                    .outline()
                    .small()
                    .child("NOT EVALUATED")
                    .into_any_element(),
                Alert::warning("test-check-outcome", outcome.reason.clone())
                    .small()
                    .into_any_element(),
            ),
        };
        let group = section("Test Check Result").child(tag).child(alert).child(
            Label::new(format!("Target: {target_label} · {} ms", outcome.elapsed_ms))
                .text_color(cx.theme().muted_foreground),
        );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(group)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("test-check-return-preflight")
                            .secondary()
                            .label("Return to preflight")
                            .on_click(cx.listener(|this, _, _, cx| this.back_to_preflight(cx))),
                    )
                    .child(
                        Button::new("test-check-open-evidence")
                            .primary()
                            .label("Local evidence preview")
                            .on_click(cx.listener(|this, _, _, cx| this.open_evidence(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_evidence_toggles(&self, cx: &mut Context<Self>) -> Div {
        let sections = self.evidence_sections;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(evidence_toggle(
                "Outcome & observed value",
                sections.outcome,
                cx,
                |this, cx| {
                    this.evidence_sections.outcome = !this.evidence_sections.outcome;
                    cx.notify();
                },
            ))
            .child(evidence_toggle(
                "Assertion contract",
                sections.assertion_contract,
                cx,
                |this, cx| {
                    this.evidence_sections.assertion_contract = !this.evidence_sections.assertion_contract;
                    cx.notify();
                },
            ))
            .child(evidence_toggle(
                "Execution context",
                sections.execution_context,
                cx,
                |this, cx| {
                    this.evidence_sections.execution_context = !this.evidence_sections.execution_context;
                    cx.notify();
                },
            ))
            .child(evidence_toggle(
                "Parameter names & types",
                sections.parameter_types,
                cx,
                |this, cx| {
                    this.evidence_sections.parameter_types = !this.evidence_sections.parameter_types;
                    cx.notify();
                },
            ))
            .child(evidence_toggle(
                "SQL (placeholders only)",
                sections.sql,
                cx,
                |this, cx| {
                    this.evidence_sections.sql = !this.evidence_sections.sql;
                    cx.notify();
                },
            ))
    }

    fn render_evidence(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(json) = self.evidence_json() else {
            return div().into_any_element();
        };
        let mut group = section("Preview Local Check Evidence")
            .child(
                Alert::warning(
                    "test-check-evidence-note",
                    "Credentials, the connection DSN, and runtime bind values are always excluded.",
                )
                .small(),
            )
            .child(self.render_evidence_toggles(cx))
            .child(code_block(json, cx));
        if let Some(notice) = &self.evidence_notice {
            group = group.child(Alert::success("test-check-evidence-notice", notice.clone()).small());
        }
        if let Some(error) = &self.evidence_error {
            group = group.child(Alert::error("test-check-evidence-error", error.clone()).small());
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(group)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("test-check-back-to-outcome")
                            .secondary()
                            .label("Back")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.screen = Screen::Outcome;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("test-check-save-evidence")
                            .primary()
                            .label(if self.evidence_saving {
                                "Saving…"
                            } else {
                                "Save locally"
                            })
                            .disabled(self.evidence_saving)
                            .on_click(cx.listener(|this, _, _, cx| this.save_evidence(cx))),
                    ),
            )
            .into_any_element()
    }

    fn cycle_parameter_type(&mut self, token: &str, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.draft {
            if let Some(parameter) = draft.parameters.iter_mut().find(|parameter| parameter.token == token) {
                parameter.param_type = parameter.param_type.next();
            }
        }
        cx.notify();
    }

    fn cycle_assertion_type(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.draft {
            draft.assertion_type = draft.assertion_type.next();
        }
        cx.notify();
    }

    fn cycle_assertion_condition(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.draft {
            draft.assertion_condition = draft.assertion_condition.next();
        }
        cx.notify();
    }
}

fn evidence_toggle(
    label: &'static str,
    included: bool,
    cx: &mut Context<TestCheckPanel>,
    on_toggle: impl Fn(&mut TestCheckPanel, &mut Context<TestCheckPanel>) + 'static,
) -> Div {
    div().flex().items_center().gap_2().child(
        Button::new((gpui_kit::ElementId::from("test-check-evidence-toggle"), label))
            .small()
            .selected(included)
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| on_toggle(this, cx))),
    )
}

#[track_caller]
fn labeled_input(label: &str, state: &gpui_kit::Entity<gpui_kit::component::input::InputState>) -> Div {
    div()
        .w(tokens::routine_arg_input_width())
        .flex()
        .flex_col()
        .gap_1()
        .child(keyed_label(label.to_owned()))
        .child(Input::new(state))
}
