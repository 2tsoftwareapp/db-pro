# DB Pro

A native desktop Database IDE for PostgreSQL and SQLite, built entirely in Rust with an `egui`/`eframe`
UI. There is no WebView, no Node runtime, and no web build. The shipped binary is
`db-pro-native`.

DB Pro focuses on the core desktop database workflow: connect, explore, open resources, write
SQL, inspect results, edit table data safely, and keep workspace context across tabs.

## Current status

**0.1.0 Release Candidate — not yet release-signed-off.**

- Internal / private release-candidate qualification: **YES**
- Public distribution: **NO** — MIT is selected, but packaged GUI/runtime and
  cross-platform evidence are still incomplete (see [Governance](#governance--license)
  and [release readiness](#release-readiness))

Candidate SHA `85a7fa3cc0a84c56ac2a5049ce08130db06e0a20`. Exact-HEAD quality
gates are green on the pinned toolchain (rustc 1.95.0) with `cargo test --workspace` = 815 passed /
0 failed / 19 ignored, and the **final release run `34860902181` ran green end to end** for this
SHA: all three platforms built and packaged, and the three archives + `SHA256SUMS.txt` were
independently re-hashed (macOS ARM64 10,045,965 B; Windows x86_64 10,076,835 B; Linux x86_64
15,168,133 B — full values in
[`docs/release/0.1.0-readiness.md`](docs/release/0.1.0-readiness.md)). Windows and Linux are
therefore `BUILD_VERIFIED` but remain `RUNTIME_UNVERIFIED` — no Windows/Linux host exists here.
Runtime smoke of the candidate is not
complete (V01-01/02/04/05 `EVIDENCE_GAP`, V01-03 `PARTIAL`, manual smoke 0/165), and no window has
been rendered or interacted with on a packaged build — the interactive install smoke is
`NOT VERIFIED` (`docs/release/evidence/v01-06/14-install-smoke.txt` §7.7).

See:
- [`docs/release/0.1.0-release-notes.md`](docs/release/0.1.0-release-notes.md)
- [`docs/release/0.1.0-readiness.md`](docs/release/0.1.0-readiness.md)
- [`docs/release/0.1.0-handoff.md`](docs/release/0.1.0-handoff.md)
- [`docs/plans/project/07-current-status.md`](docs/plans/project/07-current-status.md)

## Available now (0.1.0)

Everything in this section exists in the shipping code. Items marked *(Preview)* are labelled
as such in the UI.

- **Native application** — single Rust binary (`eframe`/`egui`), fonts compiled in, SQLite
  bundled, no runtime asset downloads.
- **PostgreSQL and SQLite** — connect, test, connect/disconnect/reconnect, edit, delete;
  credentials in the OS keyring (encrypted-file fallback); secrets stored separately from
  connection metadata; SQLite gets a native file picker.
- **Connection Explorer** — schema/table/view tree, targeted refresh, preview on single click,
  promote to a permanent tab on double click.
- **Query Editor** — syntax highlighting, schema-aware completion, current-statement / selection
  / run-all execution, multi-statement results as separate tabs plus a `Messages` tab,
  diagnostics, SQL formatting, query history, local drafts.
- **Table Data Editor** — virtualized grid, filter/sort/pagination, column resize with persisted
  layout, row selection and copy, staged insert/update/delete with PK targeting, pending-change
  review, three-way conflict resolution, patch-style updates.
- **Schema workbench** — Data / Columns / Indexes / Relations / Triggers / DDL inspection with
  reconstructed DDL and FK navigation.
- **ER Diagram** — schema-level canvas with spatial index, three-tier LOD, BFS neighbourhood
  exploration and a coalescing background layout worker.
- **Agent *(Preview)*** — Ask/Edit/Agent panel that produces reviewable SQL drafts; every
  DB-mutating tool call is confirmation-gated. Optional: set `GROQ_API_KEY` or
  `OPENAI_API_KEY` before launch (see [Agent provider](#agent-provider)).
- **Export / Backup (subset)** — CSV/TSV from the result grid; SQLite `VACUUM INTO` backup;
  PostgreSQL `pg_dump`/`pg_restore` (must be on `PATH`).
- **Safety** — backend-enforced read-only connections, destructive-SQL confirmation, atomic
  batch rollback, conflict resolution, no-PK tables read-only.

## Roadmap (not in 0.1.0)

These are planned, not shipped. Do not treat them as current capabilities. Details:
[`docs/notes/PRODUCT_ROADMAP.md`](docs/notes/PRODUCT_ROADMAP.md) and
[`docs/goals/goal-full-product.md`](docs/goals/goal-full-product.md).

- **v0.2** — Phase A: database Object CRUD workbench (tables, views, indexes, FKs, triggers,
  sequences, types); Phase B: routines (browse, source, execute with arguments).
- **v0.3** — Phase C: data transfer/import (CSV/JSON/Excel) and the Transfers activity;
  Phase D: monitoring (sessions, running queries, locks, sizes); Phase E: PostgreSQL users,
  roles and permissions UI.
- **Later** — Phase F: schema compare, DDL diff, migration apply; Phase G: snippet library,
  scratch SQL, favorites, keybinding editor; Phase H: advanced AI assistants (slow-query
  analysis, index suggestion, migration assistant).
- **Also deferred** — MCP server/client, autonomous (non-Preview) Agent execution, additional
  database drivers, installer formats (`.dmg`, MSI/NSIS, `.deb`/`.rpm`, AppImage), auto-update,
  macOS x86_64/universal builds and code signing/notarization. See
  [`docs/release/0.1.0-packaging.md`](docs/release/0.1.0-packaging.md).

## UI direction

The shipped default desktop app is **`db-pro-native` (`eframe` + `egui`)**.

- `crates/ui` (`db-pro-ui`) — shell, views, `DbProApp` composition root, feature state, task bridge, theme
- `crates/native-app` (`db-pro-native`) — the shipped desktop binary
- `crates/runtime` (`db-pro-runtime`) — bootstrap, services, worker/event bridge
- `crates/gpui-app` (`db-pro-gpui`) — parallel GPUI Kit migration shell. It uses the
  shared runtime, and the [GPUI migration plan](docs/plans/active/gpui-kit-migration/)
  tracks the product flows and verification required before it ships as the default.

## Architecture

```text
┌──────────────────────────────────────────────────────┐
│  Native UI (egui / eframe, no WebView)               │
│  shell · panels · tabs · dialogs · grid · editor     │
├──────────────────────────────────────────────────────┤
│  UiCommand / UiEvent task bridge + reducer           │
│  DbProApp · feature state aggregates · reducer       │
├──────────────────────────────────────────────────────┤
│  Runtime worker (db-pro-runtime)                     │
│  bootstrap · registries · service wiring · cancel    │
├──────────────────────────────────────────────────────┤
│  Application Layer                                   │
│  Query · Connection · Schema · TableData · Export    │
├──────────────────────────────────────────────────────┤
│  Domain Layer                                        │
│  query · schema · connection · execution · safety    │
├──────────────────────────────────────────────────────┤
│  Ports / Infrastructure                              │
│  PostgreSQL · SQLite · secrets · metadata · SSH      │
└──────────────────────────────────────────────────────┘
```

The UI never calls a database driver directly. Every user intent becomes a typed `UiCommand`
handled off the UI thread by the runtime worker, which replies with `UiEvent`s that the reducer
applies.

| Crate | Path | Responsibility |
|---|---|---|
| `db-pro-core` | `crates/core` | Domain types, application services, port traits |
| `db-pro-infrastructure` | `crates/infrastructure` | PostgreSQL, SQLite, metadata, secrets, SSH plumbing |
| `db-pro-runtime` | `crates/runtime` | Bootstrap, service wiring, worker/event bridge, cancellation |
| `db-pro-ui` | `crates/ui` | Reusable egui components, editor, query/grid primitives, theme and typed UI protocol |
| `db-pro-app` | `crates/app` | Product shell, feature views, `DbProApp` composition root and application state |
| `db-pro-native` | `crates/native-app` | The shipped native desktop binary |
| `db-pro-gpui` | `crates/gpui-app` | Parallel GPUI Kit migration shell |

**Tech stack:** Pure Rust, `eframe`/`egui`, native GL rendering, `sqlx`/PostgreSQL,
`rusqlite`/SQLite (bundled), `keyring`, AES-GCM/Argon2, Criterion benchmarks; CI on
macOS/Windows/Linux.

### Agent provider

Set `GROQ_API_KEY` or `OPENAI_API_KEY` outside the repository before launching `db-pro-native`,
or enter a key in the Agent panel (stored in the OS keychain). Groq defaults to
`openai/gpt-oss-120b`; `DB_PRO_GROQ_MODEL`, `DB_PRO_GROQ_ENDPOINT`, `DB_PRO_CODEX_MODEL`, and
`DB_PRO_CODEX_ENDPOINT` are optional overrides. Credentials are read once by the runtime worker and
are not rendered in the UI or logs. With no key set, the Agent panel has no provider and generates
nothing.

A configured key is also the app's **only network egress** beyond your own connections. Inline SQL
prediction is on by default and sends the SQL around your cursor plus its schema context to that
provider; the agent sends the conversation and, for agent query tool runs, up to 20 sample result
rows (50 columns, 256 characters per cell). No telemetry, update check, licence check or remote
assets exist; the only other outbound connections are the database and SSH connections you
configure. See LIM-019 in [known limitations](docs/release/known-limitations.md).

## Development

### Prerequisites

- Rust toolchain from `rust-toolchain.toml` (nguồn phiên bản chuẩn, được Makefile đọc tự động)
- GNU Make, POSIX shell và `rustup` (Windows: chạy Make trong Git Bash/MSYS2 với MSVC toolchain)
- Native windowing/GL development headers
  - macOS: Xcode command line tools
  - Linux: `libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev`; at runtime a D-Bus
    Secret Service provider (gnome-keyring/KWallet) is required for credential storage
  - Windows: MSVC build tools

No Node.js, pnpm, or WebView runtime is required.

### Run the app

```bash
git clone https://github.com/truongnat/db-pro.git
cd db-pro
make help
make setup
make doctor
make run
```

`setup` cài toolchain đã pin cùng `rustfmt`, `clippy` và nightly rustfmt theo
quy định format của repo; không đổi Rust mặc định
của máy. Các lệnh dùng `cargo +<pin>` nên vẫn đúng khi terminal đặt
`RUSTUP_TOOLCHAIN` khác phiên bản repo. Cài các thư viện native ở trên bằng
package manager của hệ điều hành nếu máy chưa có.

| Lệnh | Mục đích |
|---|---|
| `make` / `make help` | Liệt kê các lệnh và cách dùng |
| `make build` | Build bản dev |
| `make release` | Build bản release tối ưu |
| `make run-release` | Build và mở bản release khi build thành công |
| `make run ARGS="--help"` | Truyền tham số cho app |
| `make doctor` | Kiểm tra compiler và thư mục output của Cargo |
| `make check` / `make lint` / `make test` | Kiểm tra workspace bằng toolchain đã pin |
| `make fmt` / `make fmt-check` | Format hoặc kiểm tra format bằng nightly |
| `make verify` | Chạy tuần tự fmt-check, check, lint và test |

Chạy Make từ thư mục repo; từ nơi khác dùng `make -C /path/to/db-pro <target>`.
`run` và `run-release` dùng `cargo run` để Cargo tự tìm executable; không giả định
binary nằm ở `./target/release`. Cấu hình Cargo hoặc `CARGO_TARGET_DIR` vẫn
được giữ nguyên. Không tự xóa build cache hoặc dữ liệu ứng dụng.

Runtime state (`meta.db` plus the credential store) goes to `./.db-pro-data` when that directory
already exists — the usual case for a checkout — otherwise to your per-user data directory
(`~/Library/Application Support/DB Pro` on macOS, `%APPDATA%\DB Pro` on Windows,
`$XDG_DATA_HOME/db-pro` or `~/.local/share/db-pro` elsewhere), because a Finder/`open`-launched
macOS bundle runs with `/` as its working directory. `DB_PRO_DATA_DIR=/some/path` overrides both.
The state directory is gitignored and must never be copied into a release archive. An unsigned
build can additionally prompt for keychain access on first launch.

### Rust quality gates

```bash
make verify
```

PostgreSQL integration tests are `#[ignore]`d by default and require `DATABASE_URL`; they run
with `cargo test -p db-pro-infrastructure --test pg_integration -- --ignored`.

### Build a release binary

```bash
make release

# Build rồi mở app:
make run-release
```

Release archives are produced by `.github/workflows/release.yml` (or locally with
`scripts/release/package-macos.sh`, `package-linux.sh`, `package-windows.ps1`,
`write-checksums.sh`). Installer formats are intentionally not implemented — see
[`docs/release/0.1.0-packaging.md`](docs/release/0.1.0-packaging.md).

## Known limitations for 0.1.0

- Runtime smoke of this candidate has not been run to completion; V01-01/02/04/05 runtime
  evidence is missing (`docs/release/evidence/v01-06/04-v01-01-05-evidence-audit.md`).
- Workspace/tab/settings persistence is not implemented in the native build, so tabs do not
  restore after restart.
- Query cancellation works for SQLite; PostgreSQL cancellation is capability-gated
  `Unsupported`.
- Row insert ships in the native Table Data Editor (staged insert) but is narrower than a full
  insert workflow: complex column types (JSON/array/UUID) lack complete input widgets (LIM-003).
- Grid update/delete requires a primary key; no-PK tables are read-only.
- Advanced schema mutation/DDL execution is limited to a confirmation-gated single-statement
  editor; richer migration workflows remain deferred decisions.
- Users/roles workbench, Monitoring, Import and MCP are not included.
- The Agent panel **ships as Preview**; production/autonomous Agent execution is excluded.
- SSH tunnel plumbing is not end-to-end qualified across all platforms.
- `pg_dump`/`pg_restore` and `ssh` are not bundled and must be on `PATH`.
- Release artifacts are **unsigned** (macOS Gatekeeper and Windows SmartScreen will warn) and
  macOS x86_64 is not built.
- Only PostgreSQL and SQLite are supported.

## Governance / license

The project source and future v0.1.0 artifacts are governed by the [MIT License](LICENSE). All
workspace packages declare `license = "MIT"` through the root `Cargo.toml`. The existing internal
candidate archives predate this policy and must be rebuilt before public distribution. Third-party
material keeps its own terms; see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and the
bundled [Inter font license](crates/ui/assets/fonts/OFL.txt).

The public product identity remains **DB Pro**. The DB Pro name and logos are not granted by the
MIT license and remain subject to separate trademark rights.

## Release readiness

Do not tag `v0.1.0` until:

1. the candidate SHA has fully green Rust gates and a green release build — **met** (final run
   `34860902181`, green end to end for the candidate `85a7fa3`);
2. cross-platform archives + `SHA256SUMS.txt` exist from a completed release run — **met**
   (run `34860902181`; all three archives independently re-hashed — values in
   [`docs/release/0.1.0-readiness.md`](docs/release/0.1.0-readiness.md));
3. the packaged install smoke has been performed and recorded — **partly**: extraction, launch and
   file-level state persistence are recorded (`14-install-smoke.txt` §1–§5, plus a re-run on the
   CI-produced artifact of the final run); the interactive GUI
   steps are `NOT VERIFIED` (§7.7, runbook §8);
4. the runtime evidence gaps (V01-01…V01-05) are closed or explicitly accepted;
5. the MIT license and required third-party notice bundle are present for the exact release.

Steps, rollback and install-smoke procedure: [`docs/release/0.1.0-handoff.md`](docs/release/0.1.0-handoff.md).

## Repository structure

```text
crates/                     Rust workspace
  core/                     Domain, application services, ports
  infrastructure/           Database drivers, secrets, metadata
  runtime/                  Bootstrap, worker/event bridge, agent execution
  ui/                       Reusable egui components, editor, grid, theme
  app/                      Product shell, feature views and application state
  native-app/               db-pro-native binary and UI/runtime translation
  gpui-app/                 db-pro-gpui migration shell
docs/
  architecture/             System contracts, decisions and rendering research
  design/                   Design references, HTML mockups and Stitch exports
  plans/
    project/                Project/release planning and retained task records
    active/                 In-progress feature plans and their evidence
    completed/              Completed feature plans and their evidence
    archived/               Historical frontend-era plans and audit reports
    STATUS.md               Canonical feature lifecycle registry
  quality/                  Code-quality standards and audit reports
  ui-audit/                 Native UI audit tooling and review guides
  release/                  Release qualification, evidence and limitations
  user-guide/               Product usage documentation
scripts/release/            Release packaging scripts
tools/                      Repository quality and audit tools
.github/workflows/          CI and release pipelines
fixtures/                   Database test fixtures
```

The [file-to-folder mapping](docs/plans/completed/repository-folder-mapping/MAPPING.md)
records relocated paths; historical revision-pinned source citations retain their original paths.
