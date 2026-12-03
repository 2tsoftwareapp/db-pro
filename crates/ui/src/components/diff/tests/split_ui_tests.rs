use super::super::model::{build_review_diff, build_unified_diff, DiffOptions, ReviewDiffInput};
use super::*;
use crate::DbProTheme;

fn text_rects(shapes: &[egui::epaint::ClippedShape], text: &str) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|clipped| shape_text_rect(&clipped.shape, text))
        .collect()
}

fn text_rect(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<egui::Rect> {
    text_rects(shapes, text).into_iter().next()
}

fn shape_text_rect(shape: &egui::epaint::Shape, text: &str) -> Option<egui::Rect> {
    match shape {
        egui::epaint::Shape::Vec(shapes) => shapes.iter().find_map(|shape| shape_text_rect(shape, text)),
        egui::epaint::Shape::Text(shape) if shape.galley.job.text == text => {
            Some(egui::Rect::from_min_size(shape.pos, shape.galley.size()))
        }
        _ => None,
    }
}

fn two_hunk_diff() -> UnifiedDiff {
    build_unified_diff(
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine",
        "one\ntwo\nTHREE\nfour\nfive\nsix\nSEVEN\neight\nnine",
        DiffOptions { context_lines: 1 },
    )
}

#[test]
fn empty_and_stale_diffs_have_distinct_messages() {
    let empty = build_unified_diff("same", "same", DiffOptions::default());
    let stale = build_review_diff(
        ReviewDiffInput {
            expected_base: "old",
            current_base: "changed",
            proposed: "new",
        },
        DiffOptions::default(),
    );

    assert_eq!(split_viewer_message(&empty), Some("No changes to display."));
    assert_eq!(
        split_viewer_message(&stale),
        Some("This diff is stale. Refresh the review before applying changes.")
    );
    assert_eq!(split_viewer_message(&two_hunk_diff()), None);
}

#[test]
fn split_panes_share_row_geometry_for_synchronized_scroll() {
    let row = egui::Rect::from_min_size(egui::Pos2::new(10.0, 20.0), egui::vec2(600.0, 20.0));
    let (old, new) = split_pane_rects(row, 8.0);

    assert_eq!(old.top(), row.top());
    assert_eq!(old.bottom(), row.bottom());
    assert_eq!(new.top(), row.top());
    assert_eq!(new.bottom(), row.bottom());
    assert_eq!(new.left() - old.right(), 8.0);
    assert_eq!(old.width(), new.width());
}

#[test]
fn hunk_navigation_targets_the_shared_row_offset() {
    let split = build_split_diff(&two_hunk_diff());

    assert_eq!(hunk_scroll_offset(&split, 0), 0.0);
    assert_eq!(hunk_scroll_offset(&split, 1), 20.0);
    assert_eq!(hunk_scroll_offset(&split, 2), 20.0);
}

#[test]
fn split_viewer_renders_empty_light_and_dark_states() {
    for theme in [DbProTheme::light(), DbProTheme::dark()] {
        let ctx = egui::Context::default();
        DbProTheme::install_fonts(&ctx);
        let empty = build_unified_diff("same", "same", DiffOptions::default());

        let _ = crate::test_frame::frame(&ctx, Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response = SplitDiffViewer::new("review.sql", &empty, theme).show(ui);
                assert!(response.rect.width() > 0.0);
                assert!(response.rect.height() > 0.0);
            });
        });
    }
}

#[test]
fn split_viewer_renders_stale_state_without_rows() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let stale = build_review_diff(
        ReviewDiffInput {
            expected_base: "old",
            current_base: "changed",
            proposed: "new",
        },
        DiffOptions::default(),
    );

    let _ = crate::test_frame::frame(&ctx, Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let response = SplitDiffViewer::new("review.rs", &stale, DbProTheme::dark()).show(ui);
            assert!(response.rect.width() > 0.0);
            assert!(response.rect.height() > 0.0);
        });
    });
}

