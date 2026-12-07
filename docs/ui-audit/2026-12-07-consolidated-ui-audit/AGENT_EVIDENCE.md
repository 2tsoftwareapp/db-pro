# Agent evidence — consolidated UI audit 2026-12-07

## 1. Claim

| Field | Value |
|---|---|
| Agent identity | Devin · audit consolidation lane |
| Issue(s) | n/a — continuation of the Codex code-only UI audit |
| Task state | `Done` for audit/reporting scope; remediation intentionally not in scope |
| Baseline SHA | `7581f69989666dc2e524f06b21cb90bf03245351` — source assertions in §2/§5 use this tree unless another SHA is named |
| Branch / PR | `main` / no PR; owner requested direct report + push |
| Scope interpretation | Consolidate the completed Codex code-only audit, verify the status of its four P1 findings after the three remediation commits, run the repository's headless native UI audit matrix on the current build, and perform a targeted supplemental correctness audit for high-impact UI risks not covered by the original inventory. |
| Out of scope | Fixing findings; exhaustive re-review of all 155 inherited P2 bodies; live PostgreSQL/SQLite runtime reproduction; manual screenshot-by-screenshot visual design review; performance measurement; security audit; GPUI migration audit. |

## 2. Progress checkpoint

- Current HEAD at audit time: `7581f69989666dc2e524f06b21cb90bf03245351`
- Completed acceptance rows:
  - [x] Preserve the original detailed code-only inventory in-repo: `CODE_ONLY_FINDINGS.md`
  - [x] Reconcile the original four P1s against current `main`
  - [x] Run the native headless audit matrix and store machine-readable evidence in `evidence/`
  - [x] Perform targeted supplemental static audit for high-impact correctness risks
  - [x] Separate confirmed source findings, runtime-audit findings, inherited findings, inferred risk, and coverage gaps
- Remaining acceptance rows:
  - [ ] Commit and push this report (pending at authoring time)
- Findings / risks: see §5. New confirmed high-impact findings are tagged `P1`; inherited Codex findings remain separately inventoried.
- Dependency / blocker changes: none.

## 3. Implementation handoff / review request

| Field | Value |
|---|---|
| Exact SHA | `7581f69989666dc2e524f06b21cb90bf03245351` before this documentation commit |
| Commit list before report | `0e9b7592 fix(ui): truncate unicode previews without byte slicing`; `15e1684f fix(query): bind parameter and builder metadata to document connection`; `7581f699 docs(memory): record query binding and unicode truncation lessons` |
| File / surface inventory | This audit adds documentation and machine-readable evidence only; no production code changed in the report commit |
| Acceptance mapping | “audit carefully + report to file” → this file plus `CODE_ONLY_FINDINGS.md` and `evidence/`; “do not fix findings” → no remediation diff in this audit commit |
| Commands and counts | See §5.3 and §5.4; no command is marked passed unless executed in the remediation or audit session |
| CI run IDs / status | not run |
| Known limitations | The headless matrix is semantic/widget audit evidence, not human visual review; three table scenarios produced no report; live database behavior for the newly reported cross-connection execution defects was not reproduced against real providers |
| Migrations / config implications | none |
| Out-of-scope changes | no fixes were made for the newly reported findings |

## 4. Review outcome

| Field | Value |
|---|---|
| Reviewed SHA | `7581f69989666dc2e524f06b21cb90bf03245351` |
| Verdict | `ACCEPT WITH P2` for the already-committed remediation slice; `BLOCK` for treating the UI audit remediation as complete because new P1 findings remain open |
| P0 / P1 / P2 counts | introduced-by-this-SHA: 0 / 0 / 0 for the three remediation commits reviewed as a slice; inherited/current-tree audit baseline: 0 / 3 new confirmed P1 / 155 inherited P2 plus several supplemental P2s below |
| Findings | §5.2 is the authoritative current supplemental list; `CODE_ONLY_FINDINGS.md` is the inherited detailed inventory |
| CI disposition | no CI run; local gates are recorded in §5.4 |
| Next task(s) unblocked | focused remediation planning for the three new P1s; triage of inherited P2 clusters; repair of the audit harness's no-report table scenarios |

