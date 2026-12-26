# GPUI ER diagram: filters, structured lists and relationship inspector

State: REVIEW
Branch: `claude/er-diagram-screen-11-1798223194`

## Goal
Screen 11 of 22 in the Stitch migration (screen 32): the ER diagram already has a canvas, zoom, minimap
and a saved layout. This change adds the remaining pieces from the Stitch mockup — a filter box, a
structured "Relationships" / "Entities" alternative to the visual canvas, and a Relationship Inspector
panel for the selected foreign key.

## Baseline (`015de39d`)
`schema_diagram_view.rs` drew the canvas and a flat, unfilterable list of relationship sentences
(`relations.rs`). There was no way to filter the diagram's scope, no tabular alternative to the canvas for
screen readers or quick scanning, and no detail view for a single foreign key's `ON UPDATE`/`ON DELETE`
rules — those fields were not even in the protocol layer that the diagram consumes.

## Scope
1. **Filter bar** (`schema_diagram_view.rs::render_diagram_filter_bar`): a text box that filters the
   diagram's current scope (the focused table plus its neighbors) by table name, schema, column name, or
   constraint name. A "Clear" button appears once a filter is typed.
2. **Structured list** (`structured_list.rs`): a `Relationships (n)` / `Entities (n)` tab bar under the
   canvas, each a small table. "Relationships" lists the constraint name, source (FK) and target (PK)
   columns, and the computed cardinality. "Entities" lists each table's primary key and foreign keys.
   Clicking a relationship row selects it.
3. **Relationship Inspector** (`inspector.rs`): a right-docked panel, shown when a relationship is
   selected, with the constraint name, a plain-language sentence, both endpoints' schema-qualified
   columns, and the `ON UPDATE` / `ON DELETE` rules the provider reported.
4. **Protocol plumbing**: `ForeignKey.on_update` / `on_delete` already existed in the core domain model and
   in every provider's introspection (`crates/infrastructure/src/*/introspect.rs`), but were dropped
   before reaching the UI. Added `on_update` / `on_delete` to `ForeignKeySummary` (runtime) and
   `UiSchemaForeignKey` (protocol), and threaded them through `translate_evt::map_foreign_key` and the
   diagram's own `RelationEdge`.
5. **Capture harness**: two new states, `er_diagram_inspector` (opens the diagram and selects the first
   relationship) and `er_diagram_entities` (switches the structured list to its Entities tab), so these
   two views can be captured the same way the existing `er_diagram` state is.

## Decisions
- The structured list stays scoped to the same focused-table-plus-neighbors window the canvas already
  draws (capped at 4 neighbors / 6 edges), instead of building a second, separately-paginated full-schema
  listing. The two views always agree on what "the diagram" currently shows.
- Cardinality is computed, not stored: `1 : 1` when the source FK's columns are exactly the source
  table's primary key, `N : 1` otherwise. This needs no new protocol field.
- An empty `on_update` / `on_delete` string (a provider that did not report a rule) is shown as
  "Not reported" rather than a blank line.
- The flat relationship list (`relations.rs`) is removed; the new structured list fully replaces it
  without the two surfaces coexisting.

## Non-goals
A full, unscoped schema-wide ER browser (all tables regardless of the focused table); editing foreign keys
from the inspector (this screen stays read-only, per the Stitch mockup's "Read-only · Non-destructive"
badge); filtering by relationship *type* (all relationships here are foreign keys).

## Provider matrix

| Provider | `ON UPDATE` / `ON DELETE` reported | Constraint name |
|---|---|---|
| PostgreSQL | yes (introspected) | real constraint name |
| SQLite | yes (`PRAGMA foreign_key_list`, defaults to `NO ACTION`) | synthesized (`<table>_fk_<id>`); SQLite has no named FK constraints |
| MySQL, SQL Server, Oracle | implemented in `ForeignKey`, not exercised by this change | real constraint name |

An empty string from any provider falls back to "Not reported" in the inspector, so a provider that does
not populate the field degrades gracefully instead of showing a blank value.
