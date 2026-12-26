//! Every case runs real processes: a shared process with a caller under it,
//! and panes whose shells run a client in front of a terminal of their own.
//! The test binary plays both programs under the agent's own name, by which
//! Hide knows them.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use serde_json::json;

use super::*;

const ROLE: &str = "HIDE_SHARED_PROCESS_ROLE";
/// Ends a role nobody ended, so a failed test leaves nothing running.
const ROLE_LIFE: Duration = Duration::from_secs(120);
const HANG_LIMIT: Duration = Duration::from_secs(60);

/// Not a test of its own: the client in front of a pane, or the shared
/// process, which starts one caller and names it.
#[test]
fn plays_a_role() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    if role == "server" {
        let mut caller = player("client").stdout(Stdio::null()).spawn().unwrap();
        println!("caller {}", caller.id());
        std::thread::sleep(ROLE_LIFE); // wait-ok: played until the test ends it
        let _ = caller.kill();
        let _ = caller.wait();
    } else {
        std::thread::sleep(ROLE_LIFE); // wait-ok: played until the test ends it
    }
}

fn player(role: &str) -> Command {
    playing(&std::env::current_exe().unwrap(), role)
}

fn playing(program: &Path, role: &str) -> Command {
    let mut command = Command::new(program);
    command
        .args(ROLE_ARGUMENTS)
        .env(ROLE, role)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    command
}

const ROLE_ARGUMENTS: [&str; 3] = [
    "shared_process::tests::plays_a_role",
    "--exact",
    "--nocapture",
];

/// A process tree a test started, ended with the test.
struct Tree {
    root: Child,
    #[cfg(unix)]
    terminal: Option<std::os::fd::OwnedFd>,
}

impl Tree {
    fn end(&mut self) {
        let _ = process::kill_tree(self.root.id());
        // A program cannot end while its terminal holds output nobody reads.
        #[cfg(unix)]
        drop(self.terminal.take());
        let _ = self.root.kill();
        let _ = self.root.wait();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.end();
    }
}

fn wait_for<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + HANG_LIMIT;
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(Instant::now() < until, "{what} never came");
        std::thread::sleep(Duration::from_millis(20)); // wait-ok: the kernel tells nobody when a program comes to the front
    }
}

/// An account of the one agent that declares a shared process, and its files.
struct Account {
    home: tempfile::TempDir,
    accounts: hide_session::Accounts,
    folder: PathBuf,
    shared: &'static Shared,
    held: std::cell::RefCell<Vec<std::fs::File>>,
    /// The test binary under the names of agents' programs, beside itself,
    /// where Windows can give a file another name.
    programs: tempfile::TempDir,
}

/// The one agent that declares a shared process.
fn the_agent(definition: &Definition) -> bool {
    definition.shared.is_some()
}

fn another_agent(definition: &Definition) -> bool {
    !the_agent(definition)
}