## 5. Research / audit handoff

### 5.1 Audit basis and evidence tiers

Source date: 2026-12-07.

References:

- Original reviewed tree: `cdc8afa67cd02ae700493b39c30f18fd112f332f`
- Current audited tree before this report commit: `7581f69989666dc2e524f06b21cb90bf03245351`
- Detailed inherited inventory: `docs/ui-audit/2026-12-07-consolidated-ui-audit/CODE_ONLY_FINDINGS.md`
- Headless matrix evidence: `docs/ui-audit/2026-12-07-consolidated-ui-audit/evidence/coverage-matrix.json` and `results.tsv`
- Audit runner: `tools/ui-audit-matrix.sh`
- Audit binary: `/data/cargo-target/debug/db-pro-native`, rebuilt locally before the matrix run

Evidence tiers used below:

- **CONFIRMED-SOURCE**: the defective code path and trigger are directly visible at the named SHA. This is stronger than a speculative smell, but it is not a live-database reproduction.
- **RUNTIME-AUDIT**: the debug native binary executed and emitted the repository's audit JSON. This is runtime semantic/widget evidence, not manual visual inspection.
- **INHERITED-SOURCE**: carried forward from the Codex source-inspection report at `cdc8afa67cd02ae700493b39c30f18fd112f332f`.
- **INFERRED-RISK**: plausible consequence inferred from confirmed code; not claimed as a runtime fact.
- **NOT TESTED / BLOCKED**: evidence missing or scenario did not produce a report.

### 5.2 Current confirmed findings

#### P1 — Query execution still rewrites/discovers bind parameters with the Explorer-selected driver, not the document-bound driver

**Status:** CONFIRMED-SOURCE at `7581f69989666dc2e524f06b21cb90bf03245351`; not live-provider reproduced.

Evidence:

- Query dispatch correctly resolves the execution connection from the active query document first at `crates/app/src/query_workbench/events_query_dispatch.rs:296-300`.
- However `query_execution_context()` captures `self.active_driver()` at `crates/app/src/query_workbench/events_query_dispatch.rs:649-657`.
- That driver is used for parameter discovery and placeholder rewriting at `crates/app/src/query_workbench/query_execution_actions.rs:104` and `:112-124`.
- The parameter rules are provider-specific: PostgreSQL/SQL Server do not treat `?` as a placeholder, while SQLite/MySQL do; PostgreSQL output placeholders are `$1`, SQLite/MySQL output `?` (`crates/core/src/domain/query/sql_parameters.rs:60-79,97-140`).
- The correct document-aware resolver already exists as `active_query_driver()` through `QueryConnectionContext::driver()` (`crates/app/src/query_workbench/query_session.rs:43-47,164-166`), and the parameter panel was already migrated to it at `crates/app/src/query_workbench/query_view.rs:300-313`.
- The same Explorer-selected driver also feeds query-editor row-limit rewriting at `crates/app/src/query_workbench/events_query_dispatch.rs:322-324` and `:412-414`. For PostgreSQL/SQLite this mostly shares `LIMIT` syntax, but it is wrong for SQL Server-style `TOP` rewriting and confirms that the execution context is using the wrong identity source.

Failure scenario:

1. Explorer selects a PostgreSQL connection.
2. The active query document is explicitly bound to a SQLite connection.
3. The document contains `WHERE id = ?`.
4. Execution discovery uses PostgreSQL rules, so `?` is not collected as a bind parameter and the SQL is sent without the intended bound value.

The reverse direction is also broken: a PostgreSQL-bound document can have `$1` rewritten to `?` when the Explorer selection is SQLite.

Severity justification: provider-specific correctness failure and broken parameterized-query execution; unsafe/incorrect SQL dispatch behavior. This is not fixed by commit `15e1684f`, which corrected the parameter panel/count and Visual Query Builder metadata but not the execution preparation context.

#### P1 — Destructive-query confirmation can label the wrong connection/schema when the document is bound elsewhere

**Status:** CONFIRMED-SOURCE at `7581f69989666dc2e524f06b21cb90bf03245351`; not live-provider reproduced.

Evidence:

