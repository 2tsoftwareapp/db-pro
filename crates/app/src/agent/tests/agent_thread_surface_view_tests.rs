//! Tests for `../agent_thread_surface_view.rs` (moved out of the source file).
use super::*;

fn patch_preview(original: &str, proposed: &str) -> db_pro_core::domain::agent::AgentToolOutput {
    db_pro_core::domain::agent::AgentToolOutput::PatchPreview {
        patch: db_pro_core::domain::agent::AgentSqlPatch {
            document_id: "query-1".to_owned(),
            expected_version: 1,
            range: (0, 0),
            replacement: proposed.to_owned(),
        },
        original: original.to_owned(),
        proposed: proposed.to_owned(),
    }
}

fn rendered_patch_confirmation(original: &str, proposed: &str, theme: DbProTheme) -> Vec<String> {
    fn collect(shape: &egui::Shape, texts: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, texts);
                }
            }
            _ => {}
        }
    }

    let session = AgentUiSession {
        pending_confirmation: Some(AgentUiConfirmation {
            run_id: db_pro_core::domain::agent::AgentRunId::new(),
            call_id: "patch-1".to_owned(),
            kind: db_pro_core::domain::agent_workflow::AgentConfirmationKind::ApplyPatch,
            preview: Some(patch_preview(original, proposed)),
            document_id: "query-1".to_owned(),
        }),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let output = crate::test_frame::frame(&ctx, Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let actions = AgentThreadSurfaceContext {
                theme,
                document_id: "query-1",
                session: &session,
            }
            .draw(ui);
            assert!(actions.is_empty());
        });
    });

    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut texts);
    }
    texts
}

#[test]
fn patch_confirmation_renders_synchronized_sql_review_and_actions() {
    let original = "SELECT id\nFROM customers\nWHERE active = true;";
    let proposed = "SELECT id\nFROM customers\nWHERE active = true\nAND region = 'APAC';";

    for theme in [DbProTheme::light(), DbProTheme::dark()] {
        let texts = rendered_patch_confirmation(original, proposed, theme);

        for expected in ["Proposed SQL change", "BEFORE", "AFTER", "1 / 1"] {
            assert!(
                texts.iter().any(|text| text == expected),
                "missing {expected:?} in {texts:?}"
            );
        }
        for action in ["Apply Change", "Reject"] {
            assert!(
                texts.iter().any(|text| text.contains(action)),
                "missing {action:?} in {texts:?}"
            );
        }
        for line in [
            "SELECT id",
            "FROM customers",
            "WHERE active = true;",
            "AND region = 'APAC';",
        ] {
            assert!(
                texts.iter().any(|text| text == line),
                "missing SQL line {line:?} in {texts:?}"
            );
        }
        assert!(
            !texts.iter().any(|text| text.starts_with("- SELECT")),
            "legacy preview remains: {texts:?}"
        );
        assert!(
            !texts.iter().any(|text| text.starts_with("+ SELECT")),
            "legacy preview remains: {texts:?}"
        );
    }
}

#[test]
fn unchanged_patch_preview_renders_empty_review_state() {
    let texts = rendered_patch_confirmation("SELECT 1;", "SELECT 1;", DbProTheme::light());

    assert!(texts.iter().any(|text| text == "No changes to display."), "{texts:?}");
    assert!(texts.iter().any(|text| text.contains("Apply Change")), "{texts:?}");
    assert!(texts.iter().any(|text| text.contains("Reject")), "{texts:?}");
}
