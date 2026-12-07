# Code-only layout audit and upgrade recommendations — 2026-12-07

Baseline SHA: `a15b70b1e5bd3074e408ff333ab593c17aff2040`
Method: source inspection only. No application launch, no screenshots, no live database, no visual pixel measurement.
Scope: egui product surfaces under `crates/app/src`, shared primitives under `crates/ui/src`, and inherited layout-relevant findings from `docs/ui-audit/2026-12-07-consolidated-ui-audit/CODE_ONLY_FINDINGS.md`.

This report is an upgrade plan, not a defect-remediation commit. It intentionally does not change production code.

## 1. Executive judgment

DB Pro already has the raw ingredients of a strong dense database IDE:

- a coherent 4px spacing scale, typography scale, radius scale and semantic theme tokens (`crates/ui/src/theme/tokens/primitive.rs:11-120`);
- reusable responsive primitives (`Container`, `ResponsiveGrid`) that measure local parent width and therefore work inside split panes (`crates/ui/src/components/responsive_layout/ui.rs:1-24,50-151`);
- a good responsive reference implementation in the Welcome quick-action grid (`crates/app/src/shell/welcome/welcome_surface_view.rs:119-165`);
- sophisticated dock geometry in the query workbench, including minimum editor width, right-dock clamp and maximized modes (`crates/app/src/query_workbench/query_layout_surface_view.rs:23-85`);
- horizontal scrolling document tabs instead of lossy compression (`crates/app/src/workspace/workspace_tabs_surface_view.rs:73-97`).

The main layout weakness is **inconsistent application of those ingredients**. Most feature surfaces still assemble layout from raw `ui.horizontal` rows, fixed input widths and ad-hoc side panels. The responsive grid is used heavily in Component Gallery, but almost nowhere in real product workflows. The result is not one catastrophic layout failure; it is a repeated pattern of crowded rows, hidden metadata, inconsistent form alignment, feature-specific fixed widths, and narrow-panel fallbacks that exist in some places but not others.

The upgrade direction should not be “make it airy like a marketing dashboard.” DB Pro is an instrument-like IDE: density is a feature. The correct direction is **dense but legible, aligned, responsive, and predictable**.

## 2. Product layout principles to adopt

1. **Data first, chrome second.** Editors, grids, trees and canvases receive space before headers, filters and helper text.
2. **Local responsiveness, not window-only responsiveness.** Decide layout from the immediate panel width, because sidebars, docks and split panes change available width independently of the window.
3. **One form system.** Labels, controls, helper text and validation should share alignment rules across connection, schema workbench, settings and tools.
4. **Rows must have an overflow contract.** Every horizontal row is either intentionally non-wrapping with a minimum width/scroll/overflow menu, or intentionally wrapping with stable grouping.
5. **Truncation is never the only access path.** Any truncated object name, value, schema name or error must expose the full value through tooltip, inspector, copy action or expansion.
6. **Density through rhythm, not clutter.** Use spacing and typography hierarchy before adding borders, cards and separators.
7. **Primary actions stay visible.** In narrow layouts, destructive/safety actions must not be the first casualty of wrapping or clipping.
8. **Design system examples must be exemplary.** Component Gallery should demonstrate the same responsive patterns real features use; otherwise it teaches the wrong implementation style.

## 3. Cross-cutting upgrade program

### L0 — Adopt a shared width contract

Introduce a small width vocabulary for feature code. Suggested logical-width tiers, measured against the immediate container:

- `compact`: below 520px — one-column forms, wrapped actions, collapsed metadata;
- `medium`: 520-900px — two-column forms only when fields are short, grouped toolbars;
- `wide`: above 900px — multi-column forms/grids and side-by-side previews.

`ResponsiveGrid` already implements the important part of this model: it chooses the largest column count whose cells satisfy a minimum width and degrades to one column (`crates/ui/src/components/responsive_layout/ui.rs:36-58`). Use it as the implementation base rather than creating independent breakpoint math in every feature.

### L1 — Build a form-layout primitive, then migrate forms

Current forms encode fixed widths directly in feature code. Schema Workbench uses rows such as Schema 220px + Name 280px (`crates/app/src/schema/schema_workbench_form.rs:35-53`) and nested fixed-width trigger fields (`:279-290`). The connection dialog uses proportional columns but still has a fixed 820px dialog and 460px body (`crates/app/src/connection/view.rs:161-175`).

Recommended primitive: a `FormGrid` / `FormSection` component that owns:

