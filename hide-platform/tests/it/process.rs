//! The contract of `hide_platform::process`, stated as what a caller observes.
//! The same file runs on macOS, Linux and Windows.
//!
//! A second process is how a test kills a tree without killing itself. The test
//! binary runs itself with `HIDE_PLATFORM_PROC_ROLE` set, and the one test
//! below that reads the variable plays the role; without the variable it does
//! nothing.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use hide_platform::fs::identity::{canonical, file_id};
#[cfg(unix)]
use hide_platform::process::GuardedSpawnError;
use hide_platform::process::{
    CaptureFailureKind, FOREIGN_PANE_IDENTITY, GroupEnd, MAX_CAPTURE_BYTES, OWNER_LAUNCH_KEYS,
    OwnedChild, OwnerWatch, RUN_OUTPUT_CAP, RunFailure, argv_of, boot_id, controlling_terminal,
    cpu_time, cwd_of, descendants, descends_from, detach, front_of, group_members, image_of,
    is_alive, is_foreign_pane_identity, kill_tree, lineage, measure_tree, name_of, observed_cwd_of,
    parent_of, restrict_to_login_environment, run_to_end, run_to_end_tied, running,
    set_output_aside, start_time, started_at, terminate, terminate_group,
};

const ROLE: &str = "HIDE_PLATFORM_PROC_ROLE";

/// The deadline of a test that asks what a launch produced or left behind, not
/// how fast it ran. It is the start wait `ready_number` gives the same child
/// and only ends a child that never answers. A test that is about a deadline
/// (`a_running_child_cannot_extend_the_capture_deadline`, the uncooperative
/// launch) states its own short one.
const HANG_LIMIT: Duration = Duration::from_secs(30);
/// The processor time the `spin` role works for.
const SPIN_WORK: Duration = Duration::from_millis(300);
// Test-only handoff: arm recovery before the short-lived parent exits.
const PIPE_OWNER: &str = "HIDE_PLATFORM_PROC_PIPE_OWNER";
/// Where the `sleep` role writes its pid once it runs, for a test that cannot
/// read the child's output before the call that started it returns.
const READY_FILE: &str = "HIDE_PLATFORM_PROC_READY_FILE";
/// Where an `ordered_tree` writes its answers.
const REPLY_FILE: &str = "HIDE_PLATFORM_PROC_REPLY_FILE";
/// How many holders a `holder_spawner` starts at most.
const HOLDERS: usize = 64;

/// The file the `output_aside` role's output is set aside from, and its limit.
const OUTPUT_LOG: &str = "HIDE_PLATFORM_PROC_OUTPUT_LOG";
const OUTPUT_LIMIT: u64 = 64;

/// Windows hands a freed pid to the next process that starts, so a test that
/// asks about a pid it has finished with must not run beside one that starts
/// children. Every test that does either takes this first.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn login_shell_exec_refuses_invalid_paths_without_replacing_the_caller() {
    let original_pid = std::process::id();
    let original_start = start_time(original_pid).unwrap();
    #[cfg(unix)]
    {
        let relative = hide_platform::process::exec_login_shell(std::path::Path::new("sh"));
        assert_eq!(relative.unwrap_err().kind(), ErrorKind::InvalidInput);
        let folder = tempfile::tempdir().unwrap();
        let missing = hide_platform::process::exec_login_shell(&folder.path().join("absent-shell"));
        assert_eq!(missing.unwrap_err().kind(), ErrorKind::NotFound);
    }
    #[cfg(not(unix))]
    {
        let error = hide_platform::process::exec_login_shell(std::path::Path::new("C:\\shell.exe"));
        assert_eq!(error.unwrap_err().kind(), ErrorKind::Unsupported);
    }
    assert_eq!(std::process::id(), original_pid);
    assert_eq!(start_time(original_pid).unwrap(), original_start);
}

#[test]
#[allow(clippy::disallowed_methods)] // a child process the test kills later: it sleeps to stay alive
#[allow(clippy::disallowed_macros)] // the roles write to stderr because what a parent reads from it is the subject
fn child_role() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let _watch = OwnerWatch::from_launch().unwrap();
    match role.as_str() {
        "proof" => println!("GUARDED {}", _watch.is_some()),
        #[cfg(windows)]
        "account_boundary" => account_boundary(),
        "echo" => {
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input).unwrap();
            std::io::stdout().write_all(&input).unwrap();
            std::io::stderr().write_all(b"ERROR-MARKER").unwrap();
        }
        "overflow" => {
            std::io::stdout()
                .write_all(&vec![b'x'; MAX_CAPTURE_BYTES + 1])
                .unwrap();
        }
        "held_pipe" => {
            // The parent exits while its own group keeps the stdout pipe
            // open.
            #[allow(clippy::zombie_processes)]
            let helper = role_command("sleep")
                .stdout(Stdio::inherit())
                .spawn()
                .unwrap();
            println!("READY {}", helper.id());
        }
        "guarded_owner" => {
            let mut child = OwnedChild::spawn_guarded(
                role_command("tree_own_group"),
                Instant::now() + HANG_LIMIT,
            )
            .unwrap();
            let helper = ready_number(child.take_stdout().unwrap());
            println!("OWNED {} {helper}", child.id());
            thread::sleep(Duration::from_secs(60));
        }
        // An uncooperative child, as an `ssh` still signing in is: it reads
        // nothing that would tell it its owner died.
        // Its child starts one of its own in another group, as a `setsid`
        // proxy command does.
        "tied_owner" => {
            let mut child = OwnedChild::spawn_tied(&mut role_command("tree_own_group")).unwrap();
            let outside = ready_number(child.take_stdout().unwrap());
            let mut pids = descendants(child.id()).unwrap();
            pids.push(child.id());
            assert!(pids.contains(&outside), "{pids:?} {outside}");
            let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
            println!("OWNED {}", pids.join(" "));
            thread::sleep(Duration::from_secs(60));
        }
        // Holds the file `READY_FILE` names open, on Windows shared with no
        // one, so nothing can remove it while this process holds it.
        "hold_file" => {
            let path = std::env::var_os(READY_FILE).unwrap();
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true);
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
            let _held = options.open(path).unwrap();
            println!("READY {}", std::process::id());
            thread::sleep(Duration::from_secs(60));
        }
        // Holds the file `READY_FILE` names as `hold_file` does, and ends on
        // its own at once with the file still open, so the system closes it
        // as part of its end.
        "hold_file_briefly" => {
            let path = std::env::var_os(READY_FILE).unwrap();
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true);
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
            std::mem::forget(options.open(path).unwrap());
            std::process::exit(0);
        }
        // Starts holders in the folder `READY_FILE` names as its owner asks,
        // one line on stdin each, and answers each in `REPLY_FILE` once it
        // holds: `hold NAME` starts a `hold_file` and answers `HELD NAME pid`
        // once it holds its file; `brief NAME` starts a `hold_file_briefly`
        // and answers `ENDED NAME pid` once its exit code says it ended,
        // which on Windows comes before it has closed its file; `exit` ends
        // this process.
        "ordered_tree" => {
            let folder = PathBuf::from(std::env::var_os(READY_FILE).unwrap());
            let replies = PathBuf::from(std::env::var_os(REPLY_FILE).unwrap());
            let reply = |word: &str, name: &str, pid: u32| {
                std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(&replies)
                    .unwrap()
                    .write_all(format!("{word} {name} {pid}\n").as_bytes())
                    .unwrap();
            };
            for line in std::io::stdin().lines().map_while(Result::ok) {
                match line.split_once(' ') {
                    Some(("hold", name)) => {
                        let mut command = role_command("hold_file");
                        command.env(READY_FILE, folder.join(name));
                        #[allow(clippy::zombie_processes)]
                        let mut holder = command.spawn().unwrap();
                        let pid = ready_number(holder.stdout.take().unwrap());
                        reply("HELD", name, pid);
                    }
                    Some(("brief", name)) => {
                        let mut command = role_command("hold_file_briefly");
                        command
                            .env(READY_FILE, folder.join(name))
                            .stdout(Stdio::null());
                        // Waited for on Unix; Windows leaves nothing to reap.
                        #[cfg_attr(windows, allow(clippy::zombie_processes, unused_mut))]
                        let mut holder = command.spawn().unwrap();
                        let pid = holder.id();
                        // The exit code, not the wait: a wait on Windows
                        // returns only once the file is closed.
                        #[cfg(windows)]
                        while start_time(pid).is_ok() {
                            thread::sleep(Duration::from_millis(1));
                        }
                        #[cfg(unix)]
                        holder.wait().unwrap();
                        reply("ENDED", name, pid);
                    }
                    _ => break,
                }
            }
        }
        // Starts holders of files in the folder `READY_FILE` names, one after
        // another, half of them ending on their own; it says SPAWNING once
        // the first holds its file and keeps starting the rest.
        "holder_spawner" => {
            let folder = PathBuf::from(std::env::var_os(READY_FILE).unwrap());
            for n in 0..HOLDERS {
                let role = if n % 2 == 0 {
                    "hold_file"
                } else {
                    "hold_file_briefly"
                };
                let mut command = role_command(role);
                command.env(READY_FILE, folder.join(format!("held-{n}")));
                if n != 0 {
                    command.stdout(Stdio::null());
                }
                #[allow(clippy::zombie_processes)]
                let mut holder = command.spawn().unwrap();
                if n == 0 {
                    ready_number(holder.stdout.take().unwrap());
                    println!("SPAWNING");
                }
            }
            thread::sleep(Duration::from_secs(60));
        }
        // Exits as soon as its `holder_spawner` has a file held, so its owner
        // ends the tree while the spawner is still starting holders.
        "holders_leader" => {
            #[allow(clippy::zombie_processes)]
            let mut spawner = role_command("holder_spawner").spawn().unwrap();
            let spawning = BufReader::new(spawner.stdout.take().unwrap())
                .lines()
                .map_while(Result::ok)
                .any(|line| line.ends_with("SPAWNING"));
            assert!(
                spawning,
                "the spawner ended before its first holder held a file"
            );
        }
        // Works until it has used `SPIN_WORK` of processor time, then waits.
        "spin" => {
            let mut sum = 0_u64;
            while cpu_time(std::process::id()).unwrap() < SPIN_WORK {
                for value in 0..100_000_u64 {
                    sum = std::hint::black_box(sum.wrapping_add(value));
                }
            }
            println!("READY {}", std::process::id());
            thread::sleep(Duration::from_secs(60));
        }
        "sleep" => {
            println!("READY {}", std::process::id());
            write_ready_file();
            thread::sleep(Duration::from_secs(60));
        }
        // A terminal's shell: the leader of a session of its own, running
        // nothing.
        #[cfg(unix)]
        "session_alone" => {
            // SAFETY: setsid takes nothing and has no memory effects.
            assert!(unsafe { libc::setsid() } >= 0);
            println!("READY {}", std::process::id());
            thread::sleep(Duration::from_secs(60));
        }
        // A session leader whose session holds a process another member
        // started and left behind when it exited, as `sh -c "sleep 120 &"`
        // leaves one: no descendant of the leader, still of its session.
        #[cfg(unix)]
        "session_with_orphan" => {
            // SAFETY: setsid takes nothing and has no memory effects.
            assert!(unsafe { libc::setsid() } >= 0);
            let mut starter = role_command("orphaner").spawn().unwrap();
            let orphan = ready_number(starter.stdout.take().unwrap());
            starter.wait().unwrap();
            println!("READY {orphan}");
            thread::sleep(Duration::from_secs(60));
        }
        // Starts a sleeping child, says which, and exits without it.
        #[cfg(unix)]
        "orphaner" => {
            let child = role_command("sleep").stdout(Stdio::null()).spawn().unwrap();
            println!("READY {}", child.id());
            std::mem::forget(child);
        }
        // A child with one child of its own that has left no handle behind.
        "tree" => {
            let mut grandchild = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "process::child_role",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ROLE, "sleep")
                .env_remove(OWNER_LAUNCH_KEYS[0])
                .env_remove(OWNER_LAUNCH_KEYS[1])
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            println!("READY {}", grandchild.id());
            let _ = grandchild.wait();
        }
        // A child whose child is in a group of its own: a helper that left
        // with `setsid` or `setpgid` (a job object holds it on Windows).
        "tree_own_group" => {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "process::child_role",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ROLE, "sleep")
                .env_remove(OWNER_LAUNCH_KEYS[0])
                .env_remove(OWNER_LAUNCH_KEYS[1])
                .stdout(Stdio::null());
            #[cfg(unix)]
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
            let mut grandchild = command.spawn().unwrap();
            println!("READY {}", grandchild.id());
            let _ = grandchild.wait();
        }
        // A process that leaves its starter's session, as a `setsid` proxy
        // command's helper does.
        #[cfg(unix)]
        "setsid_sleep" => {
            // SAFETY: setsid takes nothing and has no memory effects.
            assert!(unsafe { libc::setsid() } >= 0);
            write_ready_file();
            thread::sleep(Duration::from_secs(60));
        }
        // A tied child that kills the process that started it, its
        // supervisor, and runs on in a session of its own.
        #[cfg(unix)]
        "ends_its_supervisor" => {
            // SAFETY: plain calls with no memory effects.
            unsafe {
                assert!(libc::setsid() >= 0);
                assert_eq!(libc::kill(libc::getppid(), libc::SIGKILL), 0);
            }
            write_ready_file();
            thread::sleep(Duration::from_secs(60));
        }
        // A process in a session of its own whose first thread has ended
        // while another runs on: Linux lists it as a zombie, and it still
        // runs. The thread that stays says so once the first one is gone.
        #[cfg(target_os = "linux")]
        "first_thread_gone" => {
            extern "C" fn end_this_thread(_: libc::c_int) {
                // SAFETY: the raw call ends only the thread that makes it.
                unsafe { libc::syscall(libc::SYS_exit, 0) };
            }
            // SAFETY: setsid takes nothing and has no memory effects.
            assert!(unsafe { libc::setsid() } >= 0);
            let pid = std::process::id() as libc::pid_t;
            // SAFETY: the handler makes one raw call; the first thread's id
            // is the process's.
            unsafe {
                libc::signal(
                    libc::SIGUSR1,
                    end_this_thread as extern "C" fn(libc::c_int) as usize,
                );
                libc::syscall(libc::SYS_tgkill, pid, pid, libc::SIGUSR1);
            }
            let started = Instant::now();
            while !std::fs::read_to_string("/proc/self/stat")
                .unwrap()
                .rsplit_once(") ")
                .is_some_and(|(_, rest)| rest.starts_with('Z'))
            {
                assert!(
                    started.elapsed() < HANG_LIMIT,
                    "the first thread did not end"
                );
                thread::sleep(Duration::from_millis(5));
            }
            write_ready_file();
            thread::sleep(Duration::from_secs(60));
        }
        // An owner whose tied child's end cannot be confirmed within its
        // bound: it says what each call answered, and ends the child itself.
        // A zero bound passes before anything is killed only on Unix, where
        // the supervisor looks before it kills.
        #[cfg(unix)]
        "tied_unconfirmed" => {
            let mut child =
                OwnedChild::spawn_tied_within(&mut role_command("sleep"), Duration::ZERO).unwrap();
            let left = ready_number(child.take_stdout().unwrap());
            let killed = child.kill_tree().is_ok();
            let waited = child.wait().map(|status| status.code());
            let waited_again = child.wait().is_ok();
            let ran_on = is_alive(left);
            kill_tree(left).unwrap();
            println!(
                "OUTCOME killed={killed} waited={waited:?} again={waited_again} ran_on={ran_on}"
            );
        }
        // An owner whose program's file is replaced at its path, as an app
        // update replaces it, before it starts a tied child.
        #[cfg(unix)]
        "tied_after_update" => {
            let path = std::env::current_exe().unwrap();
            let fresh = path.with_extension("fresh");
            copy_program(&path, &fresh);
            std::fs::rename(&fresh, &path).unwrap();
            // Linux names the replaced file as deleted from now on.
            match OwnedChild::spawn_tied(&mut role_command_from(&path, "sleep")) {
                Ok(mut child) => {
                    child.kill_tree().unwrap();
                    child.wait().unwrap();
                    println!("OUTCOME started");
                }
                Err(error) => println!(
                    "OUTCOME refused replaced={} {error}",
                    hide_platform::process::program_replaced(&error)
                ),
            }
        }
        // An owner whose standard error is a full pipe nobody reads drops,
        // one after another, tied children whose end it never asked for and
        // cannot confirm, one with its supervisor stopped. It says how many
        // threads it ran before and after, how many children it left
        // unreaped, and whether its standard error stayed blocking.
        #[cfg(unix)]
        "tied_drops_unconfirmed" => {
            fill_standard_error();
            let folder = tempfile::tempdir().unwrap();
            let threads_before = thread_count();
            for round in 0..6 {
                let ready = folder.path().join(round.to_string());
                let mut command = role_command("sleep");
                command.env(READY_FILE, &ready);
                let child = OwnedChild::spawn_tied_within(&mut command, Duration::ZERO).unwrap();
                let left = announced_pid(&ready);
                if round == 5 {
                    // SAFETY: stops the supervisor this owner has not reaped.
                    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGSTOP) };
                }
                drop(child);
                kill_tree(left).unwrap();
            }
            let threads_after = thread_count();
            let own = std::process::id();
            let unreaped = descendants(own)
                .unwrap()
                .into_iter()
                // SAFETY: signal 0 only asks whether the process exists.
                .filter(|pid| unsafe { libc::kill(*pid as libc::pid_t, 0) } == 0 && !is_alive(*pid))
                .count();
            // SAFETY: reads this process's own descriptor flags.
            let blocking =
                unsafe { libc::fcntl(libc::STDERR_FILENO, libc::F_GETFL) } & libc::O_NONBLOCK == 0;
            println!(
                "OUTCOME threads_before={threads_before} threads_after={threads_after} unreaped={unreaped} blocking={blocking}"
            );
        }
        // An owner whose own diagnostics nobody reads: its standard error
        // is a full pipe when its tied child's end is unconfirmed. It says
        // how long waiting for the child took, and how long dropping a
        // second such child took once its supervisor was stopped.
        #[cfg(unix)]
        "tied_blocked_diagnostics" => {
            fill_standard_error();
            let mut child =
                OwnedChild::spawn_tied_within(&mut role_command("sleep"), Duration::ZERO).unwrap();
            let left = ready_number(child.take_stdout().unwrap());
            let killed = child.kill_tree().is_ok();
            let started = Instant::now();
            let waited = child.wait().is_ok();
            let waited_ms = started.elapsed().as_millis();
            drop(child);
            kill_tree(left).unwrap();
            let mut child =
                OwnedChild::spawn_tied_within(&mut role_command("sleep"), Duration::ZERO).unwrap();
            let left_again = ready_number(child.take_stdout().unwrap());
            let killed_again = child.kill_tree().is_ok();
            // SAFETY: stops the supervisor this owner has not reaped.
            unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGSTOP) };
            let started = Instant::now();
            drop(child);
            let dropped_ms = started.elapsed().as_millis();
            kill_tree(left_again).unwrap();
            println!(
                "OUTCOME killed={killed} waited={waited} waited_ms={waited_ms} again={killed_again} dropped_ms={dropped_ms}"
            );
        }
        // A tied child's process that starts the next and exits, over and
        // over, so that each look at the tree finds a process that is gone
        // and misses the one it started, until its time is up. The child
        // itself exits as it starts the first.
        #[cfg(target_os = "linux")]
        "hopper" => {
            let until = Instant::now() + HOPPING;
            loop {
                // SAFETY: the forked process runs only `Instant::now` and
                // these calls, and never returns into the test harness.
                match unsafe { libc::fork() } {
                    0 if Instant::now() < until => {}
                    0 => unsafe { libc::_exit(0) },
                    started if started > 0 => unsafe { libc::_exit(0) },
                    _ => unsafe { libc::_exit(1) },
                }
            }
        }
        // An owner that cannot pin a process: `pidfd_open` is refused to it
        // and to what it starts, as a system's syscall policy can. Its tied
        // child leaves a process in a session of its own, which the end
        // therefore cannot kill, and exits.
        #[cfg(target_os = "linux")]
        "tied_owner_unpinned" => {
            refuse_pidfd_open();
            let mut command = setsid_sleep_from(
                r#""$@" >/dev/null 2>&1 &
until [ -e "$HIDE_PLATFORM_PROC_READY_FILE" ]; do :; done
echo "READY $!""#,
            );
            command.env(READY_FILE, std::env::var_os(READY_FILE).unwrap());
            let mut child =
                OwnedChild::spawn_tied_within(&mut command, Duration::from_millis(500)).unwrap();
            let left = ready_number(child.take_stdout().unwrap());
            let waited = child.wait().is_ok();
            let ran_on = is_alive(left);
            // SAFETY: a plain signal to the helper this role started.
            unsafe { libc::kill(left as libc::pid_t, libc::SIGKILL) };
            println!("OUTCOME waited={waited} ran_on={ran_on}");
        }
        // Windows' form of a tied child that leaves a process detached from
        // it and exits at once: off its console and out of its group.
        #[cfg(windows)]
        "leaves_detached" => {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            let mut command = role_command("sleep");
            command
                .stdout(Stdio::null())
                .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
            println!("READY {}", command.spawn().unwrap().id());
            std::process::exit(0);
        }
        // An owner whose tied child left an orphan: a process it started
        // through a shell that has exited, so its parent is gone. The orphan
        // writes the ready file this role was given.
        #[cfg(target_os = "linux")]
        "tied_owner_orphan" => {
            let mut child = OwnedChild::spawn_tied(&mut setsid_sleep_from(LEAVES_ORPHAN)).unwrap();
            let orphan = orphaned_number(child.take_stdout().unwrap());
            println!("OWNED {orphan}");
            thread::sleep(Duration::from_secs(60));
        }
        // Two levels below it: a child that has a `tree` child.
        "deep" => {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "process::child_role",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ROLE, "tree")
                .env_remove(OWNER_LAUNCH_KEYS[0])
                .env_remove(OWNER_LAUNCH_KEYS[1])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let stdout = child.stdout.take().unwrap();
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.contains("READY ") {
                    break;
                }
            }
            println!("READY {}", child.id());
            let _ = child.wait();
        }
        // An ordinary supervisor leaves both inherited pipes in its child.
        // The escaped one's helper leaves the group (Unix; a job holds it on
        // Windows), and once the helper has said all it says, the parent
        // fills both pipes and exits.
        "exit_with_pipes" | "fill_and_exit_with_escaped_pipes" => {
            let fill = role == "fill_and_exit_with_escaped_pipes";
            let path = PathBuf::from(std::env::var_os(PIPE_OWNER).unwrap());
            let mut command = Command::new(std::env::current_exe().unwrap());
            if fill {
                #[cfg(unix)]
                std::os::unix::process::CommandExt::process_group(&mut command, 0);
                command.env(READY_FILE, path.with_extension("helper"));
            }
            #[allow(clippy::zombie_processes)]
            let helper = command
                .args([
                    "--exact",
                    "process::child_role",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ROLE, "sleep")
                .spawn()
                .unwrap();
            std::fs::write(
                &path,
                format!("{} {}", helper.id(), start_time(helper.id()).unwrap()),
            )
            .unwrap();
            let started = Instant::now();
            while !path.with_extension("armed").exists() {
                assert!(started.elapsed() < Duration::from_secs(5));
                thread::sleep(Duration::from_millis(10));
            }
            if fill {
                while !path.with_extension("helper").exists() {
                    assert!(started.elapsed() < Duration::from_secs(5));
                    thread::sleep(Duration::from_millis(10));
                }
                let mut out = std::io::stdout();
                out.write_all(filled("out").as_bytes()).unwrap();
                out.flush().unwrap();
                std::io::stderr()
                    .write_all(filled("err").as_bytes())
                    .unwrap();
            } else {
                println!("SPOKE out");
                eprintln!("SPOKE err");
            }
            std::process::exit(0);
        }
        // Says something on both outputs and exits with a code of its own.
        "speak" => {
            println!("SPOKE out");
            eprintln!("SPOKE err");
            std::process::exit(3);
        }
        // Writes far past the output cap, then exits.
        "flood" => {
            let line = "x".repeat(1023);
            for _ in 0..512 {
                println!("{line}");
            }
        }
        // A short-lived parent that starts a detached `sleep` and exits, as
        // `hide connect` starts its daemon.
        "detacher" => {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "process::child_role",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ROLE, "sleep")
                .env_remove(OWNER_LAUNCH_KEYS[0])
                .env_remove(OWNER_LAUNCH_KEYS[1])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            detach(&mut command).unwrap();
            // Never waited for: the detacher exits at once and leaves its
            // daemon to the system, as `hide connect` does.
            #[allow(clippy::zombie_processes)]
            let daemon = command.spawn().unwrap();
            println!("READY {}", daemon.id());
        }
        // The second process of `a_login_child_gets_the_account_variables_and_nothing_else`:
        // starts a child restricted to the login environment, from an
        // environment that carries variables it must not pass on.
        "login_env_parent" => {
            let mut command = Command::new(std::env::current_exe().unwrap());
            restrict_to_login_environment(&mut command);
            let output = command
                .args([
                    "--exact",
                    "process::child_role",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ROLE, "login_env")
                .output()
                .unwrap();
            std::io::stdout().write_all(&output.stdout).unwrap();
        }
        // A process the system started with its output appended to a file,
        // as a login agent's is: it sets that output aside past a limit and
        // goes on writing.
        "output_aside" => {
            let log = PathBuf::from(std::env::var_os(OUTPUT_LOG).unwrap());
            let aside = log.with_extension("log.1");
            let set = set_output_aside(&log, &aside, OUTPUT_LIMIT).unwrap();
            println!("SET {set}");
            eprintln!("AFTER-ERROR");
            println!("AFTER-OUTPUT");
            println!(
                "AGAIN {}",
                set_output_aside(&log, &aside, OUTPUT_LIMIT).unwrap()
            );
        }
        // As `output_aside`, where the name to set the output aside under is
        // taken by a folder at the first ask.
        "output_aside_blocked" => {
            let log = PathBuf::from(std::env::var_os(OUTPUT_LOG).unwrap());
            let aside = log.with_extension("log.1");
            let first = set_output_aside(&log, &aside, OUTPUT_LIMIT);
            eprintln!("STILL-HERE");
            std::fs::remove_dir_all(&aside).unwrap();
            let second = set_output_aside(&log, &aside, OUTPUT_LIMIT).unwrap();
            println!("FIRST {} SECOND {second}", first.is_err());
            eprintln!("AFTER-ERROR");
        }
        "login_env" => {
            for (key, _) in std::env::vars_os() {
                println!("ENVKEY {}", key.to_string_lossy().to_uppercase());
            }
        }
        other => panic!("unknown role {other}"),
    }
}

