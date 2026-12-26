//! Design scale for the GPUI app: spacing, radius, type sizes, icon sizes, strokes, elevation
//! and motion. Plain numbers only; the app converts them to UI units.

// ── 1. Spacing scale (4px base grid) ─────────────────────────────────────────

pub const SPACE_XXS: f32 = 2.0;
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 20.0;
pub const SPACE_2XL: f32 = 24.0;
pub const SPACE_3XL: f32 = 32.0;
pub const SPACE_4XL: f32 = 40.0;
pub const SPACE_5XL: f32 = 48.0;
pub const SPACE_6XL: f32 = 64.0;

// Semantic spacing roles mapped onto the scale.
pub const ICON_TEXT_GAP: f32 = 8.0;
pub const LABEL_HELPER_GAP: f32 = 4.0;
/// One step above inline control gaps so stacked fields stay looser than a button row.
pub const FORM_FIELD_GAP: f32 = SPACE_LG;
pub const CONTROL_GROUP_GAP: f32 = 12.0;
pub const SECTION_GAP_SM: f32 = 24.0;
pub const SECTION_GAP_MD: f32 = 32.0;
pub const SECTION_GAP_LG: f32 = 48.0;
pub const CARD_INNER_PAD: f32 = 12.0;
/// Shared inset on both sides of the sidebar↔workspace splitter.
/// Matches sidebar `pad_left` (`SPACE_SM`) so navigator and body stay aligned.
pub const SHELL_SPLIT_INSET: f32 = SPACE_SM;

// ── 2. Corner radius scale ───────────────────────────────────────────────────

pub const RADIUS_XS: f32 = 2.0;
pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_LG: f32 = 8.0;
pub const RADIUS_XL: f32 = 16.0;
pub const RADIUS_2XL: f32 = 24.0;
pub const RADIUS_FULL: f32 = 999.0;

// Radius roles. Buttons use 6, fields and cards use 8, dialogs use 12.
// Component contracts consume these roles; they are not renderer-specific.
pub const RADIUS_BUTTON: f32 = RADIUS_SM;
pub const RADIUS_ICON_BUTTON: f32 = RADIUS_SM;
pub const RADIUS_INPUT: f32 = RADIUS_SM;
pub const RADIUS_DROPDOWN: f32 = RADIUS_MD;
pub const RADIUS_POPOVER: f32 = RADIUS_MD;
pub const RADIUS_CARD: f32 = RADIUS_MD;
pub const RADIUS_DIALOG: f32 = RADIUS_LG;
pub const RADIUS_COMPOSER: f32 = RADIUS_XL;
pub const RADIUS_BADGE: f32 = RADIUS_FULL;
pub const RADIUS_BADGE_PILL: f32 = RADIUS_FULL;
pub const RADIUS_TOAST: f32 = RADIUS_MD;
pub const RADIUS_CODE_BLOCK: f32 = RADIUS_MD;

// ── 3. Typography scale & font helpers ───────────────────────────────────────

pub const FONT_SIZE_DISPLAY: f32 = 32.0;
pub const FONT_SIZE_SECTION_TITLE: f32 = 18.0;
pub const FONT_SIZE_SUBHEADING: f32 = 16.0;
pub const FONT_SIZE_BODY: f32 = 15.0;
pub const FONT_SIZE_BODY_SM: f32 = 14.0;
pub const FONT_SIZE_UI_LABEL: f32 = 13.0;
pub const FONT_SIZE_CAPTION: f32 = 12.0;
pub const FONT_SIZE_MONO_UI: f32 = 13.0;
pub const FONT_SIZE_MONO_SM: f32 = 11.5;
pub const FONT_SIZE_BADGE: f32 = 11.0;
pub const FONT_SIZE_KBD: f32 = 11.0;

// ── 4. Icon glyph sizes (hit-box sizes are owned by each component contract) ─

pub const ICON_XS: f32 = 12.0;
pub const ICON_SM: f32 = 14.0;
pub const ICON_DEFAULT: f32 = 16.0;
pub const ICON_TOOLBAR: f32 = 18.0;
pub const ICON_LG: f32 = 20.0;
pub const ICON_XL: f32 = 24.0;

// ── 5. Stroke & elevation scales ─────────────────────────────────────────────

pub const STROKE_THIN: f32 = 1.0;
pub const STROKE_FOCUS: f32 = 1.5;
pub const STROKE_THICK: f32 = 2.0;

// Elevation values are shared by windows, menus, popovers, and dialogs.
pub const SHADOW_OFFSET_Y: f32 = 8.0;
pub const SHADOW_BLUR: f32 = 24.0;
pub const SHADOW_ALPHA_LIGHT: u8 = 20;
pub const SHADOW_ALPHA_DARK: u8 = 40;
pub const WINDOW_SHADOW_ALPHA: u8 = 28;

// ── 6. Motion durations ──────────────────────────────────────────────────────

pub const DURATION_PRESS_SECS: f32 = 0.080;
pub const DURATION_HOVER_SECS: f32 = 0.140;
pub const DURATION_OVERLAY_SECS: f32 = 0.180;
pub const DURATION_TAB_TRANSITION_SECS: f32 = 0.200;
pub const DURATION_TOAST_DEFAULT_SECS: f32 = 5.0;

