//! A new account of an agent, made by the agent's own sign-in
//! (`[account.sign_in]` in its definition): the agent's program runs in a new
//! folder of Hide's (`hide_kit::layout::accounts`), opens its page in the
//! operator's browser and waits there, and what it leaves in the folder says
//! who signed in. For an operator at another machine it opens nothing: it
//! prints the page, and a code goes between the two ([`take_code`]). An account the machine has already, the agent's own among
//! them, is not made twice, since two of one account share its usage limit.
//!
//! Until a profile names the folder it carries a mark ([`MARK`]), and only a
//! marked folder no profile names is ever removed: on every end of a sign-in
//! but a new account's, when the operator gives that one up ([`discard`]),
//! and, for one a stopped node left, at a later sign-in. What the sign-in
//! keeps outside the folder goes first (`login::forget`), since Claude Code
//! keeps it in the macOS keychain.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError, TryLockError, mpsc};
use std::time::{Duration, Instant, SystemTime};

use hide_agent_adapter::definition::{SignInRule, WhoRule};
use hide_agent_adapter::{Account, AccountPath, AccountRef, AgentAdapter, NodeEnv, Profile};
use hide_agent_adapter::{ProfileId, adapter};
use hide_node_link::account_sign_in::{SIGN_IN_WITHIN, SignInAnswer, SignInFailure, SignInReport};
use hide_node_link::profiles::{AccountWho, ProfileLogin, ProfileProgram};
use hide_platform::process::OwnedChild;

use crate::error::{ErrorCode, HostError, HostResult};
use crate::serve::Env;

/// The file that marks an account's folder as no profile's yet.
pub(crate) const MARK: &str = ".hide-signing-in";
/// How old a marked folder is before it is one a stopped node left: longer
/// than any sign-in, and than an operator stands at the name of a new one.
const LEFT_AFTER: Duration = Duration::from_secs(60 * 60);
const POLL: Duration = Duration::from_millis(200);
const HEARTBEAT: Duration = Duration::from_secs(1);
/// The largest account file read: Claude Code keeps an account beside the
/// history of every project, a megabyte and more.
const WHO_LIMIT: u64 = 32 * 1024 * 1024;
const LINE_LIMIT: usize = 8 * 1024;

/// One sign-in at a time: Codex waits for its browser on one fixed port.
static RUNNING: Mutex<()> = Mutex::new(());

/// Where the code a page gave goes: the agent of the sign-in that runs, while
/// it reads one.
static CODES: Mutex<Option<(String, mpsc::Sender<String>)>> = Mutex::new(None);

fn codes() -> std::sync::MutexGuard<'static, Option<(String, mpsc::Sender<String>)>> {
    CODES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The codes a sign-in under way reads, for as long as it is held.
struct Codes(mpsc::Receiver<String>);

impl Codes {
    fn of(kind: &str) -> Self {
        let (sender, receiver) = mpsc::channel();
        *codes() = Some((kind.to_owned(), sender));
        Self(receiver)
    }
}

impl Drop for Codes {
    fn drop(&mut self) {
        *codes() = None;
    }
}

/// Hands the code the page gave to the sign-in of `kind` that runs; whether
/// one waits for it.
pub fn take_code(kind: &str, code: String) -> bool {
    codes()
        .as_ref()
        .is_some_and(|(waits, sender)| waits == kind && sender.send(code).is_ok())
}

/// Signs a new account of `kind` in, for an operator at this machine or
/// `elsewhere`; `report` hears it wait and answers whether it goes on.
pub fn sign_in(
    env: &Env,
    kind: &str,
    elsewhere: bool,
    report: &mut dyn FnMut(SignInReport) -> bool,
) -> HostResult<SignInAnswer> {
    let agent = agent(kind)?;
    let elsewhere = elsewhere || agent.rule.run.is_none();
    let program = crate::profiles::program_start(agent.adapter.executables[0]);
    let home = env.home("HOME is not set, so no account can be made under it")?;
    let known = crate::profiles::accounts(env, agent.adapter)?;
    let answer = match RUNNING.try_lock() {
        Err(TryLockError::WouldBlock) => Err(SignInFailure::Busy),
        guard => {
            let _one = guard.unwrap_or_else(|poisoned| match poisoned {
                TryLockError::Poisoned(poisoned) => PoisonError::into_inner(poisoned),
                TryLockError::WouldBlock => unreachable!("answered above"),
            });
            program
                .map_err(|why| failed(&agent, "program", &why, SignInFailure::NotInstalled))
                .and_then(|program| {
                    sweep(&agent, &home, &known);
                    let machine = Machine {
                        home: &home,
                        known: &known,
                        program: &program,
                        environment: &terminal_environment(),
                        opener: OPENER,
                        within: SIGN_IN_WITHIN,
                        elsewhere,
                    };
                    run(&agent, &machine, report)
                })
        }
    };
    Ok(answer.unwrap_or_else(|failure| SignInAnswer::Failed { failure }))
}

