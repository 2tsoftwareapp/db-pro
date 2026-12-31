//! Row renderers for the schema explorer tree. Every row shares one shell ([`tree_row`]).

use db_pro_core::domain::history::{SidebarDensity, SidebarObjectInfoMode, SidebarPreferences};
use db_pro_protocol::{UiSchemaColumn, UiSchemaForeignKey, UiSchemaIndex, UiSchemaSummary, UiTableSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::DropdownMenu as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, ClickEvent, Context, Hsla, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Pixels, StatefulInteractiveElement as _, Styled as _,
};

use super::sidebar_filter::render_highlighted_text;
use super::sidebar_menu::{build_sidebar_menu, with_sidebar_menu};
use super::sidebar_model::{
    column_badges, compact_count, is_open_preview_click, object_icon, ColumnBadge, TableSectionKind,
};
use super::sidebar_nav::SidebarCursor;
use super::sidebar_objects::{index_tag, ObjectKind};
use super::sidebar_vgroups::display_table_name;
use super::QueryWorkbench;
use crate::app::theme::{object_kind_color, ObjectKindToken};
use crate::app::tokens;

const TREE_INDENT_STEP: f32 = 14.;
const TREE_GUIDE_OFFSET: f32 = 10.;
/// Object-kind icons sit a step above `xsmall` so their colors read at a glance.
pub(super) const OBJECT_ICON_SIZE: Pixels = px(14.);

/// Wraps a tree row with `depth` vertical guide rails, so members line up under their parent.
pub(super) fn wrap_tree_row_with_guides(depth: usize, row: AnyElement, cx: &Context<QueryWorkbench>) -> AnyElement {
    if depth == 0 {
        return row;
    }
    let guide_color = cx.theme().border;
    let guides = (0..depth).map(|_| {
        div()
            .w(px(TREE_INDENT_STEP))
            .h_full()
            .flex_shrink_0()
            .pl(px(TREE_GUIDE_OFFSET))
            .child(div().w_px().h_full().bg(guide_color))
    });
    div()
        .flex()
        .items_center()
        .w_full()
        .h_full()
        .children(guides)
        .child(div().flex_1().min_w_0().child(row))
        .into_any_element()
}

pub(super) fn row_height_for(density: SidebarDensity) -> f32 {
    match density {
        SidebarDensity::Normal => tokens::EXPLORER_ROW_HEIGHT,
        SidebarDensity::Compact => tokens::EXPLORER_ROW_HEIGHT_COMPACT,
    }
}

pub(super) fn sub_row_height_for(density: SidebarDensity) -> f32 {
    match density {
        SidebarDensity::Normal => tokens::EXPLORER_SUB_ROW_HEIGHT,
        SidebarDensity::Compact => tokens::EXPLORER_SUB_ROW_HEIGHT_COMPACT,
    }
}

/// State every row needs: whether it is highlighted, and how tall it is.
#[derive(Clone, Copy)]
pub(super) struct RowState {
    pub(super) active: bool,
    pub(super) open: bool,
    pub(super) density: SidebarDensity,
}

pub(super) struct TableRowState<'a> {
    pub(super) table: &'a UiTableSummary,
    pub(super) key: String,
    pub(super) row: RowState,
    pub(super) is_hovered: bool,
    pub(super) highlight_spans: Option<&'a [(usize, usize)]>,
    pub(super) preferences: &'a SidebarPreferences,
}

pub(super) struct ColumnRowState<'a> {
    pub(super) table_key: &'a str,
    pub(super) index: usize,
    pub(super) column: &'a UiSchemaColumn,
    pub(super) is_fk: bool,
    pub(super) row: RowState,
    pub(super) highlight_spans: Option<&'a [(usize, usize)]>,
}