fn role_command(role: &str) -> Command {
    role_command_from(&std::env::current_exe().unwrap(), role)
}

/// The role command run from `program`, a copy of this test binary.
fn role_command_from(program: &std::path::Path, role: &str) -> Command {
    let mut command = Command::new(program);
    command
        .args([
            "--exact",
            "process::child_role",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROLE, role)
        .env_remove(OWNER_LAUNCH_KEYS[0])
        .env_remove(OWNER_LAUNCH_KEYS[1])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// Reads the number after `READY ` (libtest prints "test process::child_role ... "
/// before it), waiting for it.
fn ready_number(stdout: std::process::ChildStdout) -> u32 {
    let (ready, heard) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, number)) = line.split_once("READY ") {
                let _ = ready.send(number.trim().parse::<u32>().unwrap());
            }
        }
    });
    heard
        .recv_timeout(Duration::from_secs(30))
        .expect("the child role did not become ready")
}

/// A tied child's shell script whose `"$@"` starts the `setsid_sleep` role.
#[cfg(unix)]
fn setsid_sleep_from(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", script, "sh"])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "process::child_role",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROLE, "setsid_sleep")
        .env_remove(OWNER_LAUNCH_KEYS[0])
        .env_remove(OWNER_LAUNCH_KEYS[1])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// Starts the `setsid_sleep` role from a subshell that exits at once, so
/// the role's parent is gone, and says `GONE` once the role has left the
/// group for a session of its own (its ready file, [`READY_FILE`]): the
/// shell waits for the subshell before it goes on.
#[cfg(target_os = "linux")]
const LEAVES_ORPHAN: &str = r#"( "$@" >/dev/null 2>&1 & echo "READY $!" )
until [ -e "$HIDE_PLATFORM_PROC_READY_FILE" ]; do :; done
echo GONE
exec sleep 60"#;

/// The pid [`LEAVES_ORPHAN`] says, once its parent is gone.
#[cfg(target_os = "linux")]
fn orphaned_number(stdout: std::process::ChildStdout) -> u32 {
    let (ready, heard) = mpsc::channel();
    thread::spawn(move || {
        let mut orphan = None;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, number)) = line.split_once("READY ") {
                orphan = number.trim().parse::<u32>().ok();
            } else if line == "GONE" {
                let _ = ready.send(orphan.unwrap());
                return;
            }
        }
    });
    heard
        .recv_timeout(Duration::from_secs(30))
        .expect("the orphan's parent did not exit")
}

/// How long the `hopper` role goes on starting processes.
#[cfg(target_os = "linux")]
const HOPPING: Duration = Duration::from_millis(1500);

/// The variable every process the `hopper` role starts carries, set to
/// what names the test that started it.
#[cfg(target_os = "linux")]
const HOPPER: &str = "HIDE_PLATFORM_PROC_HOPPER";

/// The processes that still run with `HOPPER` set to `mark`.
#[cfg(target_os = "linux")]
fn hoppers(mark: &str) -> Vec<u32> {
    let needle = format!("{HOPPER}={mark}");
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|environment| {
                environment
                    .split(|byte| *byte == 0)
                    .any(|variable| variable == needle.as_bytes())
            })
        })
        .filter(|pid| is_alive(*pid))
        .collect()
}

/// Fills this process's standard error, a pipe nobody reads, until one
/// more byte would block.
#[cfg(unix)]
fn fill_standard_error() {
    // SAFETY: plain calls on this process's own descriptor; the flag is
    // set back once the pipe is full.
    unsafe {
        let flags = libc::fcntl(libc::STDERR_FILENO, libc::F_GETFL);
        assert!(flags >= 0);
        assert_eq!(
            libc::fcntl(libc::STDERR_FILENO, libc::F_SETFL, flags | libc::O_NONBLOCK),
            0
        );
        let block = [b'x'; 4096];
        for size in [block.len(), 1] {
            while libc::write(libc::STDERR_FILENO, block.as_ptr().cast(), size) > 0 {}
            assert_eq!(
                std::io::Error::last_os_error().kind(),
                ErrorKind::WouldBlock
            );
        }
        assert_eq!(libc::fcntl(libc::STDERR_FILENO, libc::F_SETFL, flags), 0);
    }
}

/// How many threads this process runs.
#[cfg(unix)]
fn thread_count() -> usize {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("Threads:"))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }
    #[cfg(not(target_os = "linux"))]
    {
        // SAFETY: an all-zero `proc_taskinfo` is a valid value, filled by
        // `proc_pidinfo` up to the size passed.
        let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
        // SAFETY: as above.
        let written = unsafe {
            libc::proc_pidinfo(
                std::process::id() as libc::c_int,
                libc::PROC_PIDTASKINFO,
                0,
                (&mut info as *mut libc::proc_taskinfo).cast(),
                size,
            )
        };
        assert_eq!(written, size);
        info.pti_threadnum as usize
    }
}

/// Makes `pidfd_open` fail with `EPERM` for this thread and every process
/// it starts from now on.
#[cfg(target_os = "linux")]
fn refuse_pidfd_open() {
    let statement = |code: u32, jump_true: u8, jump_false: u8, k: u32| libc::sock_filter {
        code: code as u16,
        jt: jump_true,
        jf: jump_false,
        k,
    };
    let mut filter = [
        // The call's number, the first field of `struct seccomp_data`.
        statement(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0, 0),
        statement(
            libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
            0,
            1,
            libc::SYS_pidfd_open as u32,
        ),
        statement(
            libc::BPF_RET | libc::BPF_K,
            0,
            0,
            libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        ),
        statement(libc::BPF_RET | libc::BPF_K, 0, 0, libc::SECCOMP_RET_ALLOW),
    ];
    let program = libc::sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };
    // SAFETY: the program outlives the call, which copies it.
    unsafe {
        assert_eq!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0), 0);
        assert_eq!(
            libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                &program as *const libc::sock_fprog
            ),
            0
        );
    }
}

/// Writes this role's pid to the file [`READY_FILE`] names, when it names
/// one; renamed into place, so a reader never sees half a number.
fn write_ready_file() {
    if let Some(path) = std::env::var_os(READY_FILE) {
        let path = PathBuf::from(path);
        let partial = path.with_extension("partial");
        std::fs::write(&partial, std::process::id().to_string()).unwrap();
        std::fs::rename(&partial, &path).unwrap();
    }
}

/// The pid a `sleep` child wrote to `path` once it ran.
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn announced_pid(path: &std::path::Path) -> u32 {
    let started = Instant::now();
    loop {
        match std::fs::read_to_string(path) {
            Ok(pid) => return pid.parse().unwrap(),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => panic!("cannot read the child's pid: {error}"),
        }
        assert!(started.elapsed() < HANG_LIMIT, "the child never ran");
        thread::sleep(Duration::from_millis(10));
    }
}