/// Removes the account in `folder` with its sign-in, unless a profile runs in
/// it by now or it is no folder a sign-in made.
pub fn discard(env: &Env, kind: &str, folder: &str) -> HostResult<()> {
    let agent = agent(kind)?;
    let home = env.home("HOME is not set, so no account is kept under it")?;
    let known = crate::profiles::accounts(env, agent.adapter)?;
    let folder = PathBuf::from(folder);
    let made_here = folder.parent() == Some(&hide_kit::layout::accounts(&home, agent.adapter.id));
    if !made_here || !is_left(&folder, &known) {
        return Err(HostError::new(
            ErrorCode::InvalidPath,
            "This folder is not an account waiting for its name",
        ));
    }
    remove(&agent, &home, &folder);
    Ok(())
}

/// `account` is a profile's: whatever happens to the profile later, its folder
/// is the operator's.
pub(crate) fn named(account: &Account) {
    let Some(folder) = account.folder() else {
        return;
    };
    match std::fs::remove_file(folder.join(MARK)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        // A folder a profile names is never removed, whatever it carries.
        Err(error) => log("mark_left", "", &error.to_string()),
    }
}

struct Agent {
    adapter: &'static AgentAdapter,
    rule: &'static SignInRule,
}

fn agent(kind: &str) -> HostResult<Agent> {
    adapter(kind)
        .and_then(|adapter| {
            let rule = adapter.account_rule()?.sign_in.as_ref()?;
            Some(Agent { adapter, rule })
        })
        .ok_or_else(|| {
            HostError::new(
                ErrorCode::Unsupported,
                format!("Hide does not sign a new account of {kind} in"),
            )
        })
}

/// The system's own program that opens a page in the browser.
const OPENER: &str = if cfg!(target_os = "macos") {
    "/usr/bin/open"
} else {
    "xdg-open"
};

/// What a sign-in runs with.
struct Machine<'a> {
    home: &'a Path,
    known: &'a [Known],
    program: &'a ProfileProgram,
    environment: &'a [(OsString, OsString)],
    opener: &'a str,
    within: Duration,
    /// The operator sits at another machine.
    elsewhere: bool,
}

/// What a terminal of the operator's has: a daemon the Dock started lacks what
/// their shell exports, such as a proxy.
fn terminal_environment() -> Vec<(OsString, OsString)> {
    use hide_platform::programs::{account_environment, account_path};
    let mut environment = account_environment().map_or_else(Vec::new, |all| all.to_vec());
    environment.extend(account_path().map(|path| ("PATH".into(), path)));
    environment
}

/// An account of the machine: the profile it was found by, and where it is.
pub(crate) type Known = (ProfileId, Account);

/// The folder of a sign-in under way, removed with its sign-in unless it is
/// kept.
struct Waiting<'a> {
    agent: &'a Agent,
    home: &'a Path,
    folder: Option<PathBuf>,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(folder) = self.folder.take() {
            remove(self.agent, self.home, &folder);
        }
    }
}

