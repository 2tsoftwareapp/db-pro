use super::*;
pub use crate::diagram::*;
use crate::runtime::UiSchemaColumn;

pub(crate) struct DiagramViewContext<'a> {
    pub(super) theme: DbProTheme,
    pub(super) diagram: &'a mut DiagramState,
    pub(super) explorer: &'a SchemaExplorerState,
    pub(super) active_driver: &'a str,
    pub(super) connected: bool,
    /// Active connection id — scopes persisted layout snapshots (`None` for the
    /// disconnected/capture fixture paths, which simply never persist).
    pub(super) connection_id: Option<String>,
}

pub(crate) enum DiagramAction {
    OpenTable(String),
    /// Full design script. The caller sends it through `ExecuteDdl` and
    /// discards the draft only after that request succeeds.
    ApplyDesign(String),
}

/// Per-frame measurements for the diagram page — table counts, search state,
/// and the render cap that keep the toolbar, subset resolution, and layout
/// dispatch consistent within one draw.
struct ErDiagramFrame<'a> {
    all_table_count: usize,
    large_schema: bool,
    listed: usize,
    render_limit: usize,
    search_query: &'a str,
    search_mode: bool,
}

/// Outcome of [`resolve_active_subset`]: which node ids the canvas renders.
enum ErSubsetResolution {
    /// Render only this search/focus neighborhood.
    Subset(Vec<usize>),
    /// Render the whole graph.
    All,
    /// An empty state was painted; the caller returns early.
    Handled,
}

pub(super) fn draw_diagram(ctx: &mut DiagramViewContext<'_>, ui: &mut egui::Ui) -> Option<DiagramAction> {
    let search_query = ctx.diagram.search.trim().to_ascii_lowercase();

    accept_layout_result(ctx);

    if design_canvas_len(&ctx.explorer.schema.table_details, &ctx.diagram.design) == 0 {
        super::diagram_canvas_view::draw_diagram_empty_state(ctx, ui, 0, false, false);
        return None;
    }

    let frame = measure_diagram_frame(ctx, &search_query);

    // Layout runs in the background, including while the focus prompt is up,
    // so a search or Show all does not start from an empty graph.
    ensure_diagram_graph(ctx, diagram_grid_spec(&frame, ctx.diagram.zoom));
    // egui is request-repaint driven: a Computing layout resolves off-screen,
    // so without this the badge (and the fitted viewport) wait for the next
    // mouse move instead of the worker result.
    if matches!(ctx.diagram.layout_state, ErLayoutState::Computing { .. }) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    }

    let active_node_indices = match resolve_active_subset(ctx, ui, &frame) {
        ErSubsetResolution::Handled => return None,
        ErSubsetResolution::Subset(indices) => Some(indices),
        ErSubsetResolution::All => None,
    };

    draw_diagram_toolbar(ctx, ui, &frame);
    let design_action = super::diagram_design_panel_view::draw_er_design_panel(ctx, ui);
    ui.add_space(10.0);

    let canvas_action = super::diagram_canvas_view::draw_diagram_canvas(ctx, ui, active_node_indices.as_deref());
    design_action.or(canvas_action)
}

/// One frame's counts and search state, shared by the toolbar, subset
/// resolution, and layout dispatch.
fn measure_diagram_frame<'a>(ctx: &mut DiagramViewContext<'_>, search_query: &'a str) -> ErDiagramFrame<'a> {
    let all_table_count = design_canvas_len(&ctx.explorer.schema.table_details, &ctx.diagram.design);
    let large_schema = all_table_count > ER_LARGE_SCHEMA_THRESHOLD;
    let search_mode = diagram_search_mode(large_schema, ctx.diagram.show_all);
    let render_limit = if !large_schema || ctx.diagram.show_all {
        all_table_count
    } else {
        ER_MAX_TABLES
    };
    // Counts only. Cloning every table summary each frame froze show-all on a large schema.
    let listed = diagram_listed_count(
        &mut ctx.diagram.match_count_cache,
        ctx.diagram.schema_version,
        &ctx.explorer.schema.table_details,
        search_mode.then_some(search_query),
        render_limit,
    );
    ErDiagramFrame {
        all_table_count,
        large_schema,
        listed,
        render_limit,
        search_query,
        search_mode,
    }
}

/// Grid columns adapt to the listed subset; card height follows the zoom LOD.
/// Detailed (zoom ≥ 1.15) paints up to 12 column rows — the old height was
/// capped at 8, so those rows drew outside the card.
fn diagram_grid_spec(frame: &ErDiagramFrame<'_>, zoom: f32) -> ErGridSpec {
    let grid_columns = if frame.listed <= 3 {
        frame.listed.max(1)
    } else {
        ((frame.all_table_count as f32).sqrt().ceil() as usize).clamp(3, 10)
    };
    ErGridSpec {
        grid_columns,
        node_height: diagram_node_height(zoom),
    }
}

/// Applies the newest finished worker result — stale request ids and schema
/// versions are dropped so an older layout can never overwrite a newer graph.
fn accept_layout_result(ctx: &mut DiagramViewContext<'_>) {
    let Some(res) = ctx.diagram.layout_worker.poll_result() else {
        return;
    };
    if res.graph_version != ctx.diagram.schema_version || res.request_id != ctx.diagram.latest_layout_request {
        // A dropped response can otherwise leave `layout_state` stuck on
        // Computing forever (the "Arranging…" badge never clears). Only
        // recover when the result we just consumed was the newest outstanding
        // request — an older reply means a newer request is still in flight.
        if res.request_id >= ctx.diagram.latest_layout_request {
            ctx.diagram.layout_state = ErLayoutState::Ready;
        }
        return;
    }
    commit_graph(ctx, res.graph, Some(res.spatial_index));
}

/// Installs a freshly built graph: applies persisted node positions, rebuilds
/// the spatial index when overrides moved nodes (or none was supplied), and
/// resets per-graph interaction state.
fn commit_graph(ctx: &mut DiagramViewContext<'_>, mut graph: ErGraph, spatial: Option<ErSpatialIndex>) {
    let overrides_moved = ctx
        .connection_id
        .as_deref()
        .and_then(|id| ctx.diagram.saved_layouts.get(id))
        .is_some_and(|snapshot| graph.apply_position_overrides(&snapshot.positions));
    ctx.diagram.spatial_index = match (spatial, overrides_moved) {
        (Some(index), false) => index,
        _ => ErSpatialIndex::build(&graph.nodes, &graph.edges, DEFAULT_SPATIAL_CELL_SIZE),
    };
    ctx.diagram.graph = graph;
    ctx.diagram.layout_state = ErLayoutState::Ready;
    ctx.diagram.auto_fit_done = false;
    ctx.diagram.drag_node = None;
    ctx.diagram.selected_node = None;
}