#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn gone_within(pid: u32, bound: Duration) -> bool {
    let started = Instant::now();
    while is_alive(pid) {
        if started.elapsed() > bound {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Failure recovery names only a child this fixture announced while live,
/// and only while the kernel still reports the same process identity.
struct FixtureProcess {
    pid: u32,
    started: u64,
}

impl FixtureProcess {
    fn live(pid: u32) -> Self {
        Self {
            pid,
            started: start_time(pid).unwrap(),
        }
    }

    /// For a process that may already have been ended.
    fn if_live(pid: u32) -> Option<Self> {
        start_time(pid).ok().map(|started| Self { pid, started })
    }

    /// Whether this process, and not one that took its pid since, still
    /// runs.
    fn runs(&self) -> bool {
        is_alive(self.pid) && start_time(self.pid).ok() == Some(self.started)
    }
}

impl Drop for FixtureProcess {
    fn drop(&mut self) {
        if start_time(self.pid).ok() == Some(self.started)
            && let Err(source) = kill_tree(self.pid)
        {
            println!(
                "process.fixture_cleanup_failed pid={} error={source}",
                self.pid
            );
        }
    }
}

/// A process `is_alive` says has ended holds nothing of its own: a file it
/// held open, shared with no one, can be removed at once. Windows ends a
/// process after `TerminateProcess` returns and documents the wait on its
/// object as the way to know it has ended; a test that read the exit code
/// instead and then removed the folder an ended process had used was refused
/// it (with-hide/hide-private#327). Each round ends the holder from outside,
/// as an owner's end does, and removes the file the moment it no longer
/// counts.
/// A process's processor time counts what it worked and nothing of what it
/// waited: a child that worked `SPIN_WORK` reads at least that, and a child
/// that only sleeps gains none of it while the other works. Nothing bounds
/// the count by the time the child ran: Windows counts in its clock's ticks,
/// and a child that ran 307 ms read 312.5 ms.
#[test]
fn processor_time_counts_a_process_s_work_and_not_its_wait() {
    let mut sleeper = OwnedChild::spawn(&mut role_command("sleep")).unwrap();
    let sleeping = ready_number(sleeper.take_stdout().unwrap());
    let slept_before = cpu_time(sleeping).unwrap();

    let mut spinner = OwnedChild::spawn(&mut role_command("spin")).unwrap();
    let spinning = ready_number(spinner.take_stdout().unwrap());
    let worked = cpu_time(spinning).unwrap();
    assert!(worked >= SPIN_WORK, "worked {worked:?}");

    let slept = cpu_time(sleeping).unwrap() - slept_before;
    assert!(
        slept < SPIN_WORK / 3,
        "a sleeping child gained {slept:?} while the other worked {worked:?}"
    );
    assert!(sleeper.kill_tree().unwrap() && spinner.kill_tree().unwrap());
}

#[test]
fn a_process_that_has_ended_holds_no_file_it_had_open() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    for round in 0..8 {
        let held = folder.path().join(format!("held-{round}"));
        let mut command = role_command("hold_file");
        command.env(READY_FILE, &held);
        let mut child = command.spawn().unwrap();
        let pid = ready_number(child.stdout.take().unwrap());
        let process = FixtureProcess::live(pid);
        #[cfg(windows)]
        assert!(
            std::fs::remove_file(&held).is_err(),
            "the holder shares the file with no one"
        );
        terminate(pid).unwrap();
        assert!(gone_within(pid, HANG_LIMIT), "the holder never ended");
        let removed = std::fs::remove_file(&held);
        child.wait().unwrap();
        drop(process);
        removed.unwrap_or_else(|error| {
            panic!("round {round}: the file of a process that ended is held: {error}")
        });
    }
}

/// A process's end is one answer whichever call reads it: once `start_time`
/// says a process has ended, `is_alive` says so too, and a file it held
/// open, shared with no one, can be removed at once. Windows sets a
/// process's exit code before it closes the handles the process held and
/// signals its object; `start_time` once answered by the exit code, so a
/// pane record read its holder as ended while the holder still held its
/// socket (with-hide/hide-private#585). Each look asks `start_time` before
/// `is_alive`, so an end `start_time` saw is already there for `is_alive`.
/// A Unix zombie is ended for `is_alive` and still has a start time, so
/// there the look ends with `is_alive`'s answer and the child is reaped.
#[test]
fn a_process_whose_start_time_says_it_ended_has_ended_for_is_alive_and_its_files() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    for round in 0..8 {
        let held = folder.path().join(format!("held-{round}"));
        let mut command = role_command("hold_file");
        command.env(READY_FILE, &held);
        let mut child = command.spawn().unwrap();
        let pid = ready_number(child.stdout.take().unwrap());
        let started = start_time(pid).unwrap();
        terminate(pid).unwrap();
        let looking = Instant::now();
        loop {
            let ended = start_time(pid).map_or(true, |now| now != started);
            let alive = is_alive(pid);
            assert!(
                !(ended && alive),
                "round {round}: start_time said process {pid} ended while is_alive said it runs"
            );
            if ended || !alive {
                break;
            }
            assert!(looking.elapsed() < HANG_LIMIT, "process {pid} never ended");
            thread::yield_now();
        }
        let removed = std::fs::remove_file(&held);
        child.wait().unwrap();
        removed.unwrap_or_else(|error| {
            panic!("round {round}: the file of a process that ended is held: {error}")
        });
    }
}

/// A capture returns only once each process of its tree has let go of what
/// it held: a holder started after the child, while the tree ran, and one
/// that ended on its own, by its exit code, before the owner began to end
/// the tree. Windows counts a process out of its job and sets its exit code
/// before it closes the process's handles, so the second can still hold its
/// file when the job counts nothing running (with-hide/hide-private#327).
/// The test orders the starts and the ending against the end; when the
/// system closes a handle is its own, so the test fails only when that
/// close is late, and a pass does not prove the order inside the system.
#[test]
fn a_capture_waits_for_a_holder_started_while_the_tree_ran_and_one_that_ended_before_its_end() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let replies = folder.path().join("replies");
    let mut command = role_command("ordered_tree");
    command
        .env(READY_FILE, folder.path())
        .env(REPLY_FILE, &replies)
        .stdin(Stdio::piped());
    let mut child = OwnedChild::spawn(&mut command).unwrap();
    let mut stdin = child.take_stdin().unwrap();
    let mut ask = |line: &str, answer: &str| {
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
        reply_within(&replies, answer, HANG_LIMIT)
    };
    let started_after = ask("hold after", "HELD after ");
    let ended_before = ask("brief before", "ENDED before ");
    writeln!(stdin, "exit").unwrap();
    drop(stdin);
    let output = child
        .capture_until(Instant::now() + HANG_LIMIT, 64 * 1024)
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    for (name, pid) in [("after", started_after), ("before", ended_before)] {
        assert!(
            !is_alive(pid),
            "{name} ({pid}) runs after the capture returned"
        );
        std::fs::remove_file(folder.path().join(name)).unwrap_or_else(|error| {
            panic!("{name}'s file is held after the capture returned: {error}")
        });
    }
}

/// The pid in the first whole line of `path` that starts with `prefix`.
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn reply_within(path: &std::path::Path, prefix: &str, bound: Duration) -> u32 {
    let started = Instant::now();
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        // The last piece has no line end yet, or is empty.
        let whole = text.rsplit_once('\n').map_or("", |(whole, _)| whole);
        if let Some(pid) = whole
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.trim().parse().ok())
        {
            return pid;
        }
        assert!(
            started.elapsed() < bound,
            "no answer {prefix:?} in {text:?}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

/// A capture returns only once every process its tree ran has let go of
/// what it held. Windows counts a process out of its job before it closes
/// the process's handles, so an end confirmed by that count, or by a list
/// of the job read once, could return while a holder started during the
/// end, or one that had just ended on its own, still held its file
/// (with-hide/hide-private#327). Those orders happen inside the system's end
/// of the job, where no test can hold them, so each round has the end race a
/// stream of holders starting, and half of them ending on their own, and
/// then removes every file a holder opened.
#[test]
fn a_capture_returns_after_every_process_its_tree_ran_has_let_go_of_its_files() {
    let _serial = serial();
    for round in 0..3 {
        let folder = tempfile::tempdir().unwrap();
        let mut command = role_command("holders_leader");
        command.env(READY_FILE, folder.path());
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let output = child
            .capture_until(Instant::now() + HANG_LIMIT, 64 * 1024)
            .unwrap();
        assert!(output.status.success(), "round {round}: {output:?}");
        let mut opened = 0;
        let mut held = Vec::new();
        for entry in std::fs::read_dir(folder.path()).unwrap() {
            let path = entry.unwrap().path();
            opened += 1;
            if let Err(error) = std::fs::remove_file(&path) {
                held.push(format!("{}: {error}", path.display()));
            }
        }
        assert!(opened > 0, "round {round}: the first holder held no file");
        assert!(
            held.is_empty(),
            "round {round}: held after the capture returned, of {opened}: {held:?}"
        );
    }
}

#[test]
fn guarded_capture_keeps_stdin_payload_and_both_output_streams() {
    let _serial = serial();
    let deadline = Instant::now() + HANG_LIMIT;
    let mut command = role_command("echo");
    command.stdin(Stdio::piped()).stderr(Stdio::piped());
    let mut child = OwnedChild::spawn_guarded(command, deadline).unwrap();
    child
        .take_stdin()
        .unwrap()
        .write_all(b"PAYLOAD-MARKER")
        .unwrap();
    let output = child.capture_until(deadline, 64 * 1024).unwrap();
    assert!(output.status.success());
    assert!(
        output
            .stdout
            .windows(14)
            .any(|part| part == b"PAYLOAD-MARKER")
    );
    assert_eq!(output.stderr, b"ERROR-MARKER");
    assert!(child.try_wait().unwrap().is_some(), "success confirms exit");
}

#[test]
fn only_a_guarded_launch_returns_startup_proof() {
    let _serial = serial();
    let deadline = Instant::now() + HANG_LIMIT;
    let mut guarded = OwnedChild::spawn_guarded(role_command("proof"), deadline).unwrap();
    let output = guarded.capture_until(deadline, 64 * 1024).unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("GUARDED true")
    );
    let deadline = Instant::now() + HANG_LIMIT;
    let mut standalone = OwnedChild::spawn(&mut role_command("proof")).unwrap();
    let output = standalone.capture_until(deadline, 64 * 1024).unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("GUARDED false")
    );
}

#[test]
fn capture_reports_the_callers_byte_limit_without_losing_cleanup() {
    let _serial = serial();
    for limit in [64 * 1024, MAX_CAPTURE_BYTES] {
        let deadline = Instant::now() + HANG_LIMIT;
        let mut child = OwnedChild::spawn_guarded(role_command("overflow"), deadline).unwrap();
        let error = child.capture_until(deadline, limit).unwrap_err();
        assert!(
            matches!(error.kind, CaptureFailureKind::OutputLimit { limit: found } if found == limit)
        );
        assert_eq!(error.stdout.len() + error.stderr.len(), limit);
        assert!(error.cleanup.is_none(), "{error}");
        assert!(child.try_wait().unwrap().is_some());
    }
}

/// The capture ends at the child's exit: the helper it left holding stdout is
/// ended with its tree, not waited for.
#[test]
fn a_capture_ends_the_helper_that_holds_its_output_at_the_exit() {
    let _serial = serial();
    let deadline = Instant::now() + HANG_LIMIT;
    let mut child = OwnedChild::spawn(&mut role_command("held_pipe")).unwrap();
    let output = child.capture_until(deadline, 64 * 1024).unwrap();
    assert!(output.status.success());
    let helper = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .find_map(|line| {
            line.split_once("READY ")
                .and_then(|(_, number)| number.trim().parse::<u32>().ok())
        })
        .expect("helper announced its pid");
    assert!(!is_alive(helper), "the helper outlived the capture");
}

#[test]
fn a_running_child_cannot_extend_the_capture_deadline() {
    let _serial = serial();
    let started = Instant::now();
    let deadline = started + Duration::from_millis(300);
    let mut child = OwnedChild::spawn(&mut role_command("sleep")).unwrap();
    let error = child.capture_until(deadline, 64 * 1024).unwrap_err();
    assert!(matches!(error.kind, CaptureFailureKind::Deadline));
    assert!(
        started.elapsed() < Duration::from_millis(1850),
        "a pipe reader extended the deadline"
    );
    if error.cleanup.is_some() {
        // A timeout never asserts an exit it has not observed. The same
        // retained owner can reap after the prompt capture outcome.
        child.kill_tree().unwrap();
        child.wait().unwrap();
    }
    assert!(child.try_wait().unwrap().is_some(), "the child survived");
}

#[cfg(unix)]
#[test]
fn an_uncooperative_guarded_launch_returns_its_cleanup_state() {
    let _serial = serial();
    let started = Instant::now();
    // An uncooperative Unix executable never acknowledges the watch.
    let mut command = Command::new("/bin/sleep");
    command
        .arg("60")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let error =
        OwnedChild::spawn_guarded(command, started + Duration::from_millis(200)).unwrap_err();
    assert!(started.elapsed() < Duration::from_millis(1850));
    let mut failure = error
        .into_inner()
        .unwrap()
        .downcast::<GuardedSpawnError>()
        .unwrap();
    if let Some(mut child) = failure.child.take() {
        assert!(
            failure.cleanup.is_some(),
            "unconfirmed cleanup retains ownership"
        );
        child.kill_tree().unwrap();
        child.wait().unwrap();
    } else {
        assert!(failure.cleanup.is_none());
    }
}

#[test]
fn abrupt_owner_death_ends_guarded_child_and_helper_outside_its_group() {
    let _serial = serial();
    // A raw owner is intentional: killing only its own Child handle skips
    // all destructors and cannot make its child's cleanup pass by proxy.
    let mut owner = role_command("guarded_owner").spawn().unwrap();
    let stdout = owner.stdout.take().unwrap();
    let (send, recv) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, pair)) = line.split_once("OWNED ") {
                let pids: Vec<u32> = pair
                    .split_whitespace()
                    .map(|pid| pid.parse().unwrap())
                    .collect();
                send.send((pids[0], pids[1])).unwrap();
                return;
            }
        }
    });
    let ready = recv.recv_timeout(Duration::from_secs(5));
    let identities = ready
        .as_ref()
        .ok()
        .map(|(child, helper)| (FixtureProcess::live(*child), FixtureProcess::live(*helper)));
    owner.kill().unwrap();
    owner.wait().unwrap();
    reader.join().unwrap();
    let (child, helper) = ready.expect("guarded owner did not announce its child");
    assert!(
        gone_within(child, Duration::from_secs(5)),
        "guarded child survived owner SIGKILL"
    );
    assert!(
        gone_within(helper, Duration::from_secs(5)),
        "helper outside child group survived"
    );
    drop(identities);
}

#[test]
fn abrupt_owner_death_ends_a_tied_child_that_watches_nothing() {
    let _serial = serial();
    let mut owner = role_command("tied_owner").spawn().unwrap();
    let stdout = owner.stdout.take().unwrap();
    let (send, recv) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, pids)) = line.split_once("OWNED ") {
                let pids: Vec<u32> = pids
                    .split_whitespace()
                    .map(|pid| pid.parse().unwrap())
                    .collect();
                send.send(pids).unwrap();
                return;
            }
        }
    });
    let ready = recv.recv_timeout(HANG_LIMIT);
    let identities: Vec<_> = ready
        .iter()
        .flatten()
        .map(|pid| FixtureProcess::live(*pid))
        .collect();
    owner.kill().unwrap();
    owner.wait().unwrap();
    reader.join().unwrap();
    // On Unix the supervisor, the child and the child's own child in
    // another group; on Windows the job holds the child and its child alone.
    let pids = ready.expect("tied owner did not announce its tree");
    let tree = if cfg!(unix) { 3 } else { 2 };
    assert!(pids.len() >= tree, "{pids:?}");
    for pid in pids {
        assert!(
            gone_within(pid, Duration::from_secs(10)),
            "{pid} of the tied tree survived owner SIGKILL"
        );
    }
    drop(identities);
}

/// The supervisor is the child's own voice: what the owner writes reaches
/// the child, what the child writes reaches the owner, and its status is the
/// child's.
#[cfg(unix)]
#[test]
fn a_tied_child_speaks_and_exits_through_its_supervisor() {
    let _serial = serial();
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "read line; echo \"got:$line:$TIED_NAME\"; exit 7"])
        .env("TIED_NAME", "carried");
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let mut input = child.take_stdin().unwrap();
    std::io::Write::write_all(&mut input, b"hello\n").unwrap();
    drop(input);
    let mut output = String::new();
    std::io::Read::read_to_string(&mut child.take_stdout().unwrap(), &mut output).unwrap();
    assert_eq!(output, "got:hello:carried\n");
    assert_eq!(child.wait().unwrap().code(), Some(7));
}

