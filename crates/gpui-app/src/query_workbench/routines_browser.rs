//! "Browse Routines" dialog: search and filter every function and procedure on this connection.

use db_pro_protocol::UiFunctionSummary;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    radio::{Radio, RadioGroup},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, AnyElement, AppContext as _, Context, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement as _,
    MouseButton, ParentElement as _, Styled as _, Subscription, WeakEntity, Window,
};

use super::routine_run_model::{is_routine_procedure, routine_signature};
use super::routines_browser_model::{filtered_routines, routine_schemas, RoutineKindFilter, ROUTINE_KIND_FILTERS};
use super::QueryWorkbench;
use crate::app::tokens;

pub(super) struct RoutinesBrowserDialog {
    query: Entity<InputState>,
    _query_subscription: Subscription,
    kind: RoutineKindFilter,
    schema: Option<String>,
    focus: FocusHandle,
}

impl QueryWorkbench {
    pub(super) fn open_routines_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search functions and procedures…"));
        let subscription = cx.subscribe(&query, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.sidebar.routines_browser = Some(RoutinesBrowserDialog {
            query,
            _query_subscription: subscription,
            kind: RoutineKindFilter::default(),
            schema: None,
            focus,
        });
        cx.notify();
    }

    fn close_routines_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.routines_browser = None;
        self.sidebar.tree_focus.focus(window, cx);
        cx.notify();
    }

    fn run_routine_from_browser(&mut self, function: UiFunctionSummary, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.routines_browser = None;
        self.open_routine_run_dialog(function, window, cx);
    }

    pub(super) fn render_routines_browser_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.sidebar.routines_browser.as_ref()?;
        let focus = dialog.focus.clone();
        let card = self.render_routines_browser_card(dialog, cx);
        Some(super::routine_run::render_modal_backdrop(
            "routines-browser-backdrop",
            &focus,
            card,
            Self::close_routines_browser,
            cx,
        ))
    }

    fn render_routines_browser_card(&self, dialog: &RoutinesBrowserDialog, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let summary = self.active_tab().query_schema.summary.clone();
        let routines: &[UiFunctionSummary] = summary
            .as_ref()
            .map(|summary| summary.functions.as_slice())
            .unwrap_or(&[]);
        let query = dialog.query.read(cx).value().to_string();
        let schemas = routine_schemas(routines);
        let matches = filtered_routines(routines, &query, dialog.schema.as_deref(), dialog.kind);
        let count_note = format!("{} routine{}", matches.len(), if matches.len() == 1 { "" } else { "s" });
        div()
            .id("routines-browser-dialog")
            .w(tokens::explorer_dialog_width())
            .max_w_full()
            .max_h(tokens::routines_browser_dialog_max_height())
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(colors.border)
            .bg(colors.popover)
            .text_color(colors.popover_foreground)
            .text_size(tokens::text_ui())
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().font_semibold().child("Browse Routines"))
            .child(div().w_full().child(Input::new(&dialog.query)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(render_kind_filter(dialog, cx))
                    .child(div().flex_1())
                    .child(render_schema_filter(dialog, schemas, cx)),
            )
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(colors.muted_foreground)
                    .child(count_note),
            )
            .child(render_routine_matches(
                &matches,
                colors.muted_foreground,
                colors.border,
                cx,
            ))
            .child(
                Button::new("routines-browser-close")
                    .secondary()
                    .small()
                    .label("Close")
                    .on_click(cx.listener(|this, _, window, cx| this.close_routines_browser(window, cx))),
            )
            .into_any_element()
    }
}

fn render_kind_filter(dialog: &RoutinesBrowserDialog, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let selected = ROUTINE_KIND_FILTERS.iter().position(|kind| *kind == dialog.kind);
    let radios = ROUTINE_KIND_FILTERS
        .iter()
        .map(|kind| Radio::new(kind.label()).label(kind.label()))
        .collect::<Vec<_>>();
    RadioGroup::horizontal("routines-browser-kind")
        .children(radios)
        .selected_index(selected)
        .on_change(cx.listener(move |this, index: &usize, _, cx| {
            if let (Some(dialog), Some(kind)) = (&mut this.sidebar.routines_browser, ROUTINE_KIND_FILTERS.get(*index)) {
                dialog.kind = *kind;
            }
            cx.notify();
        }))
        .into_any_element()
}

fn render_schema_filter(
    dialog: &RoutinesBrowserDialog,
    schemas: Vec<String>,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let workbench: WeakEntity<QueryWorkbench> = cx.weak_entity();
    let label = dialog.schema.clone().unwrap_or_else(|| "All schemas".to_owned());
    Button::new("routines-browser-schema")
        .outline()
        .small()
        .label(label)
        .dropdown_menu(move |menu: PopupMenu, _, _| {
            let all = {
                let workbench = workbench.clone();
                PopupMenuItem::new("All schemas").on_click(move |_, _, cx| {
                    let _ = workbench.update(cx, |this, cx| {
                        if let Some(dialog) = &mut this.sidebar.routines_browser {
                            dialog.schema = None;
                        }
                        cx.notify();
                    });
                })
            };
            schemas.iter().fold(menu.item(all), |menu, schema| {
                let workbench = workbench.clone();
                let schema = schema.clone();
                menu.item(PopupMenuItem::new(schema.clone()).on_click(move |_, _, cx| {
                    let schema = schema.clone();
                    let _ = workbench.update(cx, |this, cx| {
                        if let Some(dialog) = &mut this.sidebar.routines_browser {
                            dialog.schema = Some(schema.clone());
                        }
                        cx.notify();
                    });
                }))
            })
        })
        .into_any_element()
}

fn render_routine_matches(
    matches: &[&UiFunctionSummary],
    muted: Hsla,
    border: Hsla,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    if matches.is_empty() {
        return div()
            .text_color(muted)
            .child("No functions or procedures match this search.")
            .into_any_element();
    }
    let mut list = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(tokens::routines_browser_list_min_height())
        .max_h(tokens::routines_browser_list_max_height())
        .overflow_y_scrollbar();
    for (row_index, function) in matches.iter().enumerate() {
        let function = (*function).clone();
        let procedure = is_routine_procedure(&function);
        // `identity_arguments` (not just its length) tells overloads apart; the row index is
        // still mixed in as a defensive tie-breaker for a catalog that ever reports two
        // identical signatures.
        let row_id = format!(
            "routine-{}-{}-{}-{row_index}",
            function.schema, function.name, function.identity_arguments
        );
        let row = div()
            .id(row_id)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(div().truncate().child(routine_signature(&function)))
                    .child(div().text_size(tokens::text_caption()).text_color(muted).child(format!(
                        "{} · {}",
                        function.schema,
                        if procedure { "Procedure" } else { "Function" }
                    ))),
            )
            .child(
                Button::new(("routine-run", row_index))
                    .ghost()
                    .small()
                    .icon(Icon::new(gpui_kit::assets::IconName::Play))
                    .label(if procedure { "Call" } else { "Run" })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run_routine_from_browser(function.clone(), window, cx);
                    })),
            );
        list = list.child(row);
    }
    list.into_any_element()
}
