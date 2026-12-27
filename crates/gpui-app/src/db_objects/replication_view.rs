use db_pro_core::domain::replication::{PublicationInfo, ReplicationInventory, SubscriptionInfo};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::InteractiveElement as _;
use gpui_kit::SharedString;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::view::{muted, render_object_row, section, shown_total_hint};
use super::DbObjectsPanel;

const REPLICATION_ROW_CAP: usize = 40;

impl DbObjectsPanel {
    pub(super) fn render_replication(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_3();
        match &self.replication_inventory {
            None if self.replication_request.is_some() => {
                body = body.child(
                    section("Logical replication".to_owned()).child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Spinner::new().xsmall().color(cx.theme().primary))
                            .child(muted("Loading replication inventory…".to_owned(), cx)),
                    ),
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
        let mut group = section(format!("Publications · {}", inventory.publications.len()));
        if let Some(hint) = shown_total_hint(REPLICATION_ROW_CAP, inventory.publications.len()) {
            group = group.child(muted(hint, cx));
        }
        if inventory.publications.is_empty() {
            return group
                .child(muted("No publications defined.".to_owned(), cx))
                .into_any_element();
        }
        for publication in inventory.publications.iter().take(REPLICATION_ROW_CAP) {
            group = group.child(self.render_publication_row(publication, cx));
        }
        group.into_any_element()
    }

    fn render_publication_row(&self, publication: &PublicationInfo, cx: &mut Context<Self>) -> AnyElement {
        let scope = if publication.all_tables {
            "all tables".to_owned()
        } else {
            format!("{} tables", publication.tables.len())
        };
        let table_detail = if publication.all_tables {
            "Publishes every current and future table.".to_owned()
        } else if publication.tables.is_empty() {
            "No individual tables listed.".to_owned()
        } else {
            format!("Tables: {}", publication.tables.join(", "))
        };
        let mut header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(Label::new(publication.name.clone()))
            .child(Tag::info().outline().xsmall().child(scope))
            .child(muted(
                format!("owner {}", publication.owner.as_deref().unwrap_or("—")),
                cx,
            ));
        for op in publication_ops(publication) {
            header = header.child(Tag::secondary().outline().xsmall().child(op));
        }
        let name = publication.name.clone();
        let drop_btn = Button::new(format!("db-objects-drop-publication-{}", publication.name))
            .danger()
            .small()
            .label("Drop…")
            .disabled(self.mutation_busy())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.request_drop_publication(name.clone(), cx);
            }))
            .into_any_element();
        render_object_row(header.into_any_element(), table_detail, drop_btn, cx)
    }

    fn render_subscriptions(&self, inventory: &ReplicationInventory, cx: &mut Context<Self>) -> AnyElement {
        let mut group = section(format!("Subscriptions · {}", inventory.subscriptions.len()));
        if let Some(hint) = shown_total_hint(REPLICATION_ROW_CAP, inventory.subscriptions.len()) {
            group = group.child(muted(hint, cx));
        }
        if inventory.subscriptions.is_empty() {
            return group
                .child(muted("No subscriptions defined.".to_owned(), cx))
                .into_any_element();
        }
        for subscription in inventory.subscriptions.iter().take(REPLICATION_ROW_CAP) {
            group = group.child(self.render_subscription_row(subscription, cx));
        }
        group.into_any_element()
    }

    fn render_subscription_row(&self, subscription: &SubscriptionInfo, cx: &mut Context<Self>) -> AnyElement {
        let status_tag = if subscription.enabled {
            Tag::success().outline().xsmall().child("enabled")
        } else {
            Tag::secondary().outline().xsmall().child("disabled")
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(Label::new(subscription.name.clone()))
            .child(status_tag)
            .child(muted(subscription_meta(subscription), cx))
            .into_any_element();
        let name = subscription.name.clone();
        let drop_btn = Button::new(format!("db-objects-drop-subscription-{}", subscription.name))
            .danger()
            .small()
            .label("Drop…")
            .disabled(self.mutation_busy())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.request_drop_subscription(name.clone(), cx);
            }))
            .into_any_element();
        render_object_row(header, subscription_detail(subscription), drop_btn, cx)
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
        let hint = "Only CREATE PUBLICATION … FOR ALL TABLES is offered. \
             CREATE SUBSCRIPTION is omitted because it contains connection secrets.";
        section("Create publication".to_owned())
            .child(muted(hint.to_owned(), cx))
            .child(controls)
            .into_any_element()
    }
}

fn subscription_meta(subscription: &SubscriptionInfo) -> String {
    format!(
        "owner {} · slot {}",
        subscription.owner.as_deref().unwrap_or("—"),
        subscription.slot_name.as_deref().unwrap_or("—"),
    )
}

fn subscription_detail(subscription: &SubscriptionInfo) -> String {
    let conninfo = if subscription.has_conninfo {
        subscription.conninfo_redacted.as_str()
    } else {
        "No connection information stored."
    };
    let pubs = if subscription.publications.is_empty() {
        "—".to_owned()
    } else {
        subscription.publications.join(", ")
    };
    format!("Publications: {pubs} · conninfo: {conninfo}")
}

fn publication_ops(publication: &PublicationInfo) -> Vec<&'static str> {
    let mut ops = Vec::new();
    if publication.insert {
        ops.push("insert");
    }
    if publication.update {
        ops.push("update");
    }
    if publication.delete {
        ops.push("delete");
    }
    if publication.truncate {
        ops.push("truncate");
    }
    ops
}

fn render_replication_status(inventory: &ReplicationInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let text = if inventory.message.is_empty() {
        "Inventory loaded. Subscription conninfo is redacted.".to_owned()
    } else {
        inventory.message.clone()
    };
    section("Status".to_owned()).child(muted(text, cx)).into_any_element()
}

fn render_replication_slots(inventory: &ReplicationInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut group = section(format!("Replication slots · {}", inventory.slots.len()));
    if let Some(hint) = shown_total_hint(REPLICATION_ROW_CAP, inventory.slots.len()) {
        group = group.child(muted(hint, cx));
    }
    if inventory.slots.is_empty() {
        return group
            .child(muted("No replication slots reported.".to_owned(), cx))
            .into_any_element();
    }
    group
        .children(inventory.slots.iter().take(REPLICATION_ROW_CAP).map(|slot| {
            let status_tag = if slot.active {
                Tag::success().outline().xsmall().child("active")
            } else {
                Tag::secondary().outline().xsmall().child("inactive")
            };
            div()
                .id(SharedString::from(slot.slot_name.clone()))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .py_1()
                .child(Label::new(slot.slot_name.clone()))
                .child(status_tag)
                .child(muted(
                    format!(
                        "{} · db {} · restart {} · flush {}",
                        slot.slot_type.as_deref().unwrap_or("—"),
                        slot.database.as_deref().unwrap_or("—"),
                        slot.restart_lsn.as_deref().unwrap_or("—"),
                        slot.confirmed_flush_lsn.as_deref().unwrap_or("—"),
                    ),
                    cx,
                ))
        }))
        .into_any_element()
}
