//! The `hide` command the kit puts in the account's command folder hands
//! every argument to the installation's own `hide` exactly as the caller
//! gave it (with-hide/hide#4149): on Windows a hard link to `hide.exe` that
//! runs the program its shim file names, where the `hide.cmd` an earlier build
//! wrote went through `cmd.exe`, which ended an argument at its first line
//! break and expanded `%NAME%` in it; on macOS and Linux a link.

use std::path::Path;
use std::process::{Command, Output};

const HIDE: &str = env!("CARGO_BIN_EXE_hide");
const EXE: &str = std::env::consts::EXE_SUFFIX;

/// `hide guide <word>` run as `program` with `home` as the account's home
/// and none of the test's own Hide variables: no daemon is asked, and the
/// refusal names the topic it was given.
fn guide(program: &Path, home: &Path, word: &str) -> Output {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("HIDE_") {
            command.env_remove(name);
        }
    }
    command
        .args(["guide", word])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .output()
        .unwrap()
}

#[test]
fn the_installed_command_passes_a_multi_line_argument_and_percent_names_whole() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    // A desktop package's resources, which the kit takes as its own.
    let package = dir.path().join("package");
    let resources = package.join("resources");
    std::fs::create_dir_all(&resources).unwrap();
    std::fs::write(resources.join("app.asar"), b"").unwrap();
    std::fs::write(package.join(format!("hide{EXE}")), b"").unwrap();
    let own = resources.join(format!("hide{EXE}"));
    std::fs::copy(HIDE, &own).unwrap();
    let target = hide_kit::local_target(&resources, &home, Default::default());
    let report = hide_kit::apply(&target, &hide_kit::Scope::automatic());
    let command = home.join(".local").join("bin").join(format!("hide{EXE}"));
    assert!(command.is_file(), "{report:?}");
    // On Windows the command is the program itself under a second name.
    #[cfg(windows)]
    assert!(hide_platform::fs::identity::same_file(&command, &own).unwrap());

    let word = "line one\nline two %OS% %USERNAME% \"quoted\" & | ^ !";
    let direct = guide(&own, &home, word);
    let refused = format!("no guide topic named {word:?}");
    assert!(
        String::from_utf8_lossy(&direct.stderr).contains(&refused),
        "{}",
        String::from_utf8_lossy(&direct.stderr)
    );
    let through = guide(&command, &home, word);
    assert_eq!(
        String::from_utf8_lossy(&through.stderr),
        String::from_utf8_lossy(&direct.stderr),
        "the installed command did not pass the argument whole"
    );
    assert_eq!(through.status.code(), direct.status.code());
}

/// The command refuses, with exit 2 and a line saying why, a shim file not
/// in Hide's form, a program that is not there, and a program that would
/// hand the call on again, rather than running as a `hide` of its own.
#[cfg(windows)]
#[test]
fn the_command_refuses_a_shim_it_cannot_follow() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let command = bin.join("hide.exe");
    std::fs::copy(HIDE, &command).unwrap();
    let shim = |program: &Path| {
        format!(
            "# Hide kit command. Managed by Hide.\r\npath = \"{}\"\r\n",
            program.display()
        )
    };
    // Another command: a `hide.exe` with a shim file of its own.
    let other = dir.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("hide.exe"), b"").unwrap();
    std::fs::write(other.join("hide.shim"), shim(&command)).unwrap();
    for (text, said) in [
        (
            "path = \"C:\\x\\hide.exe\"\r\n".to_owned(),
            "names no program in Hide's form",
        ),
        (
            shim(&dir.path().join("gone").join("hide.exe")),
            "could not start",
        ),
        (shim(&other.join("hide.exe")), "names another command"),
    ] {
        std::fs::write(bin.join("hide.shim"), &text).unwrap();
        let ran = guide(&command, dir.path(), "x");
        let stderr = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(ran.status.code(), Some(2), "{text:?}: {stderr}");
        assert!(stderr.contains(said), "{text:?}: {stderr}");
    }
}
