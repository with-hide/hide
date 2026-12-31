//! `power::awake` answers on every system this repository builds for. What a
//! Mac publishes in a dark wake, and how each system counts the time since
//! its last wake, are the module's own tests, since no test can put the
//! machine it runs on to sleep.

use hide_platform::power::{Awake, awake};

/// A machine somebody's tests run on is awake for them, whether or not it
/// has a display, and asking again answers the same: nothing is held open
/// between reads.
#[test]
fn a_machine_in_use_is_awake_for_its_user() {
    for _ in 0..3 {
        assert_eq!(
            awake().expect("this system says how it is awake"),
            Awake::ForUser
        );
    }
}