/// Paints the focus empty state (toolbar + hint). `no_matches` derives from the
/// graph: an empty graph means the map is still building, not that the search
/// failed to match.
fn focus_empty_state(
    ctx: &mut DiagramViewContext<'_>,
    ui: &mut egui::Ui,
    frame: &ErDiagramFrame<'_>,
) -> ErSubsetResolution {
    draw_diagram_toolbar(ctx, ui, frame);
    ui.add_space(10.0);
    let no_matches = !ctx.diagram.graph.nodes.is_empty();
    super::diagram_canvas_view::draw_diagram_empty_state(ctx, ui, frame.all_table_count, true, no_matches);
    ErSubsetResolution::Handled
}

/// Search/focus resolution for one frame — see [`ErSubsetResolution`].
fn resolve_active_subset(
    ctx: &mut DiagramViewContext<'_>,
    ui: &mut egui::Ui,
    frame: &ErDiagramFrame<'_>,
) -> ErSubsetResolution {
    if !frame.search_mode {
        return ErSubsetResolution::All;
    }
    // #544: the seed scan and the BFS neighborhood re-run only when the graph,
    // query, or hop depth changes — a pan/zoom repaint reuses the cached subset.
    let matched =
        ctx.diagram
            .subset_cache
            .resolve(&ctx.diagram.graph, frame.search_query, ctx.diagram.neighborhood_depth);
    // An empty seed set is exactly the no-match condition the uncached pass used
    // in both branches: nothing matched the query, or (empty query) the graph is
    // still building so `take(3)` had no nodes to seed from.
    if matched.seeds.is_empty() {
        return focus_empty_state(ctx, ui, frame);
    }
    ErSubsetResolution::Subset(matched.subset.to_vec())
}

fn design_canvas_len(live: &[UiTableSummary], design: &crate::diagram::design_mode::DesignModeState) -> usize {
    if !design.enabled {
        return live.len();
    }
    let extra = design
        .draft
        .tables
        .iter()
        .filter(|draft| {
            live.iter()
                .all(|table| table.schema != draft.schema || table.name != draft.name)
        })
        .count();
    live.len() + extra
}

fn design_canvas_tables(
    live: &[UiTableSummary],
    design: &crate::diagram::design_mode::DesignModeState,
) -> Vec<UiTableSummary> {
    if !design.enabled {
        return live.to_vec();
    }
    let mut tables = live.to_vec();
    for draft in &design.draft.tables {
        if tables
            .iter()
            .any(|table| table.schema == draft.schema && table.name == draft.name)
        {
            continue;
        }
        let foreign_keys = design
            .draft
            .foreign_keys
            .iter()
            .filter(|fk| fk.from_schema == draft.schema && fk.from_table == draft.name)
            .map(|fk| UiSchemaForeignKey {
                name: fk.name.clone(),
                from_columns: fk.from_columns.clone(),
                to_schema: fk.to_schema.clone(),
                to_table: fk.to_table.clone(),
                to_columns: fk.to_columns.clone(),
            })
            .collect();
        tables.push(UiTableSummary {
            schema: draft.schema.clone(),
            name: draft.name.clone(),
            row_count: None,
            columns: draft
                .columns
                .iter()
                .map(|column| UiSchemaColumn {
                    name: column.name.clone(),
                    data_type: column.data_type.clone(),
                    nullable: column.nullable,
                    is_primary_key: column.is_pk,
                })
                .collect(),
            foreign_keys,
        });
    }
    tables
}

fn ensure_diagram_graph(ctx: &mut DiagramViewContext<'_>, grid: ErGridSpec) {
    let current_count = design_canvas_len(&ctx.explorer.schema.table_details, &ctx.diagram.design);
    let built_height = ctx
        .diagram
        .graph
        .nodes
        .first()
        .map(|node| node.world_rect.height())
        .unwrap_or(grid.node_height);
    let graph_dirty = ctx.diagram.graph.nodes.len() != current_count
        || ctx.diagram.graph.schema_version != ctx.diagram.schema_version
        || (built_height - grid.node_height).abs() > 0.5;

    if !graph_dirty || current_count == 0 {
        return;
    }
    // A large first layout used to run on the UI thread. Keep the small-schema
    // instant paint, and send everything else to the worker. Do not enqueue
    // another copy of the table list while that worker is still running.
    if matches!(ctx.diagram.layout_state, ErLayoutState::Computing { .. }) {
        return;
    }
    let large_schema = current_count > ER_LARGE_SCHEMA_THRESHOLD;
    let canvas = design_canvas_tables(&ctx.explorer.schema.table_details, &ctx.diagram.design);
    if !large_schema && ctx.diagram.graph.nodes.is_empty() {
        // First load: build immediately so canvas starts populated without blank frame
        let graph = ErGraph::build(&canvas, ctx.diagram.schema_version, grid);
        commit_graph(ctx, graph, None);
    } else {
        dispatch_layout_request(ctx, canvas, grid);
    }
}

/// Sends the table list to the background worker and moves the layout state to
/// Computing — or Failed when the worker is in degraded mode (spawn failure),
/// where requests are silently dropped and the UI keeps the last valid graph.
fn dispatch_layout_request(ctx: &mut DiagramViewContext<'_>, tables: Vec<UiTableSummary>, grid: ErGridSpec) {
    // saturating_add: at u64::MAX the version stays MAX; subsequent invalidations
    // all produce the same version but the graph node count check (graph_dirty)
    // prevents re-dispatch unless the actual table list changes.
    ctx.diagram.schema_version = ctx.diagram.schema_version.saturating_add(1);
    let request_id = ctx
        .diagram
        .layout_worker
        .request_layout(ctx.diagram.schema_version, tables, grid);
    ctx.diagram.latest_layout_request = request_id;

    ctx.diagram.layout_state = if ctx.diagram.layout_worker.dispatch_succeeded() {
        ErLayoutState::Computing {
            request_id,
            graph_version: ctx.diagram.schema_version,
        }
    } else {
        ErLayoutState::Failed("ER layout worker unavailable".to_owned())
    };
}

#[cfg(test)]
pub(super) fn diagram_candidates(
    all_tables: &[UiTableSummary],
    search_query: &str,
    search_mode: bool,
    render_limit: usize,
) -> (usize, Vec<UiTableSummary>) {
    let candidate_count = if search_mode && !search_query.is_empty() {
        all_tables
            .iter()
            .filter(|table| matches_diagram_search(table, search_query))
            .count()
    } else {
        all_tables.len()
    };
    let tables = if search_mode {
        all_tables
            .iter()
            .filter(|table| !search_query.is_empty() && matches_diagram_search(table, search_query))
            .take(render_limit + 1)
            .cloned()
            .collect()
    } else {
        all_tables
            .iter()
            .take(render_limit.saturating_add(1))
            .cloned()
            .collect()
    };
    (candidate_count, tables)
}

