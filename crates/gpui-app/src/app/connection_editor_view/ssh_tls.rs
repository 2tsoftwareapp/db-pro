//! SSH / SSL tab: tunnel card and transport security card.

use db_pro_protocol::{UiDriver, UiSslMode};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use crate::app::theme::surface_lowest;
use crate::app::{tokens, MigrationShell};
use crate::connection_editor::{ConnectionEditor, FieldKey};
use db_pro_design_tokens as scale;

use super::parts::{badge, card, card_title, field, labeled, select};

const TLS_MODES: [(UiSslMode, &str); 4] = [
    (UiSslMode::Disable, "disable"),
    (UiSslMode::Require, "require"),
    (UiSslMode::VerifyCa, "verify-ca"),
    (UiSslMode::VerifyFull, "verify-full"),
];

/// What the chosen TLS mode actually checks.
pub(super) fn tls_mode_explanation(mode: UiSslMode) -> &'static str {
    match mode {
        UiSslMode::Disable => "The connection is not encrypted.",
        UiSslMode::Require => "Traffic is encrypted, but the server certificate is not verified.",
        UiSslMode::VerifyCa => "The server certificate chain is verified against your trusted CA.",
        UiSslMode::VerifyFull => {
            "Both the certificate chain and the match between its hostname and the host are verified."
        }
    }
}

/// `host:port / database`, naming whatever has not been filled in yet.
pub(super) fn endpoint_label(host: &str, port: &str, database: &str) -> String {
    let or_unset = |value: &str, unset: &'static str| match value.trim() {
        "" => unset.to_owned(),
        value => value.to_owned(),
    };
    format!(
        "{}:{port} / {}",
        or_unset(host, "<host>"),
        or_unset(database, "<database>")
    )
}

impl MigrationShell {
    pub(super) fn render_ssh_tls_tab(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let unsupported = match editor.template.driver {
            UiDriver::Sqlite | UiDriver::DuckDb => {
                Some("This is a local database file; TLS and SSH tunneling do not apply.")
            }
            UiDriver::MongoDb => Some("MongoDB TLS parameters are read directly from the connection URI."),
            _ => None,
        };
        if let Some(reason) = unsupported {
            return card(cx)
                .text_size(tokens::welcome_ui())
                .text_color(cx.theme().muted_foreground)
                .child(reason)
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_endpoint_strip(editor, cx))
            .child(self.render_ssh_card(editor, cx))
            .child(self.render_tls_card(editor, cx))
            .into_any_element()
    }

    /// Which database the tunnel and TLS settings below apply to.
    fn render_endpoint_strip(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let draft = editor.draft(cx);
        let endpoint = endpoint_label(&draft.host, &draft.port, &draft.database);
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .line_height(tokens::dialog_line_caption())
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(surface_lowest(cx.theme()))
            .text_size(tokens::welcome_caption())
            .child(
                Icon::new(LucideIcon::Server)
                    .with_size(px(scale::DIALOG_ICON_FIELD))
                    .text_color(cx.theme().info),
            )
            .child(
                div()
                    .font_medium()
                    .text_color(cx.theme().muted_foreground)
                    .child("Database endpoint:"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(endpoint),
            )
            .when(draft.ssh_tunnel_enabled, |strip| {
                strip.child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().cyan)
                        .child("Tunneled via SSH"),
                )
            })
            .into_any_element()
    }

    fn render_ssh_card(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let toggle = self.render_ssh_toggle(editor, cx);
        let mut view = card(cx).child(card_title(
            LucideIcon::KeyRound,
            cx.theme().cyan,
            "SSH tunnel (bastion host)",
            Some(toggle),
            cx,
        ));
        if editor.template.ssh_tunnel_enabled {
            view = view
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .children(field(editor, FieldKey::SshHost, cx).map(|host| host.flex_1()))
                        .children(
                            field(editor, FieldKey::SshPort, cx).map(|port| port.w(tokens::dialog_ssh_port_width())),
                        )
                        .children(field(editor, FieldKey::SshUser, cx).map(|user| user.flex_1())),
                )
                .children(field(editor, FieldKey::SshPrivateKey, cx))
                .children(field(editor, FieldKey::SshProfileId, cx));
        }
        view.into_any_element()
    }

    fn render_tls_card(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mode = editor.template.ssl_mode;
        let picker = select(
            "connection-tls-mode",
            mode,
            &TLS_MODES,
            |editor, value| editor.template.ssl_mode = value,
            cx,
        );
        let explanation = div()
            .flex_1()
            .min_w_0()
            .flex()
            .gap_2()
            .p_2p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().info.opacity(0.25))
            .bg(cx.theme().info.opacity(0.1))
            .text_size(tokens::welcome_ui())
            .line_height(tokens::dialog_line_body())
            .text_color(cx.theme().muted_foreground)
            .child(
                Icon::new(LucideIcon::Info)
                    .with_size(px(scale::DIALOG_ICON_FIELD))
                    .text_color(cx.theme().info),
            )
            .child(div().flex_1().min_w_0().child(tls_mode_explanation(mode)));
        let mode_name = TLS_MODES
            .iter()
            .find(|(value, _)| *value == mode)
            .map_or("custom", |(_, name)| name);
        card(cx)
            .child(card_title(
                LucideIcon::ShieldCheck,
                cx.theme().success,
                "TLS / SSL transport security",
                Some(badge(mode_name, cx.theme().success, cx).into_any_element()),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(labeled("TLS mode", picker, cx).w(tokens::dialog_tls_mode_width()))
                    .child(explanation),
            )
            .children(field(editor, FieldKey::SslRootCertPath, cx))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .children(field(editor, FieldKey::SslClientCertPath, cx).map(|cert| cert.flex_1()))
                    .children(field(editor, FieldKey::SslClientKeyPath, cx).map(|key| key.flex_1())),
            )
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/ssh_tls_tests.rs"]
mod tests;
