use db_pro_core::domain::monitoring::MaintenanceAction;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::sections::muted;
use super::MonitoringPanel;

impl MonitoringPanel {
    pub(super) fn render_maintenance(&self, cx: &mut Context<Self>) -> AnyElement {
        let group = GroupBox::new().outline().title("Maintenance");
        if !self.supports_maintenance() {
            let msg = format!(
                "VACUUM/ANALYZE maintenance is supported for PostgreSQL and SQLite. {} connections are not supported.",
                self.connection.driver,
            );
            return group
                .child(Alert::warning("monitoring-maint-unsupported", msg).small())
                .into_any_element();
        }

        let mut controls = div().flex().flex_wrap().items_center().gap_2();
        if let Some(input) = &self.maintenance_schema {
            controls = controls.child(div().w(px(170.)).child(Input::new(input)));
        }
        if let Some(input) = &self.maintenance_table {
            controls = controls.child(div().w(px(190.)).child(Input::new(input)));
        }
        let busy = self.action_request.is_some();
        for (action, key) in [
            (MaintenanceAction::Analyze, "analyze"),
            (MaintenanceAction::Vacuum, "vacuum"),
            (MaintenanceAction::VacuumAnalyze, "vacuum-analyze"),
        ] {
            controls = controls.child(
                Button::new(format!("monitoring-maintenance-{key}"))
                    .secondary()
                    .small()
                    .label(action.as_label())
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.request_maintenance(action, cx))),
            );
        }

        let hint = "Enter both schema and table for a table target, or leave both empty for the whole database. \
             SQLite table targets support ANALYZE only.";
        group
            .child(muted(hint.to_owned(), cx))
            .child(controls)
            .into_any_element()
    }
}