- The hold path claims the prompt must name what will execute (`crates/app/src/query_workbench/events_query_dispatch.rs:462-463`).
- For Query Editor and Explain Analyze holds it builds the label from `self.active_connection_name()` and `self.active_schema()` at `crates/app/src/query_workbench/events_query_dispatch.rs:464-474`.
- Actual confirmation executes against `active_query_connection_id()` first at `crates/app/src/query_workbench/events_query_dispatch.rs:507-515`.
- Correct document-aware display resolvers already exist: `active_query_connection_name()` and `active_query_schema()` (`crates/app/src/query_workbench/query_session.rs:160-177`).

Failure scenario: Explorer selects connection A; the query document is bound to connection B; a destructive statement is held. The confirmation can display A/global schema while confirmation executes against B. Even if the execution target is technically correct, the safety confirmation is materially misleading.

Severity justification: unsafe confirmation for destructive SQL; wrong-database mutation risk is directly safety-relevant.

#### P1 — ER diagram edge-label truncation still slices UTF-8 by byte index and can panic

**Status:** CONFIRMED-SOURCE at `7581f69989666dc2e524f06b21cb90bf03245351`; runtime matrix did not exercise a Unicode-trigger fixture.

Evidence:

- `crates/app/src/diagram_surface/diagram_view.rs:884-889` checks `label.len() > 36` and then constructs `&label[..34]`.
- `label.len()` is a byte length and `..34` is a byte index. If byte 34 falls inside a multibyte UTF-8 character, Rust string slicing panics.
- The label is derived from database foreign-key column names by `diagram_foreign_key_label` (`crates/app/src/diagram_surface/diagram_view.rs:627-640`), so non-ASCII identifiers are realistic database input.

Failure scenario: a foreign key whose rendered `from → to` label exceeds 36 bytes and has a multibyte character crossing byte 34 panics while painting the ER canvas.

Severity justification: application crash in a major schema-visualization surface. This is the same defect class as the two already-fixed Unicode preview panics, but this instance was not covered by that remediation.

#### P2 — Agent context still uses Explorer/global schema metadata for a document-bound query

**Status:** CONFIRMED-SOURCE at `7581f69989666dc2e524f06b21cb90bf03245351`; consequence on generated SQL is INFERRED-RISK, not runtime-reproduced.

Evidence:

- `build_agent_run_inputs` correctly resolves the document connection at `crates/app/src/agent/agent_actions.rs:163-167`.
- It then falls back to global `active_schema()` at `crates/app/src/agent/agent_actions.rs:168-171` and always passes Explorer `table_details` into context construction at `crates/app/src/agent/agent_actions.rs:173-179`.
- The legacy Agent sidebar context also uses global active driver/schema/table names at `crates/app/src/agent/agent_actions.rs:31-67`.
- `agent_context::build_context` treats the supplied table details as the catalog used to resolve referenced tables (`crates/app/src/agent/agent_context.rs:27-98`).

Consequence: when the document is bound to a different connection, the Agent can receive another database's schema catalog and generate SQL against objects absent from the execution database. Because Agent output is user-reviewed before execution in the normal flow, this is classified P2 rather than P1, but it is a cross-connection correctness defect.

#### P2 — SQL export formatting uses the Explorer-selected driver rather than the result's originating connection

**Status:** CONFIRMED-SOURCE at `7581f69989666dc2e524f06b21cb90bf03245351`; not runtime-reproduced.

Evidence:

- Export dialog COPY support is decided from `active_driver()` at `crates/app/src/query_workbench/query_dialogs_view.rs:143-153`.
- SQL INSERT/COPY formatting also passes `active_driver()` at `crates/app/src/query_workbench/query_dialogs_view.rs:316-322`.
- A result snapshot does not carry its originating driver in this UI path, so a query result produced by a document bound to another connection can be exported with the wrong SQL dialect or wrong COPY availability.

Consequence: exported SQL can be invalid for the database it came from. The export is generated text rather than direct mutation, so P2.

#### P2 — Query diagnostics/editor dialect still use the Explorer-selected driver

**Status:** CONFIRMED-SOURCE at `7581f69989666dc2e524f06b21cb90bf03245351`; not runtime-reproduced.