- label column width or above-label placement by width;
- control stretching and minimum width;
- helper/error text alignment;
- one-to-two-column behavior based on local width;
- consistent vertical rhythm using `FORM_FIELD_GAP` and `CONTROL_GROUP_GAP` (`crates/ui/src/theme/tokens/primitive.rs:30-32`).

Migration order: Connection dialog → Schema Workbench → Settings → Tools/Security forms → Visual Query Builder parameter/filter rows.

### L2 — Standardize toolbar/action-row behavior

There are currently three incompatible patterns:

- intentionally wrapped rows such as the result-grid toolbar (`crates/app/src/result_grid/result_grid_toolbar_view.rs:32-53`);
- non-wrapping rows with manually subtracted widths such as table-data toolbar rows (`crates/app/src/table/table_data_toolbar_surface_view.rs:66,106,218`);
- fixed rows in builders/forms with no stated overflow behavior, for example Visual Query Builder action and input rows (`crates/app/src/visual_query_builder/visual_query_builder_surface_view.rs:220-330`).

Recommended primitive: `ActionRow` / `ToolbarGroups` with explicit zones:

1. context/title zone;
2. filter/input zone;
3. object actions;
4. presentation/export actions;
5. overflow menu when width is insufficient.

The rule should be: primary safety/mutation actions remain visible; low-frequency presentation actions move into overflow first.

### L3 — Standardize split-pane minimums and collapse behavior

The query workbench has explicit dock constraints (`crates/app/src/query_workbench/query_layout_surface_view.rs:78-85`). Result-grid inspector uses a separate manual rule (`320.min(available * 0.45)` plus a 180px main-grid floor) (`crates/app/src/result_grid/result_grid_view.rs:100-134`). Sidebars have their own width state and clipping behavior (`crates/app/src/shell/sidebar/sidebar_view.rs:51-68`).

Create one panel policy:

- minimum useful width;
- maximum proportion;
- collapse affordance;
- behavior when the remaining main surface falls below its own minimum;
- persistence in workspace sessions.

This avoids each panel implementing a different interpretation of “narrow.”

### L4 — Make full-value access a layout contract

The source audit inherited many cases where object names, long values, diagnostics, task names or schema names crowd out controls. Some surfaces already use tooltip-on-truncation, for example the sidebar selector (`crates/app/src/shell/sidebar/sidebar_chrome_view.rs:89-129`) and status bar (`crates/app/src/shell/chrome/shell_statusbar_view.rs:85-110,124-137`).

Promote this to a standard `MetadataText`/`ValueText` pattern:

- one-line truncation with ellipsis where scanning matters;
- tooltip or popover with full value;
- optional copy affordance for machine values;
- never allow metadata to push actions outside the row.

### L5 — Reduce nested chrome and repeated section weight

Many surfaces use card frames inside panels inside scroll areas. Cards are appropriate for independent summaries, but overuse creates visual noise in a dense IDE. Prefer:

- typography section labels plus whitespace for grouping inside one continuous workflow;
- cards only for independently actionable units or status summaries;
- hairline separators only where they separate interactive regions, not every row.

This is a visual hierarchy upgrade, not a spacing increase.

### L6 — Align Component Gallery with product layout patterns

Component Gallery has real responsive grid usage (`crates/app/src/component_gallery/component_gallery_inputs.rs:112,465`; `component_gallery_surfaces.rs:191`; `component_gallery_feedback.rs:118,209,439`), but the inherited audit still found fixed narrow columns and non-adaptive specimens. Since the gallery is the design-system reference, update it whenever a shared form/action/grid primitive is introduced. Otherwise feature authors copy outdated local patterns.

## 4. Feature-by-feature audit and recommendations

### 4.1 Shell: activity rail, topbar, sidebar, document tabs, status bar

**Current evidence**

- Sidebar content correctly constrains scroll content to visible width (`crates/app/src/shell/sidebar/sidebar_view.rs:56-68`).
- Sidebar connection selector manually ellipsizes within an allocated slot and reserves a search icon (`crates/app/src/shell/sidebar/sidebar_chrome_view.rs:31-129`).
- Document tabs use horizontal scrolling instead of forcing all tabs into the available width (`crates/app/src/workspace/workspace_tabs_surface_view.rs:73-97`).
- Status bar mixes identity, runtime status and editor context in one horizontal line (`crates/app/src/shell/chrome/shell_statusbar_view.rs:48-67`); long connection/database names are capped, but schema is not capped (`:85-120`).
- Topbar command field is hand-painted, including placeholder and shortcut text (`crates/app/src/shell/chrome/shell_topbar_view.rs:445-510`).

**Layout judgment**

