# MongoDB provider

**State:** RUNTIME_VERIFY

Goal and scope: implement the approved [design](../../../superpowers/specs/2026-12-10-mongodb-provider-design.md) through core, infrastructure, runtime and native UIs. The [implementation plan](../../../superpowers/plans/2026-12-10-mongodb-provider.md) orders the work.

Acceptance: standard/SRV URI connection, database/collection browse, BSON-safe find/filter/aggregate, and confirmed top-level single-document edit with conflict detection. PostgreSQL/SQLite behavior and SQL contracts stay stable. Insert/delete, nested edit, bulk writes and SQL translation are excluded.

Completion requires independent live MongoDB and UI evidence; until then state remains active.
