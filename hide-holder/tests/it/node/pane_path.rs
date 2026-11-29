//! A pane finds what Hide's own check found (with-hide/hide#3000): the
//! program an agent's start looks for on the account's search
//! (`hide_platform::programs::find_cli`, what `hide_ai::resolve_start`
//! answers the spawn's probe from) is the program the pane's shell runs by
//! that name, whatever environment the process that runs the node was
//! started with.
//!
//! One row per way a core or a device's node starts, each giving the node
//! the environment that way gives a process: a login item (launchd,
//! `systemd --user`, a Task Scheduler task), an SSH helper, a WSL
//! distribution. The node runs in a process of its own (the `pane_path`
//! role) with only that environment, through hide-node's own `LocalPanes`,
//! which this machine's engine, a guest node and a device's node all run,
//! so the device and guest forms are the same rows; a core the app opened
//! starts its node the same way with the desktop host's environment, which
//! holds more than any row here. The rows differ only by the environment:
//! nothing in a node branches on which way started it, and these hold that
//! no row's start needs a folder another row's has.
//!
//! The fixture home holds two programs: one in `~/.local/bin`, an install
//! folder the probe always searches, and on Unix one in a folder that only
//! the login shell's `PATH` reaches (`~/.profile` puts it there, as
//! Ubuntu's does for `~/.local/bin`). Each row asserts the probe finds the
//! programs that row's environment lets it find, and the pane runs each.
//! The rows' panes run a plain `/bin/sh`, not a login shell, except the
//! launchd rows', which run the account's own shell through Hide's shell
//! integration as a terminal pane and an agent's pane Hide opens do: a login
//! shell on macOS, which rebuilds its `PATH` from the login files itself.

use super::*;

/// The variables the `pane_path` role reads besides the node's own: the
/// programs it asks for, and whether its pane runs the account's shell
/// rather than `/bin/sh`: as a terminal pane does (`account`, the node's own
/// shell launch) or as an agent's pane does (`account-agent`: the shell
/// launch the node answers, as the program and the variables the core
/// starts the pane with).
const PROGRAMS: &str = "HIDE_HOLDER_TEST_PATH_PROGRAMS";
const PANE_SHELL: &str = "HIDE_HOLDER_TEST_PATH_SHELL";

/// A program in an install folder the probe searches on every system.
const IN_INSTALL_FOLDER: &str = "hide-usual-agent";
/// A program in a folder only the login shell's startup file names.
#[cfg(unix)]
const IN_PROFILE_FOLDER: &str = "hide-profile-agent";
/// A program in a folder a guarded startup-file block names, by a name the
/// system ships too (macOS's `/usr/bin/cal`).
#[cfg(unix)]
const IN_GUARDED_FOLDER: &str = "cal";

/// Per program, what the probe found and whether the pane ran it.
#[derive(Debug)]
struct Found {
    program: String,
    probe: Option<PathBuf>,
    ran: bool,
}