The shell has a strong IDE skeleton, but the topbar/status bar are dense metadata rows with inconsistent truncation and priority rules. Sidebar row design is stronger than average because clipping was explicitly considered. The shell should be the reference for metadata density, yet it currently solves similar problems differently in each strip.

**Upgrade recommendations — High impact**

1. Define explicit topbar zones: navigation, document/context, command field, global actions. At narrow widths collapse document/context before the command field; keep sidebar toggle and primary navigation visible.
2. Give the command field a minimum and maximum width, then move secondary actions to an overflow button instead of compressing all controls together.
3. Treat status-bar identity as a breadcrumb-like metadata cluster: icon, connection, driver, database, schema. Truncate every long segment consistently and expose full values on hover/copy.
4. Reserve a stable right-side status zone for cursor position/encoding/output toggle; do not let schema/database text consume it.
5. Keep horizontal-scrolling tabs; add an overflow dropdown for keyboard/screen-reader access to offscreen tabs.
6. Use one sidebar row template across Explorer-like lists: icon, primary label, optional status badge, hover/reveal actions.

### 4.2 Welcome / empty workspace

**Current evidence**

- Welcome uses centered hero content and a responsive quick-action grid (`crates/app/src/shell/welcome/welcome_surface_view.rs:80-91,119-165`).
- The grid intentionally moves between 4/2/1 columns and caps card width (`:138-160`).

**Layout judgment**

This is one of the best layout implementations in the product. It already demonstrates local-width responsiveness, bounded card widths and stable partial rows. It should become the reference pattern rather than a one-off.

**Upgrade recommendations — Medium impact**

1. Reuse the same grid mechanics through `ResponsiveGrid` or extract the common behavior so the implementation is not duplicated.
2. Add a secondary “recent connections / recent documents” region below quick actions when vertical space permits; keep it collapsible and capped.
3. Reduce vertical dead space on short windows by allowing the hero top spacing to shrink before the grid becomes cramped.
4. Preserve the current calm visual hierarchy; do not add more cards or borders.

### 4.3 Explorer / connection tree / object navigation

**Current evidence**

- Explorer rows and object lists are inside a width-constrained sidebar scroll region (`crates/app/src/shell/sidebar/sidebar_view.rs:56-68`).
- Sidebar launcher rows manually reserve fixed action slots (`crates/app/src/shell/sidebar/sidebar_chrome_view.rs:31-85`).
- Inherited source audit found crowded connection-load error cards, schema-loading helper text and long names in narrow sidebar rows.

**Layout judgment**

Explorer is the highest-frequency navigation surface. It needs scan speed more than spaciousness. The existing fixed-height row direction is correct, but metadata, badges and actions need stricter priority because the sidebar is routinely narrow.

**Upgrade recommendations — High impact**

1. Introduce a standard tree row: fixed indentation, object-type icon, flexible primary name, small type/count metadata, hover actions. Metadata never displaces the primary name below a minimum width.
2. For error/loading cards inside the tree, use a compact two-line layout: status line first, actions wrapped below; avoid side-by-side text plus buttons in a 200-250px sidebar.
3. Group object types with sticky section headers or a compact filter chip row, but do not let filters consume vertical space when the sidebar is short.
4. Add a narrow-width mode where secondary object actions collapse into a context menu rather than painting icon buttons in-row.
5. Standardize full-name tooltip/copy behavior for schemas, tables, columns and connection names.

### 4.4 New Connection / Edit Connection dialog

**Current evidence**

- Dialog width is fixed at 820px and body height at 460px (`crates/app/src/connection/view.rs:161-175`).
- Basic settings use proportional label/control columns and fixed control widths (`:390-413`).
- Form content uses a two-column field layout in places (`:541-572`).
- A diagnostics strip reserves five rows (`:889-897`).

**Layout judgment**

The dialog is structured and already better than many feature forms, but it behaves like a fixed desktop modal rather than a resizable responsive workspace dialog. Fixed height plus reserved diagnostics can waste space or crowd the form. Proportional rows help wide layouts but do not constitute a complete narrow fallback.

**Upgrade recommendations — High impact**

1. Keep a desktop dialog, but make it size-aware: minimum useful width/height, maximum reading width, and vertical resizing when content requires it.
2. Move to the shared `FormGrid`: one column in compact width, two columns only when controls retain useful width.
3. Group fields by user task rather than visual convenience: Connection identity → Network → Authentication → SSH/TLS → Safety/advanced.
4. Make diagnostics collapsible and height-aware. Show a compact summary line when collapsed; expand to full output only on demand or after a failed test.
5. Keep the footer action row fixed outside the scroll area: secondary actions left, Test/Save right. Do not allow long validation text to push Save away.
6. Use consistent control widths within a form section; port/host/database should align even when labels differ.

