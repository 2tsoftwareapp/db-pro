use db_pro_core::domain::user::DatabaseUser;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::{SecurityPanel, view::muted, view::section};

impl SecurityPanel {
    pub(super) fn render_roles(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut section = section("Roles / users".to_owned());
        match &self.users {
            None if self.users_request.is_some() => {
                section = section.child(muted("Loading roles…".to_owned(), cx));
            }
            None => {
                section = section.child(muted("No roles loaded. Use Refresh roles to load them.".to_owned(), cx));
            }
            Some(users) if users.is_empty() => {
                section = section.child(muted("No roles found on this server.".to_owned(), cx));
            }
            Some(users) => {
                let system = users.iter().filter(|user| user.is_predefined).count();
                for user in users
                    .iter()
                    .filter(|user| self.show_system_roles || !user.is_predefined)
                {
                    section = section.child(self.render_role_row(user, cx));
                }
                if system > 0 {
                    section = section.child(self.render_system_roles_toggle(system, cx));
                }
            }
        }
        section.child(self.render_create_role(cx)).into_any_element()
    }

    fn render_system_roles_toggle(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let verb = if self.show_system_roles { "Hide" } else { "Show" };
        div()
            .flex()
            .child(
                Button::new("security-system-roles")
                    .ghost()
                    .label(format!("{verb} {count} system roles"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_system_roles = !this.show_system_roles;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_role_row(&self, user: &DatabaseUser, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected_role.as_deref() == Some(user.name.as_str());
        let mut flags = Vec::new();
        if user.can_login {
            flags.push("login");
        }
        if user.is_super {
            flags.push("super");
        }
        if user.can_create_db {
            flags.push("createdb");
        }
        if user.can_create_role {
            flags.push("createrole");
        }
        if user.is_predefined {
            flags.push("system");
        }
        let suffix = if flags.is_empty() {
            String::new()
        } else {
            format!(" · {}", flags.join(" · "))
        };
        let name = user.name.clone();
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Button::new(format!("security-select-role-{}", user.name))
                    .when(selected, |button| button.secondary())
                    .when(!selected, |button| button.ghost())
                    .label(format!("{}{suffix}", user.name))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_role(name.clone(), cx))),
            );
        if !user.is_predefined {
            let name = user.name.clone();
            row = row.child(
                Button::new(format!("security-drop-role-{}", user.name))
                    .danger()
                    .label("Drop")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| this.request_drop_role(name.clone(), cx))),
            );
        }
        row.into_any_element()
    }

    fn render_create_role(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut controls = div().flex().items_center().gap_2().flex_wrap();
        if let Some(input) = &self.new_role {
            controls = controls.child(div().w(px(220.)).child(Input::new(input)));
        }
        controls = controls
            .child(
                Checkbox::new("security-new-role-login")
                    .label("LOGIN")
                    .checked(self.new_role_login)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.new_role_login = *value;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("security-create-role")
                    .primary()
                    .label(if busy { "Working…" } else { "Create role" })
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.create_role(window, cx))),
            );
        section("Create role".to_owned()).child(controls).into_any_element()
    }
}