pub(super) fn diagram_search_mode(large_schema: bool, show_all: bool) -> bool {
    large_schema && !show_all
}

pub(super) fn diagram_show_all_after_search_edit(show_all: bool, search_query: &str, changed: bool) -> bool {
    if changed && !search_query.trim().is_empty() {
        false
    } else {
        show_all
    }
}

/// Listed-table count for the badge and grid spec (#544). The match pass over
/// the live catalog is cached by `(generation, table count, query)` — repaints
/// with an unchanged catalog and query do no name scanning at all. The result
/// keeps the old cap semantics: `min(matched, render_limit + 1)`, and search
/// mode with an empty query lists nothing until a query is typed.
fn diagram_listed_count(
    cache: &mut ErMatchCountCache,
    generation: u64,
    all_tables: &[UiTableSummary],
    search_query: Option<&str>,
    render_limit: usize,
) -> usize {
    match search_query {
        Some("") => 0,
        Some(query) => cache
            .matched_tables(all_tables, generation, query)
            .min(render_limit.saturating_add(1)),
        None => all_tables.len().min(render_limit.saturating_add(1)),
    }
}

fn draw_diagram_toolbar(ctx: &mut DiagramViewContext<'_>, ui: &mut egui::Ui, frame: &ErDiagramFrame<'_>) {
    let visible_tables = if ctx.diagram.show_all || !frame.large_schema || ctx.diagram.search.trim().is_empty() {
        frame.all_table_count
    } else {
        frame.listed.min(frame.render_limit)
    };
    let relationship_count: usize = ctx.diagram.graph.edges.len();

    let narrow = frame.large_schema && ui.available_width() < 900.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_XS);
        Badge::new(format_count_with_suffix(visible_tables, "table", "tables"), ctx.theme)
            .tint(ctx.theme.accent)
            .compact(true)
            .show(ui);
        Badge::new(
            format_count_with_suffix(relationship_count, "relationship", "relationships"),
            ctx.theme,
        )
        .variant(BadgeVariant::Secondary)
        .compact(true)
        .show(ui);
        if matches!(ctx.diagram.layout_state, ErLayoutState::Computing { .. }) {
            Badge::new("Arranging…", ctx.theme)
                .variant(BadgeVariant::Secondary)
                .compact(true)
                .show(ui);
        }

        if frame.large_schema && !narrow {
            draw_diagram_search_controls(ctx, ui, frame.all_table_count);
        }
        draw_diagram_toolbar_actions(ctx, ui);
    });
    if narrow {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_XS);
            draw_diagram_search_controls(ctx, ui, frame.all_table_count);
        });
    }
}

/// Search input + neighborhood-depth toggles shown on large schemas.
fn draw_diagram_search_controls(ctx: &mut DiagramViewContext<'_>, ui: &mut egui::Ui, all_table_count: usize) {
    ui.add_space(SPACE_SM);
    let search_changed = Input::new(&mut ctx.diagram.search, "Find table or column…", ctx.theme)
        .width(200.0)
        .show(ui)
        .changed();
    if search_changed {
        ctx.diagram.search_changed_at = Some(std::time::Instant::now());
        ctx.diagram.fitted_search.clear();
        ctx.diagram.auto_fit_done = false;
    }
    ctx.diagram.show_all =
        diagram_show_all_after_search_edit(ctx.diagram.show_all, &ctx.diagram.search, search_changed);
    if diagram_search_mode(true, ctx.diagram.show_all) {
        draw_hop_toggles(ctx, ui);
        if Button::new(ctx.theme)
            .text(t!("diagram.show_all", count = all_table_count))
            .variant(ButtonVariant::Secondary)
            .size(ButtonSize::Sm)
            .tooltip(t!("diagram.show_all", count = all_table_count))
            .show(ui)
            .clicked()
        {
            ctx.diagram.show_all = true;
        }
    } else if Button::new(ctx.theme)
        .text(t!("diagram.focus_search"))
        .variant(ButtonVariant::Secondary)
        .size(ButtonSize::Sm)
        .tooltip(t!("diagram.focus_search"))
        .show(ui)
        .clicked()
    {
        ctx.diagram.show_all = false;
    }
}

/// The two BFS depth options for the focused neighborhood map.
fn draw_hop_toggles(ctx: &mut DiagramViewContext<'_>, ui: &mut egui::Ui) {
    let one_hop = ErToggleButton {
        label: "1 hop",
        selected: ctx.diagram.neighborhood_depth == 1,
    };
    if hop_button(ui, one_hop, ctx.theme)
        .on_hover_text("Show matching tables and their direct relationships")
        .clicked()
    {
        ctx.diagram.neighborhood_depth = 1;
    }
    let two_hops = ErToggleButton {
        label: "2 hops",
        selected: ctx.diagram.neighborhood_depth == 2,
    };
    if hop_button(ui, two_hops, ctx.theme)
        .on_hover_text("Also include neighbors of neighbors")
        .clicked()
    {
        ctx.diagram.neighborhood_depth = 2;
    }
}

/// Right-aligned icon actions: Design mode toggle and manual-layout reset.
fn draw_diagram_toolbar_actions(ctx: &mut DiagramViewContext<'_>, ui: &mut egui::Ui) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let design_variant = if ctx.diagram.design.enabled {
            ButtonVariant::Secondary
        } else {
            ButtonVariant::Ghost
        };
        if Button::new(ctx.theme)
            .icon(Icon::PencilRuler)
            .variant(design_variant)
            .size(ButtonSize::IconSm)
            .tooltip(t!("diagram.design_mode"))
            .access_label(t!("diagram.design_mode"))
            .show(ui)
            .clicked()
        {
            ctx.diagram.design.enabled = !ctx.diagram.design.enabled;
            if ctx.diagram.design.enabled {
                let names: Vec<String> = ctx
                    .explorer
                    .schema
                    .table_details
                    .iter()
                    .map(|t| format!("{}.{}", t.schema, t.name))
                    .collect();
                ctx.diagram
                    .design
                    .set_schema_fingerprint(crate::diagram::design_mode::schema_fingerprint_from_names(&names));
            }
        }
        let has_manual_layout = ctx
            .connection_id
            .as_deref()
            .and_then(|id| ctx.diagram.saved_layouts.get(id))
            .is_some_and(|snapshot| !snapshot.positions.is_empty());
        if Button::new(ctx.theme)
            .icon(Icon::RotateCcw)
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::IconSm)
            .enabled(has_manual_layout)
            .tooltip(t!("diagram.reset_layout"))
            .access_label(t!("diagram.reset_layout"))
            .show(ui)
            .clicked()
        {
            reset_diagram_layout(ctx);
        }
    });
}