### 4.5 Query Workbench / SQL editor / document workspace

**Current evidence**

- Dock geometry explicitly calculates right-dock width and editor width with clamps (`crates/app/src/query_workbench/query_layout_surface_view.rs:23-85`).
- Bottom-dock height has explicit maximized behavior and gives height back to the editor when the pane is short (`crates/app/src/query_workbench/query_layout_surface_view.rs:23-56`); right-dock width/editor width are clamped in the other orientation (`:73-95`).
- Results toolbar is wrapped (`crates/app/src/result_grid/result_grid_toolbar_view.rs:32-53`).
- Inherited audit found completion/documentation hover overflow, parameter-row overflow, result-tab overflow and query-action crowding.

**Layout judgment**

The query workbench has the strongest architectural layout thinking because docking constraints are explicit. Its weakness is not the macro-layout; it is the micro-layout of toolbars, popovers and metadata rows. The editor must remain the visual center. Secondary panels should adapt around it without stealing width or creating unstable vertical motion.

**Upgrade recommendations — High impact**

1. Preserve explicit editor minimum width/height; make every dock/panel honor the same policy rather than feature-local magic numbers.
2. Add a narrow workbench mode: bottom dock becomes a tabbed drawer, right dock collapses to an icon rail or overlay, and editor remains primary.
3. Standardize editor toolbars into zones: file/document actions, execution actions, dialect/parameter context, presentation actions. Overflow goes to a menu before compressing execution safety controls.
4. Constrain completion/hover popovers to the editor viewport with internal scrolling and a maximum width proportional to editor width.
5. Give result tabs an overflow menu in addition to horizontal scrolling.
6. Make parameter rows use a form-grid layout: placeholder name, inferred type, value input, nullable/default metadata and validation. Do not place all of these in a single non-wrapping row.
7. Keep destructive/execute controls visually stable when output panels resize; avoid layout jump when diagnostics appear.

### 4.6 Result grid / record inspector / cell inspector

**Current evidence**

- Record inspector width is `320.min(available * 0.45)` and the main grid floor is 180px (`crates/app/src/result_grid/result_grid_view.rs:100-134`).
- Grid body receives explicit column widths based on the remaining grid width (`:102-145`).
- Toolbar wraps and groups filter/copy/inspect actions (`crates/app/src/result_grid/result_grid_toolbar_view.rs:32-53`).
- Help is right-aligned inside the same wrapped toolbar (`:177-189`).

**Layout judgment**

The grid is correctly treated as the primary data surface. Virtualization/width allocation are more mature than most surfaces. The inspector relationship is useful but needs more predictable behavior at narrow widths. Long values and headers should not be judged only by whether they fit; they need a consistent inspection path.

**Upgrade recommendations — High impact**

1. Replace fixed inspector logic with the shared split-pane policy: resizable, collapsible, minimum width, and overlay mode when the grid would fall below its useful minimum.
2. Add explicit column-header overflow behavior: ellipsis plus tooltip, sort/filter affordance preserved, and no hidden datatype/nullability information when important.
3. Keep the filter input flexible but bounded; move copy/export/presentation controls into grouped overflow before compressing filtering.
4. In record inspector, use definition-list style rows rather than single horizontal rows: field name above or fixed-width left, value flexible, actions on a second line when narrow.
5. Make horizontal scrolling more discoverable when columns exceed the viewport: persistent shadow/fade at the clipped edge and a “fit columns / reset widths” action.
6. Add a compact aggregate/status strip below the grid rather than mixing status into toolbar rows when both row count and edit state are present.

### 4.7 Table workspace: data browser, structure, indexes, relations, metadata

**Current evidence**

- Workspace header places breadcrumb/title and right-aligned actions in one non-wrapping row (`crates/app/src/table/table_workspace_surface_view.rs:24-47,51-120`).
- Metadata tabs use horizontal scrolling (`crates/app/src/table/table_workspace_surface_view.rs:121-154`).
- Metadata filter headers manually calculate trailing width and move trailing controls to their own row below a threshold (`crates/app/src/table/table_workspace_surface_view.rs:171-211`).
- Table data uses a unified toolbar and footer around the result grid (`crates/app/src/table/table_data_view.rs:47-120`).
- Toolbar rows include fixed/non-wrapping horizontal arrangements and manual width subtraction (`crates/app/src/table/table_data_toolbar_surface_view.rs:66,106,218,269-301`).
- Inherited audit found wide conflict values with no horizontal access, crowded conflict-banner actions, clipped relation column lists and metadata filter rows without fallbacks.

