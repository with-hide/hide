//! Every case runs real processes: a shared process with a caller under it,
//! and panes whose shells run a client in front of a terminal of their own,
//! with a program under the client that says what the pane shows. The test
//! binary plays them all under the agent's own name, by which Hide knows
//! them.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use hide_agent_adapter::definition::builtins;
use serde_json::json;

use super::*;

const ROLE: &str = "HIDE_SHARED_PROCESS_ROLE";
/// Ends a role nobody ended, so a failed test leaves nothing running.
const ROLE_LIFE: Duration = Duration::from_secs(120);
const HANG_LIMIT: Duration = Duration::from_secs(60);

/// Not a test of its own: a client in front of a pane or the shared process,
/// each of which starts one program under it and names it.
#[test]
#[allow(clippy::disallowed_methods)] // a process the test kills later: it sleeps to stay alive
fn plays_a_role() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    if role == "leaf" {
        std::thread::sleep(ROLE_LIFE); // wait-ok: played until the test ends it
        return;
    }
    // By the name this program goes by, which Linux's own word for the running
    // file does not keep.
    let program = PathBuf::from(std::env::args_os().next().unwrap());
    let mut under = playing(&program, "leaf")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    println!("caller {}", under.id());
    std::thread::sleep(ROLE_LIFE); // wait-ok: played until the test ends it
    let _ = under.kill();
    let _ = under.wait();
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

#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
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
    process: PathBuf,
    shared: &'static Shared,
    held: std::cell::RefCell<Vec<std::fs::File>>,
    /// The test binary under the names of agents' programs, beside itself,
    /// where Windows can give a file another name.
    programs: tempfile::TempDir,
}

/// The one agent that declares a shared process.
fn the_agent(definition: &Definition) -> bool {
    hide_agent_adapter::ADAPTERS
        .iter()
        .any(|row| row.id == definition.id && row.definition.shared.is_some())
}

fn another_agent(definition: &Definition) -> bool {
    !the_agent(definition)
}

impl Account {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let accounts = hide_session::Accounts::new(home.path());
        let (process, shared) = accounts
            .resolved()
            .find_map(|(agent, account)| {
                let shared = agent.adapter().definition.shared.as_ref()?;
                Some((account.path(AccountPath::Process)?.to_path_buf(), shared))
            })
            .expect("an agent declares a shared process");
        std::fs::create_dir_all(process.parent().unwrap()).unwrap();
        Self {
            home,
            accounts,
            process,
            shared,
            held: std::cell::RefCell::default(),
            programs: tempfile::tempdir_in(std::env::current_exe().unwrap().parent().unwrap())
                .unwrap(),
        }
    }

    /// The process `pid` takes the file an earlier one left, and keeps it
    /// open for as long as it runs, as it does for its lock.
    fn served_by(&self, pid: u32) {
        let path = &self.process;
        if !path.exists() {
            let earlier = json!({ "pid": 0, "kind": "an earlier one" });
            std::fs::write(path, earlier.to_string()).unwrap();
            self.written(SystemTime::now() - Duration::from_secs(3600));
        }
        let mut file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_len(0).unwrap();
        file.write_all(json!({ "pid": pid, "kind": "any" }).to_string().as_bytes())
            .unwrap();
        self.held.borrow_mut().push(file);
    }

    /// The shared process's file was last written at `at`.
    fn written(&self, at: SystemTime) {
        let file = std::fs::File::options()
            .write(true)
            .open(&self.process)
            .unwrap();
        file.set_modified(at).unwrap();
    }

    /// The test binary under the name of a program of the first agent `is`
    /// takes.
    fn program(&self, is: fn(&Definition) -> bool) -> PathBuf {
        let agent = builtins().iter().find(|definition| is(definition)).unwrap();
        self.program_named(&agent.executables[0])
    }

    /// The test binary under `name`.
    fn program_named(&self, name: &str) -> PathBuf {
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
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
        self.judge_among(builtins(), peer, conversation, panes)
    }

    /// The same on a machine that knows `agents`.
    fn judge_among(
        &self,
        agents: &[Definition],
        peer: u32,
        conversation: &str,
        panes: &[&Pane],
    ) -> Caller {
        judge(
            &self.accounts,
            agents,
            peer as i32,
            None,
            conversation,
            || panes.iter().map(|pane| pane.running()).collect(),
        )
    }
}

