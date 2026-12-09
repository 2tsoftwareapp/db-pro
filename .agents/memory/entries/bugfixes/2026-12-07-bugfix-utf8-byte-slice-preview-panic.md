---
schema_version: 1
id: "MEM-20261207-utf8-byte-slice-preview-panic"
title: "Không cắt preview Unicode bằng byte offset cố định trong UI Rust"
type: bugfix
scope: project
status: active
created: "2026-12-07"
updated: "2026-12-08"
verified_on: "2026-12-08"
confidence: high
tags: [rust, utf8, unicode, ui-preview, panic, truncation]
applies_to:
  repo: "db-pro"
  stack: "Rust / egui native UI"
  versions: "rustc 1.100.1; áp dụng chung cho string UTF-8"
sources:
  - "commit 0e9b75920618d7fedb17bde469e3be4a32a08927"
  - "crates/app/src/query_workbench/query_output_actions_view.rs"
  - "crates/app/src/explorer/explorer_tree.rs"
  - "crates/ui/src/components/common/format.rs"
  - "crates/app/src/diagram_surface/diagram_view.rs"
  - "docs/plans/active/ui-audit-context-utf8-remediation/AGENT_EVIDENCE.md"
related: []
supersedes: null
---

# Tóm tắt

Trong Rust, cắt `String`/`str` theo byte offset cố định như `&s[..117]` có thể panic khi ranh giới rơi vào giữa một ký tự UTF-8 nhiều byte. Preview UI cần dùng helper truncate theo Unicode scalar như `truncate_ellipsis`, không tự slice theo byte.

## Khi nào áp dụng

- Khi rút ngắn SQL preview, tên object, data type, error message hoặc bất kỳ text do database/người dùng cung cấp trong UI.
- Dấu hiệu thường gặp là code kiểm tra `len()` rồi slice bằng một số byte cố định.
- Không áp dụng cho dữ liệu nhị phân hoặc khi contract thực sự yêu cầu byte width; trường hợp đó cần API xử lý byte rõ ràng.

## Bối cảnh và bằng chứng

- **Quan sát được:** Query History preview cắt `&preview[..117]`; Explorer rút ngắn data type bằng `&data_type[..13]`.
- **Đã xác nhận:** regression test với chuỗi có ký tự nhiều byte tại đúng ranh giới trước đây fail/panic theo cơ chế byte slicing; sau fix cả hai test pass.
- **Commit:** `0e9b75920618d7fedb17bde469e3be4a32a08927`.

## Nguyên nhân gốc / quyết định

`String::len()` trong Rust đo số byte UTF-8, không phải số ký tự hiển thị. Indexing `&s[..n]` yêu cầu `n` là UTF-8 boundary hợp lệ; nếu không, Rust panic thay vì tự làm tròn boundary. Text database hoàn toàn có thể chứa ký tự Unicode nhiều byte, nên đây là lỗi runtime theo dữ liệu, không phải edge case lý thuyết.

## Cách xử lý / quy trình đề xuất

1. Tìm các preview/truncate UI dùng slice byte cố định.
2. Thay bằng helper dùng chung `db_pro_ui::components::truncate_ellipsis` hoặc helper Unicode-aware tương đương đã có trong codebase.
3. Thêm regression test đặt ký tự nhiều byte sao cho byte offset cũ nằm giữa ký tự.

## Kiểm chứng

- **Lệnh/kịch bản:** `cargo +1.100.1 test -p db-pro-app history_preview_truncates_multibyte_sql_without_panicking` và `cargo +1.100.1 test -p db-pro-app long_unicode_data_type_truncates_without_panicking`.
- **Kỳ vọng:** cả hai test pass, không panic.
- **Kết quả:** pass ngày 2026-12-07; `cargo +1.100.1 check -p db-pro-app` và cc-scan các file thay đổi cũng pass.

## Phương án thay thế và cạm bẫy

- Không nên tự viết vòng lặp boundary mới nếu project đã có helper dùng chung; điều đó tạo nhiều semantics truncate khác nhau.
- Một số chỗ khác trong audit dùng `chars().take(n)` có semantics khác byte threshold nhưng không panic; đó là vấn đề consistency/P2, không giống lỗi byte-slice panic/P1 này.

## Lịch sử thay đổi

- 2026-12-07 — Tạo mới sau khi sửa hai panic P1 trong Query History và Explorer.
- 2026-12-08 — Consolidated UI audit phát hiện thêm ER foreign-key label dùng byte slice tại offset cố định; renderer chuyển sang `truncate_ellipsis`. Test Unicode boundary hiện có pass (`cargo +1.100.1 test -p db-pro-ui truncate_ellipsis_preserves_unicode_boundaries`), app suite pass 819/819. Evidence nguồn: `docs/plans/active/ui-audit-context-utf8-remediation/AGENT_EVIDENCE.md`.