**Layout judgment**

The table workspace has the right overall idea: object context at top, tabs for object aspects, data grid central. The implementation risk is toolbar/header congestion because object identity, mutation safety, filtering, paging, inline SQL and presentation actions compete for the same horizontal space.

**Upgrade recommendations — High impact**

1. Split table chrome into three stable layers:
   - object context header: breadcrumb, object type, connection/schema, primary object actions;
   - aspect tabs: Data/Structure/Indexes/Relations/Metadata;
   - aspect-specific toolbar: filtering/paging/editing/export.
2. Do not put object-level actions and data-level actions in one row unless width is wide; use clear zones and overflow priority.
3. Make conflict banners two-line responsive containers: explanation first, actions wrapped below; destructive actions remain visible.
4. Relations and metadata tables need horizontal scroll or responsive column priority. Source/target column lists must expose full identifiers.
5. Keep inline SQL collapsed by default on narrow widths; when expanded, give it a bounded editor height and monospaced full-width region.
6. Add empty/loading/error states aligned to the same centered-but-bounded content pattern instead of feature-specific placeholder rows.

### 4.8 Schema Workbench

**Current evidence**

- The main surface scrolls and caps the definition form at 720px (`crates/app/src/schema/schema_workbench_surface_view.rs:42-79,118-140`).
- Form fields are manually nested in fixed-width horizontal/vertical combinations (`crates/app/src/schema/schema_workbench_form.rs:35-95`).
- Trigger designer fields repeat the same fixed-width pattern (`:246-290`).
- DDL preview is a bounded scroll area inside a panel (`:908-927`).

**Layout judgment**

Schema Workbench is a form-heavy feature and therefore suffers most from the lack of a shared form system. The 720px cap is a good instinct, but inside that cap the layout is still fixed-width rather than fluid. Different object designers use different alignment habits, so the user relearns the form for each object type.

**Upgrade recommendations — High impact**

1. Make Schema Workbench the first consumer of the shared `FormGrid` after the connection dialog.
2. Use consistent field grouping for every object type: identity → target/parent → type/config → options → generated DDL.
3. In wide mode, consider side-by-side form + DDL preview. In medium/compact mode, keep DDL below the form in a collapsible section.
4. Replace fixed input widths with flexible min/max widths; align labels and validation consistently.
5. Keep presets/advanced actions in a secondary action row, not mixed into section headings.
6. For generated DDL, preserve bounded height and internal scrolling; add copy/download actions in the panel header rather than below the code.

### 4.9 Visual Query Builder

**Current evidence**

- Rows are manually assembled with fixed-width inputs and non-wrapping horizontal layout (`crates/app/src/visual_query_builder/visual_query_builder_surface_view.rs:220-330`).
- Builder sections stack vertically rather than using a structured builder canvas or two-pane preview relationship.

**Layout judgment**

Visual Query Builder currently behaves like a sequence of compact HTML-like rows rather than a query composition surface. It is useful for simple queries, but fixed rows make complex joins/conditions hard to scan and narrow widths likely degrade quickly.

**Upgrade recommendations — High impact**

1. Reorganize into a persistent two-region layout when width permits: builder sections left/center, generated SQL preview right. On narrow widths, SQL preview becomes a collapsible bottom panel.
2. Represent clauses as structured rows/cards with clear column roles: table, join type, condition, operator, value, remove action. Use a repeating grid rather than independent horizontal rows.
3. Use responsive two-column layout only for short scalar fields; long expressions always take full width.
4. Add section-level collapse for Joins/Where/Group/Order/Limit so the user can scan query structure.
5. Put validation inline below the responsible clause instead of only in a global message.
6. Keep the generated SQL preview monospaced, bounded height, with copy action in the section header.

### 4.10 Schema Compare / Data Compare

**Current evidence**

- The consolidated audit inherited layout findings that schema compare result values can run past the viewport.
- Compare is grouped under Tools, but unlike simple tool cards it is a multi-object diff workflow.

**Layout judgment**

A compare workflow is inherently three-dimensional: object list, per-object diff, generated migration/sync DDL. A flat result layout will not scale visually even if individual rows are technically correct.

**Upgrade recommendations — Medium-high impact**

