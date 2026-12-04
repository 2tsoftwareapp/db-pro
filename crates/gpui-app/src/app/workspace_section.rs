//! Which surface of the active connection workspace is shown.

use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window};

use super::workspace::ConnectionWorkspace;
use super::MigrationShell;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WorkspaceSection {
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
    Data,
    Tasks,
    Settings,
}

impl WorkspaceSection {
    pub(super) const ALL: [Self; 13] = [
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
        Self::Data,
        Self::Tasks,
        Self::Settings,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Query => "Query",
            Self::Builder => "Builder",
            Self::Files => "Files",
            Self::Agent => "Agent",
            Self::Monitoring => "Monitoring",
            Self::Security => "Security",
            Self::Server => "Server",
            Self::Objects => "Objects",
            Self::Backup => "Backup",
            Self::Compare => "Compare",
            Self::Data => "Data",
            Self::Tasks => "Tasks",
            Self::Settings => "Settings",
        }
    }
}

impl MigrationShell {
    pub(super) fn render_section_switcher(&self, active: WorkspaceSection, cx: &mut Context<Self>) -> AnyElement {
        let selected = WorkspaceSection::ALL
            .iter()
            .position(|section| *section == active)
            .unwrap_or_default();
        TabBar::new("workspace-sections")
            .segmented()
            .selected_index(selected)
            .children(
                WorkspaceSection::ALL
                    .iter()
                    .map(|section| Tab::new().label(section.label())),
            )
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(section) = WorkspaceSection::ALL.get(*index) {
                    this.show_section(*section, cx);
                }
            }))
            .into_any_element()
    }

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
            WorkspaceSection::Data => workspace.data.update(cx, |panel, cx| panel.ensure_loaded(cx)),
        }
        cx.notify();
    }
}

impl MigrationShell {
    /// Panels hand over SQL as a new editor tab; nothing is executed.
    pub(super) fn take_handed_sql(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for workspace in &mut self.workspaces {
            let sql = workspace
                .builder
                .update(cx, |panel, _| panel.take_sql())
                .or_else(|| workspace.files.update(cx, |panel, _| panel.take_sql()))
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
    match workspace.section {
        WorkspaceSection::Query => workspace.query.clone().into_any_element(),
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
        WorkspaceSection::Data => body.child(workspace.data.clone()).into_any_element(),
        WorkspaceSection::Tasks => body.child(workspace.tasks.clone()).into_any_element(),
    }
}
