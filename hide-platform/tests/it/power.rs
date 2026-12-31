//! `power::awake_for_user` answers on every system this repository builds
//! for. What a Mac publishes in a dark wake is the module's own test, since
//! no test can put the machine it runs on to sleep.

/// A machine somebody's tests run on is awake for them, whether or not it
/// has a display, and asking again answers the same: nothing is held open
/// between reads.
#[test]
fn a_machine_in_use_is_awake_for_its_user() {
    for _ in 0..3 {
        assert!(hide_platform::power::awake_for_user().expect("this system says it is awake"));
    }
}