fn run(
    agent: &Agent,
    machine: &Machine<'_>,
    report: &mut dyn FnMut(SignInReport) -> bool,
) -> Result<SignInAnswer, SignInFailure> {
    let Machine {
        home,
        known,
        program,
        environment,
        opener,
        within,
        elsewhere,
    } = *machine;
    let away = elsewhere.then(|| (&agent.rule.elsewhere, Codes::of(agent.adapter.id)));
    let here = agent.rule.run.as_ref().filter(|_| !elsewhere);
    let arguments = here.unwrap_or(&agent.rule.elsewhere.run);
    // Nothing opens where nobody sits.
    let opener = if elsewhere { "true" } else { opener };
    let io = |step: &str, error: &dyn std::fmt::Display| {
        failed(agent, step, &error.to_string(), SignInFailure::Io)
    };
    let folder = make_folder(home, agent.adapter.id).map_err(|error| io("folder", &error))?;
    let mut waiting = Waiting {
        agent,
        home,
        folder: Some(folder.clone()),
    };
    let account = account_at(agent, home, &folder).map_err(|error| io("account", &error))?;
    let mut command = Command::new(&program.file);
    command.args(&program.leading).args(&account.arguments);
    command.args(arguments);
    command.envs(environment.iter().map(|(name, value)| (name, value)));
    command.envs(account.env.iter().map(|(name, value)| (name, value)));
    for name in &agent.rule.without {
        command.env_remove(name);
    }
    command.current_dir(&folder);
    let browser = agent
        .rule
        .browser_variable
        .then(|| Browser::in_folder(&folder, opener))
        .flatten()
        .transpose()
        .map_err(|error| io("browser", &error))?;
    if let Some(browser) = &browser {
        command.env("BROWSER", &browser.program);
    }
    // Its whole tree ends with this process and on every way out of here.
    let mut child = OwnedChild::spawn_tied(&mut command).map_err(|error| io("start", &error))?;
    // Held open: a sign-in that reads a pasted code ends at an empty input.
    let mut input = child.take_stdin();
    let (sender, lines) = mpsc::channel();
    read_lines(child.take_stdout(), sender.clone());
    read_lines(child.take_stderr(), sender);
    let began = Instant::now();
    let mut heard = None::<Instant>;
    let mut told = false;
    let (mut printed, mut asked) = (None, None);
    let status = loop {
        while let Ok(line) = lines.try_recv() {
            let line = without_colour(&line);
            printed = printed.or_else(|| address_in(&line));
            asked = asked.or_else(|| code_in(&line));
        }
        if !told {
            let page = match (&away, &browser) {
                (Some((rule, _)), _) if rule.pasted_code_has.is_none() => {
                    printed.clone().zip(asked.clone().map(Some))
                }
                (Some(_), _) => printed.clone().map(|address| (address, None)),
                (None, Some(browser)) => browser.address().map(|address| (address, None)),
                (None, None) if agent.rule.browser_variable => None,
                (None, None) => printed.clone().map(|address| (address, None)),
            };
            if let Some((address, code)) = page {
                told = true;
                heard = Some(Instant::now());
                if !report(SignInReport::Address { address, code }) {
                    return Err(SignInFailure::Cancelled);
                }
            }
        }
        if let Some((_, Codes(codes))) = &away
            && let Ok(code) = codes.try_recv()
            && let Some(input) = &mut input
            && let Err(error) = writeln!(input, "{code}").and_then(|()| input.flush())
        {
            // It ended meanwhile, which the wait below answers.
            log("code_not_read", agent.adapter.id, &error.to_string());
        }
        if heard.is_none_or(|heard| heard.elapsed() >= HEARTBEAT) {
            heard = Some(Instant::now());
            if !report(SignInReport::Waiting) {
                return Err(SignInFailure::Cancelled);
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if began.elapsed() >= within => return Err(SignInFailure::Late),
            Ok(None) => wait(POLL),
            Err(error) => return Err(io("watch", &error)),
        }
    };
    drop(browser);
    if !status.success() || signed_in(agent, &account) == ProfileLogin::SignedOut {
        let why = format!("the sign-in ended with {:?}", status.code());
        return Err(failed(agent, "sign_in", &why, SignInFailure::Refused));
    }
    let who = who(&agent.rule.who, &account);
    if who.is_none() {
        log("who_unknown", agent.adapter.id, "");
    }
    let same = who.as_ref().and_then(|new| {
        known.iter().find(|(_, account)| {
            self::who(&agent.rule.who, account).is_some_and(|old| old.id == new.id)
        })
    });
    let name = who.as_ref().map(|who| who.name.clone());
    if let Some((profile, _)) = same {
        return Ok(SignInAnswer::SameAccount {
            profile: profile.clone(),
            who: name,
        });
    }
    waiting.folder = None;
    Ok(SignInAnswer::SignedIn {
        folder: folder.display().to_string(),
        who: name,
    })
}

#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn wait(time: Duration) {
    std::thread::sleep(time);
}

