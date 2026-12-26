//! GPUI units for the design scale shared with the egui shell (`db-pro-design-tokens`).
//!
//! Type follows desktop database IDEs: 14 body and editor (the Kit `rem`), 13 chrome, 12 captions,
//! 11 badges. Text sizes are expressed in `rems` relative to the 14px base so global UI zoom
//! (`Cmd+=` / `Cmd+-` / `Cmd+0`) scales custom surfaces in lockstep with GPUI Kit controls.

use db_pro_design_tokens as scale;
use gpui_kit::{px, rems, App, Pixels, Rems};

pub(crate) use scale::{
    EXPLORER_ROW_HEIGHT, EXPLORER_ROW_HEIGHT_COMPACT, EXPLORER_SUB_ROW_HEIGHT, EXPLORER_SUB_ROW_HEIGHT_COMPACT,
};

use super::preferences::current_ui_zoom;

const BASE_REM_PX: f32 = scale::FONT_SIZE_BODY_SM;

pub(crate) fn text_badge() -> Rems {
    rems(scale::FONT_SIZE_BADGE / BASE_REM_PX)
}

pub(crate) fn text_caption() -> Rems {
    rems(scale::FONT_SIZE_CAPTION / BASE_REM_PX)
}

pub(crate) fn text_ui() -> Rems {
    rems(scale::FONT_SIZE_UI_LABEL / BASE_REM_PX)
}

pub(crate) fn text_body() -> Rems {
    rems(scale::FONT_SIZE_BODY_SM / BASE_REM_PX)
}

pub(crate) fn text_panel_title() -> Rems {
    rems(scale::FONT_SIZE_SUBHEADING / BASE_REM_PX)
}

pub(crate) fn welcome_rem_size() -> Pixels {
    px(scale::WELCOME_REM_SIZE)
}

/// Fixed-size text for the welcome screen, which renders with its own rem size.
pub(crate) fn welcome_caption() -> Pixels {
    px(scale::FONT_SIZE_CAPTION)
}

pub(crate) fn welcome_ui() -> Pixels {
    px(scale::FONT_SIZE_UI_LABEL)
}

pub(crate) fn dialog_width() -> Pixels {
    px(scale::DIALOG_WIDTH)
}

pub(crate) fn dialog_catalog_width() -> Pixels {
    px(scale::DIALOG_CATALOG_WIDTH)
}

pub(crate) fn dialog_environment_width() -> Pixels {
    px(scale::DIALOG_ENVIRONMENT_WIDTH)
}

pub(crate) fn dialog_auth_width() -> Pixels {
    px(scale::DIALOG_AUTH_WIDTH)
}

pub(crate) fn dialog_tls_mode_width() -> Pixels {
    px(scale::DIALOG_TLS_MODE_WIDTH)
}

pub(crate) fn dialog_port_width() -> Pixels {
    px(scale::DIALOG_PORT_WIDTH)
}

pub(crate) fn dialog_ssh_port_width() -> Pixels {
    px(scale::DIALOG_SSH_PORT_WIDTH)
}

pub(crate) fn dialog_database_width() -> Pixels {
    px(scale::DIALOG_DATABASE_WIDTH)
}

pub(crate) fn dialog_tab_height() -> Pixels {
    px(scale::DIALOG_TAB_HEIGHT)
}

pub(crate) fn dialog_row_padding() -> Pixels {
    px(scale::DIALOG_ROW_PADDING)
}

pub(crate) fn dialog_line_label() -> Pixels {
    px(scale::DIALOG_LINE_LABEL)
}

pub(crate) fn dialog_line_caption() -> Pixels {
    px(scale::DIALOG_LINE_CAPTION)
}

pub(crate) fn dialog_line_body() -> Pixels {
    px(scale::DIALOG_LINE_BODY)
}

pub(crate) fn dialog_line_title() -> Pixels {
    px(scale::DIALOG_LINE_TITLE)
}

pub(crate) fn text_headline() -> Pixels {
    px(scale::FONT_SIZE_HEADLINE)
}

pub(crate) fn text_title() -> Pixels {
    px(scale::FONT_SIZE_TITLE)
}

