//! `hide connect`, `hide status --json` and `hide stop` on every system: the
//! CLI starts the `hided` beside its own file, sees it answer `/health`, and
//! stops it. The desktop app meets the daemon only through these commands, so
//! a CLI that cannot find or ask its daemon on one system leaves that
//! system's app on its failure page. Each process runs on a private home and
//! state folder with no Herdr or Hide variables, so nothing reaches a live
//! Herdr or daemon.

use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;

/// `hide` with the account's places moved under `home`; on Windows the home
/// and the folders the default pipe and the folder locks resolve from.
pub(crate) fn isolated(home: &Path, state: &Path) -> Command {
    // The daemon `hide connect` starts is the `hided` beside it, and its start
    // has 10 s to show progress. A Windows job's first starts of that new
    // debug build took 6 to 18 s before its seat answered, three tests
    // starting it together, where a later start takes under a second
    // (with-hide/hide-private#264, #265, #212); it starts once first
    // (docs/TESTING.md, Writing a Rust test, rule 8).
    crate::stand_ins::ready_with_args(
        Path::new(env!("CARGO_BIN_EXE_hided")),
        &["node", "--version"],
    );
    isolated_program(env!("CARGO_BIN_EXE_hide"), home, state)
}

/// [`isolated`] for the build's `program`, or a copy of it.
pub(crate) fn isolated_program(program: impl AsRef<OsStr>, home: &Path, state: &Path) -> Command {
    let mut command = Command::new(program);
    for (key, _) in std::env::vars_os() {
        let upper = key.to_string_lossy().to_uppercase();
        if upper.starts_with("HERDR_") || upper.starts_with("HIDE_") {
            command.env_remove(key);
        }
    }
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("APPDATA", home.join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", home.join("AppData").join("Local"))
        .env("XDG_CONFIG_HOME", home.join("xdg-config"))
        .env_remove("XDG_STATE_HOME")
        .env("HIDE_STATE_DIR", state)
        .env("HIDE_TAILSCALE_BIN", home.join("no-tailscale"))
        .stdin(Stdio::null())
        .stderr(Stdio::inherit());
    command
}

/// Runs `hide` and reads its output to the end, bounded: on Windows a
/// daemon that inherited the CLI's output pipe would keep it open for its
/// whole life, which a caller sees as a `hide` that never answers.
fn run(command: &mut Command) -> (bool, Vec<u8>) {
    let mut child = command.stdout(Stdio::piped()).spawn().expect("hide starts");
    let mut stdout = child.stdout.take().unwrap();
    let (done, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        let _ = done.send(bytes);
    });
    let bytes = heard
        .recv_timeout(Duration::from_secs(30))
        .expect("hide's output did not end within 30 s: a process it started holds it open");
    (child.wait().expect("hide ends").success(), bytes)
}

pub(crate) fn json(command: &mut Command) -> (bool, Value) {
    let (ok, stdout) = run(command);
    let line = serde_json::from_slice(&stdout).unwrap_or_else(|error| {
        panic!(
            "hide printed no JSON line ({error}): {}",
            String::from_utf8_lossy(&stdout)
        )
    });
    (ok, line)
}

/// Whether the process that started at `started` under `pid` has not ended.
/// A Linux process that ended keeps its pid and start time in `/proc` until
/// its parent, or init once it is orphaned, reaps it, so a daemon `hide stop`
/// has ended still answers `start_time` for a while; `is_alive` is the
/// platform's account of a process that has not ended, and is what `hide`
/// itself asks of the daemon its state file names.
fn still_running(pid: u32, started: u64) -> bool {
    hide_platform::process::is_alive(pid)
        && hide_platform::process::start_time(pid).is_ok_and(|at| at == started)
}

/// Stops whatever daemon the test started, however it ends.
pub(crate) struct StopOnDrop<'a> {
    pub(crate) home: &'a Path,
    pub(crate) state: &'a Path,
}

impl Drop for StopOnDrop<'_> {
    fn drop(&mut self) {
        let _ = isolated(self.home, self.state).arg("stop").status();
    }
}

