use crate::app::tokens;
use crate::ui::scoped;
use db_pro_core::domain::object_mutation::ObjectAction;
use db_pro_core::domain::rls::{RlsPolicy, TableRlsState};
use db_pro_protocol::UiCommand;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    group_box::GroupBox,
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::view::{muted, section};
use super::SecurityPanel;

impl SecurityPanel {
    pub(super) fn inspect_rls(&mut self, cx: &mut Context<Self>) {
        self.inspect_rls_preserving_notice(cx, false);
    }

    pub(super) fn inspect_rls_preserving_notice(&mut self, cx: &mut Context<Self>, preserve_notice: bool) -> bool {
        if self.rls_request.is_some() {
            return false;
        }
        let schema = Self::input_value(&self.rls_schema, cx).trim().to_owned();
        let table = Self::input_value(&self.rls_table, cx).trim().to_owned();
        if schema.is_empty() || table.is_empty() {
            self.error = Some("Schema and table are required for RLS inspect.".to_owned());
            cx.notify();
            return false;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::ListTableRls {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
            table,
        };
        if !self.dispatch(command) {
            cx.notify();
            return false;
        }
        self.rls_request = Some(request_id);
        self.rls_state = None;
        if !preserve_notice {
            self.notice = None;
        }
        cx.notify();
        true
    }

    pub(super) fn render_rls(&self, cx: &mut Context<Self>) -> AnyElement {
        let group = section("Row-level security".to_owned());
        if !self.supports_security() {
            let msg = format!(
                "Row-level security inspection and mutation are PostgreSQL-only. {} connections are not supported.",
                self.connection.driver,
            );
            return group
                .child(Alert::info("security-rls-unsupported", msg).small())
                .into_any_element();
        }
        let mut content = group.child(self.render_rls_inspect_form(cx));
        if self.rls_request.is_some() {
            return content
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Spinner::new().xsmall().color(cx.theme().primary))
                        .child(muted("Loading row-level security state…".to_owned(), cx)),
                )
                .into_any_element();
        }
        let Some(state) = &self.rls_state else {
            return content
                .child(muted(
                    "Enter a schema and table, then inspect them to list RLS state and policies.".to_owned(),
                    cx,
                ))
                .into_any_element();
        };
        content = self.append_rls_state(content, state, cx);
        content.child(self.render_policy_editor(cx)).into_any_element()
    }

    fn render_rls_inspect_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut form = div().flex().flex_wrap().items_center().gap_2();
        if let Some(input) = &self.rls_schema {
            form = form.child(div().w(px(140.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_table {
            form = form.child(div().w(px(180.)).child(Input::new(input)));
        }
        form.child(
            Button::new("security-inspect-rls")
                .secondary()
                .label(if self.rls_request.is_some() {
                    "Inspecting…"
                } else {
                    "Inspect RLS"
                })
                .disabled(self.rls_request.is_some())
                .on_click(cx.listener(|this, _, _, cx| this.inspect_rls(cx))),
        )
        .into_any_element()
    }

    fn append_rls_state(&self, mut content: GroupBox, state: &TableRlsState, cx: &mut Context<Self>) -> GroupBox {
        let enabled_tag = if state.rls_enabled {
            Tag::success().outline().xsmall().child("RLS enabled")
        } else {
            Tag::secondary().outline().xsmall().child("RLS disabled")
        };
        let forced_tag = if state.rls_forced {
            Tag::warning().outline().xsmall().child("Forced")
        } else {
            Tag::secondary().outline().xsmall().child("Not forced")
        };
        content = content
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(Label::new(format!("{}.{}", state.schema, state.table)))
                    .child(enabled_tag)
                    .child(forced_tag)
                    .child(muted(format!("{} policy(ies)", state.policies.len()), cx)),
            )
            .child(self.render_table_mutation_buttons(cx));
        if state.policies.is_empty() {
            return content.child(muted(
                "No row-level security policies are attached to this table.".to_owned(),
                cx,
            ));
        }
        for (index, policy) in state.policies.iter().enumerate() {
            content = content.child(scoped(
                ("rls-policy", index),
                render_policy(state, policy, self.mutation_busy(), cx),
            ));
        }
        content
    }

    fn render_table_mutation_buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_1p5()
            .child(
                Button::new("security-preview-enable-rls")
                    .secondary()
                    .small()
                    .label("Enable RLS")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(false, true, cx))),
            )
            .child(
                Button::new("security-preview-disable-rls")
                    .secondary()
                    .small()
                    .label("Disable RLS")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(false, false, cx))),
            )
            .child(
                Button::new("security-preview-force-rls")
                    .secondary()
                    .small()
                    .label("Force RLS")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(true, true, cx))),
            )
            .child(
                Button::new("security-preview-no-force-rls")
                    .secondary()
                    .small()
                    .label("No Force")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(true, false, cx))),
            )
            .into_any_element()
    }

    fn render_policy_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut first_row = div().flex().flex_wrap().items_center().gap_2();
        if let Some(input) = &self.rls_policy_name {
            first_row = first_row.child(div().w(px(180.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_command {
            first_row = first_row.child(div().w(px(210.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_roles {
            first_row = first_row.child(div().w(px(220.)).child(Input::new(input)));
        }
        let mut second_row = div().flex().flex_wrap().items_center().gap_2();
        if let Some(input) = &self.rls_using {
            second_row = second_row.child(div().w(px(260.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_with_check {
            second_row = second_row.child(div().w(px(260.)).child(Input::new(input)));
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(cx.theme().table_row_border)
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .child(Label::new("Policy editor")),
            )
            .child(muted(
                "Create or alter a policy only after previewing the exact generated SQL.".to_owned(),
                cx,
            ))
            .child(first_row)
            .child(second_row)
            .child(
                Checkbox::new("security-rls-restrictive")
                    .label("Restrictive policy")
                    .checked(self.rls_restrictive)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.rls_restrictive = *value;
                        cx.notify();
                    })),
            )
            .child(self.render_policy_editor_actions(cx))
            .into_any_element()
    }

    fn render_policy_editor_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("security-preview-create-policy")
                    .primary()
                    .label("Preview CREATE POLICY")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_rls_policy(ObjectAction::Create, cx))),
            )
            .child(
                Button::new("security-preview-alter-policy")
                    .secondary()
                    .small()
                    .label("Preview ALTER POLICY")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_rls_policy(ObjectAction::Alter, cx))),
            )
            .into_any_element()
    }

    pub(super) fn render_rls_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.rls_preview_sql.trim().is_empty() {
            return None;
        }
        let target = self
            .rls_preview_target
            .clone()
            .unwrap_or_else(|| "Unknown RLS target".to_owned());
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p_3()
                .rounded(cx.theme().radius_lg)
                .border_1()
                .border_color(cx.theme().warning)
                .bg(cx.theme().colors.table)
                .child(Alert::warning("security-rls-preview-warn", "Review exact RLS SQL before applying it").small())
                .child(muted(format!("Target: {target}"), cx))
                .child(rls_sql_box(&self.rls_preview_sql, cx))
                .child(self.render_rls_preview_controls(cx))
                .into_any_element(),
        )
    }

    fn render_rls_preview_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Checkbox::new("security-rls-confirm-apply")
                    .label("I understand this exact SQL changes row visibility immediately")
                    .checked(self.rls_confirm_apply)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.rls_confirm_apply = *value;
                        cx.notify();
                    })),
            )
            .child(
                div().flex().gap_2().child(
                    Button::new("security-apply-rls-preview")
                        .danger()
                        .label(if self.action_request.is_some() {
                            "Applying…"
                        } else {
                            "Apply preview SQL"
                        })
                        .disabled(self.mutation_busy() || !self.rls_confirm_apply)
                        .on_click(cx.listener(|this, _, _, cx| this.apply_rls_preview(cx))),
                ),
            )
            .into_any_element()
    }
}