1. Use a stable three-pane layout at wide width: object/navigator list, diff details, generated script/impact summary.
2. At medium width collapse generated script into a bottom tab. At compact width use a single-column drill-in flow with a persistent breadcrumb back to the object list.
3. Diff values need horizontal scrolling or line wrapping with explicit monospaced blocks; never allow a long value to push action controls out.
4. Summarize severity/counts in a compact status strip, with filters as chips below rather than mixing summary and filters into one row.
5. Generated DDL/migration preview should follow the same bounded-code-panel pattern as Schema Workbench.

### 4.11 ER Diagram

**Current evidence**

- Diagram toolbar uses wrapped horizontal rows and the surface has a narrow-layout flag for large schemas at lower widths (`crates/app/src/diagram_surface/diagram_view.rs:389-435`).
- The diagram is canvas-centric rather than form-centric.

**Layout judgment**

The canvas-first direction is correct. Diagram layout quality depends less on forms and more on preserving canvas space, making toolbars non-destructive, and keeping side panels secondary. Large-schema behavior is the important responsive case.

**Upgrade recommendations — Medium impact**

1. Group toolbar actions by task: layout/navigation, visibility/filter, export. Collapse low-frequency actions into menus before reducing canvas space.
2. Keep side inspector overlays collapsible and bounded; never let selected-object metadata consume more than roughly one third of canvas width.
3. Use a minimap or zoom controls as overlay chrome rather than permanent toolbar rows when canvas height is constrained.
4. Improve empty/error/loading states inside the canvas area rather than replacing the entire workspace with a small centered message.
5. For large schemas, prioritize visible relationship density controls and filtering over adding more panels.

### 4.12 Agent / AI panel

**Current evidence**

- Agent thread uses a scroll area with composer separated at the bottom (`crates/app/src/agent/agent_thread_surface_view.rs:33-70`).
- Several chip/control rows use `horizontal_wrapped` (`crates/app/src/agent/agent_surface_view.rs:263-310`; `agent_context_actions_view.rs:28`).
- Query-result summaries and confirmation content still use horizontal rows (`agent_thread_surface_view.rs:145,205-217,399-441`).
- Destructive confirmation dialog has fixed widths around 680px/240px (`crates/app/src/agent/agent_destructive_confirmation_view.rs:111-145`) and scrollable SQL preview (`:238-245`).

**Layout judgment**

The Agent panel already understands conversation layout: scrollable thread plus stable composer. The key layout requirement is trust and scannability. Safety-critical confirmation must visually separate target, SQL, risk explanation and approval actions; ordinary conversation metadata should not crowd those elements.

**Upgrade recommendations — High impact**

1. Treat confirmation as a dedicated approval card with fixed hierarchy: action type → target connection/schema/object → SQL preview → consequences → approval actions.
2. Ensure approval/cancel actions stay visible outside scrollable SQL or consequence content.
3. Make query-result summaries use stacked metadata in narrow panel widths; do not crowd row/column counts and actions into one line.
4. Standardize message structure: author/header, body, expandable artifact, action footer. Artifacts such as SQL/results should be visually distinct from prose.
5. Keep composer pinned and stable, but allow it to expand vertically within a bounded maximum rather than shifting the thread unexpectedly.
6. Context chips should wrap as they already do, but need consistent height/radius and a maximum number of visible rows before collapse.

### 4.13 Tools hub

**Current evidence**

- Tools hub is a vertical catalog with category headers and individual cards (`crates/app/src/tools/tools_hub_surface_view.rs:42-68,70-90,184-220`).
- Search filters cards by title/description (`:201-215`).

**Layout judgment**

The hub is clear but plain. In a narrow sidebar, vertical cards are correct; in a wide central surface, a single vertical stack wastes width and forces scanning. This is a good candidate for the shared responsive grid.

**Upgrade recommendations — Medium impact**

1. Use `ResponsiveGrid` for tool cards when the hub occupies a wide content area; retain one-column list behavior in narrow sidebars.
2. Give every card the same content anatomy: icon, title, one-line outcome description, optional active/status badge.
3. Add a compact “currently active tool” state that does not rely only on border/fill.
4. Keep category ordering stable and use search-result counts when filtering.
5. Avoid adding more descriptive prose; tools should be scannable.

### 4.14 Monitoring / workload / server health

**Current evidence**

- Monitoring composes header, health/local stats, sessions, server stats and workload sections in a vertical snapshot (`crates/app/src/monitoring/monitoring_surface_view.rs:20-92`).
- Header and session/workload controls use `horizontal_wrapped` in several places (`monitoring_header_view.rs:21-25`; `monitoring_sessions_view.rs:123,178`; `monitoring_workload_view.rs:86`).

**Layout judgment**

