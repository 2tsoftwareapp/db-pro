# Roles & Privileges — effective privileges and grant preflight (screen 18)

Stitch reference: screens 70 (Roles & Privileges) and 71 (Grant Privileges — Preflight).

## Gap (from SCREENS.md row 18)

The app already has role/membership/privilege management and RLS
(`crates/gpui-app/src/security/*`). Missing:

1. **Effective privileges and inheritance source** — the current "Privileges"
   list only shows grants made directly to the selected role. It does not
   show privileges the role gets through role membership, nor PostgreSQL's
   `PUBLIC` defaults, and does not say which of the three a grant came from.
2. **A preflight screen before Grant** — `Grant privilege` currently executes
   immediately. Stitch 71 shows a dedicated step: target summary, generated
   SQL, and an explicit "Execute Grant" action.

## Scope

- PostgreSQL only (existing `supports_security()` gate).
- Effective privileges cover table and schema/sequence grants (the kinds
  `information_schema.role_table_grants` / `role_usage_grants` can attribute
  to a `grantee`, including the literal pseudo-grantee `'PUBLIC'`).
  Database-level privileges keep the existing `has_database_privilege`-based
  listing (already effective, not broken out by source — documented limit).
- Inheritance is computed as full transitive role-membership closure via a
  recursive CTE on `pg_auth_members`, independent of `rolinherit`/PG16
  `INHERIT` membership option — documented as a known limitation (matches the
  project's existing practice of flagging gaps instead of modelling every
  Postgres role-inheritance edge case).
- `WITH GRANT OPTION` becomes a real, wired checkbox (`grant_privilege` grows
  a `with_grant_option: bool`).
- The preflight is an in-panel confirmation card (reusing the existing
  `SecurityConfirmation` pattern, same idiom as screen 17's signal preflight),
  not a separate screen/route — this app has one workspace panel per
  connection tool, not page navigation.

## Plumbing (mirrors `ListPrivileges`/`GrantPrivilege` end to end)

`core::domain::user` → `core::ports::UserManager` → `infrastructure::postgres::PostgresUserManager`
→ `core::application::UserService` → `runtime::api` → `runtime::worker::protocol`
(`RuntimeCommand`/`RuntimeEvent`) → `runtime::worker::security` → `protocol::runtime_protocol`
(`UiCommand`/`UiEvent`) → `ui-adapter::translate::{translate_cmd,translate_evt}` →
`gpui-app::security`.

New command/event pair: `ListEffectivePrivileges` / `EffectivePrivilegesLoaded`.
Changed: `GrantPrivilege` gains `with_grant_option: bool` (all 8 call sites).

## UI

- New "Effective privileges" card under the existing "Privileges" card:
  Source tag (`Direct` / `Inherited · via <role>` / `PUBLIC`), grantor,
  grant-option badge.
- Grant form gets a `WITH GRANT OPTION` checkbox.
- Grant preflight: clicking "Grant privilege" opens a confirmation card with
  the generated SQL text and an "Execute grant" button, instead of granting
  immediately.
