use db_pro_core::domain::event_trigger::{EventTriggerInfo, EventTriggerInventory};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::view::{muted, render_object_row, section, shown_total_hint};
use super::DbObjectsPanel;

const EVENT_TRIGGER_ROW_CAP: usize = 50;
const ALTER_MODES: [(&str, &str); 4] = [
    ("enable", "Enable"),
    ("disable", "Disable"),
    ("replica", "Replica"),
    ("always", "Always"),
];

impl DbObjectsPanel {
    pub(super) fn render_event_triggers(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_3();
        match &self.event_trigger_inventory {
            None if self.event_trigger_request.is_some() => {
                body = body.child(
                    section("Event triggers".to_owned()).child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Spinner::new().xsmall().color(cx.theme().primary))
                            .child(muted("Loading event triggers…".to_owned(), cx)),
                    ),
                );
            }
            None => {
                body = body.child(section("Event triggers".to_owned()).child(muted(
                    "No event trigger inventory. Use Refresh to load it.".to_owned(),
                    cx,
                )));
            }
            Some(inventory) => {
                body = body
                    .child(render_event_trigger_status(inventory, cx))
                    .child(self.render_event_trigger_rows(inventory, cx));
            }
        }
        body.child(self.render_create_event_trigger(cx)).into_any_element()
    }

    fn render_event_trigger_rows(&self, inventory: &EventTriggerInventory, cx: &mut Context<Self>) -> AnyElement {
        let mut group = section(format!("Event triggers · {}", inventory.triggers.len()));
        if let Some(hint) = shown_total_hint(EVENT_TRIGGER_ROW_CAP, inventory.triggers.len()) {
            group = group.child(muted(hint, cx));
        }
        if inventory.triggers.is_empty() {
            return group
                .child(muted("No event triggers defined.".to_owned(), cx))
                .into_any_element();
        }
        for trigger in inventory.triggers.iter().take(EVENT_TRIGGER_ROW_CAP) {
            group = group.child(self.render_event_trigger_row(trigger, cx));
        }
        group.into_any_element()
    }

    fn render_event_trigger_row(&self, trigger: &EventTriggerInfo, cx: &mut Context<Self>) -> AnyElement {
        let metadata = format!(
            "function {} · owner {}{}",
            trigger.function_signature,
            trigger.owner.as_deref().unwrap_or("—"),
            if trigger.tags.is_empty() {
                String::new()
            } else {
                format!(" · tags {}", trigger.tags.join(", "))
            },
        );
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(Label::new(trigger.name.clone()))
            .child(Tag::secondary().outline().xsmall().child(trigger.event.clone()))
            .child(Tag::info().outline().xsmall().child(trigger.enabled_label.clone()))
            .into_any_element();
        render_object_row(header, metadata, self.render_trigger_actions(trigger, cx), cx)
    }

    fn render_trigger_actions(&self, trigger: &EventTriggerInfo, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().flex_wrap().items_center().gap_1p5();
        for (mode, label) in ALTER_MODES {
            let name = trigger.name.clone();
            row = row.child(
                Button::new(format!("db-objects-alter-trigger-{mode}-{}", trigger.name))
                    .secondary()
                    .small()
                    .label(label)
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_alter_event_trigger(name.clone(), mode, cx);
                    })),
            );
        }
        let name = trigger.name.clone();
        row.child(
            Button::new(format!("db-objects-drop-trigger-{}", trigger.name))
                .danger()
                .small()
                .label("Drop…")
                .disabled(self.mutation_busy())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.request_drop_event_trigger(name.clone(), cx);
                })),
        )
        .into_any_element()
    }

    fn render_create_event_trigger(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut first_row = div().flex().items_center().gap_2().flex_wrap();
        if let Some(input) = &self.trigger_name {
            first_row = first_row.child(div().w(px(190.)).child(Input::new(input)));
        }
        if let Some(input) = &self.trigger_event {
            first_row = first_row.child(div().w(px(180.)).child(Input::new(input)));
        }
        let mut second_row = div().flex().items_center().gap_2().flex_wrap();
        if let Some(input) = &self.trigger_function {
            second_row = second_row.child(div().w(px(220.)).child(Input::new(input)));
        }
        if let Some(input) = &self.trigger_tags {
            second_row = second_row.child(div().w(px(210.)).child(Input::new(input)));
        }
        second_row = second_row.child(
            Button::new("db-objects-create-event-trigger")
                .primary()
                .small()
                .label(if busy { "Working…" } else { "Create trigger…" })
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.prepare_create_event_trigger(cx))),
        );
        let hint = "Events: ddl_command_start, ddl_command_end, sql_drop, table_rewrite. \
             The function must already exist.";
        section("Create event trigger".to_owned())
            .child(muted(hint.to_owned(), cx))
            .child(first_row)
            .child(second_row)
            .into_any_element()
    }
}

fn render_event_trigger_status(inventory: &EventTriggerInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let text = if inventory.message.is_empty() {
        "Database-level DDL hooks loaded. These are not table or row triggers.".to_owned()
    } else {
        inventory.message.clone()
    };
    section("Status".to_owned()).child(muted(text, cx)).into_any_element()
}