Evidence:

- Diagnostics refresh uses `active_driver()` at `crates/app/src/query_workbench/query_view.rs:92-95`.
- Snippet insertion refreshes diagnostics with `active_driver()` at `crates/app/src/query_workbench/query_actions_view.rs:169-172`.
- `editor_dialect()` is also derived from `active_driver()` at `crates/app/src/query_workbench/events_query_dispatch.rs:160-170`.

Consequence: cross-connection documents can receive wrong lint capability/dialect behavior. This does not itself mutate data, so P2.

#### UNVERIFIED-RISK — Destructive EXPLAIN ANALYZE confirmation appears to drop prepared parameter values

**Status:** INFERRED-RISK at `7581f69989666dc2e524f06b21cb90bf03245351`; provider reachability NOT TESTED, so this is deliberately **not** counted as a confirmed P1/P2.

Evidence:

- Initial Explain preparation uses the correct document-aware driver and produces both placeholder SQL and parameter values (`crates/app/src/query_workbench/query_dialogs_view.rs:218-224`, `crates/app/src/query_workbench/query_explain_actions.rs:81-108`).
- When a destructive `EXPLAIN ANALYZE` is held, only the prepared SQL is passed into the generic destructive hold (`crates/app/src/query_workbench/query_dialogs_view.rs:227-242`).
- Confirmation reconstructs `PreparedExplainRequest` with `params: Vec::new()` (`crates/app/src/query_workbench/events_query_dispatch.rs:587-604`).

If the target provider accepts parameterized utility/explain execution, the confirmed path would dispatch placeholders without their values. Because PostgreSQL/SQLite utility-parameter support was not verified and no live reproduction was run, this remains a watchlist item rather than a counted finding.

#### P2 — Runtime audit reports an unnamed ScrollBar accessibility node in New Connection dialog

**Status:** RUNTIME-AUDIT at `7581f69989666dc2e524f06b21cb90bf03245351`.

Evidence: `evidence/new-connection-dialog.json` reports one error:

- rule `semantic.missing_name`
- evidence: `ScrollBar node has no label / labelled_by / value`
- widget `A660`

This needs triage against egui/AccessKit semantics: it may be a real accessibility-tree exposure issue or a framework-internal node that should be excluded from the audit rule. It is not counted as a confirmed end-user defect beyond the audit rule failure.

### 5.3 Runtime/headless audit matrix result

Command executed:

```bash
bash tools/ui-audit-matrix.sh \
  /data/cargo-target/debug/db-pro-native \
  ~/.agents/outputs/db-pro/testresults/ui-audit-matrix-2026-12-07
```

Machine-readable copies are in `evidence/coverage-matrix.json` and `evidence/results.tsv`.

| Result | Count | Scenarios |
|---|---:|---|
| PASS | 20 | `shell-1440`, `shell-1920`, `shell-800`, `welcome-light`, `query-dark`, `query-light`, `table-indexes`, `table-structure-light`, `settings`, `explorer-filter`, `quick-open-light`, `results-dock`, `results-dock-light`, `diagram`, `history`, `schema-compare`, `agent`, `component-gallery`, `screen-fixture-good`, `screen-fixture-ugly` |
| FAIL | 2 | `new-connection-dialog`; `fixture-broken` |
| NO REPORT / unsupported by runner classification | 3 | `table-data`, `table-ddl`, `table-profile` |

Important interpretation:

- `fixture-broken` is intentionally broken audit instrumentation (`crates/ui/src/dev_tools/mod.rs:41-44,596-615`); its three detected issues validate the detector and are not product defects.
- `new-connection-dialog` is the only product-surface semantic failure emitted by the matrix: the unnamed ScrollBar node listed above.
- `table-data` and `table-ddl` exited with code 2 and no JSON report; `table-profile` exited 0 but also produced no JSON report. These are audit-harness/tooling coverage gaps, not evidence that the product surfaces pass.
- The matrix is a semantic/widget audit. It does not replace manual visual inspection of spacing, typography, or aesthetic quality.

### 5.4 Validation already executed for the remediation slice

