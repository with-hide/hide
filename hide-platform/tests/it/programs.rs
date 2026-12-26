//! The one search for an agent's CLI: the install kit and Hide AI both ask it,
//! so a program is found, or not, the same way for both.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::sync::atomic::AtomicBool;

use hide_platform::programs;

fn program(folder: &Path, name: &str) -> PathBuf {
    fs::create_dir_all(folder).unwrap();
    let path = folder.join(name);
    fs::write(&path, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A stand-in login shell whose startup files put `installer-bin`, beside
/// the home it is asked for, on the `PATH`. Every shell here is a stand-in
/// (`stand_ins.rs`), so its first start is paid before the ask's deadline
/// starts rather than inside it.
fn shell_adding_installer_bin(folder: &Path) -> PathBuf {
    let shell = folder.join("shell");
    crate::stand_ins::program(
        &shell,
        "#!/bin/sh\n[ \"$1\" = -ilc ] || exit 64\nPATH=\"${HOME%/*}/installer-bin:$PATH\"\nexport PATH\neval \"$2\"\n",
    );
    shell
}

#[test]
fn a_program_only_the_login_shells_path_reaches_is_found() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let shells_folder = root.path().join("installer-bin");
    let installed = program(&shells_folder, "hide-fixture-agent-a");
    let shell = shell_adding_installer_bin(root.path());

    let found = programs::find_cli_with(
        &home,
        Some(&shell),
        &AtomicBool::new(false),
        "hide-fixture-agent-a",
    );
    assert_eq!(
        found.as_ref().map(programs::Program::path),
        Some(installed.as_path())
    );
    assert_eq!(
        programs::find_cli_with(&home, None, &AtomicBool::new(false), "hide-fixture-agent-a"),
        None,
        "with no shell to ask, that folder is not searched"
    );
}

/// The incident of 2026-10-27: the operator's terminal ran an nvm Codex
/// that its startup files put on the `PATH`, and an older Codex left in
/// `~/.local/bin` was what Hide asked for its version, so the hook was
/// refused as needing an update the operator had already made. The copy the
/// login shell finds is the one found, and it runs with the `PATH` it was
/// found on, so the interpreter only that folder holds (nvm's `node`) starts.
#[test]
fn the_copy_the_login_shell_finds_wins_over_an_older_one_in_an_install_folder() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let installer_bin = root.path().join("installer-bin");
    crate::stand_ins::program(
        &home.join(".local/bin/hide-fixture-agent-c"),
        "#!/bin/sh\necho old\n",
    );
    crate::stand_ins::program(
        &installer_bin.join("hide-fixture-agent-c"),
        "#!/bin/sh\nexec hide-fixture-interpreter-c\n",
    );
    crate::stand_ins::program(
        &installer_bin.join("hide-fixture-interpreter-c"),
        "#!/bin/sh\necho new\n",
    );
    let shell = shell_adding_installer_bin(root.path());

    let found = programs::find_cli_with(
        &home,
        Some(&shell),
        &AtomicBool::new(false),
        "hide-fixture-agent-c",
    )
    .expect("the login shell's copy is found");
    assert_eq!(found.path(), installer_bin.join("hide-fixture-agent-c"));
    let output = found.command().output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "new\n");
}

/// A profile's program is refused before its start is typed when it cannot
/// start: a script whose interpreter is not there passes a look at its file
/// alone and then fails in the pane (with-hide/hide#2281 review).
#[test]
fn a_script_runs_only_when_its_interpreter_is_a_program_too() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    let search = bin.clone().into_os_string();
    let interpreter = program(&bin, "hide-fixture-interpreter");
    let script = |name: &str, first: &str| {
        let path = program(root.path(), name);
        fs::write(&path, format!("{first}\n")).unwrap();
        path
    };

    let by_file = script("by-file", &format!("#!{}", interpreter.display()));
    let by_name = script(
        "by-name",
        "#!/usr/bin/env -S hide-fixture-interpreter --flag",
    );
    let gone_file = script("gone-file", "#!/nowhere/interpreter");
    let gone_name = script("gone-name", "#!/usr/bin/env hide-fixture-missing");
    let not_run = program(root.path(), "not-run");
    fs::set_permissions(&not_run, fs::Permissions::from_mode(0o644)).unwrap();

    assert_eq!(programs::runnable(&by_file, Some(&search)), Ok(()));
    assert_eq!(programs::runnable(&by_name, Some(&search)), Ok(()));
    let refused = |path: &Path| programs::runnable(path, Some(&search)).unwrap_err();
    assert!(refused(&gone_file).contains("/nowhere/interpreter"));
    assert!(refused(&gone_name).contains("hide-fixture-missing"));
    assert!(refused(&not_run).contains("not a program this account may run"));
    assert!(refused(&root.path().join("absent")).contains("not a file"));
    assert!(programs::Program::at(&gone_name, search.clone()).is_err());
    assert_eq!(
        programs::Program::at(&by_name, search.clone()).map(|found| found.path().to_owned()),
        Ok(by_name)
    );
}