/// A shared process of `program` and the caller it started.
fn server_of(program: &Path) -> (Tree, u32) {
    let mut root = playing(program, "shared")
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
    id: String,
    shell: u32,
    /// The program in front, and one under it.
    front: u32,
    under: u32,
    shown: std::cell::RefCell<Option<Shown>>,
}

impl Pane {
    /// A pane whose shell runs `client` in front of its terminal.
    fn client_of(id: &str, client: &Path) -> Self {
        let program: Vec<&str> = std::iter::once(client.to_str().unwrap())
            .chain(ROLE_ARGUMENTS)
            .collect();
        let tree = shell(&program);
        let shell = tree.root.id();
        let (front, under) = wait_for("the pane's program", || {
            let front = process::front_of(shell).ok()?;
            // A shell forks before it runs the program it was given.
            (front != shell).then_some(())?;
            let name = process::name_of(front).ok()?;
            let under = process::descendants(front).ok()?.into_iter().find(|pid| {
                *pid != front && process::name_of(*pid).is_ok_and(|under| under == name)
            })?;
            Some((front, under))
        });
        Self {
            tree,
            id: id.to_owned(),
            shell,
            front,
            under,
            shown: std::cell::RefCell::default(),
        }
    }

    fn running(&self) -> RunningPane {
        RunningPane {
            pane: self.id.clone(),
            shell: self.shell,
            shown: self.shown.borrow().clone(),
        }
    }

    /// `peer` says that the pane, which it is known to run in, shows
    /// `conversation`.
    fn told_by(&self, peer: u32, conversation: &str) {
        self.told_among(builtins(), peer, conversation);
    }

    /// The same on a machine that knows `agents`.
    fn told_among(&self, agents: &[Definition], peer: u32, conversation: &str) {
        let shown = said_to_show(agents, peer as i32, self.shell as i32, conversation);
        if let Some(shown) = shown {
            *self.shown.borrow_mut() = Some(shown);
        }
    }

    /// The client's own program says it, at `at`.
    fn shows(&self, conversation: &str, at: u64) {
        *self.shown.borrow_mut() = None;
        self.told_by(self.under, conversation);
        self.shown.borrow_mut().as_mut().unwrap().at_unix_ms = at;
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

fn speaks_for(pane: &str) -> Caller {
    Caller::Pane(pane.to_owned())
}

#[test]
fn a_caller_speaks_for_the_pane_that_shows_its_conversation() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let (a, b) = (account.client("w1:p1"), account.client("w1:p2"));
    let judge = |conversation| account.judge(caller, conversation, &[&a, &b]);
    // Both just opened, and either may come to say it.
    assert_eq!(judge("one"), Caller::Opening);
    a.shows("two", 1);
    assert_eq!(judge("one"), Caller::Opening);
    a.shows("one", 1);
    b.shows("two", 1);
    assert_eq!(judge("one"), speaks_for("w1:p1"));
    assert_eq!(judge("two"), speaks_for("w1:p2"));
    // The panes swap: each goes to the conversation the other shows.
    b.shows("one", 2);
    a.shows("two", 3);
    assert_eq!(judge("one"), speaks_for("w1:p2"));
    assert_eq!(judge("two"), speaks_for("w1:p1"));
    // One goes on, and no pane shows what it left.
    b.shows("three", 4);
    assert_eq!(judge("three"), speaks_for("w1:p2"));
    assert_eq!(judge("one"), Caller::Nowhere);
}

/// A copy of such an agent (`based_on`) runs a program of its own name in an
/// account of its own, and its shared process and its panes are told as the
/// copied agent's are.
#[test]
fn a_copys_own_process_speaks_for_the_panes_of_the_copy() {
    let mut account = Account::new();
    let folder = hide_kit::layout::agent_definitions(account.home.path());
    std::fs::create_dir_all(&folder).unwrap();
    let base = builtins().iter().find(|agent| the_agent(agent)).unwrap();
    std::fs::write(
        folder.join("copied.toml"),
        format!(
            "schema = 1\nid = \"copied\"\nname = \"Copied\"\nbased_on = \"{}\"\n\
             executables = [\"copied-agent\"]\nhome = \"~/.copied\"\n",
            base.id
        ),
    )
    .unwrap();
    let (accounts, agents) = crate::profiles::machine(None, account.home.path());
    account.accounts = accounts.as_ref().clone();
    account.process = account
        .accounts
        .resolved()
        .filter_map(|(_, account)| account.path(AccountPath::Process))
        .find(|path| path.components().any(|part| part.as_os_str() == ".copied"))
        .expect("the copy keeps an account of its own")
        .to_path_buf();
    std::fs::create_dir_all(account.process.parent().unwrap()).unwrap();
    let program = account.program_named("copied-agent");
    let (server, caller) = server_of(&program);
    account.served_by(server.root.id());
    let pane = Pane::client_of("w1:p1", &program);
    pane.told_among(&agents, pane.under, "one");
    assert_eq!(
        account.judge_among(&agents, caller, "one", &[&pane]),
        speaks_for("w1:p1")
    );
    // Its program is nobody's on a machine that knows no such copy.
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Outside);
}