#[test]
fn a_tied_child_ends_with_its_owner_and_leaves_nothing_of_its_tie() {
    let _serial = serial();
    let mut child = OwnedChild::spawn_tied(&mut role_command("sleep")).unwrap();
    let pid = child.id();
    let before = descendants(std::process::id()).unwrap();
    assert!(before.contains(&pid));
    assert!(child.kill_tree().unwrap());
    child.wait().unwrap();
    drop(child);
    assert!(gone_within(pid, Duration::from_secs(5)));
    // The supervisor was reaped: nothing of the tie is left under this
    // process.
    let left: Vec<u32> = descendants(std::process::id())
        .unwrap()
        .into_iter()
        .filter(|left| before.contains(left))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// A tied child that starts a process detached from it (in a session of its
/// own on Linux, off its console and group on Windows) and exits at once,
/// before anything could have looked at what it started and before that
/// process may even have started running, has taken it with it by the time
/// `wait` gives its status: nothing waits on after it. macOS cannot name
/// such a process (docs/INSTALL.md, What each system supports); the test
/// below is its form.
#[cfg(any(target_os = "linux", windows))]
#[test]
fn a_tied_child_that_exits_at_once_leaves_no_detached_descendant() {
    let _serial = serial();
    #[cfg(unix)]
    let mut command = setsid_sleep_from(r#""$@" >/dev/null 2>&1 & echo "READY $!""#);
    #[cfg(windows)]
    let mut command = role_command("leaves_detached");
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let left = ready_number(child.take_stdout().unwrap());
    let identity = FixtureProcess::if_live(left);
    assert!(child.wait().unwrap().success());
    assert!(
        !identity.as_ref().is_some_and(FixtureProcess::runs),
        "{left}, which the tied child left detached from it, still ran when its status came"
    );
}

/// A tied child that starts a process in a session of its own and exits as
/// soon as that process runs, within milliseconds and before anything has
/// looked at the tree, takes it with it once its owner has reaped it.
#[cfg(unix)]
#[test]
fn a_tied_child_that_exits_once_its_setsid_process_runs_leaves_none() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let running = folder.path().join("running");
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            r#"perl -e 'use POSIX; POSIX::setsid(); open(my $f, ">", $ARGV[0]) or die; close $f; sleep 60' "$1" >/dev/null 2>&1 &
d=$!
while [ ! -e "$1" ]; do :; done
echo "READY $d""#,
            "sh",
        ])
        .arg(&running)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let left = ready_number(child.take_stdout().unwrap());
    let identity = FixtureProcess::if_live(left);
    assert!(child.wait().unwrap().success());
    assert!(
        !identity.as_ref().is_some_and(FixtureProcess::runs),
        "{left}, which the tied child left in a session of its own, still ran when its status came"
    );
}

/// A process of a tied tree whose first thread has ended while another
/// runs on is still running, and the tree's end takes it: Linux lists such
/// a process as a zombie.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_childs_process_whose_first_thread_ended_still_ends_with_it() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    // The child exits once this test has looked, when its input closes.
    let mut command = setsid_sleep_from(
        r#""$@" >/dev/null 2>&1 &
until [ -e "$HIDE_PLATFORM_PROC_READY_FILE" ]; do :; done
echo "READY $!"
read -r _ || :"#,
    );
    command
        .env(ROLE, "first_thread_gone")
        .env(READY_FILE, folder.path().join("left"))
        .stdin(Stdio::piped());
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let input = child.take_stdin().unwrap();
    let left = ready_number(child.take_stdout().unwrap());
    let identity = FixtureProcess::live(left);
    assert!(
        identity.runs(),
        "{left}, whose other thread runs, reads as ended"
    );
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(
        !identity.runs(),
        "{left}, whose first thread had ended, still ran when the tied child's status came"
    );
}

/// A supervisor that ends before its child, here killed by the child
/// itself, never lets the child read as ended while it runs: `wait` is an
/// error, not the supervisor's status.
#[cfg(unix)]
#[test]
fn a_tied_child_that_outlives_its_supervisor_never_reads_as_ended() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let ready = folder.path().join("child");
    let mut command = role_command("ends_its_supervisor");
    command.env(READY_FILE, &ready);
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let identity = FixtureProcess::live(announced_pid(&ready));
    let waited = child.wait();
    assert!(
        waited.is_err() || !identity.runs(),
        "{}, the tied child, still ran when its owner was given {waited:?}",
        identity.pid
    );
}

/// An end the supervisor cannot confirm within its bound is an error from
/// every call that would say the child ended, never a status, and its
/// owner's diagnostics say so.
#[cfg(unix)]
#[test]
fn a_tied_end_past_its_bound_is_an_error_not_a_status() {
    let _serial = serial();
    // A log file, as hided's standard error is.
    let log = tempfile::NamedTempFile::new().unwrap();
    let output = role_command("tied_unconfirmed")
        .stderr(log.reopen().unwrap())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("OUTCOME killed=false waited=Err")
            && stdout.contains("again=false ran_on=true"),
        "{stdout}"
    );
    let logged = std::fs::read_to_string(log.path()).unwrap();
    assert!(
        logged.contains("process.tied_tree_outlived_its_end"),
        "{logged}"
    );
}

/// An end the supervisor cannot confirm, reported while its owner's
/// diagnostics are a full pipe, blocks neither the owner's wait for the
/// child nor its drop: the supervisor's diagnostic gives up within a
/// second, and a drop kills a supervisor that does not exit and reaps it.
#[cfg(unix)]
#[test]
fn an_unconfirmed_tied_end_blocks_neither_wait_nor_drop() {
    let _serial = serial();
    let mut owner = role_command("tied_blocked_diagnostics")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let identity = FixtureProcess::live(owner.id());
    // Held unread for the role's life.
    let _diagnostics = owner.stderr.take().unwrap();
    let (said, heard) = mpsc::channel();
    let stdout = owner.stdout.take().unwrap();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains("OUTCOME ") {
                let _ = said.send(line);
            }
        }
    });
    let outcome = heard.recv_timeout(HANG_LIMIT);
    drop(identity);
    let _ = owner.wait();
    let outcome = outcome.expect("the owner was still waiting for its tied child");
    let number = |key: &str| -> u128 {
        outcome
            .split_once(&format!("{key}="))
            .and_then(|(_, rest)| rest.split(' ').next()?.parse().ok())
            .unwrap_or_else(|| panic!("{outcome}"))
    };
    assert!(
        outcome.contains("killed=false waited=false") && outcome.contains("again=false"),
        "{outcome}"
    );
    assert!(number("waited_ms") < 5_000, "{outcome}");
    assert!(number("dropped_ms") < 10_000, "{outcome}");
}

/// The supervisor lets its child go only once its owner answers `spawned`:
/// an owner that does not answer, as one past its start bound never does,
/// leaves a child that never ran, which the supervisor ends itself. This
/// test is that owner, so it decides when, and whether, the answer comes.
#[cfg(unix)]
#[test]
fn a_tied_supervisor_lets_its_child_go_only_once_its_owner_answers() {
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::CommandExt;

    let _serial = serial();
    for answers in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let ran = folder.path().join("ran");
        let (owner, supervisor_end) = UnixStream::pair().unwrap();
        let diagnostics = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/null")
            .unwrap();
        let lent = [supervisor_end.as_raw_fd(), diagnostics.as_raw_fd()];
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["/bin/sh", "-c", "touch \"$1\"", "sh"])
            .arg(&ran)
            .env(
                "HIDE_TIED_SUPERVISOR",
                format!("2 {} {} 1000 300", lent[0], lent[1]),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // SAFETY: only fcntl runs after fork, on descriptors that live until
        // spawn returns.
        unsafe {
            command.pre_exec(move || {
                for descriptor in lent {
                    let flags = libc::fcntl(descriptor, libc::F_GETFD);
                    if flags < 0
                        || libc::fcntl(descriptor, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0
                    {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let mut supervisor = command.spawn().unwrap();
        let identity = FixtureProcess::live(supervisor.id());
        drop(supervisor_end);
        drop(diagnostics);
        owner.set_read_timeout(Some(HANG_LIMIT)).unwrap();
        let mut said = BufReader::new(owner.try_clone().unwrap()).lines();
        let spawned = said.next().unwrap().unwrap();
        assert!(spawned.starts_with("spawned "), "{spawned}");
        if answers {
            (&owner).write_all(b"go\n").unwrap();
        }
        let rest: Vec<String> = said.map(Result::unwrap).collect();
        let status = supervisor.wait().unwrap();
        drop(identity);
        if answers {
            assert!(
                rest.first()
                    .is_some_and(|line| line.starts_with("started ")),
                "{rest:?}"
            );
            assert!(status.success(), "{status:?} {rest:?}");
            assert!(ran.exists(), "the child never ran once it was let go");
        } else {
            assert_eq!(
                rest,
                [
                    format!("failed {}", libc::ETIMEDOUT),
                    "confirmed 0".to_owned()
                ]
            );
            assert_eq!(status.code(), Some(127));
            assert!(!ran.exists(), "the child ran with no answer from its owner");
        }
    }
}

/// After an app update replaced this program's file, macOS refuses to start
/// a tied child with an error that says so, since its supervisor would be
/// another build; Linux still runs the file this program runs.
#[cfg(unix)]
#[test]
fn a_tied_child_after_this_programs_file_was_replaced() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("program");
    copy_program(&std::env::current_exe().unwrap(), &program);
    let output = role_command_from(&program, "tied_after_update")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected = if cfg!(target_os = "macos") {
        "OUTCOME refused replaced=true"
    } else {
        "OUTCOME started"
    };
    assert!(stdout.contains(expected), "{stdout}");
}

/// Dropping tied children whose end cannot be confirmed, while the owner's
/// standard error is a full pipe, leaves no thread and no unreaped child
/// behind, and never makes the owner's standard error nonblocking.
#[cfg(unix)]
#[test]
fn unconfirmed_tied_drops_leave_no_thread_or_child_behind() {
    let _serial = serial();
    let mut owner = role_command("tied_drops_unconfirmed")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let identity = FixtureProcess::live(owner.id());
    // Held unread for the role's life.
    let _diagnostics = owner.stderr.take().unwrap();
    let (said, heard) = mpsc::channel();
    let stdout = owner.stdout.take().unwrap();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains("OUTCOME ") {
                let _ = said.send(line);
            }
        }
    });
    let outcome = heard.recv_timeout(Duration::from_secs(120));
    drop(identity);
    let _ = owner.wait();
    let outcome = outcome.expect("the owner did not finish its drops");
    let number = |key: &str| -> usize {
        outcome
            .split_once(&format!("{key}="))
            .and_then(|(_, rest)| rest.split(' ').next()?.parse().ok())
            .unwrap_or_else(|| panic!("{outcome}"))
    };
    assert_eq!(
        number("threads_after"),
        number("threads_before"),
        "{outcome}"
    );
    assert_eq!(number("unreaped"), 0, "{outcome}");
    assert!(outcome.contains("blocking=true"), "{outcome}");
}

/// The tree's own signals to its group as the child starts (a `kill 0`)
/// do not end its supervisor, so the end still takes a process the child
/// left in a session of its own.
#[cfg(unix)]
#[test]
fn a_group_signal_as_a_tied_child_starts_leaves_its_end_whole() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let mut command = setsid_sleep_from(
        r#"trap '' HUP INT QUIT TERM
kill -TERM 0; kill -HUP 0; kill -INT 0; kill -QUIT 0
"$@" >/dev/null 2>&1 &
until [ -e "$HIDE_PLATFORM_PROC_READY_FILE" ]; do :; done
echo "READY $!"
read -r _ || :"#,
    );
    command
        .env(READY_FILE, folder.path().join("left"))
        .stdin(Stdio::piped());
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let input = child.take_stdin().unwrap();
    let left = ready_number(child.take_stdout().unwrap());
    let identity = FixtureProcess::live(left);
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(
        !identity.runs(),
        "{left}, which the tied child left in a session of its own, still ran when its status came"
    );
}

/// A tied child gets the signals its owner gave it, not the ones its
/// supervisor ignores: a terminate it sends itself ends it.
#[cfg(unix)]
#[test]
fn a_tied_child_runs_with_the_signals_its_owner_gave_it() {
    use std::os::unix::process::ExitStatusExt;
    let _serial = serial();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "kill -TERM $$; exit 3"]);
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGTERM));
}

/// A tied tree whose processes each start the next and exit, faster than a
/// look at the table can find them, has not ended while one of them still
/// runs: its end waits for the kernel to say that nothing is left.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_tree_that_keeps_starting_processes_ends_only_once_none_is_left() {
    let _serial = serial();
    let mark = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let mut command = role_command("hopper");
    command.env(HOPPER, &mark);
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let waited = child.wait();
    let left = hoppers(&mark);
    for pid in &left {
        // SAFETY: a plain signal to a process this test's role started.
        unsafe { libc::kill(*pid as libc::pid_t, libc::SIGKILL) };
    }
    assert!(
        waited.is_err() || left.is_empty(),
        "{left:?} still ran when the tied child's owner was given {waited:?}"
    );
    assert!(waited.is_ok(), "{waited:?}");
}

/// A process of a tied tree that cannot be pinned is not absent: the end
/// that could not kill it is unconfirmed, never a status.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_process_that_cannot_be_pinned_leaves_the_end_unconfirmed() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let output = role_command("tied_owner_unpinned")
        .env(READY_FILE, folder.path().join("left"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("OUTCOME waited=false ran_on=true"),
        "{stdout}"
    );
}

/// Ending a tied child ends every process of its tree before the owner has
/// reaped the child: none of them is still on its way out once `kill_tree`
/// and `wait` return, one in a session of its own included.
#[cfg(unix)]
#[test]
fn a_killed_tied_tree_has_ended_when_its_child_is_reaped() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    // The helper writes the file once it has left for a session of its own.
    let mut command = setsid_sleep_from(
        r#""$@" >/dev/null 2>&1 &
until [ -e "$HIDE_PLATFORM_PROC_READY_FILE" ]; do :; done
echo "READY $!"
exec sleep 60"#,
    );
    command.env(READY_FILE, folder.path().join("left"));
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let left = ready_number(child.take_stdout().unwrap());
    let _identity = FixtureProcess::live(left);
    let tree = descendants(child.id()).unwrap();
    assert!(tree.contains(&left), "{tree:?} {left}");
    assert!(child.kill_tree().unwrap());
    child.wait().unwrap();
    let alive: Vec<u32> = tree.into_iter().filter(|pid| is_alive(*pid)).collect();
    assert!(
        alive.is_empty(),
        "{alive:?} of the tied tree outlived its end"
    );
}

/// A process a tied child started through a shell that has since exited
/// has no parent left under the child, and still ends with the child's
/// kill: on Linux it comes back under the supervisor.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_childs_orphan_ends_with_its_kill() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let mut command = setsid_sleep_from(LEAVES_ORPHAN);
    command.env(READY_FILE, folder.path().join("left"));
    let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
    let orphan = orphaned_number(child.take_stdout().unwrap());
    let _identity = FixtureProcess::live(orphan);
    assert!(child.kill_tree().unwrap());
    child.wait().unwrap();
    assert!(
        !is_alive(orphan),
        "{orphan}, the tied child's orphan, outlived its kill"
    );
}

/// The same orphan ends with the owner's death, which no destructor sees.
#[cfg(target_os = "linux")]
#[test]
fn a_tied_childs_orphan_ends_with_its_owners_death() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let mut owner = role_command("tied_owner_orphan")
        .env(READY_FILE, folder.path().join("left"))
        .spawn()
        .unwrap();
    let stdout = owner.stdout.take().unwrap();
    let (send, recv) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, pid)) = line.split_once("OWNED ") {
                send.send(pid.trim().parse::<u32>().unwrap()).unwrap();
                return;
            }
        }
    });
    let orphan = recv
        .recv_timeout(HANG_LIMIT)
        .expect("the owner did not announce its tied child's orphan");
    let _identity = FixtureProcess::live(orphan);
    owner.kill().unwrap();
    owner.wait().unwrap();
    reader.join().unwrap();
    assert!(
        gone_within(orphan, Duration::from_secs(10)),
        "{orphan}, the tied child's orphan, survived its owner's death"
    );
}

#[test]
fn repeated_guarded_work_releases_children_and_capture_resources() {
    let _serial = serial();
    for _ in 0..10 {
        let deadline = Instant::now() + HANG_LIMIT;
        let mut command = role_command("echo");
        command.stdin(Stdio::null());
        let mut child = OwnedChild::spawn_guarded(command, deadline).unwrap();
        let pid = child.id();
        assert!(
            child
                .capture_until(deadline, 64 * 1024)
                .unwrap()
                .status
                .success()
        );
        drop(child);
        // This test's own child, not the process's whole count: tests in
        // other modules of this binary start and end children meanwhile.
        // An unreaped child is still in the table under this process.
        assert!(
            !hide_platform::process::descendants(std::process::id())
                .unwrap()
                .contains(&pid)
        );
    }
}

/// A detached child holds none of its parent's standard handles: whoever reads
/// the parent's output sees it end when the parent exits, not when the daemon
/// it started does. Windows hands a child every inheritable handle, and the
/// parent's output pipe is one.
#[test]
fn a_detached_child_leaves_its_parents_output_to_end_with_the_parent() {
    let _serial = serial();
    let mut parent = role_command("detacher").spawn().unwrap();
    let stdout = parent.stdout.take().unwrap();
    let (named, heard_name) = mpsc::channel();
    let (ended, heard_end) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, number)) = line.split_once("READY ") {
                let _ = named.send(number.trim().parse::<u32>().unwrap());
            }
        }
        let _ = ended.send(());
    });
    let daemon = heard_name
        .recv_timeout(Duration::from_secs(30))
        .expect("the detacher named its child");
    assert!(parent.wait().unwrap().success(), "the detacher ended");
    let closed = heard_end.recv_timeout(Duration::from_secs(15));
    let _ = kill_tree(daemon);
    assert!(
        closed.is_ok(),
        "the parent's output stayed open after it exited: its detached child holds it"
    );
}

