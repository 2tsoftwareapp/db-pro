use db_pro_core::domain::user::DatabaseUser;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    group_box::GroupBox,
    input::Input,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::{view::muted, view::section, SecurityPanel};

impl SecurityPanel {
    pub(super) fn render_roles(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut group = section("Roles / users".to_owned());
        group = self.append_role_rows(group, cx);
        group.child(self.render_create_role(cx)).into_any_element()
    }

    fn append_role_rows(&self, mut group: GroupBox, cx: &mut Context<Self>) -> GroupBox {
        match &self.users {
            None if self.users_request.is_some() => group.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(muted("Loading roles…".to_owned(), cx)),
            ),
            None => group.child(muted("No roles loaded. Use Refresh roles to load them.".to_owned(), cx)),
            Some(users) if users.is_empty() => group.child(muted("No roles found on this server.".to_owned(), cx)),
            Some(users) => {
                let system = users.iter().filter(|user| user.is_predefined).count();
                for user in users
                    .iter()
                    .filter(|user| self.show_system_roles || !user.is_predefined)
                {
                    group = group.child(self.render_role_row(user, cx));
                }
                if system > 0 {
                    group = group.child(self.render_system_roles_toggle(system, cx));
                }
                group
            }
        }
    }

    fn render_system_roles_toggle(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let verb = if self.show_system_roles { "Hide" } else { "Show" };
        div()
            .flex()
            .pt_1()
            .child(
                Button::new("security-system-roles")
                    .ghost()
                    .small()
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
        let name = user.name.clone();
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.))
                    .child(
                        Button::new(format!("security-select-role-{}", user.name))
                            .small()
                            .when(selected, |button| button.primary())
                            .when(!selected, |button| button.ghost())
                            .label(user.name.clone())
                            .on_click(cx.listener(move |this, _, _, cx| this.select_role(name.clone(), cx))),
                    )
                    .children(role_flag_tags(user)),
            );
        if !user.is_predefined {
            let name = user.name.clone();
            row = row.child(
                Button::new(format!("security-drop-role-{}", user.name))
                    .danger()
                    .small()
                    .label("Drop")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| this.request_drop_role(name.clone(), cx))),
            );
        }
        row.into_any_element()
    }

    fn render_create_role(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut controls = div().flex().items_center().gap_2().flex_wrap().pt_2();
        if let Some(input) = &self.new_role {
            controls = controls.child(div().w(px(220.)).child(Input::new(input)));
        }
        controls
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
                    .small()
                    .label(if busy { "Working…" } else { "Create role" })
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.create_role(window, cx))),
            )
            .into_any_element()
    }
}

fn role_flag_tags(user: &DatabaseUser) -> Vec<AnyElement> {
    let mut tags = Vec::new();
    if user.is_super {
        tags.push(Tag::warning().outline().xsmall().child("super").into_any_element());
    }
    if user.can_login {
        tags.push(Tag::success().outline().xsmall().child("login").into_any_element());
    }
    if user.can_create_db {
        tags.push(Tag::info().outline().xsmall().child("createdb").into_any_element());
    }
    if user.can_create_role {
        tags.push(Tag::info().outline().xsmall().child("createrole").into_any_element());
    }
    if user.is_predefined {
        tags.push(Tag::secondary().outline().xsmall().child("system").into_any_element());
    }
    tags
}
