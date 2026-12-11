# MongoDB provider verification

State: `RUNTIME_VERIFY`. The implementation is in the worktree; this is not a completion claim.

| Provider | Contract / regression | Live evidence |
|---|---|---|
| PostgreSQL | `cargo test --workspace -q` passed; live integration cases requiring a fixture were ignored | No PostgreSQL fixture run for this change |
| SQLite | `cargo test --workspace -q` passed | Native sample SQLite used during form captures; no dedicated database regression run |
| MongoDB | Core, adapter, service and UI tests | `mongodb://` Docker MongoDB 8.0: connect, list, find, aggregate, BSON Int64, confirmed single-field update, stale-write conflict, read-only rejection, CompositeConnector routing, and username/password with `authSource=admin` — 2/2 live tests passed |

## Commands run

- `DB_PRO_TEST_MONGODB_URI=mongodb://127.0.0.1:62070 DB_PRO_TEST_MONGODB_ADMIN_URI=mongodb://127.0.0.1:62070 cargo +1.100.1 test -p db-pro-infrastructure --test mongodb_live -q` — 2 passed, 0 failed.
- `cargo +1.100.1 check --workspace --all-targets -q` — passed on the final source tree.
- `cargo +1.100.1 clippy --workspace --all-targets -- -D warnings` — failed on inherited `manual_div_ceil` in `crates/ui/src/components/metadata_text/ui.rs`; rerun with `-A clippy::manual-div-ceil` then failed on inherited `obfuscated_if_else` in `crates/app/src/agent/agent_actions.rs`.
- `cargo +1.100.1 clippy --workspace --all-targets -- -D warnings -A clippy::manual-div-ceil -A clippy::obfuscated-if-else` — passed on the final source tree.
- `python3 tools/cc-scan.py crates/app/src/document_workbench_view.rs crates/gpui-app/src/mongodb_workbench.rs --fail-on error` — 0 errors, 13 warnings after splitting oversized render functions.
- `bash .skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` — not run: script path does not exist in this checkout.
- `git diff --check` — passed before final plan edits; rerun pending.
- `cargo +1.100.1 test --workspace -q` — passed, exit 0; relevant groups included 829/829 app, 830/830 core, 258/258 infrastructure unit (9 ignored), and 2/2 MongoDB live when fixture variables were set separately.
- `cargo +nightly fmt --all -- --check` — passed.
- `cargo +1.100.1 build --release --locked -p db-pro-native -q` — passed.

## Native egui visual evidence

Capture feature build passed. Form normal state inspected in Light and Dark at 1280×800, 1440×900 and 1920×1080 logical points. Pending and error states inspected at 1280×800 in both themes. Images are in `/tmp/dbpro_mongodb_form_{light,dark}_{1280,1440,1920}.png` and `/tmp/dbpro_mongodb_{pending,error}_{light,dark}_1280.png`. The form is aligned, readable and free of clipping in those captures.

GPUI form captured and inspected in Light and Dark at 1280×800, 1440×900 and 1920×1080 logical points. Visual review found a PostgreSQL placeholder and overlong URI hint; both were corrected and recaptured. Images are in `/tmp/dbpro_gpui_mongodb_form_{light,dark}_{1280,1440,1920}.png`.

## Pending gates

- Live `mongodb+srv://` DNS/cluster fixture, including Atlas TLS and auth options.
- egui and GPUI document workbench visual evidence at required sizes and states.
- Independent review and provider-specific PostgreSQL/SQLite runtime checks.

No provider-specific PostgreSQL or SQLite runtime claim is inferred from MongoDB tests.
