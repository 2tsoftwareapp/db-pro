use db_pro_core::domain::user::{Privilege, PrivilegeObjectKind, RoleAttributes};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::{Input, InputContentType},
    label::Label,
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::view::{muted, section};
use super::{SecurityPanel, privilege_target};

impl SecurityPanel {
    pub(super) fn render_role_details(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_attributes(role, cx))
            .child(self.render_password(role, cx))
            .child(self.render_memberships(role, cx))
            .child(self.render_privileges(role, cx))
            .into_any_element()
    }

    fn render_attributes(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut row = div().flex().flex_wrap().gap_2();
        for (id, label, attributes) in attribute_actions() {
            row = row.child(
                Button::new(id)
                    .secondary()
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.alter_role(attributes.clone(), cx))),
            );
        }
        section(format!("Attributes · {role}")).child(row).into_any_element()
    }

    fn render_password(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut controls = div().flex().items_center().gap_2();
        if let Some(input) = &self.password {
            controls = controls.child(
                div().w(px(260.)).child(
                    Input::new(input)
                        .mask_toggle()
                        .content_type(InputContentType::NewPassword),
                ),
            );
        }
        controls = controls.child(
            Button::new("security-update-password")
                .primary()
                .label(if busy { "Working…" } else { "Update password" })
                .disabled(busy)
                .on_click(cx.listener(|this, _, window, cx| this.update_password(window, cx))),
        );
        section(format!("Password · {role}"))
            .child(muted(
                "Password is never logged or shown in runtime events.".to_owned(),
                cx,
            ))
            .child(controls)
            .into_any_element()
    }

    fn render_memberships(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut section = section(format!("Memberships · {role}"));
        match &self.memberships {
            None if self.memberships_request.is_some() => {
                section = section.child(muted("Loading memberships…".to_owned(), cx));
            }
            None => {
                section = section.child(muted("Memberships have not been loaded.".to_owned(), cx));
            }
            Some(memberships) if memberships.is_empty() => {
                section = section.child(muted("No role memberships.".to_owned(), cx));
            }
            Some(memberships) => {
                for membership in memberships {
                    section = section.child(self.render_membership_row(
                        role,
                        membership.role.clone(),
                        membership.admin_option,
                        cx,
                    ));
                }
            }
        }
        section.child(self.render_grant_membership(cx)).into_any_element()
    }

    fn render_membership_row(
        &self,
        member: &str,
        role: String,
        admin_option: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let admin = if admin_option { " · admin option" } else { "" };
        let label = format!("member of {role}{admin}");
        let member = member.to_owned();
        let revoke_role = role.clone();
        div()
            .flex()
            .items_center()
            .gap_2()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().child(Label::new(label)))
            .child(
                Button::new(format!("security-revoke-membership-{role}"))
                    .danger()
                    .label("Revoke")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_revoke_membership(revoke_role.clone(), member.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    fn render_grant_membership(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut controls = div().flex().items_center().gap_2();
        if let Some(input) = &self.membership_role {
            controls = controls.child(div().w(px(220.)).child(Input::new(input)));
        }
        controls = controls.child(
            Button::new("security-grant-membership")
                .secondary()
                .label("Grant membership")
                .disabled(busy)
                .on_click(cx.listener(|this, _, window, cx| this.grant_membership(window, cx))),
        );
        controls.into_any_element()
    }

    fn render_privileges(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut section = section(format!("Privileges · {role}"));
        match &self.privileges {
            None if self.privileges_request.is_some() => {
                section = section.child(muted("Loading privileges…".to_owned(), cx));
            }
            None => {
                section = section.child(muted("Privileges have not been loaded.".to_owned(), cx));
            }
            Some(privileges) if privileges.is_empty() => {
                section = section.child(muted("No privileges listed for this role.".to_owned(), cx));
            }
            Some(privileges) => {
                for privilege in privileges {
                    section = section.child(self.render_privilege_row(role, privilege, cx));
                }
            }
        }
        section.child(self.render_grant_privilege(cx)).into_any_element()
    }

    fn render_privilege_row(&self, role: &str, privilege: &Privilege, cx: &mut Context<Self>) -> AnyElement {
        let label = format!(
            "{} · {} · {}",
            privilege.object_kind.as_label(),
            privilege_target(privilege),
            privilege.privilege_type,
        );
        let revoke = privilege.clone();
        let role = role.to_owned();
        let key = format!(
            "security-revoke-privilege-{}-{}-{}-{}",
            privilege.object_kind.as_label(),
            privilege.schema,
            privilege.object_name,
            privilege.privilege_type,
        );
        div()
            .flex()
            .items_center()
            .gap_2()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().min_w(px(0.)).child(Label::new(label)))
            .child(
                Button::new(key)
                    .danger()
                    .label("Revoke")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_revoke_privilege(role.clone(), revoke.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    fn render_grant_privilege(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut kinds = div().flex().flex_wrap().gap_2();
        for (label, kind) in [
            ("table", PrivilegeObjectKind::Table),
            ("schema", PrivilegeObjectKind::Schema),
            ("database", PrivilegeObjectKind::Database),
            ("sequence", PrivilegeObjectKind::Sequence),
        ] {
            let selected = self.grant_kind == kind;
            let button = Button::new(format!("security-grant-kind-{label}"));
            let button = if selected { button.secondary() } else { button.ghost() };
            kinds = kinds.child(button.label(label).on_click(cx.listener(move |this, _, _, cx| {
                this.grant_kind = kind;
                cx.notify();
            })));
        }

        let mut form = div().flex().flex_col().gap_2().child(kinds);
        if matches!(
            self.grant_kind,
            PrivilegeObjectKind::Table | PrivilegeObjectKind::Sequence
        ) {
            if let Some(input) = &self.grant_schema {
                form = form.child(div().w(px(240.)).child(Input::new(input)));
            }
        }
        if let Some(input) = &self.grant_object {
            form = form.child(div().w(px(240.)).child(Input::new(input)));
        }
        if let Some(input) = &self.grant_privilege {
            form = form.child(div().w(px(240.)).child(Input::new(input)));
        }
        form = form.child(
            Button::new("security-grant-privilege")
                .primary()
                .label(if busy { "Working…" } else { "Grant privilege" })
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.grant_privilege(cx))),
        );
        section("Grant privilege".to_owned()).child(form).into_any_element()
    }
}

fn attribute_actions() -> [(&'static str, &'static str, RoleAttributes); 6] {
    [
        (
            "security-attr-login",
            "LOGIN",
            RoleAttributes {
                login: Some(true),
                ..Default::default()
            },
        ),
        (
            "security-attr-nologin",
            "NOLOGIN",
            RoleAttributes {
                login: Some(false),
                ..Default::default()
            },
        ),
        (
            "security-attr-createdb",
            "CREATEDB",
            RoleAttributes {
                createdb: Some(true),
                ..Default::default()
            },
        ),
        (
            "security-attr-createrole",
            "CREATEROLE",
            RoleAttributes {
                createrole: Some(true),
                ..Default::default()
            },
        ),
        (
            "security-attr-nocreatedb",
            "NOCREATEDB",
            RoleAttributes {
                createdb: Some(false),
                ..Default::default()
            },
        ),
        (
            "security-attr-nocreaterole",
            "NOCREATEROLE",
            RoleAttributes {
                createrole: Some(false),
                ..Default::default()
            },
        ),
    ]
}