/// Shared frame: height, radius, hover, and the blue highlight of the current row.
fn tree_row(id: String, active: bool, height: f32, cx: &Context<QueryWorkbench>) -> gpui_kit::Stateful<gpui_kit::Div> {
    let theme = cx.theme();
    let (background, border, hover) = if active {
        (theme.list_active, theme.list_active_border, theme.list_active)
    } else {
        let clear = gpui_kit::transparent_black();
        (clear, clear, theme.secondary_hover)
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1p5()
        .h(px(height))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(border)
        .bg(background)
        .text_size(tokens::text_caption())
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(move |row| row.bg(hover))
}

fn kind_icon(icon: LucideIcon, token: ObjectKindToken, cx: &Context<QueryWorkbench>) -> Icon {
    Icon::new(icon)
        .size(OBJECT_ICON_SIZE)
        .text_color(object_kind_color(token, cx.theme()))
}

fn chevron(open: bool, cx: &Context<QueryWorkbench>) -> Icon {
    Icon::new(if open {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    })
    .xsmall()
    .text_color(cx.theme().muted_foreground)
}

fn mono_name(name: String, cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .font_family(cx.theme().mono_font_family.clone())
        .child(name)
}

/// Right-aligned type, count or tag.
fn trailing(text: String, color: Hsla, cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    div()
        .flex_shrink_0()
        .max_w_1_2()
        .truncate()
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::text_badge())
        .text_color(color)
        .child(text)
}

pub(super) fn render_sidebar_schema_row(name: &str, row: RowState, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let cursor = SidebarCursor::Schema(name.to_owned());
    let toggle = cursor.clone();
    let muted = cx.theme().muted_foreground;
    let icon = if row.open {
        LucideIcon::FolderOpen
    } else {
        LucideIcon::Folder
    };
    let element = tree_row(
        format!("sidebar-schema-{name}"),
        row.active,
        row_height_for(row.density),
        cx,
    )
    .on_click(cx.listener(move |this, _, window, cx| this.click_sidebar_folder(&toggle, window, cx)))
    .child(kind_icon(icon, ObjectKindToken::Schema, cx))
    .child(mono_name(name.to_owned(), cx).font_semibold())
    .child(trailing("schema".to_owned(), muted, cx));
    with_sidebar_menu(element, cursor, cx)
}

pub(super) fn render_sidebar_group_row(
    schema: &str,
    kind: ObjectKind,
    count: usize,
    row: RowState,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cursor = SidebarCursor::ObjectGroup {
        schema: schema.to_owned(),
        kind,
    };
    let muted = cx.theme().muted_foreground;
    tree_row(
        format!("sidebar-group-{schema}-{}", kind.label()),
        row.active,
        row_height_for(row.density),
        cx,
    )
    .on_click(cx.listener(move |this, _, window, cx| this.click_sidebar_folder(&cursor, window, cx)))
    .child(chevron(row.open, cx))
    .child(kind_icon(object_icon(kind), kind.token(), cx))
    .child(div().flex_1().min_w_0().truncate().font_medium().child(kind.label()))
    .child(trailing(count.to_string(), muted, cx))
    .into_any_element()
}

/// Item of the Views, Functions, Triggers, Sequences and Indexes groups.
pub(super) fn render_sidebar_object_row(
    kind: ObjectKind,
    index: usize,
    summary: &UiSchemaSummary,
    row: RowState,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let Some(label) = kind.item_label(summary, index) else {
        return div().into_any_element();
    };
    let tag_color = match kind {
        ObjectKind::Views | ObjectKind::Functions => object_kind_color(kind.token(), cx.theme()),
        _ => cx.theme().muted_foreground,
    };
    let element = tree_row(
        format!("sidebar-object-{}-{index}", kind.label()),
        row.active,
        row_height_for(row.density),
        cx,
    )
    .child(kind_icon(object_icon(kind), kind.token(), cx))
    .child(mono_name(label.name, cx))
    .child(trailing(label.tag, tag_color, cx));
    object_row(element, SidebarCursor::ObjectItem { kind, index }, cx)
}

/// Click selects, double-click opens, right-click shows the object's menu.
fn object_row(
    row: gpui_kit::Stateful<gpui_kit::Div>,
    cursor: SidebarCursor,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let clicked = cursor.clone();
    let row = row.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
        this.place_sidebar_cursor(clicked.clone(), window, cx);
        if is_open_preview_click(event.click_count(), event.modifiers()) {
            this.activate_sidebar_object(&clicked, window, cx);
        }
        cx.notify();
    }));
    with_sidebar_menu(row, cursor, cx)
}

