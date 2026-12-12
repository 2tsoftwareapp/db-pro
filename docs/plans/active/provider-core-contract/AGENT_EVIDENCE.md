# Agent evidence — provider core contract

## 1. Claim

| Field | Value |
|---|---|
| Agent identity | Codex · implementation lane |
| Issue(s) | n/a |
| Task state | Review |
| Baseline SHA | `93a6905371ea24d03b2441cb7faa774938f42f9b` |
| Branch / PR | `main` / n/a |
| Scope interpretation | Reuse the existing provider interface and make composite dialect dispatch honor the connected provider. |
| Out of scope | New drivers, MongoDB document operations, upstream driver vendoring. |

## 2. Progress checkpoint

- Current HEAD: `eb5b9ac1f4fbfb6e1377fd65bd69ea9b8145e0a3` (concurrent GPUI commit); provider changes are uncommitted working-tree files. Source-behavior baseline remains the exact earlier SHA `93a6905371ea24d03b2441cb7faa774938f42f9b`.
- Completed acceptance rows: composite delegates dialect; duplicate dialects removed; focused tests and checks pass.
- Remaining acceptance rows: live provider matrix for JSON mutation generated through the composite.
- Finding: P1 divergence at baseline SHA in `crates/infrastructure/src/connector.rs:123-158,552-574`; fixed in current working tree. Open P0/P1/P2: `0/0/0` within this slice; runtime gate pending.
- Tests: `cargo +1.100.1 test --locked -p db-pro-infrastructure --lib connector::tests:: -- --nocapture` → 50 passed / 0 failed / 9 ignored / 202 filtered, exit 0. `cargo +1.100.1 test --locked -p db-pro-infrastructure --test provider_contract_conformance -- --nocapture` → 13 passed / 0 failed, exit 0 (live-URL cases self-skipped).
- Dependency changes: none.
- A concurrent `crates/gpui-app/Cargo.toml` edit temporarily made `cargo --locked` request a lockfile update. The test source was restored to its previously passing blob. After the separate GPUI commit advanced HEAD, the targeted test passed again (1 passed / 0 failed). This task did not edit `Cargo.lock`.

## 3. Implementation handoff / review request

| Field | Value |
|---|---|
| Exact SHA | Baseline `93a6905371ea24d03b2441cb7faa774938f42f9b`; current source blobs: `connector.rs` `56f32681242515bc4e137d88cc74b236d8306737`, `connector_tests.rs` `839a043e90de108c506510b1db638ee7ec9fa5fc`, `provider-contract.md` `0fbb0d75c0feb7689b4e07f5da76532c7821c943` |
| Commit list | none (no commit requested) |
| File / surface inventory | `crates/infrastructure/src/connector.rs` dispatch; `crates/infrastructure/src/tests/connector_tests.rs` regression; `docs/architecture/provider-contract.md` contract; this plan directory and `docs/plans/STATUS.md` lifecycle evidence. |
| Acceptance mapping | Provider-owned dialect → `CompositeConnector::dialect` and `composite_uses_the_connected_providers_dialect`; no duplicate dialect → removed central implementations. |
| Commands and counts | Focused unit and conformance results above; targeted rustfmt, package Clippy and `git diff --check` passed. Scoped `cc-scan` returned 100/100, 0 findings. |
| CI run IDs / status | not run |
| Known limitations | No live PostgreSQL/MySQL/SQL Server/Oracle run; no live JSON mutation run through composite. |
| Migrations / config implications | none |
| Out-of-scope changes | pre-existing user edits in core and GPUI were not touched. |

## 4. Review outcome

| Field | Value |
|---|---|
| Reviewed SHA | n/a — no independent review of the working tree |
| Verdict | n/a — implementation self-check only; lifecycle remains `RUNTIME_VERIFY` pending provider evidence |
| P0 / P1 / P2 counts | Baseline inherited in scope: `0/1/0`; working-tree fix: `0/0/0` known open, subject to independent review. |
| Findings | F-01 in `FINDINGS.md`; regression test failed before fix and passed afterward. |
| CI disposition | no CI run in this session |
| Next task(s) unblocked | Provider-specific dialect runtime matrix. |

## 5. Research / audit handoff

- Source date: 2026-12-10.
- Source references: `docs/architecture/provider-contract.md`, `crates/core/src/ports/{db_connector,provider_factory,dialect}.rs`, `crates/infrastructure/src/connector.rs`, provider connector implementations at baseline SHA.
- Factual finding: the common interface already existed, but the composite kept duplicate dialect logic and bypassed provider-specific JSON rules.
- Inference: future document providers should use a separate operation contract; no MongoDB implementation was attempted.
- Decision: keep the existing SQL provider interface and make its dispatch authoritative.
- Unresolved: live JSON mutation behavior across providers.
- Downstream tasks activated: none.

## 6. Tổng kết bằng tiếng Việt

Đã sửa bộ điều phối để dùng `SqlDialect` của provider đang kết nối; regression tái hiện lỗi SQLite trước sửa và pass sau sửa. Các test và kiểm tra tĩnh trọng tâm pass. Chưa có kiểm chứng mutation trên database thật cho toàn bộ provider; không tuyên bố hoàn tất gate runtime.