#[test]
fn connect_starts_the_daemon_beside_the_cli_and_stop_ends_it() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    // The folder `hide .` is typed in while no Hide runs.
    let project = dir.path().join("project");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir(&project).unwrap();
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };

    let (ok, connected) = json(isolated(&home, &state).arg("connect").current_dir(&project));
    assert!(ok, "hide connect failed: {connected}");
    assert_eq!(connected["ok"], true, "{connected}");
    let pid = connected["pid"].as_u64().expect("a daemon pid") as u32;
    let started = hide_platform::process::start_time(pid).expect("the daemon is running");
    let port = connected["port"].as_u64().expect("a daemon port");
    assert!(
        connected["url"]
            .as_str()
            .is_some_and(|url| url.starts_with(&format!("http://127.0.0.1:{port}/"))),
        "the URL names the daemon's loopback port: {connected}"
    );

    let (_, running) = json(isolated(&home, &state).args(["status", "--json"]));
    assert_eq!(running["running"], true, "{running}");
    assert_eq!(
        running["pid"], connected["pid"],
        "status names the daemon connect started"
    );

    // Windows renames and removes no folder a process works in, so the daemon
    // works in none of the operator's.
    let renamed = dir.path().join("renamed");
    std::fs::rename(&project, &renamed).expect("the folder is renamed while Hide runs");
    std::fs::remove_dir(&renamed).expect("the folder is removed while Hide runs");

    // `hide stop` answers once the daemon has ended, so its pid no longer
    // names the process that started then.
    let (stopped, _) = run(isolated(&home, &state).arg("stop"));
    assert!(stopped, "hide stop failed");
    assert!(
        !still_running(pid, started),
        "hide stop leaves no daemon running"
    );
    let (_, after) = json(isolated(&home, &state).args(["status", "--json"]));
    assert_eq!(after["running"], false, "{after}");
}

/// `hide serve` runs the `hided` beside it in its own stead: on Unix it
/// becomes that program under the same pid, on Windows it waits for it, and on
/// both `hide stop` has the daemon stop itself and it ends with it.
#[test]
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn serve_runs_the_daemon_beside_the_cli_and_ends_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };

    let mut serve = isolated(&home, &state)
        .args(["serve", "--keep-alive"])
        .stdout(Stdio::null())
        .spawn()
        .expect("hide serve starts");
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let running = loop {
        let (_, status) = json(isolated(&home, &state).args(["status", "--json"]));
        if status["running"] == true {
            break status;
        }
        if let Some(ended) = serve.try_wait().unwrap() {
            panic!("hide serve ended with {ended} before its daemon ran");
        }
        assert!(
            std::time::Instant::now() < deadline,
            "hide serve's daemon did not run within 30 s: {status}"
        );
        std::thread::sleep(Duration::from_millis(50)); // wait-ok: the next ask of whether the daemon hide serve started is running
    };
    let pid = running["pid"].as_u64().expect("a daemon pid") as u32;
    // The daemon is `hided`, not code inside `hide`.
    #[cfg(unix)]
    assert_eq!(pid, serve.id(), "hide serve became the daemon");
    #[cfg(windows)]
    assert_ne!(pid, serve.id(), "hide serve waits for the hided it started");
    let program = hide_platform::process::image_path(pid).expect("the daemon's program");
    assert_eq!(
        program.file_stem().and_then(|name| name.to_str()),
        Some("hided"),
        "{}",
        program.display()
    );

    let (stopped, _) = run(isolated(&home, &state).arg("stop"));
    assert!(stopped, "hide stop failed");
    let ended = serve.wait().expect("hide serve ends");
    // The daemon stopped itself, its saves written; one ended from outside
    // would answer with no success of its own.
    assert!(ended.success(), "hide serve ended with {ended}");
}

/// A state folder named from the folder the command is typed in, as
/// `HIDE_STATE_DIR=state hide connect` does: the daemon, which works in its
/// state folder and not in that one, keeps its state where the command looks
/// for it.
#[test]
fn connect_finds_the_daemon_of_a_state_folder_named_from_where_it_is_typed() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };
    let (ok, connected) = json(
        isolated(&home, Path::new("state"))
            .current_dir(dir.path())
            .arg("connect"),
    );
    assert!(ok, "hide connect failed: {connected}");
    assert!(!state.join("state").exists(), "a state folder in its own");
    let (_, running) = json(isolated(&home, &state).args(["status", "--json"]));
    assert_eq!(running["pid"], connected["pid"], "{running}");
}

