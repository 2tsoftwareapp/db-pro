//! Individual row renderers for the schema explorer table tree (schema, table, column, FK, trigger).

use db_pro_core::domain::history::{SidebarDensity, SidebarObjectInfoMode, SidebarPreferences};
use db_pro_protocol::{UiSchemaColumn, UiSchemaForeignKey, UiSchemaIndex, UiTableSummary, UiTriggerSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    tag::Tag,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _,
};

use super::sidebar_filter::render_highlighted_text;
use super::sidebar_menu::{with_sidebar_menu, SidebarMenuItem};
use super::sidebar_model::{
    column_badges, object_icon, ColumnBadge, SidebarCursor, SidebarMenuTarget, TableSectionKind,
};
use super::sidebar_objects::ObjectKind;
use super::sidebar_vgroups::display_table_name;
use super::sidebar_view::{COLUMN_ROW_HEIGHT, ROW_HEIGHT};
use super::QueryWorkbench;
use crate::app::theme::{driver_accent_color, driver_short_tag, object_kind_color, ObjectKindToken};
use crate::app::tokens;

const TREE_INDENT_STEP: f32 = 12.;
/// Object-kind icons sit a step above `xsmall` so their colors read at a glance.
pub(super) const OBJECT_ICON_SIZE: Pixels = px(14.);

/// Wraps a tree row with `depth` vertical guide rails so every hierarchy level
/// (`Group → Schema → Table → Section → Member`) reads cleanly at a glance.
pub(super) fn wrap_tree_row_with_guides(depth: usize, row: AnyElement, cx: &Context<QueryWorkbench>) -> AnyElement {
    if depth == 0 {
        return row;
    }
    let guide_color = cx.theme().border.opacity(0.38);
    let mut container = div().flex().items_center().w_full().h_full();
    for _ in 0..depth {
        container = container.child(
            div()
                .w(px(TREE_INDENT_STEP))
                .h_full()
                .flex_shrink_0()
                .pl(px(7.))
                .child(div().w(px(1.)).h_full().bg(guide_color)),
        );
    }
    container
        .child(div().flex_1().min_w(px(0.)).child(row))
        .into_any_element()
}

pub(super) fn row_height_for(_density: SidebarDensity) -> f32 {
    ROW_HEIGHT
}

pub(super) fn sub_row_height_for(_density: SidebarDensity) -> f32 {
    COLUMN_ROW_HEIGHT
}

pub(super) struct ConnectionRootRowState<'a> {
    pub(super) name: &'a str,
    pub(super) database: &'a str,
    pub(super) driver: &'a str,
    pub(super) is_open: bool,
    pub(super) is_cursor: bool,
    pub(super) density: SidebarDensity,
}

