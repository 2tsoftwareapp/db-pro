use std::time::{Duration, Instant};

use super::*;

const TIMEOUT: Duration = Duration::from_secs(900);

#[test]
fn a_connection_in_use_is_kept() {
    let action = idle_action(TIMEOUT - Duration::from_secs(1), TIMEOUT, false, false);

    assert_eq!(action, IdleAction::Keep);
}

#[test]
fn an_idle_connection_is_closed() {
    assert_eq!(idle_action(TIMEOUT, TIMEOUT, false, false), IdleAction::Disconnect);
}

#[test]
fn an_open_transaction_is_warned_about_once_and_never_closed() {
    assert_eq!(
        idle_action(TIMEOUT, TIMEOUT, true, false),
        IdleAction::WarnOpenTransaction
    );
    assert_eq!(idle_action(TIMEOUT * 10, TIMEOUT, true, true), IdleAction::Keep);
}

#[test]
fn using_a_workspace_restarts_its_clock_and_rearms_the_warning() {
    let start = Instant::now();
    let mut clock = IdleClock {
        last_used: start,
        warned: true,
    };

    clock.used(start);
    assert!(clock.warned, "input older than the last use changes nothing");

    let later = start + Duration::from_secs(1);
    clock.used(later);
    assert_eq!(clock.last_used, later);
    assert!(!clock.warned);
}