#[test]
fn a_caller_that_is_not_under_the_accounts_own_process_is_nobody() {
    let account = Account::new();
    let (mut owner, caller) = account.server();
    let (other, elsewhere) = account.server();
    let pane = account.client("w1:p1");
    pane.shows("one", 1);
    let judge = |peer| account.judge(peer, "one", &[&pane]);

    // No process is named yet, as in an account the agent never ran in.
    assert_eq!(judge(caller), Caller::Outside);
    account.served_by(owner.root.id());
    assert_eq!(judge(caller), speaks_for("w1:p1"));
    // The agent's program that serves no account, and a program that only
    // knows the conversation's name.
    for stranger in [elsewhere, other.root.id(), std::process::id()] {
        assert_eq!(judge(stranger), Caller::Outside);
    }
    owner.end();
    assert_eq!(judge(caller), Caller::Outside);
}

/// What a pane was said to show ends with the program that was in front when
/// it was said, whatever is in front since, and with the pane.
#[test]
fn a_word_of_a_program_that_is_no_longer_in_front_says_nothing() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let mut pane = account.client("w1:p1");
    pane.shows("one", 1);
    let said = pane.running().shown.unwrap();
    assert_eq!(
        (said.pid, account.judge(caller, "one", &[&pane])),
        (pane.front, speaks_for("w1:p1"))
    );
    // Another client since, in this pane or under a pid used again, which has
    // said nothing itself.
    for since in [
        Shown {
            pid: pane.under,
            ..said.clone()
        },
        Shown {
            started: said.started - 1,
            ..said.clone()
        },
    ] {
        *pane.shown.borrow_mut() = Some(since);
        assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Opening);
    }
    *pane.shown.borrow_mut() = Some(said);
    pane.tree.end();
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Nowhere);
}

/// A pane is told what it shows only by the agent's own client: not by a
/// program beside or outside it, and not where another agent runs, whatever
/// a file that names such a pane says.
#[test]
fn only_the_agents_client_in_a_pane_says_what_it_shows() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let own = account.client("w1:p1");
    for other in [own.shell, caller, std::process::id()] {
        own.told_by(other, "one");
        assert_eq!(own.running().shown, None, "{other}");
    }
    own.told_by(own.under, &"x".repeat(SESSION_BYTES + 1));
    assert_eq!(own.running().shown, None);

    let another = Pane::client_of("w1:p2", &account.program(another_agent));
    another.told_by(another.under, "one");
    assert_eq!(another.running().shown, None);
    *another.shown.borrow_mut() = Some(Shown {
        session: "one".to_owned(),
        at_unix_ms: 1,
        pid: another.front,
        started: process::start_time(another.front).unwrap(),
    });
    assert_eq!(account.judge(caller, "one", &[&another]), Caller::Nowhere);
    // Nor is one waited for, before it said anything.
    *another.shown.borrow_mut() = None;
    assert_eq!(account.judge(caller, "one", &[&another]), Caller::Nowhere);
}