pub(super) fn render_sidebar_connection_root_row(
    state: ConnectionRootRowState<'_>,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let colors = cx.theme().colors;
    let short_db = std::path::Path::new(state.database.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(state.database.trim());
    let driver_color = driver_accent_color(state.driver, cx.theme());
    let chevron = if state.is_open {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    div()
        .id("sidebar-connection-root")
        .flex()
        .items_center()
        .gap_1()
        .h(px(row_height_for(state.density)))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_caption())
        .font_semibold()
        .text_color(colors.foreground)
        .cursor_pointer()
        .when(state.is_cursor, |row| row.bg(colors.primary.opacity(0.12)))
        .hover(|row| {
            row.bg(if state.is_cursor {
                colors.primary.opacity(0.12)
            } else {
                colors.secondary_hover
            })
        })
        .when(state.is_cursor, |row| row.child(selection_bar(cx)))
        .on_click(cx.listener(|this, _, window, cx| {
            this.place_sidebar_cursor(SidebarCursor::ConnectionRoot, window, cx);
            this.toggle_sidebar_connection(cx);
        }))
        .child(Icon::new(chevron).xsmall().text_color(colors.muted_foreground))
        .child(render_connection_driver_badge(state.driver, driver_color, cx))
        .child(div().flex_1().min_w(px(0.)).truncate().child(state.name.to_owned()))
        .when(!short_db.is_empty(), |row| {
            row.child(
                div()
                    .max_w(px(72.))
                    .truncate()
                    .flex_shrink_0()
                    .text_size(tokens::text_badge())
                    .font_normal()
                    .text_color(colors.muted_foreground)
                    .child(short_db.to_owned()),
            )
        })
        .into_any_element()
}

fn render_connection_driver_badge(
    driver: &str,
    driver_color: gpui_kit::Hsla,
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .px_1()
        .h(px(16.))
        .rounded(tokens::radius_xs())
        .bg(driver_color.opacity(0.16))
        .text_size(tokens::text_badge())
        .font_semibold()
        .text_color(driver_color)
        .child(driver_short_tag(driver))
        .child(
            div()
                .absolute()
                .right(px(-2.))
                .bottom(px(-2.))
                .size(px(6.))
                .rounded_full()
                .bg(cx.theme().success)
                .border_1()
                .border_color(cx.theme().background),
        )
        .into_any_element()
}

pub(super) struct SchemaRowState<'a> {
    pub(super) name: &'a str,
    pub(super) table_count: usize,
    pub(super) is_open: bool,
    pub(super) is_cursor: bool,
    pub(super) density: SidebarDensity,
}

pub(super) struct TableRowState<'a> {
    pub(super) table: &'a UiTableSummary,
    pub(super) key: String,
    pub(super) is_selected: bool,
    pub(super) is_hovered: bool,
    pub(super) is_expanded: bool,
    pub(super) highlight_spans: Option<&'a [(usize, usize)]>,
    pub(super) preferences: &'a SidebarPreferences,
}

pub(super) struct ColumnRowState<'a> {
    pub(super) table_key: &'a str,
    pub(super) index: usize,
    pub(super) column: &'a UiSchemaColumn,
    pub(super) is_fk: bool,
    pub(super) is_cursor: bool,
    pub(super) highlight_spans: Option<&'a [(usize, usize)]>,
    pub(super) density: SidebarDensity,
}

pub(super) fn selection_bar(cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .w(px(2.))
        .bg(cx.theme().primary)
        .into_any_element()
}

pub(super) fn spaced_uppercase(text: &str) -> String {
    text.to_ascii_uppercase()
        .chars()
        .map(|ch| ch.to_string())
        .collect::<Vec<_>>()
        .join("\u{2009}")
}

pub(super) fn render_sidebar_schema_row(state: SchemaRowState<'_>, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let colors = cx.theme().colors;
    let toggle_name = state.name.to_owned();
    let cursor = SidebarCursor::Schema(state.name.to_owned());
    div()
        .id(format!("sidebar-schema-{}", state.name))
        .flex()
        .items_center()
        .gap_1()
        .h(px(row_height_for(state.density)))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_badge())
        .font_semibold()
        .text_color(colors.muted_foreground)
        .cursor_pointer()
        .when(state.is_cursor, |row| row.bg(colors.primary.opacity(0.12)))
        .hover(|row| {
            row.bg(if state.is_cursor {
                colors.primary.opacity(0.12)
            } else {
                colors.secondary_hover
            })
        })
        .when(state.is_cursor, |row| row.child(selection_bar(cx)))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(cursor.clone(), window, cx);
            if let Some(summary) = this.active_tab().query_schema.summary.clone() {
                this.toggle_sidebar_schema(&toggle_name, &summary, cx);
            }
        }))
        .child(
            Icon::new(if state.is_open {
                LucideIcon::ChevronDown
            } else {
                LucideIcon::ChevronRight
            })
            .xsmall(),
        )
        .child(
            Icon::new(LucideIcon::Database)
                .size(OBJECT_ICON_SIZE)
                .text_color(cx.theme().warning),
        )
        .child(div().flex_1().min_w(px(0.)).truncate().child(state.name.to_owned()))
        .child(
            div()
                .flex_shrink_0()
                .text_size(tokens::text_badge())
                .child(state.table_count.to_string()),
        )
        .into_any_element()
}

