# Resource lifecycle guards (#659)

State: RUNTIME_VERIFY

## Scope
- Idle reaper in the desktop shell: closes the server session and SSH tunnel, keeps the workspace.
- Per-tab byte budget for retained result rows (rows past it are dropped, with a warning).
- Both configurable in Settings.

## Why the shell and not the runtime worker
Only the shell knows about open transactions, running exports and unsaved edits.

## Out of scope
Worker heartbeat/watchdog and clean restart, disk spill. Neither is in the acceptance criteria.