impl Account {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let accounts = hide_session::Accounts::new(home.path());
        let (folder, shared) = accounts
            .resolved()
            .find_map(|(agent, account)| {
                let shared = builtin(agent.adapter().id)?.shared.as_ref()?;
                Some((account.path(AccountPath::State)?.to_path_buf(), shared))
            })
            .expect("an agent declares a shared process");
        std::fs::create_dir_all(&folder).unwrap();
        Self {
            home,
            accounts,
            folder,
            shared,
            held: std::cell::RefCell::default(),
            programs: tempfile::tempdir_in(std::env::current_exe().unwrap().parent().unwrap())
                .unwrap(),
        }
    }

    fn write(&self, name: &str, value: &serde_json::Value) {
        let file = self.folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, value.to_string()).unwrap();
    }

    /// The process `pid` takes the file an earlier one left, and keeps it
    /// open for as long as it runs, as it does for its lock.
    fn served_by(&self, pid: u32) {
        let path = self.folder.join(&self.shared.process);
        if !path.exists() {
            self.write(
                &self.shared.process,
                &json!({ "pid": 0, "kind": "an earlier one" }),
            );
            self.written(SystemTime::now() - Duration::from_secs(3600));
        }
        let mut file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_len(0).unwrap();
        file.write_all(json!({ "pid": pid, "kind": "any" }).to_string().as_bytes())
            .unwrap();
        self.held.borrow_mut().push(file);
    }

    /// The shared process's file was last written at `at`.
    fn written(&self, at: SystemTime) {
        let path = self.folder.join(&self.shared.process);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(at).unwrap();
    }

    /// The client in `pane` opened `conversation` at `at`.
    fn opened(&self, pane: &RunningPane, conversation: &str, at: SystemTime) {
        let ts = at.duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
        self.write(
            &record_name(self.shared, pane).unwrap(),
            &json!({ "session_id": conversation, "cwd": "/", "ts": ts }),
        );
    }

    /// The test binary under the name of a program of the first agent `is`
    /// takes.
    fn program(&self, is: fn(&Definition) -> bool) -> PathBuf {
        let agent = builtins().iter().find(|definition| is(definition)).unwrap();
        let suffix = std::env::consts::EXE_SUFFIX;
        let name = format!("{}{suffix}", agent.executables[0]);
        let program = self.programs.path().join(name);
        if !program.exists() {
            let test = std::env::current_exe().unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(test, &program).unwrap();
            #[cfg(windows)]
            std::fs::hard_link(test, &program).unwrap();
        }
        program
    }

    /// The agent's shared process, and the caller it started.
    fn server(&self) -> (Tree, u32) {
        server_of(&self.program(the_agent))
    }

    /// A pane with the agent's client in front.
    fn client(&self, id: &str) -> Pane {
        Pane::client_of(id, &self.program(the_agent))
    }

    fn judge(&self, peer: u32, conversation: &str, panes: &[&Pane]) -> Caller {
        judge(&self.accounts, peer as i32, None, conversation, || {
            panes.iter().map(|pane| pane.running.clone()).collect()
        })
    }
}

/// A shared process of `program` and the caller it started.
fn server_of(program: &Path) -> (Tree, u32) {
    let mut root = playing(program, "server")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(root.stdout.take().unwrap()).lines();
    let caller = said
        .by_ref()
        .map_while(Result::ok)
        .find_map(|line| line.split_once("caller ")?.1.trim().parse().ok())
        .expect("the shared process names its caller");
    // What the harness prints later has nowhere to go and is not read.
    std::thread::spawn(move || said.count());
    let tree = Tree {
        root,
        #[cfg(unix)]
        terminal: None,
    };
    (tree, caller)
}

struct Pane {
    tree: Tree,
    running: RunningPane,
}

impl Pane {
    /// A pane whose shell runs `program` in front of its terminal.
    fn running(id: &str, program: &[&str]) -> Self {
        let tree = shell(program);
        let shell = tree.root.id();
        let pane = Self {
            tree,
            running: RunningPane {
                pane: id.to_owned(),
                shell,
            },
        };
        wait_for("the pane's program", || {
            let front = process::front_of(shell).ok()?;
            // A shell forks before it runs the program it was given.
            (front != shell
                && process::image_path(front).ok()? != process::image_path(shell).ok()?)
            .then_some(())
        });
        pane
    }

    fn client_of(id: &str, exe: &Path) -> Self {
        let program: Vec<&str> = std::iter::once(exe.to_str().unwrap())
            .chain(ROLE_ARGUMENTS)
            .collect();
        Self::running(id, &program)
    }

    /// A moment after the pane's program started, as a client's record is.
    fn after_start(&self) -> SystemTime {
        self.started() + Duration::from_millis(200)
    }

    fn started(&self) -> SystemTime {
        process::started_at(process::front_of(self.running.shell).unwrap()).unwrap()
    }
}

