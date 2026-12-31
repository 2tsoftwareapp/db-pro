//! Quick Open & Command Palette overlay rendering (Search Everywhere fixed-height modal).

use crate::app::tokens;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    command::{Command, CommandItem},
    kbd::Kbd,
    label::Label,
    ActiveTheme as _, Icon, IndexPath, Sizable as _,
};
use gpui_kit::{
    div, px, AnyElement, App, Context, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement as _,
    KeyDownEvent, ParentElement as _, StatefulInteractiveElement as _, Styled as _, StyledText, Window,
};

use super::candidates::{rank_command_entries, title_match_ranges};
use super::{PaletteEntry, PaletteMode, QuickOpenScope};
use crate::app::i18n::tr;
use crate::app::keybindings::{format_chord_label, parse_chord};
use crate::app::MigrationShell;

const PALETTE_MODAL_WIDTH: f32 = 680.0;
const PALETTE_MODAL_HEIGHT: f32 = 500.0;

impl MigrationShell {
    pub(in crate::app) fn render_palette(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.palette.state.clone()?;
        let (entries, placeholder) = self.resolve_palette_entries(cx);
        let command = self.build_palette_command(&state, entries, placeholder, cx);
        let is_commands = self.is_actions_or_commands();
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
                .child(self.render_palette_card(command, is_commands, cx))
                .into_any_element(),
        )
    }

    fn render_palette_card(&self, command: Command, is_commands: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("command-palette")
            .flex()
            .flex_col()
            .w(px(PALETTE_MODAL_WIDTH))
            .h(px(PALETTE_MODAL_HEIGHT))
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
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(command),
            )
            .child(render_palette_footer(is_commands, cx))
            .into_any_element()
    }

    fn is_actions_or_commands(&self) -> bool {
        matches!(
            self.palette.mode,
            PaletteMode::Commands
                | PaletteMode::QuickOpen {
                    scope: QuickOpenScope::Actions
                }
        ) || self.palette.query.trim_start().starts_with('>')
    }

    fn resolve_palette_entries(&mut self, cx: &Context<Self>) -> (Vec<PaletteEntry>, String) {
        let effective_actions = self.is_actions_or_commands();
        let entries = if effective_actions {
            rank_command_entries(self.build_command_entries(cx), self.palette_filter())
        } else if let PaletteMode::QuickOpen { scope } = self.palette.mode {
            let query = self.palette.query.clone();
            self.build_quick_open_entries(scope, &query, cx)
        } else {
            Vec::new()
        };
        let placeholder = if effective_actions {
            tr("gpui.commands_placeholder")
        } else {
            tr("gpui.quick_open_placeholder")
        };
        (entries, placeholder)
    }

    fn palette_filter(&self) -> &str {
        let query = self.palette.query.trim_start();
        query.strip_prefix('>').unwrap_or(query)
    }

    fn build_palette_command(
        &self,
        state: &gpui_kit::Entity<gpui_kit::component::command::CommandState>,
        entries: Vec<PaletteEntry>,
        placeholder: String,
        cx: &mut Context<Self>,
    ) -> Command {
        let filter = self.palette_filter();
        let items: Vec<_> = entries
            .iter()
            .map(|entry| palette_entry_to_item(entry, filter, cx))
            .collect();
        let confirm = cx.weak_entity();
        let cancel = cx.weak_entity();
        let on_query_entity = cx.weak_entity();

        Command::new(state)
            .items(items)
            .filterable(false)
            .placeholder(placeholder)
            .h_full()
            .max_h(px(PALETTE_MODAL_HEIGHT))
            .empty(|_, _, cx| {
                div()
                    .px_3()
                    .py_2()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(tr("gpui.palette_empty"))
            })
            .bordered(false)
            .on_query(move |query, _, cx| {
                let query = query.to_owned();
                let _ = on_query_entity.update(cx, |shell, cx| {
                    let jumped_actions = query.trim_start().starts_with('>')
                        && !matches!(
                            shell.palette.mode,
                            PaletteMode::QuickOpen {
                                scope: QuickOpenScope::Actions
                            } | PaletteMode::Commands
                        );
                    if jumped_actions {
                        shell.palette.mode = PaletteMode::QuickOpen {
                            scope: QuickOpenScope::Actions,
                        };
                    }
                    if shell.palette.query != query || jumped_actions {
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
            })
    }

    fn render_palette_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_commands_mode =
            matches!(self.palette.mode, PaletteMode::Commands) || self.palette.query.trim_start().starts_with('>');
        let mode_tabs = div()
            .flex()
            .items_center()
            .gap_1()
            .child(mode_chip(
                "palette-mode-quick-open",
                &tr("gpui.palette_quick_open"),
                !is_commands_mode,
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
                is_commands_mode,
                cx.listener(|this, _, _, cx| {
                    this.palette.mode = PaletteMode::Commands;
                    cx.notify();
                }),
            ));

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_1p5()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(div().flex().items_center().justify_between().gap_2().child(mode_tabs))
            .children(self.render_scope_chips(cx))
            .into_any_element()
    }

    fn render_scope_chips(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let active_scope = match self.palette.mode {
            PaletteMode::QuickOpen { scope } => {
                if self.palette.query.trim_start().starts_with('>') {
                    QuickOpenScope::Actions
                } else {
                    scope
                }
            }
            PaletteMode::Commands => QuickOpenScope::Actions,
        };
        let mut scopes = div().flex().flex_wrap().items_center().gap_1();
        for candidate in QuickOpenScope::ALL {
            let id = format!("quick-open-scope-{}", candidate.label().to_ascii_lowercase());
            let localized = candidate.localized_label();
            scopes = scopes.child(mode_chip(
                id,
                &localized,
                active_scope == candidate,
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
    let hint = if is_commands {
        "gpui.palette_commands_footer_hint"
    } else {
        "gpui.palette_footer_hint"
    };
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .px_3()
        .py_1p5()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .text_size(tokens::text_badge())
        .child(Label::new(tr(hint)).text_color(cx.theme().muted_foreground))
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

fn palette_entry_to_item(entry: &PaletteEntry, query: &str, cx: &App) -> CommandItem {
    let icon = entry.icon;
    let title = entry.title.clone();
    let subtitle = entry.subtitle.clone();
    let shortcut = entry.shortcut.clone();
    let is_macos = cx.platform_info().is_mac();
    let ranges = title_match_ranges(query, &title);
    let match_style = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..Default::default()
    };
    CommandItem::new()
        .label(title.clone())
        .keywords([subtitle.clone()])
        .child(move |_, cx| {
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .min_w(px(0.))
                .child(
                    div()
                        .flex_shrink_0()
                        .child(Icon::new(icon).small().text_color(cx.theme().muted_foreground)),
                )
                .child(
                    div().min_w(px(0.)).truncate().text_size(tokens::text_ui()).child(
                        StyledText::new(title.clone())
                            .with_highlights(ranges.iter().cloned().map(|range| (range, match_style))),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(tokens::text_badge())
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle.clone()),
                );
            if let Some(token) = &shortcut {
                let kbd = match parse_chord(token) {
                    Some(chord) => Kbd::new(chord.to_keystroke(is_macos)),
                    None => Kbd::label(format_chord_label(token, is_macos)),
                };
                row = row.child(div().flex_shrink_0().child(kbd));
            }
            row
        })
}