/// Runs `hide` to the end and returns its exit status and what it printed on
/// each stream.
fn finished(command: &mut Command) -> (Option<i32>, String, String) {
    let output = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("hide runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// An invalid value for a key none of `stop` and `status` read: an opener
/// that is no file, a port that is no number, a keep-alive that is no flag.
fn unrelated_invalid(command: &mut Command, home: &Path) {
    command
        .env("HIDE_OPEN_COMMAND", home.join("no-opener"))
        .env("HIDE_PORT", "abc")
        .env("HIDE_KEEP_ALIVE", "maybe");
}

#[test]
fn stop_and_status_json_ignore_a_key_they_do_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };
    let (ok, connected) = json(isolated(&home, &state).arg("connect"));
    assert!(ok, "hide connect failed: {connected}");
    let pid = connected["pid"].as_u64().expect("a daemon pid") as u32;
    let started = hide_platform::process::start_time(pid).expect("the daemon is running");

    let mut status = isolated(&home, &state);
    status.args(["status", "--json"]);
    unrelated_invalid(&mut status, &home);
    let (code, out, err) = finished(&mut status);
    assert_eq!(code, Some(0), "status --json refused: {err}");
    let running: Value = serde_json::from_str(out.trim()).expect("one JSON line");
    assert_eq!(running["running"], true, "{running}");
    assert_eq!(running["pid"], connected["pid"], "{running}");

    let mut stop = isolated(&home, &state);
    stop.arg("stop");
    unrelated_invalid(&mut stop, &home);
    let (code, _, err) = finished(&mut stop);
    assert_eq!(code, Some(0), "hide stop refused: {err}");
    assert!(!still_running(pid, started), "hide stop ended the daemon");
}

#[test]
fn status_reads_the_idle_time_and_names_it_when_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();

    let mut ignored = isolated(&home, &state);
    ignored.arg("status");
    unrelated_invalid(&mut ignored, &home);
    let (code, out, err) = finished(&mut ignored);
    assert_eq!(code, Some(0), "status refused: {err}");
    assert_eq!(out.trim(), "Hide is not running");

    let mut refused = isolated(&home, &state);
    refused.arg("status").env("HIDE_IDLE_SECS", "0");
    let (code, out, err) = finished(&mut refused);
    assert_eq!(code, Some(2), "{out}");
    assert_eq!(err.trim(), "HIDE_IDLE_SECS: invalid");
}

#[test]
fn an_invalid_state_folder_key_is_refused_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();

    for args in [&["stop"][..], &["status", "--json"][..], &["status"][..]] {
        let mut empty = isolated(&home, &state);
        empty.args(args).env("HIDE_STATE_DIR", "");
        let (code, out, err) = finished(&mut empty);
        assert_eq!(code, Some(2), "{args:?}: {out}");
        assert_eq!(err.trim(), "HIDE_STATE_DIR: empty", "{args:?}");

        let mut homeless = isolated(&home, &state);
        homeless
            .args(args)
            .env_remove(hide_platform::host::HOME_VARIABLE);
        unrelated_invalid(&mut homeless, &home);
        let (code, out, err) = finished(&mut homeless);
        assert_eq!(code, Some(2), "{args:?}: {out}");
        assert_eq!(
            err.trim(),
            format!("{}: missing", hide_platform::host::HOME_VARIABLE),
            "{args:?}: only the key the command reads is named"
        );
    }
}

#[test]
fn a_command_on_the_daemons_whole_configuration_still_refuses_any_invalid_key() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();

    let mut connect = isolated(&home, &state);
    connect.arg("connect");
    unrelated_invalid(&mut connect, &home);
    let (code, _, err) = finished(&mut connect);
    assert_eq!(code, Some(2), "{err}");
    for key in ["HIDE_OPEN_COMMAND", "HIDE_PORT", "HIDE_KEEP_ALIVE"] {
        assert!(
            err.contains(&format!("{key}: invalid")),
            "{key} unreported: {err}"
        );
    }
}