/// A shell on a terminal of its own that puts `program` in front of it.
#[cfg(unix)]
fn shell(program: &[&str]) -> Tree {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    let (mut master, mut slave) = (-1, -1);
    let none = std::ptr::null_mut();
    // SAFETY: both outputs are writable and the optional arguments are null.
    let opened = unsafe { libc::openpty(&mut master, &mut slave, none, none.cast(), none.cast()) };
    assert_eq!(opened, 0);
    // SAFETY: `openpty` just answered both, owned by nobody else.
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    // The shell hands the terminal over through its own standard error; the
    // program's output goes nowhere, or it could not end while the terminal
    // held some.
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "set -m; \"$0\" \"$@\" >/dev/null 2>&1; :"])
        .args(program)
        .env(ROLE, "client")
        .stdin(slave.try_clone().unwrap())
        .stdout(Stdio::null())
        .stderr(slave);
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Tree {
        root: command.spawn().unwrap(),
        terminal: Some(master),
    }
}

/// Windows names a pane's program from its shell down, terminal or not.
#[cfg(windows)]
fn shell(program: &[&str]) -> Tree {
    let mut command = Command::new("cmd.exe");
    command
        .arg("/d")
        .arg("/c")
        .args(program)
        .env(ROLE, "client")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Tree {
        root: command.spawn().unwrap(),
    }
}

/// A program that is not the agent's, in front of a pane.
fn another_program() -> &'static [&'static str] {
    if cfg!(windows) {
        &["ping.exe", "-n", "120", "127.0.0.1"]
    } else {
        &["sleep", "120"]
    }
}

fn speaks_for(pane: &str) -> Caller {
    Caller::Pane(pane.to_owned())
}

#[test]
fn a_caller_speaks_for_the_pane_that_shows_its_conversation() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let (a, b) = (account.client("w1:p1"), account.client("w1:p2"));
    account.opened(&a.running, "one", a.after_start());
    account.opened(&b.running, "two", b.after_start());

    assert_eq!(account.judge(caller, "one", &[&a, &b]), speaks_for("w1:p1"));
    assert_eq!(account.judge(caller, "two", &[&a, &b]), speaks_for("w1:p2"));
    // The pane goes on to another conversation, and the other opens its first.
    account.opened(&b.running, "three", SystemTime::now());
    account.opened(&a.running, "two", SystemTime::now());
    assert_eq!(account.judge(caller, "two", &[&a, &b]), speaks_for("w1:p1"));
    assert_eq!(
        account.judge(caller, "three", &[&a, &b]),
        speaks_for("w1:p2")
    );
    // A conversation no pane shows any more.
    assert_eq!(account.judge(caller, "one", &[&a, &b]), Caller::Nowhere);
}

#[test]
fn a_caller_that_is_not_under_the_accounts_own_process_is_nobody() {
    let account = Account::new();
    let (mut owner, caller) = account.server();
    let (other, elsewhere) = account.server();
    let pane = account.client("w1:p1");
    account.opened(&pane.running, "one", pane.after_start());

    // No process is named yet, as in an account the agent never ran in.
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Outside);
    account.served_by(owner.root.id());
    assert_eq!(account.judge(caller, "one", &[&pane]), speaks_for("w1:p1"));
    // The same program under another account's process, and a program that
    // only knows the conversation's name.
    for stranger in [elsewhere, other.root.id(), std::process::id()] {
        assert_eq!(account.judge(stranger, "one", &[&pane]), Caller::Outside);
    }
    owner.end();
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Outside);
}

#[test]
fn a_record_an_earlier_program_left_says_nothing() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let mut client = account.client("w1:p1");
    // Written before the client in front started: by the pane's last client,
    // or by one in another pane that had this terminal's name.
    account.opened(
        &client.running,
        "one",
        client.started() - Duration::from_secs(2),
    );
    assert_eq!(account.judge(caller, "one", &[&client]), Caller::Nowhere);
    account.opened(&client.running, "one", client.after_start());
    assert_eq!(
        account.judge(caller, "one", &[&client]),
        speaks_for("w1:p1")
    );

    // Another program in front, started before the record was written.
    let other = Pane::running("w1:p2", another_program());
    account.opened(&other.running, "two", other.after_start());
    assert_eq!(account.judge(caller, "two", &[&other]), Caller::Nowhere);

    // The pane closed, whether or not its record still lists it.
    client.tree.end();
    assert_eq!(account.judge(caller, "one", &[&client]), Caller::Nowhere);
    assert_eq!(account.judge(caller, "one", &[]), Caller::Nowhere);
}

