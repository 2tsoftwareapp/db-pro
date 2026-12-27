# Plan: meta.db backup and integrity check (#657)

State: RUNTIME_VERIFY

- Before SQLite is written to at startup: `PRAGMA quick_check`; a damaged file is an error.
- Before a migration: `VACUUM INTO backups/meta-<time>-v<version>.db`, newest 5 kept.
- Desktop startup offers to restore the latest backup; the damaged file is renamed, not removed.

Out of scope: history retention pruning and `VACUUM` of `meta.db`. Pruning deletes user data, so
the retention limit needs an owner decision.
