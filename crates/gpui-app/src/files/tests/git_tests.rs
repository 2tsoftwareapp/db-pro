use super::*;

#[test]
fn parse_git_head_extracts_branch_name_and_detached_sha() {
    assert_eq!(parse_git_head("ref: refs/heads/main\n").as_deref(), Some("main"));
    assert_eq!(
        parse_git_head("ref: refs/heads/feature/islands-parity\n").as_deref(),
        Some("feature/islands-parity")
    );
    assert_eq!(
        parse_git_head("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b\n").as_deref(),
        Some("9f86d08")
    );
    assert_eq!(parse_git_head("   "), None);
}
