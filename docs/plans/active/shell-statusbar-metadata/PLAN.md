# Shell Status Bar Metadata

State: RUNTIME_VERIFY.

## Evidence

The layout audit records that the status bar renders connection, database and
schema identity in one horizontal row, while schema has no width cap
(`docs/ui-audit/2026-12-07-layout-upgrade-audit/LAYOUT_UPGRADE_RECOMMENDATIONS.md`,
§4.1). Source baseline: `64d7177b` (`crates/app/src/shell/chrome/shell_statusbar_view.rs`).

## Goal

Keep long schema names from consuming the status bar's right-side editor/output
status space, while preserving access to the full value.

## Scope

- Use the shared `MetadataText` component for the schema segment with a bounded
  width and full-value tooltip.
- Make `MetadataText` allocate only the displayed text width, up to its configured
  maximum, so short values do not create empty status-bar space.
- Add focused component coverage and capture the status bar in the native Gallery
  runtime at the available target sizes/themes.

## Non-goals

- Redesign topbar zones or change status-bar ordering.
- Change connection/database truncation behavior, database state or persistence.
- Migrate other audited surfaces in this slice.

## Acceptance

- Long schema values are visually truncated within the configured bound and keep
  their full-value tooltip.
- Short metadata does not reserve its configured maximum width.
- Existing UI architecture and Rust checks pass; runtime evidence is recorded.
- Exact viewport evidence unavailable on this host remains an explicit open gate.

## Provider impact

PostgreSQL: not affected. SQLite: not affected. This is presentation-only.
