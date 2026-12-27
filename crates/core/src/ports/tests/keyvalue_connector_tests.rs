use super::*;

#[test]
fn destructive_commands_are_matched_case_insensitively() {
    assert!(is_destructive_redis_command("del"));
    assert!(is_destructive_redis_command("DEL"));
    assert!(is_destructive_redis_command("FlushAll"));
    assert!(is_destructive_redis_command("config"));
    assert!(!is_destructive_redis_command("GET"));
    assert!(!is_destructive_redis_command("SCAN"));
}

#[test]
fn non_destructive_commands_are_always_authorized() {
    let args = vec!["GET".to_owned(), "k".to_owned()];
    assert!(authorize_redis_command(&args, ConnectionEnvironment::Production, false).is_ok());
    assert!(authorize_redis_command(&args, ConnectionEnvironment::Local, false).is_ok());
}

#[test]
fn destructive_commands_are_blocked_outright_on_production() {
    let args = vec!["FLUSHALL".to_owned()];
    let result = authorize_redis_command(&args, ConnectionEnvironment::Production, true);
    assert!(matches!(result, Err(DbError::PermissionDenied(_))));
}

#[test]
fn destructive_commands_require_confirmation_off_production() {
    let args = vec!["DEL".to_owned(), "k".to_owned()];
    assert!(matches!(
        authorize_redis_command(&args, ConnectionEnvironment::Staging, false),
        Err(DbError::Validation(_))
    ));
    assert!(authorize_redis_command(&args, ConnectionEnvironment::Staging, true).is_ok());
}

#[test]
fn empty_command_is_rejected() {
    assert!(authorize_redis_command(&[], ConnectionEnvironment::Local, true).is_err());
}

#[test]
fn config_requires_a_host_and_a_valid_database_index() {
    let base = RedisConnectionConfig {
        host: "localhost".to_owned(),
        port: 6379,
        username: None,
        database: 0,
        tls: false,
        timeout_ms: 5_000,
    };
    assert!(base.validate().is_ok());

    let mut no_host = base.clone();
    no_host.host = "  ".to_owned();
    assert!(no_host.validate().is_err());

    let mut bad_db = base;
    bad_db.database = 16;
    assert!(bad_db.validate().is_err());
}

#[test]
fn value_type_falls_back_to_other_for_unknown_replies() {
    assert_eq!(RedisValueType::from_type_reply("string"), RedisValueType::String);
    assert_eq!(RedisValueType::from_type_reply("zset"), RedisValueType::ZSet);
    assert_eq!(RedisValueType::from_type_reply("none"), RedisValueType::Other);
    assert_eq!(RedisValueType::from_type_reply("bogus"), RedisValueType::Other);
}

#[test]
fn scripting_and_server_administration_commands_are_destructive() {
    for command in ["EVAL", "evalsha", "FCALL", "FUNCTION", "SCRIPT", "ACL", "MODULE"] {
        assert!(is_destructive_redis_command(command), "{command}");
        assert!(
            is_destructive_redis_command(&format!("  {command} ")),
            "padded {command}"
        );
    }
}

#[test]
fn a_whitespace_only_command_name_is_rejected() {
    let args = vec!["   ".to_owned()];
    assert!(matches!(
        authorize_redis_command(&args, ConnectionEnvironment::Local, true),
        Err(DbError::Validation(_))
    ));
}