/// What a supervisor hands a program besides its standard streams: a
/// debugging pipe, a readiness pipe. This test lends one to the detacher the
/// way a supervisor lends it to `hide connect`.
fn lend(command: &mut Command, writer: &std::io::PipeWriter) {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        use std::os::unix::process::CommandExt;
        let descriptor = writer.as_raw_fd();
        // SAFETY: only `fcntl` runs after fork, and it is async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                if libc::fcntl(descriptor, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        // The child inherits every inheritable handle; this one is offered to it alone.
        let _ = command;
        // SAFETY: the handle is the open write end this test owns.
        let marked = unsafe {
            SetHandleInformation(
                writer.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        };
        assert!(
            marked != 0,
            "the write end could not be offered to the child"
        );
    }
}

/// A detached child holds none of the descriptors or handles its parent was
/// given beyond the standard ones. A daemon started by a program a supervisor
/// launched with a pipe of its own would otherwise keep that pipe open for as
/// long as the daemon lives, and a supervisor that waits for the pipe to close
/// (a test runner closing an app, a terminal waiting for its job) waits for
/// the daemon, which is meant to outlive the program that started it.
#[test]
fn a_detached_child_holds_none_of_its_parents_extra_descriptors() {
    let _serial = serial();
    let (mut reader, writer) = std::io::pipe().unwrap();
    let mut command = role_command("detacher");
    lend(&mut command, &writer);
    let mut parent = command.spawn().unwrap();
    drop(writer);
    let stdout = parent.stdout.take().unwrap();
    let (named, heard_name) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some((_, number)) = line.split_once("READY ") {
                let _ = named.send(number.trim().parse::<u32>().unwrap());
            }
        }
    });
    let (ended, heard_end) = mpsc::channel();
    thread::spawn(move || {
        // End of input, or a broken pipe on Windows, is the answer: nothing holds the write end.
        let mut byte = [0u8; 1];
        while matches!(reader.read(&mut byte), Ok(read) if read > 0) {}
        let _ = ended.send(());
    });
    let daemon = heard_name
        .recv_timeout(Duration::from_secs(30))
        .expect("the detacher named its child");
    assert!(parent.wait().unwrap().success(), "the detacher ended");
    let closed = heard_end.recv_timeout(Duration::from_secs(15));
    let _ = kill_tree(daemon);
    assert!(
        closed.is_ok(),
        "the pipe lent to the detacher stayed open after it exited: its detached child holds it"
    );
}

/// An owned `tree` child and the pid of its grandchild.
fn owned_tree() -> (OwnedChild, u32) {
    owned_role("tree")
}

fn owned_role(role: &str) -> (OwnedChild, u32) {
    let mut child = OwnedChild::spawn(&mut role_command(role)).unwrap();
    let number = ready_number(child.take_stdout().unwrap());
    (child, number)
}

#[test]
fn killing_an_owned_tree_ends_the_child_and_what_it_started() {
    let _serial = serial();
    let (mut child, grandchild) = owned_tree();
    let pid = child.id();
    assert!(is_alive(pid) && is_alive(grandchild));
    child.kill_tree().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success());
    assert!(
        gone_within(grandchild, Duration::from_secs(10)),
        "the grandchild survived"
    );
    assert!(gone_within(pid, Duration::from_secs(10)));
}

#[test]
fn dropping_the_owner_ends_the_tree() {
    let _serial = serial();
    let (child, grandchild) = owned_tree();
    let pid = child.id();
    drop(child);
    assert!(
        gone_within(grandchild, Duration::from_secs(10)),
        "the grandchild survived"
    );
    assert!(gone_within(pid, Duration::from_secs(10)));
}

#[test]
fn ending_a_tree_says_whether_anything_was_running() {
    let _serial = serial();
    let (mut child, grandchild) = owned_tree();
    assert!(
        child.kill_tree().unwrap(),
        "a running tree was there to end"
    );
    child.wait().unwrap();
    assert!(gone_within(grandchild, Duration::from_secs(10)));
    assert!(!child.kill_tree().unwrap(), "nothing was left to end");
}

#[test]
fn killing_by_pid_ends_the_process_and_its_descendants() {
    let _serial = serial();
    let mut command = role_command("tree");
    let mut child = command.spawn().unwrap();
    let grandchild = ready_number(child.stdout.take().unwrap());
    kill_tree(child.id()).unwrap();
    child.wait().unwrap();
    assert!(
        gone_within(grandchild, Duration::from_secs(10)),
        "the grandchild survived"
    );
}

/// `pid` as it runs now, as a pane record names it.
fn recorded(pid: u32) -> hide_platform::process::Recorded {
    hide_platform::process::Recorded {
        pid,
        started: hide_platform::process::start_time(pid).unwrap(),
    }
}

/// A pane's shell runs alone while ending its session would end nothing
/// else (with-hide/hide-private#646). On Unix that is every process of the
/// session it leads, one left there by a process that exited included,
/// though it is no descendant of the shell any more; a pid that names
/// another process than the one recorded is no answer at all.
#[cfg(unix)]
#[test]
fn a_session_leader_runs_alone_until_its_session_holds_another_process() {
    use hide_platform::process::{Recorded, runs_alone};
    let _serial = serial();
    // The holder's end ends the shell's session whichever holder it is.
    let holder = recorded(std::process::id());
    let mut alone = role_command("session_alone").spawn().unwrap();
    let leader = recorded(ready_number(alone.stdout.take().unwrap()));
    assert!(runs_alone(holder, leader).unwrap());
    let taken = Recorded {
        started: leader.started + 1,
        ..leader
    };
    assert!(
        runs_alone(holder, taken).is_err(),
        "a pid another process took is not the recorded shell"
    );
    kill_tree(leader.pid).unwrap();
    alone.wait().unwrap();

    let mut with = role_command("session_with_orphan").spawn().unwrap();
    let orphan = ready_number(with.stdout.take().unwrap());
    let leader = recorded(with.id());
    assert!(
        !hide_platform::process::descendants(leader.pid)
            .unwrap()
            .contains(&orphan),
        "the orphan was handed to another parent"
    );
    assert!(
        !runs_alone(holder, leader).unwrap(),
        "a process left in the session is ended with it"
    );
    hide_platform::process::terminate(orphan).unwrap();
    kill_tree(leader.pid).unwrap();
    with.wait().unwrap();
}

/// On Windows a shell runs alone while the kill-on-close job its holder
/// holds it in runs nothing else: this process stands for the holder,
/// holding the job of a [`hide_platform::process::Session`] as a holder
/// does, its handle never inherited. A process in that job that is no
/// descendant of the shell is ended with the job, so it counts; a holder
/// that holds no job of the shell, and a pid another process took, are no
/// answer at all.
#[cfg(windows)]
#[test]
fn a_shell_runs_alone_until_the_job_its_holder_holds_runs_another_process() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

    use hide_platform::process::{Recorded, Session, SessionEnd, runs_alone};
    let _serial = serial();
    let holder = recorded(std::process::id());
    let mut session = Session::new().unwrap();
    let job = session.job();
    let join = |child: &std::process::Child| {
        // SAFETY: both handles are open for the call.
        let joined = unsafe { AssignProcessToJobObject(job.cast(), child.as_raw_handle().cast()) };
        assert_ne!(joined, 0, "{}", std::io::Error::last_os_error());
    };
    let mut shell = role_command("sleep").spawn().unwrap();
    ready_number(shell.stdout.take().unwrap());
    let outside = recorded(shell.id());
    assert!(
        runs_alone(holder, outside).is_err(),
        "a holder that holds no job of the shell cannot say"
    );
    join(&shell);
    session.adopt(shell.id()).unwrap();
    let shell_recorded = recorded(shell.id());
    assert!(runs_alone(holder, shell_recorded).unwrap());
    assert!(
        runs_alone(
            holder,
            Recorded {
                started: shell_recorded.started + 1,
                ..shell_recorded
            }
        )
        .is_err(),
        "a pid another process took is not the recorded shell"
    );
    let mut beside = role_command("sleep").spawn().unwrap();
    ready_number(beside.stdout.take().unwrap());
    join(&beside);
    assert!(
        !runs_alone(holder, shell_recorded).unwrap(),
        "a process of the job that is no descendant of the shell ends with it"
    );
    assert_eq!(
        session.end(Duration::from_secs(10)).unwrap(),
        SessionEnd::Ended
    );
    shell.wait().unwrap();
    beside.wait().unwrap();
}

#[test]
fn killing_a_process_that_is_already_gone_is_not_an_error() {
    let _serial = serial();
    let mut child = role_command("sleep").spawn().unwrap();
    let pid = child.id();
    child.kill().unwrap();
    child.wait().unwrap();
    // Windows keeps an exited process until its last handle closes.
    drop(child);
    kill_tree(pid).unwrap();
}

/// What a newer app asks of the Herdr server an older one started: the file
/// the server runs stays the one it started from while the app around it is
/// renamed aside and a new file takes its path, as replacing an app does.
#[test]
fn the_image_of_a_process_is_the_file_it_started_from_wherever_that_file_goes() {
    let _serial = serial();
    let root = tempfile::tempdir().unwrap();
    let resources = root
        .path()
        .join("Old.app")
        .join("Contents")
        .join("Resources");
    std::fs::create_dir_all(&resources).unwrap();
    let program = resources.join(format!("program{}", std::env::consts::EXE_SUFFIX));
    copy_program(&std::env::current_exe().unwrap(), &program);
    let started_from = file_id(&program).unwrap();
    let mut child = role_command_from(&program, "sleep").spawn().unwrap();
    ready_number(child.stdout.take().unwrap());
    let pid = child.id();

    let first = image_of(pid);
    if cfg!(windows) {
        assert_eq!(first.unwrap_err().kind(), ErrorKind::Unsupported);
        child.kill().unwrap();
        child.wait().unwrap();
        return;
    }
    let first = first.unwrap();
    assert_eq!(first.file, started_from);
    assert_eq!(first.path, canonical(&program).unwrap());

    let aside = root.path().join("Old.app.bak");
    std::fs::rename(root.path().join("Old.app"), &aside).unwrap();
    let moved = aside
        .join("Contents")
        .join("Resources")
        .join(program.file_name().unwrap());
    let renamed = image_of(pid).unwrap();
    assert_eq!(renamed.file, started_from);
    assert_eq!(renamed.path, canonical(&moved).unwrap());

    std::fs::remove_file(&moved).unwrap();
    std::fs::write(&moved, b"a newer program").unwrap();
    assert_ne!(file_id(&moved).unwrap(), started_from);
    let replaced = image_of(pid).unwrap();
    assert_eq!(
        replaced.file, started_from,
        "a new file at the path is not the one running"
    );
    assert_eq!(replaced.path, canonical(&moved).unwrap());

    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(image_of(pid).unwrap_err().kind(), ErrorKind::NotFound);
}

/// A program file with a second name, as a hard-linked build has: macOS names
/// it by whichever was used last, so opening it by the other name while the
/// process's image is read must not lose the image. An owner that cannot read
/// its own image starts no tied child.
#[cfg(target_os = "macos")]
#[test]
fn the_image_of_a_process_is_read_while_its_file_is_opened_by_another_name() {
    let _serial = serial();
    let root = tempfile::tempdir().unwrap();
    let program = root.path().join("program");
    copy_program(&std::env::current_exe().unwrap(), &program);
    let other = root.path().join("other");
    std::fs::hard_link(&program, &other).unwrap();
    let file = file_id(&program).unwrap();
    let mut child = role_command_from(&program, "sleep").spawn().unwrap();
    ready_number(child.stdout.take().unwrap());
    let pid = child.id();

    let read = std::sync::atomic::AtomicBool::new(false);
    let lost: Vec<String> = thread::scope(|scope| {
        scope.spawn(|| {
            while !read.load(std::sync::atomic::Ordering::Relaxed) {
                drop(std::fs::File::open(&other).unwrap());
            }
        });
        let lost = (0..5_000)
            .filter_map(|_| match image_of(pid) {
                Ok(image) if image.file == file => None,
                other => Some(format!("{other:?}")),
            })
            .collect();
        read.store(true, std::sync::atomic::Ordering::Relaxed);
        lost
    });
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(lost.is_empty(), "{} of 5000, first {}", lost.len(), lost[0]);
}

/// What tells a record from an earlier boot: the same id for as long as the
/// machine runs, on the systems whose start times count from the boot.
#[test]
fn the_boot_id_names_this_boot_and_holds_still() {
    let first = boot_id();
    if cfg!(windows) {
        assert_eq!(first.unwrap_err().kind(), ErrorKind::Unsupported);
        return;
    }
    let first = first.unwrap();
    assert!(!first.is_empty());
    assert_eq!(boot_id().unwrap(), first);
}

/// What tells a file written before this boot: the boot began before this
/// test's process did, not long ago in the clock's terms, and holds still.
#[test]
fn the_boot_time_is_before_this_process_and_holds_still() {
    let booted = hide_platform::process::boot_time().unwrap();
    let now = std::time::SystemTime::now();
    assert!(booted < now, "{booted:?} is not before {now:?}");
    assert!(booted > std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000));
    let again = hide_platform::process::boot_time().unwrap();
    let apart = again
        .duration_since(booted)
        .unwrap_or_else(|earlier| earlier.duration());
    assert!(apart <= std::time::Duration::from_secs(2), "{apart:?}");
}

/// What keeps a device's old Herdr copy while a server runs it: the
/// processes that run a file are found by the file, wherever it went, and a
/// file no process runs has none.
#[test]
fn the_processes_running_a_file_are_found_by_the_file_not_its_path() {
    let _serial = serial();
    let root = tempfile::tempdir().unwrap();
    let program = root
        .path()
        .join(format!("program{}", std::env::consts::EXE_SUFFIX));
    copy_program(&std::env::current_exe().unwrap(), &program);
    let unused = root
        .path()
        .join(format!("unused{}", std::env::consts::EXE_SUFFIX));
    copy_program(&std::env::current_exe().unwrap(), &unused);
    let file = file_id(&program).unwrap();
    let mut child = role_command_from(&program, "sleep").spawn().unwrap();
    ready_number(child.stdout.take().unwrap());
    let pid = child.id();

    assert_eq!(running(&file).unwrap(), vec![pid]);
    assert_eq!(
        running(&file_id(&unused).unwrap()).unwrap(),
        Vec::<u32>::new()
    );

    // Windows names an image by its path alone, so a renamed one is only
    // ever left out there, never taken for another file's.
    let moved = root.path().join("moved");
    std::fs::rename(&program, &moved).unwrap();
    if cfg!(windows) {
        assert!(running(&file_id(&unused).unwrap()).unwrap().is_empty());
    } else {
        assert_eq!(running(&file).unwrap(), vec![pid]);
    }

    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(running(&file).unwrap(), Vec::<u32>::new());
}

/// A copy of `from` at `to` that runs as a program of its own, its bytes
/// written rather than cloned (`docs/TESTING.md`, rule 8).
fn copy_program(from: &std::path::Path, to: &std::path::Path) {
    let mut source = std::fs::File::open(from).unwrap();
    let mut target = std::fs::File::create(to).unwrap();
    std::io::copy(&mut source, &mut target).unwrap();
    target
        .set_permissions(source.metadata().unwrap().permissions())
        .unwrap();
}

/// What closing a worktree's panes waits for: a running process holds its
/// working folder on Windows, so the folder cannot be renamed until the
/// process has ended, and `start_time` is what says it has.
#[test]
fn a_folder_that_is_a_running_processes_working_folder_moves_once_it_has_ended() {
    let _serial = serial();
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("worktree");
    std::fs::create_dir(&folder).unwrap();
    let mut child = role_command("sleep").current_dir(&folder).spawn().unwrap();
    ready_number(child.stdout.take().unwrap());
    let started = start_time(child.id()).unwrap();
    let aside = root.path().join("aside");
    if cfg!(windows) {
        let refused = std::fs::rename(&folder, &aside).unwrap_err();
        assert!(folder.is_dir() && !aside.exists(), "{refused}");
    }
    let pid = child.id();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(
        start_time(pid).map_or(true, |now| now != started),
        "an ended process is no longer the one that was read"
    );
    std::fs::rename(&folder, &aside).unwrap();
    assert!(aside.is_dir() && !folder.exists());
}

#[test]
fn a_pid_that_names_no_process_to_signal_is_refused() {
    let _serial = serial();
    for pid in [0, 1, i32::MAX as u32 + 1, u32::MAX] {
        for result in [
            kill_tree(pid),
            terminate(pid),
            terminate_group(pid).map(drop),
        ] {
            assert_eq!(
                result.unwrap_err().kind(),
                ErrorKind::InvalidInput,
                "pid {pid}"
            );
        }
    }
}

#[test]
fn terminating_ends_the_process() {
    let _serial = serial();
    let mut child = OwnedChild::spawn(&mut role_command("sleep")).unwrap();
    ready_number(child.take_stdout().unwrap());
    terminate(child.id()).unwrap();
    assert!(!child.wait().unwrap().success());
}