pub(super) fn render_sidebar_table_entry(state: TableRowState<'_>, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let table = state.table;
    let key = state.key;
    let select_key = key.clone();
    let menu_item = SidebarMenuItem {
        schema: table.schema.clone(),
        name: table.name.clone(),
        column: None,
        definition: None,
    };
    let preview_schema = table.schema.clone();
    let preview_name = table.name.clone();
    let click_schema = table.schema.clone();
    let click_name = table.name.clone();
    let hover_key = key.clone();
    let colors = cx.theme().colors;
    let chevron = if state.is_expanded {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };

    let header = div()
        .id(format!("sidebar-table-{key}"))
        .flex()
        .items_center()
        .gap_1()
        .h(px(row_height_for(state.preferences.density)))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_caption())
        .font_medium()
        .cursor_pointer()
        .when(state.is_selected, |row| row.bg(colors.primary.opacity(0.12)))
        .hover(|row| {
            row.bg(if state.is_selected {
                colors.primary.opacity(0.12)
            } else {
                colors.secondary_hover
            })
        })
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                this.sidebar.hovered_table = Some(hover_key.clone());
            } else if this.sidebar.hovered_table.as_deref() == Some(hover_key.as_str()) {
                this.sidebar.hovered_table = None;
            }
            cx.notify();
        }))
        .on_click(cx.listener(move |this, event: &gpui_kit::ClickEvent, window, cx| {
            this.click_sidebar_table(
                &select_key,
                (&click_schema, &click_name),
                event.modifiers(),
                event.click_count(),
                window,
                cx,
            );
        }))
        .when(state.is_selected, |row| row.child(selection_bar(cx)))
        .child(Icon::new(chevron).xsmall().text_color(colors.muted_foreground))
        .child(
            Icon::new(object_icon(ObjectKind::Tables))
                .size(OBJECT_ICON_SIZE)
                .text_color(object_kind_color(ObjectKindToken::Table, cx.theme())),
        )
        .child(div().flex_1().min_w(px(0.)).child(render_highlighted_text(
            display_table_name(&table.name, &state.preferences.hidden_table_prefixes),
            if state.preferences.hidden_table_prefixes.is_empty() {
                state.highlight_spans
            } else {
                None
            },
            colors.primary.opacity(0.22),
            colors.foreground,
        )))
        .when(state.is_selected || state.is_hovered, |row| {
            row.children(render_table_count_meta(table, state.preferences.info_mode, cx))
        })
        .when(state.is_selected || state.is_hovered, |row| {
            row.child(render_table_preview_button(&key, preview_schema, preview_name, cx))
        });

    with_sidebar_menu(header, SidebarMenuTarget::Table, menu_item, cx.weak_entity())
}

fn render_table_count_meta(
    table: &UiTableSummary,
    mode: SidebarObjectInfoMode,
    cx: &Context<QueryWorkbench>,
) -> Option<AnyElement> {
    let muted = cx.theme().colors.muted_foreground;
    match mode {
        SidebarObjectInfoMode::Hidden => None,
        SidebarObjectInfoMode::ColumnCount => Some(
            div()
                .flex_shrink_0()
                .text_size(tokens::text_badge())
                .text_color(muted)
                .child(format!("{} cols", table.columns.len()))
                .into_any_element(),
        ),
        SidebarObjectInfoMode::RowCount => Some(if let Some(count) = table.row_count {
            div()
                .flex_shrink_0()
                .text_size(tokens::text_badge())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(muted)
                .child(format!("{count} rows"))
                .into_any_element()
        } else {
            div()
                .flex_shrink_0()
                .text_size(tokens::text_badge())
                .text_color(muted)
                .child(format!("{} cols", table.columns.len()))
                .into_any_element()
        }),
    }
}