pub(crate) fn welcome_drivers_width() -> Pixels {
    px(scale::WELCOME_DRIVERS_WIDTH)
}

pub(crate) fn welcome_actions_width() -> Pixels {
    px(scale::WELCOME_ACTIONS_WIDTH)
}

pub(crate) fn welcome_content_width() -> Pixels {
    px(scale::WELCOME_CONTENT_WIDTH)
}

pub(crate) fn welcome_column_min_width() -> Pixels {
    px(scale::WELCOME_COLUMN_MIN_WIDTH)
}

pub(crate) fn radius_xs() -> Pixels {
    px(scale::RADIUS_XS)
}

pub(crate) fn radius_sm() -> Pixels {
    px(scale::RADIUS_SM)
}

pub(crate) fn explorer_menu_width() -> Pixels {
    px(scale::EXPLORER_MENU_WIDTH)
}

pub(crate) fn explorer_dialog_width() -> Pixels {
    px(scale::EXPLORER_DIALOG_WIDTH)
}

pub(crate) fn explorer_dialog_sql_height() -> Pixels {
    px(scale::EXPLORER_DIALOG_SQL_HEIGHT)
}

pub(crate) fn routine_run_dialog_max_height() -> Pixels {
    px(scale::ROUTINE_RUN_DIALOG_MAX_HEIGHT)
}

pub(crate) fn routine_arg_label_width() -> Pixels {
    px(scale::ROUTINE_ARG_LABEL_WIDTH)
}

pub(crate) fn routine_arg_input_width() -> Pixels {
    px(scale::ROUTINE_ARG_INPUT_WIDTH)
}

pub(crate) fn routine_args_list_max_height() -> Pixels {
    px(scale::ROUTINE_ARGS_LIST_MAX_HEIGHT)
}

pub(crate) fn routine_result_max_height() -> Pixels {
    px(scale::ROUTINE_RESULT_MAX_HEIGHT)
}

pub(crate) fn routine_result_column_min_width() -> Pixels {
    px(scale::QUERY_COLUMN_WIDTH)
}

pub(crate) fn routines_browser_dialog_max_height() -> Pixels {
    px(scale::ROUTINES_BROWSER_DIALOG_MAX_HEIGHT)
}

pub(crate) fn routines_browser_list_min_height() -> Pixels {
    px(scale::ROUTINES_BROWSER_LIST_MIN_HEIGHT)
}

pub(crate) fn routines_browser_list_max_height() -> Pixels {
    px(scale::ROUTINES_BROWSER_LIST_MAX_HEIGHT)
}

pub(crate) fn radius_md() -> Pixels {
    px(scale::RADIUS_MD)
}

pub(crate) fn radius_lg() -> Pixels {
    px(scale::RADIUS_LG)
}

pub(crate) fn radius_full() -> Pixels {
    px(scale::RADIUS_FULL)
}

pub(crate) fn flex_min_cross_axis() -> Pixels {
    px(scale::FLEX_MIN_CROSS_AXIS)
}

pub(crate) fn view_definition_editor_min_height() -> Pixels {
    px(scale::VIEW_DEFINITION_EDITOR_MIN_HEIGHT)
}

/// Shell chrome is sized in pixels, so it looks the same on the welcome screen (which has its
/// own rem size) and in a workspace; the UI zoom is applied here.
fn shell(size: f32, cx: &App) -> Pixels {
    px(size * current_ui_zoom(cx))
}

pub(crate) fn shell_title_bar_height(cx: &App) -> Pixels {
    shell(scale::SHELL_TITLE_BAR_HEIGHT, cx)
}

pub(crate) fn shell_status_bar_height(cx: &App) -> Pixels {
    shell(scale::SHELL_STATUS_BAR_HEIGHT, cx)
}

pub(crate) fn shell_rail_width(cx: &App) -> Pixels {
    shell(scale::SHELL_RAIL_WIDTH, cx)
}

pub(crate) fn shell_control(cx: &App) -> Pixels {
    shell(scale::SHELL_CONTROL_SIZE, cx)
}

