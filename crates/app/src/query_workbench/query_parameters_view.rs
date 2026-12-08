//! Query bind-parameter panel rendering and in-memory value editing.
use super::*;
use egui::RichText;

pub(super) struct QueryParametersContext<'a> {
    pub(super) theme: DbProTheme,
    pub(super) session: &'a mut QuerySessionState,
    pub(super) supports_parameters: bool,
    /// Active connection driver. Discovery follows it (`?` is not a placeholder on PostgreSQL or SQL Server).
    pub(super) driver: &'a str,
}

pub(super) fn panel_height(available_height: f32, parameter_count: usize) -> f32 {
    if parameter_count == 0 {
        return 0.0;
    }
    (80.0 + parameter_count as f32 * 72.0).min(available_height.max(0.0) * 0.4)
}

pub(super) fn draw_parameters_panel(context: &mut QueryParametersContext<'_>, ui: &mut egui::Ui) {
    let params = crate::query::discover_sql_parameters_for_driver(context.session.active_text(), context.driver);
    if params.is_empty() {
        return;
    }

    let parameter_count = params.len();
    let document_index = context.session.active_document_index;
    ui.add_space(SPACE_XS);
    ui.horizontal(|ui| {
        ui.colored_label(context.theme.accent, format!("Parameters · {parameter_count}"));
        if !context.supports_parameters {
            ui.label(
                RichText::new("provider does not advertise bindings yet")
                    .small()
                    .color(context.theme.warning),
            );
        }
    });

    for parameter in params {
        draw_parameter_row(context.theme, context.session, document_index, &parameter, ui);
    }

    ui.label(
        RichText::new("Values stay in-memory for this document; secret values are never persisted with drafts.")
            .small()
            .color(context.theme.text_muted),
    );
}

fn draw_parameter_row(
    theme: DbProTheme,
    session: &mut QuerySessionState,
    document_index: usize,
    parameter: &crate::query::DiscoveredParameter,
    ui: &mut egui::Ui,
) {
    let mut value = session
        .documents
        .get(document_index)
        .and_then(|document| document.parameter_values.get(&parameter.name).cloned())
        .unwrap_or_default();
    let mut is_secret = session
        .documents
        .get(document_index)
        .is_some_and(|document| document.parameter_secrets.contains(&parameter.name));
    let mut value_changed = false;
    let mut secret_changed = false;
    let kind = match parameter.kind {
        crate::query::ParameterKind::Numbered => "numbered",
        crate::query::ParameterKind::Named => "named",
        crate::query::ParameterKind::Positional => "positional",
    };
    let draw_label = |ui: &mut egui::Ui| {
        ui.label(
            RichText::new(format!("{} ({kind})", parameter.name))
                .small()
                .color(theme.text_secondary),
        );
    };
    if crate::components::width_tier(ui.available_width()) == crate::components::WidthTier::Compact {
        ui.vertical(|ui| {
            draw_label(ui);
            let input_width = ui.available_width();
            let response = crate::components::input::Input::new(
                &mut value,
                format!("Value for {}", parameter.name),
                theme,
            )
            .width(input_width)
            .password(is_secret)
            .show(ui);
            value_changed = response.changed();
            secret_changed = Checkbox::new(&mut is_secret, "secret", theme).show(ui).changed();
        });
    } else {
        ui.horizontal(|ui| {
            draw_label(ui);
            let response = crate::components::input::Input::new(
                &mut value,
                format!("Value for {}", parameter.name),
                theme,
            )
            .width(180.0)
            .password(is_secret)
            .show(ui);
            value_changed = response.changed();
            secret_changed = Checkbox::new(&mut is_secret, "secret", theme).show(ui).changed();
        });
    }
    if let Some(document) = session.documents.get_mut(document_index) {
        // An untouched field must stay absent. A present key is filled, so writing
        // "" here would bind an empty string instead of failing closed.
        if value_changed {
            document.parameter_values.insert(parameter.name.clone(), value);
        }
        if secret_changed {
            if is_secret {
                document.parameter_secrets.insert(parameter.name.clone());
            } else {
                document.parameter_secrets.remove(&parameter.name);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/query_parameters_view_tests.rs"]
mod tests;