fn render_table_preview_button(
    key: &str,
    schema: String,
    name: String,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    div()
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            Button::new(format!("sidebar-preview-{key}"))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Eye)
                .tooltip("View rows")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_table_preview(schema.clone(), name.clone(), window, cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}

pub(super) fn render_sidebar_column_row(state: ColumnRowState<'_>, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let column = state.column;
    let col_name = column.name.clone();
    let cursor = SidebarCursor::Column {
        table_id: state.table_key.to_owned(),
        column_index: state.index,
    };
    let badges = column_badges(column, state.is_fk);
    let has_relation_icon = badges
        .iter()
        .any(|badge| matches!(badge, ColumnBadge::Pk | ColumnBadge::Fk));
    let is_pk = badges.contains(&ColumnBadge::Pk);
    let menu_item = SidebarMenuItem {
        schema: String::new(),
        name: col_name.clone(),
        column: Some(col_name.clone()),
        definition: None,
    };
    let row = sub_row_shell(
        format!("sidebar-col-{}-{}", state.table_key, column.name),
        state.is_cursor,
        state.density,
        cx,
    )
    .on_click(cx.listener(move |this, _, window, cx| {
        this.place_sidebar_cursor(cursor.clone(), window, cx);
    }))
    .child(render_column_left(
        &badges,
        has_relation_icon,
        column,
        state.highlight_spans,
        cx,
    ))
    .child(render_column_right(column, is_pk, cx));
    with_sidebar_menu(row, SidebarMenuTarget::Column, menu_item, cx.weak_entity())
}

fn render_column_left(
    badges: &[ColumnBadge],
    has_relation_icon: bool,
    column: &UiSchemaColumn,
    highlight_spans: Option<&[(usize, usize)]>,
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let colors = cx.theme().colors;
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .min_w(px(0.))
        .flex_1()
        .when(!has_relation_icon, |row| {
            row.child(
                Icon::new(LucideIcon::Columns3)
                    .size(OBJECT_ICON_SIZE)
                    .text_color(object_kind_color(ObjectKindToken::Column, cx.theme())),
            )
        })
        .children(badges.iter().filter_map(|badge| {
            match badge {
                ColumnBadge::Pk => Some(
                    Icon::new(LucideIcon::KeyRound)
                        .size(OBJECT_ICON_SIZE)
                        .text_color(object_kind_color(ObjectKindToken::PrimaryKey, cx.theme()))
                        .into_any_element(),
                ),
                ColumnBadge::Fk => Some(
                    Icon::new(LucideIcon::Link2)
                        .size(OBJECT_ICON_SIZE)
                        .text_color(object_kind_color(ObjectKindToken::ForeignKey, cx.theme()))
                        .into_any_element(),
                ),
                ColumnBadge::Nullable => None,
            }
        }))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_color(if column.nullable {
                    colors.muted_foreground
                } else {
                    colors.foreground
                })
                .child(render_highlighted_text(
                    &column.name,
                    highlight_spans,
                    colors.primary.opacity(0.22),
                    colors.foreground,
                )),
        )
        .into_any_element()
}

fn render_column_right(column: &UiSchemaColumn, is_pk: bool, cx: &Context<QueryWorkbench>) -> AnyElement {
    let colors = cx.theme().colors;
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_1()
        .when(column.nullable && !is_pk, |row| {
            row.child(
                div()
                    .px_1()
                    .rounded(tokens::radius_xs())
                    .bg(colors.muted.opacity(0.6))
                    .text_size(tokens::text_badge())
                    .text_color(colors.muted_foreground)
                    .child("NULL"),
            )
        })
        .child(
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::text_badge())
                .text_color(colors.muted_foreground)
                .child(column.data_type.clone()),
        )
        .into_any_element()
}

