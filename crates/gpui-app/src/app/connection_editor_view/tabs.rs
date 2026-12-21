//! Connection editor tab navigation, DataGrip General/Options/SSH-SSL/Schemas/Advanced
//! panels, Drivers catalog detail view, and Cloud presets.

use crate::app::theme::{driver_accent_color, islands_palette};
use crate::app::tokens;
use crate::app::MigrationShell;
use crate::connection_editor::{
    default_port_for_driver, format_connection_url_preview, ConnectionEditor, ConnectionEditorTab, DialogCategory,
    FieldKey,
};
use db_pro_core::domain::cloud_presets::CloudProvider;
use db_pro_core::domain::history::SidebarTableNameFilter;
use db_pro_protocol::UiDriver;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    tab::{Tab, TabBar},
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::super::connection_fields::{field_visible, render_field, render_field_control};
use super::master_list::{driver_accent_key, DIALOG_DRIVERS};
use super::path_picker;

const TLS_KEYS: [FieldKey; 3] = [
    FieldKey::SslRootCertPath,
    FieldKey::SslClientCertPath,
    FieldKey::SslClientKeyPath,
];

const SSH_KEYS: [FieldKey; 5] = [
    FieldKey::SshHost,
    FieldKey::SshPort,
    FieldKey::SshUser,
    FieldKey::SshPrivateKey,
    FieldKey::SshProfileId,
];

const CLOUD_META_KEYS: [FieldKey; 5] = [
    FieldKey::Group,
    FieldKey::Tags,
    FieldKey::CloudPreset,
    FieldKey::CloudSnippet,
    FieldKey::CloudGuidance,
];

const ALL_TABS: [(ConnectionEditorTab, &str); 5] = [
    (ConnectionEditorTab::General, "General"),
    (ConnectionEditorTab::Options, "Options"),
    (ConnectionEditorTab::SshSsl, "SSH/SSL"),
    (ConnectionEditorTab::Schemas, "Schemas"),
    (ConnectionEditorTab::Advanced, "Advanced"),
];

