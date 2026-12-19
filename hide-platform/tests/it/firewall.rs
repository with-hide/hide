//! The ask for an administrator that adds and removes the firewall's rules
//! (`hide_platform::firewall::run_elevated`), on Windows.

use std::path::PathBuf;
use std::process::Command;

use hide_platform::firewall::{Elevated, run_elevated};

/// with-hide/hide#4162: the ask ran `Start-Process` in a PowerShell with
/// module auto-loading off and only the firewall's module imported, so it
/// failed by name before Windows was asked, and every Allow answered
/// `failed`. The test runs elevated, as the Windows runner does, so Windows
/// starts the program without its prompt and the answer is the program's
/// own exit.
#[test]
fn an_elevated_run_answers_with_the_programs_own_exit() {
    let groups = Command::new("whoami").arg("/groups").output().unwrap();
    assert!(
        String::from_utf8_lossy(&groups.stdout).contains("S-1-16-12288"),
        "the test has to run elevated, as the Windows runner does: unelevated, Windows shows its permission prompt"
    );
    let cmd = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32")
        .join("cmd.exe");
    assert_eq!(
        run_elevated(&cmd, &["/c", "exit 0"]).unwrap(),
        Elevated::Done
    );
    assert_eq!(
        run_elevated(&cmd, &["/c", "exit 7"]).unwrap(),
        Elevated::Failed(Some(7))
    );
}