// ── Shell layout ────────────────────────────────────────────────────────────

pub const SHELL_TITLE_BAR_HEIGHT: f32 = 44.0;
pub const SHELL_STATUS_BAR_HEIGHT: f32 = 28.0;
pub const SHELL_RAIL_WIDTH: f32 = 48.0;
pub const SHELL_RAIL_ICON: f32 = 17.0;
/// Rail entries and the buttons of the title bar.
pub const SHELL_CONTROL_SIZE: f32 = 32.0;
pub const SHELL_SEARCH_WIDTH: f32 = 344.0;
pub const SHELL_CONNECTION_MAX_WIDTH: f32 = 280.0;
pub const SHELL_FILES_WIDTH: f32 = 296.0;

// ── Database explorer ───────────────────────────────────────────────────────

pub const EXPLORER_ROW_HEIGHT: f32 = 28.0;
pub const EXPLORER_ROW_HEIGHT_COMPACT: f32 = 24.0;
/// Columns, indexes, keys and triggers inside an expanded table.
pub const EXPLORER_SUB_ROW_HEIGHT: f32 = 24.0;
pub const EXPLORER_SUB_ROW_HEIGHT_COMPACT: f32 = 20.0;
pub const EXPLORER_MENU_WIDTH: f32 = 236.0;
pub const EXPLORER_DIALOG_WIDTH: f32 = 480.0;
pub const EXPLORER_DIALOG_SQL_HEIGHT: f32 = 160.0;

// ── DDL viewer layout ───────────────────────────────────────────────────────

pub const DDL_SUMMARY_WIDTH: f32 = 312.0;

// ── Routines (functions and procedures) ─────────────────────────────────────

pub const ROUTINE_RUN_DIALOG_MAX_HEIGHT: f32 = 620.0;
pub const ROUTINE_ARG_LABEL_WIDTH: f32 = 160.0;
pub const ROUTINE_ARG_INPUT_WIDTH: f32 = 260.0;
pub const ROUTINE_ARGS_LIST_MAX_HEIGHT: f32 = 220.0;
pub const ROUTINE_RESULT_MAX_HEIGHT: f32 = 220.0;
pub const ROUTINES_BROWSER_DIALOG_MAX_HEIGHT: f32 = 560.0;
pub const ROUTINES_BROWSER_LIST_MIN_HEIGHT: f32 = 120.0;
pub const ROUTINES_BROWSER_LIST_MAX_HEIGHT: f32 = 320.0;

// ── Query editor layout ─────────────────────────────────────────────────────

pub const QUERY_LIMIT_WIDTH: f32 = 116.0;
pub const QUERY_FILTER_WIDTH: f32 = 176.0;
/// Distance between a statement's controls and the right edge of the editor.
pub const QUERY_LENS_INSET: f32 = 20.0;
/// Below this editor width a statement shows Run without the Logic button.
pub const QUERY_LENS_FULL_WIDTH: f32 = 640.0;
pub const QUERY_ROW_NUMBER_WIDTH: f32 = 80.0;
pub const QUERY_COLUMN_WIDTH: f32 = 180.0;
/// Fits an ISO timestamp with its time zone.
pub const QUERY_TEMPORAL_COLUMN_WIDTH: f32 = 232.0;
pub const QUERY_PLAN_MESSAGES_WIDTH: f32 = 400.0;

// ── Data grid ───────────────────────────────────────────────────────────────

/// Row number column; it grows when it also names the state of staged rows.
pub const GRID_ROW_NUMBER_WIDTH: f32 = 88.0;
pub const GRID_ROW_STATE_WIDTH: f32 = 168.0;
pub const GRID_COLUMN_MIN_WIDTH: f32 = 128.0;
pub const GRID_COLUMN_MAX_WIDTH: f32 = 280.0;
/// Average advance of the header font, used to fit a column to its header.
pub const GRID_HEADER_CHAR_WIDTH: f32 = 7.5;
pub const GRID_HEADER_PADDING: f32 = 64.0;
/// The calendar button inside a date cell, without room for a value.
pub const GRID_DATE_BUTTON_WIDTH: f32 = 32.0;
pub const GRID_MENU_WIDTH: f32 = 280.0;
pub const GRID_MENU_HEIGHT: f32 = 320.0;
pub const GRID_SEARCH_WIDTH: f32 = 176.0;
pub const GRID_INSPECTOR_WIDTH: f32 = 272.0;
pub const EXPORT_PANEL_WIDTH: f32 = 340.0;
pub const GRID_REVIEW_HEIGHT: f32 = 248.0;
pub const GRID_DIALOG_WIDTH: f32 = 448.0;
pub const GRID_DIALOG_LIST_HEIGHT: f32 = 176.0;
pub const GRID_ROW_PANEL_WIDTH: f32 = 448.0;
pub const GRID_FIELD_WIDTH: f32 = 204.0;
pub const GRID_BATCH_HEIGHT: f32 = 280.0;
pub const GRID_PHRASE_WIDTH: f32 = 160.0;
pub const GRID_JSON_HEIGHT: f32 = 192.0;

