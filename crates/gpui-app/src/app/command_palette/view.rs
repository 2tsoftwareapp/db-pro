//! Quick Open & Command Palette overlay rendering (Search Everywhere fixed-height modal).

use crate::app::theme::islands_palette;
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

const PALETTE_MODAL_WIDTH: f32 = 680.0;
const PALETTE_MODAL_HEIGHT: f32 = 500.0;

impl MigrationShell {
    pub(in crate::app) fn render_palette(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.palette.state.clone()?;
        let (entries, placeholder) = self.resolve_palette_entries(cx);
        let selected_preview = resolve_selected_preview(state.read(cx).selected_index(), &entries);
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
                .child(self.render_palette_card(command, selected_preview.as_ref(), is_commands, cx))
                .into_any_element(),
        )
    }

    fn render_palette_card(
        &self,
        command: Command,
        selected_preview: Option<&PaletteEntry>,
        is_commands: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
            .child(render_preview_strip(selected_preview, cx))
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
        let trimmed = self.palette.query.trim_start();
        let command_prefix_query = trimmed.strip_prefix('>');
        let effective_actions = self.is_actions_or_commands();
        let entries = if effective_actions {
            let filter = command_prefix_query.unwrap_or(&self.palette.query);
            rank_command_entries(self.build_command_entries(cx), filter)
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

    fn build_palette_command(
        &self,
        state: &gpui_kit::Entity<gpui_kit::component::command::CommandState>,
        entries: Vec<PaletteEntry>,
        placeholder: String,
        cx: &mut Context<Self>,
    ) -> Command {
        let items: Vec<CommandItem> = entries.iter().map(|entry| palette_entry_to_item(entry, cx)).collect();
        let confirm = cx.weak_entity();
        let cancel = cx.weak_entity();
        let on_query_entity = cx.weak_entity();
        let on_select_entity = cx.weak_entity();

        Command::new(state)
            .items(items)
            .filterable(false)
            .placeholder(placeholder)
            .h_full()
            .max_h(px(360.))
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
            .on_select(move |_, _, cx| {
                let _ = on_select_entity.update(cx, |_, cx| cx.notify());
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

fn resolve_selected_preview(selected: Option<IndexPath>, entries: &[PaletteEntry]) -> Option<PaletteEntry> {
    selected
        .and_then(|idx| entries.get(idx.row))
        .or_else(|| entries.first())
        .cloned()
}

fn render_preview_strip(entry: Option<&PaletteEntry>, cx: &App) -> AnyElement {
    let palette = islands_palette(cx.theme());
    let content = entry.map_or_else(
        || {
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child("No matching items in selected scope")
                .into_any_element()
        },
        |entry| render_preview_content(entry, cx),
    );

    div()
        .flex()
        .items_center()
        .h(px(28.))
        .flex_shrink_0()
        .px_3()
        .bg(palette.shell_bg)
        .border_t_1()
        .border_color(palette.island_border)
        .child(content)
        .into_any_element()
}

fn render_preview_content(entry: &PaletteEntry, cx: &App) -> AnyElement {
    let detail = if entry.preview_detail.is_empty() {
        entry.subtitle.as_str()
    } else {
        entry.preview_detail.as_str()
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_w(px(0.))
        .w_full()
        .child(Icon::new(entry.icon).xsmall().text_color(cx.theme().muted_foreground))
        .child(
            div()
                .text_size(tokens::text_caption())
                .font_medium()
                .text_color(cx.theme().foreground)
                .child(entry.title.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(detail.to_owned()),
        )
        .into_any_element()
}

fn render_palette_footer(is_commands: bool, cx: &App) -> AnyElement {
    let primary_action = if is_commands { "↵ Run" } else { "↵ Open" };
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_shrink_0()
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
