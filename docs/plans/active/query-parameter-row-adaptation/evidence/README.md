# Query parameter panel captures

Captured from `db-pro-native` using `DB_PRO_CAPTURE_QUERY=1` and
`DB_PRO_CAPTURE_QUERY_PARAMETERS=1`.

| Requested logical size | Theme | PNG | Actual pixels | Observed logical size | Result |
|---|---|---|---:|---:|---|
| 1280×800 | Light | `query-parameters-1280x800-light.png` | 2560×1600 | 1280×800 | Controls visible above status bar |
| 1280×800 | Dark | `query-parameters-1280x800-dark.png` | 2560×1600 | 1280×800 | Controls visible above status bar |
| 1920×1080 | Light | `query-parameters-1920x1080-light.png` | 3840×1676 | 1920×838 | Host capped requested height; controls visible |
| 1920×1080 | Dark | `query-parameters-1920x1080-dark.png` | 3840×1676 | 1920×838 | Host capped requested height; controls visible |

Exact 1440×900 and 1920×1080 evidence is still required. The 1920 captures
must not be treated as exact-size acceptance evidence.