/// Label + selected state of a toolbar toggle — grouped so the button helpers
/// stay under the three-parameter budget.
#[derive(Clone, Copy)]
struct ErToggleButton<'a> {
    label: &'a str,
    selected: bool,
}

/// Hop depth toggle. Selected state uses `ButtonVariant::Secondary` — the same
/// pressed treatment as the design-mode toggle — so the active depth reads as
/// selected in both themes.
fn hop_button(ui: &mut egui::Ui, toggle: ErToggleButton<'_>, theme: DbProTheme) -> egui::Response {
    let variant = if toggle.selected {
        ButtonVariant::Secondary
    } else {
        ButtonVariant::Ghost
    };
    Button::new(theme)
        .text(toggle.label)
        .variant(variant)
        .size(ButtonSize::Sm)
        .show(ui)
}

/// Drops every manual position for this connection and rebuilds the grid, then
/// lets the canvas refit on the next frame.
fn reset_diagram_layout(ctx: &mut DiagramViewContext<'_>) {
    if let Some(conn) = ctx.connection_id.as_deref() {
        if let Some(snapshot) = ctx.diagram.saved_layouts.get_mut(conn) {
            snapshot.positions.clear();
        }
    }
    ctx.diagram.graph = ErGraph::default();
    ctx.diagram.spatial_index = ErSpatialIndex::default();
    ctx.diagram.drag_node = None;
    ctx.diagram.selected_node = None;
    ctx.diagram.auto_fit_done = false;
    // A reset is a fresh start: let the next fit choose its own zoom instead of
    // holding the previous one through the LOD guard.
    ctx.diagram.auto_fit_viewport = None;
}

/// World-space grid: lines live in world coordinates so they pan and zoom with
/// the diagram. The world step doubles while the projected spacing drops below
/// a readable minimum instead of collapsing into a solid fill at low zoom.
pub(super) fn paint_diagram_grid(
    painter: &egui::Painter,
    viewport: &ErViewport,
    screen_rect: egui::Rect,
    theme: DbProTheme,
) {
    let visible = painter.clip_rect().intersect(screen_rect);
    if visible.is_negative() {
        return;
    }
    let mut step_world = 48.0_f32;
    while step_world * viewport.zoom < 14.0 {
        step_world *= 4.0;
    }
    let world_view = viewport.visible_world_rect(visible, 0.0);
    let grid_color = theme.border_subtle.linear_multiply(0.55);
    let start_x = (world_view.left() / step_world).floor() * step_world;
    let mut grid_x = start_x;
    while grid_x <= world_view.right() {
        let sx = viewport.world_to_screen_pos(egui::pos2(grid_x, 0.0)).x;
        painter.line_segment(
            [egui::pos2(sx, visible.top()), egui::pos2(sx, visible.bottom())],
            egui::Stroke::new(1.0, grid_color),
        );
        grid_x += step_world;
    }
    let start_y = (world_view.top() / step_world).floor() * step_world;
    let mut grid_y = start_y;
    while grid_y <= world_view.bottom() {
        let sy = viewport.world_to_screen_pos(egui::pos2(0.0, grid_y)).y;
        painter.line_segment(
            [egui::pos2(visible.left(), sy), egui::pos2(visible.right(), sy)],
            egui::Stroke::new(1.0, grid_color),
        );
        grid_y += step_world;
    }
}

pub(super) fn diagram_foreign_key_label(foreign_key: &UiSchemaForeignKey) -> String {
    if foreign_key.from_columns.len() > 1 || foreign_key.to_columns.len() > 1 {
        format!(
            "[{}] → [{}]",
            foreign_key.from_columns.join(", "),
            foreign_key.to_columns.join(", ")
        )
    } else {
        format!(
            "{} → {}",
            foreign_key.from_columns.first().map(String::as_str).unwrap_or("key"),
            foreign_key.to_columns.first().map(String::as_str).unwrap_or("key"),
        )
    }
}

/// Inputs for [`edge_route`] — grouped into one value so the helper stays a
/// pure function of a single spec (#512).
#[derive(Debug, Clone, Copy)]
struct EdgeRouteSpec {
    from: egui::Pos2,
    to: egui::Pos2,
    /// Screen rects of the two endpoint cards. The route never runs through
    /// either of them.
    from_rect: egui::Rect,
    to_rect: egui::Rect,
    /// Whether each end leaves its card on the right edge.
    from_right: bool,
    to_right: bool,
    self_edge: bool,
    edge_id: usize,
    zoom: f32,
}

/// One FK edge's polyline in screen space. Six points cover the row-gap
/// detour; shorter routes leave the tail unused.
#[derive(Debug, Clone, Copy)]
struct EdgeRoute {
    points: [egui::Pos2; 6],
    len: usize,
}

impl EdgeRoute {
    fn new(points: &[egui::Pos2]) -> Self {
        let mut route = Self {
            points: [egui::Pos2::ZERO; 6],
            len: points.len().min(6),
        };
        route.points[..route.len].copy_from_slice(&points[..route.len]);
        route
    }

    /// Segments of the route, skipping the collinear step an adjacent-column
    /// pair collapses into (its exit and entry channels are the same gap).
    fn segments(&self) -> impl Iterator<Item = (egui::Pos2, egui::Pos2)> + '_ {
        self.points[..self.len]
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .filter(|(start, end)| start != end)
    }

    /// x of the vertical run nearest the target — the lane an FK label sits
    /// beside.
    fn label_x(&self) -> f32 {
        self.points[self.len.saturating_sub(2)].x
    }

    /// Vertical midpoint of that same run.
    fn label_y(&self) -> f32 {
        (self.points[self.len.saturating_sub(3)].y + self.points[self.len.saturating_sub(2)].y) / 2.0
    }
}

/// Which side each end of an FK edge leaves its card on. The two cards' centers
/// decide it — except when they share a grid column, where the centers are equal
/// and the comparison reads "left" for both ends. Those pairs attach both ends
/// on the right so the route can leave past the pair instead of through it. A
/// self-FK passes its own rect twice and lands in the same case.
fn edge_anchor_sides(from_rect: egui::Rect, to_rect: egui::Rect) -> (bool, bool) {
    let source_on_right = from_rect.center().x < to_rect.center().x;
    let same_column = from_rect.left() < to_rect.right() && to_rect.left() < from_rect.right();
    (same_column || source_on_right, same_column || !source_on_right)
}

