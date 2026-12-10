//! Quick Open & Command Palette overlay rendering.

use crate::app::tokens;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    command::{Command, CommandItem},
    kbd::Kbd,
    label::Label,
    ActiveTheme as _, Icon, IndexPath, Sizable as _, StyledExt as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Context, InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
};

use super::candidates::rank_command_entries;
use super::{PaletteEntry, PaletteMode, QuickOpenScope};
use crate::app::i18n::tr;
use crate::app::keybindings::{format_chord_label, parse_chord};
use crate::app::MigrationShell;

impl MigrationShell {
    pub(in crate::app) fn render_palette(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let command = self.build_palette_command(cx)?;
        let is_commands =
            matches!(self.palette.mode, PaletteMode::Commands) || self.palette.query.trim_start().starts_with('>');
        let scrim = gpui_kit::black().opacity(if cx.theme().is_dark() { 0.56 } else { 0.30 });
        Some(
            div()
                .id("command-palette-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(scrim)
                .flex()
                .justify_center()
                .items_start()
                .pt(px(84.))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.palette.state = None;
                    this.palette.query.clear();
                    cx.notify();
                }))
                .child(
                    div()
                        .id("command-palette")
                        .w(px(660.))
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded(cx.theme().radius_lg)
                        .shadow_xl()
                        .overflow_hidden()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                            if event.keystroke.key == "tab" {
                                this.cycle_palette_scope(event.keystroke.modifiers.shift);
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }))
                        .child(self.render_palette_header(cx))
                        .child(command)
                        .child(render_palette_footer(is_commands, cx)),
                )
                .into_any_element(),
        )
    }

    fn resolve_palette_entries(&self, cx: &Context<Self>) -> (Vec<PaletteEntry>, String) {
        let trimmed = self.palette.query.trim_start();
        let command_prefix_query = trimmed.strip_prefix('>');
        let effective_commands = matches!(self.palette.mode, PaletteMode::Commands) || command_prefix_query.is_some();
        let entries = if effective_commands {
            let filter = command_prefix_query.unwrap_or(&self.palette.query);
            rank_command_entries(self.build_command_entries(cx), filter)
        } else if let PaletteMode::QuickOpen { scope } = self.palette.mode {
            self.build_quick_open_entries(scope, &self.palette.query, cx)
        } else {
            Vec::new()
        };
        let placeholder = if effective_commands {
            tr("gpui.commands_placeholder")
        } else {
            tr("gpui.quick_open_placeholder")
        };
        (entries, placeholder)
    }

    fn build_palette_command(&self, cx: &mut Context<Self>) -> Option<Command> {
        let state = self.palette.state.as_ref()?;
        let (entries, placeholder) = self.resolve_palette_entries(cx);
        let items: Vec<CommandItem> = entries.iter().map(|entry| palette_entry_to_item(entry, cx)).collect();
        let confirm = cx.weak_entity();
        let cancel = cx.weak_entity();
        let on_query_entity = cx.weak_entity();

        Some(
            Command::new(state)
                .items(items)
                .filterable(false)
                .placeholder(placeholder)
                .max_h(px(360.))
                .bordered(false)
                .on_query(move |query, _, cx| {
                    let query = query.to_owned();
                    let _ = on_query_entity.update(cx, |shell, cx| {
                        if shell.palette.query != query {
                            shell.palette.query = query;
                            cx.notify();
                        }
                    });
                })
                .on_confirm(move |index: IndexPath, window, cx| {
                    if let Some(entry) = entries.get(index.row).cloned() {
                        let _ = confirm.update(cx, |shell, cx| shell.run_palette_action(entry.action, window, cx));
                    }
                })
                .on_cancel(move |_, cx| {
                    let _ = cancel.update(cx, |shell, cx| {
                        shell.palette.state = None;
                        shell.palette.query.clear();
                        cx.notify();
                    });
                }),
        )
    }

    fn render_palette_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_commands =
            matches!(self.palette.mode, PaletteMode::Commands) || self.palette.query.trim_start().starts_with('>');
        let mode_tabs = div()
            .flex()
            .items_center()
            .gap_1()
            .child(mode_chip(
                "palette-mode-quick-open",
                &tr("gpui.palette_quick_open"),
                !is_commands,
                cx.listener(|this, _, _, cx| {
                    this.palette.mode = PaletteMode::QuickOpen {
                        scope: QuickOpenScope::All,
                    };
                    cx.notify();
                }),
            ))
            .child(mode_chip(
                "palette-mode-commands",
                &tr("gpui.palette_commands"),
                is_commands,
                cx.listener(|this, _, _, cx| {
                    this.palette.mode = PaletteMode::Commands;
                    cx.notify();
                }),
            ));

        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(div().flex().items_center().justify_between().gap_2().child(mode_tabs))
            .children((!is_commands).then(|| self.render_scope_chips(cx)).flatten())
            .into_any_element()
    }

    fn render_scope_chips(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let PaletteMode::QuickOpen { scope } = self.palette.mode else {
            return None;
        };
        let mut scopes = div().flex().items_center().gap_1();
        for candidate in QuickOpenScope::ALL {
            let id = format!("quick-open-scope-{}", candidate.label().to_ascii_lowercase());
            let localized = candidate.localized_label();
            scopes = scopes.child(mode_chip(
                id,
                &localized,
                scope == candidate,
                cx.listener(move |this, _, _, cx| {
                    this.palette.mode = PaletteMode::QuickOpen { scope: candidate };
                    cx.notify();
                }),
            ));
        }
        Some(scopes.into_any_element())
    }
}

fn render_palette_footer(is_commands: bool, cx: &App) -> AnyElement {
    let primary_action = if is_commands { "↵ Run" } else { "↵ Open" };
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .py_1p5()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .text_size(tokens::text_badge())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(tr("gpui.palette_footer_hint")).text_color(cx.theme().muted_foreground))
        .child(
            div()
                .text_size(tokens::text_badge())
                .font_medium()
                .text_color(cx.theme().foreground)
                .child(Label::new(primary_action)),
        )
        .into_any_element()
}

fn mode_chip(
    id: impl Into<gpui_kit::ElementId>,
    label: &str,
    active: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let btn = Button::new(id).xsmall().label(label.to_owned()).on_click(on_click);
    if active {
        btn.primary().into_any_element()
    } else {
        btn.ghost().into_any_element()
    }
}

fn palette_entry_to_item(entry: &PaletteEntry, cx: &App) -> CommandItem {
    let icon = entry.icon;
    let title = entry.title.clone();
    let subtitle = entry.subtitle.clone();
    let shortcut = entry.shortcut.clone();
    let is_macos = cx.platform_info().is_mac();
    let mut item = CommandItem::new().label(title.clone()).keywords([subtitle.clone()]);
    item = item.child(move |_, cx| {
        let mut row = div().flex().items_center().justify_between().gap_3().w_full().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w(px(0.))
                .flex_1()
                .child(Icon::new(icon).small().text_color(cx.theme().muted_foreground))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_size(tokens::text_ui())
                                .truncate()
                                .child(Label::new(title.clone())),
                        )
                        .when(!subtitle.is_empty(), |col| {
                            col.child(
                                div()
                                    .text_size(tokens::text_badge())
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(Label::new(subtitle.clone()).text_color(cx.theme().muted_foreground)),
                            )
                        }),
                ),
        );
        if let Some(token) = &shortcut {
            let kbd = match parse_chord(token) {
                Some(chord) => Kbd::new(chord.to_keystroke(is_macos)),
                None => Kbd::label(format_chord_label(token, is_macos)),
            };
            row = row.child(kbd);
        }
        row
    });
    item
}