Monitoring is a dashboard-like surface inside an IDE. It needs glanceable health first and dense detail second. The current vertical composition is simple and predictable, but the hierarchy can become a long scroll of similarly weighted cards/tables.

**Upgrade recommendations — Medium impact**

1. Put a compact health summary strip at the top with fixed-height metrics and clear status color semantics.
2. Use responsive metric cards for health/server stats at wide widths rather than stretching one metric row across the full surface.
3. Sessions and workload tables should own horizontal scrolling and column priority; filters wrap above the table, not inside the first data row.
4. Keep auto-refresh/poll controls in a persistent header zone so they do not move when errors appear.
5. Errors should be alert banners between header and content, not inline labels that shift the whole dashboard rhythm.

### 4.15 Security / roles / RLS / audit

**Current evidence**

- Security role/RLS rows include multiple non-wrapping horizontal arrangements (`crates/app/src/security/security_roles_view.rs:62`; `security_rls_view.rs:54,131,190`).
- Some role detail actions use `horizontal_wrapped` (`security_role_details_view.rs:47`), while detail rows still use raw horizontal rows (`:170,239,267`).
- Inherited audit found role names, badges and actions cannot fit in sidebar-width rows, plus audit metadata crowding status markers.

**Layout judgment**

Security surfaces need high confidence and exact identifiers. Layout crowding is worse here than in cosmetic surfaces because the user must verify role/policy names before acting. These surfaces should favor clarity over density when safety or privilege is involved.

**Upgrade recommendations — High impact**

1. Use a two-level layout: compact list rows for scanning; full details and actions in a detail pane rather than squeezing everything into the list row.
2. In list rows, role/policy name is primary. Badges and actions collapse into overflow when width is insufficient.
3. Detail headers can wrap actions, but destructive/privilege-changing actions must remain visible and grouped.
4. Audit metadata should use a definition-list or table-like structure with monospace values and full-value access.
5. Confirmation/revoke/apply flows should show target identity prominently and consistently, not as incidental inline text.

### 4.16 Files / Git / tasks / migrations

**Current evidence**

- Files sidebar uses a horizontal icon-only tab strip because labeled tabs overflowed visually (`crates/app/src/files/files_surface_view.rs:303-330`).
- Environment selector and root badge chips already adapt somewhat, including wrapping roots (`:234-290`).
- Drift/error messages are simple stacked labels (`:292-299`).
- Inherited audit found long directory names overflowing tree rows, task names pushing kind labels out, and the tab strip exceeding minimum sidebar width.

**Layout judgment**

The icon-only tab strip solves overflow but sacrifices discoverability. Files/Git/tasks are heterogeneous workflows sharing one narrow sidebar, so the main problem is information priority within constrained rows.

**Upgrade recommendations — Medium-high impact**

1. Replace icon-only overflow avoidance with a compact segmented control or scrollable labeled tabs at widths that can support labels; use icons only below a stated compact breakpoint.
2. Standardize file tree rows: icon, flexible name, status badge, hover actions. Directory names never push status/action outside the row.
3. For task rows, use two-line compact rows when needed: task name first, kind/status/duration second. Avoid all metadata in one line.
4. Output/log panels should use monospaced bounded scroll areas with wrapping control and copy action.
5. Git graph/history should have a narrow-mode list layout when graph lanes cannot fit usefully.

### 4.17 Settings

**Current evidence**

- Settings uses a two-panel layout with left navigation width `(available_width * 0.22).clamp(196,244)` (`crates/app/src/settings/settings_surface_view.rs:46-64`).
- Content width is calculated as `full_width - SPACE_4XL * 2.0` and then filled with `ui.set_width(content_width)` (`crates/app/src/settings/settings_surface_view.rs:100-106`); that is side padding, not a true maximum reading-width cap.
- Keybinding/workspace-session rows have inherited narrow-width layout findings.

**Layout judgment**

Settings has the correct macro-structure: persistent section navigation plus content. However, settings forms should not become edge-to-edge wide rows. Reading and scanning degrade when controls are too far apart, especially on large monitors.

**Upgrade recommendations — High impact**

1. Apply a true content measure cap, approximately 880-1040px depending on section type, centered or left-aligned consistently within the content pane.
2. Use the shared form system for all settings rows: label, control, helper, validation.
3. For keybindings, use a responsive row: action name flexible, current binding chip, edit/reset actions. At compact width place actions below the label rather than clipping them.
4. Workspace-session rows should truncate session names without pushing actions out; expose full names on hover.
5. Keep section navigation visible as a narrow rail on wide layouts; collapse it into a select/menu on very compact widths.
6. Use consistent section headers and spacing rather than independent card styling per settings page.

