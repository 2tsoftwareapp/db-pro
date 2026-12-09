# Capture manifest

Captured from the deterministic native UI using the release build with `--features capture` on 2026-12-08. The 1280×800 images are Retina output; macOS was temporarily switched to a supported 1920×1200 display mode for the larger captures, then restored to its original mode. The larger PNGs match the requested dimensions exactly.

| File | Surface | Theme | Requested logical size | PNG dimensions | Disposition |
|---|---|---|---:|---:|---|
| `ui-audit-diagram-dark-1280.png` | ER diagram | Dark | 1280×800 | 2560×1600 | Exact viewport; visually inspected |
| `ui-audit-diagram-light-1280.png` | ER diagram | Light | 1280×800 | 2560×1600 | Exact viewport; visually inspected |
| `ui-audit-diagram-dark-1440.png` | ER diagram | Dark | 1440×900 | 1440×900 | Exact viewport; visually inspected |
| `ui-audit-diagram-light-1440.png` | ER diagram | Light | 1440×900 | 1440×900 | Exact viewport; visually inspected |
| `ui-audit-diagram-dark-1920.png` | ER diagram | Dark | 1920×1080 | 1920×1080 | Exact viewport; visually inspected |
| `ui-audit-diagram-light-1920.png` | ER diagram | Light | 1920×1080 | 1920×1080 | Exact viewport; visually inspected |
| `ui-audit-destructive-dark-1280.png` | Query destructive confirmation fixture | Dark | 1280×800 | 2560×1600 | Layout inspected; fixture uses fixed sample target text |

Light-theme destructive confirmation and loading/error/empty state captures remain pending. These files are retained while the plan is in `RUNTIME_VERIFY` per `docs/ARTIFACT_POLICY.md` §5.