/// Self-referencing edges (`source == target`) loop out to the right of the
/// node: the offset is always positive so the loop never crosses the card body,
/// and it fans out per `edge_id` so several self-FKs on one table do not draw
/// on top of each other.
fn self_edge_loop_offset(edge_id: usize, zoom: f32) -> f32 {
    (12.0 + (edge_id % 5) as f32 * 8.0) * zoom
}

/// Orthogonal route for one FK edge, in screen space.
///
/// The vertical runs sit in the column gaps beside the cards they leave, so a
/// segment can never cut through a card body. Cards in one grid column share
/// their anchor midpoint — that midpoint is inside both rects, which is why
/// stacked parents and children used to draw their edge through the pair — so
/// they route past the right edge of the pair instead. Pairs more than one
/// column apart detour through the row gap on the target's side instead of
/// running a horizontal segment along an anchor row, where it would cross
/// whatever cards sit between the two endpoints.
fn edge_route(spec: EdgeRouteSpec) -> EdgeRoute {
    if spec.self_edge {
        let bend = spec.from.x.max(spec.to.x) + self_edge_loop_offset(spec.edge_id, spec.zoom);
        return EdgeRoute::new(&[
            spec.from,
            egui::pos2(bend, spec.from.y),
            egui::pos2(bend, spec.to.y),
            spec.to,
        ]);
    }
    // Deterministic lane that fans parallel edges apart. It stays inside the
    // column gap: |lane| <= 27 * zoom against a 42 * zoom half-gap.
    let lane = ((spec.edge_id % 7) as f32 - 3.0) * 9.0 * spec.zoom;
    let half_gap = ER_GAP_X * spec.zoom / 2.0;
    let exit_x = spec.from.x + if spec.from_right { half_gap } else { -half_gap } + lane;
    let entry_x = spec.to.x + if spec.to_right { half_gap } else { -half_gap } + lane;
    let gap_y = edge_route_gap_y(spec.from_rect, spec.to_rect, spec.zoom);
    EdgeRoute::new(&[
        spec.from,
        egui::pos2(exit_x, spec.from.y),
        egui::pos2(exit_x, gap_y),
        egui::pos2(entry_x, gap_y),
        egui::pos2(entry_x, spec.to.y),
        spec.to,
    ])
}

/// y of the horizontal run that carries an edge between columns: the row gap on
/// the side of the target that faces the source, so the run never lands inside a
/// row of cards sitting between the two endpoints.
fn edge_route_gap_y(from_rect: egui::Rect, to_rect: egui::Rect, zoom: f32) -> f32 {
    let half_gap = ER_GAP_Y * zoom / 2.0;
    if from_rect.top() >= to_rect.bottom() {
        to_rect.bottom() + half_gap
    } else if from_rect.bottom() <= to_rect.top() {
        to_rect.top() - half_gap
    } else {
        // Same row band: there is no gap between them, so step out below it.
        from_rect.union(to_rect).bottom() + half_gap
    }
}

/// Whether an orthogonal segment crosses the interior of `rect` — the
/// acceptance check for edge routing. Routes are always axis-aligned, so two
/// band tests replace a general segment/rect clip; segments that run along a
/// card edge or stop at an anchor do not count as crossing it.
#[cfg(test)]
fn segment_crosses_rect(start: egui::Pos2, end: egui::Pos2, rect: egui::Rect) -> bool {
    const GRAZE: f32 = 0.5;
    if (start.y - end.y).abs() < f32::EPSILON {
        rect.top() + GRAZE < start.y
            && start.y < rect.bottom() - GRAZE
            && start.x.max(end.x) > rect.left() + GRAZE
            && start.x.min(end.x) < rect.right() - GRAZE
    } else {
        rect.left() + GRAZE < start.x
            && start.x < rect.right() - GRAZE
            && start.y.max(end.y) > rect.top() + GRAZE
            && start.y.min(end.y) < rect.bottom() - GRAZE
    }
}

/// Orthogonal channel-routed edges. Parallel edges between the same column pair
/// used to share one bend and stack their labels — each edge now gets a small
/// deterministic lane offset so they fan out. When `highlight` names a node
/// (drag/hover/selection), only its incident edges keep full opacity.
pub(super) fn paint_scene_edges(
    painter: &egui::Painter,
    graph: &ErGraph,
    scene: &ErRenderScene,
    viewport: &ErViewport,
    theme: DbProTheme,
    highlight: Option<usize>,
) {
    let zoom = viewport.zoom;
    for &edge_id in &scene.visible_edges {
        let Some(edge) = graph.edges.get(edge_id) else {
            continue;
        };
        let Some(source_node) = graph.nodes.get(edge.source) else {
            continue;
        };
        let Some(target_node) = graph.nodes.get(edge.target) else {
            continue;
        };

        // Self-FKs (#512) and cards that share a grid column attach both ends on
        // the right, so the route leaves past the card instead of through it.
        let self_edge = edge.source == edge.target;
        let (from_right, to_right) = edge_anchor_sides(source_node.world_rect, target_node.world_rect);
        let from_world = source_node.column_anchor(
            edge.foreign_key.from_columns.first().map(String::as_str),
            ErAnchorSpec {
                right_side: from_right,
                max_columns: scene.lod.max_columns(),
            },
        );
        let to_world = target_node.column_anchor(
            edge.foreign_key.to_columns.first().map(String::as_str),
            ErAnchorSpec {
                right_side: to_right,
                max_columns: scene.lod.max_columns(),
            },
        );

        let from = viewport.world_to_screen_pos(from_world);
        let to = viewport.world_to_screen_pos(to_world);
        let route = edge_route(EdgeRouteSpec {
            from,
            to,
            from_rect: viewport.world_to_screen_rect(source_node.world_rect),
            to_rect: viewport.world_to_screen_rect(target_node.world_rect),
            from_right,
            to_right,
            self_edge,
            edge_id: edge.id,
            zoom,
        });
        let emphasized = highlight.is_none_or(|id| edge.source == id || edge.target == id);
        // Edges stay readable at rest; dimming kicks in only while a node is
        // actively highlighted so unrelated routes fall back.
        let (edge_color, width) = if highlight.is_some() && !emphasized {
            (theme.accent.linear_multiply(0.18), 1.0)
        } else if emphasized {
            (theme.accent, (1.6 * zoom).clamp(1.2, 2.4))
        } else {
            (theme.accent.linear_multiply(0.7), (1.1 * zoom).clamp(0.8, 1.5))
        };
        let stroke = egui::Stroke::new(width, edge_color);
        for (start, end) in route.segments() {
            painter.line_segment([start, end], stroke);
        }

        // Crow's-foot notation: the FK (source, "many") side fans out into
        // three prongs; the referenced PK (target, "one") side gets a bar.
        // Both endpoints leave their nodes horizontally so `dir` is ±x.
        // A self-edge leaves from the right edge, so its crow's foot points
        // outward (+x) instead of into the card (#512).
        let dir = if from_right { 1.0 } else { -1.0 };
        let foot_len = (9.0 * zoom).clamp(4.5, 11.0);
        let foot_spread = foot_len * 0.8;
        let apex = egui::pos2(from.x + dir * foot_len, from.y);
        for dy in [-foot_spread, 0.0, foot_spread] {
            painter.line_segment([apex, egui::pos2(from.x, from.y + dy)], stroke);
        }
        let bar_half = foot_len * 0.65;
        painter.line_segment(
            [egui::pos2(to.x, to.y - bar_half), egui::pos2(to.x, to.y + bar_half)],
            stroke,
        );

        // `fk_col → pk_col` is the clearest statement of what a line means.
        // Detailed labels every edge; Standard labels an edge only while its
        // node is highlighted (hover/drag/click-pin) so dense maps stay clean.
        if scene.lod.shows_edge_labels() || (emphasized && highlight.is_some()) {
            let label = diagram_foreign_key_label(&edge.foreign_key);
            let display_label = if label.len() > 36 {
                format!("{}…", &label[..34])
            } else {
                label
            };
            let label_color = if emphasized {
                theme.text_secondary
            } else {
                theme.text_muted.linear_multiply(0.7)
            };
            let label_galley = painter.layout_no_wrap(display_label.clone(), FontId::proportional(10.0), label_color);
            // Right of the vertical run so the text never sits on the line.
            let label_position = egui::pos2(route.label_x() + label_galley.size().x / 2.0 + 7.0, route.label_y());
            let label_rect = egui::Rect::from_center_size(label_position, label_galley.size() + egui::vec2(10.0, 6.0));
            painter.rect_filled(label_rect, egui::CornerRadius::same(4.0 as u8), theme.surface_panel);
            painter.rect_stroke(
                label_rect,
                egui::CornerRadius::same(4.0 as u8),
                egui::Stroke::new(1.0, theme.border_subtle),
                egui::StrokeKind::Inside,
            );
            painter.text(
                label_position,
                egui::Align2::CENTER_CENTER,
                display_label,
                FontId::proportional(10.0),
                label_color,
            );
        }
    }
}

