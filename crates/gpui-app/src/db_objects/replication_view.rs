use db_pro_core::domain::replication::{PublicationInfo, ReplicationInventory, SubscriptionInfo};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::DbObjectsPanel;
use super::view::{muted, object_row, section, shown_total_hint};

const REPLICATION_ROW_CAP: usize = 40;

impl DbObjectsPanel {
    pub(super) fn render_replication(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_4();
        match &self.replication_inventory {
            None if self.replication_request.is_some() => {
                body = body.child(
                    section("Logical replication".to_owned())
                        .child(muted("Loading replication inventory…".to_owned(), cx)),
                );
            }
            None => {
                body = body.child(section("Logical replication".to_owned()).child(muted(
                    "No replication inventory. Use Refresh to load it.".to_owned(),
                    cx,
                )));
            }
            Some(inventory) => {
                body = body
                    .child(render_replication_status(inventory, cx))
                    .child(self.render_publications(inventory, cx))
                    .child(self.render_subscriptions(inventory, cx))
                    .child(render_replication_slots(inventory, cx));
            }
        }
        body.child(self.render_create_publication(cx)).into_any_element()
    }

    fn render_publications(&self, inventory: &ReplicationInventory, cx: &mut Context<Self>) -> AnyElement {
        let mut section = section(format!("Publications · {}", inventory.publications.len()));
        if let Some(hint) = shown_total_hint(REPLICATION_ROW_CAP, inventory.publications.len()) {
            section = section.child(muted(hint, cx));
        }
        if inventory.publications.is_empty() {
            return section
                .child(muted("No publications defined.".to_owned(), cx))
                .into_any_element();
        }
        for publication in inventory.publications.iter().take(REPLICATION_ROW_CAP) {
            section = section.child(self.render_publication_row(publication, cx));
        }
        section.into_any_element()
    }

    fn render_publication_row(&self, publication: &PublicationInfo, cx: &mut Context<Self>) -> AnyElement {
        let mut operation_names = Vec::new();
        if publication.insert {
            operation_names.push("insert");
        }
        if publication.update {
            operation_names.push("update");
        }
        if publication.delete {
            operation_names.push("delete");
        }
        if publication.truncate {
            operation_names.push("truncate");
        }
        let operations = operation_names.join(", ");
        let details = format!(
            "{} · owner {} · {}{}",
            publication.name,
            publication.owner.as_deref().unwrap_or("—"),
            if publication.all_tables {
                "all tables".to_owned()
            } else {
                format!("{} tables", publication.tables.len())
            },
            if operations.is_empty() {
                String::new()
            } else {
                format!(" · {operations}")
            },
        );
        let table_detail = if publication.all_tables || publication.tables.is_empty() {
            if publication.all_tables {
                "Publishes every current and future table.".to_owned()
            } else {
                "No individual tables listed.".to_owned()
            }
        } else {
            format!("Tables: {}", publication.tables.join(", "))
        };
        let name = publication.name.clone();
        object_row()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(Label::new(details))
                    .child(muted(table_detail, cx)),
            )
            .child(
                Button::new(format!("db-objects-drop-publication-{}", publication.name))
                    .danger()
                    .label("Drop…")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_drop_publication(name.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    fn render_subscriptions(&self, inventory: &ReplicationInventory, cx: &mut Context<Self>) -> AnyElement {
        let mut section = section(format!("Subscriptions · {}", inventory.subscriptions.len()));
        if let Some(hint) = shown_total_hint(REPLICATION_ROW_CAP, inventory.subscriptions.len()) {
            section = section.child(muted(hint, cx));
        }
        if inventory.subscriptions.is_empty() {
            return section
                .child(muted("No subscriptions defined.".to_owned(), cx))
                .into_any_element();
        }
        for subscription in inventory.subscriptions.iter().take(REPLICATION_ROW_CAP) {
            section = section.child(self.render_subscription_row(subscription, cx));
        }
        section.into_any_element()
    }

    fn render_subscription_row(&self, subscription: &SubscriptionInfo, cx: &mut Context<Self>) -> AnyElement {
        let details = format!(
            "{} · {} · owner {} · slot {}",
            subscription.name,
            if subscription.enabled { "enabled" } else { "disabled" },
            subscription.owner.as_deref().unwrap_or("—"),
            subscription.slot_name.as_deref().unwrap_or("—"),
        );
        let conninfo = if subscription.has_conninfo {
            subscription.conninfo_redacted.clone()
        } else {
            "No connection information stored.".to_owned()
        };
        let detail = format!(
            "Publications: {} · conninfo: {}",
            if subscription.publications.is_empty() {
                "—".to_owned()
            } else {
                subscription.publications.join(", ")
            },
            conninfo,
        );
        let name = subscription.name.clone();
        object_row()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(Label::new(details))
                    .child(muted(detail, cx)),
            )
            .child(
                Button::new(format!("db-objects-drop-subscription-{}", subscription.name))
                    .danger()
                    .label("Drop…")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_drop_subscription(name.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    fn render_create_publication(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut controls = div().flex().items_center().gap_2().flex_wrap();
        if let Some(input) = &self.publication_name {
            controls = controls.child(div().w(px(240.)).child(Input::new(input)));
        }
        controls = controls.child(
            Button::new("db-objects-create-publication")
                .primary()
                .label(if busy { "Working…" } else { "Create publication…" })
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.prepare_create_publication(cx))),
        );
        section("Create publication".to_owned())
            .child(muted(
                "Only CREATE PUBLICATION … FOR ALL TABLES is offered. CREATE SUBSCRIPTION is intentionally not offered because it contains connection secrets.".to_owned(),
                cx,
            ))
            .child(controls)
            .into_any_element()
    }
}

fn render_replication_status(inventory: &ReplicationInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut section = section("Logical replication".to_owned());
    if inventory.message.is_empty() {
        section = section.child(muted(
            "Inventory loaded. Subscription conninfo is redacted.".to_owned(),
            cx,
        ));
    } else {
        section = section.child(muted(inventory.message.clone(), cx));
    }
    section.into_any_element()
}

fn render_replication_slots(inventory: &ReplicationInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut section = section(format!("Replication slots · {}", inventory.slots.len()));
    if let Some(hint) = shown_total_hint(REPLICATION_ROW_CAP, inventory.slots.len()) {
        section = section.child(muted(hint, cx));
    }
    if inventory.slots.is_empty() {
        return section
            .child(muted("No replication slots reported.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(inventory.slots.iter().take(REPLICATION_ROW_CAP).map(|slot| {
            Label::new(format!(
                "{} · {} · {} · database {} · restart {} · flush {}",
                slot.slot_name,
                slot.slot_type.as_deref().unwrap_or("—"),
                if slot.active { "active" } else { "inactive" },
                slot.database.as_deref().unwrap_or("—"),
                slot.restart_lsn.as_deref().unwrap_or("—"),
                slot.confirmed_flush_lsn.as_deref().unwrap_or("—"),
            ))
        }))
        .into_any_element()
}