/// Writes `name` into `folder` as a program that prints `ran:<name>`.
fn install(folder: &Path, name: &str) {
    std::fs::create_dir_all(folder).unwrap();
    if cfg!(windows) {
        std::fs::write(
            folder.join(format!("{name}.cmd")),
            format!("@echo ran:{name}\r\n"),
        )
        .unwrap();
    } else {
        let file = folder.join(name);
        std::fs::write(&file, format!("#!/bin/sh\necho \"ran:{name}\"\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

/// The home every row starts from: the two programs, and on Unix the
/// startup file a login shell reads that names the second one's folder.
fn account(folder: &Folder) -> Vec<&'static str> {
    let home = folder.home.path();
    install(&home.join(".local").join("bin"), IN_INSTALL_FOLDER);
    #[allow(unused_mut)]
    let mut programs = vec![IN_INSTALL_FOLDER];
    #[cfg(unix)]
    {
        install(&home.join("profile-bin"), IN_PROFILE_FOLDER);
        std::fs::write(
            home.join(".profile"),
            "PATH=\"$HOME/profile-bin:$PATH\"\nexport PATH\n",
        )
        .unwrap();
        programs.push(IN_PROFILE_FOLDER);
    }
    programs
}

/// Runs the node of one row in a process whose environment is cleared to
/// `environment` and reads what it found; what the node logs goes to
/// [`node_log`].
fn run_row(folder: &Folder, programs: &[&str], environment: &[(&str, OsString)]) -> Row {
    let answer = folder.home.path().join("found.txt");
    let log = std::fs::File::create(node_log(folder)).unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    #[allow(clippy::disallowed_methods)]
    // env_clear: a row's environment is built from nothing, as the way it
    // names gives a process; the Windows row names the login variables.
    command
        .args(["--exact", "role::play", "--nocapture", "--test-threads=1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .env_clear()
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .env(ROLE, "pane_path")
        .env(NODE_HOME, folder.home.path())
        .env(NODE_STATE, &folder.state)
        .env(NODE_READY, &answer)
        .env(PROGRAMS, programs.join(","));
    if let Some(conpty) = std::env::var_os(crate::support::CONPTY_VARIABLE) {
        command.env(crate::support::CONPTY_VARIABLE, conpty);
    }
    let mut child = Spawned(command.spawn().unwrap());
    let log = LogOnFailure(folder);
    wait_until("the row's node to end", || {
        child.0.try_wait().unwrap().is_some()
    });
    drop(log);
    assert!(
        child.0.wait().unwrap().success(),
        "the row's node failed:\n{}",
        std::fs::read_to_string(node_log(folder)).unwrap_or_default()
    );
    let answer = std::fs::read_to_string(answer).unwrap();
    let mut lines = answer.lines();
    let start_took = Duration::from_millis(lines.next().unwrap().parse().unwrap());
    let found = lines
        .map(|line| {
            let mut words = line.split('\t');
            let program = words.next().unwrap().to_owned();
            let probe = words.next().unwrap();
            Found {
                program,
                probe: (!probe.is_empty()).then(|| PathBuf::from(probe)),
                ran: words.next() == Some("ran"),
            }
        })
        .collect();
    let row = Row { start_took, found };
    assert!(
        row.start_took < HANG_LIMIT,
        "the pane's start waited {:?}",
        row.start_took
    );
    row
}

/// Prints a row's node log when the row fails before the node answers.
struct LogOnFailure<'a>(&'a Folder);

impl Drop for LogOnFailure<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            eprintln!(
                "the row's node log:\n{}",
                std::fs::read_to_string(node_log(self.0)).unwrap_or_default()
            );
        }
    }
}

/// What a row's node answered: how long its pane's start took, and per
/// program what the probe found and whether the pane ran it.
struct Row {
    start_took: Duration,
    found: Vec<Found>,
}

/// Where a row's node writes its log.
fn node_log(folder: &Folder) -> PathBuf {
    folder.home.path().join("node.log")
}

/// The `pane_path` role: a node whose process has only the environment its
/// row gave it asks the probe for each program, starts a shell pane, runs
/// each program there by name, and writes what it found.
pub fn pane_path_role() {
    let home = PathBuf::from(std::env::var_os(NODE_HOME).unwrap());
    let state = PathBuf::from(std::env::var_os(NODE_STATE).unwrap());
    let answer = PathBuf::from(std::env::var_os(NODE_READY).unwrap());
    let programs: Vec<String> = std::env::var(PROGRAMS)
        .unwrap()
        .split(',')
        .map(str::to_owned)
        .collect();
    let Node {
        service,
        holders,
        screens,
        reports: _reports,
        owner,
    } = Node::start(&home, &state);
    drop(owner);
    let service = Arc::new(service);
    let holders = Arc::new(holders);
    let form = std::env::var(PANE_SHELL).unwrap_or_default();
    let pane_shell = match form.as_str() {
        "account" | "account-agent" => PaneShell::Account {
            home: home.clone(),
            user: hide_host::shell_integration::UserShell::of_process(),
        },
        _ => PaneShell::Fixed(shell()),
    };
    let engine = Arc::new(LocalPanes::new(
        Arc::clone(&holders),
        Arc::clone(&service),
        pane_shell,
    ))
    .own(Duration::from_secs(5))
    .unwrap();
    let pane = "w1:p1";
    // An agent's pane: the core starts it with the node's shell launch as
    // its program and the launch's variables as its own
    // (`hide-core`'s `checkout_owner::open::replace_tab`).
    let (program, env) = if form == "account-agent" {
        let launch = engine
            .shell_launch()
            .expect("the account's shell has Hide's integration");
        (Some(launch.command), launch.env.into_iter().collect())
    } else {
        (None, Vec::new())
    };
    // The pane starts before anything else in this process asks the login
    // shell, so its start is the one that waits for it.
    let starting = Instant::now();
    start_pane(
        &*engine,
        &HolderStart {
            pane: pane.to_owned(),
            program,
            cwd: hide_platform::path::to_wire(&home).unwrap(),
            env,
            rows: SIZE.rows,
            cols: SIZE.cols,
            notice: None,
        },
    )
    .unwrap();
    let start_took = starting.elapsed();
    // Its screen is asked for once it runs: a screen asked for while the
    // start still waits for the shell gives up after its own ten seconds.
    service.control(TerminalControl::Attach {
        pane: pane.to_owned(),
        size: None,
        manual: false,
    });
    screens.first_full(pane);
    let mut typed = Vec::new();
    for name in &programs {
        typed.extend_from_slice(name.as_bytes());
        typed.push(b'\r');
    }
    typed.extend_from_slice(print_ok());
    service.type_into(
        KeyTarget::Pane(pane.to_owned()),
        ScreenInput::Keys(typed),
        0,
    );
    screens.wait_drawn_after(pane, 0, "hide-ok");
    let text = match holders.read(pane, 200).unwrap() {
        Answer::Text { text, .. } => text,
        other => panic!("a read answered {other:?}"),
    };
    let probed: Vec<Option<PathBuf>> = programs
        .iter()
        .map(|name| hide_platform::programs::find_cli(name).map(|found| found.into_path()))
        .collect();
    // How long the pane's start took, then one line per program: its name,
    // where the probe found it (empty for nowhere) and whether the pane ran
    // it.
    let found: String = std::iter::once(format!("{}\n", start_took.as_millis()))
        .chain(programs.iter().zip(probed).map(|(program, probe)| {
            let probe = probe.map(|path| path.to_string_lossy().into_owned());
            let ran = if text.contains(&format!("ran:{program}")) {
                "ran"
            } else {
                "not_run"
            };
            format!("{program}\t{}\t{ran}\n", probe.unwrap_or_default())
        }))
        .collect();
    engine.terminate(pane).unwrap();
    service.close();
    std::fs::write(answer, found).unwrap();
}

/// Each program `expected` names is found by the probe and run by the pane.
fn assert_found(row: &str, found: &[Found], expected: &[&str]) {
    for name in expected {
        let program = found
            .iter()
            .find(|found| found.program == *name)
            .unwrap_or_else(|| panic!("{row}: {name} was not asked"));
        assert!(
            program.probe.is_some(),
            "{row}: the probe did not find {name}: {found:?}"
        );
        assert!(
            program.ran,
            "{row}: the probe found {name} at {:?} and the pane did not run it",
            program.probe
        );
    }
}

/// The account's variables a Unix login item, an SSH session or a WSL
/// command gives every process (`HOME`, `USER`, `LOGNAME`, `SHELL`), with
/// `path` as its `PATH`. The fixture's login shell is `/bin/sh`, which
/// reads `~/.profile` as Ubuntu's default shell does.
#[cfg(unix)]
fn unix_row(folder: &Folder, path: &str) -> Vec<(&'static str, OsString)> {
    vec![
        ("HOME", folder.home.path().into()),
        ("USER", "hide-test".into()),
        ("LOGNAME", "hide-test".into()),
        ("SHELL", "/bin/sh".into()),
        ("PATH", path.into()),
    ]
}

/// A core a `systemd --user` unit starts: the unit gives `HOME`, and the
/// user manager adds the account's variables and its own default `PATH`
/// (systemd.exec(5), Environment Variables in Spawned Processes).
#[cfg(unix)]
#[test]
fn a_pane_of_a_core_systemd_started_runs_what_the_probe_found() {
    let folder = Folder::new();
    let programs = account(&folder);
    let row = unix_row(&folder, "/usr/local/bin:/usr/bin:/bin");
    let found = run_row(&folder, &programs, &row).found;
    assert_found("systemd --user", &found, &programs);
}

/// A core a launchd agent starts: the item gives `HOME`, and launchd its
/// default `PATH` (launchd.plist(5)). Its pane runs the account's shell
/// (bash) through Hide's shell integration, in `form`, a terminal's or an
/// agent's: on macOS a login shell, which rebuilds its `PATH` from the login
/// files, where a guarded block (`pnpm setup` writes one) puts its folder
/// first only when it is not on the `PATH` yet. That folder holds a `cal`,
/// which macOS also ships in `/usr/bin`: the probe finds the guarded copy,
/// and so must the pane, which it would not if it started from the probe's
/// answer, since `path_helper` then puts the system's folders first and the
/// guard keeps its folder behind them. A program only in an install folder
/// no startup file names is not found by a macOS login-shell pane
/// (`docs/install/systems.md`), so this row asks the pane for it only where
/// the pane's shell is not a login shell.
#[cfg(unix)]
fn launchd_row(form: &str) {
    use std::io::Write;
    let folder = Folder::new();
    let mut programs = account(&folder);
    install(&folder.home.path().join("guarded-bin"), IN_GUARDED_FOLDER);
    let mut profile = std::fs::OpenOptions::new()
        .append(true)
        .open(folder.home.path().join(".profile"))
        .unwrap();
    profile
        .write_all(
            b"case \":$PATH:\" in\n  *\":$HOME/guarded-bin:\"*) ;;\n  \
              *) PATH=\"$HOME/guarded-bin:$PATH\"; export PATH ;;\nesac\n",
        )
        .unwrap();
    programs.push(IN_GUARDED_FOLDER);
    let mut row = unix_row(&folder, "/usr/bin:/bin:/usr/sbin:/sbin");
    row.retain(|(name, _)| *name != "SHELL");
    row.push(("SHELL", "/bin/bash".into()));
    row.push((PANE_SHELL, form.into()));
    let found = run_row(&folder, &programs, &row).found;
    let expected: Vec<&str> = programs
        .iter()
        .copied()
        .filter(|name| {
            !(hide_platform::host::TERMINAL_SHELL_IS_LOGIN && *name == IN_INSTALL_FOLDER)
        })
        .collect();
    assert_found(&format!("launchd, {form}"), &found, &expected);
}

/// A terminal pane of a core launchd started: [`launchd_row`].
#[cfg(unix)]
#[test]
fn a_pane_of_a_core_launchd_started_runs_what_the_probe_found_in_the_account_shell() {
    launchd_row("account");
}

/// An agent's pane of a core launchd started, which the core starts with the
/// node's shell launch as its program: [`launchd_row`].
#[cfg(unix)]
#[test]
fn an_agent_pane_of_a_core_launchd_started_runs_what_the_probe_found() {
    launchd_row("account-agent");
}

/// A device's node an SSH command starts: sshd gives the account's
/// variables and OpenSSH's standard `PATH`, and runs no login shell
/// (sshd(8), LOGIN PROCESS).
#[cfg(unix)]
#[test]
fn a_pane_of_a_node_an_ssh_command_started_runs_what_the_probe_found() {
    let folder = Folder::new();
    let programs = account(&folder);
    let row = unix_row(&folder, "/usr/bin:/bin");
    let found = run_row(&folder, &programs, &row).found;
    assert_found("ssh", &found, &programs);
}

/// A node `wsl.exe` starts in a distribution: the account's variables, the
/// distribution's default `PATH` with the Windows folders after it, and no
/// login shell.
#[cfg(unix)]
#[test]
fn a_pane_of_a_node_wsl_started_runs_what_the_probe_found() {
    let folder = Folder::new();
    let programs = account(&folder);
    let row = unix_row(
        &folder,
        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/mnt/c/Windows/system32:/mnt/c/Windows",
    );
    let found = run_row(&folder, &programs, &row).found;
    assert_found("wsl", &found, &programs);
}

/// A core a launch with no `SHELL` starts (a login item's environment
/// stripped further): there is no login shell to ask, and the pane still
/// runs what the probe found in an install folder.
#[cfg(unix)]
#[test]
fn a_pane_of_a_core_with_only_home_runs_what_the_probe_found() {
    let folder = Folder::new();
    let programs = account(&folder);
    let row = vec![("HOME", OsString::from(folder.home.path()))];
    let found = run_row(&folder, &programs, &row).found;
    assert_found("HOME only", &found, &[IN_INSTALL_FOLDER]);
}

/// A core whose login shell never answers: the pane's start waits for the
/// shell's deadline (ten seconds) and no longer, starts with what the probe
/// itself searches then (this process's `PATH` and the install folders), and
/// the node logs why; nothing about it reaches the pane.
#[cfg(unix)]
#[test]
fn a_pane_of_a_core_whose_login_shell_never_answers_starts_at_the_deadline() {
    let folder = Folder::new();
    let programs = account(&folder);
    let shell = folder.home.path().join("never-answers");
    std::fs::write(&shell, "#!/bin/sh\nexec sleep 3600\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut row = unix_row(&folder, "/usr/bin:/bin");
    row.retain(|(name, _)| *name != "SHELL");
    row.push(("SHELL", shell.into()));
    let answer = run_row(&folder, &programs, &row);
    assert_found(
        "a login shell that never answers",
        &answer.found,
        &[IN_INSTALL_FOLDER],
    );
    // It waited for the shell, and not past its deadline by more than a
    // pane's own start.
    assert!(
        answer.start_took >= Duration::from_secs(5),
        "the pane started in {:?}, without asking the shell",
        answer.start_took
    );
    assert!(
        answer.start_took < HANG_LIMIT,
        "the pane's start waited {:?} for a shell that never answers",
        answer.start_took
    );
    let log = std::fs::read_to_string(node_log(&folder)).unwrap();
    assert!(
        log.contains("platform.login_shell_unread"),
        "the node did not log the unanswered shell:\n{log}"
    );
}

/// A core a Task Scheduler task, or a node a Windows SSH session, starts,
/// with its environment cleared to the login variables every Windows
/// process needs (`hide_platform::process::LOGIN_CHILD_VARIABLES`), the
/// profile folder the fixture's and a `PATH` of the system's folders alone:
/// the program the probe finds in an install folder under the profile is
/// the one the pane runs.
#[cfg(windows)]
#[test]
fn a_pane_of_a_core_a_task_started_runs_what_the_probe_found() {
    let folder = Folder::new();
    let programs = account(&folder);
    let root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let path = std::env::join_paths([root.join("System32"), root.clone()]).unwrap();
    let mut row: Vec<(&str, OsString)> = hide_platform::process::LOGIN_CHILD_VARIABLES
        .iter()
        .filter(|name| !matches!(**name, "PATH" | "USERPROFILE"))
        .filter_map(|name| Some((*name, std::env::var_os(name)?)))
        .collect();
    row.push(("USERPROFILE", folder.home.path().into()));
    row.push(("PATH", path));
    let found = run_row(&folder, &programs, &row).found;
    assert_found("task", &found, &programs);
}
