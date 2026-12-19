//! The `hide` command a Windows kit puts in the account's command folder
//! (`hide_kit::stands_in_for`): a hard link to the installation's own
//! `hide.exe` (a copy where Windows makes no link), which, started from the
//! command folder, hands every call to the program its shim file names and
//! runs nothing of its own. Its own path would otherwise decide its build,
//! its daemon and its package, as `current_exe` does for every other `hide`,
//! and a hard link is started under the command folder's path. The
//! program takes the arguments as they were given, with no `cmd.exe` between
//! that would end one at a line break or expand `%NAME%` in it
//! (with-hide/hide#4149), and this process ends with the program's exit code.

#![allow(clippy::disallowed_macros)] // runs as the caller's foreground program and tells the person typing there; it holds no lock

use std::ffi::OsString;
use std::process::Command;

/// The exit code of a command whose program could not be found or started.
const NOT_STARTED: i32 = 2;

/// Runs the call in the program this `hide` stands in for and returns its
/// exit code, or `None` when this `hide` stands in for none.
pub fn run(arguments: &[OsString]) -> Option<i32> {
    let own = std::env::current_exe().ok()?;
    let program = match hide_kit::stands_in_for(&own)? {
        Ok(program) => program,
        Err(error) => {
            eprintln!("The hide command at {} cannot run: {error}", own.display());
            return Some(NOT_STARTED);
        }
    };
    // The program is the same file as this one when it is a hard link, so
    // it is told apart by its place: one that would hand the call on again
    // is another command, never the installation's program.
    if hide_kit::stands_in_for(&program).is_some() {
        eprintln!(
            "The hide command at {} names another command, {}; open Hide to put it back",
            own.display(),
            program.display()
        );
        return Some(NOT_STARTED);
    }
    let mut command = Command::new(&program);
    command.args(arguments.iter().skip(1));
    match hide_platform::process::stand_in(command) {
        Ok(code) => Some(code),
        Err(error) => {
            eprintln!(
                "The hide command's program at {} could not start: {error}; open Hide to put it back",
                program.display()
            );
            Some(NOT_STARTED)
        }
    }
}