/// Font + pixel budget for [`truncate_to_width`].
#[derive(Clone)]
struct ErTextFit {
    font: FontId,
    max_width: f32,
}

/// Truncates `text` so its rendered width fits `max_width`, measuring with the
/// real font instead of a fixed char count — `schema.table` names otherwise
/// clipped at ~18 chars while the card had room for ~36.
fn truncate_to_width(painter: &egui::Painter, text: &str, fit: ErTextFit) -> String {
    if fit.max_width <= 0.0 {
        return String::new();
    }
    let galley = painter.layout_no_wrap(text.to_owned(), fit.font.clone(), egui::Color32::WHITE);
    if galley.size().x <= fit.max_width {
        return text.to_owned();
    }
    // The old ratio ignored the ellipsis and proportional widths, so the
    // painted string was wider than the slot and ran into the type label.
    let char_count = text.chars().count();
    let mut low = 1usize;
    let mut high = char_count;
    let mut best = "…".to_owned();
    while low <= high {
        let mid = (low + high) / 2;
        let candidate = crate::components::truncate_ellipsis(text, mid);
        let width = painter
            .layout_no_wrap(candidate.clone(), fit.font.clone(), egui::Color32::WHITE)
            .size()
            .x;
        if width <= fit.max_width {
            best = candidate;
            low = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }
    best
}

/// World height of one card at this zoom. Text rows must fit inside it.
pub(super) fn diagram_node_height(zoom: f32) -> f32 {
    let lod = ErLod::from_zoom(zoom);
    if lod.shows_columns() {
        ER_HEADER_HEIGHT + ER_ROW_HEIGHT * lod.max_columns() as f32
    } else {
        ER_HEADER_HEIGHT
    }
}

/// `to_table.to_column` (or just the table for composite keys) — the FK target
/// shown on column rows at Detailed LOD.
fn fk_target_label(foreign_key: &UiSchemaForeignKey) -> String {
    foreign_key
        .to_columns
        .first()
        .map(|col| format!("{}.{}", foreign_key.to_table, col))
        .unwrap_or_else(|| foreign_key.to_table.clone())
}

/// Compact row-count for header subtitles: `950`, `12.4K`, `1.2M`.
fn compact_count(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1e6)
    } else if count >= 10_000 {
        format!("{:.1}K", count as f64 / 1e3)
    } else {
        count.to_string()
    }
}