These commands were executed during the remediation session before this report was written; they apply to the three commits before the documentation-only report commit:

| Command | Result |
|---|---|
| `cargo +1.100.1 test -p db-pro-app parameter_count_uses_the_document_bound_driver` | PASS |
| `cargo +1.100.1 test -p db-pro-app visual_query_builder_view_tests` | PASS, 3 tests |
| `cargo +1.100.1 check -p db-pro-app` | PASS |
| `cargo +1.100.1 clippy -p db-pro-app --all-targets -- -D warnings` | PASS |
| `cargo +1.100.1 fmt --all -- --check` | PASS |
| `git diff --check` | PASS |
| `scripts/check-ui-architecture.sh` | PASS |
| `cargo +1.100.1 test -p db-pro-app` | 815 passed / 1 failed; sole failure `shell_tasks_stream_and_cancel_579` is the previously identified `/bin/sh` + memguard environmental incompatibility, not linked to the remediation diff |

No production-code gate was re-run after adding this docs-only report. `git diff --check` should be re-run before committing the report.

### 5.5 Status of the original four P1 findings

Original source report: `CODE_ONLY_FINDINGS.md`, reviewed at `cdc8afa67cd02ae700493b39c30f18fd112f332f`.

| Original finding | Current status at `7581f69989666dc2e524f06b21cb90bf03245351` | Evidence |
|---|---|---|
| P1 — Query History preview can panic on UTF-8 boundary | Fixed | `history_sql_preview` now uses `crate::components::truncate_ellipsis` (`crates/app/src/query_workbench/query_output_actions_view.rs:35-38`); commit `0e9b7592`; regression tests passed |
| P1 — Explorer can panic while rendering a long Unicode data type | Fixed | type truncation now uses `truncate_ellipsis` (`crates/app/src/explorer/explorer_tree.rs:50-63`); commit `0e9b7592`; regression tests passed |
| P1 — Query Parameters uses Explorer-selected driver | Fixed for panel/count only | parameter count now uses `active_query_driver()` (`crates/app/src/query_workbench/query_view.rs:300-313`); commit `15e1684f`; execution path remains open as the new P1 above |
| P1 — Visual Query Builder uses Explorer catalog/dialect | Partially fixed / safe failure mode | dialect now uses `active_query_driver()` and Explorer catalog is only supplied when it matches the document connection (`crates/app/src/visual_query_builder/visual_query_builder_view.rs:9-24`); commit `15e1684f`. Remaining limitation: cross-connection documents have no correct schema-assisted catalog because there is no per-connection schema cache. |

### 5.6 Inherited P2 inventory summary

The inherited detailed inventory contains **155 P2 findings** and **4 P1 findings** at the original SHA. All four original P1s were addressed or partially addressed as described above; the P2s were not remediated in this scope and were not individually revalidated line-by-line in this pass.

Non-exclusive keyword grouping of the 155 inherited P2 titles:

| Theme | Count | Notes |
|---|---:|---|
| Overflow / crowding / clipping / narrow-width layout | 66 | Largest cluster; includes sidebar, dialogs, table designer, result grid, schema workbench, gallery |
| State / interaction correctness | 29 | Includes wrong resolution, ignored filters, missing empty states, stale state, enabled actions that should be blocked |
| Localization / hardcoded English in Vietnamese UI | 26 | Broad across Tools, Monitoring, Schema Compare, connection forms, topbar, command palette |
| Truncation / silently hidden content / missing full-value access | 21 | Includes fixed caps without indicators, no tooltips/copy path, hidden matches/messages |
| Accessibility / keyboard interaction | 5 | English accessible names, shortcut/help mismatches, keyboard selection visibility |

These categories overlap because one finding can have both localization and layout aspects. They are triage aids, not a deduplicated taxonomy.

### 5.7 Test-design / coverage matrix for this audit pass