pub(super) fn render_sidebar_index_row(
    table_key: &str,
    index_pos: usize,
    index: &UiSchemaIndex,
    (is_cursor, density): (bool, SidebarDensity),
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cursor = SidebarCursor::Index {
        table_id: table_key.to_owned(),
        index_pos,
    };
    let menu_item = SidebarMenuItem {
        schema: index.schema.clone(),
        name: index.table_name.clone(),
        column: Some(index.name.clone()),
        definition: None,
    };
    let badge = if index.primary {
        "PK"
    } else if index.unique {
        "UNIQ"
    } else {
        "IDX"
    };
    let label = if index.columns.is_empty() {
        index.name.clone()
    } else {
        format!("{} ({})", index.name, index.columns.join(", "))
    };
    let row = sub_row_shell(format!("sidebar-idx-{table_key}-{index_pos}"), is_cursor, density, cx)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(cursor.clone(), window, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .min_w(px(0.))
                .flex_1()
                .child(
                    Icon::new(LucideIcon::ArrowDownWideNarrow)
                        .size(OBJECT_ICON_SIZE)
                        .text_color(object_kind_color(ObjectKindToken::Index, cx.theme())),
                )
                .child(div().truncate().text_color(cx.theme().muted_foreground).child(label)),
        )
        .child(Tag::secondary().outline().xsmall().child(badge));
    with_sidebar_menu(row, SidebarMenuTarget::Index, menu_item, cx.weak_entity())
}

pub(super) fn render_sidebar_fk_row(
    table_key: &str,
    fk_index: usize,
    fk: &UiSchemaForeignKey,
    (is_cursor, density): (bool, SidebarDensity),
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let target_id = format!("{}.{}", fk.to_schema, fk.to_table);
    let cursor = SidebarCursor::ForeignKey {
        table_id: table_key.to_owned(),
        fk_index,
    };
    let menu_item = SidebarMenuItem {
        schema: fk.to_schema.clone(),
        name: fk.to_table.clone(),
        column: Some(fk.name.clone()),
        definition: None,
    };
    let summary = format!("{} → {}", fk.from_columns.join(", "), fk.to_table);
    let row = sub_row_shell(format!("sidebar-fk-{table_key}-{fk_index}"), is_cursor, density, cx)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(cursor.clone(), window, cx);
            this.locate_table_by_id(&target_id, window, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .min_w(px(0.))
                .flex_1()
                .child(
                    Icon::new(LucideIcon::Link2)
                        .size(OBJECT_ICON_SIZE)
                        .text_color(object_kind_color(ObjectKindToken::ForeignKey, cx.theme())),
                )
                .child(div().truncate().text_color(cx.theme().muted_foreground).child(summary)),
        )
        .child(Tag::success().outline().xsmall().child("FK"));
    with_sidebar_menu(row, SidebarMenuTarget::ForeignKey, menu_item, cx.weak_entity())
}

