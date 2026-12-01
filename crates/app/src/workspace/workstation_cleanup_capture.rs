//! Deterministic visual fixtures; no database commands are dispatched here.
use super::*;

impl DbProApp {
    pub fn open_workstation_cleanup_for_capture(&mut self, surface: &str, light: bool) -> bool {
        if !matches!(
            surface,
            "welcome-agent"
                | "query-agent"
                | "query-agent-running"
                | "query-agent-destructive-confirmation"
                | "query-agent-destructive-confirmation-cross-tab"
                | "settings-general"
                | "settings-appearance"
                | "settings-advanced"
        ) {
            return false;
        }
        self.open_welcome_workspace_for_capture(light);
        match surface {
            "welcome-agent" => {}
            "query-agent"
            | "query-agent-running"
            | "query-agent-destructive-confirmation"
            | "query-agent-destructive-confirmation-cross-tab" => self.open_query_workspace_for_capture(),
            "settings-general" | "settings-appearance" | "settings-advanced" => {
                self.open_settings_workspace_for_capture();
                self.preferences.section = match surface {
                    "settings-appearance" => settings_model::SettingsSection::Appearance,
                    "settings-advanced" => settings_model::SettingsSection::Advanced,
                    _ => settings_model::SettingsSection::General,
                };
            }
            _ => return false,
        }
        self.preferences.dark_mode = !light;
        self.preferences.settings.appearance.dark_mode = !light;
        self.theme = if light { DbProTheme::light() } else { DbProTheme::dark() };
        self.workspace.agent_open = true;
        self.workspace.sidebar_open = !surface.starts_with("settings-");
        self.agent.provider_label = "Offline draft".to_owned();
        self.agent.provider_detail = "Visual fixture · no provider request is sent".to_owned();
        self.agent.auto_run_read_only = true;
        self.configure_capture_target_metadata(surface);
        self.seed_transient_capture_state(surface);
        true
    }

    fn seed_transient_capture_state(&mut self, surface: &str) {
        if surface == "query-agent-running" {
            self.seed_query_running_for_capture();
        }
        if matches!(
            surface,
            "query-agent-destructive-confirmation" | "query-agent-destructive-confirmation-cross-tab"
        ) {
            self.seed_agent_destructive_confirmation_for_capture();
        }
        if surface == "query-agent-destructive-confirmation-cross-tab" {
            self.new_query_document();
        }
    }

    fn configure_capture_target_metadata(&mut self, surface: &str) {
        if let Some(mut connection) = self.connection.catalog.get(0).cloned() {
            connection.name = "Analytics warehouse · regional customer reporting and operations".to_owned();
            let id = connection.id.clone();
            self.connection.catalog.replace(vec![connection]);
            self.connection.lifecycle.set_active_connection_id(Some(id.clone()));
            if surface.starts_with("query-") {
                self.connection.lifecycle.set_connected(true);
                if let Some(document) = self
                    .query
                    .session
                    .documents
                    .get_mut(self.query.session.active_document_index)
                {
                    document.connection_id = Some(id);
                    document.schema = Some("customer_analytics_reporting_and_operations".to_owned());
                }
            }
        }
        self.schema.explorer.selected_schema = Some("customer_analytics_reporting_and_operations".to_owned());
        self.schema.explorer.selected_table = Some("monthly_customer_retention_and_revenue_summary".to_owned());
    }

    fn seed_query_running_for_capture(&mut self) {
        if let Some(document) = self
            .query
            .session
            .documents
            .get_mut(self.query.session.active_document_index)
        {
            document.execution_state = QueryExecutionState::Running(RequestId(9_000_001));
            document.execution_started_at = Some(std::time::Instant::now());
        }
    }

    fn seed_agent_destructive_confirmation_for_capture(&mut self) {
        let Some(document) = self
            .query
            .session
            .documents
            .get(self.query.session.active_document_index)
        else {
            return;
        };
        let document_id = document.id.clone();
        let document_version = document.buffer.version();
        let connection_id = document.connection_id.clone();
        let schema = document.schema.clone();
        let sql = concat!(
            "DROP TABLE IF EXISTS customer_analytics_reporting_and_operations.",
            "monthly_customer_retention_and_revenue_summary CASCADE;",
            "\n-- irreversible destructive action\n",
            "DROP TABLE IF EXISTS customer_analytics_reporting_and_operations.",
            "legacy_customer_import CASCADE;",
        );
        let run_id = db_pro_core::domain::agent::AgentRunId::new();
        let mut session =
            agent_workflow_state::AgentUiSession::for_document(&document_id, connection_id.clone(), schema.clone());
        session.state = db_pro_core::domain::agent::AgentSessionState::AwaitingConfirmation;
        session.active_run_id = Some(run_id);
        session.pending_confirmation = Some(agent_workflow_state::AgentUiConfirmation {
            run_id,
            call_id: "capture-drop-1".to_owned(),
            kind: db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive,
            preview: None,
            document_id: document_id.clone(),
            document_version,
            connection_id,
            schema,
            sql: Some(sql.to_owned()),
            input_fingerprint: format!("query:{}", sql.trim()),
            request_hash: "9f2c7a64d18b43e0a95c61f27d38e4b19f2c7a64d18b43e0a95c61f27d38e4b1".to_owned(),
        });
        self.agent.sessions.insert(document_id, session);
    }
}

#[cfg(test)]
#[path = "tests/workstation_cleanup_capture_tests.rs"]
mod tests;
