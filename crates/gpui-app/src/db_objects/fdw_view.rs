use crate::ui::{keyed_label, scoped};
use db_pro_core::domain::fdw::{FdwInventory, ForeignServer};
use gpui_kit::component::{
    alert::Alert,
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

const FDW_WRAPPER_CAP: usize = 20;
const FDW_SERVER_CAP: usize = 30;
const FDW_MAPPING_CAP: usize = 30;
const FDW_TABLE_CAP: usize = 40;

impl DbObjectsPanel {
    pub(super) fn render_fdw(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_3();
        match &self.fdw_inventory {
            None if self.fdw_request.is_some() => {
                body = body.child(
                    section("Foreign data".to_owned()).child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Spinner::new().xsmall().color(cx.theme().primary))
                            .child(muted("Loading FDW inventory…".to_owned(), cx)),
                    ),
                );
            }
            None => {
                body = body.child(
                    section("Foreign data".to_owned())
                        .child(muted("No FDW inventory. Use Refresh to load it.".to_owned(), cx)),
                );
            }
            Some(inventory) => {
                body = body
                    .child(render_fdw_status(inventory, cx))
                    .child(render_wrappers(inventory, cx))
                    .child(self.render_servers(inventory, cx))
                    .child(render_user_mappings(inventory, cx))
                    .child(render_foreign_tables(inventory, cx));
            }
        }
        body.child(self.render_create_fdw_server(cx)).into_any_element()
    }

    fn render_servers(&self, inventory: &FdwInventory, cx: &mut Context<Self>) -> AnyElement {
        let mut group = section(format!("Foreign servers · {}", inventory.servers.len()));
        if let Some(hint) = shown_total_hint(FDW_SERVER_CAP, inventory.servers.len()) {
            group = group.child(muted(hint, cx));
        }
        if inventory.servers.is_empty() {
            return group
                .child(muted("No foreign servers defined.".to_owned(), cx))
                .into_any_element();
        }
        for server in inventory.servers.iter().take(FDW_SERVER_CAP) {
            group = group.child(self.render_fdw_server_row(server, cx));
        }
        group.into_any_element()
    }

    fn render_fdw_server_row(&self, server: &ForeignServer, cx: &mut Context<Self>) -> AnyElement {
        let options = server
            .options
            .iter()
            .map(|option| format!("{}={}", option.key, option.display_value()))
            .collect::<Vec<_>>()
            .join(", ");
        let detail = if options.is_empty() {
            "No server options.".to_owned()
        } else {
            options
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(Label::new(server.name.clone()))
            .child(Tag::info().outline().xsmall().child(server.fdw_name.clone()))
            .child(muted(format_server_meta(server), cx))
            .into_any_element();
        let name = server.name.clone();
        let drop_btn = Button::new(format!("db-objects-drop-fdw-{}", server.name))
            .danger()
            .small()
            .label("Drop…")
            .disabled(self.mutation_busy())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.request_drop_fdw_server(name.clone(), cx);
            }))
            .into_any_element();
        render_object_row(header, detail, drop_btn, cx)
    }

    fn render_create_fdw_server(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut first_row = div().flex().items_center().gap_2().flex_wrap();
        if let Some(input) = &self.fdw_name {
            first_row = first_row.child(div().w(px(200.)).child(Input::new(input)));
        }
        if let Some(input) = &self.fdw_wrapper {
            first_row = first_row.child(div().w(px(180.)).child(Input::new(input)));
        }
        let mut second_row = div().flex().items_center().gap_2().flex_wrap();
        if let Some(input) = &self.fdw_host {
            second_row = second_row.child(div().w(px(180.)).child(Input::new(input)));
        }
        if let Some(input) = &self.fdw_dbname {
            second_row = second_row.child(div().w(px(180.)).child(Input::new(input)));
        }
        if let Some(input) = &self.fdw_port {
            second_row = second_row.child(div().w(px(90.)).child(Input::new(input)));
        }
        second_row = second_row.child(
            Button::new("db-objects-create-fdw-server")
                .primary()
                .label(if busy { "Working…" } else { "Create server…" })
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.prepare_create_fdw_server(cx))),
        );
        let hint = "Host, database, and port are optional postgres_fdw server options. \
             Review the generated SQL before applying.";
        section("Create foreign server".to_owned())
            .child(muted(hint.to_owned(), cx))
            .child(first_row)
            .child(second_row)
            .into_any_element()
    }
}

