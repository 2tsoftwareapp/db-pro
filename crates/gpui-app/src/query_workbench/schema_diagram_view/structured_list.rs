//! Structured, filterable alternative to the visual ER canvas: tabbed "Relationships"
//! and "Entities" tables that read the same scoped layout the canvas draws (the
//! focused table plus its neighbors), so they always agree with what is on screen.

use crate::app::tokens;
use db_pro_protocol::{UiSchemaSummary, UiTableSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    tab::{Tab, TabBar},
    ActiveTheme as _, Icon, Selectable as _, Sizable as _,
};
use gpui_kit::{
    div, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::super::QueryWorkbench;
use super::layout::{DiagramLayout, RelationEdge};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StructuredListTab {
    Relationships,
    Entities,
}

/// Edge indices in `layout.edges` whose constraint name, endpoint tables or endpoint
/// columns match `query` (case-insensitive substring match; empty matches everything).
pub(super) fn matching_edge_indices(summary: &UiSchemaSummary, layout: &DiagramLayout, query: &str) -> Vec<usize> {
    if query.is_empty() {
        return (0..layout.edges.len()).collect();
    }
    layout
        .edges
        .iter()
        .enumerate()
        .filter_map(|(index, edge)| edge_matches(summary, edge, query).then_some(index))
        .collect()
}

fn edge_matches(summary: &UiSchemaSummary, edge: &RelationEdge, query: &str) -> bool {
    let source = &summary.table_details[edge.source_index];
    contains_ci(&edge.name, query)
        || contains_ci(&source.schema, query)
        || contains_ci(&source.name, query)
        || contains_ci(&edge.target_schema, query)
        || contains_ci(&edge.target_table, query)
        || edge.source_columns.iter().any(|column| contains_ci(column, query))
        || edge.target_columns.iter().any(|column| contains_ci(column, query))
}

/// Node (table) indices in `layout.nodes` whose schema/name or column/FK names match
/// `query` (empty matches everything).
pub(super) fn matching_node_indices(summary: &UiSchemaSummary, layout: &DiagramLayout, query: &str) -> Vec<usize> {
    if query.is_empty() {
        return (0..layout.nodes.len()).collect();
    }
    layout
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| node_matches(&summary.table_details[node.table_index], query).then_some(index))
        .collect()
}

fn node_matches(table: &UiTableSummary, query: &str) -> bool {
    contains_ci(&table.schema, query)
        || contains_ci(&table.name, query)
        || table.columns.iter().any(|column| contains_ci(&column.name, query))
        || table
            .foreign_keys
            .iter()
            .any(|key| contains_ci(&key.name, query) || contains_ci(&key.to_table, query))
}

/// `schema.table.col` for a single column, `schema.table (col1, col2)` for a
/// composite key — the bare dot-joined form reads ambiguously once there is
/// more than one column (`schema.table.col1, col2` looks like the comma
/// starts a second, unrelated value rather than naming one composite key).
pub(super) fn qualified_columns(schema: &str, table: &str, columns: &[String]) -> String {
    match columns {
        [] => format!("{schema}.{table}"),
        [single] => format!("{schema}.{table}.{single}"),
        _ => format!("{schema}.{table} ({})", columns.join(", ")),
    }
}

/// Case-insensitive substring match. Does not assume `query` is already
/// lowercased — `render_structured_list` happens to lowercase it first, but
/// `matching_edge_indices`/`matching_node_indices` are also called directly
/// from tests with arbitrary-case input.
fn contains_ci(value: &str, query: &str) -> bool {
    value.to_ascii_lowercase().contains(&query.to_ascii_lowercase())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cardinality {
    OneToOne,
    ManyToOne,
}

impl Cardinality {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::OneToOne => "1 : 1",
            Self::ManyToOne => "N : 1",
        }
    }
}

/// `1 : 1` when the source FK columns are exactly the source table's primary key,
/// otherwise `N : 1` (many child rows can reference the same parent row).
pub(super) fn edge_cardinality(summary: &UiSchemaSummary, edge: &RelationEdge) -> Cardinality {
    let source = &summary.table_details[edge.source_index];
    let primary_key: Vec<&str> = source
        .columns
        .iter()
        .filter(|column| column.is_primary_key)
        .map(|column| column.name.as_str())
        .collect();
    let is_one_to_one = !primary_key.is_empty()
        && primary_key.len() == edge.source_columns.len()
        && primary_key
            .iter()
            .all(|column| edge.source_columns.iter().any(|source_column| source_column == column));
    if is_one_to_one {
        Cardinality::OneToOne
    } else {
        Cardinality::ManyToOne
    }
}

