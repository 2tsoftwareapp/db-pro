# Performance limits and heavy-use practices

Measured on the pinned toolchain (see `rust-toolchain.toml`), macOS arm64,
debug-criterion profile. Reproduce with:

```bash
cargo bench -p db-pro-app --bench result_grid_benchmarks
cargo bench -p db-pro-infrastructure --bench sqlite_benchmarks
```

## Result grid

The grid is virtualized: only visible rows are materialized per frame and
`GridProjectionCache` prevents rebuilding the sorted/filtered projection
every frame.

| Operation | Scale | Measured |
|---|---|---|
| Projection, no filter/sort | 1,000,000 rows | ~3.5 ms |
| Sort, plain text column | 200,000 rows | ~4.8 ms |
| Sort, temporal text column | 200,000 rows | ~37 ms (values parse per comparison; this is why the projection cache exists — do not bypass it) |
| Filter + sort | 200,000 rows | ~6.8 ms |
| Materialize 100 visible rows | scroll window | ~31 ns |
| Selection lookup build | 200,000 rows × 4 cols | ~2.2 ms |

**Practical limit:** million-row result sets stay interactive because row
materialization is O(visible). The dominant cost shifts to (a) the initial
fetch/deserialize from the wire and (b) one-time projection work on
filter/sort changes, both of which stay under ~50 ms at 200k rows.
Temporal-typed sorts are ~8x the cost of plain text; avoid re-sorting large
results on every frame.

## Schema explorer / ER diagram

- Layout runs on a background worker thread (`layout_worker_loop`,
  `crates/ui/src/diagram/layout.rs`); the UI never blocks on graph layout.
- Hit-testing and neighbourhood lookups use `ErSpatialIndex`
  (`crates/ui/src/diagram/spatial.rs`), not O(nodes) scans.
- SQLite introspection benchmark: small schema ~61 µs, large schema ~1.1 ms.
  Hundreds of tables are well inside interactive range; the layout worker
  absorbs the residual cost off the render path.

## SQLite connector throughput

| Operation | Measured |
|---|---|
| connect + disconnect | ~313 µs |
| SELECT 10k rows | ~5.1 ms (~2.0 M rows/s) |
| SELECT 100k rows | ~49 ms (~2.0 M rows/s) |
| SELECT 5k JSON metadata rows | ~2.5 ms |
| SELECT 1k large-text rows | ~1.9 ms |
| EXPLAIN | ~40 µs |

Row materialization is linear at ~2 M rows/s — the query path is not the
bottleneck; downstream projection/render is (see above).

## Recommended practices for heavy use

- Prefer `LIMIT`/server-side filtering for ad-hoc exploration; the grid
  tolerates million-row results but fetch time and memory still scale
  linearly with row bytes.
- Keep the projection cache hot: changing filter text or sort direction is
  the expensive transition, scrolling is free.
- For schemas with hundreds of tables, let the ER layout worker finish its
  pass before judging responsiveness; the canvas stays interactive while it
  runs.
- Concurrent tabs share pooled connections per connection id — heavy
  parallel queries across many tabs are bounded by the pool, not by UI
  threads (see #633 for pool/cancellation specifics).

## Known bounds not yet benchmarked

- PostgreSQL/MySQL wire paths are not covered by these benches (sqlite only);
  expect driver + network overhead on top of the ~2 M rows/s materialization
  ceiling.
- Grid cell rendering with very wide text (>10 KB cells) is capped in the
  UI but not benchmarked here.
