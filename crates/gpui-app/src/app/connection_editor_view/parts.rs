//! Building blocks shared by the connection dialog's panels.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::Button,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _};

use crate::app::connection_fields::{field_visible, render_field_control};
use crate::app::theme::surface_lowest;
use crate::app::{tokens, MigrationShell};
use crate::connection_editor::{ConnectionEditor, FieldKey};
use db_pro_design_tokens as scale;

use super::path_picker;

/// Bordered group of related fields.
pub(super) fn card(cx: &Context<MigrationShell>) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .p_4()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary.opacity(0.4))
}

/// Card title row with a tinted icon and an optional trailing control.
pub(super) fn card_title(
    icon: LucideIcon,
    accent: Hsla,
    title: &'static str,
    trailing: Option<AnyElement>,
    cx: &Context<MigrationShell>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .pb_1p5()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.7))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Icon::new(icon)
                        .with_size(px(scale::DIALOG_ICON_CARD))
                        .text_color(accent),
                )
                .child(
                    div()
                        .text_size(tokens::welcome_ui())
                        .line_height(tokens::dialog_line_body())
                        .font_semibold()
                        .child(title),
                ),
        )
        .when_some(trailing, |row, control| row.child(control))
        .into_any_element()
}

/// A caption above its control.
pub(super) fn labeled(title: impl Into<String>, control: AnyElement, cx: &Context<MigrationShell>) -> gpui_kit::Div {
    let muted = cx.theme().muted_foreground;
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .min_w_0()
        .text_size(tokens::welcome_caption())
        .child(
            div()
                .line_height(tokens::dialog_line_label())
                .font_medium()
                .text_color(muted)
                .child(title.into()),
        )
        .child(control)
}

/// The labelled input for `key`, or nothing when the current driver does not use it.
/// Values copied verbatim into a connection (hosts, names, paths) use the mono face.
pub(super) fn field(
    editor: &ConnectionEditor,
    key: FieldKey,
    cx: &mut Context<MigrationShell>,
) -> Option<gpui_kit::Div> {
    let field = editor.fields.iter().find(|field| field.key == key)?;
    if !field_visible(key, &editor.template) {
        return None;
    }
    let driver = editor.template.driver;
    let browsable = match key {
        FieldKey::Database => matches!(
            driver,
            db_pro_protocol::UiDriver::Sqlite | db_pro_protocol::UiDriver::DuckDb
        ),
        FieldKey::SshPrivateKey
        | FieldKey::SslRootCertPath
        | FieldKey::SslClientCertPath
        | FieldKey::SslClientKeyPath => true,
        _ => false,
    };
    if browsable {
        return Some(div().min_w_0().child(path_picker::render_path_field(field, driver, cx)));
    }
    let mono = !matches!(key, FieldKey::Name | FieldKey::Group | FieldKey::Tags);
    let control = div()
        .text_size(tokens::welcome_ui())
        .when(mono, |view| {
            view.font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::welcome_caption())
        })
        .child(render_field_control(field, cx.theme()))
        .into_any_element();
    Some(labeled(key.label_for_driver(driver), control, cx))
}

/// Dropdown that shows the current choice and applies another one to the editor.
pub(super) fn select<T: Copy + PartialEq + 'static>(
    id: &'static str,
    current: T,
    options: &'static [(T, &'static str)],
    apply: fn(&mut ConnectionEditor, T),
    cx: &Context<MigrationShell>,
) -> AnyElement {
    let label = options
        .iter()
        .find(|(value, _)| *value == current)
        .map_or("Custom", |(_, label)| label);
    let shell = cx.entity().downgrade();
    Button::new(id)
        .outline()
        .w_full()
        .h_9()
        .rounded(cx.theme().radius_lg)
        .bg(surface_lowest(cx.theme()))
        .justify_between()
        .child(div().text_size(tokens::welcome_ui()).font_normal().child(label))
        .dropdown_caret(true)
        .dropdown_menu(move |mut menu: PopupMenu, _, _| {
            for &(value, label) in options {
                let shell = shell.clone();
                menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    let _ = shell.update(cx, |this, cx| {
                        if let Some(editor) = &mut this.editor {
                            apply(editor, value);
                            editor.test_valid = false;
                        }
                        cx.notify();
                    });
                }));
            }
            menu
        })
        .into_any_element()
}

/// Where an icon tile sits, which decides its size and tint.
#[derive(Clone, Copy)]
pub(super) enum TileKind {
    Header,
    Heading,
    Row,
}

/// Tinted square behind an accent icon.
pub(super) fn tile(icon: LucideIcon, accent: Hsla, kind: TileKind, cx: &Context<MigrationShell>) -> gpui_kit::Div {
    let (side, glyph, fill, border) = match kind {
        TileKind::Header => (scale::DIALOG_TILE_HEADER, scale::DIALOG_ICON_HEADER, 0.15, 0.3),
        TileKind::Heading => (scale::DIALOG_TILE_HEADING, scale::DIALOG_ICON_HEADER, 0.15, 0.25),
        TileKind::Row => (scale::DIALOG_TILE_ROW, scale::DIALOG_ICON_ROW, 0.1, 0.2),
    };
    let radius = match kind {
        TileKind::Heading => cx.theme().radius_lg,
        TileKind::Header | TileKind::Row => cx.theme().radius,
    };
    div()
        .size(px(side))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .border_1()
        .border_color(accent.opacity(border))
        .bg(accent.opacity(fill))
        .child(Icon::new(icon).with_size(px(glyph)).text_color(accent))
}

/// A button label in the design's 12px medium; `Button::label` would draw it larger.
pub(super) fn button_label(text: &'static str) -> gpui_kit::Div {
    div().text_size(tokens::welcome_caption()).font_medium().child(text)
}

/// Small bordered label in an accent colour.
pub(super) fn badge(text: impl gpui_kit::IntoElement, accent: Hsla, cx: &Context<MigrationShell>) -> gpui_kit::Div {
    div()
        .px_1p5()
        .py_0p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(accent.opacity(0.3))
        .bg(accent.opacity(0.15))
        .text_color(accent)
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::welcome_caption())
        .line_height(tokens::dialog_line_caption())
        .child(text)
}