/// Every crate looks for a program through this module, so no product code
/// builds a search of its own: a search that skipped the login shell once
/// found an older Codex in `~/.local/bin` before the nvm Codex the operator's
/// terminal ran (2026-10-27). A lookup outside `hide-platform` goes through
/// [`programs::Program::find`] on a search this module made, or the
/// account's own (`find_cli`, `find_cli_with`, `command`); the primitive and
/// the search without the shell stay here and in tests.
#[test]
fn no_product_code_outside_the_platform_looks_for_a_program_on_its_own() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut stray = Vec::new();
    for member in fs::read_dir(workspace).unwrap() {
        let member = member.unwrap().path();
        if !member.join("Cargo.toml").is_file() || member.ends_with("hide-platform") {
            continue;
        }
        let mut folders = vec![member.join("src")];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    // The files of a `tests` module, as its `tests.rs` below.
                    if !path.ends_with("tests") {
                        folders.push(path);
                    }
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "rs")
                    || path.file_stem().is_some_and(|stem| {
                        stem == "tests" || stem.to_string_lossy().ends_with("_tests")
                    })
                {
                    continue;
                }
                let text = fs::read_to_string(&path).unwrap();
                let product = text.split("#[cfg(test)]").next().unwrap_or_default();
                for spelling in ["find_program(", "cli_path_with(", "Program::named("] {
                    if product.contains(spelling) {
                        stray.push(format!("{}: {spelling}", path.display()));
                    }
                }
            }
        }
    }
    assert!(
        stray.is_empty(),
        "a program looked for outside hide_platform::programs: {stray:?}"
    );
}

#[test]
fn a_program_in_an_install_folder_the_daemons_path_misses_is_found() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let installed = program(&home.join(".local/bin"), "hide-fixture-agent-b");

    assert_eq!(
        programs::find_cli_with(&home, None, &AtomicBool::new(false), "hide-fixture-agent-b")
            .as_ref()
            .map(programs::Program::path),
        Some(installed.as_path())
    );
    assert_eq!(
        programs::find_cli_with(&home, None, &AtomicBool::new(false), "hide-fixture-absent"),
        None
    );
}

/// A program only the login shell's `PATH` reaches is started, and with that
/// `PATH`: a script it is finds what it starts by name (its interpreter, a
/// hook) where the account installed it, as a daemon whose own `PATH` is the
/// system's folders could not.
#[test]
fn a_command_runs_what_the_login_shell_finds_with_the_path_it_was_found_on() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let installed = root.path().join("installer-bin");
    fs::create_dir_all(&installed).unwrap();
    crate::stand_ins::program(
        &installed.join("hide-fixture-helper"),
        "#!/bin/sh\necho helper ran\n",
    );
    crate::stand_ins::program(
        &installed.join("hide-fixture-tool"),
        "#!/bin/sh\nexec hide-fixture-helper\n",
    );
    let shell = shell_adding_installer_bin(root.path());
    let search = programs::search_path(&home, Some(&shell), &AtomicBool::new(false));

    let output = programs::command_on(search.as_deref(), "hide-fixture-tool")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "helper ran\n");

    // A program named by its path runs as given, with the same `PATH`.
    let output = programs::command_on(search.as_deref(), installed.join("hide-fixture-tool"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "helper ran\n");
}

/// A program the search does not reach fails to start as not found, the
/// answer a caller reads as not installed.
#[test]
fn a_command_for_a_program_found_nowhere_fails_to_start_as_not_found() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let search = programs::search_path(&home, None, &AtomicBool::new(false));
    let error = programs::command_on(search.as_deref(), "hide-fixture-absent")
        .output()
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

/// A stand-in login shell that records each time it is started, one line per
/// start in `starts` beside the home it is asked for.
fn counting_shell(folder: &Path) -> PathBuf {
    let shell = folder.join("counting-shell");
    crate::stand_ins::program(
        &shell,
        "#!/bin/sh\n[ \"$1\" = -ilc ] || exit 64\necho started >> \"${HOME%/*}/starts\"\neval \"$2\"\n",
    );
    shell
}

fn starts(file: &Path) -> usize {
    fs::read_to_string(file).map_or(0, |text| text.lines().count())
}

#[test]
fn callers_that_arrive_cold_together_start_one_shell() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let started = root.path().join("starts");
    let shell = counting_shell(root.path());
    let callers = 6;
    let together = Barrier::new(callers);

    let answers: Vec<_> = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..callers)
            .map(|_| {
                scope.spawn(|| {
                    together.wait();
                    programs::login_shell_path(&home, Some(&shell), &AtomicBool::new(false))
                })
            })
            .collect();
        readers
            .into_iter()
            .map(|reader| reader.join().unwrap())
            .collect()
    });

    assert!(answers[0].is_some(), "the stand-in shell answers");
    assert!(answers.iter().all(|answer| answer == &answers[0]));
    assert_eq!(starts(&started), 1, "one shell answered every caller");
}

