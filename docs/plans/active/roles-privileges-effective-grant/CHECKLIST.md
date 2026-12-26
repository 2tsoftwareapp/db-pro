# Checklist

- [x] `core::domain::user`: `PrivilegeSource`, `EffectivePrivilege`.
- [x] `core::ports::UserManager`: `list_effective_privileges`, `grant_privilege` + `with_grant_option`.
- [x] `infrastructure::postgres::PostgresUserManager`: recursive-CTE effective-privilege query; `grant_privilege` emits `WITH GRANT OPTION`.
- [x] `core::application::UserService` passthroughs.
- [x] `runtime::api` passthroughs.
- [x] `runtime::worker::protocol`: `RuntimeCommand::ListEffectivePrivileges`, `RuntimeEvent::EffectivePrivilegesLoaded`, `GrantPrivilege.with_grant_option`.
- [x] `runtime::worker::security` + `worker::mod` dispatch.
- [x] `protocol::runtime_protocol`: `UiCommand`/`UiEvent` mirrors.
- [x] `ui-adapter::translate_cmd` / `translate_evt`.
- [x] `gpui-app::security`: state, load on role select, grant-option checkbox, preflight confirmation, effective-privileges card.
- [x] Unit tests: SQL-shape test for effective-privilege merge/priority (infra), domain serde round trip.
- [x] Gates: fmt, clippy, workspace tests, cc-scan.
- [x] Runtime screenshots (dark, 1440x900) driving a real PostgreSQL role hierarchy, including the grant preflight and post-execute refresh.
- [x] PR.