### 4.18 Command Palette / Quick Open

**Current evidence**

- Palette width is fixed at 580px (`crates/app/src/palette/palette_surface_view.rs:30`).
- Results render in a scroll area with selected rows (`:76-126`).
- Inherited audit found keyboard selection can move outside visible results.

**Layout judgment**

The palette is a focused command surface. It should be stable, centered, fast and keyboard-first. Fixed width is acceptable on desktop if clamped to viewport width; the bigger layout risk is row scanning and selection visibility.

**Upgrade recommendations — Medium impact**

1. Clamp width to viewport width with sensible margins while preserving a maximum around 580-680px.
2. Standardize result rows: icon, primary label, secondary context, shortcut/hint right-aligned. Secondary text truncates before shortcut text.
3. Ensure keyboard selection always scrolls into view.
4. Add section headers or grouping for commands vs tables/schemas when result types are mixed.
5. Keep empty state inside the same palette frame, not as a blank results area.

### 4.19 Component Gallery / design-system reference

**Current evidence**

- Gallery has a left category navigation and detail scroll region (`crates/app/src/component_gallery/component_gallery_view.rs:327-360`).
- It is the main existing user of `ResponsiveGrid` (`component_gallery_inputs.rs:112,465`; `component_gallery_surfaces.rs:191`; `component_gallery_feedback.rs:118,209,439`).
- Inherited audit found multiple specimens still fixed into narrow columns or overflowing the detail pane.

**Layout judgment**

The gallery is strategically important even if not end-user-facing. It should prove that components work in narrow panels, wide content and split panes. If specimens are fixed-width or non-responsive, feature authors learn the wrong lesson.

**Upgrade recommendations — Medium impact**

1. Make every specimen demonstrate at least compact/medium/wide behavior or explicitly state that the component is fixed-width by contract.
2. Add width controls to the gallery detail pane so responsive behavior is inspectable without resizing the whole app.
3. Update specimens whenever shared `FormGrid`, `ActionRow` or split-pane primitives are introduced.
4. Treat gallery failures as design-system regressions, not only gallery polish.

## 5. Recommended implementation sequence

This is an upgrade order, not a commitment to implement in this audit.

1. **Foundation first:** width contract, `FormGrid`, `ActionRow`, full-value/truncation pattern, split-pane policy.
2. **High-frequency correctness-of-scanning surfaces:** Shell/status bar, Explorer, Query Workbench, Result Grid, Table Data.
3. **Form-heavy workflows:** Connection dialog, Schema Workbench, Settings, Visual Query Builder.
4. **Safety-sensitive dense surfaces:** Agent confirmation, Security roles/RLS/audit, destructive/action rows.
5. **Secondary workflows:** Monitoring, Files/Git/Tasks, Compare, Diagram chrome, Tools hub.
6. **Design-system feedback loop:** Component Gallery updates and visual regression fixtures for compact/medium/wide layouts.

## 6. Suggested acceptance criteria for future layout work

For each upgraded feature:

- State the width tier behavior (`compact/medium/wide`) in the implementation notes.
- Verify at minimum useful sidebar width, default workbench width and wide monitor width.
- Verify empty/loading/error states, not only populated happy paths.
- Confirm no primary/destructive action is hidden or pushed out at the minimum supported width.
- Confirm truncated metadata has a full-value access path.
- Confirm forms align labels, controls, helper text and validation consistently.
- Confirm toolbars have explicit overflow priority.
- Confirm split panes preserve a useful primary surface before allocating space to inspectors/docks.
- Capture runtime screenshots in the sizes required by `AGENTS.md` when implementation occurs; this audit intentionally did not launch the app.

## 7. Priority matrix

| Priority | Features | Why |
|---|---|---|
| High | Shell/status bar, Explorer, Connection dialog, Query Workbench, Result grid, Table workspace, Schema Workbench, Visual Query Builder, Agent confirmation, Security, Settings | High frequency, form density, or safety/trust impact |
| Medium-high | Files/Git/Tasks, Schema/Data Compare | Important workflows with crowded narrow rows or wide-value access problems |
| Medium | Welcome, ER Diagram, Tools hub, Monitoring, Command Palette, Component Gallery | Useful polish/consistency gains; fewer safety-critical layout consequences |

## 8. Non-goals for this report

- No production-code fixes.
- No live visual claim: no screenshots or rendered measurements were collected.
- No exhaustive revalidation of every inherited P2 body.
- No GPUI migration assessment.
- No performance measurement.
- No accessibility certification; keyboard/contrast concerns are noted only where layout structure affects them.
