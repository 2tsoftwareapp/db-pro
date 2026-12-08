// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
use super::*;
use egui::{RichText, Ui};
use lucide_icons::Icon;

impl DbProApp {
    pub(super) fn draw_gallery_buttons_section(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        self.draw_section_heading(
            ui,
            "Buttons",
            "Displays a button or a component that looks like a button with various variants and sizes.",
        );

        Card::new(theme).fill_width().show(ui, |ui| {
            ui.label(
                RichText::new("Variants")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                Button::new(theme)
                    .text("Primary (Default)")
                    .variant(ButtonVariant::Default)
                    .show(ui);
                ui.add_space(6.0);
                Button::new(theme)
                    .text("Secondary")
                    .variant(ButtonVariant::Secondary)
                    .show(ui);
                ui.add_space(6.0);
                Button::new(theme)
                    .text("Outline")
                    .variant(ButtonVariant::Outline)
                    .show(ui);
                ui.add_space(6.0);
                Button::new(theme).text("Ghost").variant(ButtonVariant::Ghost).show(ui);
                ui.add_space(6.0);
                Button::new(theme)
                    .text("Destructive")
                    .variant(ButtonVariant::Destructive)
                    .icon(Icon::Trash2)
                    .show(ui);
                ui.add_space(6.0);
                Button::new(theme)
                    .text("Link Action")
                    .variant(ButtonVariant::Link)
                    .show(ui);
            });

            ui.add_space(16.0);
            ui.label(
                RichText::new("Sizes")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                Button::new(theme).text("Small (Sm)").size(ButtonSize::Sm).show(ui);
                ui.add_space(6.0);
                Button::new(theme)
                    .text("Default (Md)")
                    .size(ButtonSize::Default)
                    .show(ui);
                ui.add_space(6.0);
                Button::new(theme).text("Large (Lg)").size(ButtonSize::Lg).show(ui);
                ui.add_space(10.0);
                Button::new(theme)
                    .icon(Icon::Plus)
                    .size(ButtonSize::Icon)
                    .variant(ButtonVariant::Outline)
                    .access_label("Add")
                    .show(ui);
                ui.add_space(6.0);
                Button::new(theme)
                    .icon(Icon::Copy)
                    .size(ButtonSize::IconSm)
                    .variant(ButtonVariant::Secondary)
                    .access_label("Copy")
                    .show(ui);
            });

            ui.add_space(16.0);
            ui.label(
                RichText::new("Interactive States & Loading")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let loading = self.gallery_state.btn_loading;
                if Button::new(theme)
                    .text(if loading { "Processing..." } else { "Click to Load" })
                    .icon(Icon::Play)
                    .loading(loading)
                    .show(ui)
                    .clicked()
                {
                    self.gallery_state.btn_loading = true;
                }

                if loading {
                    ui.add_space(8.0);
                    if Button::new(theme)
                        .text("Stop")
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::Sm)
                        .show(ui)
                        .clicked()
                    {
                        self.gallery_state.btn_loading = false;
                    }
                }

                ui.add_space(12.0);
                Button::new(theme)
                    .text("Always Loading (Primary)")
                    .loading(true)
                    .show(ui);

                ui.add_space(12.0);
                Button::new(theme)
                    .text("Always Loading (Outline)")
                    .variant(ButtonVariant::Outline)
                    .loading(true)
                    .show(ui);

                ui.add_space(12.0);
                Button::new(theme).text("Disabled Button").enabled(false).show(ui);
            });
        });
    }

    pub(super) fn draw_gallery_badges_section(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        self.draw_section_heading(
            ui,
            "Badges & Status Pills",
            "Operational telemetry for query execution and connection state.",
        );

        Card::new(theme).fill_width().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(SPACE_MD, SPACE_SM);
                ui.label(
                    RichText::new("EXECUTION BADGES")
                        .font(font_caption())
                        .color(theme.text_tertiary),
                );
                Badge::new("Ready", theme)
                    .variant(BadgeVariant::Secondary)
                    .dot(true)
                    .show(ui);
                Badge::new("Running (42 ms)", theme)
                    .variant(BadgeVariant::Default)
                    .dot(true)
                    .show(ui);
                Badge::new("Succeeded", theme)
                    .variant(BadgeVariant::Success)
                    .icon(Icon::CircleCheck)
                    .show(ui);
                Badge::new("Failed", theme)
                    .variant(BadgeVariant::Destructive)
                    .icon(Icon::CircleX)
                    .show(ui);
            });
        });
    }

    pub(super) fn draw_gallery_cards_section(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        self.draw_section_heading(
            ui,
            "Cards & Metric Displays",
            "Composite containers and statistical overview cards.",
        );

        let metric_min_width = 240.0;
        let metric_columns = if ui.available_width() >= metric_min_width * 4.0 + SPACE_MD * 3.0 {
            4
        } else {
            2
        };

        ResponsiveGrid::new(metric_min_width)
            .gap(SPACE_MD)
            .max_columns(metric_columns)
            .show(ui, [0_u8, 1, 2, 3], |cell, metric| match metric {
                0 => MetricCard::new("Active connections", "8 / 10", theme)
                    .change("+2 this session", true)
                    .icon(Icon::Database)
                    .show(cell),
                1 => MetricCard::new("Queries today", "14,289", theme)
                    .change("+18.4% vs yesterday", true)
                    .icon(Icon::Terminal)
                    .show(cell),
                2 => MetricCard::new("Slow query rate", "0.42%", theme)
                    .trend(
                        "−0.15% vs last week",
                        MetricTrendDirection::Down,
                        MetricTrendTone::Positive,
                    )
                    .icon(Icon::Gauge)
                    .show(cell),
                _ => MetricCard::new("Staged mutations", "3", theme)
                    .trend(
                        "Needs review",
                        MetricTrendDirection::Unspecified,
                        MetricTrendTone::Warning,
                    )
                    .icon(Icon::FileEdit)
                    .show(cell),
            });
    }

    pub(super) fn draw_gallery_layout_section(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        self.draw_section_heading(
            ui,
            "Layout primitives",
            "Local-width policies for forms, actions and side panels across compact, medium and wide surfaces.",
        );

        Card::new(theme).fill_width().show(ui, |ui| {
            ui.label(
                RichText::new("Adaptive layout specimens")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(SPACE_SM);

            let parent_width = ui.available_width();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(SPACE_MD, SPACE_MD);
                for (specimen_index, requested_width) in [360.0_f32, 640.0, 940.0].into_iter().enumerate() {
                    let specimen_width = requested_width.min(parent_width);
                    let tier = match width_tier(specimen_width) {
                        WidthTier::Compact => "Compact",
                        WidthTier::Medium => "Medium",
                        WidthTier::Wide => "Wide",
                    };
                    let mut host = "db.internal".to_owned();
                    let mut database = String::new();
                    let long_schema = "analytics_customer_events_archive_2026_partition_eu_west_1";

                    ui.allocate_ui_with_layout(
                        egui::vec2(specimen_width, 260.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            Card::new(theme).fill_width().show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{tier} · {:.0} pt", specimen_width))
                                        .font(font_caption())
                                        .color(theme.text_tertiary),
                                );
                                ui.add_space(SPACE_XS);
                                FormGrid::new(220.0).show(
                                    ui,
                                    [("Host", &mut host), ("Database", &mut database)],
                                    |cell, (label, value)| {
                                        let mut field = FormField::new(label, value, "", theme)
                                            .id_salt(("layout_specimen", specimen_index, label));
                                        if label == "Host" {
                                            field = field.helper_text("Server address");
                                        } else {
                                            field = field.error_text("Required for a connection");
                                        }
                                        field.show(cell);
                                    },
                                );
                                ui.add_space(SPACE_SM);
                                MetadataText::new(long_schema, theme)
                                    .max_width((specimen_width - 32.0).max(0.0))
                                    .show(ui);

                                let actions = action_row_metrics(
                                    specimen_width,
                                    ActionRowWidths {
                                        context: 180.0,
                                        input: 220.0,
                                        primary: 120.0,
                                        secondary: 120.0,
                                        overflow_trigger: 72.0,
                                        ..Default::default()
                                    },
                                );
                                let panel = PanelPolicy::new(480.0, 220.0).resolve(specimen_width, true);
                                if actions.context_wraps {
                                    Badge::new("public.customer_events", theme)
                                        .variant(BadgeVariant::Secondary)
                                        .show(ui);
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if !actions.context_wraps {
                                        Badge::new("public.customer_events", theme)
                                            .variant(BadgeVariant::Secondary)
                                            .show(ui);
                                    }
                                    Button::new(theme)
                                        .text("Run query")
                                        .size(ButtonSize::Sm)
                                        .show(ui);
                                    if actions.secondary_overflow {
                                        Button::new(theme)
                                            .text("More actions")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .tooltip("Explain or copy the query")
                                            .show(ui);
                                    } else {
                                        Button::new(theme)
                                            .text("Explain")
                                            .variant(ButtonVariant::Outline)
                                            .size(ButtonSize::Sm)
                                            .show(ui);
                                        Button::new(theme)
                                            .text("Copy SQL")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .show(ui);
                                    }
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "Actions: {} · Side panel: {:?}",
                                        if actions.secondary_overflow { "secondary in overflow" } else { "all visible" },
                                        panel.presentation
                                    ))
                                    .font(font_caption())
                                    .color(theme.text_secondary),
                                );
                            });
                        },
                    );
                }
            });

            ui.add_space(SPACE_LG);
            ui.allocate_ui_with_layout(
                egui::vec2(parent_width.min(480.0), 280.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    AspectRatio::sixteen_nine().show(ui, |ui| {
                        ui.centered_and_justified(|ui| {
                            ui.label("16:9 content region");
                        });
                    });
                },
            );

            Separator::horizontal(theme).label("or").show(ui);

            ui.horizontal(|ui| {
                ui.label("Connection details");
                Separator::vertical(theme).show(ui);
                ui.label("Query results");
            });
        });
    }

    pub(super) fn draw_gallery_devtools_section(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        if matches!(
            std::env::var("DB_PRO_CAPTURE_GALLERY_SECTION").as_deref(),
            Ok("diff") | Ok("diff-empty") | Ok("diff-stale")
        ) {
            self.draw_section_heading(
                ui,
                "Split Code Review",
                "Synchronized before/after review with syntax highlighting and hunk navigation.",
            );
            Card::new(theme).fill_width().show(ui, |ui| {
                self.draw_split_review_specimen(ui);
            });
            return;
        }
        self.draw_section_heading(
            ui,
            "Developer Tools & Code Primitives",
            // cc-scan:allow LINE_TOO_LONG — literal must not wrap
            "Specialized primitives for developer environments: InlineCode, CodeBlock with copy, DiffViewer, and Schema Tree.",
        );

        Card::new(theme).fill_width().show(ui, |ui| {
            // Row 1: InlineCode & CodeBlock
            ui.label(
                RichText::new("Inline Code & CodeBlock")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Execute query with safe limit:")
                        .size(FONT_SIZE_UI_LABEL)
                        .color(theme.text_primary),
                );
                InlineCode::new("SELECT * FROM users WHERE status = 'active' LIMIT 50;", theme).show(ui);
                ui.label(RichText::new("or connect via").size(FONT_SIZE_UI_LABEL).color(theme.text_primary));
                InlineCode::new("postgresql://localhost:5432/main", theme).show(ui);
            });

            ui.add_space(14.0);

            // cc-scan:allow LINE_TOO_LONG — literal must not wrap
            let sample_sql = "-- Optimize query: create composite index for fast join\nCREATE INDEX CONCURRENTLY idx_users_organization_created\nON users (organization_id, created_at DESC)\nWHERE deleted_at IS NULL;\n\nSELECT u.id, u.email, o.name AS organization\nFROM users u\nJOIN organizations o ON o.id = u.organization_id\nWHERE u.status = 'active'\nORDER BY u.created_at DESC\nLIMIT 25;";

            CodeBlock::new(sample_sql, theme)
                .language("sql")
                .show_line_numbers(true)
                .show(ui);

            ui.add_space(SPACE_XL);

            // Row 2: DiffViewer & Schema Tree
            ui.columns(2, |cols| {
                // Col 1: DiffViewer
                let ui = &mut cols[0];
                ui.label(
                    RichText::new("Schema & SQL Diff Proposal")
                        .size(FONT_SIZE_UI_LABEL)
                        .strong()
                        .color(theme.text_secondary),
                );
                ui.add_space(SPACE_SM);

                let diff_lines = [
                    DiffLine::context(10, 10, "-- Schema migration for public.users"),
                    DiffLine::context(11, 11, "ALTER TABLE users ADD COLUMN is_verified BOOLEAN DEFAULT false;"),
                    DiffLine::removed(12, "CREATE INDEX idx_users_temp ON users(email);"),
                    DiffLine::added(12, "CREATE INDEX CONCURRENTLY idx_users_email_verified"),
                    DiffLine::added(13, "ON users (email, is_verified) WHERE is_verified = true;"),
                    DiffLine::context(13, 14, "COMMENT ON COLUMN users.is_verified IS 'Email verified status';"),
                ];

                DiffViewer::new("migration_0042_user_verification.sql", &diff_lines, theme).show(ui);

                // Col 2: Schema Tree
                let ui = &mut cols[1];
                ui.label(
                    RichText::new("Hierarchical Database Tree")
                        .size(FONT_SIZE_UI_LABEL)
                        .strong()
                        .color(theme.text_secondary),
                );
                ui.add_space(SPACE_SM);

                Card::new(theme).fill_width().show(ui, |ui| {
                    DatabaseTreeNode::new("localhost:5432", TreeNodeKind::Server, 0, theme)
                        .detail("PostgreSQL 16.2")
                        .expanded(&mut self.gallery_state.tree_server_expanded)
                        .show(ui);

                    reveal_children(ui, ui.scope_id().with("tree_server"), self.gallery_state.tree_server_expanded, |ui| {
                        DatabaseTreeNode::new("production_db", TreeNodeKind::Database, 1, theme)
                            .detail("UTF-8")
                            .expanded(&mut self.gallery_state.tree_db_expanded)
                            .show(ui);

                        reveal_children(ui, ui.scope_id().with("tree_db"), self.gallery_state.tree_db_expanded, |ui| {
                            DatabaseTreeNode::new("public", TreeNodeKind::Schema, 2, theme)
                                .detail("12 tables")
                                .expanded(&mut self.gallery_state.tree_schema_expanded)
                                .show(ui);

                            reveal_children(
                                ui,
                                ui.scope_id().with("tree_schema"),
                                self.gallery_state.tree_schema_expanded,
                                |ui| {
                                    DatabaseTreeNode::new("users", TreeNodeKind::Table, 3, theme)
                                        .detail("1,842,109 rows")
                                        .selected(true)
                                        .expanded(&mut self.gallery_state.tree_table_expanded)
                                        .show(ui);

                                    reveal_children(
                                        ui,
                                        ui.scope_id().with("tree_table"),
                                        self.gallery_state.tree_table_expanded,
                                        |ui| {
                                            DatabaseTreeNode::new("id", TreeNodeKind::PrimaryKey, 4, theme)
                                                .detail("bigint PK")
                                                .show(ui);
                                            DatabaseTreeNode::new("email", TreeNodeKind::Column, 4, theme)
                                                .detail("varchar(255)")
                                                .show(ui);
                                            DatabaseTreeNode::new("organization_id", TreeNodeKind::ForeignKey, 4, theme)
                                                .detail("bigint -> orgs.id")
                                                .show(ui);
                                            DatabaseTreeNode::new("idx_users_email", TreeNodeKind::Index, 4, theme)
                                                .detail("btree (email)")
                                                .show(ui);
                                        },
                                    );

                                    DatabaseTreeNode::new("orders", TreeNodeKind::Table, 3, theme)
                                        .detail("4,291,012 rows")
                                        .show(ui);

                                    DatabaseTreeNode::new("v_active_bookings", TreeNodeKind::View, 3, theme)
                                        .detail("view")
                                        .show(ui);
                                },
                            );
                        });
                    });
                });
            });

            ui.add_space(20.0);

            ui.label(
                RichText::new("Split Code Review")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(SPACE_SM);
            self.draw_split_review_specimen(ui);

            ui.add_space(20.0);

            // Row 3: SQL Editor Toolbar & Action Bar
            ui.label(
                RichText::new("SQL Editor Toolbar & Diagnostics")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);

            let sql_action = SqlEditorToolbar::new(false, true, theme).show(ui);
            match sql_action {
                Some(SqlEditorAction::RunQuery) => {
                    self.gallery_state.sql_editor_status = Some("Executing full SQL buffer...".to_owned());
                }
                Some(SqlEditorAction::RunSelection) => {
                    self.gallery_state.sql_editor_status = Some("Executing selected SQL range (Ln 5-8)...".to_owned());
                }
                Some(SqlEditorAction::ExplainQuery) => {
                    self.gallery_state.sql_editor_status = Some("Running EXPLAIN (ANALYZE, BUFFERS)...".to_owned());
                }
                Some(SqlEditorAction::FormatSql) => {
                    // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                    self.gallery_state.sql_editor_status = Some("SQL formatted with canonical keyword casing.".to_owned());
                }
                Some(SqlEditorAction::AskAi) => {
                    // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                    self.gallery_state.sql_editor_status = Some("Opening Agent Copilot with active SQL context...".to_owned());
                }
                _ => {}
            }

            if let Some(ref status) = self.gallery_state.sql_editor_status {
                ui.add_space(6.0);
                Alert::new("Editor Event", status, theme)
                    .variant(AlertVariant::Default)
                    .show(ui);
            }

            ui.add_space(20.0);

            // Row 4: Explain Plan Tree & Performance Bottlenecks
            ui.columns(2, |cols| {
                // Col 1: ExplainPlanTree
                let ui = &mut cols[0];
                let plan_root = PlanNode::new("Hash Join", 1420.5, 38.4, 18420)
                    .with_child(
                        PlanNode::new("Seq Scan", 940.0, 31.2, 142000)
                            .relation("users")
                            .bottleneck(true),
                    )
                    .with_child(
                        PlanNode::new("Index Scan", 48.0, 1.8, 18420)
                            .relation("organizations")
                            .bottleneck(false),
                    );

                ExplainPlanTree::new(&plan_root, 38.4, theme).show(ui);

                // Col 2: Execution Log Viewer
                let ui = &mut cols[1];
                ui.label(
                    RichText::new("Query Execution Log")
                        .size(FONT_SIZE_UI_LABEL)
                        .strong()
                        .color(theme.text_secondary),
                );
                ui.add_space(6.0);

                let log_entries = [
                    LogEntry::new("12:04:01.102", LogLevel::Info, "Connected to PostgreSQL 16.2 on port 5432"),
                    LogEntry::new("12:04:01.350", LogLevel::Notice, "Temporary table pg_temp_04 created"),
                    LogEntry::new("12:04:02.810", LogLevel::Warning, "Query scan cost exceeds budget (1420 > 1000)"),
                    LogEntry::new("12:04:03.119", LogLevel::Info, "Query returned 25 rows in 38.4ms"),
                ];

                LogViewer::new(&log_entries, theme).show(ui);
            });

            ui.add_space(20.0);

            // Row 5: Terminal Output & Progress Ring
            ui.columns(2, |cols| {
                // Col 1: TerminalBlock
                let ui = &mut cols[0];
                ui.label(
                    RichText::new("Terminal / CLI Output")
                        .size(FONT_SIZE_UI_LABEL)
                        .strong()
                        .color(theme.text_secondary),
                );
                ui.add_space(6.0);
                // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                TerminalBlock::new("psql -h localhost -U postgres -d production_db\npsql (16.2)\nType \"help\" for help.\n\nproduction_db=# VACUUM ANALYZE users;\nVACUUM", theme)
                    .title("psql session: production_db")
                    .show(ui);

                // Col 2: ProgressRing
                let ui = &mut cols[1];
                ui.label(
                    RichText::new("Progress Ring Indicator")
                        .size(FONT_SIZE_UI_LABEL)
                        .strong()
                        .color(theme.text_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ProgressRing::new(0.75, 20.0, theme).show(ui);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("75% Schema Indexing")
                                .size(FONT_SIZE_CAPTION)
                                .strong()
                                .color(theme.text_primary),
                        );
                        ui.label(
                            RichText::new("Building idx_users_email concurrently...")
                                .size(FONT_SIZE_CAPTION)
                                .color(theme.text_secondary),
                        );
                    });
                });
            });
        });
    }

    fn draw_split_review_specimen(&self, ui: &mut Ui) {
        let theme = self.theme;
        let review_before = "-- Verify active users\nCREATE INDEX idx_users_email ON users (email);\n\nSELECT id, email\nFROM users\nWHERE deleted_at IS NULL\nORDER BY email;\n\n-- Refresh reporting aggregates\nSELECT count(*) FROM users;";
        let review_after = "-- Verify active users\nCREATE INDEX CONCURRENTLY idx_users_email ON users (email);\n\nSELECT id, email\nFROM users\nWHERE deleted_at IS NULL AND status = 'active'\nORDER BY email;\n\n-- Refresh reporting aggregates\nSELECT count(*) FROM users WHERE deleted_at IS NULL;";
        let options = db_pro_ui::components::diff::DiffOptions { context_lines: 1 };
        let review_diff = match std::env::var("DB_PRO_CAPTURE_GALLERY_SECTION").as_deref() {
            Ok("diff-empty") => db_pro_ui::components::diff::build_unified_diff(review_before, review_before, options),
            Ok("diff-stale") => db_pro_ui::components::diff::build_review_diff(
                db_pro_ui::components::diff::ReviewDiffInput {
                    expected_base: review_before,
                    current_base: "-- base changed after review started",
                    proposed: review_after,
                },
                options,
            ),
            _ => db_pro_ui::components::diff::build_unified_diff(review_before, review_after, options),
        };
        SplitDiffViewer::new("migration_0042_user_verification.sql", &review_diff, theme).show(ui);
    }

    pub(super) fn draw_gallery_database_shell_section(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        self.draw_section_heading(
            ui,
            "Database Connection & Application Shell",
            "Connection cards, health monitors, activity bar, status bar, and driver badges.",
        );

        Card::new(theme).fill_width().show(ui, |ui| {
            // Row 1: Connection Cards & Badges
            ui.label(
                RichText::new("Connection Cards & Database Driver Badges")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                DatabaseTypeBadge::new(DatabaseDriver::PostgreSql, theme).show(ui);
                ui.add_space(6.0);
                DatabaseTypeBadge::new(DatabaseDriver::Sqlite, theme).show(ui);
                ui.add_space(6.0);
                DatabaseTypeBadge::new(DatabaseDriver::MySql, theme).show(ui);
                ui.add_space(6.0);
                DatabaseTypeBadge::new(DatabaseDriver::SqlServer, theme).show(ui);
            });

            ui.add_space(14.0);

            ui.columns(2, |cols| {
                // Col 1: ConnectionCard
                let ui = &mut cols[0];
                let card_action = ConnectionCard::new(
                    "Production PostgreSQL Cluster",
                    DatabaseDriver::PostgreSql,
                    "db.internal.company.com:5432",
                    "production_app",
                    self.gallery_state.db_card_status,
                    theme,
                )
                .ssl(true)
                .show(ui);

                match card_action {
                    Some(ConnectionCardAction::Connect) => {
                        self.gallery_state.db_card_status = ConnectionStatus::Connected;
                        self.gallery_state.toasts.show(
                            "Connected to Production Cluster.",
                            ToastVariant::Success,
                            ToastPosition::BottomRight,
                        );
                    }
                    Some(ConnectionCardAction::Disconnect) => {
                        self.gallery_state.db_card_status = ConnectionStatus::Disconnected;
                        self.gallery_state.toasts.show(
                            "Disconnected from database.",
                            ToastVariant::Default,
                            ToastPosition::BottomRight,
                        );
                    }
                    Some(ConnectionCardAction::Edit) => {
                        self.gallery_state.dialog_open = true;
                    }
                    _ => {}
                }

                // Col 2: Connection Health Indicators
                let ui = &mut cols[1];
                ui.label(
                    RichText::new("Connection Health & Latency Monitors")
                        .size(FONT_SIZE_CAPTION)
                        .strong()
                        .color(theme.text_secondary),
                );
                ui.add_space(6.0);

                ConnectionIndicator::new("Analytics (PostgreSQL)", "pg 16.2", ConnectionHealth::Healthy, theme)
                    .latency(42)
                    .show(ui);

                ui.add_space(8.0);

                ConnectionIndicator::new("Analytics SQLite", "sqlite 3.45", ConnectionHealth::Degraded, theme)
                    .latency(280)
                    .show(ui);

                ui.add_space(8.0);

                ConnectionIndicator::new(
                    "Legacy Reporting DB",
                    "mysql 8.0",
                    ConnectionHealth::Disconnected,
                    theme,
                )
                .show(ui);
            });

            ui.add_space(20.0);

            // Row 2: Status Bar Demo
            ui.label(
                RichText::new("Application Status Bar (Editor & Database Meta)")
                    .size(FONT_SIZE_UI_LABEL)
                    .strong()
                    .color(theme.text_secondary),
            );
            ui.add_space(6.0);

            let left_status = [
                StatusBarItem::new("Analytics (PostgreSQL)")
                    .icon(Icon::Database)
                    .accent(true),
                StatusBarItem::new("public.users").icon(Icon::Table),
                StatusBarItem::new("UTF-8 · READ COMMITTED"),
            ];
            let right_status = [
                StatusBarItem::new("Ln 42, Col 18"),
                StatusBarItem::new("1,842,109 rows"),
                StatusBarItem::new("42ms latency").icon(Icon::Zap),
            ];

            StatusBar::new(&left_status, &right_status, theme).show(ui);
        });
    }
}
