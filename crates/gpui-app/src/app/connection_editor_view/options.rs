//! Options tab: labelling, schema filters and the defaults every connection runs with.

use super::parts::button_label;
use crate::app::theme::surface_lowest;
use db_pro_core::domain::history::SidebarTableNameFilter;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::Button, input::Input, label::Label, ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::InteractiveElement as _;
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use crate::app::{tokens, MigrationShell};
use crate::connection_editor::{default_port_for_driver, ConnectionEditor, FieldKey};

use super::parts::{card, card_title, field, labeled};

const METADATA_KEYS: [FieldKey; 5] = [
    FieldKey::Group,
    FieldKey::Tags,
    FieldKey::CloudPreset,
    FieldKey::CloudSnippet,
    FieldKey::CloudGuidance,
];

impl MigrationShell {
    pub(super) fn render_options_tab(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_defaults_card(editor, cx))
            .child(self.render_schema_card(editor, cx))
            .child(self.render_metadata_card(editor, cx))
            .into_any_element()
    }

    fn render_metadata_card(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let favorite = self.render_favorite(editor, cx);
        let mut view = card(cx).child(card_title(
            LucideIcon::SlidersHorizontal,
            cx.theme().info,
            "Organisation",
            Some(favorite),
            cx,
        ));
        let [group, tags, cloud @ ..] = METADATA_KEYS;
        view = view.child(
            div()
                .flex()
                .gap_3()
                .children(field(editor, group, cx).map(|field| field.flex_1()))
                .children(field(editor, tags, cx).map(|field| field.flex_1())),
        );
        for key in cloud {
            view = view.children(field(editor, key, cx));
        }
        view.into_any_element()
    }

    fn render_schema_card(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let pattern_input = |state| {
            Input::new(state)
                .h_9()
                .rounded(cx.theme().radius_lg)
                .bg(surface_lowest(cx.theme()))
                .text_size(tokens::welcome_caption())
                .into_any_element()
        };
        let include = pattern_input(&editor.schema_include_input);
        let exclude = pattern_input(&editor.schema_exclude_input);
        card(cx)
            .child(card_title(
                LucideIcon::Workflow,
                cx.theme().warning,
                "Schema Discovery",
                None,
                cx,
            ))
            .child(labeled("Include name patterns (comma separated)", include, cx))
            .child(labeled("Exclude name patterns (comma separated)", exclude, cx))
            .child(div().flex().child(self.render_apply_schema_filter(editor, cx)))
            .into_any_element()
    }

    fn render_apply_schema_filter(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let editing_id = editor.editing_id.clone();
        let include = editor.schema_include_input.clone();
        let exclude = editor.schema_exclude_input.clone();
        let label = if editing_id.is_some() {
            "Apply schema filter"
        } else {
            "Save the connection first"
        };
        Button::new("save-schema-filter")
            .outline()
            .small()
            .h_7()
            .bg(cx.theme().secondary)
            .child(button_label(label))
            .disabled(editing_id.is_none())
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(id) = editing_id.clone() else {
                    return;
                };
                let filter = SidebarTableNameFilter {
                    include: split_csv(&include.read(cx).value()),
                    exclude: split_csv(&exclude.read(cx).value()),
                };
                this.save_table_filters(id, filter, cx);
                this.feedback
                    .notify_success("Schema filter updated", "Updated Explorer table filters.");
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_defaults_card(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let port = default_port_for_driver(editor.template.driver);
        let port = if port.is_empty() { "Local / URI" } else { port };
        card(cx)
            .child(card_title(
                LucideIcon::SlidersHorizontal,
                cx.theme().muted_foreground,
                "Connection & Session Options",
                None,
                cx,
            ))
            .child(default_row("Query timeout", "30s (runtime default)", cx))
            .child(default_row("Default max rows", "5,000 rows", cx))
            .child(default_row("Destructive statements", "Confirmation enforced", cx))
            .child(default_row("Driver runtime", "Native Rust async driver (bundled)", cx))
            .child(default_row("Default port", port, cx))
            .into_any_element()
    }
}

fn default_row(label: &'static str, value: &str, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .id(label)
        .flex()
        .justify_between()
        .text_size(tokens::welcome_caption())
        .child(Label::new(label).text_color(cx.theme().muted_foreground))
        .child(Label::new(value.to_owned()))
        .into_any_element()
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .map(str::to_owned)
        .collect()
}