/// A new folder for an account of `kind`, private and marked.
fn make_folder(home: &Path, kind: &str) -> std::io::Result<PathBuf> {
    let all = hide_kit::layout::accounts(home, kind);
    hide_platform::fs::private::create_dir_all(&all)?;
    let mut number = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    loop {
        let folder = all.join(format!("{number:x}"));
        match hide_platform::fs::private::create_dir(&folder) {
            Ok(()) => {
                std::fs::write(folder.join(MARK), b"")?;
                return Ok(folder);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
}

fn account_at(agent: &Agent, home: &Path, folder: &Path) -> Result<Account, String> {
    let profile = Profile {
        id: ProfileId("signing-in".to_owned()),
        kind: agent.adapter.id.to_owned(),
        name: String::new(),
        account: Some(AccountRef::Folder(folder.display().to_string())),
        program: None,
        env: Vec::new(),
        version: 0,
    };
    agent
        .adapter
        .resolve(&profile, &NodeEnv::new(Some(home.to_path_buf())))
        .map_err(|refusal| refusal.to_string())
}

/// The program an agent hands its page to in place of the system's opener:
/// it keeps the address for the operator to copy, then opens it as the agent
/// would have.
struct Browser {
    program: PathBuf,
    kept: PathBuf,
}

impl Browser {
    /// None on Windows, where no script can stand in for a program: the agent
    /// opens its page there by itself and the address is not known.
    #[cfg(unix)]
    fn in_folder(folder: &Path, opener: &str) -> Option<std::io::Result<Self>> {
        let browser = Self {
            program: folder.join(".hide-browser"),
            kept: folder.join(".hide-browser.address"),
        };
        let script = format!(
            "#!/bin/sh\nprintf '%s' \"$1\" > \"$0.part\" && mv \"$0.part\" \"$0.address\"\nexec {opener} \"$1\"\n"
        );
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&browser.program)
            .and_then(|mut file| file.write_all(script.as_bytes()));
        Some(written.map(|()| browser))
    }

    #[cfg(not(unix))]
    fn in_folder(_: &Path, _: &str) -> Option<std::io::Result<Self>> {
        None
    }

    fn address(&self) -> Option<String> {
        address_in(&std::fs::read_to_string(&self.kept).ok()?)
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.program);
        let _ = std::fs::remove_file(&self.kept);
    }
}

/// The https address in a line an agent printed.
fn address_in(line: &str) -> Option<String> {
    line.split_whitespace()
        .find(|word| word.starts_with("https://"))
        .map(str::to_owned)
}

/// The code in a line an agent printed for its page to ask for: capitals and
/// digits in groups, alone on the line.
fn code_in(line: &str) -> Option<String> {
    let code = line.trim();
    let groups = code.split('-').collect::<Vec<_>>();
    let group = |group: &&str| {
        group.len() >= 3
            && group
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    (groups.len() > 1 && groups.iter().all(group)).then(|| code.to_owned())
}

/// A printed line without its colours (`ESC [ … m`).
fn without_colour(line: &str) -> String {
    let mut parts = line.split("\u{1b}[");
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        plain.push_str(part.split_once('m').map_or(part, |(_, rest)| rest));
    }
    plain
}

fn read_lines(pipe: Option<impl Read + Send + 'static>, lines: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        let Some(mut pipe) = pipe else { return };
        let mut line = Vec::new();
        let mut buffer = [0u8; 4096];
        while let Ok(read @ 1..) = pipe.read(&mut buffer) {
            for &byte in &buffer[..read] {
                if byte == b'\r' || byte == b'\n' {
                    let text = String::from_utf8_lossy(&std::mem::take(&mut line)).into_owned();
                    if lines.send(text).is_err() {
                        return;
                    }
                } else if line.len() < LINE_LIMIT {
                    line.push(byte);
                }
            }
        }
    });
}

/// Who an account's sign-in is: what tells it from another, and what the
/// operator knows it by. Neither is ever logged.
struct Who {
    id: Vec<String>,
    name: String,
}

/// Whose the accounts of the `kind` agent are, by profile id: `accounts` are
/// its profiles in the list's order. One whose sign-in names no one is left
/// out, and one signed in as an earlier one names that one.
pub(crate) fn whose(
    kind: &str,
    accounts: impl IntoIterator<Item = (ProfileId, Account)>,
) -> BTreeMap<String, AccountWho> {
    let Some(sign_in) = adapter(kind).and_then(|adapter| adapter.account_rule()?.sign_in.as_ref())
    else {
        return BTreeMap::new();
    };
    let mut seen: Vec<(Vec<String>, String)> = Vec::new();
    let mut whose = BTreeMap::new();
    for (profile, account) in accounts {
        let Some(who) = who(&sign_in.who, &account) else {
            continue;
        };
        let same_as = seen
            .iter()
            .find(|(id, _)| *id == who.id)
            .map(|(_, first)| first.clone());
        if same_as.is_none() {
            seen.push((who.id, profile.0.clone()));
        }
        whose.insert(
            profile.0.clone(),
            AccountWho {
                name: who.name,
                same_as,
            },
        );
    }
    whose
}