/// Two panes on one conversation: the one that came to it last speaks, and
/// the other once that one closed.
#[test]
fn the_pane_that_came_to_a_conversation_last_wins() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let (a, mut b) = (account.client("w1:p1"), account.client("w1:p2"));
    a.shows("one", 1);
    b.shows("one", 2);
    assert_eq!(account.judge(caller, "one", &[&a, &b]), speaks_for("w1:p2"));
    a.shows("one", 3);
    assert_eq!(account.judge(caller, "one", &[&a, &b]), speaks_for("w1:p1"));
    b.shows("one", 4);
    b.tree.end();
    assert_eq!(account.judge(caller, "one", &[&a, &b]), speaks_for("w1:p1"));
}

/// The one decision the daemon and a node make: a program in a pane says what
/// the pane shows, and a caller under the shared process is answered for that
/// pane and never for the one it names. A caller that names no conversation
/// is judged as every other agent's, and nothing is read or kept for it.
#[test]
fn the_daemon_and_a_node_place_a_caller_by_what_they_kept() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let pane = account.client("w1:p1");
    let shell = pane.shell as i32;
    let full = std::cell::Cell::new(false);
    let place = |peer: u32, conversation, named: Result<&'static str, &'static str>| {
        let node = Node {
            home: account.home.path(),
            state: None,
            panes: || vec![pane.running()],
            note: |named: &&str, shown: &Shown| {
                assert_eq!(*named, "w1:p1");
                if full.get() {
                    return Err(std::io::ErrorKind::StorageFull.into());
                }
                *pane.shown.borrow_mut() = Some(shown.clone());
                Ok(())
            },
        };
        let own = move |named: &&str| (*named == "w1:p1").then_some(shell);
        place(node, peer as i32, conversation, named, own, |found| {
            assert_eq!(found, "w1:p1");
            Ok("found")
        })
    };
    let refused = Err("caller_not_in_pane");
    assert_eq!(place(pane.under, None, Ok("w1:p1")), Ok("w1:p1"));
    assert_eq!(place(caller, Some("one"), Ok("w9:p9")), Err(PANE_OPENING));
    // A word that could not be kept is not taken for one that was.
    full.set(true);
    let unkept = Err("pane_unavailable");
    assert_eq!(place(pane.under, Some("one"), Ok("w1:p1")), unkept);
    assert_eq!(place(caller, Some("one"), Ok("w9:p9")), Err(PANE_OPENING));
    full.set(false);
    assert_eq!(place(pane.under, Some("one"), Ok("w1:p1")), Ok("w1:p1"));
    assert_eq!(place(caller, Some("one"), Ok("w9:p9")), Ok("found"));
    assert_eq!(place(caller, Some("one"), Err("no pane")), Ok("found"));
    assert_eq!(place(caller, Some("two"), Ok("w9:p9")), refused);
    for unnamed in [None, Some("")] {
        assert_eq!(place(caller, unnamed, Ok("w9:p9")), Ok("w9:p9"));
        assert_eq!(place(caller, unnamed, Err("no pane")), Err("no pane"));
    }
    assert!(serves(None, account.home.path(), caller as i32));
    assert!(!serves(
        None,
        account.home.path(),
        std::process::id() as i32
    ));
}

/// A program that is not the agent's is no shared process, though the
/// account's file names it.
#[test]
fn a_program_that_is_not_the_agents_is_no_shared_process() {
    let account = Account::new();
    let (server, caller) = server_of(&account.program(another_agent));
    account.served_by(server.root.id());
    let pane = account.client("w1:p1");
    pane.shows("one", 1);
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Outside);
}