fn show_split(ui: &mut egui::Ui, diff: &UnifiedDiff, theme: DbProTheme) {
    egui::CentralPanel::default().show(ui, |ui| {
        SplitDiffViewer::new("review.sql", diff, theme).show(ui);
    });
}

#[test]
fn context_rows_keep_independent_old_and_new_line_numbers() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let theme = DbProTheme::light();
    let diff = build_unified_diff(
        "one\ntwo\nthree\nfour\nfive",
        "zero\none\ntwo\nTHREE\nfour\nfive",
        DiffOptions { context_lines: 3 },
    );
    let split = build_split_diff(&diff);

    let _ = crate::test_frame::frame(&ctx, Default::default(), |ui| {
        let (rows, _) = prepare_split_rows(ui, &split, Some(ReviewLanguage::Sql), 3, &theme);
        let row = rows
            .iter()
            .find(|row| row.row.old.as_ref().is_some_and(|line| line.content == "four"))
            .expect("context row after insertion");
        assert_eq!(row.old.as_ref().and_then(|pane| pane.line_number), Some(4));
        assert_eq!(row.new.as_ref().and_then(|pane| pane.line_number), Some(5));
    });
}

#[test]
fn split_syntax_highlighting_preserves_both_pane_text_and_monospace_layout() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let theme = DbProTheme::dark();
    for (language, before, after) in [
        (ReviewLanguage::Sql, "SELECT id FROM users", "SELECT id FROM accounts"),
        (
            ReviewLanguage::Rust,
            "fn main() { let value = 1; }",
            "fn main() { let value = 2; }",
        ),
        (ReviewLanguage::Json, r#"{"active":true}"#, r#"{"active":false}"#),
        (
            ReviewLanguage::Yaml,
            "active: true\ncount: 1\n",
            "active: false\ncount: 2\n",
        ),
    ] {
        let diff = build_unified_diff(before, after, DiffOptions::default());
        let split = build_split_diff(&diff);
        let _ = crate::test_frame::frame(&ctx, Default::default(), |ui| {
            let (rows, _) = prepare_split_rows(ui, &split, Some(language), 3, &theme);
            for row in rows {
                for pane in [row.old, row.new].into_iter().flatten() {
                    let expected = if pane.visual.marker == "-" {
                        before
                            .lines()
                            .find(|line| row.row.old.as_ref().is_some_and(|source| source.content == *line))
                    } else if pane.visual.marker == "+" {
                        after
                            .lines()
                            .find(|line| row.row.new.as_ref().is_some_and(|source| source.content == *line))
                    } else {
                        row.row.old.as_ref().map(|source| source.content.as_str())
                    };
                    if let Some(expected) = expected {
                        assert_eq!(pane.galley.job.text, expected);
                    }
                    assert!(
                        pane.galley.job.sections.len() > 1,
                        "{language:?}: {}",
                        pane.galley.job.text
                    );
                    assert!(pane
                        .galley
                        .job
                        .sections
                        .iter()
                        .all(|section| { section.format.font_id == FontId::monospace(DIFF_CONTENT_FONT_SIZE) }));
                }
            }
        });
    }
}

