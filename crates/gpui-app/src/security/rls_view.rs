use db_pro_core::domain::object_mutation::ObjectAction;
use db_pro_core::domain::rls::RlsPolicy;
use db_pro_protocol::UiCommand;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _,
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
        let section = section("Row-level security".to_owned());
        if !self.supports_security() {
            return section
                .child(muted(
                    format!(
                        "Row-level security inspection and mutation are PostgreSQL-only. {} connections are not supported.",
                        self.connection.driver,
                    ),
                    cx,
                ))
                .into_any_element();
        }

        let mut form = div().flex().flex_wrap().items_end().gap_2();
        if let Some(input) = &self.rls_schema {
            form = form.child(div().w(px(140.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_table {
            form = form.child(div().w(px(180.)).child(Input::new(input)));
        }
        let mut content = section.child(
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
            ),
        );

        if self.rls_request.is_some() {
            return content
                .child(muted("Loading row-level security state…".to_owned(), cx))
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
        content = content.child(muted(
            format!(
                "{}.{} · enabled={} · forced={} · {} policy(ies)",
                state.schema,
                state.table,
                state.rls_enabled,
                state.rls_forced,
                state.policies.len(),
            ),
            cx,
        ));
        content = content.child(self.render_table_mutation_buttons(cx));
        if state.policies.is_empty() {
            content = content.child(muted(
                "No row-level security policies are attached to this table.".to_owned(),
                cx,
            ));
        } else {
            for policy in &state.policies {
                content = content.child(render_policy(policy, self.mutation_busy(), cx));
            }
        }
        content.child(self.render_policy_editor(cx)).into_any_element()
    }

    fn render_table_mutation_buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("security-preview-enable-rls")
                    .secondary()
                    .label("Enable RLS")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(false, true, cx))),
            )
            .child(
                Button::new("security-preview-disable-rls")
                    .secondary()
                    .label("Disable RLS")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(false, false, cx))),
            )
            .child(
                Button::new("security-preview-force-rls")
                    .secondary()
                    .label("Force RLS")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(true, true, cx))),
            )
            .child(
                Button::new("security-preview-no-force-rls")
                    .secondary()
                    .label("No Force")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.preview_table_rls(true, false, cx))),
            )
            .into_any_element()
    }

    fn render_policy_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut editor = section("Policy editor".to_owned()).child(muted(
            "Create or alter a policy only after previewing the exact generated SQL.".to_owned(),
            cx,
        ));
        let mut first_row = div().flex().flex_wrap().items_end().gap_2();
        if let Some(input) = &self.rls_policy_name {
            first_row = first_row.child(div().w(px(180.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_command {
            first_row = first_row.child(div().w(px(210.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_roles {
            first_row = first_row.child(div().w(px(220.)).child(Input::new(input)));
        }
        editor = editor.child(first_row);
        let mut second_row = div().flex().flex_wrap().items_end().gap_2();
        if let Some(input) = &self.rls_using {
            second_row = second_row.child(div().w(px(280.)).child(Input::new(input)));
        }
        if let Some(input) = &self.rls_with_check {
            second_row = second_row.child(div().w(px(280.)).child(Input::new(input)));
        }
        editor = editor.child(second_row).child(
            Checkbox::new("security-rls-restrictive")
                .label("Restrictive policy")
                .checked(self.rls_restrictive)
                .on_change(cx.listener(|this, value, _, cx| {
                    this.rls_restrictive = *value;
                    cx.notify();
                })),
        );
        editor
            .child(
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
                            .label("Preview ALTER POLICY")
                            .disabled(self.mutation_busy())
                            .on_click(cx.listener(|this, _, _, cx| this.preview_rls_policy(ObjectAction::Alter, cx))),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_rls_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rls_preview_sql.trim().is_empty() {
            return div().into_any_element();
        }
        let target = self
            .rls_preview_target
            .clone()
            .unwrap_or_else(|| "Unknown RLS target".to_owned());
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p_3()
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new("Review exact RLS SQL before applying it").text_color(cx.theme().warning))
            .child(muted(format!("Target: {target}"), cx))
            .child(
                div()
                    .max_h(px(168.))
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scrollbar()
                    .child(Label::new(self.rls_preview_sql.clone()).text_color(cx.theme().foreground)),
            )
            .child(
                Checkbox::new("security-rls-confirm-apply")
                    .label("I understand this exact SQL changes row visibility immediately")
                    .checked(self.rls_confirm_apply)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.rls_confirm_apply = *value;
                        cx.notify();
                    })),
            );
        let apply = Button::new("security-apply-rls-preview")
            .danger()
            .label(if self.action_request.is_some() {
                "Applying…"
            } else {
                "Apply preview SQL"
            })
            .disabled(self.mutation_busy() || !self.rls_confirm_apply)
            .on_click(cx.listener(|this, _, _, cx| this.apply_rls_preview(cx)));
        card = card.child(div().flex().gap_2().child(apply));
        card.into_any_element()
    }
}

fn render_policy(policy: &RlsPolicy, mutation_busy: bool, cx: &mut Context<SecurityPanel>) -> AnyElement {
    let roles = if policy.roles.is_empty() {
        "PUBLIC".to_owned()
    } else {
        policy.roles.join(", ")
    };
    let summary = format!(
        "{} · {} · {} · roles[{}]",
        policy.name,
        policy.command,
        if policy.permissive { "PERMISSIVE" } else { "RESTRICTIVE" },
        roles,
    );
    let edit_policy = policy.clone();
    let drop_policy_name = policy.name.clone();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .p_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(Label::new(summary).text_color(cx.theme().foreground))
        .child(muted(
            format!(
                "USING({}) · WITH CHECK({})",
                policy.using_expr.as_deref().unwrap_or("—"),
                policy.with_check_expr.as_deref().unwrap_or("—"),
            ),
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(
                    Button::new(format!("security-edit-policy-{}", policy.name))
                        .secondary()
                        .label("Edit")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.load_policy_for_edit(edit_policy.clone(), window, cx)
                        })),
                )
                .child(
                    Button::new(format!("security-preview-drop-policy-{}", policy.name))
                        .danger()
                        .label("Drop policy…")
                        .disabled(mutation_busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.preview_drop_rls_policy(drop_policy_name.clone(), cx)
                        })),
                ),
        )
        .into_any_element()
}