/// How agent sleep ends a pane's foreground job: the agent and the helpers it
/// started end (its own group on Unix, its process tree on Windows), and a
/// process outside the job, the pane's shell or another pane, keeps running.
#[test]
fn ending_a_job_ends_its_leader_and_what_it_started_and_nothing_else() {
    let _serial = serial();
    let mut bystander = OwnedChild::spawn(&mut role_command("sleep")).unwrap();
    ready_number(bystander.take_stdout().unwrap());
    // An owned child leads its own group on Unix, as a terminal's foreground
    // job does, and its child joins that group.
    let mut leader = OwnedChild::spawn(&mut role_command("tree")).unwrap();
    let helper = ready_number(leader.take_stdout().unwrap());
    let _helper = FixtureProcess::live(helper);

    assert_eq!(
        terminate_group(leader.id()).unwrap(),
        GroupEnd::Ended { left: Vec::new() }
    );

    assert!(!leader.wait().unwrap().success());
    assert!(
        gone_within(helper, Duration::from_secs(10)),
        "the leader's helper survived"
    );
    assert!(is_alive(bystander.id()), "a process outside the job ended");
    bystander.kill_tree().unwrap();
}

/// A job that ended on its own between the engine naming it and the end is told
/// as such, not as a failure to end it.
#[test]
fn ending_a_job_whose_leader_has_ended_finds_it_gone() {
    let _serial = serial();
    let mut child = role_command("sleep").spawn().unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    // `child` is kept: on Windows its handle keeps the pid from being handed
    // to a process that starts meanwhile.
    assert_eq!(terminate_group(child.id()).unwrap(), GroupEnd::Gone);
    drop(child);
}

/// An agent asked to quit with its own key can be anywhere in its exit when
/// its job is told to end: no such point is a failure to end it. macOS answers
/// the group's signal there as it answers one that is not allowed
/// (with-hide/hide#4519).
#[cfg(unix)]
#[test]
fn ending_a_job_on_its_way_out_is_no_failure() {
    let _serial = serial();
    // The leader is the last to hold a terminal whose output nobody reads: on
    // macOS its exit waits there a moment before it gives the output up.
    let terminal = line_input::terminal();
    let mut output = terminal.slave;
    output.write_all(b"unread").unwrap();
    let mut leader = OwnedChild::spawn(role_command("sleep").stderr(output)).unwrap();
    ready_number(leader.take_stdout().unwrap());

    terminate(leader.id()).unwrap();

    let asked = Instant::now();
    loop {
        // Read before the end is asked, so the last one meets a leader that
        // has ended and is not collected yet.
        let exiting = is_alive(leader.id());
        if let Err(error) = terminate_group(leader.id()) {
            panic!("refused, the leader still exiting = {exiting}: {error}");
        }
        if !exiting {
            break;
        }
        assert!(asked.elapsed() < HANG_LIMIT, "the leader never ended");
        thread::yield_now();
    }
}

#[test]
fn liveness_is_what_the_system_says() {
    let _serial = serial();
    assert!(is_alive(std::process::id()));
    assert!(!is_alive(0));
    // The init process belongs to another account: it exists.
    #[cfg(unix)]
    assert!(is_alive(1));
    let mut child = role_command("sleep").spawn().unwrap();
    let pid = child.id();
    assert!(is_alive(pid));
    child.kill().unwrap();
    wait_unreaped(&mut child);
    assert!(
        !is_alive(pid),
        "an ended child counted as alive before it was reaped"
    );
    child.wait().unwrap();
}

/// Waits for `child` to end without reaping it, so the system still holds its
/// pid: a Unix zombie that answers signal 0, or a Windows process the
/// `Child`'s handle keeps open.
fn wait_unreaped(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        // SAFETY: an all-zero `siginfo_t` is a valid value.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: `waitid` writes only into `info`, and `WNOWAIT` leaves the
        // child to be reaped by `Child::wait`.
        let waited = unsafe {
            libc::waitid(
                libc::P_PID,
                child.id(),
                &mut info,
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        assert_eq!(waited, 0, "{}", std::io::Error::last_os_error());
        // SAFETY: signal 0 only checks that the process exists.
        let signalled = unsafe { libc::kill(child.id() as libc::pid_t, 0) };
        assert_eq!(signalled, 0, "the ended child is no longer the system's");
    }
    #[cfg(windows)]
    child.wait().unwrap();
}

#[test]
fn a_child_names_its_parent_and_starts_after_it() {
    let _serial = serial();
    let mut child = role_command("sleep").spawn().unwrap();
    let pid = child.id();
    ready_number(child.stdout.take().unwrap());
    assert_eq!(parent_of(pid).unwrap(), std::process::id());
    let own = start_time(std::process::id()).unwrap();
    let theirs = start_time(pid).unwrap();
    assert!(
        theirs >= own,
        "the child started before its parent: {theirs} < {own}"
    );
    assert_eq!(
        start_time(pid).unwrap(),
        theirs,
        "a start time does not move"
    );
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn a_pid_that_does_not_exist_is_not_found() {
    let _serial = serial();
    let mut child = role_command("sleep").spawn().unwrap();
    let pid = child.id();
    child.kill().unwrap();
    child.wait().unwrap();
    drop(child);
    assert!(gone_within(pid, Duration::from_secs(5)));
    assert_eq!(parent_of(pid).unwrap_err().kind(), ErrorKind::NotFound);
    assert_eq!(start_time(pid).unwrap_err().kind(), ErrorKind::NotFound);
    assert_eq!(measure_tree(pid).unwrap_err().kind(), ErrorKind::NotFound);
}

/// A pid above `i32::MAX` fits no Unix `pid_t` and is never one Windows
/// hands out, so every read answers it as a process that has ended, as it
/// answers a pid nothing holds.
#[test]
fn a_pid_the_system_cannot_hold_reads_as_ended() {
    for pid in [i32::MAX as u32 + 1, u32::MAX - 1, u32::MAX] {
        assert!(!is_alive(pid), "pid {pid}");
        for (read, error) in [
            ("start_time", start_time(pid).map(drop)),
            ("parent_of", parent_of(pid).map(drop)),
            ("cpu_time", cpu_time(pid).map(drop)),
            ("name_of", name_of(pid).map(drop)),
            ("argv_of", argv_of(pid).map(drop)),
            (
                "line_input",
                hide_platform::process::line_input(pid).map(drop),
            ),
            ("measure_tree", measure_tree(pid).map(drop)),
            #[cfg(unix)]
            ("cwd_of", cwd_of(pid).map(drop)),
            #[cfg(unix)]
            ("image_of", image_of(pid).map(drop)),
        ] {
            assert_eq!(
                error.unwrap_err().kind(),
                ErrorKind::NotFound,
                "{read} of pid {pid}"
            );
        }
        assert!(descendants(pid).unwrap().is_empty(), "pid {pid}");
        assert!(!descends_from(pid, std::process::id()), "pid {pid}");
    }
}

#[test]
fn the_working_directory_is_the_kernels_answer_or_unsupported() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let mut child = role_command("sleep")
        .current_dir(folder.path())
        .spawn()
        .unwrap();
    let pid = child.id();
    ready_number(child.stdout.take().unwrap());
    match cwd_of(pid) {
        Ok(path) => {
            if cfg!(windows) {
                panic!("Windows reports no working directory");
            }
            assert_eq!(
                hide_platform::fs::identity::canonical(&path).unwrap(),
                hide_platform::fs::identity::canonical(folder.path()).unwrap()
            );
        }
        Err(error) => {
            if !cfg!(windows) {
                panic!("only Windows cannot answer: {error}");
            }
            assert_eq!(error.kind(), ErrorKind::Unsupported);
        }
    }
    child.kill().unwrap();
    child.wait().unwrap();
}

/// The folder another process works in is known on every system: the
/// kernel's answer on macOS and Linux, the process's own parameters on
/// Windows, so a folder a program works in is never removed as unused.
#[test]
fn the_observed_working_directory_is_the_folder_the_process_works_in() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let mut child = role_command("sleep")
        .current_dir(folder.path())
        .spawn()
        .unwrap();
    let pid = child.id();
    ready_number(child.stdout.take().unwrap());
    let observed = observed_cwd_of(pid);
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(
        canonical(observed.unwrap()).unwrap(),
        canonical(folder.path()).unwrap()
    );
}

#[test]
fn the_arguments_are_the_ones_the_process_started_with() {
    let _serial = serial();
    let program = std::env::current_exe().unwrap();
    let arguments = [
        "a word with spaces",
        "",
        "한글",
        "a\"quoted\"word",
        "C:\\a path\\",
    ];
    let mut child = role_command("sleep").args(arguments).spawn().unwrap();
    let pid = child.id();
    ready_number(child.stdout.take().unwrap());
    let actual = argv_of(pid);
    child.kill().unwrap();
    child.wait().unwrap();
    drop(child);
    let expected: Vec<&str> = [
        program.to_str().unwrap(),
        "--exact",
        "process::child_role",
        "--nocapture",
        "--test-threads=1",
    ]
    .into_iter()
    .chain(arguments)
    .collect();
    assert_eq!(actual.unwrap(), expected);
    if !cfg!(windows) {
        assert!(gone_within(pid, Duration::from_secs(5)));
        assert_eq!(
            argv_of(pid).unwrap_err().kind(),
            ErrorKind::NotFound,
            "no process, no arguments"
        );
    }
}

#[test]
fn a_tree_is_counted_and_sized_without_forking() {
    let _serial = serial();
    let (child, _grandchild) = owned_tree();
    let measured = measure_tree(child.id()).unwrap();
    assert_eq!(
        measured.descendants, 1,
        "the child's one child, not the child itself"
    );
    assert!(measured.rss_bytes > 0, "resident memory sums over the tree");
    let alone = measure_tree(std::process::id()).unwrap();
    assert!(alone.rss_bytes > 0);
}

#[test]
fn every_level_of_a_nested_tree_is_counted() {
    // 2026-09-20: a units mix-up in the kernel query counted three children
    // as none; the exact count at depth is what guards it.
    let _serial = serial();
    let (child, _middle) = owned_role("deep");
    let measured = measure_tree(child.id()).unwrap();
    assert_eq!(
        measured.descendants, 2,
        "the `tree` child and the child it started"
    );
}

#[test]
fn every_process_under_a_root_is_listed_parents_first_and_the_root_is_not() {
    let _serial = serial();
    let (child, middle) = owned_role("deep");
    let below = descendants(child.id()).unwrap();
    assert_eq!(
        below.len(),
        2,
        "the `tree` child and the child it started: {below:?}"
    );
    assert_eq!(below[0], middle, "the parent before its child: {below:?}");
    assert!(!below.contains(&child.id()));
    assert!(
        descendants(std::process::id())
            .unwrap()
            .contains(&child.id())
    );
    assert!(
        descendants(u32::MAX - 1).unwrap().is_empty(),
        "no process, no children"
    );
}

#[test]
fn a_process_is_named_by_the_program_it_runs() {
    let program = std::env::current_exe().unwrap();
    let program = program.file_name().unwrap().to_str().unwrap();
    let name = name_of(std::process::id()).unwrap();
    // Linux keeps the first 15 bytes of a command name.
    assert!(
        !name.is_empty() && program.starts_with(&name) && name.len() >= program.len().min(15),
        "{name:?} for {program:?}"
    );
    assert_eq!(
        name_of(u32::MAX - 1).unwrap_err().kind(),
        ErrorKind::NotFound,
        "no process, no name"
    );
}

#[test]
fn a_process_group_lists_its_members_where_the_system_has_them() {
    #[cfg(unix)]
    {
        // SAFETY: getpgrp has no preconditions.
        let group = unsafe { libc::getpgrp() } as u32;
        let members = group_members(group).unwrap();
        assert!(members.contains(&std::process::id()), "{members:?}");
        assert!(
            group_members(u32::MAX >> 2).unwrap().is_empty(),
            "no such group"
        );
    }
    // Windows has no process group: a job's first process stands in for it,
    // and the group is that process and every process under it.
    #[cfg(windows)]
    {
        let _serial = serial();
        let (mut child, grandchild) = owned_tree();
        let members = group_members(child.id()).unwrap();
        assert!(
            members.contains(&child.id()) && members.contains(&grandchild),
            "{members:?}"
        );
        assert_eq!(group_members(grandchild).unwrap(), vec![grandchild]);
        child.kill_tree().unwrap();
        child.wait().unwrap();
        // The held child is known to have ended and keeps its pid. A raw
        // grandchild pid can still be ending or name another process by now.
        assert_eq!(
            group_members(child.id()).unwrap_err().kind(),
            ErrorKind::NotFound,
            "an ended leader leads nothing"
        );
    }
}

#[test]
fn a_running_programs_path_and_account_are_kernel_facts_on_every_system() {
    let pid = std::process::id();
    let started = hide_platform::process::start_time(pid).unwrap();
    let actual = hide_platform::process::image_path(pid).unwrap();
    let expected = std::env::current_exe().unwrap();
    assert_eq!(
        hide_platform::fs::identity::canonical(&actual).unwrap(),
        hide_platform::fs::identity::canonical(&expected).unwrap(),
    );
    assert!(hide_platform::process::same_account(pid).unwrap());
    assert_eq!(hide_platform::process::start_time(pid).unwrap(), started);
    assert!(hide_platform::process::image_path(u32::MAX - 1).is_err());
    assert!(hide_platform::process::same_account(u32::MAX - 1).is_err());
    #[cfg(unix)]
    {
        // The SSH walk may stop above the login shell at another
        // account's daemon, even when that account's image is protected.
        // SAFETY: getuid has no arguments and cannot fail.
        if unsafe { libc::getuid() } != 0 {
            assert!(!hide_platform::process::same_account(1).unwrap());
        }
    }
}

/// A caller's walk to the account boundary goes through root processes it
/// cannot inspect: the setuid root `login` macOS's Terminal starts every
/// shell under, whose parent is the Terminal. Unix names any process's
/// parent, as `ps` lists it, and so does `parent_of`; macOS's libproc
/// refuses a root process's details to this account (#3562).
#[cfg(unix)]
#[test]
fn another_accounts_process_names_its_parent_as_ps_lists_it() {
    // SAFETY: getuid has no arguments and cannot fail.
    if unsafe { libc::getuid() } == 0 {
        return;
    }
    let listing = Command::new("ps")
        .args(["-A", "-o", "pid=,ppid=,uid="])
        .output()
        .unwrap();
    assert!(listing.status.success(), "{listing:?}");
    let rows: Vec<[u32; 3]> = String::from_utf8(listing.stdout)
        .unwrap()
        .lines()
        .filter_map(|row| {
            let fields: Vec<u32> = row
                .split_whitespace()
                .map(|field| field.parse().ok())
                .collect::<Option<_>>()?;
            fields.try_into().ok()
        })
        .collect();
    // A root process started by another one, launchd's or init's children,
    // and the root of the tree itself.
    let (pid, parent) = rows
        .iter()
        .find(|[pid, parent, uid]| *uid == 0 && *pid > 1 && *parent >= 1 && is_alive(*pid))
        .map(|[pid, parent, _]| (*pid, *parent))
        .expect("a root process under another");
    let (root, root_parent) = rows
        .iter()
        .find(|[pid, ..]| *pid == 1)
        .map(|[pid, parent, _]| (*pid, *parent))
        .expect("the root of the tree");
    #[cfg(target_os = "macos")]
    assert_eq!(
        name_of(pid).unwrap_err().kind(),
        ErrorKind::PermissionDenied,
        "libproc refuses root process {pid} to this account"
    );
    for (pid, parent) in [(pid, parent), (root, root_parent)] {
        // A process that ends between the two reads names no parent.
        match parent_of(pid) {
            Ok(read) => assert_eq!(read, parent, "the parent of root process {pid}"),
            Err(error) => {
                assert_eq!(error.kind(), ErrorKind::NotFound, "process {pid}: {error}");
                assert!(!is_alive(pid));
            }
        }
    }
}

/// Sets the access list of `pid`, a process this test started, to the one
/// `sddl` writes.
#[cfg(windows)]
fn set_process_access(pid: u32, sddl: &str) {
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_KERNEL_OBJECT,
        SetSecurityInfo,
    };
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION,
    };
    use windows_sys::Win32::Storage::FileSystem::WRITE_DAC;
    use windows_sys::Win32::System::Threading::OpenProcess;

    let text: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: `text` is NUL-terminated and `descriptor` receives a
    // LocalAlloc buffer freed below.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(made, 0, "{sddl} is no security descriptor");
    let (mut present, mut acl, mut defaulted) = (0, std::ptr::null_mut(), 0);
    // SAFETY: `descriptor` is the one made above; the out pointers are live.
    let read =
        unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) };
    assert_ne!(read, 0);
    // SAFETY: a plain open of a process this test started, which it owns.
    let process = unsafe { OpenProcess(WRITE_DAC, 0, pid) };
    assert!(!process.is_null(), "{}", std::io::Error::last_os_error());
    // SAFETY: the handle is open with WRITE_DAC and `acl` lives in
    // `descriptor` until it is freed below.
    let status = unsafe {
        SetSecurityInfo(
            process,
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            acl,
            std::ptr::null_mut(),
        )
    };
    // SAFETY: both were allocated above and are not used again.
    unsafe {
        CloseHandle(process);
        LocalFree(descriptor);
    }
    assert_eq!(status, 0, "the access list of {pid} was not set");
}

