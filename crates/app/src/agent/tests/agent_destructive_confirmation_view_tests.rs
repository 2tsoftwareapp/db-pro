use super::*;

fn fixture_app() -> DbProApp {
    let (bridge, _commands, _events) = TaskBridge::with_channels();
    let mut app = DbProApp::with_task_bridge(bridge);
    assert!(app.open_workstation_cleanup_for_capture("query-agent-destructive-confirmation", true));
    app
}

fn collect_text(shape: &egui::Shape, texts: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_text(shape, texts);
            }
        }
        _ => {}
    }
}

fn rendered_modal_texts(app: &mut DbProApp) -> Vec<String> {
    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    let mut shapes = Vec::new();
    for _ in 0..5 {
        let output = crate::test_frame::frame(&ctx, Default::default(), |ctx| {
            app.draw_agent_destructive_confirmation_dialog(ctx);
        });
        shapes = output.shapes;
    }
    let mut texts = Vec::new();
    for clipped in &shapes {
        collect_text(&clipped.shape, &mut texts);
    }
    texts
}

#[test]
fn destructive_modal_renders_friendly_target_exact_sql_and_safe_actions() {
    let mut app = fixture_app();
    let document = &app.query.session.documents[app.query.session.active_document_index];
    let title = document.title.clone();
    let texts = rendered_modal_texts(&mut app);

    for expected in [
        "Execute destructive query?",
        "The agent is waiting for your approval",
        "Exact SQL to execute",
        "Analytics warehouse",
        "customer_analytics_reporting_and_operations",
        "I understand this action cannot be undone",
        "Cancel",
        "Execute Destructive Query",
        "Copy SQL",
        "Keyboard: Esc cancels",
        "Space or Enter activates the focused control",
    ] {
        assert!(
            texts.iter().any(|text| text.contains(expected)),
            "missing {expected:?} in {texts:?}"
        );
    }
    assert!(
        texts.iter().any(|text| text.contains(&title)),
        "missing query title {title:?} in {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("DROP TABLE IF EXISTS")),
        "missing exact SQL in {texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|text| text.contains("1. DROP TABLE customer_analytics")),
        "missing statement overview in {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("Query version")),
        "missing friendly version row in {texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.contains("Target query: query-")),
        "internal target-only presentation should be replaced by friendly rows: {texts:?}"
    );
}

#[test]
fn destructive_modal_explains_cross_tab_target_before_execute() {
    let mut app = fixture_app();
    let pending_document_id = app
        .agent
        .sessions
        .values()
        .find_map(|session| session.pending_confirmation.as_ref())
        .map(|pending| pending.document_id.clone())
        .expect("fixture seeds a destructive confirmation");
    app.new_query_document();
    let active_document_id = app.query.session.active_document().map(|document| document.id.as_str());
    assert_ne!(active_document_id, Some(pending_document_id.as_str()));

    let texts = rendered_modal_texts(&mut app);

    assert!(
        texts
            .iter()
            .any(|text| text.contains("This action targets a different query tab. Open it before executing.")),
        "missing cross-tab warning in {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("Open target query")),
        "missing target-tab action in {texts:?}"
    );
}

#[test]
fn destructive_execute_requires_acknowledgement_and_active_target() {
    assert!(!destructive_execute_enabled(false, true));
    assert!(!destructive_execute_enabled(true, false));
    assert!(destructive_execute_enabled(true, true));
}

#[test]
fn statement_overview_collapses_whitespace_and_skips_leading_comments() {
    assert_eq!(
        statement_overview("-- irreversible\nDROP TABLE users\n  CASCADE;"),
        "DROP TABLE users CASCADE"
    );
    assert_eq!(
        statement_overview("DROP TABLE IF EXISTS reporting.monthly_summary CASCADE;"),
        "DROP TABLE reporting.monthly_summary CASCADE"
    );
    assert_eq!(statement_overview("TRUNCATE TABLE events;"), "TRUNCATE TABLE events");
    assert!(statement_overview(&"SELECT abc".repeat(30)).ends_with('…'));
}

#[test]
fn destructive_resolution_queues_a_visible_keyboard_focus_target() {
    let ctx = egui::Context::default();

    let mut approved_app = fixture_app();
    queue_focus_after_resolution(&mut approved_app, &ctx, true);
    assert!(approved_app.query.editor.query_focus_editor_on_open);

    let mut rejected_app = fixture_app();
    queue_focus_after_resolution(&mut rejected_app, &ctx, false);
    assert_eq!(
        ctx.memory(|memory| memory.focused()),
        Some(egui::Id::new("agent-composer-prompt"))
    );
}

#[test]
fn destructive_acknowledgement_is_reset_for_each_new_confirmation() {
    let mut session = AgentUiSession {
        destructive_confirmation_acknowledged: true,
        ..Default::default()
    };
    let run_id = db_pro_core::domain::agent::AgentRunId::new();
    crate::app::agent_workflow_reducer::apply_event(
        &mut session,
        db_pro_core::domain::agent_workflow::AgentWorkflowEvent::ConfirmationRequired {
            run_id,
            session_id: db_pro_core::domain::agent::AgentSessionId::new(),
            document_id: "query-1".to_owned(),
            call_id: "drop-1".to_owned(),
            kind: db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive,
            preview: None,
            document_version: 1,
            connection_id: None,
            schema: None,
            sql: Some("DROP TABLE users".to_owned()),
            input_fingerprint: "fingerprint".to_owned(),
            request_hash: "hash".to_owned(),
        },
        run_id,
    );
    assert!(!session.destructive_confirmation_acknowledged);
}
