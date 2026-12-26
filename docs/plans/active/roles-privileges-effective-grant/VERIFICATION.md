# Verification — Roles and Privileges: effective grants + grant preflight

## Gates

| Gate | Command | Result |
|---|---|---|
| Format | `cargo +nightly fmt --all -- --check` | Clean, no diff |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | Clean, 0 warnings |
| Tests | `cargo test --workspace --no-fail-fast` | All green except one known, pre-existing, environment-only failure (see below) |
| Clean-code scan | `python3 tools/cc-scan.py . --fail-on error` | Exit 0 (new findings: none; only pre-existing warnings elsewhere in the workspace) |

Known failure, not a regression: `db-pro-infrastructure::secret::keyring_vault::tests::delete_secret_reports_a_store_that_could_not_delete` fails whenever the suite runs as root (it needs a read-only directory it cannot construct as root in this container). Documented repeatedly across prior screens (4, 17, etc.); unrelated to this change. 299 other `db-pro-infrastructure` tests pass, including the 9 added for this screen (`user_manager` merge/grant-option logic).

## Runtime verification

Drove the real `db-pro-gpui` debug binary under Xvfb (`:77`, 1440x900x24, lavapipe/`LIBGL_ALWAYS_SOFTWARE`) against a live local PostgreSQL 16 instance, database `screen18`, with:

- Roles: `qa_maintainer` (LOGIN), `qa_reporting_base` (NOLOGIN), `qa_audit_readers` (NOLOGIN), `qa_readonly` (LOGIN).
- Membership: `qa_readonly` ∈ `qa_reporting_base` ∈ `qa_audit_readers`.
- Tables: `public.orders`, `public.customers`, `public.order_items`.
- Grants: `SELECT` on `orders` → `qa_readonly` (direct); `SELECT` on `customers` → `qa_reporting_base` (inherited through membership); `SELECT` on `order_items` → `qa_audit_readers` (inherited) and also → `PUBLIC`.

Verified end to end:

1. Security panel loads roles via "Refresh roles"; selecting `qa_readonly` loads memberships, direct privileges, and the new effective privileges in parallel. (`screenshots/01-roles-list.png`)
2. Effective Privileges card correctly shows, for `qa_readonly`: `public.orders` tagged **direct**; `public.customers` tagged **inherited · via qa_reporting_base**; `public.order_items` tagged **inherited · via qa_audit_readers** (correctly preferring the inherited grant over the weaker PUBLIC one, per the documented priority) — all with `granted by postgres`. (`screenshots/02-effective-privileges.png`)
3. Grant form: schema/object/privilege inputs plus the new "WITH GRANT OPTION" checkbox and "Review grant…" button render correctly. (`screenshots/03-grant-privilege-form.png`)
4. Filling schema `public`, object `customers`, privilege `SELECT`, checking "WITH GRANT OPTION", and clicking "Review grant…" opens the preflight card with the exact generated statement `GRANT SELECT ON TABLE public.customers TO qa_readonly WITH GRANT OPTION;`, a note about SQLSTATE 42501 / server authority, and a primary-styled (non-destructive) "Execute grant" button. (`screenshots/04-grant-preflight.png`)
5. Clicking "Execute grant" ran the real `GRANT` against PostgreSQL, showed a "grant privilege completed." toast, and both lists refreshed: Effective Privileges now shows `public.customers` as **direct** (the new direct grant correctly takes priority over the prior inherited one), and the flat Privileges list gained the new `public.customers · SELECT` row. (`screenshots/05-grant-executed.png`)

A real bug was found and fixed during this verification pass: the initial implementation had no schema filter on the ancestor-grant queries, so PostgreSQL's default `PUBLIC` grants on `information_schema.*` views flooded the Effective Privileges card for every role. Fixed with `user_schema_filter()` (reusing the existing `introspect.rs` system-schema exclusion) applied to both query branches; re-verified live as described above. See `FINDINGS.md` for detail.

## Known limitations (by design, documented in code and FINDINGS.md)

- Effective-privilege source breakdown covers table/schema/sequence only; database-level privileges (CONNECT/TEMPORARY/CREATE) remain in the existing flat list.
- Role-membership inheritance walk ignores the `INHERIT`/`NOINHERIT` per-membership flag; it always treats every ancestor's grants as available.

## Not checked at runtime

- macOS, Windows (headless Linux/Xvfb only, consistent with every prior screen in this series).
- SQLite/MySQL/SQL Server/Oracle — this feature is Postgres-only, matching the rest of the Security panel.
- Light-mode theme and the 1280x800/1920x1080 breakpoints (screenshots were captured dark-mode-only at 1440x900, same honestly-documented gap as screen 17).