pub(super) fn render_sidebar_table_row(state: TableRowState<'_>, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let TableRowState {
        table,
        key,
        row,
        is_hovered,
        highlight_spans,
        preferences,
    } = state;
    let cursor = SidebarCursor::Table(key.clone());
    let (click_key, hover_key) = (key.clone(), key.clone());
    let (schema, name) = (table.schema.clone(), table.name.clone());
    let colors = cx.theme().colors;
    let label = render_highlighted_text(
        display_table_name(&table.name, &preferences.hidden_table_prefixes),
        highlight_spans.filter(|_| preferences.hidden_table_prefixes.is_empty()),
        colors.primary.opacity(0.22),
        colors.foreground,
    );
    let toggle = cursor.clone();
    let count_color = if row.active {
        object_kind_color(ObjectKindToken::Table, cx.theme())
    } else {
        colors.muted_foreground
    };
    let element = tree_row(
        format!("sidebar-table-{key}"),
        row.active,
        row_height_for(row.density),
        cx,
    )
    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
        if *hovered {
            this.sidebar.hovered_table = Some(hover_key.clone());
        } else if this.sidebar.hovered_table.as_ref() == Some(&hover_key) {
            this.sidebar.hovered_table = None;
        }
        cx.notify();
    }))
    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
        let click = (event.modifiers(), event.click_count());
        this.click_sidebar_table(&click_key, (&schema, &name), click, window, cx);
    }))
    .child(
        Button::new(format!("sidebar-table-toggle-{key}"))
            .ghost()
            .xsmall()
            .icon(chevron(row.open, cx))
            .accessibility_label(if row.open { "Collapse table" } else { "Expand table" })
            .aria_expanded(row.open)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_sidebar_node(&toggle, cx);
            })),
    )
    .child(kind_icon(object_icon(ObjectKind::Tables), ObjectKindToken::Table, cx))
    .child(
        div()
            .flex_1()
            .min_w_0()
            .font_family(cx.theme().mono_font_family.clone())
            .child(label),
    )
    .children(table_count(table, preferences.info_mode).map(|text| trailing(text, count_color, cx)))
    .when(row.active || is_hovered, |element| {
        element.child(render_table_menu_button(&key, cursor.clone(), cx))
    });
    with_sidebar_menu(element, cursor, cx)
}

fn table_count(table: &UiTableSummary, mode: SidebarObjectInfoMode) -> Option<String> {
    match mode {
        SidebarObjectInfoMode::Hidden => None,
        SidebarObjectInfoMode::RowCount => table.row_count.map(compact_count),
        SidebarObjectInfoMode::ColumnCount => Some(format!("{} cols", table.columns.len())),
    }
}

fn column_type_label(column: &UiSchemaColumn) -> String {
    if column.nullable && !column.is_primary_key {
        format!("{}?", column.data_type)
    } else {
        column.data_type.clone()
    }
}

/// The "…" button: the same menu as a right-click, for people who do not look for one.
fn render_table_menu_button(key: &str, cursor: SidebarCursor, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let workbench = cx.weak_entity();
    div()
        .flex_shrink_0()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            Button::new(format!("sidebar-table-menu-{key}"))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Ellipsis)
                .accessibility_label("Table actions")
                .dropdown_menu(move |menu, window, cx| build_sidebar_menu(menu, &cursor, &workbench, (window, cx))),
        )
        .into_any_element()
}

pub(super) fn render_sidebar_column_row(state: ColumnRowState<'_>, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let column = state.column;
    let colors = cx.theme().colors;
    let badges = column_badges(column, state.is_fk);
    let element = tree_row(
        format!("sidebar-col-{}-{}", state.table_key, column.name),
        state.row.active,
        sub_row_height_for(state.row.density),
        cx,
    )
    .child(column_icon(&badges, cx))
    .child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_family(cx.theme().mono_font_family.clone())
            .child(render_highlighted_text(
                &column.name,
                state.highlight_spans,
                colors.primary.opacity(0.22),
                colors.foreground,
            )),
    )
    .child(trailing(column_type_label(column), colors.muted_foreground, cx));
    let cursor = SidebarCursor::Column {
        table_id: state.table_key.to_owned(),
        column_index: state.index,
    };
    object_row(element, cursor, cx)
}

#[cfg(test)]
#[path = "tests/sidebar_rows_tests.rs"]
mod tests;

/// Key for a primary key, link for a foreign key, and a plain dot otherwise.
fn column_icon(badges: &[ColumnBadge], cx: &Context<QueryWorkbench>) -> AnyElement {
    let slot = div().flex().flex_shrink_0().items_center().justify_center().w_4();
    if badges.contains(&ColumnBadge::Pk) {
        return slot
            .child(kind_icon(LucideIcon::KeyRound, ObjectKindToken::PrimaryKey, cx))
            .into_any_element();
    }
    if badges.contains(&ColumnBadge::Fk) {
        return slot
            .child(kind_icon(LucideIcon::Link2, ObjectKindToken::ForeignKey, cx))
            .into_any_element();
    }
    slot.child(div().size_1().rounded_full().bg(cx.theme().muted_foreground))
        .into_any_element()
}

