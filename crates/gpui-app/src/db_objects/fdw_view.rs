use db_pro_core::domain::fdw::{FdwInventory, ForeignServer};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::DbObjectsPanel;
use super::view::{muted, object_row, section, shown_total_hint};

const FDW_WRAPPER_CAP: usize = 20;
const FDW_SERVER_CAP: usize = 30;
const FDW_MAPPING_CAP: usize = 30;
const FDW_TABLE_CAP: usize = 40;

impl DbObjectsPanel {
    pub(super) fn render_fdw(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_4();
        match &self.fdw_inventory {
            None if self.fdw_request.is_some() => {
                body = body
                    .child(section("Foreign data".to_owned()).child(muted("Loading FDW inventory…".to_owned(), cx)));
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
        let mut section = section(format!("Foreign servers · {}", inventory.servers.len()));
        if let Some(hint) = shown_total_hint(FDW_SERVER_CAP, inventory.servers.len()) {
            section = section.child(muted(hint, cx));
        }
        if inventory.servers.is_empty() {
            return section
                .child(muted("No foreign servers defined.".to_owned(), cx))
                .into_any_element();
        }
        for server in inventory.servers.iter().take(FDW_SERVER_CAP) {
            section = section.child(self.render_fdw_server_row(server, cx));
        }
        section.into_any_element()
    }

    fn render_fdw_server_row(&self, server: &ForeignServer, cx: &mut Context<Self>) -> AnyElement {
        let options = server
            .options
            .iter()
            .map(|option| format!("{}={}", option.key, option.display_value()))
            .collect::<Vec<_>>()
            .join(", ");
        let details = format!(
            "{} · fdw {} · owner {}{}{}",
            server.name,
            server.fdw_name,
            server.owner.as_deref().unwrap_or("—"),
            server
                .type_
                .as_deref()
                .map(|value| format!(" · type {value}"))
                .unwrap_or_default(),
            server
                .version
                .as_deref()
                .map(|value| format!(" · version {value}"))
                .unwrap_or_default(),
        );
        let name = server.name.clone();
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
                    .child(if options.is_empty() {
                        muted("No server options.".to_owned(), cx)
                    } else {
                        muted(options, cx)
                    }),
            )
            .child(
                Button::new(format!("db-objects-drop-fdw-{}", server.name))
                    .danger()
                    .label("Drop…")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_drop_fdw_server(name.clone(), cx);
                    })),
            )
            .into_any_element()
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
        section("Create foreign server".to_owned())
            .child(muted(
                "Host, database and port are optional postgres_fdw server options. Review the generated SQL before applying.".to_owned(),
                cx,
            ))
            .child(first_row)
            .child(second_row)
            .into_any_element()
    }
}

fn render_fdw_status(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut section = section("Foreign data".to_owned());
    if inventory.message.is_empty() {
        section = section.child(muted("Inventory loaded.".to_owned(), cx));
    } else {
        section = section.child(muted(inventory.message.clone(), cx));
    }
    if let Some(hint) = &inventory.extension_hint {
        section = section.child(
            div()
                .text_color(cx.theme().warning)
                .child(Label::new(hint.clone()).text_color(cx.theme().warning)),
        );
    }
    section.into_any_element()
}

fn render_wrappers(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut section = section(format!("Foreign data wrappers · {}", inventory.wrappers.len()));
    if let Some(hint) = shown_total_hint(FDW_WRAPPER_CAP, inventory.wrappers.len()) {
        section = section.child(muted(hint, cx));
    }
    if inventory.wrappers.is_empty() {
        return section
            .child(muted("No foreign data wrappers installed.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(inventory.wrappers.iter().take(FDW_WRAPPER_CAP).map(|wrapper| {
            Label::new(format!(
                "{} · handler {} · validator {}",
                wrapper.name,
                wrapper.handler.as_deref().unwrap_or("—"),
                wrapper.validator.as_deref().unwrap_or("—"),
            ))
        }))
        .into_any_element()
}

fn render_user_mappings(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut section = section(format!("User mappings · {}", inventory.user_mappings.len()));
    if let Some(hint) = shown_total_hint(FDW_MAPPING_CAP, inventory.user_mappings.len()) {
        section = section.child(muted(hint, cx));
    }
    if inventory.user_mappings.is_empty() {
        return section
            .child(muted("No user mappings defined.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(inventory.user_mappings.iter().take(FDW_MAPPING_CAP).map(|mapping| {
            let options = mapping
                .options
                .iter()
                .map(|option| format!("{}={}", option.key, option.display_value()))
                .collect::<Vec<_>>()
                .join(", ");
            Label::new(format!("{}@{} · {}", mapping.user_name, mapping.server_name, options))
        }))
        .into_any_element()
}

fn render_foreign_tables(inventory: &FdwInventory, cx: &Context<DbObjectsPanel>) -> AnyElement {
    let mut section = section(format!("Foreign tables · {}", inventory.foreign_tables.len()));
    if let Some(hint) = shown_total_hint(FDW_TABLE_CAP, inventory.foreign_tables.len()) {
        section = section.child(muted(hint, cx));
    }
    if inventory.foreign_tables.is_empty() {
        return section
            .child(muted("No foreign tables use these servers.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(inventory.foreign_tables.iter().take(FDW_TABLE_CAP).map(|table| {
            Label::new(format!(
                "{}.{} → server {}",
                table.schema, table.name, table.server_name
            ))
        }))
        .into_any_element()
}