/// Whose `account` is, as its agent keeps it beside the sign-in; none when it
/// is signed out or does not say.
fn who(rule: &WhoRule, account: &Account) -> Option<Who> {
    let mut bytes = Vec::new();
    std::fs::File::open(account.path(AccountPath::Login)?)
        .ok()?
        .take(WHO_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()
        .filter(|read| *read as u64 <= WHO_LIMIT)?;
    let mut kept: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    if let Some(claims) = &rule.claims {
        let claims = claims_of(kept.pointer(claims)?.as_str()?)?;
        kept.as_object_mut()?.insert("claims".to_owned(), claims);
    }
    let text = |value: Option<&serde_json::Value>| {
        let text = value?.as_str()?.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let (first, others) = rule.id.split_first()?;
    // One of the file's values for all of them, so no two sign-ins mix.
    let within = match first.strip_prefix("/*") {
        Some(below) => {
            let mut each = kept.as_object()?.values();
            each.find(|value| text(value.pointer(below)).is_some())?
        }
        None => &kept,
    };
    let said = |pointer: &String| {
        text(within.pointer(pointer.strip_prefix("/*").unwrap_or(pointer.as_str())))
    };
    let mut id = vec![said(first)?];
    // An account may have no team or organization to name.
    id.extend(
        others
            .iter()
            .map(|pointer| said(pointer).unwrap_or_default()),
    );
    Some(Who {
        id,
        name: said(&rule.name)?,
    })
}

/// The claims of a signed token. Its signature is the agent's to check: this
/// only names the account the agent itself signed in.
fn claims_of(token: &str) -> Option<serde_json::Value> {
    use base64::Engine as _;
    let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(token.split('.').nth(1)?)
        .ok()?;
    serde_json::from_slice(&claims).ok()
}

fn signed_in(agent: &Agent, account: &Account) -> ProfileLogin {
    crate::login::now(agent.adapter.id, account).unwrap_or(ProfileLogin::Unknown)
}

/// Whether `folder` is marked and no profile of `known` runs in it, however
/// its path is spelled. One that cannot be told apart is not left.
fn is_left(folder: &Path, known: &[Known]) -> bool {
    let runs_there = |(_, account): &Known| {
        account.folder().is_some_and(|own| {
            match hide_platform::fs::identity::same_file(own, folder) {
                Ok(same) => same,
                // A profile's folder that is gone is no other one.
                Err(error) => error.kind() != std::io::ErrorKind::NotFound,
            }
        })
    };
    folder.join(MARK).is_file() && !known.iter().any(runs_there)
}

/// Removes the accounts of earlier sign-ins that ended with their node.
fn sweep(agent: &Agent, home: &Path, known: &[Known]) {
    let Ok(entries) = std::fs::read_dir(hide_kit::layout::accounts(home, agent.adapter.id)) else {
        return;
    };
    for folder in entries.flatten().map(|entry| entry.path()) {
        let old = std::fs::metadata(folder.join(MARK))
            .and_then(|mark| mark.modified())
            .is_ok_and(|made| made.elapsed().is_ok_and(|age| age >= LEFT_AFTER));
        if old && is_left(&folder, known) {
            remove(agent, home, &folder);
        }
    }
}

/// Takes away what was signed in at `folder`, then the folder. What cannot be
/// done stays, logged; its mark has a later sign-in try again.
fn remove(agent: &Agent, home: &Path, folder: &Path) {
    let forgotten = account_at(agent, home, folder).and_then(|account| {
        crate::login::forget(agent.adapter.id, &account).map_err(str::to_owned)
    });
    if let Err(why) = forgotten {
        log("sign_in_left", agent.adapter.id, &why);
        return;
    }
    if let Err(error) = std::fs::remove_dir_all(folder) {
        log("folder_left", agent.adapter.id, &error.to_string());
    }
}

fn failed(agent: &Agent, step: &str, why: &str, failure: SignInFailure) -> SignInFailure {
    log(step, agent.adapter.id, why);
    failure
}

fn log(step: &str, agent: &str, detail: &str) {
    hide_platform::diagnostic!(serde_json::json!({
        "component": "profiles",
        "kind": "account_sign_in",
        "step": step,
        "agent": agent,
        "detail": detail,
    }));
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A machine whose agent's program is a script: its sign-in opens a page,
    /// then leaves what `left` holds in the account once `go` is there.
    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        agent: Agent,
        program: ProfileProgram,
    }

    impl Fixture {
        fn new(kind: &str, script: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
            for folder in ["home", "left"] {
                std::fs::create_dir(root.join(folder)).unwrap();
            }
            let file = root.join("agent");
            let at = root.display();
            let script = format!(
                "#!/bin/sh\nset -e\nroot='{at}'\ngo() {{ while [ ! -f \"$root/go\" ]; do sleep 0.05; done; }}\n{script}\n"
            );
            let open = format!("#!/bin/sh\n: > '{at}/opened'\n");
            for (file, script) in [(&file, script), (&root.join("open"), open)] {
                std::fs::write(file, script).unwrap();
                std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            Self {
                _dir: dir,
                agent: agent(kind).unwrap(),
                program: ProfileProgram {
                    file: file.display().to_string(),
                    leading: Vec::new(),
                },
                root,
            }
        }

        fn home(&self) -> PathBuf {
            self.root.join("home")
        }

        /// The agent's own account and the ones in `folders`.
        fn known(&self, folders: &[&Path]) -> Vec<Known> {
            let builtin = Profile::builtin_default(self.agent.adapter.id);
            let env = NodeEnv::new(Some(self.home()));
            let own = self.agent.adapter.resolve(&builtin, &env).unwrap();
            let mut known = vec![(ProfileId::default_profile(), own)];
            known.extend(folders.iter().map(|folder| {
                let account = account_at(&self.agent, &self.home(), folder).unwrap();
                (ProfileId("p-there".into()), account)
            }));
            known
        }

        /// Signs in with `report` hearing it, and what it was told.
        fn sign_in(
            &self,
            known: &[Known],
            go_on: &dyn Fn(&SignInReport) -> bool,
        ) -> (Result<SignInAnswer, SignInFailure>, Vec<SignInReport>) {
            self.sign_in_for(false, known, go_on)
        }

        /// The same, `elsewhere` for an operator at another machine.
        fn sign_in_for(
            &self,
            elsewhere: bool,
            known: &[Known],
            go_on: &dyn Fn(&SignInReport) -> bool,
        ) -> (Result<SignInAnswer, SignInFailure>, Vec<SignInReport>) {
            let mut heard = Vec::new();
            let machine = Machine {
                home: &self.home(),
                known,
                program: &self.program,
                environment: &[
                    ("FROM_TERMINAL".into(), "yes".into()),
                    ("CLAUDE_SECURESTORAGE_CONFIG_DIR".into(), "/mine".into()),
                ],
                opener: &self.root.join("open").display().to_string(),
                within: Duration::from_secs(20),
                elsewhere,
            };
            let answer = run(&self.agent, &machine, &mut |report| {
                let goes_on = go_on(&report);
                heard.push(report);
                goes_on
            });
            (answer, heard)
        }

        /// Whether a page was opened in this machine's browser.
        fn opened(&self) -> bool {
            self.root.join("opened").exists()
        }

        fn folders(&self) -> usize {
            let all = hide_kit::layout::accounts(&self.home(), self.agent.adapter.id);
            std::fs::read_dir(all).map_or(0, Iterator::count)
        }

        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.root.join(name), text).unwrap();
        }
    }

    const CLAUDE: &str = r#"case "$2" in
login) [ "$FROM_TERMINAL" = yes ]; [ -z "${CLAUDE_SECURESTORAGE_CONFIG_DIR+set}" ]
  "$BROWSER" "https://sign.in/here?state=1"; echo "or visit https://sign.in/other"
  go; cp "$root"/left/.[a-z]* "$CLAUDE_CONFIG_DIR" ;;
