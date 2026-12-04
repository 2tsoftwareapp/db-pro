use db_pro_core::domain::rls::RlsPolicy;
use db_pro_protocol::UiCommand;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::SecurityPanel;
use super::view::{muted, section};

impl SecurityPanel {
    pub(super) fn inspect_rls(&mut self, cx: &mut Context<Self>) {
        if self.rls_request.is_some() {
            return;
        }
        let schema = Self::input_value(&self.rls_schema, cx).trim().to_owned();
        let table = Self::input_value(&self.rls_table, cx).trim().to_owned();
        if schema.is_empty() || table.is_empty() {
            self.error = Some("Schema and table are required for RLS inspect.".to_owned());
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::ListTableRls {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
            table,
        };
        if self.dispatch(command) {
            self.rls_request = Some(request_id);
            self.rls_state = None;
            self.notice = None;
        }
        cx.notify();
    }

    pub(super) fn render_rls(&self, cx: &mut Context<Self>) -> AnyElement {
        let section = section("Row-level security".to_owned());
        if !self.supports_security() {
            return section
                .child(muted(
                    format!(
                        "Row-level security inspection is PostgreSQL-only. {} connections are not supported.",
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
        if state.policies.is_empty() {
            content = content.child(muted(
                "No row-level security policies are attached to this table.".to_owned(),
                cx,
            ));
        } else {
            for policy in &state.policies {
                content = content.child(render_policy(policy, cx));
            }
        }
        content.into_any_element()
    }
}

fn render_policy(policy: &RlsPolicy, cx: &Context<SecurityPanel>) -> AnyElement {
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
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .p_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(Label::new(summary))
        .child(muted(
            format!(
                "USING({}) · WITH CHECK({})",
                policy.using_expr.as_deref().unwrap_or("—"),
                policy.with_check_expr.as_deref().unwrap_or("—"),
            ),
            cx,
        ))
        .into_any_element()
}
