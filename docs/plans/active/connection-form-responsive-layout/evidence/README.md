# Connection form runtime captures

All images were captured from the native app using the deterministic connection
fixtures built from source commit `cdc61721807441aff400ccadeca2aa9f89f4ca9f`.
Retina output is 2× the logical viewport size.

| Requested logical viewport | Theme / state | Image | Actual output | Capture result |
|---|---|---|---|---|
| 480×800 | Dark, PostgreSQL normal | `connection-480x800-dark-normal.png` | 960×1600 px | Exact; one-column fields inspected |
| 480×800 | Light, PostgreSQL normal | `connection-480x800-light-normal.png` | 960×1600 px | Exact; one-column fields inspected |
| 480×800 | Dark, SQLite normal | `connection-sqlite-480x800-dark.png` | 960×1600 px | Exact; Browse visible under path |
| 480×800 | Light, SQLite normal | `connection-sqlite-480x800-light.png` | 960×1600 px | Exact; Browse visible under path |
| 1280×800 | Dark, normal | `connection-1280x800-dark-normal.png` | 2560×1600 px | Exact |
| 1280×800 | Light, normal | `connection-1280x800-light-normal.png` | 2560×1600 px | Exact |
| 1280×800 | Dark, error | `connection-1280x800-dark-error.png` | 2560×1600 px | Exact; field errors and footer visible |
| 1280×800 | Light, error | `connection-1280x800-light-error.png` | 2560×1600 px | Exact; field errors and footer visible |
| 1280×800 | Dark, loading/test pending | `connection-1280x800-dark-loading.png` | 2560×1600 px | Exact |
| 1280×800 | Light, loading/test pending | `connection-1280x800-light-loading.png` | 2560×1600 px | Exact |
| 1440×900 | Dark, normal | `connection-1440x900-dark-normal.png` | 2880×1676 px (1440×838 logical) | Host-capped; PNG inspected; capture exited 1 after screenshot reply timeout |
| 1440×900 | Light, normal | — | — | Capture not produced |
| 1920×1080 | Dark, normal | `connection-1920x1080-dark-normal.png` | 3840×1676 px (1920×838 logical) | Host-capped; PNG inspected |
| 1920×1080 | Light, normal | `connection-1920x1080-light-normal.png` | 3840×1676 px (1920×838 logical) | Host-capped |

The exact 1440×900 and 1920×1080 viewport gates remain open. Host-capped PNGs
are retained as visual evidence only and do not satisfy those gates.
