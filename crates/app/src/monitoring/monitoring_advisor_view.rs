//! Monitoring previews never submit SQL to the query worker.
use super::*;
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::index_advisor::{AdvisorReport, Cleanup, Recommendation};
use db_pro_core::domain::monitoring::{format_bytes_exact, AdvisorTarget};
use db_pro_ui::components::badge::Badge;

pub(super) fn draw(
    ui: &mut egui::Ui,
    theme: DbProTheme,
    driver: &str,
    state: &mut MonitoringState,
) -> Option<AdvisorTarget> {
    let (label, target) = match DriverType::from_name(driver) {
        Some(DriverType::Postgres) => ("Inspect indexes", AdvisorTarget::Inventory),
        Some(DriverType::SQLite) => ("Review latest SELECT", AdvisorTarget::LatestSqliteSelect),
        _ => return None,
    };
    ui.add_space(SPACE_MD);
    section_label(ui, "INDEX ADVISOR", theme);
    ui.add_space(SPACE_SM);
    let mut request = None;
    Card::new(theme).frame().show(ui, |ui| {
        ui.set_max_width(ui.available_width());
        let pending = state.advisor_started.is_some();
        ui.horizontal_wrapped(|ui| {
            if Button::new(theme)
                .text(label)
                .size(ButtonSize::Sm)
                .loading(pending)
                .enabled(!pending)
                .show(ui)
                .clicked()
            {
                request = Some(target);
            }
            let notice = if pending {
                "Reading plan and indexes…"
            } else {
                "Preview only · No SQL changes"
            };
            ui.label(RichText::new(notice).small().color(theme.text_muted));
        });
        if let Some(report) = &state.advisor {
            draw_report(ui, theme, report, &mut state.drop_review);
        } else if !pending && target == AdvisorTarget::Inventory {
            ui.label(
                RichText::new("Choose Review indexes under a top query to check its plan.").color(theme.text_secondary),
            );
        }
    });
    request
}

fn draw_report(ui: &mut egui::Ui, theme: DbProTheme, report: &AdvisorReport, review: &mut Option<usize>) {
    ui.add_space(SPACE_SM);
    if let Some(error) = &report.error {
        ui.label(RichText::new(error).color(theme.warning));
        return;
    }
    if !report.fingerprint.is_empty() {
        let short = report.fingerprint.chars().take(180).collect::<String>();
        ui.label(RichText::new(short).monospace().small().color(theme.text_secondary));
    }
    for finding in report.findings.iter().take(12) {
        ui.label(RichText::new(finding).color(theme.text_secondary));
    }
    if report.recommendations.is_empty() && report.cleanup.is_empty() {
        ui.label(RichText::new("No index changes suggested.").color(theme.text_muted));
    }
    for proposal in &report.recommendations {
        draw_proposal(ui, theme, proposal);
    }
    if !report.cleanup.is_empty() {
        ui.add_space(SPACE_SM);
        section_label(ui, "CLEANUP REVIEW", theme);
        ui.label(
            RichText::new("Check the statistics window and dependent queries before dropping an index.")
                .color(theme.warning),
        );
        for (index, item) in report.cleanup.iter().enumerate() {
            let selected = *review == Some(index);
            if draw_cleanup(ui, theme, item, selected) {
                *review = (!selected).then_some(index);
            }
        }
    }
}

fn draw_proposal(ui: &mut egui::Ui, theme: DbProTheme, proposal: &Recommendation) {
    ui.add_space(SPACE_SM);
    let impact = &proposal.evaluation;
    if let (Some(before), Some(after), Some(pct)) = (impact.before, impact.after, impact.cost_reduction_pct) {
        Badge::new("HypoPG", theme).show(ui);
        let change = if pct < 0. { "increase" } else { "reduction" };
        let label = format!("Cost {before:.1} → {after:.1} · {:.1}% {change}", pct.abs());
        ui.label(RichText::new(label).small().color(theme.text_secondary));
    } else {
        Badge::new("Heuristic · Low confidence", theme).show(ui);
    }
    ui.label(RichText::new(&proposal.ddl).monospace().color(theme.text_primary));
}

fn draw_cleanup(ui: &mut egui::Ui, theme: DbProTheme, item: &Cleanup, selected: bool) -> bool {
    ui.add_space(SPACE_SM);
    ui.label(
        RichText::new(format!(
            "{}.{} · {}",
            item.schema,
            item.name,
            format_bytes_exact(item.bytes)
        ))
        .strong()
        .color(theme.text_primary),
    );
    ui.label(
        RichText::new(item.reasons.join(" · "))
            .small()
            .color(theme.text_secondary),
    );
    let label = if selected {
        "Hide preview"
    } else {
        "Review destructive DROP"
    };
    let clicked = Button::new(theme)
        .text(label)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Secondary)
        .show(ui)
        .clicked();
    if selected {
        match item.drop_preview(selected) {
            Ok(ddl) => {
                ui.label(RichText::new(ddl).monospace().color(theme.warning));
            }
            Err(error) => {
                ui.label(RichText::new(error.to_string()).color(theme.warning));
            }
        }
    }
    clicked
}

#[cfg(test)]
#[path = "tests/monitoring_advisor_view_tests.rs"]
mod tests;