fn rls_sql_box(sql: &str, cx: &Context<SecurityPanel>) -> AnyElement {
    div()
        .max_h(px(168.))
        .w_full()
        .p_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .overflow_y_scrollbar()
        .font_family("monospace")
        .text_size(tokens::text_caption())
        .child(Label::new(sql.to_owned()).text_color(cx.theme().foreground))
        .into_any_element()
}

fn render_policy(
    state: &TableRlsState,
    policy: &RlsPolicy,
    mutation_busy: bool,
    cx: &mut Context<SecurityPanel>,
) -> AnyElement {
    let roles = if policy.roles.is_empty() {
        "PUBLIC".to_owned()
    } else {
        policy.roles.join(", ")
    };
    let mode_tag = if policy.permissive {
        Tag::info().outline().xsmall().child("PERMISSIVE")
    } else {
        Tag::warning().outline().xsmall().child("RESTRICTIVE")
    };
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .w_full()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().table_row_border)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(Label::new(policy.name.clone()))
                .child(Tag::secondary().outline().xsmall().child(policy.command.clone()))
                .child(mode_tag)
                .child(muted(format!("roles: {roles}"), cx)),
        )
        .child(div().font_family("monospace").child(muted(
            format!(
                "USING({}) · WITH CHECK({})",
                policy.using_expr.as_deref().unwrap_or("—"),
                policy.with_check_expr.as_deref().unwrap_or("—"),
            ),
            cx,
        )))
        .child(render_policy_actions(state, policy, mutation_busy, cx))
        .into_any_element()
}

fn render_policy_actions(
    state: &TableRlsState,
    policy: &RlsPolicy,
    mutation_busy: bool,
    cx: &mut Context<SecurityPanel>,
) -> AnyElement {
    let edit_policy = policy.clone();
    let drop_policy_name = policy.name.clone();
    let (schema, table) = (state.schema.clone(), state.table.clone());
    div()
        .flex()
        .flex_wrap()
        .gap_1p5()
        .child(
            Button::new(format!("security-edit-policy-{}", policy.name))
                .secondary()
                .small()
                .label("Edit")
                .on_click(
                    cx.listener(move |this, _, window, cx| this.load_policy_for_edit(edit_policy.clone(), window, cx)),
                ),
        )
        .child(
            Button::new(format!("security-preview-drop-policy-{}", policy.name))
                .danger()
                .small()
                .label("Drop policy…")
                .disabled(mutation_busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.preview_drop_rls_policy(&schema, &table, &drop_policy_name, cx)
                })),
        )
        .into_any_element()
}
