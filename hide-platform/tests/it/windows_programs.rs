//! The search for an agent's CLI on Windows, where the account's `Path`
//! stands for the login shell's (`programs.rs` holds the rest).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use hide_platform::programs;

/// Set on a copy of this test binary that plays a process started before the
/// account's `Path` gained a folder; without it [`an_older_process_role`]
/// does nothing.
const OLDER_PROCESS: &str = "HIDE_PLATFORM_PROGRAMS_OLDER";

/// Prints where the process finds PowerShell.
#[test]
fn an_older_process_role() {
    if std::env::var_os(OLDER_PROCESS).is_some() {
        let found = programs::find_cli("powershell").map(programs::Program::into_path);
        print!("FOUND<{}>", found.unwrap_or_default().display());
    }
}

/// Where a process whose own `PATH` is `path` finds PowerShell, which the
/// account's `Path` holds on every Windows.
fn found_with(path: OsString) -> PathBuf {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "windows_programs::an_older_process_role",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(OLDER_PROCESS, "1")
        .env("PATH", path)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let found = said
        .split_once("FOUND<")
        .and_then(|(_, rest)| rest.split_once('>'));
    PathBuf::from(found.unwrap_or_else(|| panic!("{output:?}")).0)
}

/// An agent's installer puts its folder on the account's `Path`, which a
/// process already running never sees in its own: a new user who opened Hide
/// and then installed an agent was told it was not installed until Hide
/// ended. What the process's own `PATH` holds is still found first.
#[test]
fn a_program_only_the_accounts_path_holds_is_found_after_the_processs_own() {
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let installed = system
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let found = found_with(system.clone().into_os_string());
    assert!(
        found
            .as_os_str()
            .eq_ignore_ascii_case(installed.as_os_str()),
        "{found:?}"
    );

    let own = tempfile::tempdir().unwrap();
    let copy = own.path().join("powershell.cmd");
    std::fs::write(&copy, "@exit /b 0\r\n").unwrap();
    let path = std::env::join_paths([own.path(), system.as_path()]).unwrap();
    assert_eq!(found_with(path), copy);
}
