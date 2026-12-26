# Findings — Roles and Privileges: effective grants + grant preflight

## What was built

- `EffectivePrivilege` domain type (`core::domain::user`): a table/schema/sequence
  privilege with a `PrivilegeSource` (`Direct`, `Inherited`, `Public`), the via-role
  for inherited grants, the grantor, and whether it carries `WITH GRANT OPTION`.
- `UserManager::list_effective_privileges` (Postgres): walks the full role-membership
  closure with a recursive CTE (`ancestor_roles`), joins it against
  `information_schema.role_table_grants` / `usage_privileges` (plus a literal
  `'PUBLIC'` branch), and keeps only the lowest-depth grant per (kind, schema,
  object, privilege) — direct (depth 0) wins over inherited, which wins over PUBLIC.
- `UserManager::grant_privilege` gained a `with_grant_option: bool` parameter,
  appending `WITH GRANT OPTION` to the generated `GRANT` statement when requested.
- GPUI Security panel: a new "Effective privileges" card above the existing direct
  "Privileges" list, rendering source tags (direct / inherited via `<role>` /
  PUBLIC), a grant-option badge, and the grantor. The existing grant form gained a
  "WITH GRANT OPTION" checkbox and now opens an in-panel preflight confirmation
  (same pattern as Drop Role / Revoke Membership / Revoke Privilege) showing the
  generated `GRANT ... ;` statement before executing it.

## Scope decisions

- Effective-privilege source breakdown (Direct/Inherited/PUBLIC) is computed for
  **table, schema and sequence** privileges only. Database-level privileges
  (CONNECT/TEMPORARY/CREATE on the database) are left in the existing flat
  "Privileges" list, unchanged: `has_database_privilege()` already resolves
  effective access transparently for those and PUBLIC cannot be passed to it as a
  role name, so there is no clean way to get the same Direct/Inherited/PUBLIC
  breakdown without a different, more invasive query shape. This is called out in
  the UI itself ("Table and schema/sequence privileges only; database-level
  grants are listed below.").
- The role-membership walk is a full transitive closure of `pg_auth_members`
  (depth-capped at 16) and does **not** model PostgreSQL's per-membership
  `INHERIT`/`NOINHERIT` flag (`rolinherit` pre-PG16, `WITH INHERIT FALSE` as of
  PG16). A role granted membership `WITH INHERIT FALSE` will still show the
  parent's grants as "inherited" here, which over-reports effective access for
  that edge case. Documented in code (`ANCESTOR_GRANTS_CTE` doc comment) and here
  as a known, accepted limitation — fully modeling it would need per-edge
  `admin_option`/`inherit_option` columns (`pg_auth_members.inherit_option`, PG16+)
  threaded through the recursive CTE and is left for a follow-up if it matters in
  practice.
- The grant preflight is implemented as an extension of the existing in-panel
  `SecurityConfirmation` idiom rather than a new screen, since it is a
  confirm-before-mutate step on an already-open panel, not a new workflow surface.
  Unlike the other confirmations (Drop Role, Revoke, etc.) it is **not**
  destructive, so the confirm button is styled primary (blue) instead of danger
  (red), matching the Stitch mock.

## Bug found and fixed during runtime verification

Live-testing against a real PostgreSQL 16 instance (role hierarchy
`qa_readonly` ∈ `qa_reporting_base` ∈ `qa_audit_readers`, tables
`orders`/`customers`/`order_items`, a `GRANT SELECT ... TO PUBLIC` on
`order_items`) showed the Effective Privileges card flooded with dozens of
`PUBLIC`-sourced rows for `information_schema.*` views (`collations`,
`column_column_usage`, etc.). This is technically correct — PostgreSQL really
does grant `SELECT` on those views to `PUBLIC` by default — but it drowned out
the actual application-table grants the screen exists to show.

Root cause: `ancestor_table_grants`/`ancestor_usage_grants` had no schema
filter, unlike the rest of the app's introspection code
(`infrastructure::postgres::introspect`). Fixed by adding
`user_schema_filter()`, reusing the exact system-schema exclusion already used
there (`schema_name NOT IN ('pg_catalog', 'information_schema', 'pg_toast')
AND schema_name !~ '^pg_(toast_)?temp'`), applied to both the ancestor-join and
the PUBLIC branch of both queries. Re-verified live: the card now shows only
`public.orders` (direct), `public.customers` (inherited via
`qa_reporting_base`), `public.order_items` (inherited via `qa_audit_readers`) —
see `screenshots/02-effective-privileges.png`.

## Not checked at runtime

- macOS, Windows, SQLite/MySQL/SQL Server/Oracle connections (this feature is
  Postgres-only, matching the rest of the Security panel's privilege/membership
  management).
- Role hierarchies deeper than 3 levels, or diamond-shaped membership graphs
  (the recursive CTE's depth cap and dedup-by-lowest-depth logic are unit
  tested, but not exercised live beyond the 3-level chain above).
- Revoking a grant that was made `WITH GRANT OPTION` and confirming downstream
  grants it enabled are cascaded/restricted correctly — out of scope for this
  screen (the existing Revoke flow is unchanged).