| ID | Technique | Preconditions / fixture | Steps | Independent expected result | Status | Evidence |
|---|---|---|---|---|---|---|
| AUD-STATIC-01 | Targeted source scan for direct constant byte slicing | Current source tree | Scan `[..N]` string-slice candidates in `crates/app`, `crates/ui`, `crates/core` | No user-controlled UTF-8 text is sliced at a non-boundary | FAIL — one remaining ER diagram instance | §5.2 ER diagram P1 |
| AUD-STATIC-02 | Cross-connection control-flow inspection | Query documents can bind independently of Explorer | Trace connection/driver/schema/catalog from dispatch to preparation | Execution metadata and confirmation labels come from the document-bound connection | FAIL — execution driver and destructive label do not | §5.2 first two P1s |
| AUD-STATIC-03 | Agent/export/diagnostics context inspection | Same as AUD-STATIC-02 | Trace schema/catalog/driver sources | Agent/export/diagnostics use result/document connection context | FAIL — several Explorer/global uses remain | §5.2 P2s |
| AUD-RUNTIME-01 | Headless semantic widget matrix | Debug native binary with audit support | Run 25 scenario matrix | Product scenarios emit reports and no unintended rule failures | PARTIAL — 20 pass, 1 product-surface semantic failure, 3 no-report gaps | §5.3 |
| AUD-VISUAL-01 | Manual screenshot/design review | Rendered captures at multiple widths/themes | Inspect visual composition | No visual defects | NOT TESTED | No manual screenshot review performed |
| AUD-PROVIDER-01 | Live provider reproduction | PostgreSQL + SQLite instances | Execute cross-connection parameterized/destructive scenarios | Correct driver and target used | NOT TESTED | Live database reproduction intentionally out of scope |

### 5.8 Decision / recommendation

Recommended prioritization, without implementing in this audit scope:

1. **P1 first:** correct execution-time driver resolution and destructive-confirmation target labeling. These are small, high-impact cross-connection correctness fixes because `active_query_driver`, `active_query_connection_name`, and `active_query_schema` already exist.
2. **P1 next:** replace the ER diagram byte slice with the existing Unicode-safe truncation helper and add a regression test mirroring the Query History/Explorer tests.
3. **Then:** design result/document-origin metadata before fixing export and Agent catalog behavior; do not paper over these with more global Explorer state.
4. **Harness repair:** make `table-data`, `table-ddl`, and `table-profile` either emit audit JSON deterministically or be declared unsupported before the runner treats them as coverage.
5. **P2 triage:** handle the inherited P2 inventory in clusters: localization keys, responsive layout primitives, full-value/truncation policy, then interaction-state defects.

Unresolved questions:

- Should SQL Server/MySQL/Oracle be treated as supported provider targets for severity, or are they experimental behind PostgreSQL/SQLite as the product document states? This affects the priority of row-limit/dialect mismatches but not the PostgreSQL/SQLite parameter mismatch.
- Is the New Connection ScrollBar semantic node a real accessibility exposure or an egui internal that the audit rule should ignore?
- Should Visual Query Builder invest in a per-connection schema cache, or should cross-connection schema-assisted building remain explicitly unavailable?

Downstream tasks activated: none (no issue tracker mutation in this scope).

## 6. Tổng kết (Vietnamese summary)

Đã hoàn tất phần **audit/consolidation** theo yêu cầu, không sửa thêm production code. Report này đưa toàn bộ inventory code-only của Codex vào repo, đối chiếu 4 P1 ban đầu với 3 commit remediation hiện có, chạy ma trận audit headless trên binary hiện tại, và bổ sung các lỗi correctness quan trọng còn sót.

Kết luận quan trọng nhất: remediation hiện tại **chưa thể coi là hoàn tất** vì còn 3 P1 xác nhận từ source: execution vẫn rewrite parameter theo driver của Explorer, dialog xác nhận destructive có thể hiển thị sai connection/schema so với connection document sẽ chạy, và ER diagram vẫn có một điểm cắt chuỗi UTF-8 theo byte có thể panic. Ngoài ra còn các P2 cross-connection cho Agent/export/diagnostics và 155 P2 inherited chưa xử lý.

Runtime matrix: 20/25 scenario PASS; `fixture-broken` fail là cố ý để kiểm chứng detector; `new-connection-dialog` có 1 lỗi semantic về ScrollBar; 3 scenario table (`table-data`, `table-ddl`, `table-profile`) không xuất được report nên không được xem là PASS.