/// Takes the debug privilege out of this process's token, so the system's
/// access lists decide what it may open, as for the account's own daemon: an
/// administrator's SSH login holds it turned on, which opens every process.
#[cfg(windows)]
fn without_debug_privilege() {
    use windows_sys::Win32::Foundation::{CloseHandle, LUID};
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_REMOVED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let name: Vec<u16> = "SeDebugPrivilege".encode_utf16().chain([0]).collect();
    let mut luid = LUID {
        LowPart: 0,
        HighPart: 0,
    };
    // SAFETY: `name` is NUL-terminated and `luid` is writable.
    assert_ne!(
        unsafe { LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut luid) },
        0
    );
    let mut token = std::ptr::null_mut();
    // SAFETY: the current-process pseudo handle is always valid.
    assert_ne!(
        unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            )
        },
        0
    );
    let removed = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_REMOVED,
        }],
    };
    // SAFETY: the token is open for adjusting and `removed` is one entry;
    // a token without the privilege is left as it is.
    let adjusted = unsafe {
        AdjustTokenPrivileges(
            token,
            0,
            &removed,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    // SAFETY: the token was opened above and is not used again.
    unsafe { CloseHandle(token) };
    assert_ne!(adjusted, 0, "{}", std::io::Error::last_os_error());
}

/// What `a_parent_that_refuses_this_account_and_is_not_its_own_is_another_accounts`
/// checks, in a child of the test that holds no debug privilege.
#[cfg(windows)]
fn account_boundary() {
    use hide_platform::process::{same_account, started_by_other_account};
    without_debug_privilege();

    let (_readable, under_readable) = owned_tree();
    assert_eq!(
        started_by_other_account(under_readable).unwrap_err().kind(),
        ErrorKind::InvalidData
    );

    // No entry: nobody may open it, while its owner still reads its list.
    let (closed, under_closed) = owned_tree();
    set_process_access(closed.id(), "D:P");
    assert_eq!(
        same_account(closed.id()).unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        parent_of(under_closed).unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert!(
        !started_by_other_account(under_closed).unwrap(),
        "a parent this account owns is never another account's"
    );

    // Not even its owner may read it, as for SYSTEM's processes.
    let (foreign, under_foreign) = owned_tree();
    set_process_access(foreign.id(), "D:P(D;;0x1fffff;;;OW)");
    assert!(started_by_other_account(under_foreign).unwrap());
    println!("BOUNDARY CHECKED");
}

/// The SSH service's own process runs as SYSTEM and starts the account's
/// login, and Windows will not describe it to the account: the boundary a
/// root sshd is on Unix. A parent that refuses this account and whose
/// access list, the owner's own right, the account may not read either is
/// another account's; one the account owns that only refuses the query is
/// not, and a parent the account reads is read by `parent_of`.
#[cfg(windows)]
#[test]
fn a_parent_that_refuses_this_account_and_is_not_its_own_is_another_accounts() {
    let _serial = serial();
    let output = role_command("account_boundary")
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("BOUNDARY CHECKED"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Windows names no foreground for a console: the program a shell runs now,
/// its oldest child still running, stands in for it, and the shell itself
/// while it runs none.
#[cfg(windows)]
#[test]
fn a_consoles_foreground_is_the_program_its_shell_runs_or_the_shell() {
    use hide_platform::process::console_foreground;
    let _serial = serial();
    let (mut shell, program) = owned_tree();
    assert_eq!(console_foreground(shell.id()).unwrap(), program);
    assert_eq!(
        console_foreground(program).unwrap(),
        program,
        "a program that runs nothing holds its console itself"
    );
    shell.kill_tree().unwrap();
    shell.wait().unwrap();
    // As above, retain the ended process's handle while asking about it.
    assert_eq!(
        console_foreground(shell.id()).unwrap_err().kind(),
        ErrorKind::NotFound
    );
}

/// A pane's terminal, its foreground and the clock its program started on:
/// what an agent's own record of a terminal is held against
/// (`hide_host::shared_process`).
#[cfg(unix)]
#[test]
fn a_terminals_device_and_the_program_in_front_of_it_are_the_kernels_word() {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    let _serial = serial();
    let (mut master, mut slave) = (-1, -1);
    let none = std::ptr::null_mut();
    // SAFETY: both outputs are writable and the optional arguments are null.
    assert_eq!(
        unsafe { libc::openpty(&mut master, &mut slave, none, none.cast(), none.cast()) },
        0
    );
    // SAFETY: `openpty` just answered both, owned by nobody else.
    let (_master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    // SAFETY: the descriptor is an open terminal; the name is copied at once.
    let device = unsafe { std::ffi::CStr::from_ptr(libc::ttyname(slave.as_raw_fd())) }
        .to_str()
        .unwrap()
        .to_owned();
    let before = std::time::SystemTime::now();
    // A shell with job control puts what it runs in front of the terminal.
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "set -m; sleep 30"])
        .stdin(slave.try_clone().unwrap())
        .stdout(slave.try_clone().unwrap())
        .stderr(slave.try_clone().unwrap());
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut shell = command.spawn().unwrap();
    assert_eq!(
        controlling_terminal(shell.id()).unwrap(),
        PathBuf::from(&device)
    );
    let until = Instant::now() + HANG_LIMIT;
    let front = loop {
        let front = front_of(shell.id()).unwrap();
        if front != shell.id() && name_of(front).is_ok_and(|name| name == "sleep") {
            break front;
        }
        assert!(
            Instant::now() < until,
            "the shell's program never came to the front"
        );
        thread::sleep(Duration::from_millis(20)); // wait-ok: the kernel tells nobody when a program comes to the front
    };
    assert!(descends_from(front, shell.id()));
    // Linux counts a start in hundredths of a second.
    let slack = Duration::from_millis(50);
    let started = started_at(front).unwrap();
    assert!(started + slack >= before && started <= std::time::SystemTime::now() + slack);
    assert!(started_at(shell.id()).unwrap() <= started + slack);
    terminate_group(front).unwrap();
    let _ = shell.kill();
    shell.wait().unwrap();
    assert_eq!(
        controlling_terminal(shell.id()).unwrap_err().kind(),
        ErrorKind::NotFound
    );
}

/// Windows has no device to name; the program its shell runs still stands in
/// front, and its start reads on the clock.
#[cfg(windows)]
#[test]
fn a_consoles_front_program_has_a_start_on_the_clock_and_no_terminal_device() {
    let _serial = serial();
    let before = std::time::SystemTime::now();
    let (mut shell, program) = owned_tree();
    assert_eq!(front_of(shell.id()).unwrap(), program);
    let slack = Duration::from_millis(50);
    let started = started_at(program).unwrap();
    assert!(started + slack >= before && started <= std::time::SystemTime::now() + slack);
    assert_eq!(
        controlling_terminal(program).unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    shell.kill_tree().unwrap();
    shell.wait().unwrap();
}

#[test]
fn a_helper_that_left_the_group_is_still_ended_with_its_owner() {
    let _serial = serial();
    let (mut child, helper) = owned_role("tree_own_group");
    assert!(is_alive(helper));
    child.kill_tree().unwrap();
    child.wait().unwrap();
    assert!(
        gone_within(helper, Duration::from_secs(10)),
        "the helper in its own group survived"
    );
}

#[test]
fn a_tree_descends_from_its_root_and_not_the_other_way() {
    let _serial = serial();
    let (child, grandchild) = owned_tree();
    let (own, pid) = (std::process::id(), child.id());
    assert!(
        descends_from(pid, pid),
        "a process is its own ancestor here"
    );
    assert!(descends_from(pid, own));
    assert!(descends_from(grandchild, pid));
    assert!(descends_from(grandchild, own));
    assert!(!descends_from(own, pid));
    assert!(!descends_from(pid, grandchild));
    assert!(!descends_from(pid, u32::MAX));
}

#[test]
fn a_lineage_runs_from_a_process_up_to_its_ancestor_with_each_start() {
    let _serial = serial();
    let (child, grandchild) = owned_tree();
    let (own, pid) = (std::process::id(), child.id());
    let start = |pid| start_time(pid).unwrap();
    assert_eq!(
        lineage(grandchild, own),
        Some(vec![
            (grandchild, start(grandchild)),
            (pid, start(pid)),
            (own, start(own)),
        ])
    );
    assert_eq!(lineage(pid, pid), Some(vec![(pid, start(pid))]));
    assert_eq!(lineage(own, pid), None, "an ancestor is no descendant");
    assert_eq!(lineage(pid, grandchild), None);
}

// A group outlives its leader, and a pid that led one still names it, which is
// how an owner reaches what a dead supervisor left behind.
#[cfg(unix)]
#[test]
#[allow(clippy::disallowed_methods)] // a bounded poll inside the test: it sleeps between observations of a state, bounded by a deadline
fn killing_by_pid_reaches_the_group_of_a_leader_that_already_exited() {
    let _serial = serial();
    let (mut child, grandchild) = owned_tree();
    terminate(child.id()).unwrap();
    // Wait until the leader is gone, so the grandchild is the group's last
    // member and the walk from the leader's pid finds nothing.
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the leader did not end"
        );
        thread::sleep(Duration::from_millis(10));
    }
    kill_tree(child.id()).unwrap();
    assert!(
        gone_within(grandchild, Duration::from_secs(10)),
        "the orphan survived"
    );
    drop(child);
}

fn run_role(
    role: &str,
    deadline: Duration,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<hide_platform::process::Finished, RunFailure> {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "process::child_role",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROLE, role);
    run_to_end(&mut command, deadline, stop)
}

#[test]
fn a_child_run_to_its_end_answers_its_code_and_both_outputs() {
    let _serial = serial();
    let finished = run_role(
        "speak",
        Duration::from_secs(30),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(finished.code, Some(3));
    assert!(finished.stdout.contains("SPOKE out"));
    assert!(finished.stderr.contains("SPOKE err"));
}

#[test]
fn a_child_that_writes_past_the_cap_is_read_to_its_end_and_kept_to_the_cap() {
    let _serial = serial();
    let finished = run_role(
        "flood",
        Duration::from_secs(30),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(finished.code, Some(0));
    assert_eq!(finished.stdout.len(), RUN_OUTPUT_CAP);
}

#[test]
fn a_child_past_its_deadline_is_ended_with_its_tree() {
    let _serial = serial();
    let started = Instant::now();
    let failure = run_role(
        "tree",
        Duration::from_millis(500),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(matches!(failure, RunFailure::TimedOut), "{failure:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// The stop is raised once the child runs, so it ends a running child rather
/// than one still starting.
#[test]
fn a_raised_stop_ends_the_child_before_its_deadline() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let ready = folder.path().join("ready");
    let stop = std::sync::atomic::AtomicBool::new(false);
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "process::child_role",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROLE, "sleep")
        .env(READY_FILE, &ready);
    let (failure, child, raised) = thread::scope(|scope| {
        let raiser = scope.spawn(|| {
            let child = announced_pid(&ready);
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            (child, Instant::now())
        });
        let failure = run_to_end(&mut command, Duration::from_secs(60), &stop).unwrap_err();
        let (child, raised) = raiser.join().unwrap();
        (failure, child, raised)
    });
    assert!(matches!(failure, RunFailure::Stopped), "{failure:?}");
    assert!(raised.elapsed() < Duration::from_secs(10));
    assert!(!is_alive(child), "the stopped child outlived the call");
}

/// A tied run is the same run through the supervisor: the child's code and
/// both outputs come back, and a raised stop ends the child.
#[test]
fn a_tied_run_answers_its_child_s_code_and_outputs_and_ends_on_a_stop() {
    let _serial = serial();
    let finished = run_to_end_tied(
        &mut role_command("speak"),
        Duration::from_secs(30),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(finished.code, Some(3));
    assert!(finished.stdout.contains("SPOKE out"));
    assert!(finished.stderr.contains("SPOKE err"));

    let folder = tempfile::tempdir().unwrap();
    let ready = folder.path().join("ready");
    let stop = std::sync::atomic::AtomicBool::new(false);
    let mut command = role_command("sleep");
    command.env(READY_FILE, &ready);
    let (failure, child) = thread::scope(|scope| {
        let raiser = scope.spawn(|| {
            let child = announced_pid(&ready);
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            child
        });
        let failure = run_to_end_tied(&mut command, Duration::from_secs(60), &stop).unwrap_err();
        (failure, raiser.join().unwrap())
    });
    assert!(matches!(failure, RunFailure::Stopped), "{failure:?}");
    assert!(!is_alive(child), "the stopped child outlived the call");
}

/// Recovery is armed before the parent exits, so a hanging public call fails
/// within a bound and only its known helper is ended.
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn inherited_pipe_run(
    role: &str,
    deadline: Duration,
) -> (
    Result<hide_platform::process::Finished, RunFailure>,
    bool,
    Duration,
    bool,
) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("owner");
    let mut command = role_command(role);
    command.env(PIPE_OWNER, &path);
    let (answered, result) = mpsc::channel();
    let started = Instant::now();
    let runner = thread::spawn(move || {
        let answer = run_to_end(
            &mut command,
            deadline,
            &std::sync::atomic::AtomicBool::new(false),
        );
        answered.send(answer).unwrap();
    });
    let reported = loop {
        match std::fs::read_to_string(&path) {
            Ok(value) => {
                let fields: Vec<_> = value.split_whitespace().collect();
                if fields.len() == 2 {
                    break (
                        fields[0].parse::<u32>().unwrap(),
                        fields[1].parse::<u64>().unwrap(),
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => panic!("cannot read helper ownership: {error}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "helper not reported"
        );
        thread::sleep(Duration::from_millis(10));
    };
    struct Recovery(u32, u64);
    impl Drop for Recovery {
        fn drop(&mut self) {
            if start_time(self.0).is_ok_and(|birth| birth == self.1) {
                terminate(self.0).expect("end only the reported helper");
                assert!(
                    gone_within(self.0, Duration::from_secs(5)),
                    "helper recovery failed"
                );
            }
        }
    }
    let recovery = Recovery(reported.0, reported.1);
    assert_eq!(start_time(reported.0).unwrap(), reported.1);
    std::fs::write(path.with_extension("armed"), b"ready").unwrap();
    let answer = result.recv_timeout(Duration::from_secs(5));
    let within_deadline = answer.is_ok();
    let elapsed = started.elapsed();
    let absent_on_return = !is_alive(reported.0);
    drop(recovery);
    let answer = answer.unwrap_or_else(|_| {
        result
            .recv_timeout(Duration::from_secs(5))
            .expect("the recovered pipe reader must finish")
    });
    runner.join().unwrap();
    (answer, within_deadline, elapsed, absent_on_return)
}

/// An exit-0 parent must not wait for its sleeping descendant's pipes.
#[test]
fn normal_exit_ends_an_inherited_pipe_holder_before_draining() {
    let _serial = serial();
    let (answer, within_deadline, elapsed, absent_on_return) =
        inherited_pipe_run("exit_with_pipes", Duration::from_secs(5));
    assert!(
        within_deadline,
        "run_to_end hung after exit 0 while inherited pipes remained open; elapsed {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "the original deadline was exceeded"
    );
    let finished = answer.unwrap();
    assert_eq!(finished.code, Some(0));
    assert!(finished.stdout.contains("SPOKE out"));
    assert!(finished.stderr.contains("SPOKE err"));
    assert!(
        absent_on_return,
        "the inherited-pipe helper outlived the call"
    );
}

/// A stopped child has not ended: the run waits for it to its deadline, and
/// ends it there, rather than reading the stop as an exit.
#[cfg(unix)]
#[test]
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by the run
fn a_stopped_child_is_not_a_finished_one() {
    let _serial = serial();
    let folder = tempfile::tempdir().unwrap();
    let ready = folder.path().join("ready");
    let mut command = role_command("sleep");
    command.env(READY_FILE, &ready);
    let done = std::sync::atomic::AtomicBool::new(false);
    let (answer, stopped) = thread::scope(|scope| {
        let stopper = scope.spawn(|| {
            loop {
                if let Ok(pid) = std::fs::read_to_string(&ready) {
                    let pid: u32 = pid.parse().unwrap();
                    // SAFETY: `kill` takes plain integers; the pid is the
                    // child this run started, announced while it runs.
                    assert_eq!(unsafe { libc::kill(pid as libc::pid_t, libc::SIGSTOP) }, 0);
                    return Some(pid);
                }
                if done.load(std::sync::atomic::Ordering::Relaxed) {
                    return None;
                }
                thread::sleep(Duration::from_millis(10));
            }
        });
        let answer = run_to_end(
            &mut command,
            Duration::from_secs(5),
            &std::sync::atomic::AtomicBool::new(false),
        );
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        (answer, stopper.join().unwrap())
    });
    assert!(matches!(answer, Err(RunFailure::TimedOut)), "{answer:?}");
    if let Some(child) = stopped {
        assert!(!is_alive(child), "the stopped child outlived the call");
    }
}

/// What `fill_and_exit_with_escaped_pipes` writes on `stream` just before it
/// exits: numbered lines just under the 16 KiB a macOS pipe starts with, so
/// the pipe still holds more than one read takes when the exit is seen.
fn filled(stream: &str) -> String {
    (0..1500)
        .map(|line| format!("{stream} {line:05}\n"))
        .collect()
}

/// A write end held outside the run's tree never closes on the run's account:
/// a helper that left the group and was reparented before the walk (Unix), or
/// any child another thread starts while the run's pipes are being made
/// (macOS). The run answers once its leader has exited and its tree has
/// ended, with everything the leader wrote, read until the pipes are empty
/// rather than once. On Windows the job ends the helper, and the same answer
/// comes from the pipes' end.
#[test]
fn a_pipe_holder_outside_the_tree_does_not_hold_the_answer() {
    let _serial = serial();
    let (answer, answered, elapsed, _) =
        inherited_pipe_run("fill_and_exit_with_escaped_pipes", HANG_LIMIT);
    assert!(
        answered,
        "the run waited for a write end outside its tree; elapsed {elapsed:?}"
    );
    let finished = answer.unwrap();
    assert_eq!(finished.code, Some(0));
    assert!(
        finished.stdout.ends_with(&filled("out")),
        "stdout was cut: {} bytes",
        finished.stdout.len()
    );
    assert!(
        finished.stderr.ends_with(&filled("err")),
        "stderr was cut: {} bytes",
        finished.stderr.len()
    );
}

/// The seven variables of the operator's Herdr pane identity that a Hide pane must
/// never be given. Each is pinned by its own assertion below and in the login
/// child test, so one leaking name fails a test by its name.
const FOREIGN_PANE_NAMES: [&str; 7] = [
    "HERDR_ENV",
    "HERDR_PANE_ID",
    "HERDR_WORKSPACE_ID",
    "HERDR_TAB_ID",
    "HERDR_BIN_PATH",
    "HERDR_SOCKET_PATH",
    "HERDR_SESSION",
];

/// The one rule that withholds the operator's Herdr pane identity from a Hide
/// pane: the holder's pane environment and the desk process call
/// `is_foreign_pane_identity`, so the prefix and its case rule are fixed here
/// and nowhere else. The node's ssh command keeps its own case-sensitive match
/// on the same prefix, so a lowercase `herdr_*` variable still reaches ssh.
#[test]
fn the_foreign_pane_identity_is_the_herdr_prefix_whatever_the_case() {
    assert_eq!(FOREIGN_PANE_IDENTITY, "HERDR_");
    for name in FOREIGN_PANE_NAMES {
        assert!(is_foreign_pane_identity(name), "{name} is withheld");
    }
    for name in ["herdr_env", "Herdr_Session"] {
        assert!(
            is_foreign_pane_identity(name),
            "{name} is withheld whatever its case"
        );
    }
    for name in ["HIDE_PANE_ID", "HERDRX", "HERD", "PATH", "CLAUDECODE"] {
        assert!(!is_foreign_pane_identity(name), "{name} is kept");
    }
}

/// What a child that must find the account's login is started with: the
/// variables its system reads for the account, the programs and the scratch
/// folders, and none of the hook and nested-session markers the parent was
/// started with. Windows names its own set because Node and the CLI read the
/// home folder from `USERPROFILE` and fail to start without `SystemRoot`.
#[test]
fn a_login_child_gets_the_account_variables_and_nothing_else() {
    let _serial = serial();
    let mut command = role_command("login_env_parent");
    for name in FOREIGN_PANE_NAMES {
        command.env(name, "1");
    }
    command
        .env("CLAUDECODE", "1")
        .env("HIDE_PLATFORM_PROC_UNLISTED", "1");
    let output = command.output().unwrap();
    let keys: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once("ENVKEY ").map(|(_, key)| key.to_owned()))
        .collect();
    assert!(!keys.is_empty(), "the child reported no environment");

    for withheld in FOREIGN_PANE_NAMES
        .into_iter()
        .chain(["CLAUDECODE", "HIDE_PLATFORM_PROC_UNLISTED"])
    {
        assert!(
            !keys.iter().any(|key| key == withheld),
            "{withheld} leaked into the login child: {keys:?}"
        );
    }
    let expected: &[&str] = if cfg!(windows) {
        &[
            "SYSTEMROOT",
            "USERPROFILE",
            "TEMP",
            "TMP",
            "PATHEXT",
            "APPDATA",
            "LOCALAPPDATA",
            "PATH",
        ]
    } else {
        &["HOME", "PATH"]
    };
    for needed in expected {
        assert!(keys.iter().any(|key| key == needed), "{needed} {keys:?}");
    }
}

/// What `line_input` reads is the terminal a process controls: a pane's
/// shell's, in the product. Each test makes its own pseudo-terminal and a
/// session that controls it, so no test depends on the runner having one.
#[cfg(unix)]
mod line_input {
    use std::fs::File;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    use hide_platform::process::{LineInput, line_input};

    use super::*;

    /// The line discipline's own limit: `MAX_INPUT` in macOS's
    /// `<sys/syslimits.h>`, `N_TTY_BUF_SIZE` in Linux's `n_tty`.
    const LIMIT: usize = if cfg!(target_os = "macos") {
        1024
    } else {
        4096
    };

    /// The terminal side a session reads from; its master stays open with it.
    pub(super) struct Terminal {
        _master: File,
        pub(super) slave: File,
    }

    pub(super) fn terminal() -> Terminal {
        // SAFETY: plain calls on descriptors this test owns; `ptsname`'s
        // buffer is read before anything else in the process could call it.
        unsafe {
            let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(master >= 0, "{}", io_error());
            let master = File::from_raw_fd(master);
            assert_eq!(libc::grantpt(master.as_raw_fd()), 0, "{}", io_error());
            assert_eq!(libc::unlockpt(master.as_raw_fd()), 0, "{}", io_error());
            let name = libc::ptsname(master.as_raw_fd());
            assert!(!name.is_null(), "{}", io_error());
            let path = std::ffi::CStr::from_ptr(name).to_str().unwrap().to_owned();
            let slave = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NOCTTY)
                .open(path)
                .unwrap();
            Terminal {
                _master: master,
                slave,
            }
        }
    }

    fn io_error() -> std::io::Error {
        std::io::Error::last_os_error()
    }

    /// A process the test ends however it returns.
    struct Session(Child);

    impl Drop for Session {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// `sleep` as the leader of a session that controls `terminal`, the way
    /// a pane's shell controls its pane, or of one that controls none.
    fn session(terminal: Option<&File>) -> Session {
        let mut command = Command::new("sleep");
        command.arg("30");
        match terminal {
            Some(terminal) => {
                command
                    .stdin(terminal.try_clone().unwrap())
                    .stdout(terminal.try_clone().unwrap())
                    .stderr(terminal.try_clone().unwrap());
            }
            None => {
                command
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
            }
        }
        let controls = terminal.is_some();
        // SAFETY: only async-signal-safe calls between fork and exec.
        unsafe {
            command.pre_exec(move || {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if controls && libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Session(command.spawn().unwrap())
    }

    fn set_canonical(terminal: &File, canonical: bool) {
        // SAFETY: the descriptor is open and the structure valid for both calls.
        unsafe {
            let mut attributes: libc::termios = std::mem::zeroed();
            assert_eq!(libc::tcgetattr(terminal.as_raw_fd(), &mut attributes), 0);
            if canonical {
                attributes.c_lflag |= libc::ICANON;
            } else {
                attributes.c_lflag &= !libc::ICANON;
            }
            assert_eq!(
                libc::tcsetattr(terminal.as_raw_fd(), libc::TCSANOW, &attributes),
                0
            );
        }
    }

    #[test]
    fn a_terminal_holds_lines_until_its_reader_turns_canonical_mode_off() {
        let _one = serial();
        let terminal = terminal();
        let shell = session(Some(&terminal.slave));
        let pid = shell.0.id();
        assert_eq!(line_input(pid).unwrap(), LineInput::Lines { limit: LIMIT });
        // What a shell's line editor does when it starts to read.
        set_canonical(&terminal.slave, false);
        assert_eq!(line_input(pid).unwrap(), LineInput::Keys);
        // And what it does again before it runs the line.
        set_canonical(&terminal.slave, true);
        assert_eq!(line_input(pid).unwrap(), LineInput::Lines { limit: LIMIT });
    }

    /// A session that controls `terminal` and keeps it on `kept` alone, or
    /// on no descriptor, with `stdin` for its standard input.
    fn session_keeping(terminal: &File, kept: Option<i32>, stdin: Stdio) -> Session {
        let mut command = Command::new("sleep");
        command
            .arg("30")
            .stdin(stdin)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let terminal = terminal.as_raw_fd();
        // SAFETY: only async-signal-safe calls between fork and exec, on a
        // descriptor the parent keeps open until the spawn returns; the copy
        // `dup2` makes stays open past the exec, the original does not.
        unsafe {
            command.pre_exec(move || {
                if libc::setsid() < 0
                    || libc::ioctl(terminal, libc::TIOCSCTTY as _, 0) < 0
                    || kept.is_some_and(|kept| libc::dup2(terminal, kept) < 0)
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Session(command.spawn().unwrap())
    }

    /// with-hide/hide#4367: csh and tcsh close their standard streams and
    /// keep the terminal on another descriptor.
    #[test]
    fn a_terminal_a_shell_moved_off_its_standard_streams_is_read_the_same() {
        let _one = serial();
        let terminal = terminal();
        let shell = session_keeping(&terminal.slave, Some(99), Stdio::null());
        let pid = shell.0.id();
        assert_eq!(line_input(pid).unwrap(), LineInput::Lines { limit: LIMIT });
        set_canonical(&terminal.slave, false);
        assert_eq!(line_input(pid).unwrap(), LineInput::Keys);
    }

    /// Another terminal the process holds is not the one it controls: how
    /// that one takes keys never answers for a terminal that cannot be read.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_terminal_that_is_not_the_controlling_one_is_never_read_for_it() {
        let _one = serial();
        let (controlled, other) = (terminal(), terminal());
        set_canonical(&other.slave, false);
        let shell = session_keeping(
            &controlled.slave,
            None,
            other.slave.try_clone().unwrap().into(),
        );
        let error = line_input(shell.0.id()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound, "{error}");
    }

    #[test]
    fn a_process_that_controls_no_terminal_or_is_gone_has_no_line_input() {
        let _one = serial();
        let detached = session(None);
        let error = line_input(detached.0.id()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound, "{error}");
        let mut ended = Command::new("true").spawn().unwrap();
        let pid = ended.id();
        ended.wait().unwrap();
        let error = line_input(pid).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound, "{error}");
    }
}

#[cfg(windows)]
#[test]
fn a_windows_console_enforces_no_line_length() {
    use hide_platform::process::{LineInput, line_input};
    assert_eq!(line_input(std::process::id()).unwrap(), LineInput::Console);
}

/// A process whose output the system appends to a file sets that file aside
/// once it has passed the limit and writes on, both streams, into a new
/// private file at the same name; a second ask finds the new file under the
/// limit. The process itself does it, so the file it writes now is capped,
/// not only the one the next start would open.
#[cfg(unix)]
#[test]
fn output_appended_to_a_file_is_set_aside_past_its_limit_and_goes_on_in_a_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("core.log");
    let aside = dir.path().join("core.log.1");
    std::fs::write(&aside, "the one before").unwrap();
    std::fs::write(&log, vec![b'~'; OUTPUT_LIMIT as usize + 1]).unwrap();
    let appended = || std::fs::OpenOptions::new().append(true).open(&log).unwrap();
    let status = role_command("output_aside")
        .env(OUTPUT_LOG, &log)
        .stdout(appended())
        .stderr(appended())
        .status()
        .unwrap();
    assert!(status.success());

    let before = std::fs::read_to_string(&aside).unwrap();
    assert!(
        before.starts_with(&"~".repeat(OUTPUT_LIMIT as usize + 1)),
        "{before}"
    );
    assert!(!before.contains("AFTER"), "{before}");
    let now = std::fs::read_to_string(&log).unwrap();
    for line in ["SET true", "AFTER-ERROR", "AFTER-OUTPUT", "AGAIN false"] {
        assert!(now.contains(line), "{line} in {now}");
    }
    assert!(!now.contains('~'), "{now}");
    assert!(hide_platform::fs::private::is_private(&log).unwrap());
}

/// A set-aside that fails leaves the output at the file it was, so the next
/// ask finds it there and sets it aside then.
#[cfg(unix)]
#[test]
fn output_whose_set_aside_failed_is_set_aside_by_the_next_ask() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("core.log");
    let aside = dir.path().join("core.log.1");
    std::fs::create_dir_all(aside.join("taken")).unwrap();
    std::fs::write(&log, vec![b'~'; OUTPUT_LIMIT as usize + 1]).unwrap();
    let appended = || std::fs::OpenOptions::new().append(true).open(&log).unwrap();
    let status = role_command("output_aside_blocked")
        .env(OUTPUT_LOG, &log)
        .stdout(appended())
        .stderr(appended())
        .status()
        .unwrap();
    assert!(status.success());

    let before = std::fs::read_to_string(&aside).unwrap();
    assert!(before.contains("STILL-HERE"), "{before}");
    assert!(!before.contains("AFTER"), "{before}");
    let now = std::fs::read_to_string(&log).unwrap();
    assert!(now.contains("FIRST true SECOND true"), "{now}");
    assert!(now.contains("AFTER-ERROR"), "{now}");
}

/// Output left under the name it was set aside under, with nothing at the
/// log's own name (a set-aside whose file could not be named back), goes on
/// in a new file at that name from the next ask, so it is not written on
/// uncapped under a name no ask looks at.
#[cfg(unix)]
#[test]
fn output_left_under_the_aside_name_goes_on_in_a_new_file_from_the_next_ask() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("core.log");
    let aside = dir.path().join("core.log.1");
    std::fs::write(&aside, vec![b'~'; OUTPUT_LIMIT as usize + 1]).unwrap();
    let appended = || {
        std::fs::OpenOptions::new()
            .append(true)
            .open(&aside)
            .unwrap()
    };
    let status = role_command("output_aside")
        .env(OUTPUT_LOG, &log)
        .stdout(appended())
        .stderr(appended())
        .status()
        .unwrap();
    assert!(status.success());

    let before = std::fs::read_to_string(&aside).unwrap();
    assert!(!before.contains("AFTER"), "{before}");
    let now = std::fs::read_to_string(&log).unwrap();
    for line in ["SET true", "AFTER-ERROR", "AFTER-OUTPUT", "AGAIN false"] {
        assert!(now.contains(line), "{line} in {now}");
    }
    assert!(hide_platform::fs::private::is_private(&log).unwrap());
}

/// Output that is not appended to that file, such as a pipe, is left where
/// it goes, and so is the file, whatever its size.
#[cfg(unix)]
#[test]
fn output_that_is_not_the_file_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("core.log");
    let grown = vec![b'~'; OUTPUT_LIMIT as usize + 1];
    std::fs::write(&log, &grown).unwrap();
    let finished = role_command("output_aside")
        .env(OUTPUT_LOG, &log)
        .output()
        .unwrap();
    assert!(finished.status.success());
    let said = String::from_utf8_lossy(&finished.stdout);
    assert!(said.contains("SET false"), "{said}");
    assert_eq!(std::fs::read(&log).unwrap(), grown);
    assert!(!dir.path().join("core.log.1").exists());
}

/// Windows starts no login agent with its output appended to a file, and
/// answers why.
#[cfg(windows)]
#[test]
fn windows_sets_no_output_aside() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("core.log");
    let error = set_output_aside(&log, &log.with_extension("log.1"), OUTPUT_LIMIT).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Unsupported, "{error}");
}

/// A runtime's script names the npm package it belongs to on every system,
/// in either separator, so a generic `cli.js` still says which program runs:
/// the nearest `node_modules` owns it, a scoped name keeps its scope, and a
/// path that is ambiguous or has no file under its package names none.
#[test]
fn a_script_names_the_npm_package_it_belongs_to_on_every_system() {
    use hide_platform::process::package_of_script;
    for (script, package) in [
        (
            "/usr/lib/node_modules/@earendil-works/pi-coding-agent/dist/cli.js",
            Some("@earendil-works/pi-coding-agent"),
        ),
        (
            "/opt/homebrew/lib/node_modules/agent-cli/bin/agent",
            Some("agent-cli"),
        ),
        (
            r"C:\npm\node_modules\@oh-my-pi\pi-coding-agent\dist\cli.js",
            Some("@oh-my-pi/pi-coding-agent"),
        ),
        (
            "/n/node_modules/@oh-my-pi/pi-coding-agent/node_modules/helper/cli.js",
            Some("helper"),
        ),
        ("/work/cli.js", None),
        (
            "/n/node_modules/@oh-my-pi/pi-coding-agent/../other/cli.js",
            None,
        ),
        ("/n/node_modules/@oh-my-pi/pi-coding-agent", None),
    ] {
        assert_eq!(package_of_script(script).as_deref(), package, "{script}");
    }
}