fn format_server_meta(server: &ForeignServer) -> String {
    let kind = server
        .type_
        .as_deref()
        .map(|value| format!(" · type {value}"))
        .unwrap_or_default();
    let version = server
        .version
        .as_deref()
        .map(|value| format!(" · version {value}"))
        .unwrap_or_default();
    format!("owner {}{kind}{version}", server.owner.as_deref().unwrap_or("—"))
}

fn render_fdw_status(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let text = if inventory.message.is_empty() {
        "Inventory loaded.".to_owned()
    } else {
        inventory.message.clone()
    };
    let mut group = section("Status".to_owned()).child(muted(text, cx));
    if let Some(hint) = &inventory.extension_hint {
        group = group.child(Alert::warning("db-objects-fdw-hint", hint.clone()).small());
    }
    group.into_any_element()
}

fn render_wrappers(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut group = section(format!("Foreign data wrappers · {}", inventory.wrappers.len()));
    if let Some(hint) = shown_total_hint(FDW_WRAPPER_CAP, inventory.wrappers.len()) {
        group = group.child(muted(hint, cx));
    }
    if inventory.wrappers.is_empty() {
        return group
            .child(muted("No foreign data wrappers installed.".to_owned(), cx))
            .into_any_element();
    }
    group
        .children(inventory.wrappers.iter().take(FDW_WRAPPER_CAP).map(|wrapper| {
            keyed_label(format!(
                "{} · handler {} · validator {}",
                wrapper.name,
                wrapper.handler.as_deref().unwrap_or("—"),
                wrapper.validator.as_deref().unwrap_or("—"),
            ))
        }))
        .into_any_element()
}

fn render_user_mappings(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut group = section(format!("User mappings · {}", inventory.user_mappings.len()));
    if let Some(hint) = shown_total_hint(FDW_MAPPING_CAP, inventory.user_mappings.len()) {
        group = group.child(muted(hint, cx));
    }
    if inventory.user_mappings.is_empty() {
        return group
            .child(muted("No user mappings defined.".to_owned(), cx))
            .into_any_element();
    }
    group
        .children(inventory.user_mappings.iter().take(FDW_MAPPING_CAP).map(|mapping| {
            let options = mapping
                .options
                .iter()
                .map(|option| format!("{}={}", option.key, option.display_value()))
                .collect::<Vec<_>>()
                .join(", ");
            let label = keyed_label(format!("{}@{} · {}", mapping.user_name, mapping.server_name, options));
            scoped(fdw_mapping_scope_id(&mapping.user_name, &mapping.server_name), label)
        }))
        .into_any_element()
}

fn fdw_mapping_scope_id(user_name: &str, server_name: &str) -> gpui_kit::ElementId {
    (
        gpui_kit::ElementId::from("fdw-mapping"),
        format!("{user_name}@{server_name}"),
    )
        .into()
}

fn render_foreign_tables(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut group = section(format!("Foreign tables · {}", inventory.foreign_tables.len()));
    if let Some(hint) = shown_total_hint(FDW_TABLE_CAP, inventory.foreign_tables.len()) {
        group = group.child(muted(hint, cx));
    }
    if inventory.foreign_tables.is_empty() {
        return group
            .child(muted("No foreign tables use these servers.".to_owned(), cx))
            .into_any_element();
    }
    group
        .children(inventory.foreign_tables.iter().take(FDW_TABLE_CAP).map(|table| {
            keyed_label(format!(
                "{}.{} → server {}",
                table.schema, table.name, table.server_name
            ))
        }))
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/fdw_view_tests.rs"]
mod tests;