// ── Query history ───────────────────────────────────────────────────────────

pub const HISTORY_ROW_HEIGHT: f32 = 32.0;
/// Fits a date with hours and minutes, for entries of another day.
pub const HISTORY_TIME_WIDTH: f32 = 108.0;
pub const HISTORY_OUTCOME_WIDTH: f32 = 176.0;
pub const HISTORY_SEARCH_WIDTH: f32 = 224.0;
pub const HISTORY_DETAILS_WIDTH: f32 = 320.0;
pub const HISTORY_DETAILS_MIN_WIDTH: f32 = 260.0;
pub const HISTORY_DETAILS_MAX_WIDTH: f32 = 640.0;

// ── Table properties layout ─────────────────────────────────────────────────

/// Below this window width the sections move from a side list to a row of tabs.
pub const PROPERTIES_WIDE_WINDOW: f32 = 1360.0;
pub const PROPERTIES_NAV_WIDTH: f32 = 160.0;
pub const PROPERTIES_INSPECTOR_WIDTH: f32 = 288.0;
pub const PROPERTIES_FILTER_WIDTH: f32 = 168.0;
pub const PROPERTIES_ROW_HEIGHT: f32 = 30.0;
pub const PROPERTIES_NUMBER_WIDTH: f32 = 36.0;
pub const PROPERTIES_CODE_HEIGHT: f32 = 64.0;
pub const PROPERTIES_BAR_HEIGHT: f32 = 4.0;
pub const PROPERTIES_REVIEW_WIDTH: f32 = 640.0;
pub const PROPERTIES_REVIEW_SQL_HEIGHT: f32 = 320.0;

// ── Onboarding layout ───────────────────────────────────────────────────────

pub const WELCOME_CONTENT_WIDTH: f32 = 896.0;
pub const WELCOME_COLUMN_MIN_WIDTH: f32 = 320.0;
pub const WELCOME_DRIVERS_WIDTH: f32 = 440.0;
pub const WELCOME_ACTIONS_WIDTH: f32 = 320.0;
pub const FONT_SIZE_HEADLINE: f32 = 24.0;
pub const FONT_SIZE_TITLE: f32 = 15.0;
/// Connection dialog, drawn at a 1280px window.
pub const DIALOG_WIDTH: f32 = 1024.0;
pub const DIALOG_CATALOG_WIDTH: f32 = 320.0;
pub const DIALOG_ENVIRONMENT_WIDTH: f32 = 150.0;
pub const DIALOG_AUTH_WIDTH: f32 = 140.0;
pub const DIALOG_TLS_MODE_WIDTH: f32 = 172.0;
pub const DIALOG_PORT_WIDTH: f32 = 90.0;
pub const DIALOG_SSH_PORT_WIDTH: f32 = 96.0;
pub const DIALOG_DATABASE_WIDTH: f32 = 180.0;
pub const DIALOG_TILE_ROW: f32 = 24.0;
pub const DIALOG_TILE_HEADER: f32 = 32.0;
pub const DIALOG_TILE_HEADING: f32 = 36.0;
pub const DIALOG_ICON_ROW: f32 = 14.0;
pub const DIALOG_ICON_FIELD: f32 = 15.0;
pub const DIALOG_ICON_CARD: f32 = 16.0;
pub const DIALOG_ICON_HEADER: f32 = 18.0;
pub const DIALOG_TAB_HEIGHT: f32 = 22.0;
pub const DIALOG_ROW_PADDING: f32 = 5.0;
pub const DIALOG_LINE_LABEL: f32 = 14.0;
pub const DIALOG_LINE_CAPTION: f32 = 16.0;
pub const DIALOG_LINE_BODY: f32 = 18.0;
pub const DIALOG_LINE_TITLE: f32 = 20.0;
/// Rem size the onboarding design is drawn against (its spacing steps are multiples of 4px).
pub const WELCOME_REM_SIZE: f32 = 16.0;

pub const IMPORT_TARGET_WIDTH: f32 = 220.0;
pub const IMPORT_CSV_HEIGHT: f32 = 96.0;
pub const IMPORT_REVIEW_SQL_HEIGHT: f32 = 200.0;
pub const IMPORT_MAPPING_COL_WIDTH: f32 = 160.0;
pub const IMPORT_MAPPING_SAMPLE_WIDTH: f32 = 140.0;
pub const IMPORT_MAPPING_TYPE_WIDTH: f32 = 110.0;
pub const IMPORT_MAPPING_CHECK_WIDTH: f32 = 24.0;

// ── View / materialized view layout ─────────────────────────────────────────

/// Zeroes a flex child's `min-height`/`min-width` so it can shrink below its content
/// (e.g. inside a scrollable column) instead of overflowing its parent.
pub const FLEX_MIN_CROSS_AXIS: f32 = 0.0;
/// Minimum height for the view/materialized view definition's SQL editor.
pub const VIEW_DEFINITION_EDITOR_MIN_HEIGHT: f32 = 120.0;
