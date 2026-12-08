# Verification

The focused implementation checks passed. Source changes are based on
`65d6adec0496c26c15c031cabeb80c4378d6b3b`. Lifecycle stays `RUNTIME_VERIFY`:
the host cannot provide the exact taller logical viewports requested by the UI
acceptance gate, and runtime captures use the seeded short schema `main`.

## Checks

| Check | Result |
|---|---|
| `cargo +1.100.1 test -p db-pro-ui metadata_text -- --test-threads=1` | PASS — 5 passed |
| `cargo +1.100.1 check -p db-pro-app` | PASS |
| `cargo +1.100.1 fmt --all -- --check` | PASS |
| `bash scripts/check-ui-architecture.sh` | PASS |
| `cargo +1.100.1 build --locked -p db-pro-native --features capture` | PASS |
| `cargo +1.100.1 build --release --locked -p db-pro-native` | PASS |

The new regression test failed against the previous implementation because a
short value reserved the entire configured width; it passes with measured-width
allocation.

## Provider matrix

| Provider | Impact | Evidence | Status |
|---|---|---|---|
| PostgreSQL | None; layout-only | N/A | Not affected |
| SQLite | None; layout-only | N/A | Not affected |

## Runtime evidence

Six Gallery captures were inspected in light/dark. The status bar shows the
seeded SQLite `main` schema, so the screenshot confirms the surrounding status
layout but not long-schema truncation. The focused `MetadataText` test verifies
bounded rendering and full-value tooltip behavior.

| Requested viewport | Captured PNG | Actual output | Result |
|---|---|---|---|
| 1280×800 | [Light](evidence/statusbar-1280x800-light.png), [Dark](evidence/statusbar-1280x800-dark.png) | 2560×1600 Retina = 1280×800 logical | Exact viewport inspected |
| 1440×900 | [Light](evidence/statusbar-1440x900-light.png), [Dark](evidence/statusbar-1440x900-dark.png) | 2880×1676 Retina = 1440×838 logical | Host-capped; exact-height gate pending |
| 1920×1080 | [Light](evidence/statusbar-1920x1080-light.png), [Dark](evidence/statusbar-1920x1080-dark.png) | 3840×1676 Retina = 1920×838 logical | Host-capped; exact-height gate pending |

The 1440 capture driver timed out after writing each PNG (`screenshot reply never
arrived; aborting frames=661`); both images were inspected and retained.