pub(super) fn paint_er_node_lod(
    painter: &egui::Painter,
    node: &ErNode,
    screen_rect: egui::Rect,
    selected: bool,
    hovered: bool,
    lod: ErLod,
    theme: DbProTheme,
) {
    // Keep glyphs inside the card. A row or label that overruns the rect used
    // to paint on top of the neighbouring table when the view was zoomed in.
    let painter = painter.with_clip_rect(screen_rect);
    // The node rect is already screen-scaled, so derive zoom back from its width.
    let zoom = screen_rect.width() / ER_NODE_WIDTH;
    // Past this point the card keeps growing but the type stays readable, so
    // zooming in reveals more of the name instead of magnifying the same cutoff.
    let text_zoom = zoom.min(1.2);
    match lod {
        ErLod::Compact if !selected => {
            // One fill, then one stroke. A second fill used to cover the border.
            let radius = (6.0 * zoom).clamp(4.0, 8.0);
            painter.rect_filled(screen_rect, egui::CornerRadius::same(radius as u8), theme.surface_hover);
            painter.rect_stroke(
                screen_rect,
                egui::CornerRadius::same(radius as u8),
                egui::Stroke::new(if hovered { 1.4 } else { 1.0 }, theme.border_default),
                egui::StrokeKind::Inside,
            );
            let title = truncate_to_width(
                &painter,
                &node.table.name,
                ErTextFit {
                    font: FontId::proportional((12.0 * text_zoom).clamp(8.0, 14.0)),
                    max_width: screen_rect.width() - 18.0 * zoom,
                },
            );
            painter.text(
                screen_rect.center_top() + egui::vec2(0.0, 14.0 * zoom),
                egui::Align2::CENTER_CENTER,
                title,
                FontId::proportional((12.0 * text_zoom).clamp(8.0, 14.0)),
                theme.text_primary,
            );
            let pk_count = node.table.columns.iter().filter(|c| c.is_primary_key).count();
            if pk_count > 0 {
                painter.text(
                    egui::pos2(screen_rect.right() - 8.0 * zoom, screen_rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{pk_count} PK"),
                    FontId::proportional((9.0 * text_zoom).clamp(7.0, 11.0)),
                    theme.warning,
                );
            }
        }
        _ => {
            // One rounded body, a header that is round only on top, then a
            // single stroke. Filling the header with a full radius and then
            // squaring its bottom left mixed corners and a second edge.
            let radius = (8.0 * zoom).clamp(4.0, 10.0);
            painter.rect_filled(screen_rect, egui::CornerRadius::same(radius as u8), theme.surface_panel);
            let header_height = ER_HEADER_HEIGHT * zoom;
            let header_rect = egui::Rect::from_min_max(
                screen_rect.min,
                egui::pos2(screen_rect.max.x, screen_rect.min.y + header_height),
            );
            let header_fill = if selected {
                theme.accent_soft
            } else {
                theme.surface_hover
            };
            painter.rect_filled(
                header_rect,
                egui::CornerRadius {
                    nw: (radius) as u8,
                    ne: (radius) as u8,
                    sw: 0.0 as u8,
                    se: 0.0 as u8,
                },
                header_fill,
            );
            let border_stroke = if selected {
                egui::Stroke::new(1.5, theme.accent)
            } else if hovered {
                egui::Stroke::new(1.4, theme.accent.linear_multiply(0.8))
            } else {
                egui::Stroke::new(1.0, theme.border_default)
            };

            // Two-line header: table name gets the full width (measured, not a
            // fixed char cap); schema + column count sit muted underneath.
            let title_font = FontId::proportional(12.5 * text_zoom);
            let display_title = truncate_to_width(
                &painter,
                &node.table.name,
                ErTextFit {
                    font: title_font.clone(),
                    max_width: screen_rect.width() - 24.0 * zoom,
                },
            );
            painter.text(
                screen_rect.min + egui::vec2(12.0 * zoom, 15.0 * zoom),
                egui::Align2::LEFT_CENTER,
                display_title,
                title_font,
                theme.text_primary,
            );
            let subtitle = {
                let cols = format_count_with_suffix(node.table.columns.len(), "col", "cols");
                let mut parts = Vec::with_capacity(3);
                if !node.table.schema.is_empty() {
                    parts.push(node.table.schema.clone());
                }
                if let Some(rows) = node.table.row_count {
                    parts.push(format!("{} rows", compact_count(rows)));
                }
                parts.push(cols);
                parts.join(" · ")
            };
            let subtitle = truncate_to_width(
                &painter,
                &subtitle,
                ErTextFit {
                    font: FontId::proportional(9.5 * text_zoom),
                    max_width: screen_rect.width() - 24.0 * zoom,
                },
            );
            painter.text(
                screen_rect.min + egui::vec2(12.0 * zoom, 30.0 * zoom),
                egui::Align2::LEFT_CENTER,
                subtitle,
                FontId::proportional(9.5 * text_zoom),
                if selected { theme.accent } else { theme.text_muted },
            );

            // Columns:
            let row_height = ER_ROW_HEIGHT * zoom;
            let rows_that_fit = if row_height > 1.0 {
                ((screen_rect.height() - header_height) / row_height).floor() as usize
            } else {
                0
            };
            let max_cols = if selected && lod == ErLod::Compact {
                3
            } else {
                lod.max_columns()
            }
            .min(rows_that_fit);
            // The overflow hint takes the LAST row slot instead of painting on
            // top of a real column — `max_cols - 1` columns then "+ N more".
            let overflow = node.table.columns.len() > max_cols;
            let shown_cols = if overflow { max_cols.saturating_sub(1) } else { max_cols };
            for (index, column) in node.table.columns.iter().take(shown_cols).enumerate() {
                let row_top = screen_rect.min.y + (ER_HEADER_HEIGHT + index as f32 * ER_ROW_HEIGHT) * zoom;
                let row_rect = egui::Rect::from_min_max(
                    egui::pos2(screen_rect.min.x, row_top),
                    egui::pos2(screen_rect.max.x, row_top + ER_ROW_HEIGHT * zoom),
                );
                if index % 2 == 0 {
                    // Stay clear of the rounded bottom corners so the stripe
                    // does not paint a square over the card curve.
                    let stripe = egui::Rect::from_min_max(
                        row_rect.min,
                        egui::pos2(row_rect.max.x, row_rect.max.y.min(screen_rect.max.y - radius)),
                    );
                    if stripe.height() > 1.0 {
                        painter.rect_filled(stripe, egui::CornerRadius::ZERO, theme.surface_app);
                    }
                }
                let foreign_key = node
                    .table
                    .foreign_keys
                    .iter()
                    .find(|foreign_key| foreign_key.from_columns.iter().any(|name| name == &column.name));
                let (marker_color, marker_icon) = if column.is_primary_key {
                    (theme.warning, Some(Icon::KeyRound))
                } else if foreign_key.is_some() {
                    (theme.accent, Some(Icon::Link))
                } else {
                    (theme.border_strong, None)
                };
                let marker_pos = egui::pos2(row_rect.min.x + 13.0 * zoom, row_rect.center().y);
                if let Some(icon) = marker_icon {
                    painter.text(
                        marker_pos,
                        egui::Align2::CENTER_CENTER,
                        char::from(icon),
                        FontId::new(10.0 * text_zoom, egui::FontFamily::Name("lucide".into())),
                        marker_color,
                    );
                } else {
                    painter.circle_filled(marker_pos, 2.0 * zoom, marker_color);
                }

                // FK columns carry the most useful fact in the diagram — where
                // they point — so at Detailed the right slot trades the type
                // for `FK → table.column`; a column that is both PK and FK
                // reads `PK·FK → target`.
                let type_display = if column.is_primary_key {
                    match (lod == ErLod::Detailed, foreign_key) {
                        (true, Some(foreign_key)) => format!("PK·FK → {}", fk_target_label(foreign_key)),
                        _ => format!("PK · {}", column.data_type),
                    }
                } else if let Some(foreign_key) = foreign_key {
                    if lod == ErLod::Detailed {
                        format!("FK → {}", fk_target_label(foreign_key))
                    } else {
                        format!("FK · {}", column.data_type)
                    }
                } else if !column.nullable {
                    format!("{} · NN", column.data_type)
                } else {
                    column.data_type.clone()
                };
                let type_font = FontId::monospace(9.5 * text_zoom);
                let type_display = truncate_to_width(
                    &painter,
                    &type_display,
                    ErTextFit {
                        font: type_font.clone(),
                        max_width: (screen_rect.width() - 40.0 * zoom) * 0.55,
                    },
                );
                let name_width = if lod.shows_data_types() {
                    // Leave room for the right-aligned type badge. Do not force a
                    // minimum that overlaps that badge.
                    let type_galley = painter.layout_no_wrap(type_display.clone(), type_font, egui::Color32::WHITE);
                    (screen_rect.width() - (23.0 + 12.0) * zoom - type_galley.size().x - 8.0 * zoom).max(0.0)
                } else {
                    (screen_rect.width() - (23.0 + 12.0) * zoom).max(0.0)
                };
                let name_font = FontId::proportional(11.0 * text_zoom);
                let col_name = truncate_to_width(
                    &painter,
                    &column.name,
                    ErTextFit {
                        font: name_font.clone(),
                        max_width: name_width,
                    },
                );
                painter.text(
                    egui::pos2(row_rect.min.x + 23.0 * zoom, row_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    col_name,
                    name_font,
                    theme.text_primary,
                );
                if lod.shows_data_types() {
                    painter.text(
                        egui::pos2(row_rect.max.x - 12.0 * zoom, row_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        type_display,
                        FontId::monospace(9.5 * text_zoom),
                        if column.is_primary_key {
                            theme.warning
                        } else if foreign_key.is_some() {
                            theme.accent
                        } else {
                            theme.text_secondary
                        },
                    );
                }
            }
            if overflow {
                let row_top = screen_rect.min.y + (ER_HEADER_HEIGHT + shown_cols as f32 * ER_ROW_HEIGHT) * zoom;
                painter.text(
                    egui::pos2(screen_rect.min.x + 14.0 * zoom, row_top + ER_ROW_HEIGHT * zoom * 0.5),
                    egui::Align2::LEFT_CENTER,
                    format!("+ {} more columns", node.table.columns.len() - shown_cols),
                    FontId::proportional(10.0 * text_zoom),
                    theme.text_muted,
                );
            }
            painter.rect_stroke(
                screen_rect,
                egui::CornerRadius::same(radius as u8),
                border_stroke,
                egui::StrokeKind::Inside,
            );
        }
    }
}

pub(super) fn draw_diagram_zoom_controls(
    ui: &mut egui::Ui,
    viewport_rect: egui::Rect,
    zoom: &mut f32,
    pan: &mut egui::Vec2,
    graph: &ErGraph,
    active_filter: Option<&[usize]>,
    theme: DbProTheme,
) {
    let controls_rect = zoom_controls_rect(viewport_rect);
    let mut controls_ui = ui.new_child(egui::UiBuilder::new().max_rect(controls_rect));
    controls_ui.set_clip_rect(controls_ui.clip_rect().intersect(controls_rect));
    {
        let ui = &mut controls_ui;
        crate::components::floating_surface(theme, 6.0, egui::Margin::symmetric(5.0 as i8, 4.0 as i8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                if Button::new(theme)
                    .icon(Icon::Minus)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::IconSm)
                    .tooltip(t!("diagram.zoom_out"))
                    .access_label(t!("diagram.zoom_out"))
                    .show(ui)
                    .clicked()
                {
                    *zoom = (*zoom - 0.1).clamp(ER_MIN_ZOOM, ER_MAX_ZOOM);
                }
                let zoom_percent = format!("{:.0}%", *zoom * 100.0);
                let reset_hint = t!("diagram.zoom_reset").to_string();
                let zoom_response = ui.add(
                    egui::Label::new(RichText::new(&zoom_percent).small().color(theme.text_secondary))
                        .sense(Sense::click()),
                );
                zoom_response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{reset_hint} ({zoom_percent})"))
                });
                if zoom_response.on_hover_text(reset_hint).clicked() {
                    *zoom = 1.0;
                }
                if Button::new(theme)
                    .icon(Icon::Plus)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::IconSm)
                    .tooltip(t!("diagram.zoom_in"))
                    .access_label(t!("diagram.zoom_in"))
                    .show(ui)
                    .clicked()
                {
                    *zoom = (*zoom + 0.1).clamp(ER_MIN_ZOOM, ER_MAX_ZOOM);
                }
                if Button::new(theme)
                    .icon(Icon::RotateCcw)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::IconSm)
                    .tooltip(t!("diagram.reset_layout"))
                    .access_label(t!("diagram.reset_layout"))
                    .show(ui)
                    .clicked()
                {
                    *zoom = 1.0;
                    *pan = egui::Vec2::ZERO;
                }
                if Button::new(theme)
                    .icon(Icon::Maximize2)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::IconSm)
                    .tooltip(t!("diagram.fit_viewport"))
                    .access_label(t!("diagram.fit_viewport"))
                    .show(ui)
                    .clicked()
                {
                    let target_bounds = if let Some(filter) = active_filter {
                        graph.active_subset_bounds(filter)
                    } else {
                        graph.world_bounds
                    };
                    if let Some((fit_zoom, fit_pan)) = fit_diagram_viewport(target_bounds, viewport_rect) {
                        *zoom = fit_zoom;
                        *pan = fit_pan;
                    } else {
                        *zoom = 1.0;
                        *pan = egui::Vec2::ZERO;
                    }
                }
            });
        });
    }
}

