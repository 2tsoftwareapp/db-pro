/// Header bar height for diff viewer.
pub const DIFF_HEADER_HEIGHT: f32 = 34.0;
/// Outer frame and header top corners rounding radius, in egui points.
pub const DIFF_CORNER_RADIUS: f32 = crate::tokens::RADIUS_CODE_BLOCK;
/// Title font size in diff header.
pub const DIFF_TITLE_FONT_SIZE: f32 = 12.5;
/// Diff summary statistics font size (+X -Y).
pub const DIFF_STATS_FONT_SIZE: f32 = 11.5;

/// Row height for each individual diff line.
pub const DIFF_LINE_HEIGHT: f32 = 20.0;
/// Font size for line numbers (old and new columns).
pub const DIFF_LINE_NUM_FONT_SIZE: f32 = 11.0;
/// Font size for change marker (+ / - / space).
pub const DIFF_MARKER_FONT_SIZE: f32 = 12.0;
/// Font size for diff line text content.
pub const DIFF_CONTENT_FONT_SIZE: f32 = 12.0;

/// Width of one monospace line-number digit in egui points.
pub const DIFF_LINE_NUM_CHAR_WIDTH: f32 = crate::tokens::SPACE_SM;
/// Left inset of the old line-number column in egui points.
pub const DIFF_OLD_NUM_INSET: f32 = crate::tokens::SPACE_SM;
/// Gap between diff line-number columns in egui points.
pub const DIFF_LINE_NUM_COLUMN_GAP: f32 = crate::tokens::SPACE_SM;
/// Width reserved for the diff marker column in egui points.
pub const DIFF_MARKER_COLUMN_WIDTH: f32 = 14.0;
/// Right-side breathing room after the longest diff line, in egui points.
pub const DIFF_CONTENT_RIGHT_PADDING: f32 = crate::tokens::SPACE_SM;
/// Bottom padding space in the diff container, in egui points.
pub const DIFF_BOTTOM_PADDING_Y: f32 = 6.0;
/// Right inset reserved for the header statistics text, in egui points.
pub const DIFF_HEADER_STATS_RIGHT_INSET: f32 = 14.0;
/// Left inset for the diff target title, in egui points.
pub const DIFF_HEADER_TITLE_LEFT_INSET: f32 = 12.0;
/// Horizontal gap between the clipped title and header statistics, in egui points.
pub const DIFF_HEADER_TITLE_STATS_GAP: f32 = 10.0;
/// Vertical text offset used to center the statistics galley in the header, in egui points.
pub const DIFF_HEADER_STATS_TEXT_Y_OFFSET: f32 = 6.5;
/// Vertical text offset used to center the title galley in the header, in egui points.
pub const DIFF_HEADER_TITLE_TEXT_Y_OFFSET: f32 = 7.0;
/// Top inset for line numbers, markers, and content within each diff row, in egui points.
pub const DIFF_ROW_TEXT_TOP_OFFSET: f32 = 2.0;

/// Maximum visible height of the synchronized split diff rows, in egui points.
pub const SPLIT_DIFF_MAX_HEIGHT: f32 = 360.0;
/// Minimum width of either split pane, in egui points.
pub const SPLIT_DIFF_MIN_PANE_WIDTH: f32 = 220.0;
/// Horizontal gap and divider width between split panes, in egui points.
pub const SPLIT_DIFF_PANE_GAP: f32 = 8.0;
/// Height of the fixed Before/After labels above the shared scroll area, in egui points.
pub const SPLIT_DIFF_PANE_LABEL_HEIGHT: f32 = 22.0;
/// Width of each previous/next hunk button, in egui points.
pub const SPLIT_DIFF_NAV_BUTTON_WIDTH: f32 = 28.0;
/// Reserved width of the current/total hunk label, in egui points.
pub const SPLIT_DIFF_NAV_LABEL_WIDTH: f32 = 44.0;
/// Gap between hunk navigation controls, in egui points.
pub const SPLIT_DIFF_NAV_GAP: f32 = 4.0;
/// Right inset of hunk navigation controls in the header, in egui points.
pub const SPLIT_DIFF_NAV_RIGHT_INSET: f32 = 8.0;
/// Minimum height of empty and stale split diff states, in egui points.
pub const SPLIT_DIFF_STATUS_HEIGHT: f32 = 88.0;
