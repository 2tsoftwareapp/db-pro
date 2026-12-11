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
        "Type DROP to enable execution",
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
fn destructive_execute_requires_acknowledgement_target_and_typed_confirmation() {
    assert!(!destructive_execute_enabled(false, true, false, ""));
    assert!(!destructive_execute_enabled(true, false, false, ""));
    assert!(destructive_execute_enabled(true, true, false, ""));
    assert!(!destructive_execute_enabled(true, true, true, ""));
    assert!(!destructive_execute_enabled(true, true, true, "delete"));
    assert!(destructive_execute_enabled(true, true, true, "DROP"));
    assert!(destructive_execute_enabled(true, true, true, " drop "));
}

#[test]
fn typed_confirmation_is_required_for_multi_statement_or_non_development_targets() {
    use db_pro_core::domain::connection::ConnectionEnvironment;

    assert!(!typed_confirmation_required(
        Some(ConnectionEnvironment::Development),
        1
    ));
    assert!(typed_confirmation_required(Some(ConnectionEnvironment::Development), 2));
    assert!(typed_confirmation_required(Some(ConnectionEnvironment::Staging), 1));
    assert!(typed_confirmation_required(Some(ConnectionEnvironment::Production), 1));
    assert!(typed_confirmation_required(Some(ConnectionEnvironment::Custom), 1));
    assert!(typed_confirmation_required(None, 1));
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
fn destructive_sql_preview_uses_syntax_colors_without_changing_exact_sql() {
    let sql = "DROP TABLE users; -- irreversible\nDROP TABLE audit_log CASCADE;";
    let theme = DbProTheme::dark();
    let job = highlighted_sql_job(sql, SqlDialect::Postgres, theme, egui::FontId::monospace(12.0), 320.0);

    assert_eq!(job.text, sql);
    assert!(job.wrap.break_anywhere);
    assert_eq!(job.wrap.max_width, 320.0);
    let section_text =
        |section: &egui::text::LayoutSection| &job.text[section.byte_range.start.0..section.byte_range.end.0];
    let keyword = job
        .sections
        .iter()
        .find(|section| section_text(section) == "DROP")
        .expect("DROP keyword section");
    assert_eq!(keyword.format.color, theme.code_keyword);
    let comment = job
        .sections
        .iter()
        .find(|section| section_text(section) == "-- irreversible")
        .expect("comment section");
    assert_eq!(comment.format.color, theme.code_comment);
}

#[test]
fn destructive_sql_dialect_tracks_connection_driver() {
    assert_eq!(sql_dialect_for_driver(Some("postgresql")), SqlDialect::Postgres);
    assert_eq!(sql_dialect_for_driver(Some("sqlite")), SqlDialect::SQLite);
    assert_eq!(sql_dialect_for_driver(Some("mysql")), SqlDialect::Generic);
    assert_eq!(sql_dialect_for_driver(None), SqlDialect::Generic);
}

#[cfg(debug_assertions)]
#[test]
fn destructive_modal_exposes_dialog_and_safe_actions_to_accesskit() {
    use db_pro_ui::dev_tools::semantic::{AccessKitCapture, SemanticSnapshot};

    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    AccessKitCapture::ensure_installed(&ctx);
    let mut app = fixture_app();
    for _ in 0..5 {
        let _ = crate::test_frame::frame(&ctx, Default::default(), |ctx| {
            app.draw_agent_destructive_confirmation_dialog(ctx);
        });
    }

    let update = AccessKitCapture::latest(&ctx).expect("accesskit capture receives a tree update");
    let semantic = SemanticSnapshot::from_update(&update).expect("tree update carries semantic nodes");
    assert!(
        semantic.nodes.values().any(|node| {
            node.role == egui::accesskit::Role::Window
                && node
                    .name
                    .as_deref()
                    .is_some_and(|name| name.contains("Execute destructive query dialog"))
        }),
        "missing labeled destructive dialog window in {:?}",
        semantic
            .nodes
            .values()
            .map(|node| (node.role, node.name.clone()))
            .collect::<Vec<_>>()
    );
    for expected in ["Cancel", "Execute Destructive Query", "Copy SQL"] {
        assert!(
            semantic
                .nodes
                .values()
                .any(|node| { node.role == egui::accesskit::Role::Button && node.name.as_deref() == Some(expected) }),
            "missing button {expected:?} in accesskit tree"
        );
    }
    assert!(
        semantic.nodes.values().any(|node| {
            node.role == egui::accesskit::Role::TextInput
                && node.name.as_deref().is_some_and(|name| name.contains("Type DROP"))
        }),
        "missing typed confirmation input in accesskit tree"
    );
}

#[test]
fn destructive_resolution_queues_a_visible_keyboard_focus_target() {
    let ctx = egui::Context::default();

    let mut approved_app = fixture_app();
    queue_focus_after_resolution(&mut approved_app, &ctx, true, None);
    assert!(approved_app.query.editor.query_focus_editor_on_open);

    let mut rejected_app = fixture_app();
    queue_focus_after_resolution(&mut rejected_app, &ctx, false, None);
    assert_eq!(
        ctx.memory(|memory| memory.focused()),
        Some(egui::Id::unique("agent-composer-prompt"))
    );

    let original_focus = egui::Id::unique("original-query-editor");
    let mut restored_app = fixture_app();
    restored_app.query.editor.query_focus_editor_on_open = false;
    queue_focus_after_resolution(&mut restored_app, &ctx, true, Some(original_focus));
    assert_eq!(ctx.memory(|memory| memory.focused()), Some(original_focus));
    assert!(!restored_app.query.editor.query_focus_editor_on_open);
}

#[test]
fn destructive_modal_captures_the_pre_modal_focus_only_once() {
    let ctx = egui::Context::default();
    let app = fixture_app();
    let pending = app
        .agent
        .sessions
        .values()
        .find_map(|session| session.pending_confirmation.clone())
        .expect("fixture seeds a destructive confirmation");
    let original_focus = egui::Id::unique("original-query-editor");
    ctx.memory_mut(|memory| memory.request_focus(original_focus));

    assert_eq!(capture_focus_before_modal(&ctx, &pending), Some(original_focus));

    let modal_focus = egui::Id::unique("modal-cancel-button");
    ctx.memory_mut(|memory| memory.request_focus(modal_focus));
    assert_eq!(capture_focus_before_modal(&ctx, &pending), Some(original_focus));
}

#[test]
fn destructive_confirmation_friction_is_reset_for_each_new_confirmation() {
    let mut session = AgentUiSession {
        destructive_confirmation_acknowledged: true,
        destructive_confirmation_typed: "DROP".to_owned(),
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
    assert!(session.destructive_confirmation_typed.is_empty());
}

#[test]
fn destructive_dismissal_takes_precedence_over_same_frame_execute() {
    assert_eq!(destructive_confirmation_resolution(true, false, false), Some(false));
    assert_eq!(destructive_confirmation_resolution(true, true, true), Some(false));
    assert_eq!(destructive_confirmation_resolution(true, false, true), Some(true));
    assert_eq!(destructive_confirmation_resolution(false, false, true), None);
}

#[test]
fn sqlite_destructive_target_detail_shows_the_database_file() {
    let connection = UiConnectionSummary {
        id: "sqlite-1".to_owned(),
        name: "Local SQLite".to_owned(),
        host: String::new(),
        port: 0,
        database: "/tmp/analytics.sqlite".to_owned(),
        username: String::new(),
        driver: "SQLite".to_owned(),
        ssl_mode: crate::UiSslMode::Disable,
        readonly: false,
        create_if_missing: false,
        mongo_uri: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: db_pro_core::domain::connection::ConnectionEnvironment::Development,
    };

    let detail = connection_detail(Some(&connection));

    assert!(detail.contains("/tmp/analytics.sqlite"), "{detail}");
    assert!(!detail.ends_with(" · "), "{detail}");
}

#[cfg(debug_assertions)]
#[test]
fn accesskit_dismiss_activation_closes_the_dialog_even_when_pointer_is_inside() {
    use db_pro_ui::dev_tools::semantic::{AccessKitCapture, SemanticSnapshot};

    let ctx = egui::Context::default();
    DbProTheme::install_fonts(&ctx);
    AccessKitCapture::ensure_installed(&ctx);
    let mut app = fixture_app();
    for _ in 0..5 {
        let _ = crate::test_frame::frame(&ctx, Default::default(), |ctx| {
            app.draw_agent_destructive_confirmation_dialog(ctx);
        });
    }
    let update = AccessKitCapture::latest(&ctx).expect("accesskit capture receives a tree update");
    let semantic = SemanticSnapshot::from_update(&update).expect("tree update carries semantic nodes");
    let dismiss = semantic
        .nodes
        .values()
        .find(|node| node.role == egui::accesskit::Role::Button && node.name.as_deref() == Some("Dismiss dialog"))
        .expect("backdrop exposes a named dismiss action")
        .node_id;

    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        events: vec![
            egui::Event::PointerMoved(egui::pos2(720.0, 450.0)),
            egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: dismiss,
                data: None,
            }),
        ],
        ..Default::default()
    };
    let _ = crate::test_frame::frame(&ctx, input, |ctx| {
        app.draw_agent_destructive_confirmation_dialog(ctx);
    });

    assert!(
        app.agent
            .sessions
            .values()
            .all(|session| session.pending_confirmation.is_none()),
        "accessible dismissal should resolve the pending confirmation as rejection"
    );
}