*) echo "$*" >> "$root/log" ;;
esac"#;

    fn page(address: &str, code: Option<&str>) -> SignInReport {
        SignInReport::Address {
            address: address.to_owned(),
            code: code.map(str::to_owned),
        }
    }

    fn claude() -> Fixture {
        let fixture = Fixture::new("claude-code", CLAUDE);
        fixture.write(
            "left/.credentials.json",
            r#"{"claudeAiOauth":{"accessToken":"t"}}"#,
        );
        fixture.write("left/.claude.json", &claude_account("a", "org-1"));
        fixture
    }

    fn claude_account(person: &str, organization: &str) -> String {
        serde_json::json!({"oauthAccount": {
            "accountUuid": person, "organizationUuid": organization,
            "emailAddress": "me@example.invalid",
        }})
        .to_string()
    }

    /// The agent signs in with what a terminal has but for a variable that
    /// would keep the sign-in elsewhere. The page it hands its browser is told,
    /// a new account waits in a private folder with its mark, and it is no
    /// leftover once a profile names it.
    #[test]
    fn a_new_account_waits_in_its_folder_for_a_profile() {
        let fixture = claude();
        let root = fixture.root.clone();
        let (answer, heard) = fixture.sign_in(&fixture.known(&[]), &|report| {
            if matches!(report, SignInReport::Address { .. }) {
                std::fs::write(root.join("go"), "").unwrap();
            }
            true
        });
        assert!(heard.contains(&page("https://sign.in/here?state=1", None)));
        assert!(fixture.opened());
        let Ok(SignInAnswer::SignedIn { folder, who }) = answer else {
            panic!("{answer:?}");
        };
        assert_eq!(who.as_deref(), Some("me@example.invalid"));
        let folder = PathBuf::from(folder);
        let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
        assert!(!folder.join(".hide-browser").exists());
        assert!(is_left(&folder, &fixture.known(&[])));
        assert!(!is_left(&folder, &fixture.known(&[&folder])));
        named(&fixture.known(&[&folder])[1].1);
        assert!(!is_left(&folder, &fixture.known(&[])));
    }

    /// The folder is the account's whatever the agent keeps in it: agy's own is
    /// one below, and an account a profile runs in is never a leftover.
    #[test]
    fn an_account_a_profile_runs_in_is_no_leftover_for_any_agent() {
        for kind in ["claude-code", "codex", "grok", "antigravity"] {
            let fixture = Fixture::new(kind, "");
            let folder = hide_kit::layout::accounts(&fixture.home(), kind).join("work");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(MARK), "").unwrap();
            assert!(is_left(&folder, &fixture.known(&[])), "{kind}");
            let known = fixture.known(&[&folder]);
            assert!(!is_left(&folder, &known), "{kind}");
            named(&known[1].1);
            assert!(!folder.join(MARK).exists(), "{kind}");
        }
    }

    /// An account the machine has, the agent's own here, is named and not made
    /// again: its folder is removed, and the agent's own sign-out, which may
    /// end the one in use too, is not run. The same person in another
    /// organization is another account.
    #[test]
    fn an_account_the_machine_has_is_not_made_again() {
        for (organization, again) in [("org-1", true), ("org-2", false)] {
            let fixture = claude();
            fixture.write("home/.claude.json", &claude_account("a", organization));
            fixture.write("go", "");
            let (answer, _) = fixture.sign_in(&fixture.known(&[]), &|_| true);
            let same = matches!(&answer, Ok(SignInAnswer::SameAccount { profile, .. }) if profile.is_default());
            assert_eq!(same, again, "{answer:?}");
            assert_eq!(fixture.folders(), usize::from(!again));
            assert!(!fixture.root.join("log").exists());
        }
    }

    /// Letting go of a sign-in that waits, or one that ends with nobody signed
    /// in, leaves nothing behind.
    #[test]
    fn a_sign_in_nobody_finished_leaves_nothing() {
        let fixture = claude();
        let opened = |report: &SignInReport| !matches!(report, SignInReport::Address { .. });
        let (answer, _) = fixture.sign_in(&fixture.known(&[]), &opened);
        assert_eq!(answer, Err(SignInFailure::Cancelled));
        assert_eq!(fixture.folders(), 0);

        for script in ["exit 1", "exit 0"] {
            let fixture = Fixture::new("claude-code", script);
            let (answer, _) = fixture.sign_in(&fixture.known(&[]), &|_| true);
            assert_eq!(answer, Err(SignInFailure::Refused), "{script}");
            assert_eq!(fixture.folders(), 0);
        }
    }

    /// Only a marked folder no profile runs in is taken away, at once when the
    /// operator gives it up and later when a node left it: one a profile names
    /// by another spelling, one without a mark and a young one stay.
    #[test]
    fn only_an_account_nobody_named_is_removed() {
        let fixture = claude();
        let (home, agent) = (fixture.home(), &fixture.agent);
        let made = |marked: bool, age: Duration| {
            let folder = make_folder(&home, "claude-code").unwrap();
            let mark = folder.join(MARK);
            let at = SystemTime::now() - age;
            std::fs::File::options()
                .write(true)
                .open(&mark)
                .and_then(|mark| mark.set_modified(at))
                .unwrap();
            if !marked {
                std::fs::remove_file(mark).unwrap();
            }
            folder
        };
        let old = LEFT_AFTER + Duration::from_secs(60);
        let (left, mine, theirs) = (made(true, old), made(true, old), made(false, old));
        let young = made(true, Duration::ZERO);
        let spelled = home.join("link");
        std::os::unix::fs::symlink(&mine, &spelled).unwrap();
        let known = fixture.known(&[&spelled]);
        sweep(agent, &home, &known);
        let there = |folder: &PathBuf| folder.exists();
        assert_eq!(
            [&left, &mine, &theirs, &young].map(there),
            [false, true, true, true]
        );

        let mut env = Env::standalone(Some(home.clone()));
        env.state = Some(fixture.root.join("state"));
        for folder in [&theirs, &fixture.root.join("left")] {
            let refused = discard(&env, "claude-code", &folder.display().to_string());
            assert!(refused.is_err() && folder.exists());
        }
        discard(&env, "claude-code", &young.display().to_string()).unwrap();
        assert!(!young.exists());
    }

    /// For an operator at another machine Claude Code's page is the one it
    /// prints, none opens here, and the code they bring back is its input.
    /// Nobody waits for a code before or after.
    #[test]
    fn a_code_from_the_page_signs_an_operator_elsewhere_in() {
        let script = r#""$BROWSER" "https://sign.in/here"; echo "visit:"; echo "https://sign.in/other"
read -r code; [ "$code" = "abc#def" ] && cp "$root"/left/.[a-z]* "$CLAUDE_CONFIG_DIR""#;
        let paste = |code: &str| take_code("claude-code", code.to_owned());
        for (code, signs_in) in [("abc#def", true), ("abc#other", false)] {
            let fixture = Fixture::new("claude-code", script);
            fixture.write(
                "left/.credentials.json",
                r#"{"claudeAiOauth":{"accessToken":"t"}}"#,
            );
            fixture.write("left/.claude.json", &claude_account("a", "org-1"));
            assert!(!paste(code));
            let (answer, heard) = fixture.sign_in_for(true, &fixture.known(&[]), &|report| {
                if matches!(report, SignInReport::Address { .. }) {
                    assert!(!take_code("codex", code.to_owned()));
                    assert!(paste(code));
                }
                true
            });
            assert!(!paste(code));
            assert!(heard.contains(&page("https://sign.in/other", None)));
            assert!(!fixture.opened());
            let signed_in = matches!(answer, Ok(SignInAnswer::SignedIn { .. }));
            assert_eq!(signed_in, signs_in, "{answer:?}");
            assert_eq!(fixture.folders(), usize::from(signs_in));
        }
    }

    /// Codex prints, in colours, the page and the code to type there.
    #[test]
    fn codex_says_the_code_its_page_asks_an_operator_elsewhere_for() {
        let script = r#"[ "$*" = "login --device-auth" ]
printf '1. Open this link\n   \033[94mhttps://sign.in/device\033[0m\n\n2. Enter this code \033[90m(ONE-TIME)\033[0m\n   \033[94mABCD-12345\033[0m\n'
go; exit 1"#;
        let fixture = Fixture::new("codex", script);
        let (_, heard) = fixture.sign_in_for(true, &fixture.known(&[]), &|report| {
            !matches!(report, SignInReport::Address { .. })
        });
        assert_eq!(
            heard.last(),
            Some(&page("https://sign.in/device", Some("ABCD-12345")))
        );
    }

    /// Grok's page asks to confirm a code wherever the operator sits, and its
    /// sign-in is kept under a name of its own: one person in two teams is two
    /// accounts, and one in none is known by the person alone.
    #[test]
    fn grok_is_known_by_its_person_and_team_under_any_scope() {
        let script = r#"[ "$*" = "login --device-auth" ]
printf '\nTo sign in, open this URL in your browser:\n\n  https://sign.in/device?user_code=ABCD-EFGH\n\n'
printf 'Confirm this code in your browser:\n\n  ABCD-EFGH\n\n\033[90mOnly continue with a code you requested.\033[0m\n'
go; cp "$root/left/auth.json" "$GROK_HOME""#;
        // Another scope stands first, and is nobody's sign-in.
        let auth = |team: Option<&str>| {
            serde_json::json!({
                "https://a.old::client": {"key": "k", "email": "old@example.invalid"},
                "https://sign.in::client": {
                    "key": "k", "user_id": "me", "team_id": team, "email": "me@example.invalid",
                },
            })
            .to_string()
        };
        let (one, other) = (Some("one"), Some("other"));
        for (new, team, again) in [(one, one, true), (one, other, false), (None, None, true)] {
            let fixture = Fixture::new("grok", script);
            assert!(fixture.agent.rule.run.is_none());
            fixture.write("left/auth.json", &auth(new));
            let there = fixture.root.join("there");
            std::fs::create_dir(&there).unwrap();
            fixture.write("there/auth.json", &auth(team));
            let root = fixture.root.clone();
            let known = fixture.known(&[&there]);
            let (answer, heard) = fixture.sign_in_for(true, &known, &|report| {
                if matches!(report, SignInReport::Address { .. }) {
                    std::fs::write(root.join("go"), "").unwrap();
                }
                true
            });
            let asked = page(
                "https://sign.in/device?user_code=ABCD-EFGH",
                Some("ABCD-EFGH"),
            );
            assert!(heard.contains(&asked));
            let who = match answer.unwrap() {
                SignInAnswer::SameAccount { who, .. } if again => who,
                SignInAnswer::SignedIn { who, .. } if !again => who,
                other => panic!("{other:?}"),
            };
            assert_eq!(who.as_deref(), Some("me@example.invalid"));
        }
    }

    /// Codex prints the page it opens, and says who signed in in the claims of
    /// its token: two people of one team are two accounts.
    #[test]
    fn codex_is_known_by_its_team_and_email() {
        use base64::Engine as _;
        let auth = |email: &str| {
            let claims = serde_json::json!({ "email": email }).to_string();
            let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims);
            serde_json::json!({"tokens": {
                "id_token": format!("e30.{claims}.s"), "access_token": "t", "account_id": "team",
            }})
            .to_string()
        };
        for (email, again) in [("me@example.invalid", true), ("you@example.invalid", false)] {
            let script = r#"case "$1" in
login) echo "visit:"; echo "https://sign.in/codex"; go; cp "$root/left/auth.json" "$CODEX_HOME" ;;
esac"#;
            let fixture = Fixture::new("codex", script);
            fixture.write("left/auth.json", &auth("me@example.invalid"));
            let there = fixture.root.join("there");
            std::fs::create_dir(&there).unwrap();
            fixture.write("there/auth.json", &auth(email));
            let root = fixture.root.clone();
            let known = fixture.known(&[&there]);
            let (answer, heard) = fixture.sign_in(&known, &|report| {
                if matches!(report, SignInReport::Address { .. }) {
                    std::fs::write(root.join("go"), "").unwrap();
                }
                true
            });
            assert!(heard.contains(&page("https://sign.in/codex", None)));
            let same = matches!(&answer, Ok(SignInAnswer::SameAccount { profile, .. }) if profile.0 == "p-there");
            assert_eq!(same, again, "{answer:?}");
            assert_eq!(fixture.folders(), usize::from(!again));
        }
    }
}
