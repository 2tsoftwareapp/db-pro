use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::{SettingsPanel, MAX_PAGE_SIZE, MIN_PAGE_SIZE};

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl SettingsPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(div().text_size(px(16.)).child(Label::new("Settings")))
            .child(
                Button::new("settings-reload")
                    .secondary()
                    .label(if self.loading { "Loading…" } else { "Reload" })
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
        if let Some(error) = &self.error {
            feedback = feedback.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            );
        }
        if self.saving {
            feedback = feedback.child(muted("Saving settings…".to_owned(), cx));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.loading && self.settings.is_none() {
            return section("Application settings".to_owned())
                .child(muted("Loading settings…".to_owned(), cx))
                .into_any_element();
        }
        let Some(settings) = &self.settings else {
            return section("Application settings".to_owned())
                .child(muted(
                    "Settings are not loaded. Use Reload to read them from the application metadata store.".to_owned(),
                    cx,
                ))
                .child(
                    Button::new("settings-load-empty")
                        .primary()
                        .label("Load settings")
                        .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                )
                .into_any_element();
        };

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_appearance(cx))
            .child(self.render_startup(settings, cx))
            .child(self.render_data_grid(settings, cx))
            .child(self.render_language(settings, cx))
            .into_any_element()
    }

    fn render_appearance(&self, cx: &mut Context<Self>) -> AnyElement {
        section("Appearance".to_owned())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Label::new("Dark mode"))
                            .child(muted(
                                "Applies immediately and is stored in the shared application settings.".to_owned(),
                                cx,
                            )),
                    )
                    .child(
                        Switch::new("settings-dark-mode")
                            .accessibility_label("Dark mode")
                            .checked(cx.theme().is_dark())
                            .disabled(self.loading || self.saving)
                            .on_change(cx.listener(|this, checked, window, cx| {
                                this.set_dark_mode(*checked, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_startup(&self, settings: &db_pro_core::domain::history::Settings, cx: &mut Context<Self>) -> AnyElement {
        let is_default = settings.default_connection_id.as_deref() == Some(self.connection.id.as_str());
        let target = format!(
            "{} · {} · {}",
            self.connection.name, self.connection.driver, self.connection.database
        );
        section("Startup".to_owned())
            .child(muted(format!("Current connection: {target}"), cx))
            .child(muted(
                if is_default {
                    "This connection is the stored startup default.".to_owned()
                } else {
                    "No startup default is stored for this connection.".to_owned()
                },
                cx,
            ))
            .child(
                Button::new("settings-default-connection")
                    .secondary()
                    .label(if is_default {
                        "Clear startup default"
                    } else {
                        "Use this connection on startup"
                    })
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_default_connection(cx))),
            )
            .into_any_element()
    }

    fn render_data_grid(
        &self,
        settings: &db_pro_core::domain::history::Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let input = self
            .page_size_input
            .as_ref()
            .map(|input| {
                div()
                    .w(px(140.))
                    .child(Input::new(input).disabled(self.loading || self.saving))
                    .into_any_element()
            })
            .unwrap_or_else(|| div().into_any_element());
        section("Data grid".to_owned())
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Label::new("Rows per page"))
                            .child(input),
                    )
                    .child(
                        Button::new("settings-save-page-size")
                            .primary()
                            .label(if self.saving { "Saving…" } else { "Save" })
                            .disabled(self.loading || self.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.save_page_size(cx))),
                    ),
            )
            .child(muted(
                format!(
                    "Stored value: {} rows. Allowed range: {MIN_PAGE_SIZE} to {MAX_PAGE_SIZE}.",
                    settings.page_size
                ),
                cx,
            ))
            .into_any_element()
    }

    fn render_language(&self, settings: &db_pro_core::domain::history::Settings, cx: &mut Context<Self>) -> AnyElement {
        let stored_language = if settings.language.trim().is_empty() {
            "en".to_owned()
        } else {
            settings.language.clone()
        };
        let detail = if stored_language.eq_ignore_ascii_case("en") {
            "The GPUI migration currently ships English interface text only.".to_owned()
        } else {
            format!(
                "Stored language `{stored_language}` is not available in the GPUI migration; the interface remains in English."
            )
        };
        section("Language".to_owned())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(Label::new("Interface language"))
                    .child(Label::new("English")),
            )
            .child(muted(detail, cx))
            .into_any_element()
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.reset_load_state();
        self.ensure_loaded(cx);
    }
}

fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

fn muted(text: String, cx: &Context<SettingsPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