/// What the core's login item runs, started with the folder's marker gone, as
/// launchd does once more when the core ends right after `hide stop` took the
/// marker (with-hide/hide#3284): it ends at once and no core runs.
#[test]
fn a_login_items_start_without_its_marker_ends_and_runs_no_core() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();

    let mut login = isolated_program(env!("CARGO_BIN_EXE_hided"), &home, &state);
    login.args(["core-login", "--state-dir"]).arg(&state);
    let (code, _, err) = finished(&mut login);
    assert_eq!(code, Some(0), "{err}");
    assert!(
        !state.join("hided.json").exists(),
        "a core ran on a folder whose marker is gone"
    );
}

/// Lets every account read `folder`, as a folder an earlier build made with
/// the umask's mode was.
fn open_to_others(folder: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        let status = Command::new("icacls")
            .arg(folder)
            .args(["/grant", "Everyone:(R)"])
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }
    assert!(!hide_platform::fs::private::is_private(folder).unwrap());
}

/// A state folder an earlier build left open to other accounts, as a device
/// helper's bridge folder left `~/.hide/state`, is closed by the connect
/// that starts the daemon on it, before any store reads it: the delivery
/// ledger refuses a folder others can read.
#[test]
fn connect_closes_a_state_folder_an_earlier_build_left_open() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(state.join("workspace-bridges")).unwrap();
    open_to_others(&state);
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };
    let (ok, connected) = json(isolated(&home, &state).arg("connect"));
    assert!(ok, "hide connect failed: {connected}");
    assert!(hide_platform::fs::private::is_private(&state).unwrap());
}

/// Runs `hide <word>` as a person does who does not run it as administrator,
/// which the Windows runner's account does: `runas` gives the program the
/// token of an ordinary user, and a console of its own, so what it printed,
/// its output and then its errors, goes through files.
#[cfg(windows)]
fn as_an_ordinary_user(
    home: &Path,
    state: &Path,
    folder: &Path,
    word: &str,
) -> (bool, [String; 2]) {
    let (script, output, errors, done) = (
        folder.join("ordinary.cmd"),
        folder.join("output"),
        folder.join("errors"),
        folder.join("exit"),
    );
    for old in [&output, &errors, &done] {
        let _ = std::fs::remove_file(old);
    }
    let hide = isolated(home, state);
    let mut lines = "@echo off\r\n".to_owned();
    for (key, value) in hide.get_envs() {
        let (key, value) = (key.to_string_lossy(), value.unwrap_or_default());
        lines += &format!("set \"{key}={}\"\r\n", value.to_string_lossy());
    }
    // The exit code is renamed into its place once it is written whole.
    lines += &format!(
        "\"{}\" {word} > \"{}\" 2> \"{}\"\r\n> \"{done}.part\" echo %ERRORLEVEL%\r\nmove /y \"{done}.part\" \"{done}\" > nul\r\n",
        hide.get_program().to_string_lossy(),
        output.display(),
        errors.display(),
        done = done.display(),
    );
    std::fs::write(&script, lines).unwrap();
    let started = Command::new("runas")
        .arg("/trustlevel:0x20000")
        .arg(format!("cmd.exe /c {}", script.display()))
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(started.success(), "runas: {started}");
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let code = loop {
        if let Ok(code) = std::fs::read_to_string(&done) {
            break code;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "hide {word} did not end as an ordinary user"
        );
        std::thread::sleep(Duration::from_millis(50)); // wait-ok: the next look at whether the command runas started has ended
    };
    (
        code.trim() == "0",
        [output, errors].map(|file| std::fs::read_to_string(file).unwrap()),
    )
}

/// The answer of [`as_an_ordinary_user`]'s `hide connect`.
#[cfg(windows)]
fn connect_as_an_ordinary_user(home: &Path, state: &Path, folder: &Path) -> (bool, Value) {
    let (ok, [answer, errors]) = as_an_ordinary_user(home, state, folder, "connect");
    let line = answer.lines().next_back().unwrap_or_default();
    (
        ok,
        serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {answer}\n{errors}")),
    )
}

