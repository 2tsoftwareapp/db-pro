use super::*;
use db_pro_core::domain::index_advisor::Evaluation;

fn fixture() -> AdvisorReport {
    AdvisorReport {
        fingerprint: "select id from orders where customer_id = ?".into(),
        findings: vec!["Sequential scan on orders".into()],
        recommendations: vec![Recommendation {
            ddl: r#"CREATE INDEX CONCURRENTLY "idx_orders" ON "public"."orders" ("customer_id");"#.into(),
            evaluation: Evaluation::new(Some(360.), Some(90.)),
        }],
        cleanup: vec![Cleanup {
            schema: "public".into(),
            name: "idx_old".into(),
            bytes: 2097152,
            reasons: vec!["Duplicate btree".into()],
        }],
        ..Default::default()
    }
}

#[test]
fn renders_advisor_states_in_narrow_monitor_without_submitting_sql() {
    for theme in [DbProTheme::light(), DbProTheme::dark()] {
        for (w, h) in [(1280., 800.), (1440., 900.), (1920., 1080.)] {
            for mode in ["empty", "loading", "error", "result", "review"] {
                let mut state = MonitoringState::default();
                match mode {
                    "loading" => state.advisor_started = Some(std::time::Instant::now()),
                    "error" => {
                        state.advisor = Some(Box::new(AdvisorReport {
                            error: Some("Statement unavailable".into()),
                            ..Default::default()
                        }))
                    }
                    "result" | "review" => {
                        state.advisor = Some(Box::new(fixture()));
                        state.drop_review = (mode == "review").then_some(0);
                    }
                    _ => {}
                }
                let ctx = egui::Context::default();
                DbProTheme::install_fonts(&ctx);
                theme.apply(&ctx);
                let input = egui::RawInput {
                    events:vec![egui::Event::PointerMoved(egui::pos2(60.,48.))],
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))),
                    ..Default::default()
                };
                let mut rendered=egui::Rect::NOTHING;
                let mut output = ctx.run_ui(input, |ui| {
                    ui.set_max_width(320.);
                    assert_eq!(draw(ui, theme, "postgres", &mut state), None);
                    rendered = ui.min_rect();
                });
                output.textures_delta.clear();
                assert!(rendered.width() <= 321., "{mode} overflows {rendered:?}");
                assert!(!output.shapes.is_empty());
            }
        }
    }
}
