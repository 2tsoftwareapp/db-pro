# Kiểm chứng

Baseline SHA: `93a6905371ea24d03b2441cb7faa774938f42f9b`. Các thay đổi chưa commit không được quy về SHA này.

| Check | Result |
|---|---|
| `cargo +stable test --locked -p db-pro-infrastructure --lib composite_uses_the_connected_providers_dialect -- --exact --nocapture` | BLOCKED before compilation: host stable is 1.99.0; workspace requires 1.100. |
| `cargo +1.100.1 test --locked -p db-pro-infrastructure --lib composite_uses_the_connected_providers_dialect -- --nocapture` before fix | FAIL as expected: `"payload" = ?` instead of `json("payload") = json(?)`. |
| `cargo +1.100.1 test --locked -p db-pro-infrastructure --lib connector::tests:: -- --nocapture` after fix | PASS: 50 passed, 0 failed, 9 ignored, 202 filtered. |
| `cargo +1.100.1 test --locked -p db-pro-infrastructure --test provider_contract_conformance -- --nocapture` | PASS: 13 passed, 0 failed; PostgreSQL/MySQL/SQL Server live-URL cases self-skipped with reason. |
| `rustfmt +1.100.1 --edition 2021 --config skip_children=true --check crates/infrastructure/src/connector.rs crates/infrastructure/src/tests/connector_tests.rs` | PASS. |
| `cargo +1.100.1 clippy --locked -p db-pro-infrastructure --all-targets -- -D warnings` | PASS. |
| `python3 tools/cc-scan.py crates/infrastructure/src/connector.rs crates/infrastructure/src/tests/connector_tests.rs --fail-on error` | PASS: 100/100, 0 error, 0 warning, 0 info. |
| `git diff --check` | PASS; repository also contains unrelated pre-existing user changes. |
| Chạy lại test trọng tâm với `--locked` sau khi `crates/gpui-app/Cargo.toml` được sửa đồng thời | BLOCKED trước khi compile: manifest khác cần cập nhật lockfile. Assertion bổ sung tạm thời đã được bỏ, đưa test về đúng blob `839a043e90de108c506510b1db638ee7ec9fa5fc` đã pass phía trên. Task provider không sửa `Cargo.lock`. |
| `cargo +1.100.1 test --locked -p db-pro-infrastructure --lib composite_uses_the_connected_providers_dialect -- --nocapture` sau commit đồng thời `eb5b9ac1f4fbfb6e1377fd65bd69ea9b8145e0a3` | PASS: 1 passed / 0 failed / 260 filtered; đây là test trọng tâm trên HEAD mới. |

Chưa chạy đường mutation thật trên PostgreSQL, SQLite, MySQL, SQL Server và Oracle trong lát này. Bằng chứng source và unit không chứng minh hành vi provider runtime.
