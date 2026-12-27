use crate::app::tokens;
use crate::ui::scoped;
use db_pro_core::domain::user::{EffectivePrivilege, Privilege, PrivilegeObjectKind, PrivilegeSource, RoleAttributes};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, InputContentType},
    label::Label,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::view::{muted, section};
use super::{privilege_target, SecurityPanel};

const GRANT_KINDS: [(&str, PrivilegeObjectKind); 4] = [
    ("table", PrivilegeObjectKind::Table),
    ("schema", PrivilegeObjectKind::Schema),
    ("database", PrivilegeObjectKind::Database),
    ("sequence", PrivilegeObjectKind::Sequence),
];

impl SecurityPanel {
    pub(super) fn render_role_details(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_attributes(role, cx))
            .child(self.render_password(role, cx))
            .child(self.render_memberships(role, cx))
            .child(self.render_effective_privileges(role, cx))
            .child(self.render_privileges(role, cx))
            .into_any_element()
    }

    /// Effective object privileges (Stitch screen 70): what the role can
    /// actually do, and whether that came from a direct grant, role-membership
    /// inheritance, or a `PUBLIC` default — the gap the plain "Privileges"
    /// list below (direct grants the admin can revoke) does not cover.
    fn render_effective_privileges(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut group = section(format!("Effective privileges · {role}"));
        match &self.effective_privileges {
            None if self.effective_privileges_request.is_some() => {
                group = group.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Spinner::new().xsmall().color(cx.theme().primary))
                        .child(muted("Loading effective privileges…".to_owned(), cx)),
                );
            }
            None => group = group.child(muted("Effective privileges have not been loaded.".to_owned(), cx)),
            Some(privileges) if privileges.is_empty() => {
                group = group.child(muted(
                    "No effective table or schema/sequence privileges (direct, inherited, or PUBLIC).".to_owned(),
                    cx,
                ));
            }
            Some(privileges) => {
                for (index, effective) in privileges.iter().enumerate() {
                    let row = self.render_effective_privilege_row(effective, cx);
                    group = group.child(scoped(("effective-privilege", index), row));
                }
            }
        }
        group
            .child(muted(
                "Table and schema/sequence privileges only; database-level grants are listed below.".to_owned(),
                cx,
            ))
            .into_any_element()
    }

    fn render_effective_privilege_row(&self, effective: &EffectivePrivilege, cx: &mut Context<Self>) -> AnyElement {
        let source_tag = match effective.source {
            PrivilegeSource::Direct => Tag::info().outline().xsmall().child("direct").into_any_element(),
            PrivilegeSource::Inherited => Tag::secondary()
                .outline()
                .xsmall()
                .child(format!(
                    "inherited · via {}",
                    effective.via_role.as_deref().unwrap_or("?")
                ))
                .into_any_element(),
            PrivilegeSource::Public => Tag::warning().outline().xsmall().child("PUBLIC").into_any_element(),
        };
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(
                Tag::secondary()
                    .outline()
                    .xsmall()
                    .child(effective.privilege.object_kind.as_label()),
            )
            .child(Label::new(privilege_target(&effective.privilege)))
            .child(
                Tag::info()
                    .outline()
                    .xsmall()
                    .child(effective.privilege.privilege_type.clone()),
            )
            .child(source_tag);
        if effective.grantable {
            row = row.child(Tag::success().outline().xsmall().child("grant option"));
        }
        if let Some(grantor) = &effective.grantor {
            row = row.child(muted(format!("granted by {grantor}"), cx));
        }
        row.into_any_element()
    }

    fn render_attributes(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut row = div().flex().flex_wrap().gap_1p5();
        for (id, label, attributes) in attribute_actions() {
            row = row.child(
                Button::new(id)
                    .secondary()
                    .small()
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.alter_role(attributes.clone(), cx))),
            );
        }
        section(format!("Attributes · {role}")).child(row).into_any_element()
    }

    fn render_password(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut controls = div().flex().flex_wrap().items_center().gap_2();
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
        let mut group = section(format!("Memberships · {role}"));
        match &self.memberships {
            None if self.memberships_request.is_some() => {
                group = group.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Spinner::new().xsmall().color(cx.theme().primary))
                        .child(muted("Loading memberships…".to_owned(), cx)),
                );
            }
            None => group = group.child(muted("Memberships have not been loaded.".to_owned(), cx)),
            Some(memberships) if memberships.is_empty() => {
                group = group.child(muted("No role memberships.".to_owned(), cx));
            }
            Some(memberships) => {
                for (index, membership) in memberships.iter().enumerate() {
                    group = group.child(scoped(
                        ("membership", index),
                        self.render_membership_row(role, membership.role.clone(), membership.admin_option, cx),
                    ));
                }
            }
        }
        group.child(self.render_grant_membership(cx)).into_any_element()
    }

    fn render_membership_row(
        &self,
        member: &str,
        role: String,
        admin_option: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let member = member.to_owned();
        let revoke_role = role.clone();
        let mut left = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_1()
            .min_w(px(0.))
            .child(Label::new(format!("member of {role}")));
        if admin_option {
            left = left.child(Tag::info().outline().xsmall().child("admin option"));
        }
        div()
            .flex()
            .items_center()
            .gap_2()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(left)
            .child(
                Button::new(format!("security-revoke-membership-{role}"))
                    .danger()
                    .small()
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
        let mut controls = div().flex().flex_wrap().items_center().gap_2().pt_1();
        if let Some(input) = &self.membership_role {
            controls = controls.child(div().w(px(220.)).child(Input::new(input)));
        }
        controls
            .child(
                Button::new("security-grant-membership")
                    .secondary()
                    .small()
                    .label("Grant membership")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.grant_membership(window, cx))),
            )
            .into_any_element()
    }

    fn render_privileges(&self, role: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut group = section(format!("Privileges · {role}"));
        match &self.privileges {
            None if self.privileges_request.is_some() => {
                group = group.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Spinner::new().xsmall().color(cx.theme().primary))
                        .child(muted("Loading privileges…".to_owned(), cx)),
                );
            }
            None => group = group.child(muted("Privileges have not been loaded.".to_owned(), cx)),
            Some(privileges) if privileges.is_empty() => {
                group = group.child(muted("No privileges listed for this role.".to_owned(), cx));
            }
            Some(privileges) => {
                for (index, privilege) in privileges.iter().enumerate() {
                    group = group.child(scoped(
                        ("privilege", index),
                        self.render_privilege_row(role, privilege, cx),
                    ));
                }
            }
        }
        group.child(self.render_grant_privilege(cx)).into_any_element()
    }

    fn render_privilege_row(&self, role: &str, privilege: &Privilege, cx: &mut Context<Self>) -> AnyElement {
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
            .flex_wrap()
            .items_center()
            .gap_2()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        Tag::secondary()
                            .outline()
                            .xsmall()
                            .child(privilege.object_kind.as_label()),
                    )
                    .child(Label::new(privilege_target(privilege)))
                    .child(Tag::info().outline().xsmall().child(privilege.privilege_type.clone())),
            )
            .child(
                Button::new(key)
                    .danger()
                    .small()
                    .label("Revoke")
                    .disabled(self.mutation_busy())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_revoke_privilege(role.clone(), revoke.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    fn render_grant_privilege(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = GRANT_KINDS
            .iter()
            .position(|(_, kind)| *kind == self.grant_kind)
            .unwrap_or(0);
        let kinds = TabBar::new("security-grant-kind")
            .segmented()
            .selected_index(selected)
            .children(GRANT_KINDS.iter().map(|(label, _)| Tab::new().label(*label)))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some((_, kind)) = GRANT_KINDS.get(*index) {
                    this.grant_kind = *kind;
                    cx.notify();
                }
            }));

        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(cx.theme().table_row_border)
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .child(Label::new("Grant privilege")),
            )
            .child(kinds)
            .child(self.render_grant_privilege_fields(cx))
            .into_any_element()
    }

    fn render_grant_privilege_fields(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.mutation_busy();
        let mut fields = div().flex().flex_wrap().items_center().gap_2();
        if matches!(
            self.grant_kind,
            PrivilegeObjectKind::Table | PrivilegeObjectKind::Sequence
        ) {
            if let Some(input) = &self.grant_schema {
                fields = fields.child(div().w(px(180.)).child(Input::new(input)));
            }
        }
        if let Some(input) = &self.grant_object {
            fields = fields.child(div().w(px(200.)).child(Input::new(input)));
        }
        if let Some(input) = &self.grant_privilege {
            fields = fields.child(div().w(px(200.)).child(Input::new(input)));
        }
        fields = fields.child(
            Checkbox::new("security-grant-with-option")
                .label("WITH GRANT OPTION")
                .checked(self.grant_with_option)
                .on_change(cx.listener(|this, value, _, cx| {
                    this.grant_with_option = *value;
                    cx.notify();
                })),
        );
        fields
            .child(
                Button::new("security-grant-privilege")
                    .primary()
                    .label(if busy { "Working…" } else { "Review grant…" })
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.request_grant_privilege(cx))),
            )
            .into_any_element()
    }
}

fn attribute_actions() -> [(&'static str, &'static str, RoleAttributes); 6] {
    [
        ("security-attr-login", "LOGIN", attrs_login(true)),
        ("security-attr-nologin", "NOLOGIN", attrs_login(false)),
        ("security-attr-createdb", "CREATEDB", attrs_createdb(true)),
        ("security-attr-nocreatedb", "NOCREATEDB", attrs_createdb(false)),
        ("security-attr-createrole", "CREATEROLE", attrs_createrole(true)),
        ("security-attr-nocreaterole", "NOCREATEROLE", attrs_createrole(false)),
    ]
}

fn attrs_login(value: bool) -> RoleAttributes {
    RoleAttributes {
        login: Some(value),
        ..Default::default()
    }
}

fn attrs_createdb(value: bool) -> RoleAttributes {
    RoleAttributes {
        createdb: Some(value),
        ..Default::default()
    }
}

fn attrs_createrole(value: bool) -> RoleAttributes {
    RoleAttributes {
        createrole: Some(value),
        ..Default::default()
    }
}
