# DB Pro

A native desktop Database IDE built entirely in Rust, using [GPUI Kit](https://gpui.rs) for
rendering. There is no WebView, no Node runtime, and no web build. The shipped binary is
`db-pro-gpui`.

DB Pro focuses on the core desktop database workflow: connect, explore, open resources, write
SQL, inspect results, edit table data safely, and keep workspace context across tabs — across
multiple database engines.

## Supported databases

The connection layer (`db-pro-protocol::UiDriver`, `db-pro-infrastructure`) supports:

- **PostgreSQL**
- **SQLite**
- **MySQL**
- **SQL Server**
- **Oracle**
- **MongoDB**

PostgreSQL, SQLite and MongoDB have the deepest runtime verification; see
[`docs/plans/STATUS.md`](docs/plans/STATUS.md) for the live, per-feature verification status of
every driver and screen — it is the canonical source of truth and is kept more current than this
file.

## Features

Built on the GPUI shell (icon rail, title bar, status bar), the app ships the following
workspace screens:

- **Database source catalog** — searchable list of drivers to start a new connection, with
  keyboard navigation (Up/Down/Enter) over the filtered list.
- **Connection Explorer** — schema/table/view/sequence/index tree, per-object context menus,
  confirmed truncate and drop.
- **Query Editor** — per-statement run and explain, paged results, query plan and error panes.
- **Data Grid** — WHERE/ORDER BY boxes, column picker, row Inspector, pending-change review and
  three-way conflict comparison before committing edits.
- **Bulk edit & AI Fill** — row checkboxes, bulk insert/update/delete, AI-assisted fill
  suggestions with a review step before anything is written.
- **DDL Viewer** — stored or reconstructed DDL, reload, and an object summary with links to
  related tables.
- **Query History** — searchable history with full SQL and run details; insert or open without
  re-running.
- **Export** — row-scoped export with preview, progress and cancellation, without a hard row cap.
- **Transaction & connection recovery** — surfaces transaction errors and disconnects with a
  guided recovery/rollback flow.
- **ER Diagram** — schema-level canvas with filters, a structured Relationships/Entities list,
  and a Relationship Inspector (`ON UPDATE`/`ON DELETE`).
- **CSV Import wizard** — source → column mapping → review → write-confirm → completion flow.
- **View & materialized view editor** — dedicated editor for views and materialized views.
- **Schema Compare** — scope toggles and a structured diff between two schemas/connections.
- **Visual Query Builder** — tick-column selection, reorder, combinators and typed parameter
  placeholders, with a review-before-run step.
- **Functions & Procedures** — browse routines, and a run/call dialog with typed arguments.
- **Sessions & Locks** — live session/lock monitoring with filters and blocking-chain
  visualization, plus a preflight check before killing a session.
- **Roles & Privileges** — effective-privilege breakdown (direct/inherited/`PUBLIC`) via a
  recursive role closure, with a grant preflight.
- **Natural-language-to-SQL** — turns a plain-language request into a reviewable SQL draft.
- **Result Snapshot & Compare** — capture a result set as a snapshot and diff it against a later
  run.
- **Test Check** — named, reusable SQL assertion checks with typed parameters, for verifying data
  invariants.

Everything above exists in the shipping code (`crates/gpui-app`); see
[`docs/plans/STATUS.md`](docs/plans/STATUS.md) for which screens/providers are still
`REVIEW`/`RUNTIME_VERIFY` rather than fully `COMPLETED`.

## Architecture

```text
┌──────────────────────────────────────────────────────┐
│  GPUI UI (db-pro-gpui), no WebView                   │
│  shell · workspace screens · dialogs · grid · editor  │
├──────────────────────────────────────────────────────┤
│  Typed UI protocol (db-pro-protocol)                 │
│  UiCommand / UiEvent task bridge                     │
├──────────────────────────────────────────────────────┤
│  Runtime worker (db-pro-runtime)                     │
│  bootstrap · registries · service wiring · cancel    │
├──────────────────────────────────────────────────────┤
│  Application / Domain Layer (db-pro-core)            │
│  query · schema · connection · execution · safety    │
├──────────────────────────────────────────────────────┤
│  Ports / Infrastructure (db-pro-infrastructure)      │
│  PostgreSQL · SQLite · MySQL · SQL Server · Oracle ·  │
│  MongoDB · secrets · metadata · SSH                  │
└──────────────────────────────────────────────────────┘
```

The UI never calls a database driver directly. Every user intent becomes a typed `UiCommand`
handled off the UI thread by the runtime worker, which replies with `UiEvent`s the UI applies.

| Crate | Path | Responsibility |
|---|---|---|
| `db-pro-core` | `crates/core` | Domain types, application services, port traits |
| `db-pro-infrastructure` | `crates/infrastructure` | PostgreSQL, SQLite, MySQL, SQL Server, Oracle, MongoDB, secrets, metadata, SSH plumbing |
| `db-pro-runtime` | `crates/runtime` | Bootstrap, service wiring, worker/event bridge, cancellation |
| `db-pro-protocol` | `crates/protocol` | Typed `UiCommand`/`UiEvent` runtime protocol shared by the UI and runtime |
| `db-pro-design-tokens` | `crates/design-tokens` | Shared design tokens (spacing, color, typography) |
| `db-pro-ui-adapter` | `crates/ui-adapter` | Glue between the runtime protocol and the GPUI shell |
| `db-pro-gpui` | `crates/gpui-app` | The shipped desktop binary (GPUI Kit) |

**Tech stack:** Pure Rust, [GPUI Kit](https://gpui.rs) for native rendering, `sqlx`
(PostgreSQL/MySQL/SQLite), `tiberius` (SQL Server), `oracle-rs` (Oracle), a MongoDB driver,
`rusqlite`, OS keyring-backed secret storage; CI on macOS/Windows/Linux.

## Development

### Prerequisites

- Rust toolchain from `rust-toolchain.toml` (read automatically by the Makefile)
- GNU Make, a POSIX shell, and `rustup` (Windows: run Make in Git Bash/MSYS2 with the MSVC
  toolchain)
- Native windowing/GPU development headers
  - macOS: Xcode command line tools
  - Linux: `libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev`; a D-Bus Secret Service
    provider (gnome-keyring/KWallet) at runtime for credential storage
  - Windows: MSVC build tools

No Node.js, pnpm, or WebView runtime is required.

### Run the app

```bash
git clone https://github.com/2tsoftwareapp/db-pro.git
cd db-pro
make help
make setup
make doctor
make run
```

| Command | Purpose |
|---|---|
| `make` / `make help` | List commands and usage |
| `make build` | Build the dev binary |
| `make release` | Build the optimized release binary |
| `make run ARGS="--help"` | Build and run, passing app flags |
| `make run-release` | Build and run the release binary |
| `make doctor` | Check the compiler and Cargo output directory |
| `make check` / `make lint` / `make test` | Check the workspace with the pinned toolchain |
| `make fmt` / `make fmt-check` | Format, or check formatting, with nightly rustfmt |
| `make verify` | Run `fmt-check`, `check`, `lint`, and `test` in sequence |

Run Make from the repo root; from elsewhere use `make -C /path/to/db-pro <target>`.

### Quality gates

```bash
make verify
```

PostgreSQL/MySQL/SQL Server/Oracle/MongoDB integration tests are `#[ignore]`d by default and
require a live connection string; run them explicitly with
`cargo test -p db-pro-infrastructure --test <name> -- --ignored`.

## Governance / license

The project source is governed by the [MIT License](LICENSE). All workspace packages declare
`license = "MIT"` through the root `Cargo.toml`. Third-party material keeps its own terms; see
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) if present.

## Repository structure

```text
crates/                     Rust workspace
  core/                      Domain, application services, ports
  infrastructure/            Database drivers, secrets, metadata
  runtime/                   Bootstrap, worker/event bridge, agent execution
  protocol/                  Typed UiCommand/UiEvent runtime protocol
  design-tokens/             Shared design tokens
  ui-adapter/                Runtime-protocol-to-GPUI glue
  gpui-app/                  db-pro-gpui binary and workspace screens
docs/
  plans/                     Feature plans, STATUS.md (canonical live status), active/completed work
  design/                    Design references and Stitch exports
  release/                   Release qualification and evidence
scripts/release/             Release packaging scripts
fixtures/                    Database test fixtures
.github/workflows/           CI and release pipelines
```
