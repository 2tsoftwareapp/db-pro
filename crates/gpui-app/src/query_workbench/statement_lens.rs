//! Run controls and state in the editor's right gutter, one set per statement.
//!
//! The editor positions its rows while it is being laid out, so the controls are
//! placed by an element that follows it in the tree and reads the same frame's
//! row bounds. They never lag behind scrolling or editing.

use std::{rc::Rc, time::Instant};

use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        button::{Button, ButtonVariants},
        input::EditorState,
        ActiveTheme as _, Icon, Sizable as _,
    },
    div, fill,
    gpui::prelude::FluentBuilder as _,
    outline, point, px, size, AnyElement, App, AvailableSpace, BorderStyle, Bounds, ContentMask, Context, Entity, Hsla,
    IntoElement, ParentElement as _, Pixels, Styled as _, WeakEntity, Window,
};

use super::{
    query_failure::explain_logic_prompt,
    statement_sections::{format_elapsed, result_metric, StatementRun, StatementSection},
    QueryWorkbench, WorkbenchEvent,
};
use crate::app::{theme::error_accent, tokens};

pub(super) const LENS_GUTTER_WIDTH: Pixels = px(200.);

#[derive(Clone)]
struct Lens {
    section: StatementSection,
    run: Option<StatementRun>,
    current: bool,
}

/// What the layout pass hands to the paint pass.
struct PlacedLenses {
    viewport: Bounds<Pixels>,
    gutter: Bounds<Pixels>,
    frame: Option<(Bounds<Pixels>, Hsla)>,
    controls: Vec<AnyElement>,
}

