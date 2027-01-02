use db_pro_core::domain::object_mutation::ObjectAction;
use db_pro_core::domain::rls::RlsPolicy;
use db_pro_protocol::UiCommand;
use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Entity, Window};

use super::rls_plan::{plan_drop_policy, plan_policy, plan_table_rls, PolicyPreviewRequest, TableRlsPreviewRequest};
use super::SecurityPanel;

impl SecurityPanel {
    pub(super) fn preview_table_rls(&mut self, force: bool, enable: bool, cx: &mut Context<Self>) {
        let schema = Self::input_value(&self.rls_schema, cx);
        let table = Self::input_value(&self.rls_table, cx);
        let action = match (force, enable) {
            (false, true) => "ENABLE ROW LEVEL SECURITY",
            (false, false) => "DISABLE ROW LEVEL SECURITY",
            (true, true) => "FORCE ROW LEVEL SECURITY",
            (true, false) => "NO FORCE ROW LEVEL SECURITY",
        };
        match plan_table_rls(TableRlsPreviewRequest {
            schema: &schema,
            table: &table,
            force,
            enable,
        }) {
            Ok(sql) => self.set_rls_preview(sql, format!("{action} on {}.{}", schema.trim(), table.trim()), cx),
            Err(error) => self.reject_rls_preview(error, cx),
        }
    }

    pub(super) fn preview_rls_policy(&mut self, action: ObjectAction, cx: &mut Context<Self>) {
        let schema = Self::input_value(&self.rls_schema, cx);
        let table = Self::input_value(&self.rls_table, cx);
        let name = Self::input_value(&self.rls_policy_name, cx);
        let command = Self::input_value(&self.rls_command, cx);
        let roles = Self::input_value(&self.rls_roles, cx);
        let using_expr = Self::input_value(&self.rls_using, cx);
        let with_check = Self::input_value(&self.rls_with_check, cx);
        match plan_policy(PolicyPreviewRequest {
            action,
            schema: &schema,
            table: &table,
            name: &name,
            command: &command,
            roles_csv: &roles,
            using_expr: &using_expr,
            with_check_expr: &with_check,
            restrictive: self.rls_restrictive,
        }) {
            Ok(sql) => self.set_rls_preview(
                sql,
                format!(
                    "{} POLICY {} on {}.{}",
                    if action == ObjectAction::Create {
                        "CREATE"
                    } else {
                        "ALTER"
                    },
                    name.trim(),
                    schema.trim(),
                    table.trim(),
                ),
                cx,
            ),
            Err(error) => self.reject_rls_preview(error, cx),
        }
    }

    /// `schema` and `table` come from the inspected state the policy row was listed from; the
    /// inputs may have been retyped since.
    pub(super) fn preview_drop_rls_policy(
        &mut self,
        schema: &str,
        table: &str,
        policy_name: &str,
        cx: &mut Context<Self>,
    ) {
        match drop_policy_preview(schema, table, policy_name) {
            Ok((sql, summary)) => self.set_rls_preview(sql, summary, cx),
            Err(error) => self.reject_rls_preview(error, cx),
        }
    }

    pub(super) fn load_policy_for_edit(&mut self, policy: RlsPolicy, window: &mut Window, cx: &mut Context<Self>) {
        Self::set_input_value(&self.rls_policy_name, policy.name, window, cx);
        Self::set_input_value(&self.rls_command, policy.command, window, cx);
        Self::set_input_value(&self.rls_roles, policy.roles.join(", "), window, cx);
        Self::set_input_value(&self.rls_using, policy.using_expr.unwrap_or_default(), window, cx);
        Self::set_input_value(
            &self.rls_with_check,
            policy.with_check_expr.unwrap_or_default(),
            window,
            cx,
        );
        self.rls_restrictive = !policy.permissive;
        self.notice = Some("Policy loaded into the editor. Preview ALTER before applying it.".to_owned());
        cx.notify();
    }

    pub(super) fn apply_rls_preview(&mut self, cx: &mut Context<Self>) {
        if self.mutation_busy() {
            return;
        }
        if !self.rls_confirm_apply {
            self.error = Some("Confirm the exact RLS preview before applying it.".to_owned());
            cx.notify();
            return;
        }
        let sql = self.rls_preview_sql.trim().to_owned();
        if sql.is_empty() {
            self.error = Some("Preview an RLS mutation before applying it.".to_owned());
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        self.send_mutation(
            request_id,
            UiCommand::ExecuteDdl {
                request_id,
                connection_id: self.connection.id.clone(),
                sql,
            },
        );
        cx.notify();
    }

    pub(super) fn complete_rls_mutation(&mut self, cx: &mut Context<Self>) {
        self.action_request = None;
        self.rls_preview_sql.clear();
        self.rls_preview_target = None;
        self.rls_confirm_apply = false;
        if self.inspect_rls_preserving_notice(cx, true) {
            self.notice = Some("RLS mutation applied.".to_owned());
        }
    }

    fn set_rls_preview(&mut self, sql: String, target: String, cx: &mut Context<Self>) {
        self.rls_preview_sql = sql;
        self.rls_preview_target = Some(target);
        self.rls_confirm_apply = false;
        self.error = None;
        self.notice = None;
        cx.notify();
    }

    fn reject_rls_preview(&mut self, error: String, cx: &mut Context<Self>) {
        self.rls_preview_sql.clear();
        self.rls_preview_target = None;
        self.rls_confirm_apply = false;
        self.error = Some(error);
        cx.notify();
    }

    fn set_input_value(input: &Option<Entity<InputState>>, value: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = input {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }
}

fn drop_policy_preview(schema: &str, table: &str, policy_name: &str) -> Result<(String, String), String> {
    let sql = plan_drop_policy(schema, table, policy_name).map_err(|error| error.to_string())?;
    Ok((sql, format!("DROP POLICY {policy_name} on {schema}.{table}")))
}

#[cfg(test)]
#[path = "tests/rls_actions_tests.rs"]
mod tests;