impl QueryWorkbench {
    pub(super) fn render_structured_list(
        &self,
        summary: &UiSchemaSummary,
        layout: &DiagramLayout,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let query = self.schema_diagram_filter.read(cx).value().trim().to_ascii_lowercase();
        let edge_indices = matching_edge_indices(summary, layout, &query);
        let node_indices = matching_node_indices(summary, layout, &query);
        let selected_tab = match self.schema_diagram_list_tab {
            StructuredListTab::Relationships => 0,
            StructuredListTab::Entities => 1,
        };
        let tabs = [
            Tab::new()
                .label(format!("Relationships ({})", edge_indices.len()))
                .prefix(Icon::new(LucideIcon::Link).xsmall()),
            Tab::new()
                .label(format!("Entities ({})", node_indices.len()))
                .prefix(Icon::new(LucideIcon::Table).xsmall()),
        ];
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                TabBar::new("er-structured-list-tabs")
                    .underline()
                    .small()
                    .selected_index(selected_tab)
                    .children(tabs)
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        this.schema_diagram_list_tab = if *index == 0 {
                            StructuredListTab::Relationships
                        } else {
                            StructuredListTab::Entities
                        };
                        cx.notify();
                    })),
            )
            .child(
                Button::new("diagram-toggle-structured-list")
                    .ghost()
                    .small()
                    .selected(self.schema_diagram_show_list)
                    .icon(LucideIcon::Rows3)
                    .tooltip("Toggle the structured entities and relationships list")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_diagram_show_list = !this.schema_diagram_show_list;
                        cx.notify();
                    })),
            );
        if !self.schema_diagram_show_list {
            return div()
                .rounded(tokens::radius_md())
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .child(header)
                .into_any_element();
        }
        let body = match self.schema_diagram_list_tab {
            StructuredListTab::Relationships => self.render_relationships_table(summary, layout, &edge_indices, cx),
            StructuredListTab::Entities => render_entities_table(summary, layout, &node_indices, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn render_relationships_table(
        &self,
        summary: &UiSchemaSummary,
        layout: &DiagramLayout,
        indices: &[usize],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let omitted_notice = (layout.omitted_edges > 0).then(|| {
            div()
                .px_2()
                .py_1()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "{} relationship(s) omitted from the canvas layout — this list only shows the capped set.",
                    layout.omitted_edges
                ))
                .into_any_element()
        });
        if indices.is_empty() {
            return div()
                .flex()
                .flex_col()
                .children(omitted_notice)
                .child(empty_list_row("No relationships match this filter.", cx))
                .into_any_element();
        }
        let header = table_row(["Constraint", "Source (FK)", "Target (PK)", "Cardinality"], false, cx);
        let rows = indices.iter().map(|&edge_index| {
            let edge = &layout.edges[edge_index];
            let source = &summary.table_details[edge.source_index];
            let cardinality = edge_cardinality(summary, edge);
            let is_selected = self.schema_diagram_selected_edge == Some(edge_index);
            table_row(
                [
                    edge.name.clone(),
                    qualified_columns(&source.schema, &source.name, &edge.source_columns),
                    qualified_columns(&edge.target_schema, &edge.target_table, &edge.target_columns),
                    cardinality.label().to_owned(),
                ],
                is_selected,
                cx,
            )
            .id(("er-relationship-row", edge_index))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.schema_diagram_selected_edge = Some(edge_index);
                cx.notify();
            }))
            .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .children(omitted_notice)
            .child(header)
            .children(rows)
            .into_any_element()
    }
}

fn render_entities_table(
    summary: &UiSchemaSummary,
    layout: &DiagramLayout,
    indices: &[usize],
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    if indices.is_empty() {
        return empty_list_row("No entities match this filter.", cx);
    }
    let header = table_row(["Entity", "Primary key", "Foreign keys"], false, cx);
    let rows = indices.iter().map(|&node_index| {
        let table = &summary.table_details[layout.nodes[node_index].table_index];
        let primary_key = table
            .columns
            .iter()
            .filter(|column| column.is_primary_key)
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let primary_key = if primary_key.is_empty() {
            "(none)".to_owned()
        } else {
            primary_key
        };
        let foreign_keys = if table.foreign_keys.is_empty() {
            "(none)".to_owned()
        } else {
            table
                .foreign_keys
                .iter()
                .map(|key| format!("{} → {}.{}", key.from_columns.join(", "), key.to_schema, key.to_table))
                .collect::<Vec<_>>()
                .join("; ")
        };
        table_row(
            [format!("{}.{}", table.schema, table.name), primary_key, foreign_keys],
            false,
            cx,
        )
        .into_any_element()
    });
    div().flex().flex_col().child(header).children(rows).into_any_element()
}

fn table_row<const N: usize>(
    cells: [impl Into<String>; N],
    selected: bool,
    cx: &Context<QueryWorkbench>,
) -> gpui_kit::Div {
    let mut row = div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_size(tokens::text_caption())
        .font_family(cx.theme().mono_font_family.clone());
    if selected {
        row = row.bg(cx.theme().primary.alpha(0.14));
    }
    for cell in cells {
        row = row.child(div().flex_1().min_w_0().truncate().child(cell.into()));
    }
    row
}

fn empty_list_row(message: &'static str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .px_2()
        .py_2()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(message)
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/structured_list_tests.rs"]
mod tests;
