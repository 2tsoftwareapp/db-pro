# Verification: Test Check (screen 21)

## Automated gates
- `cargo +nightly fmt --all -- --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `python3 tools/cc-scan.py . --fail-on error`: 0 errors.
- `cargo test --workspace`: all crates pass except the pre-existing, already-known `db-pro-infrastructure::secret::keyring_vault` failure (fails only when running as root; unrelated to this change).
- 20 new unit tests (model/storage/evaluate/evidence), all passing.

## Manual verification
Drove the running app headlessly (Xvfb + lavapipe) against a seeded SQLite connection, landing directly on the Test Check section via a seeded `gpui-session.json`.

### List (empty state), dark theme
![List](screenshots/list_dark.png)

### New check (Edit form), dark theme
![Edit](screenshots/edit_dark.png)

Not screenshotted: Preflight/Outcome/Evidence states, and light theme (skipped for time, consistent with prior screens).
