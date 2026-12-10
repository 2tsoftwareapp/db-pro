# MongoDB Provider Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a native MongoDB provider for connect, browse, find, aggregate and single-document field edits over standard and SRV URIs.

**Architecture:** Keep SQL ports stable and add a document port in core. Infrastructure owns the official MongoDB driver adapter; protocol/runtime expose document commands, and native UIs consume those events. Credentials stay in SecretStore.

**Tech Stack:** Rust workspace, official mongodb Rust driver, BSON, egui, GPUI Kit.

**Spec:** docs/superpowers/specs/2026-12-10-mongodb-provider-design.md

## Global Constraints

- Preserve SQL provider behavior and public contracts.
- Store no credential-bearing URI in profile metadata, export or logs.
- Preserve BSON types and reject write-capable aggregation stages.
- Single-document edits target top-level fields, enforce conflict checks, and never retry unknown writes.
- Verify each provider independently; do not mark completed without live MongoDB and UI evidence.

## Review Focus

- URI userinfo or query credential: secret storage or clear rejection, never metadata leakage.
- SRV URI: no fabricated port and actual server selection before success.
- BSON Int64, Decimal128, ObjectId and DateTime: exact round trip.
- Aggregate stage that can write: rejected before driver call.
- Stale edit or lost response: conflict/unknown, never false success.

---

### Task 1: Document contract and connection model

**Files:** Modify `crates/core/src/domain/connection.rs`, `crates/core/src/ports/mod.rs`; create `crates/core/src/ports/document_connector.rs` and adjacent tests.

**Interfaces:** `DocumentConnector` exposes connect/disconnect/test, list_databases/list_collections, find/aggregate and update_one. Document requests/results carry BSON without lossy JSON conversion.

- [ ] Write failing tests for URI validation/redaction, BSON boundary and unsupported capability.
- [ ] Run targeted core tests; observe failures.
- [ ] Add MongoDB connection config and document port.
- [ ] Run targeted core tests; commit.

### Task 2: MongoDB infrastructure adapter

**Files:** Create `crates/infrastructure/src/mongodb/connector.rs` plus adjacent tests; modify infrastructure Cargo.toml/lib.rs and connector registry.

**Interfaces:** Consume Task 1 port; use mongodb driver with server selection and ping. Return explicit errors for permission, conflict, unknown write outcome.

- [ ] Write failing adapter tests for filter/pipeline/field validation.
- [ ] Run tests; observe failures.
- [ ] Implement URI/SRV client, browse/find/aggregate/update, handle routing.
- [ ] Run tests and live fixture when available; commit.

### Task 3: Runtime command and service routing

**Files:** Modify `crates/protocol/src/runtime_connection_types.rs`, `crates/protocol/src/runtime_protocol.rs`, runtime worker, connection service/secret path; add adjacent tests.

**Interfaces:** Request ID and connection ID remain stable; document commands/events have explicit namespace and error outcome.

- [ ] Write failing tests for protocol mapping, secret handling, stale request and readonly write rejection.
- [ ] Run targeted tests; observe failures.
- [ ] Route document calls through service and active connection registry.
- [ ] Run targeted tests; commit.

### Task 4: Native connection and document workbench

**Files:** Modify `crates/app/src/connection/`, `crates/ui/`, `crates/gpui-app/` and adjacent tests.

**Interfaces:** Connect/test URI; explorer database→collection; find/filter/aggregate; top-level edit confirmation and refreshed read.

- [ ] Add focused state/interaction tests for URI, collection, filter, edit and error/empty.
- [ ] Run tests; observe failures.
- [ ] Implement egui and GPUI flows with existing components/theme tokens.
- [ ] Run UI checks and capture Light/Dark required sizes; commit.

### Task 5: Verification and handoff

**Files:** `docs/plans/active/mongodb-provider/{PLAN,CHECKLIST,FINDINGS,VERIFICATION}.md`, `docs/plans/STATUS.md`.

- [ ] Inspect diff and trace UI→protocol→runtime→provider→UI.
- [ ] Run targeted tests, workspace check/clippy/test, native release build where relevant.
- [ ] Record live Mongo URI and SRV fixture results separately; mark unavailable runtime evidence pending.
- [ ] Self-review P0/P1/P2, update plan evidence and status; commit.