pub(super) fn render_sidebar_trigger_row(
    table_key: &str,
    trigger_index: usize,
    trigger: &UiTriggerSummary,
    (is_cursor, density): (bool, SidebarDensity),
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cursor = SidebarCursor::Trigger {
        table_id: table_key.to_owned(),
        trigger_index,
    };
    let definition = trigger.definition.clone();
    let menu_item = SidebarMenuItem {
        schema: trigger.schema.clone(),
        name: trigger.name.clone(),
        column: None,
        definition: Some(definition.clone()),
    };
    let trigger_color = if trigger.enabled {
        object_kind_color(ObjectKindToken::Trigger, cx.theme())
    } else {
        cx.theme().muted_foreground.opacity(0.6)
    };
    let row = sub_row_shell(
        format!("sidebar-trigger-{table_key}-{trigger_index}"),
        is_cursor,
        density,
        cx,
    )
    .on_click(cx.listener(move |this, _, window, cx| {
        this.place_sidebar_cursor(cursor.clone(), window, cx);
        if definition.trim().is_empty() {
            this.active_tab_mut().error = Some("The database returned no definition.".to_owned());
        } else {
            this.open_sql(&definition, window, cx);
        }
        cx.notify();
    }))
    .child(
        div()
            .flex()
            .items_center()
            .gap_1()
            .min_w(px(0.))
            .flex_1()
            .child(
                Icon::new(LucideIcon::Zap)
                    .size(OBJECT_ICON_SIZE)
                    .text_color(trigger_color),
            )
            .child(
                div()
                    .truncate()
                    .text_color(if trigger.enabled {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(trigger.name.clone()),
            ),
    )
    .when(!trigger.enabled, |row| {
        row.child(Tag::secondary().outline().xsmall().child("OFF"))
    });
    with_sidebar_menu(row, SidebarMenuTarget::Object, menu_item, cx.weak_entity())
}

pub(super) struct TableSectionRowState<'a> {
    pub(super) table_id: &'a str,
    pub(super) section: TableSectionKind,
    pub(super) count: usize,
    pub(super) is_open: bool,
    pub(super) is_cursor: bool,
    pub(super) density: SidebarDensity,
}

pub(super) fn render_sidebar_table_section_row(
    state: TableSectionRowState<'_>,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let colors = cx.theme().colors;
    let table_id = state.table_id.to_owned();
    let section = state.section;
    let cursor = SidebarCursor::TableSection {
        table_id: table_id.clone(),
        section,
    };
    let chevron = if state.is_open {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    let (icon, icon_color) = match section {
        TableSectionKind::Columns => (
            LucideIcon::Columns3,
            object_kind_color(ObjectKindToken::Column, cx.theme()),
        ),
        TableSectionKind::Indexes => (
            LucideIcon::ArrowDownWideNarrow,
            object_kind_color(ObjectKindToken::Index, cx.theme()),
        ),
        TableSectionKind::ForeignKeys => (
            LucideIcon::Link2,
            object_kind_color(ObjectKindToken::ForeignKey, cx.theme()),
        ),
        TableSectionKind::Triggers => (LucideIcon::Zap, object_kind_color(ObjectKindToken::Trigger, cx.theme())),
    };
    let dimmed = state.count == 0;
    div()
        .id(format!("sidebar-sec-{}", section.key_for(&table_id)))
        .flex()
        .items_center()
        .gap_1()
        .h(px(sub_row_height_for(state.density)))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_badge())
        .text_color(colors.muted_foreground)
        .cursor_pointer()
        .when(state.is_cursor, |row| row.bg(colors.primary.opacity(0.12)))
        .hover(|row| {
            row.bg(if state.is_cursor {
                colors.primary.opacity(0.12)
            } else {
                colors.secondary_hover
            })
        })
        .when(state.is_cursor, |row| row.child(selection_bar(cx)))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(cursor.clone(), window, cx);
            this.toggle_sidebar_table_section(&table_id, section, cx);
        }))
        .child(Icon::new(chevron).xsmall().text_color(colors.muted_foreground))
        .child(Icon::new(icon).size(OBJECT_ICON_SIZE).text_color(if dimmed {
            icon_color.opacity(0.7)
        } else {
            icon_color
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .flex_1()
                .min_w(px(0.))
                .child(div().truncate().child(section.label()))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(tokens::text_badge())
                        .text_color(colors.muted_foreground)
                        .child(state.count.to_string()),
                ),
        )
        .into_any_element()
}

fn sub_row_shell(
    id: String,
    is_cursor: bool,
    density: SidebarDensity,
    cx: &Context<QueryWorkbench>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .h(px(sub_row_height_for(density)))
        .w_full()
        .px_1p5()
        .gap_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_badge())
        .cursor_pointer()
        .when(is_cursor, |row| row.bg(cx.theme().primary.opacity(0.12)))
        .hover(|row| {
            row.bg(if is_cursor {
                cx.theme().primary.opacity(0.12)
            } else {
                cx.theme().secondary_hover
            })
        })
        .when(is_cursor, |row| row.child(selection_bar(cx)))
}
