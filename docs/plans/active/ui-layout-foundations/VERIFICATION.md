# Verification

Implementation is complete; lifecycle remains `RUNTIME_VERIFY`. The design is approved at `docs/superpowers/specs/2026-12-08-ui-layout-foundations-design.md`; the independent builder check reported no blocking questions. Baseline HEAD is `80b827ecdcdcbabf93783812e7d2f75fad45db7f`.

## Checks

| Check | Result |
|---|---|
| `cargo +1.100.1 test -p db-pro-ui -- --test-threads=1` | PASS — 826 passed, 0 failed, 0 ignored |
| `cargo +1.100.1 test -p db-pro-ui metadata_text -- --test-threads=1` | PASS — 4 passed |
| `cargo +1.100.1 check -p db-pro-app` | PASS |
| `bash scripts/check-ui-architecture.sh` | PASS |
| `cargo +1.100.1 fmt --all -- --check` | PASS |
| `cargo +1.100.1 build --release --locked -p db-pro-native` | PASS |

The native capture binary was built with `cargo +1.100.1 build --locked -p db-pro-native --features capture`. Six Gallery captures were collected and inspected in light/dark at the requested viewport settings. The host reports a 2560×1600 Retina display (1280×800 logical work area). Captures requested above 800 logical points high are clipped by the host work area: 1440 requests produced 2880×1676 PNGs and 1920 requests produced 3840×1676 PNGs. Thus the 1440×900 and 1920×1080 exact-height acceptance checks remain pending despite visual inspection of the available native frames. The 1440 capture driver timed out after writing the PNG; the inspected images are preserved below.

## Provider matrix

| Provider | Impact | Evidence | Status |
|---|---|---|---|
| PostgreSQL | None; layout-only | N/A | Not affected |
| SQLite | None; layout-only | N/A | Not affected |

## Runtime evidence

| Requested viewport | Theme | Captured PNG | Observed output |
|---|---|---|---|
| 1280×800 | Dark | [gallery-1280x800-dark.png](evidence/gallery-1280x800-dark.png) | 2560×1600 Retina; requested logical size achieved |
| 1280×800 | Light | [gallery-1280x800-light.png](evidence/gallery-1280x800-light.png) | 2560×1600 Retina; requested logical size achieved |
| 1440×900 | Dark | [gallery-1440x900-dark.png](evidence/gallery-1440x900-dark.png) | 2880×1676 Retina; actual height capped by host work area |
| 1440×900 | Light | [gallery-1440x900-light.png](evidence/gallery-1440x900-light.png) | 2880×1676 Retina; actual height capped by host work area |
| 1920×1080 | Dark | [gallery-1920x1080-dark.png](evidence/gallery-1920x1080-dark.png) | 3840×1676 Retina; actual height capped by host work area |
| 1920×1080 | Light | [gallery-1920x1080-light.png](evidence/gallery-1920x1080-light.png) | 3840×1676 Retina; actual height capped by host work area |

All six captures show the adaptive Gallery specimens, including helper/error and empty field states. Compact, medium and wide cards appear at the 1920 requested width. Exact-height evidence remains open for the last two requested viewports.
