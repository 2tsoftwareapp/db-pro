//! Tests for `../query_parameters_view.rs` (moved out of the source file).
    use egui::{CentralPanel, Layout, Pos2, RawInput, Rect, Vec2};
    use super::*;
    use crate::query::QueryDocument;

    #[test]
    fn opening_the_panel_does_not_store_an_empty_parameter_value() {
        let mut session = QuerySessionState::default();
        session.add_document(QueryDocument::new("doc-1", "Query 1", "SELECT :id"));
        let ctx = egui::Context::default();
        DbProTheme::install_fonts(&ctx);
        let _ = crate::test_frame::frame(&ctx, Default::default(), |ui| {
            let mut context = QueryParametersContext {
                theme: DbProTheme::default(),
                session: &mut session,
                supports_parameters: true,
                driver: "PostgreSQL",
            };
            draw_parameters_panel(&mut context, ui);
        });
        let document = session.active_document().expect("document");
        assert!(
            document.parameter_values.is_empty(),
            "opening the panel must not insert an empty value, got {:?}",
            document.parameter_values
        );
        assert!(document.parameter_secrets.is_empty());
    }

    #[test]
    fn parameter_row_contents_stay_within_a_narrow_parent() {
        let mut session = QuerySessionState::default();
        session.add_document(QueryDocument::new("doc-1", "Query 1", "SELECT :id"));
        let parameter = crate::query::discover_sql_parameters_for_driver("SELECT :id", "PostgreSQL")
            .into_iter()
            .next()
            .expect("discovered parameter");
        let ctx = egui::Context::default();
        DbProTheme::install_fonts(&ctx);
        let mut content_width = 0.0;
        crate::test_frame::frame(
            &ctx,
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 400.0))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let response = ui.allocate_ui_with_layout(
                        Vec2::new(240.0, 320.0),
                        Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(240.0);
                            ui.set_max_width(240.0);
                            draw_parameter_row(DbProTheme::default(), &mut session, 0, &parameter, ui);
                            ui.min_rect().width()
                        },
                    );
                    content_width = response.inner;
                });
            },
        );

        assert!(content_width <= 240.0, "parameter row grew to {content_width} points");
    }

    #[test]
    fn parameter_panel_reserves_visible_height_and_caps_many_rows() {
        assert_eq!(panel_height(600.0, 0), 0.0);
        assert_eq!(panel_height(600.0, 1), 152.0);
        assert_eq!(panel_height(300.0, 20), 120.0);
    }
