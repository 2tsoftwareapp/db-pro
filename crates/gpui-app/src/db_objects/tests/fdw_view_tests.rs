use std::collections::HashSet;

use super::*;

#[test]
fn fdw_mapping_scope_ids_distinguish_user_and_server_pairs() {
    let pairs = [
        ("alice", "analytics"),
        ("bob", "analytics"),
        ("alice", "warehouse"),
        ("PUBLIC", "analytics"),
    ];
    let ids: Vec<_> = pairs
        .iter()
        .map(|(user, server)| fdw_mapping_scope_id(user, server))
        .collect();

    let unique: HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), pairs.len());
}