/// Screen rect of the floating zoom strip — shared with the canvas so pointer
/// presses on the strip never fall through to pan/drag gestures.
pub(super) fn zoom_controls_rect(viewport_rect: egui::Rect) -> egui::Rect {
    let control_width = 164.0_f32.min((viewport_rect.width() - 16.0).max(0.0));
    egui::Rect::from_min_size(
        egui::pos2(viewport_rect.right() - control_width - 8.0, viewport_rect.top() + 8.0),
        egui::vec2(control_width, 32.0),
    )
}

pub(super) fn fit_diagram_viewport(bounds: egui::Rect, viewport_rect: egui::Rect) -> Option<(f32, egui::Vec2)> {
    let bounds_size = bounds.size();
    if bounds_size.x <= 10.0 || bounds_size.y <= 10.0 {
        return None;
    }

    let zoom_x = (viewport_rect.width() - 80.0) / bounds_size.x;
    let zoom_y = (viewport_rect.height() - 80.0) / bounds_size.y;
    let zoom = zoom_x.min(zoom_y).clamp(ER_MIN_ZOOM, 1.5);
    let pan = egui::vec2(
        viewport_rect.width() / 2.0 - bounds.center().x * zoom,
        viewport_rect.height() / 2.0 - bounds.center().y * zoom,
    );

    Some((zoom, pan))
}

#[cfg(test)]
#[path = "tests/diagram_view_viewport_tests.rs"]
mod viewport_tests;

#[cfg(test)]
#[path = "tests/diagram_view_design_apply_tests.rs"]
mod design_apply_tests;

#[cfg(test)]
#[path = "tests/diagram_view_self_edge_tests.rs"]
mod self_edge_tests;

#[cfg(test)]
#[path = "tests/diagram_view_edge_route_tests.rs"]
mod edge_route_tests;

#[cfg(test)]
#[path = "tests/diagram_view_search_cache_tests.rs"]
mod search_cache_tests;
