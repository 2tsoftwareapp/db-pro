---
schema_version: 1
id: "MEM-20261207-query-document-connection-context"
title: "Query surface phải dùng connection bound vào document, không phải connection đang chọn trong Explorer"
type: bugfix
scope: project
status: active
created: "2026-12-07"
updated: "2026-12-08"
verified_on: "2026-12-08"
confidence: high
tags: [query-workbench, visual-query-builder, connection-binding, schema-catalog, sql-parameters]
applies_to:
  repo: "db-pro"
  stack: "Rust / egui native UI"
  versions: "kiến trúc query document binding hiện tại; rustc 1.100.1"
sources:
  - "commit 15e1684f"
  - "crates/app/src/query_workbench/query_session.rs"
  - "crates/app/src/query_workbench/query_view.rs"
  - "crates/app/src/visual_query_builder/visual_query_builder_view.rs"
  - "docs/plans/active/ui-audit-context-utf8-remediation/AGENT_EVIDENCE.md"
related: []
supersedes: null
---

# Tóm tắt

Query document có thể bind vào connection khác với connection đang chọn trong Explorer. Mọi logic phụ thuộc driver hoặc schema catalog cho query surface phải đi qua `active_query_driver()`/context của document; `active_driver()` chỉ mô tả Explorer/active connection. Explorer hiện chỉ giữ một schema catalog, nên catalog đó chỉ được dùng khi nó mô tả cùng connection với document.

## Khi nào áp dụng

- Khi thêm hoặc sửa Query Parameters, Visual Query Builder, completion, execution rewrite, transaction control hoặc bất kỳ query surface nào cần driver/schema.
- Triệu chứng sai thường gặp: SQLite/MySQL không nhận placeholder `?`, SQL được quote theo dialect sai, picker hiển thị table của database khác.
- Không áp dụng cho Explorer, sidebar, monitoring hoặc surface vốn dĩ mô tả globally selected connection; những surface đó vẫn có thể dùng `active_driver()` nếu đúng semantics.

## Bối cảnh và bằng chứng

- **Quan sát được:** Query Parameters và Visual Query Builder từng dùng `active_driver()`. Visual Query Builder cũng đọc trực tiếp `schema.explorer.schema` dù document có thể bound sang connection khác.
- **Đã xác nhận:** test `parameter_count_uses_the_document_bound_driver` fail trước fix vì `select ?` bị đếm theo PostgreSQL; test `dialect_uses_the_document_bound_driver` fail vì builder vẫn dùng PostgreSQL dialect. Sau fix các test pass.
- **Commit:** `15e1684f` (`fix(query): bind parameter and builder metadata to document connection`).

## Nguyên nhân gốc / quyết định

`QueryConnectionContext` đã encode đúng semantics document-bound connection, nhưng một số surface gọi shortcut `active_driver()` của Explorer. Khi document và Explorer trỏ sang hai connection khác nhau, driver/schema dùng cho query bị lệch khỏi connection sẽ thực thi SQL. Vì UI hiện chỉ lưu một `UiSchemaSummary` cho Explorer, chưa có catalog đầy đủ theo từng connection; quyết định an toàn hiện tại là không expose catalog khi nó không mô tả connection của document thay vì hiển thị object sai.

## Cách xử lý / quy trình đề xuất

1. Với behavior gắn vào query document, dùng `active_query_driver()`, `active_query_connection_id()`, `query_capabilities()` hoặc `active_query_uses_explorer_connection()` thay vì đọc trực tiếp active Explorer connection.
2. Chỉ dùng `schema.explorer.schema` cho query document khi `active_query_uses_explorer_connection()` trả `true`.
3. Nếu cần catalog đúng cho mọi document-bound connection, thiết kế cache/loading schema theo connection thay vì silently dùng catalog của connection khác.
4. Thêm regression test có active connection PostgreSQL và document bound SQLite (hoặc ngược lại) để phân biệt rõ hai driver.

## Kiểm chứng

- **Lệnh/kịch bản:** `cargo +1.100.1 test -p db-pro-app parameter_count_uses_the_document_bound_driver`; `cargo +1.100.1 test -p db-pro-app visual_query_builder_view_tests`; `cargo +1.100.1 clippy -p db-pro-app --all-targets -- -D warnings`.
- **Kỳ vọng:** test targeted và clippy pass.
- **Kết quả:** pass ngày 2026-12-07. Full `cargo +1.100.1 test -p db-pro-app` có 815/816 pass; failure còn lại là `shell_tasks_stream_and_cancel_579`, đã xác định là lỗi môi trường shell pre-existing không liên quan diff.

## Phương án thay thế và cạm bẫy

- Không nên trigger introspect connection khác rồi ghi đè `schema.explorer.schema`, vì làm Explorer hiển thị schema sai cho connection nó đang chọn.
- Khi document bound khác Explorer connection, Visual Query Builder hiện không có schema-assisted table picker cho đúng connection; đây là giới hạn kiến trúc single-catalog, không phải lý do để quay lại dùng sai catalog.
- Nếu sau này có per-connection schema cache, cần review lại quyết định withhold catalog này.

## Lịch sử thay đổi

- 2026-12-07 — Tạo mới sau khi sửa driver/catalog mismatch ở Query Parameters và Visual Query Builder.
- 2026-12-08 — Audit xác nhận cùng nguyên nhân còn ở query execution/row-limit, diagnostics/dialect, destructive target, Agent context và export. Khi `send_query_run` nhận `connection_id` tường minh, lookup driver từ chính ID đó; nếu thiếu metadata thì báo lỗi rõ thay vì mượn driver Explorer. Regression tests `query_dispatch_uses_the_document_connection_driver`, `destructive_statement_is_held_until_it_is_confirmed`, `agent_context_does_not_borrow_explorer_schema_for_another_document_connection` và `export_dialect_stays_with_the_frozen_result_context` đều nằm trong app suite 819/819 pass ngày 2026-12-08. Chi tiết SHA/source blob nằm trong plan `docs/plans/active/ui-audit-context-utf8-remediation/AGENT_EVIDENCE.md`.