/// Runs `work` with this process making things as one a person ran as
/// administrator does, and so do the programs it starts: what it makes with
/// no owner named is the Administrators group's, and what it makes with no
/// access list named, its processes among them, is open to that group and the
/// system alone. The Windows runner's own process is elevated and makes
/// everything its account's.
#[cfg(windows)]
fn as_an_elevated_desktop_process<T>(work: impl FnOnce() -> T) -> T {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation,
        SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_DEFAULT_DACL, TOKEN_OWNER, TOKEN_QUERY,
        TokenDefaultDacl, TokenOwner,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let failed = || std::io::Error::last_os_error();
    let set = |token: HANDLE, class: i32, value: *const c_void, size: usize| {
        // SAFETY: `value` points at the structure `class` names, of `size`
        // bytes, and what it points at outlives the call.
        let done = unsafe { SetTokenInformation(token, class, value, size as u32) };
        assert_ne!(done, 0, "{}", failed());
    };
    let read = |token: HANDLE, class: i32| {
        let mut size = 0_u32;
        // SAFETY: a size query with no buffer.
        unsafe { GetTokenInformation(token, class, std::ptr::null_mut(), 0, &mut size) };
        let mut buffer = vec![0_u64; (size as usize).div_ceil(8)];
        // SAFETY: `buffer` holds at least `size` writable bytes.
        let done = unsafe {
            GetTokenInformation(token, class, buffer.as_mut_ptr().cast(), size, &mut size)
        };
        assert_ne!(done, 0, "{}", failed());
        buffer
    };

    let mut token = std::ptr::null_mut();
    // SAFETY: the current-process pseudo handle is always valid.
    let opened = unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_DEFAULT | TOKEN_QUERY,
            &mut token,
        )
    };
    assert_ne!(opened, 0, "{}", failed());
    let (owner, dacl) = (read(token, TokenOwner), read(token, TokenDefaultDacl));
    let text: Vec<u16> = "O:BAD:(A;;GA;;;BA)(A;;GA;;;SY)\0".encode_utf16().collect();
    let mut descriptor = std::ptr::null_mut();
    let mut elevated = TOKEN_OWNER {
        Owner: std::ptr::null_mut(),
    };
    let mut open = TOKEN_DEFAULT_DACL {
        DefaultDacl: std::ptr::null_mut(),
    };
    let (mut present, mut defaulted) = (0, 0);
    // SAFETY: `text` is NUL-terminated, `descriptor` receives a LocalAlloc
    // buffer freed below, and the owner and the list lie inside it.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        ) != 0
            && GetSecurityDescriptorOwner(descriptor, &mut elevated.Owner, &mut defaulted) != 0
            && GetSecurityDescriptorDacl(
                descriptor,
                &mut present,
                &mut open.DefaultDacl,
                &mut defaulted,
            ) != 0
    };
    assert!(made, "{}", failed());
    set(
        token,
        TokenOwner,
        (&raw const elevated).cast(),
        size_of_val(&elevated),
    );
    set(
        token,
        TokenDefaultDacl,
        (&raw const open).cast(),
        size_of_val(&open),
    );
    let done = work();
    set(
        token,
        TokenOwner,
        owner.as_ptr().cast(),
        size_of::<TOKEN_OWNER>(),
    );
    set(
        token,
        TokenDefaultDacl,
        dacl.as_ptr().cast(),
        size_of::<TOKEN_DEFAULT_DACL>(),
    );
    // SAFETY: the buffer came from the conversion above, the handle is open
    // and owned here, and neither is used after this.
    unsafe {
        LocalFree(descriptor);
        CloseHandle(token);
    }
    done
}

/// An account's first Hide is run as administrator, and Hide is then opened
/// as usual: while the first one's daemon still runs, as it does for ten
/// minutes after its window closed, the start neither opens it nor starts a
/// second and names the command that ends it, which an ordinary terminal is
/// told to run elsewhere. Once it ended, the start has a daemon of its own on
/// the folder the first one made.
#[cfg(windows)]
#[test]
fn an_ordinary_start_leaves_an_administrators_daemon_alone_and_opens_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = home.join(".hide").join("state");
    std::fs::create_dir_all(&home).unwrap();
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };
    let (ok, first) =
        as_an_elevated_desktop_process(|| json(isolated(&home, &state).arg("connect")));
    assert!(ok, "hide connect failed as administrator: {first}");

    let (ok, beside) = connect_as_an_ordinary_user(&home, &state, dir.path());
    assert!(!ok, "beside the administrator's daemon: {beside}");
    assert_eq!(beside["reason"], "running_as_administrator", "{beside}");
    for (word, answers) in [("stop", false), ("status", true)] {
        let (ok, said) = as_an_ordinary_user(&home, &state, dir.path(), word);
        assert_eq!(ok, answers, "hide {word}: {said:?}");
        assert!(
            said.concat().contains("running as administrator"),
            "hide {word}: {said:?}"
        );
    }
    let (_, running) = json(isolated(&home, &state).args(["status", "--json"]));
    assert_eq!(running["pid"], first["pid"], "{running}");

    // This test's process is elevated, as a terminal opened as administrator.
    let command = beside["command"].as_str().expect("a command to run");
    let (stopped, said) = run(isolated_program("powershell.exe", &home, &state).args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        command,
    ]));
    assert!(stopped, "{command}: {}", String::from_utf8_lossy(&said));
    let (ok, after) = connect_as_an_ordinary_user(&home, &state, dir.path());
    assert!(ok, "after the administrator's daemon: {after}");
    assert_ne!(after["pid"], first["pid"], "{after}");
}

