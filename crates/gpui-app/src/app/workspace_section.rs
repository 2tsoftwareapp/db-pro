//! Which surface of the active connection workspace is shown.

use gpui_kit::component::label::Label;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window};

use super::i18n::tr;
use super::workspace::ConnectionWorkspace;
use super::MigrationShell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkspaceSection {
    Query,
    Builder,
    Files,
    Agent,
    Monitoring,
    Security,
    Server,
    Objects,
    Backup,
    Compare,
    Snapshots,
    Data,
    Tasks,
    TestCheck,
    Settings,
}

impl WorkspaceSection {
    pub(crate) const ALL: [Self; 15] = [
        Self::Query,
        Self::Builder,
        Self::Files,
        Self::Agent,
        Self::Monitoring,
        Self::Security,
        Self::Server,
        Self::Objects,
        Self::Backup,
        Self::Compare,
        Self::Snapshots,
        Self::Data,
        Self::Tasks,
        Self::TestCheck,
        Self::Settings,
    ];

    pub(crate) fn localized_label(self) -> String {
        match self {
            Self::Query => tr("gpui.section_query"),
            Self::Builder => tr("gpui.section_builder"),
            Self::Files => tr("gpui.section_files"),
            Self::Agent => tr("gpui.section_agent"),
            Self::Monitoring => tr("gpui.section_monitoring"),
            Self::Security => tr("gpui.section_security"),
            Self::Server => tr("gpui.section_server"),
            Self::Objects => tr("gpui.section_objects"),
            Self::Backup => tr("gpui.section_backup"),
            Self::Compare => tr("gpui.section_compare"),
            Self::Snapshots => tr("gpui.section_snapshots"),
            Self::Data => tr("gpui.section_data"),
            Self::Tasks => tr("gpui.section_tasks"),
            Self::TestCheck => tr("gpui.section_test_check"),
            Self::Settings => tr("gpui.section_settings"),
        }
    }
}

impl MigrationShell {
    pub(super) fn show_section(&mut self, section: WorkspaceSection, cx: &mut Context<Self>) {
        let Some(connection_id) = self.active_workspace_id.clone() else {
            return;
        };
        let Some(workspace) = self
            .workspaces
            .iter_mut()
            .find(|workspace| workspace.connection.id == connection_id)
        else {
            return;
        };
        workspace.section = section;
        // A refused close was about the moment it was asked; do not keep showing it.
        self.workspace_close_error = None;
        self.workspace_close_blocked = None;
        if workspace.mongodb.is_some() && !matches!(section, WorkspaceSection::Query | WorkspaceSection::Settings) {
            cx.notify();
            return;
        }
        match section {
            WorkspaceSection::Query | WorkspaceSection::Tasks => {}
            WorkspaceSection::Builder => workspace.builder.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Files => workspace.files.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Settings => {
                if let Some(panel) = &workspace.settings {
                    panel.update(cx, |panel, cx| panel.ensure_loaded(cx));
                }
            }
            WorkspaceSection::Agent => workspace.agent.update(cx, |panel, cx| {
                panel.ensure_loaded(cx);
                panel.sync_document(cx);
            }),
            WorkspaceSection::Monitoring => workspace.monitoring.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Security => workspace.security.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Server => workspace.server.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Objects => workspace.objects.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Backup => workspace.backup.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Compare => workspace.compare.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Snapshots => workspace.snapshots.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::Data => workspace.data.update(cx, |panel, cx| panel.ensure_loaded(cx)),
            WorkspaceSection::TestCheck => workspace.test_check.update(cx, |panel, cx| panel.ensure_loaded(cx)),
        }
        cx.notify();
    }
}

impl MigrationShell {
    /// Panels hand over SQL as a new editor tab; nothing is executed.
    pub(super) fn take_handed_sql(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for workspace in &mut self.workspaces {
            if let Some((path, sql)) = workspace.files.update(cx, |panel, _| panel.take_sql()) {
                workspace
                    .query
                    .update(cx, |query, cx| query.open_sql_file(&path, &sql, window, cx));
                workspace.section = WorkspaceSection::Query;
                continue;
            }
            let sql = workspace
                .builder
                .update(cx, |panel, _| panel.take_sql())
                .or_else(|| workspace.compare.update(cx, |panel, _| panel.take_sql()))
                .or_else(|| workspace.data.update(cx, |panel, _| panel.take_sql()));
            let Some(sql) = sql else {
                continue;
            };
            workspace.query.update(cx, |query, cx| query.open_sql(&sql, window, cx));
            workspace.section = WorkspaceSection::Query;
        }
    }
}

pub(super) fn render_section_body(workspace: &ConnectionWorkspace) -> AnyElement {
    let body = div().flex().flex_col().flex_1().min_h(px(0.));
    if workspace.mongodb.is_some() && !matches!(workspace.section, WorkspaceSection::Query | WorkspaceSection::Settings)
    {
        return body
            .child(Label::new(
                "This SQL workspace is unavailable for MongoDB. Use Query for collections and documents.",
            ))
            .into_any_element();
    }
    match workspace.section {
        WorkspaceSection::Query => workspace.mongodb.clone().map_or_else(
            || workspace.query.clone().into_any_element(),
            |mongodb| mongodb.into_any_element(),
        ),
        WorkspaceSection::Builder => body.child(workspace.builder.clone()).into_any_element(),
        WorkspaceSection::Files => body.child(workspace.files.clone()).into_any_element(),
        WorkspaceSection::Settings => body.children(workspace.settings.clone()).into_any_element(),
        WorkspaceSection::Agent => body.child(workspace.agent.clone()).into_any_element(),
        WorkspaceSection::Monitoring => body.child(workspace.monitoring.clone()).into_any_element(),
        WorkspaceSection::Security => body.child(workspace.security.clone()).into_any_element(),
        WorkspaceSection::Server => body.child(workspace.server.clone()).into_any_element(),
        WorkspaceSection::Objects => body.child(workspace.objects.clone()).into_any_element(),
        WorkspaceSection::Backup => body.child(workspace.backup.clone()).into_any_element(),
        WorkspaceSection::Compare => body.child(workspace.compare.clone()).into_any_element(),
        WorkspaceSection::Snapshots => body.child(workspace.snapshots.clone()).into_any_element(),
        WorkspaceSection::Data => body.child(workspace.data.clone()).into_any_element(),
        WorkspaceSection::Tasks => body.child(workspace.tasks.clone()).into_any_element(),
        WorkspaceSection::TestCheck => body.child(workspace.test_check.clone()).into_any_element(),
    }
}