/// The file outlives its process, and the system gives the pid to another
/// program, which had not started when the file was written.
#[test]
fn a_pid_the_file_named_before_its_process_started_is_no_shared_process() {
    let account = Account::new();
    let (server, caller) = account.server();
    account.served_by(server.root.id());
    let pane = account.client("w1:p1");
    pane.shows("one", 1);
    assert_eq!(account.judge(caller, "one", &[&pane]), speaks_for("w1:p1"));
    account.written(process::started_at(server.root.id()).unwrap() - Duration::from_secs(5));
    assert_eq!(account.judge(caller, "one", &[&pane]), Caller::Outside);
    assert!(!serves(None, account.home.path(), caller as i32));
}

/// The first process of a Unix system is not this user's, and is refused
/// though the account's file names it and an agent goes by its very name.
#[cfg(unix)]
#[test]
fn another_users_process_is_no_shared_process() {
    let account = Account::new();
    let named = |pid| {
        let mut agent = builtins()
            .iter()
            .find(|agent| the_agent(agent))
            .unwrap()
            .clone();
        // macOS says nothing of the first process, and Linux all of it.
        let system = process::name_of(pid).unwrap_or_default();
        let argv = process::argv_of(pid).unwrap_or_default();
        agent.executables = vec![program::name(&system, &argv)];
        account.served_by(pid);
        serving(
            std::slice::from_ref(&agent),
            &agent,
            account.shared,
            &account.process,
        )
    };
    let here = std::process::id();
    assert_eq!(named(here), Some(here));
    assert_eq!(named(1), None);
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
            builtins(),
            caller as i32,
            Some(shell as i32),
            "one",
            Vec::new,
        )
    };
    assert_eq!(within(caller), Caller::Outside);
    assert_eq!(within(std::process::id()), Caller::Nowhere);
}

/// Where the shared process sits under the program in front of a pane, as a
/// gateway its first client started does on Linux and Windows, and the
/// account's file does not prove it, a caller under it runs in that pane by
/// the kernel's word. It says what the pane shows only when it names the pane
/// itself, which what Hide puts inside the agent never does from there.
#[test]
fn a_caller_whose_shared_process_is_not_proven_says_nothing_of_a_pane_it_does_not_name() {
    let account = Account::new();
    let pane = account.client("w1:p1");
    let noted = std::cell::Cell::new(false);
    let place = |named: Result<&'static str, &'static str>| {
        let node = Node {
            home: account.home.path(),
            state: None,
            panes: || vec![pane.running()],
            note: |_: &&str, _: &Shown| {
                noted.set(true);
                Ok(())
            },
        };
        let shell = pane.shell as i32;
        let own = move |_: &&str| Some(shell);
        place(node, pane.under as i32, Some("one"), named, own, |_| {
            Ok("found")
        })
    };
    assert_eq!(place(Err("pane_not_connected")), Err("pane_not_connected"));
    assert!(!noted.get());
    assert_eq!(place(Ok("w1:p1")), Ok("w1:p1"));
    assert!(noted.get());
}

/// A conversation no pane shows is one line of the log until why changes or a
/// pane showed it, and the oldest is forgotten past the cap.
#[test]
fn a_conversation_shown_nowhere_is_told_once_until_its_answer_changes() {
    let mut told = Told(VecDeque::new());
    let (one, two) = (
        Unshown::from([("nothing_said", 1)]),
        Unshown::from([("nothing_said", 2)]),
    );
    assert!(told.is_news("a", Some(&one)));
    assert!(told.is_news("b", Some(&one)));
    assert!(!told.is_news("a", Some(&one)));
    assert!(told.is_news("a", Some(&two)));
    assert!(!told.is_news("a", None));
    assert!(told.is_news("a", Some(&two)));
    for other in 0..TOLD_CONVERSATIONS {
        assert!(told.is_news(&other.to_string(), Some(&one)));
    }
    assert_eq!(told.0.len(), TOLD_CONVERSATIONS);
    assert!(told.is_news("a", Some(&two)));
}