impl MigrationShell {
    pub(super) fn render_editor_body(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        if editor.category == DialogCategory::Drivers {
            return self.render_driver_detail_pane(editor, cx);
        }
        let active_tab = if editor.category == DialogCategory::Options {
            ConnectionEditorTab::Options
        } else {
            editor.active_tab
        };
        let selected_idx = ALL_TABS.iter().position(|(tab, _)| *tab == active_tab).unwrap_or(0);
        let tab_bar = TabBar::new("connection-editor-tabs")
            .segmented()
            .small()
            .selected_index(selected_idx)
            .children(ALL_TABS.iter().map(|(_, label)| Tab::new().label(*label)))
            .on_click(cx.listener(|this, idx: &usize, _, cx| {
                if let (Some(editor), Some(&(target, _))) = (&mut this.editor, ALL_TABS.get(*idx)) {
                    editor.active_tab = target;
                    if editor.category == DialogCategory::Options {
                        editor.category = DialogCategory::DataSources;
                    }
                    cx.notify();
                }
            }));

        let tab_content = self.render_active_tab_content(editor, active_tab, cx);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .flex_1()
            .min_h(px(0.))
            .px_5()
            .pt_3()
            .child(self.render_name_and_color_row(editor, cx))
            .child(div().flex().items_center().child(tab_bar))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(tab_content.pb_6()),
            )
            .into_any_element()
    }

    fn render_name_and_color_row(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let name_field = editor.fields.iter().find(|f| f.key == FieldKey::Name);
        let name_input = name_field
            .map(render_field_control)
            .unwrap_or_else(|| div().into_any_element());
        div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .child(
                div()
                    .w(px(64.))
                    .text_size(tokens::text_ui())
                    .text_color(cx.theme().muted_foreground)
                    .child("Name:"),
            )
            .child(div().flex_1().min_w(px(0.)).child(name_input))
            .child(self.render_color_tag_picker(editor, cx))
            .into_any_element()
    }

    fn render_active_tab_content(
        &self,
        editor: &ConnectionEditor,
        active_tab: ConnectionEditorTab,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let mut content = div().flex().flex_col().gap_3p5().w_full();
        if editor.category == DialogCategory::Cloud && active_tab == ConnectionEditorTab::General {
            content = content.child(self.render_cloud_quick_presets(cx));
        }
        match active_tab {
            ConnectionEditorTab::General => content.child(self.render_general_tab(editor, cx)),
            ConnectionEditorTab::Options => content.child(self.render_options_tab(editor, cx)),
            ConnectionEditorTab::SshSsl => content.child(self.render_ssh_ssl_tab(editor, cx)),
            ConnectionEditorTab::Schemas => content.child(self.render_schemas_tab(editor, cx)),
            ConnectionEditorTab::Advanced => content.child(self.render_metadata_group(editor, cx)),
        }
    }

    fn render_general_tab(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut section = div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .child(self.render_labeled_row("Driver", self.render_driver_picker(editor, cx), cx))
            .child(self.render_labeled_row("Connection type", self.render_connection_type_toggle(editor, cx), cx));

        if editor.url_only_mode {
            section = section.child(self.render_url_only_fields(editor, cx));
        } else {
            section = section.child(self.render_default_connection_fields(editor, cx));
        }
        section.into_any_element()
    }

    fn render_url_only_fields(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut box_view = div()
            .flex()
            .flex_col()
            .gap_2p5()
            .p_3()
            .rounded(tokens::radius_md())
            .bg(cx.theme().secondary.opacity(0.6))
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child("Enter a database connection URL. Parsed values are applied on Apply / OK / Test."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(Input::new(&editor.uri_input).small().flex_1())
                    .child(
                        Button::new("parse-connection-uri")
                            .secondary()
                            .small()
                            .icon(LucideIcon::WandSparkles)
                            .label("Parse & Fill")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(editor) = &mut this.editor {
                                    let _ = editor.apply_uri_input(window, cx);
                                }
                                cx.notify();
                            })),
                    ),
            );
        if let Some(err) = &editor.uri_error {
            box_view = box_view.child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().danger)
                    .child(Label::new(err.clone()).text_color(cx.theme().danger)),
            );
        }
        box_view
            .child(self.render_labeled_row("Save password", self.render_save_password_picker(editor, cx), cx))
            .into_any_element()
    }

    fn render_default_connection_fields(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let driver = editor.template.driver;
        let preview_url = format_connection_url_preview(&editor.draft(cx));
        let mut col = div().flex().flex_col().gap_3().w_full();

        if driver == UiDriver::Sqlite {
            if let Some(db_field) = editor.fields.iter().find(|f| f.key == FieldKey::Database) {
                col = col.child(path_picker::render_path_field(db_field, driver, cx));
            }
        } else if driver == UiDriver::MongoDb {
            col = col.child(self.render_field_group(
                editor,
                &[
                    FieldKey::MongoUri,
                    FieldKey::Database,
                    FieldKey::Username,
                    FieldKey::Password,
                ],
                cx,
            ));
        } else {
            col = col
                .child(self.render_host_port_row(editor, driver, cx))
                .child(self.render_labeled_row("Authentication", self.render_auth_options(editor, cx), cx))
                .child(self.render_user_password_row(editor, driver, cx))
                .child(self.render_field_group(editor, &[FieldKey::Database], cx));
        }

        col.child(self.render_url_preview_strip(&preview_url, cx))
            .into_any_element()
    }

    fn render_host_port_row(&self, editor: &ConnectionEditor, driver: UiDriver, cx: &Context<Self>) -> AnyElement {
        let host = editor.fields.iter().find(|f| f.key == FieldKey::Host);
        let port = editor.fields.iter().find(|f| f.key == FieldKey::Port);
        div()
            .flex()
            .items_start()
            .gap_3()
            .w_full()
            .when_some(host, |row, field| {
                row.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .flex_1()
                        .min_w(px(0.))
                        .child(Label::new(field.key.label_for_driver(driver)))
                        .child(render_field_control(field)),
                )
            })
            .when_some(port, |row, field| {
                row.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .w(px(110.))
                        .flex_shrink_0()
                        .child(Label::new(field.key.label_for_driver(driver)))
                        .child(render_field_control(field)),
                )
            })
            .child(div().w(px(0.)).text_color(cx.theme().foreground))
            .into_any_element()
    }

    fn render_user_password_row(
        &self,
        editor: &ConnectionEditor,
        driver: UiDriver,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let user = editor.fields.iter().find(|f| f.key == FieldKey::Username);
        let pass = editor.fields.iter().find(|f| f.key == FieldKey::Password);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .when_some(user, |col, field| {
                col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .w_full()
                        .child(Label::new(field.key.label_for_driver(driver)))
                        .child(render_field_control(field)),
                )
            })
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_3()
                    .w_full()
                    .when_some(pass, |row, field| {
                        row.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .flex_1()
                                .min_w(px(0.))
                                .child(Label::new(field.key.label_for_driver(driver)))
                                .child(render_field_control(field)),
                        )
                    })
                    .child(self.render_labeled_row("Save", self.render_save_password_picker(editor, cx), cx)),
            )
            .into_any_element()
    }

    fn render_url_preview_strip(&self, preview_url: &str, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .rounded(tokens::radius_sm())
            .bg(palette.shell_bg)
            .border_1()
            .border_color(palette.island_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.))
                    .flex_1()
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child("URL:"),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().foreground)
                            .child(preview_url.to_owned()),
                    ),
            )
            .child(
                Button::new("switch-to-url-only")
                    .ghost()
                    .xsmall()
                    .label("Edit as URL")
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.set_url_only_mode(true, window, cx);
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_options_tab(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let mut inner = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_metadata_options(editor, cx));

        if editor.template.driver == UiDriver::Sqlite {
            inner = inner.child(self.render_sqlite_options(editor, cx));
        }

        let policy_card = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .p_3()
            .rounded(tokens::radius_md())
            .bg(palette.shell_bg)
            .border_1()
            .border_color(palette.island_border)
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .child("Connection & Safety Defaults"),
            )
            .child(policy_row("Query Timeout", "30s (runtime default)", cx))
            .child(policy_row("Default Max Rows", "5,000 rows", cx))
            .child(policy_row("Destructive Statements", "Confirmation enforced", cx));

        inner = inner.child(policy_card);
        self.render_editor_section("Data source options", false, inner.into_any_element(), cx)
    }

    fn render_ssh_ssl_tab(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut inner = div().flex().flex_col().gap_4();
        if editor.template.driver == UiDriver::Sqlite {
            inner = inner.child(
                Label::new("SQLite is an embedded local database file; TLS and SSH tunneling do not apply.")
                    .text_color(cx.theme().muted_foreground),
            );
        } else if editor.template.driver == UiDriver::MongoDb {
            inner = inner.child(
                Label::new("MongoDB TLS parameters are read directly from the connection URI.")
                    .text_color(cx.theme().muted_foreground),
            );
        } else {
            inner = inner
                .child(self.render_labeled_row("TLS mode", self.render_ssl_picker(editor, cx), cx))
                .child(self.render_field_group(editor, &TLS_KEYS, cx))
                .child(
                    div()
                        .pt_3()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(self.render_ssh_toggle(editor, cx))
                        .when(editor.template.ssh_tunnel_enabled, |group| {
                            group.child(self.render_field_group(editor, &SSH_KEYS, cx))
                        }),
                );
        }
        self.render_editor_section("SSL / TLS & SSH Tunnel", false, inner.into_any_element(), cx)
    }

    fn render_schemas_tab(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let inner = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child("Configure schema/table name prefixes shown in Database Explorer."),
            )
            .child(self.render_labeled_row(
                "Include table/schema patterns (comma separated)",
                Input::new(&editor.schema_include_input).small().into_any_element(),
                cx,
            ))
            .child(self.render_labeled_row(
                "Exclude table/schema patterns (comma separated)",
                Input::new(&editor.schema_exclude_input).small().into_any_element(),
                cx,
            ))
            .child(self.render_apply_schema_filter_button(editor, cx));
        self.render_editor_section("Schemas & Object Filter", false, inner.into_any_element(), cx)
    }

    fn render_apply_schema_filter_button(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let has_id = editor.editing_id.is_some();
        let editing_id = editor.editing_id.clone();
        let inc_state = editor.schema_include_input.clone();
        let exc_state = editor.schema_exclude_input.clone();
        Button::new("save-schema-filter")
            .secondary()
            .small()
            .label(if has_id {
                "Apply Schema Filter"
            } else {
                "Save Data Source First"
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(id) = editing_id.clone() else {
                    return;
                };
                let filter = SidebarTableNameFilter {
                    include: split_csv(&inc_state.read(cx).value()),
                    exclude: split_csv(&exc_state.read(cx).value()),
                };
                this.save_table_filters(id, filter, cx);
                this.feedback
                    .notify_success("Schema filter updated", "Updated Explorer table filters.");
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_driver_detail_pane(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let driver = editor.selected_driver;
        let label = DIALOG_DRIVERS
            .iter()
            .find(|(_, d)| *d == driver)
            .map_or("Database Driver", |(name, _)| *name);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .p_5()
            .gap_4()
            .child(self.render_driver_detail_header(driver, label, cx))
            .child(self.render_driver_capabilities_card(driver, cx))
            .into_any_element()
    }

    fn render_driver_detail_header(&self, driver: UiDriver, label: &str, cx: &mut Context<Self>) -> AnyElement {
        let accent = driver_accent_color(driver_accent_key(driver), cx.theme());
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(Icon::new(LucideIcon::Plug).size(px(18.)).text_color(accent))
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .child(label.to_owned()),
                    ),
            )
            .child(
                Button::new("driver-create-source")
                    .primary()
                    .small()
                    .icon(LucideIcon::Plus)
                    .label(format!("New {label} Data Source"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_new_connection_with_driver(driver, None, window, cx);
                        if let Some(ed) = &mut this.editor {
                            ed.category = DialogCategory::DataSources;
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_driver_capabilities_card(&self, driver: UiDriver, cx: &Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let port = default_port_for_driver(driver);
        let tls_label = if matches!(driver, UiDriver::Sqlite | UiDriver::MongoDb) {
            "URI / Local"
        } else {
            "TLS (Require / Verify CA / Full) + SSH Tunnel"
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(tokens::radius_md())
            .bg(palette.shell_bg)
            .border_1()
            .border_color(palette.island_border)
            .child(policy_row("Driver Runtime", "Native Rust async driver (bundled)", cx))
            .child(policy_row(
                "Default Port",
                if port.is_empty() { "Local / URI" } else { port },
                cx,
            ))
            .child(policy_row("TLS / SSH Support", tls_label, cx))
            .into_any_element()
    }

    fn render_cloud_quick_presets(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().flex_wrap().items_center().gap_1p5();
        for (id, label, provider, driver) in [
            ("aws-rds", "AWS RDS", CloudProvider::AwsRds, UiDriver::Postgres),
            (
                "gcp-sql",
                "GCP Cloud SQL",
                CloudProvider::GcpCloudSql,
                UiDriver::Postgres,
            ),
            (
                "azure-sql",
                "Azure SQL",
                CloudProvider::AzureDatabase,
                UiDriver::SqlServer,
            ),
        ] {
            row = row.child(
                Button::new(format!("cloud-preset-{id}"))
                    .secondary()
                    .small()
                    .icon(LucideIcon::Server)
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_new_cloud_connection(provider, driver, window, cx);
                        if let Some(ed) = &mut this.editor {
                            ed.category = DialogCategory::Cloud;
                        }
                        cx.notify();
                    })),
            );
        }
        self.render_editor_section("Cloud Presets", false, row.into_any_element(), cx)
    }

    fn render_editor_section(
        &self,
        title: &str,
        with_divider: bool,
        content: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .w_full()
            .when(with_divider, |el| {
                el.pt_3().border_t_1().border_color(cx.theme().border)
            })
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .font_semibold()
                    .child(Label::new(title.to_owned())),
            )
            .child(content)
            .into_any_element()
    }

    fn render_metadata_group(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let inner = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_labeled_row("Environment", self.render_environment_picker(editor, cx), cx))
            .child(self.render_field_group(editor, &CLOUD_META_KEYS, cx));
        self.render_editor_section("Environment & metadata", false, inner.into_any_element(), cx)
    }

    fn render_labeled_row(&self, title: &str, control: AnyElement, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(title.to_owned()).text_color(cx.theme().muted_foreground)),
            )
            .child(control)
            .into_any_element()
    }

    fn render_field_group(&self, editor: &ConnectionEditor, keys: &[FieldKey], cx: &mut Context<Self>) -> AnyElement {
        let mut fields = div().flex().flex_wrap().gap_3().w_full();
        for key in keys {
            let Some(field) = editor.fields.iter().find(|field| field.key == *key) else {
                continue;
            };
            if !field_visible(field.key, &editor.template) {
                continue;
            }
            let browsable = match field.key {
                FieldKey::Database => editor.template.driver == UiDriver::Sqlite,
                FieldKey::SshPrivateKey
                | FieldKey::SslRootCertPath
                | FieldKey::SslClientCertPath
                | FieldKey::SslClientKeyPath => true,
                _ => false,
            };
            let element = if browsable {
                path_picker::render_path_field(field, editor.template.driver, cx)
            } else {
                render_field(field, editor.template.driver)
            };
            fields = fields.child(element);
        }
        fields.into_any_element()
    }
}

fn policy_row(label: &str, value: &str, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .text_size(tokens::text_caption())
        .child(Label::new(label.to_owned()).text_color(cx.theme().muted_foreground))
        .child(Label::new(value.to_owned()))
        .into_any_element()
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