pub(crate) fn shell_rail_icon(cx: &App) -> Pixels {
    shell(scale::SHELL_RAIL_ICON, cx)
}

pub(crate) fn shell_search_width(cx: &App) -> Pixels {
    shell(scale::SHELL_SEARCH_WIDTH, cx)
}

pub(crate) fn shell_connection_max_width(cx: &App) -> Pixels {
    shell(scale::SHELL_CONNECTION_MAX_WIDTH, cx)
}

pub(crate) fn shell_files_width(cx: &App) -> Pixels {
    shell(scale::SHELL_FILES_WIDTH, cx)
}

pub(crate) fn shell_title_text(cx: &App) -> Pixels {
    shell(scale::FONT_SIZE_TITLE, cx)
}

pub(crate) fn shell_text(cx: &App) -> Pixels {
    shell(scale::FONT_SIZE_UI_LABEL, cx)
}

pub(crate) fn shell_caption(cx: &App) -> Pixels {
    shell(scale::FONT_SIZE_CAPTION, cx)
}

pub(crate) fn query_limit_width() -> Pixels {
    px(scale::QUERY_LIMIT_WIDTH)
}

pub(crate) fn query_filter_width() -> Pixels {
    px(scale::QUERY_FILTER_WIDTH)
}

pub(crate) fn query_lens_inset() -> Pixels {
    px(scale::QUERY_LENS_INSET)
}

pub(crate) fn query_frame_inset() -> Pixels {
    px(scale::SPACE_XXS)
}

pub(crate) fn query_lens_full_width() -> Pixels {
    px(scale::QUERY_LENS_FULL_WIDTH)
}

pub(crate) fn query_row_number_width() -> Pixels {
    px(scale::QUERY_ROW_NUMBER_WIDTH)
}

pub(crate) fn query_column_width() -> Pixels {
    px(scale::QUERY_COLUMN_WIDTH)
}

pub(crate) fn query_temporal_column_width() -> Pixels {
    px(scale::QUERY_TEMPORAL_COLUMN_WIDTH)
}

pub(crate) fn ddl_summary_width() -> Pixels {
    px(scale::DDL_SUMMARY_WIDTH)
}

pub(crate) fn query_plan_messages_width() -> Pixels {
    px(scale::QUERY_PLAN_MESSAGES_WIDTH)
}

pub(crate) fn grid_date_button_width() -> Pixels {
    px(scale::GRID_DATE_BUTTON_WIDTH)
}

pub(crate) fn grid_row_number_width() -> Pixels {
    px(scale::GRID_ROW_NUMBER_WIDTH)
}

pub(crate) fn grid_row_state_width() -> Pixels {
    px(scale::GRID_ROW_STATE_WIDTH)
}

pub(crate) fn grid_menu_width() -> Pixels {
    px(scale::GRID_MENU_WIDTH)
}

pub(crate) fn grid_menu_height() -> Pixels {
    px(scale::GRID_MENU_HEIGHT)
}

pub(crate) fn grid_search_width() -> Pixels {
    px(scale::GRID_SEARCH_WIDTH)
}

pub(crate) fn grid_inspector_width() -> Pixels {
    px(scale::GRID_INSPECTOR_WIDTH)
}

pub(crate) fn export_panel_width() -> Pixels {
    px(scale::EXPORT_PANEL_WIDTH)
}

pub(crate) fn grid_review_height() -> Pixels {
    px(scale::GRID_REVIEW_HEIGHT)
}

pub(crate) fn grid_dialog_width() -> Pixels {
    px(scale::GRID_DIALOG_WIDTH)
}

pub(crate) fn grid_dialog_list_height() -> Pixels {
    px(scale::GRID_DIALOG_LIST_HEIGHT)
}

pub(crate) fn grid_row_panel_width() -> Pixels {
    px(scale::GRID_ROW_PANEL_WIDTH)
}

pub(crate) fn grid_field_width() -> Pixels {
    px(scale::GRID_FIELD_WIDTH)
}

pub(crate) fn grid_batch_height() -> Pixels {
    px(scale::GRID_BATCH_HEIGHT)
}