pub(super) fn render_sidebar_section_row(
    table_id: &str,
    section: TableSectionKind,
    count: usize,
    row: RowState,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cursor = SidebarCursor::TableSection {
        table_id: table_id.to_owned(),
        section,
    };
    let (icon, token) = match section {
        TableSectionKind::Indexes => (object_icon(ObjectKind::Indexes), ObjectKindToken::Index),
        TableSectionKind::ForeignKeys => (LucideIcon::Link2, ObjectKindToken::ForeignKey),
        TableSectionKind::Triggers => (object_icon(ObjectKind::Triggers), ObjectKindToken::Trigger),
    };
    let muted = cx.theme().muted_foreground;
    tree_row(
        format!("sidebar-section-{}", section.key_for(table_id)),
        row.active,
        sub_row_height_for(row.density),
        cx,
    )
    .on_click(cx.listener(move |this, _, window, cx| this.click_sidebar_folder(&cursor, window, cx)))
    .child(chevron(row.open, cx))
    .child(kind_icon(icon, token, cx))
    .child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(muted)
            .child(section.label()),
    )
    .child(trailing(count.to_string(), muted, cx))
    .into_any_element()
}

pub(super) fn render_sidebar_index_row(
    (table_id, index_pos): (&str, usize),
    index: &UiSchemaIndex,
    row: RowState,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cursor = SidebarCursor::Index {
        table_id: table_id.to_owned(),
        index_pos,
    };
    let label = if index.columns.is_empty() {
        index.name.clone()
    } else {
        format!("{} ({})", index.name, index.columns.join(", "))
    };
    let muted = cx.theme().muted_foreground;
    let element = tree_row(
        format!("sidebar-index-{table_id}-{index_pos}"),
        row.active,
        sub_row_height_for(row.density),
        cx,
    )
    .child(kind_icon(object_icon(ObjectKind::Indexes), ObjectKindToken::Index, cx))
    .child(mono_name(label, cx))
    .child(trailing(index_tag(index.primary, index.unique).to_owned(), muted, cx));
    object_row(element, cursor, cx)
}

pub(super) fn render_sidebar_fk_row(
    (table_id, fk_index): (&str, usize),
    key: &UiSchemaForeignKey,
    row: RowState,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cursor = SidebarCursor::ForeignKey {
        table_id: table_id.to_owned(),
        fk_index,
    };
    let muted = cx.theme().muted_foreground;
    let element = tree_row(
        format!("sidebar-fk-{table_id}-{fk_index}"),
        row.active,
        sub_row_height_for(row.density),
        cx,
    )
    .child(kind_icon(LucideIcon::Link2, ObjectKindToken::ForeignKey, cx))
    .child(mono_name(key.from_columns.join(", "), cx))
    .child(trailing(format!("→ {}", key.to_table), muted, cx));
    object_row(element, cursor, cx)
}

pub(super) fn render_sidebar_trigger_row(
    (table_id, trigger_index): (&str, usize),
    trigger: &db_pro_protocol::UiTriggerSummary,
    row: RowState,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cursor = SidebarCursor::Trigger {
        table_id: table_id.to_owned(),
        trigger_index,
    };
    let muted = cx.theme().muted_foreground;
    let (token_opacity, tag) = if trigger.enabled {
        (1., format!("{} {}", trigger.timing, trigger.event).to_ascii_lowercase())
    } else {
        (0.5, "off".to_owned())
    };
    let color = object_kind_color(ObjectKindToken::Trigger, cx.theme()).opacity(token_opacity);
    let element = tree_row(
        format!("sidebar-trigger-{table_id}-{trigger_index}"),
        row.active,
        sub_row_height_for(row.density),
        cx,
    )
    .child(
        Icon::new(object_icon(ObjectKind::Triggers))
            .size(OBJECT_ICON_SIZE)
            .text_color(color),
    )
    .child(mono_name(trigger.name.clone(), cx).when(!trigger.enabled, |name| name.text_color(muted)))
    .child(trailing(tag, muted, cx));
    object_row(element, cursor, cx)
}