/// Two accounts, each with a process and records of its own: a caller is
/// judged by the records of the account whose process it runs under alone.
#[test]
fn a_record_of_another_account_says_nothing() {
    let (home, other) = (Account::new(), Account::new());
    let ((server, caller), (server_of_other, caller_of_other)) = (home.server(), other.server());
    home.served_by(server.root.id());
    other.served_by(server_of_other.root.id());
    let pane = home.client("w1:p1");
    home.opened(&pane.running, "one", pane.after_start());

    assert_eq!(home.judge(caller, "one", &[&pane]), speaks_for("w1:p1"));
    assert_eq!(
        other.judge(caller_of_other, "one", &[&pane]),
        Caller::Nowhere
    );
    assert_eq!(
        home.judge(caller_of_other, "one", &[&pane]),
        Caller::Outside
    );
}

/// Two panes on one conversation: the one it was opened in last speaks, and
/// the other once that one closed.
#[test]
fn the_pane_a_conversation_was_opened_in_last_wins() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let (a, mut b) = (account.client("w1:p1"), account.client("w1:p2"));
    let now = SystemTime::now() + Duration::from_secs(1);
    account.opened(&a.running, "one", now);
    account.opened(&b.running, "one", now + Duration::from_secs(1));
    assert_eq!(account.judge(caller, "one", &[&a, &b]), speaks_for("w1:p2"));
    account.opened(&a.running, "one", now + Duration::from_secs(2));
    assert_eq!(account.judge(caller, "one", &[&a, &b]), speaks_for("w1:p1"));
    account.opened(&b.running, "one", now + Duration::from_secs(3));
    b.tree.end();
    assert_eq!(account.judge(caller, "one", &[&a, &b]), speaks_for("w1:p1"));
}

/// A caller that names no conversation is judged as every other agent's, by
/// the pane it runs in, and none of the node's panes is read for it; an
/// agent's program it is all the same.
#[test]
fn a_caller_that_names_no_conversation_is_judged_as_every_other() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let home = account.home.path();
    for named in [Ok("w1:p1"), Err("pane_not_connected")] {
        for unnamed in [None, Some("")] {
            let node = Node {
                home,
                state: None,
                panes: || unreachable!("no pane is looked for"),
            };
            let placed = place(
                node,
                caller as i32,
                unnamed,
                named,
                |_| None,
                |_| Ok("other"),
            );
            assert_eq!(placed, named);
        }
    }
    assert!(serves(None, home, caller as i32));
    assert!(!serves(None, home, std::process::id() as i32));
}

/// The one decision the daemon and a node make: the pane that shows the
/// conversation and not the one the caller names, a refusal where none does,
/// and what the caller names for a caller under no shared process.
#[test]
fn a_caller_is_answered_for_the_pane_found_and_never_for_the_one_it_names() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let pane = account.client("w1:p1");
    account.opened(&pane.running, "one", pane.after_start());
    let place = |peer: u32, conversation| {
        let node = Node {
            home: account.home.path(),
            state: None,
            panes: || vec![pane.running.clone()],
        };
        let named = Ok("the pane it names".to_owned());
        place(node, peer as i32, Some(conversation), named, |_| None, Ok)
    };
    assert_eq!(place(caller, "one"), Ok("w1:p1".to_owned()));
    assert_eq!(place(caller, "two"), Err("caller_not_in_pane"));
    let outside = std::process::id();
    assert_eq!(place(outside, "one"), Ok("the pane it names".to_owned()));
}