#[test]
fn one_wheel_event_moves_both_panes_by_the_same_offset() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let theme = DbProTheme::light();
    let before = (1..=80)
        .map(|line| format!("context {line:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut after_lines = (1..=80).map(|line| format!("context {line:02}")).collect::<Vec<_>>();
    after_lines[39] = "context 40 changed".to_owned();
    let after = after_lines.join("\n");
    let diff = build_unified_diff(&before, &after, DiffOptions { context_lines: 100 });
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let initial = crate::test_frame::frame(
        &ctx,
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ctx| show_split(ctx, &diff, theme),
    );
    let mut positions = text_rects(&initial.shapes, "context 10");
    positions.sort_by_key(|rect| rect.left().to_bits());
    assert_eq!(positions.len(), 2, "context text must appear in both panes");

    let wheel = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![
            egui::Event::PointerMoved(egui::Pos2::new(100.0, 300.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -60.0),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ],
        ..Default::default()
    };
    let _ = crate::test_frame::frame(&ctx, wheel, |ctx| show_split(ctx, &diff, theme));
    let scrolled = crate::test_frame::frame(&ctx, Default::default(), |ctx| show_split(ctx, &diff, theme));
    let mut moved = text_rects(&scrolled.shapes, "context 10");
    moved.sort_by_key(|rect| rect.left().to_bits());
    assert_eq!(moved.len(), 2);
    let old_delta = moved[0].top() - positions[0].top();
    let new_delta = moved[1].top() - positions[1].top();
    assert!(old_delta < 0.0, "wheel down must scroll content upward: {old_delta}");
    assert!(
        (old_delta - new_delta).abs() < 0.01,
        "panes diverged: {old_delta} vs {new_delta}"
    );
}

#[test]
fn small_split_diff_uses_content_height_instead_of_filling_maximum() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let diff = two_hunk_diff();
    let mut height = 0.0;

    let _ = crate::test_frame::frame(&ctx, Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            height = SplitDiffViewer::new("review.sql", &diff, DbProTheme::light())
                .show(ui)
                .rect
                .height();
        });
    });

    assert!(height > DIFF_HEADER_HEIGHT + SPLIT_DIFF_PANE_LABEL_HEIGHT);
    assert!(
        height < DIFF_HEADER_HEIGHT + SPLIT_DIFF_PANE_LABEL_HEIGHT + SPLIT_DIFF_MAX_HEIGHT,
        "small diff should not reserve the maximum scroll height: {height}"
    );
}

#[test]
fn scrolled_parent_does_not_clip_split_rows_to_its_remaining_cursor_space() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let theme = DbProTheme::light();
    let diff = two_hunk_diff();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut viewer_rect = None;

    let output = crate::test_frame::frame(
        &ctx,
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ScrollArea::new(theme)
                    .auto_shrink([false, false])
                    .vertical_scroll_offset(840.0)
                    .show(ui, |ui| {
                        ui.add_space(840.0);
                        viewer_rect = Some(SplitDiffViewer::new("review.sql", &diff, theme).show(ui).rect);
                        ui.add_space(400.0);
                    });
            });
        },
    );

    let viewer_rect = viewer_rect.expect("split viewer response");
    let last_rows = text_rects(&output.shapes, "eight");
    assert_eq!(last_rows.len(), 2, "last context row must render in both panes");
    assert!(
        last_rows
            .iter()
            .all(|rect| rect.bottom() <= viewer_rect.bottom() + 0.01),
        "last row escaped viewer bounds {viewer_rect:?}: {last_rows:?}"
    );
}

#[test]
fn next_hunk_button_updates_persistent_navigation() {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let theme = DbProTheme::light();
    let diff = two_hunk_diff();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let initial = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let output = crate::test_frame::frame(&ctx, initial, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            SplitDiffViewer::new("review.sql", &diff, theme).show(ui);
        });
    });
    assert!(text_rect(&output.shapes, "1 / 2").is_some());
    let rect = text_rect(&output.shapes, "→").expect("next button label");
    let center = rect.center();
    let hover = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::PointerMoved(center)],
        ..Default::default()
    };
    let _ = crate::test_frame::frame(&ctx, hover, |ctx| show_split(ctx, &diff, theme));
    let press = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let _ = crate::test_frame::frame(&ctx, press, |ctx| show_split(ctx, &diff, theme));
    let release = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };

    let _ = crate::test_frame::frame(&ctx, release, |ctx| show_split(ctx, &diff, theme));
    let settled = crate::test_frame::frame(&ctx, Default::default(), |ctx| show_split(ctx, &diff, theme));

    assert!(text_rect(&settled.shapes, "2 / 2").is_some());
}