/// An account whose first Hide, of 1.5.6 or earlier, ran as administrator:
/// `~/.hide` belongs to the administrators, or the connect lock alone does in
/// a folder a device's helper had made, and an ordinary start is refused.
/// `hide connect` says why, with the command that gives the folder back, and
/// once a person ran it in a terminal opened as administrator the next start
/// opens. A folder a link in it leads to keeps its owner.
#[cfg(windows)]
#[test]
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn connect_names_the_command_that_gives_back_a_folder_an_elevated_hide_made() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let made = home.join(".hide");
    let state = made.join("state");
    let linked = dir.path().join("linked");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::create_dir(&linked).unwrap();
    hide_platform::fs::private::restrict_to_owner(&made).unwrap();
    hide_platform::fs::link::create_link(&linked, &made.join("link")).unwrap();
    let give = |path: &Path, owner: &str| {
        let set = Command::new("icacls")
            .arg(path)
            .args(["/setowner", owner])
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(set.success(), "{}: {set}", path.display());
    };
    let account = std::env::var("USERNAME").unwrap();
    const ADMINISTRATORS: &str = "*S-1-5-32-544";
    for path in [&made, &state] {
        give(path, &account);
    }
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };
    let lock = state.join("connect.lock");
    std::fs::write(&lock, "").unwrap();
    give(&lock, ADMINISTRATORS);
    let (ok, refused) = connect_as_an_ordinary_user(&home, &state, dir.path());
    assert!(!ok, "an ordinary start took the lock: {refused}");
    assert_eq!(
        refused["command"],
        hide_platform::fs::private::give_back_command(&state),
        "{refused}"
    );

    for path in [&made, &state, &linked] {
        give(path, ADMINISTRATORS);
    }
    let (ok, refused) = connect_as_an_ordinary_user(&home, &state, dir.path());
    assert!(!ok, "an ordinary start took the folder: {refused}");
    assert_eq!(refused["reason"], "made_as_administrator", "{refused}");
    let command = refused["command"].as_str().expect("a command to run");
    let given = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", command])
        .output()
        .unwrap();
    assert!(given.status.success(), "{command}: {given:?}");

    let (ok, connected) = connect_as_an_ordinary_user(&home, &state, dir.path());
    assert!(ok, "the folder given back is still refused: {connected}");
    let owner = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "(Get-Acl -LiteralPath '{}').GetOwner([Security.Principal.SecurityIdentifier]).Value",
            linked.display()
        ))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&owner.stdout).trim(),
        "S-1-5-32-544"
    );
}

/// A state folder that is a link is refused before anything is written
/// through it, its log included, so no daemon starts on it, and `hide
/// connect` names it.
#[test]
fn connect_refuses_a_state_folder_that_is_a_link_and_starts_no_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let target = dir.path().join("elsewhere");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir(&target).unwrap();
    hide_platform::fs::link::create_link(&target, &state).unwrap();
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };
    let (ok, refused) = json(isolated(&home, &state).arg("connect"));
    assert!(!ok, "hide connect started on a link: {refused}");
    assert_eq!(refused["reason"], "start_failed", "{refused}");
    assert!(
        refused["detail"]
            .as_str()
            .is_some_and(|detail| detail.contains("is a link or not a folder")),
        "{refused}"
    );
    for name in ["connect.lock", "hided.lock", "hided.json", "Logs"] {
        assert!(
            !target.join(name).exists(),
            "{name} was written through the link"
        );
    }
}