/// Whatever the files of an account say, a program that is not the agent's
/// is neither its shared process nor in front of a pane it is asked for: one
/// that writes both files reaches no other agent's pane.
#[test]
fn a_program_that_is_not_the_agents_counts_on_neither_side() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let pane = Pane::client_of("w1:p1", &account.program(another_agent));
    account.opened(&pane.running, "one", pane.after_start());
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Nowhere);

    let (server, caller) = server_of(&account.program(another_agent));
    let own = account.client("w1:p2");
    account.opened(&own.running, "one", own.after_start());
    account.served_by(server.root.id());
    assert_eq!(account.judge(caller, "one", &[&own]), Caller::Outside);
}

/// The file outlives its process, and the system gives the pid to another
/// program, which had not started when the file was written.
#[test]
fn a_pid_the_file_named_before_its_process_started_is_no_shared_process() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let pane = account.client("w1:p1");
    account.opened(&pane.running, "one", pane.after_start());
    assert_eq!(account.judge(caller, "one", &[&pane]), speaks_for("w1:p1"));
    account.written(process::started_at(server.root.id()).unwrap() - Duration::from_secs(5));
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Outside);
    assert!(!serves(None, account.home.path(), caller as i32));
}

/// Every process of a Unix system descends from the first, which is not this
/// user's.
#[cfg(unix)]
#[test]
fn another_users_process_is_no_shared_process() {
    let account = Account::new();
    account.served_by(1);
    let here = std::process::id();
    assert_eq!(account.judge(here, "one", &[]), Caller::Outside);
}

/// A caller known to run in a pane is that pane's, even when the pane itself
/// was started from under a shared process; not when the shared process is
/// the one that runs in the pane.
#[test]
fn a_caller_in_a_pane_is_that_panes_unless_the_shared_process_runs_there() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let within = |shell: u32| {
        judge(
            &account.accounts,
            caller as i32,
            Some(shell as i32),
            "one",
            Vec::new,
        )
    };
    assert_eq!(within(caller), Caller::Outside);
    assert_eq!(within(std::process::id()), Caller::Nowhere);
}

/// A record that is no such file, or says less or more than one, is no word.
#[test]
fn an_unreadable_record_places_nobody() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let pane = account.client("w1:p1");
    let name = record_name(account.shared, &pane.running).unwrap();
    let file = account.folder.join(&name);
    std::fs::create_dir_all(&file).unwrap();
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Nowhere);
    std::fs::remove_dir(&file).unwrap();
    for said in [
        json!({ "session_id": "one" }),
        json!({ "session_id": "one", "ts": -1.0 }),
        json!({ "session_id": "one", "ts": 1e300 }),
        json!({ "session_id": 1, "ts": 1.0 }),
        json!([]),
    ] {
        account.write(&name, &said);
        assert_eq!(
            account.judge(caller, "one", &[&pane]),
            Caller::Nowhere,
            "{said}"
        );
    }
}

/// Asked by `real.py` for a real agent in front of a real terminal.
#[test]
#[ignore = "a real agent on this machine"]
fn real_agent() {
    let of = |name: &str| std::env::var(name).unwrap();
    let shell: u32 = of("REAL_SHELL").parse().unwrap();
    let accounts = hide_session::Accounts::new(std::path::Path::new(&of("REAL_HOME")));
    let pane = RunningPane {
        pane: of("REAL_PANE"),
        shell,
    };
    let front = process::front_of(shell).unwrap();
    println!(
        "front {front} of {shell}: {:?} {:?}",
        process::name_of(front),
        process::argv_of(front).map(|argv| program::name(&process::name_of(front).unwrap(), &argv))
    );
    let peer: i32 = of("REAL_PEER").parse().unwrap();
    let answer = judge(&accounts, peer, None, &of("REAL_CONVERSATION"), || {
        vec![pane.clone()]
    });
    println!("the rule answers {answer:?}");
    assert_eq!(answer, speaks_for(&of("REAL_PANE")));
    assert_eq!(
        judge(&accounts, peer, None, "another", || vec![pane.clone()]),
        Caller::Nowhere
    );
}