#[test]
fn a_second_home_does_not_make_the_first_ask_again() {
    let root = tempfile::tempdir().unwrap();
    let started = root.path().join("starts");
    let shell = counting_shell(root.path());
    let stop = AtomicBool::new(false);
    let first = root.path().join("first-home");
    let second = root.path().join("second-home");

    programs::login_shell_path(&first, Some(&shell), &stop).unwrap();
    programs::login_shell_path(&second, Some(&shell), &stop).unwrap();
    assert_eq!(starts(&started), 2, "each home is asked once");
    programs::login_shell_path(&first, Some(&shell), &stop).unwrap();
    programs::login_shell_path(&second, Some(&shell), &stop).unwrap();
    assert_eq!(starts(&started), 2, "both answers are still remembered");
}

#[test]
fn the_path_a_program_runs_with_names_only_absolute_folders() {
    let home = tempfile::tempdir().unwrap();
    let shell_path = std::ffi::OsString::from("relative/bin::/shell/abs:");
    let joined = programs::cli_path_with(home.path(), Some(&shell_path)).unwrap();
    let folders: Vec<PathBuf> = std::env::split_paths(&joined).collect();
    assert!(
        folders.iter().all(|folder| folder.is_absolute()),
        "a relative or empty folder would be searched from the child's working directory: {folders:?}"
    );
    assert!(folders.contains(&PathBuf::from("/shell/abs")));
}

/// While one home's ask is held, another home is answered. The test holds
/// an ask the product ends at its deadline, so nothing slow runs while it is
/// held (docs/TESTING.md, Wait for state, not time): the second home's
/// answer is read before the hold, and reading it again starts no process.
/// One lock held across every home's ask would keep that read waiting until
/// the first ask's deadline, which ends the first ask unanswered.
#[test]
fn a_slow_ask_for_one_home_does_not_hold_another_home_behind_it() {
    let root = tempfile::tempdir().unwrap();
    let release = root.path().join("release");
    let entered = root.path().join("entered");
    // The first shell says it was started and then does not answer until the
    // release file exists, so its ask is under way for as long as the test says.
    let slow = root.path().join("slow-shell");
    crate::stand_ins::program(
        &slow,
        "#!/bin/sh\n[ \"$1\" = -ilc ] || exit 64\necho in > \"${HOME%/*}/entered\"\nwhile [ ! -e \"${HOME%/*}/release\" ]; do sleep 0.01; done\neval \"$2\"\n",
    );
    let quick = counting_shell(root.path());
    let stop = AtomicBool::new(false);
    let second = root.path().join("second");
    assert!(
        programs::login_shell_path(&second, Some(&quick), &stop).is_some(),
        "the stand-in shell answers"
    );

    std::thread::scope(|scope| {
        let waiting = scope
            .spawn(|| programs::login_shell_path(&root.path().join("first"), Some(&slow), &stop));
        while !entered.exists() && !waiting.is_finished() {
            std::thread::yield_now();
        }
        assert!(entered.exists(), "the slow shell never started");
        // The first ask is under way; another home answers without it.
        let other = programs::login_shell_path(&second, Some(&quick), &stop);
        assert!(
            other.is_some(),
            "the second home was answered while the first was still asking"
        );
        fs::write(&release, "").unwrap();
        assert!(waiting.join().unwrap().is_some());
    });
    assert_eq!(
        starts(&root.path().join("starts")),
        1,
        "the second home's answer was remembered, so no shell started while the first ask was held"
    );
}

/// Set on a copy of this test binary that plays a fresh process; without it
/// [`a_fresh_process_role`] does nothing.
const FRESH_PROCESS: &str = "HIDE_PLATFORM_PROGRAMS_FRESH";

/// A fresh process's first [`programs::command`], which prints what the
/// program said or how it failed to start.
#[test]
fn a_fresh_process_role() {
    if std::env::var_os(FRESH_PROCESS).is_none() {
        return;
    }
    match programs::command("hide-fixture-tool").output() {
        Ok(output) => print!("RAN {}", String::from_utf8_lossy(&output.stdout)),
        Err(error) => print!("FAILED {:?}", error.kind()),
    }
}

/// A process that has asked nothing yet runs, on its first command, a
/// program only the login shell's `PATH` reaches. The `hide` CLI and every
/// short-lived process start this way, and a `gh` missed there reads as not
/// installed.
#[test]
#[allow(clippy::disallowed_methods)] // env_clear: a login item's or an SSH exec's environment, on Unix
fn a_fresh_process_runs_what_only_the_login_shell_finds_on_its_first_command() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let installed = root.path().join("installer-bin");
    fs::create_dir_all(&installed).unwrap();
    crate::stand_ins::program(
        &installed.join("hide-fixture-tool"),
        "#!/bin/sh\necho tool ran\n",
    );
    let shell = shell_adding_installer_bin(root.path());

    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "programs::a_fresh_process_role",
            "--nocapture",
            "--test-threads=1",
        ])
        .env_clear()
        .env(FRESH_PROCESS, "1")
        .env("HOME", &home)
        .env("SHELL", &shell)
        // A login item's or an SSH exec's own `PATH`.
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("RAN tool ran"), "{said}");
}
