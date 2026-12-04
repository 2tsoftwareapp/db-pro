use super::*;

#[test]
fn only_states_that_need_server_setup_show_the_dba_guide() {
    let mut probe = RoutineDebugProbe::unsupported_driver();
    for (state, guided) in [
        (RoutineDebugState::UnsupportedDriver, false),
        (RoutineDebugState::ProbeFailed, false),
        (RoutineDebugState::ExtensionMissing, true),
        (RoutineDebugState::ExtensionNotPreloaded, true),
        (RoutineDebugState::ServerReady, false),
    ] {
        probe.state = state;
        assert_eq!(describe(&probe).2.is_some(), guided);
    }
}