pub(crate) fn grid_phrase_width() -> Pixels {
    px(scale::GRID_PHRASE_WIDTH)
}

pub(crate) fn grid_json_height() -> Pixels {
    px(scale::GRID_JSON_HEIGHT)
}

/// Width that fits a header of `chars` characters.
pub(crate) fn grid_column_width(chars: usize) -> Pixels {
    let width = chars as f32 * scale::GRID_HEADER_CHAR_WIDTH + scale::GRID_HEADER_PADDING;
    px(width.clamp(scale::GRID_COLUMN_MIN_WIDTH, scale::GRID_COLUMN_MAX_WIDTH))
}

pub(crate) fn history_row_height() -> Pixels {
    px(scale::HISTORY_ROW_HEIGHT)
}

pub(crate) fn history_time_width() -> Pixels {
    px(scale::HISTORY_TIME_WIDTH)
}

pub(crate) fn history_outcome_width() -> Pixels {
    px(scale::HISTORY_OUTCOME_WIDTH)
}

pub(crate) fn history_search_width() -> Pixels {
    px(scale::HISTORY_SEARCH_WIDTH)
}

pub(crate) fn history_details_width() -> Pixels {
    px(scale::HISTORY_DETAILS_WIDTH)
}

pub(crate) fn history_details_min_width() -> Pixels {
    px(scale::HISTORY_DETAILS_MIN_WIDTH)
}

pub(crate) fn history_details_max_width() -> Pixels {
    px(scale::HISTORY_DETAILS_MAX_WIDTH)
}

pub(crate) fn import_target_width() -> Pixels {
    px(scale::IMPORT_TARGET_WIDTH)
}

/// `min_w(zero())` / `min_h(zero())` let a flex child shrink below its content size
/// instead of forcing the row or column to overflow — the standard GPUI Kit idiom.
pub(crate) fn zero() -> Pixels {
    px(0.)
}

pub(crate) fn import_csv_height() -> Pixels {
    px(scale::IMPORT_CSV_HEIGHT)
}

pub(crate) fn import_review_sql_height() -> Pixels {
    px(scale::IMPORT_REVIEW_SQL_HEIGHT)
}

pub(crate) fn import_mapping_col_width() -> Pixels {
    px(scale::IMPORT_MAPPING_COL_WIDTH)
}

pub(crate) fn import_mapping_sample_width() -> Pixels {
    px(scale::IMPORT_MAPPING_SAMPLE_WIDTH)
}

pub(crate) fn import_mapping_type_width() -> Pixels {
    px(scale::IMPORT_MAPPING_TYPE_WIDTH)
}

pub(crate) fn import_mapping_check_width() -> Pixels {
    px(scale::IMPORT_MAPPING_CHECK_WIDTH)
}

pub(crate) fn properties_wide_window() -> Pixels {
    px(scale::PROPERTIES_WIDE_WINDOW)
}

pub(crate) fn properties_nav_width() -> Pixels {
    px(scale::PROPERTIES_NAV_WIDTH)
}

pub(crate) fn properties_inspector_width() -> Pixels {
    px(scale::PROPERTIES_INSPECTOR_WIDTH)
}

pub(crate) fn properties_filter_width() -> Pixels {
    px(scale::PROPERTIES_FILTER_WIDTH)
}

pub(crate) fn properties_row_height() -> Pixels {
    px(scale::PROPERTIES_ROW_HEIGHT)
}

pub(crate) fn properties_number_width() -> Pixels {
    px(scale::PROPERTIES_NUMBER_WIDTH)
}

pub(crate) fn properties_code_height() -> Pixels {
    px(scale::PROPERTIES_CODE_HEIGHT)
}

pub(crate) fn properties_bar_height() -> Pixels {
    px(scale::PROPERTIES_BAR_HEIGHT)
}

pub(crate) fn properties_review_width() -> Pixels {
    px(scale::PROPERTIES_REVIEW_WIDTH)
}

pub(crate) fn properties_review_sql_height() -> Pixels {
    px(scale::PROPERTIES_REVIEW_SQL_HEIGHT)
}