impl QueryWorkbench {
    pub(super) fn render_statement_lenses(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.active_tab();
        if tab.sections.is_empty() {
            return None;
        }
        let current = tab.current_section(cx).map(|section| section.number);
        let lenses = lenses_by_row(
            tab.sections
                .iter()
                .map(|section| Lens {
                    run: tab.runs.get(&section.key),
                    current: Some(section.number) == current,
                    section: section.clone(),
                })
                .collect(),
        );
        let editor = tab.editor.clone();
        let busy = tab.running_request.is_some();
        let workbench = cx.weak_entity();
        Some(
            gpui_kit::canvas(
                move |bounds, window, cx| place_lenses(&lenses, &editor, busy, &workbench, bounds, window, cx),
                |_, placed, window, cx| {
                    let mask = ContentMask {
                        bounds: placed.viewport,
                    };
                    window.with_content_mask(Some(mask), |window| {
                        if let Some((bounds, color)) = placed.frame {
                            window.paint_quad(fill(bounds, color.opacity(0.05)).corner_radii(tokens::radius_sm()));
                            window.paint_quad(
                                outline(bounds, color.opacity(0.7), BorderStyle::Solid)
                                    .corner_radii(tokens::radius_sm()),
                            );
                        }
                    });
                    let mask = ContentMask { bounds: placed.gutter };
                    window.with_content_mask(Some(mask), |window| {
                        for mut controls in placed.controls {
                            controls.paint(window, cx);
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }

    fn ask_agent_about_section(&mut self, section: &StatementSection, cx: &mut Context<Self>) {
        let prompt = explain_logic_prompt(&self.connection.driver, section.text());
        cx.emit(WorkbenchEvent::AskAgent(prompt));
    }
}

/// One set of controls per editor row: statements that share a row would draw on
/// top of each other, so the current one wins and the toolbar runs the rest.
fn lenses_by_row(lenses: Vec<Lens>) -> Rc<Vec<Lens>> {
    let mut kept: Vec<Lens> = Vec::with_capacity(lenses.len());
    for lens in lenses {
        match kept.last_mut() {
            Some(previous) if previous.section.rows.end > lens.section.rows.start => {
                if lens.current {
                    *previous = lens;
                }
            }
            _ => kept.push(lens),
        }
    }
    Rc::new(kept)
}

fn place_lenses(
    lenses: &[Lens],
    editor: &Entity<EditorState>,
    busy: bool,
    workbench: &WeakEntity<QueryWorkbench>,
    editor_panel: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> PlacedLenses {
    let viewport = editor.read(cx).input_bounds();
    let gutter = lens_gutter_bounds(editor_panel, viewport);
    let mut placed = PlacedLenses {
        viewport,
        gutter,
        frame: None,
        controls: Vec::new(),
    };
    let Some(visible) = editor.read(cx).visible_row_range() else {
        return placed;
    };
    let mask = ContentMask { bounds: gutter };
    for lens in lenses {
        let rows = lens.section.rows.start.max(visible.start)..lens.section.rows.end.min(visible.end);
        if rows.is_empty() {
            continue;
        }
        let bounds = {
            let state = editor.read(cx);
            state.row_bounds(rows.start).zip(state.row_bounds(rows.end - 1))
        };
        let Some((first, last)) = bounds else {
            continue;
        };
        if lens.current {
            let color = if matches!(lens.run, Some(StatementRun::Failed { .. })) {
                error_accent(cx.theme())
            } else {
                cx.theme().blue
            };
            let inset = tokens::query_frame_inset();
            placed.frame = Some((
                Bounds::from_corners(
                    point(viewport.left() + inset, first.top()),
                    point(viewport.right() - inset, last.bottom()),
                ),
                color,
            ));
        }
        let controls_width = gutter.size.width - tokens::query_lens_inset();
        if controls_width <= px(0.) {
            continue;
        }
        let mut controls = render_controls(
            lens,
            controls_width,
            editor_panel.size.width >= tokens::query_lens_full_width(),
            busy,
            workbench,
            cx,
        );
        window.with_content_mask(Some(mask), |window| {
            let area = controls.layout_as_root(
                size(AvailableSpace::Definite(controls_width), AvailableSpace::MinContent),
                window,
                cx,
            );
            let row_height = editor.read(cx).line_height().unwrap_or(first.size.height);
            let origin = point(gutter.left(), first.top() + (row_height - area.height) / 2.);
            controls.prepaint_at(origin, window, cx);
        });
        placed.controls.push(controls);
    }
    placed
}

fn lens_gutter_bounds(editor_panel: Bounds<Pixels>, viewport: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::from_corners(
        point(
            (editor_panel.right() - LENS_GUTTER_WIDTH).max(viewport.right()),
            viewport.top(),
        ),
        point(editor_panel.right(), viewport.bottom()),
    )
}

fn render_controls(
    lens: &Lens,
    width: Pixels,
    show_logic: bool,
    busy: bool,
    workbench: &WeakEntity<QueryWorkbench>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let running = matches!(lens.run, Some(StatementRun::Running { .. }));
    let failed = matches!(lens.run, Some(StatementRun::Failed { .. }));
    let state = lens.run.map(|run| state_label(run, cx));
    div()
        .flex()
        .items_center()
        .justify_end()
        .w(width)
        .gap_1p5()
        .pl_1p5()
        .when(!busy && !failed && show_logic, |row| {
            row.child(logic_button(lens, workbench, cx))
        })
        .children(state.map(|(text, color)| {
            div()
                .min_w_0()
                .text_size(tokens::text_caption())
                .font_family(theme.mono_font_family.clone())
                .text_color(color)
                .truncate()
                .child(text)
        }))
        .when(running, |row| row.child(stop_button(lens, workbench)))
        .when(!busy, |row| row.child(run_button(lens, failed, workbench)))
        .into_any_element()
}

fn state_label(run: StatementRun, cx: &App) -> (String, Hsla) {
    let theme = cx.theme();
    match run {
        StatementRun::Queued => ("Queued".to_owned(), theme.muted_foreground),
        StatementRun::Running { since } => (
            format!("Running · {}", format_elapsed(Instant::now().duration_since(since))),
            theme.blue,
        ),
        StatementRun::Done { elapsed, rows } => (result_metric(rows, elapsed), theme.success),
        StatementRun::Failed { line } => (
            line.map_or_else(|| "Error".to_owned(), |line| format!("Error · Ln {line}")),
            error_accent(theme),
        ),
    }
}

fn logic_button(lens: &Lens, workbench: &WeakEntity<QueryWorkbench>, cx: &App) -> Button {
    let workbench = workbench.clone();
    let section = lens.section.clone();
    Button::new(("statement-logic", section.number))
        .outline()
        .xsmall()
        .icon(Icon::new(LucideIcon::Sparkles).text_color(cx.theme().magenta))
        .when(!matches!(lens.run, Some(StatementRun::Done { .. })), |button| {
            button.label("Logic")
        })
        .accessibility_label("Explain statement logic")
        .tooltip(format!("Ask the Agent to explain §{}", section.number))
        .on_click(move |_, _, cx| {
            let _ = workbench.update(cx, |this, cx| this.ask_agent_about_section(&section, cx));
        })
}

fn stop_button(lens: &Lens, workbench: &WeakEntity<QueryWorkbench>) -> Button {
    let workbench = workbench.clone();
    Button::new(("statement-stop", lens.section.number))
        .danger()
        .outline()
        .xsmall()
        .icon(LucideIcon::Square)
        .label("Stop")
        .tooltip("Cancel the running query (Esc)")
        .on_click(move |_, _, cx| {
            let _ = workbench.update(cx, |this, cx| {
                this.cancel();
                cx.notify();
            });
        })
}

fn run_button(lens: &Lens, failed: bool, workbench: &WeakEntity<QueryWorkbench>) -> Button {
    let workbench = workbench.clone();
    let section = lens.section.clone();
    let button = Button::new(("statement-run", section.number))
        .xsmall()
        .icon(LucideIcon::Play)
        .when(!matches!(lens.run, Some(StatementRun::Done { .. })), |button| {
            button.label(if failed { "Retry" } else { "Run" })
        })
        .accessibility_label(if failed { "Retry" } else { "Run" })
        .tooltip(format!("Run §{} only", section.number));
    let button = if lens.current {
        button.primary()
    } else {
        button.outline()
    };
    button.on_click(move |_, window, cx| {
        let _ = workbench.update(cx, |this, cx| {
            this.focus_editor(window, cx);
            this.run_section(&section, cx);
            cx.notify();
        });
    })
}

#[cfg(test)]
#[path = "tests/statement_lens_tests.rs"]
mod tests;
