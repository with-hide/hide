//! A pane's holder, and a bot's room. See `Cargo.toml` and docs/ARCHITECTURE.md,
//! "The pane holder".
//!
//! ```text
//! hide-holder --socket <path> --rows <n> --cols <n> --cwd <dir> [--log <file>]
//!             [--id <pane>] [--record <file> --record-lock <file> --incarnation <n>]
//!             [--theme <theme>] -- <program> [<argument>...]
//! hide-holder --socket <path> --cwd <dir> --log <file> --id <room>
//!             --record <file> --lines <file> -- <program> [<argument>...]
//! ```
//!
//! `--lines` makes it a bot's room (`room.rs`), which keeps the lines its
//! program and hided say in that file, where a pane's holder keeps a
//! terminal of `--rows` and `--cols`. Everything below holds for both but the
//! record's lock and incarnation and the theme, which are a pane's.
//!
//! With `--record` it keeps its pane's record (`record.rs`): it writes
//! itself in before it starts the program and fails the start when the
//! record no longer reserves it.
//!
//! `--theme` is the node's theme in `Theme::to_arg`'s form, so the program's
//! first color question is answered with it; without it the parser's own
//! defaults answer until a theme message comes.
//!
//! It is started as a resident child (`hide_platform::process::start_resident`)
//! lent one pipe, on which it says `ready holder=<pid> program=<pid>
//! job=<limits|none>` once the program runs in `--cwd` and the socket
//! listens, or `failed <reason>` and exits. `job` is the Windows job that
//! holds the holder, which ends it when closed (`none` on Unix). The holder
//! itself works in the folder its program file is in, its version folder, so
//! it never keeps the folder it was started from.
//!
//! `hide-holder --console-input <pid>` is the helper a Windows holder starts
//! to ask the console `pid` runs in whether it edits lines
//! (`console_input.rs`); it answers on its standard streams and holds no
//! pane.
//!
//! A panic on any thread ends the holder at once (`abort`) after one log
//! line, and a `failed` line when it had not said `ready`: the pane's
//! program then loses its terminal (Unix) or its job (Windows) and ends,
//! as when the holder is killed, rather than running on with part of the
//! holder gone.

mod answers;
mod ask;
#[cfg(windows)]
mod console_input;
mod encode;
mod foreground;
mod holder;
mod kept;
mod log;
mod opening;
mod osc;
mod pane;
mod pane_env;
mod record;
mod room;
mod screen;
mod watch;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Mutex, OnceLock, PoisonError, TryLockError};

use hide_holder_protocol::Size;

/// What the holder was asked to hold.
pub struct Config {
    pub socket: PathBuf,
    pub cwd: PathBuf,
    pub log: Option<PathBuf>,
    pub id: String,
    pub program: Vec<std::ffi::OsString>,
    pub holds: Holds,
}

/// The mode the holder was started in.
pub enum Holds {
    Pane(PaneArgs),
    /// A bot's room.
    Room(room::Files),
}

pub struct PaneArgs {
    pub size: Size,
    pub record: Option<RecordArgs>,
    pub theme: Option<hide_holder_protocol::Theme>,
}

/// The pane's record, its lock and the start this holder is.
pub struct RecordArgs {
    pub record: PathBuf,
    pub lock: PathBuf,
    pub incarnation: u64,
}

fn parse(mut arguments: impl Iterator<Item = std::ffi::OsString>) -> Result<Config, String> {
    let mut socket = None;
    let mut rows = None;
    let mut cols = None;
    let mut cwd = None;
    let mut log = None;
    let mut id = String::new();
    let mut record = None;
    let mut record_lock = None;
    let mut incarnation = None;
    let mut lines = None;
    let mut theme = None;
    let value = |name: &str, arguments: &mut dyn Iterator<Item = std::ffi::OsString>| {
        arguments
            .next()
            .ok_or_else(|| format!("{name} needs a value"))
    };
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--socket") => {
                socket = Some(absolute("--socket", value("--socket", &mut arguments)?)?)
            }
            Some("--rows") => rows = Some(number(value("--rows", &mut arguments)?)?),
            Some("--cols") => cols = Some(number(value("--cols", &mut arguments)?)?),
            Some("--cwd") => cwd = Some(absolute("--cwd", value("--cwd", &mut arguments)?)?),
            Some("--log") => log = Some(absolute("--log", value("--log", &mut arguments)?)?),
            Some("--id") => {
                id = value("--id", &mut arguments)?
                    .into_string()
                    .map_err(|_| "--id is not text".to_owned())?;
            }
            Some("--record") => {
                record = Some(absolute("--record", value("--record", &mut arguments)?)?)
            }
            Some("--record-lock") => {
                record_lock = Some(absolute(
                    "--record-lock",
                    value("--record-lock", &mut arguments)?,
                )?)
            }
            Some("--lines") => {
                lines = Some(absolute("--lines", value("--lines", &mut arguments)?)?)
            }
            Some("--incarnation") => {
                incarnation = Some(
                    value("--incarnation", &mut arguments)?
                        .to_str()
                        .and_then(|text| text.parse::<u64>().ok())
                        .ok_or("--incarnation is not a number")?,
                )
            }
            Some("--theme") => {
                theme = Some(
                    value("--theme", &mut arguments)?
                        .to_str()
                        .ok_or_else(|| "not text".to_owned())
                        .and_then(hide_holder_protocol::Theme::from_arg)
                        .map_err(|error| format!("--theme: {error}"))?,
                )
            }
            // Read by `answer_for_itself` before anything else is.
            Some(ANSWER | ANSWERED) => {}
            Some("--") => break,
            _ => return Err(format!("unknown argument {argument:?}")),
        }
    }
    let program: Vec<_> = arguments.collect();
    if program.is_empty() {
        return Err("no program to hold after --".to_owned());
    }
    let holds = if let Some(lines) = lines {
        let panes_own = [
            rows.is_some(),
            cols.is_some(),
            record_lock.is_some(),
            incarnation.is_some(),
            theme.is_some(),
        ];
        if panes_own.contains(&true) {
            return Err("--lines goes with no option of a pane's".to_owned());
        }
        Holds::Room(room::Files {
            record: record.ok_or("--record is missing")?,
            lines,
        })
    } else {
        let record = match (record, record_lock, incarnation) {
            (Some(record), Some(lock), Some(incarnation)) => Some(RecordArgs {
                record,
                lock,
                incarnation,
            }),
            (None, None, None) => None,
            _ => return Err("--record, --record-lock and --incarnation go together".to_owned()),
        };
        Holds::Pane(PaneArgs {
            size: Size::checked(
                rows.ok_or("--rows is missing")?,
                cols.ok_or("--cols is missing")?,
            )?,
            record,
            theme,
        })
    };
    Ok(Config {
        socket: socket.ok_or("--socket is missing")?,
        cwd: cwd.ok_or("--cwd is missing")?,
        log,
        id,
        program,
        holds,
    })
}

/// A path the holder is given, which must not depend on the folder it works
/// in: it leaves the one it was started from for its version folder.
fn absolute(name: &str, value: std::ffi::OsString) -> Result<PathBuf, String> {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(format!("{name} {} is not an absolute path", path.display()))
    }
}

fn number(value: std::ffi::OsString) -> Result<u16, String> {
    value
        .to_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| format!("{value:?} is not a size"))
}

/// Where the holder says how its start went, until it has: the starter's
/// pipe, or standard error for a holder started by hand.
static REPORT: Mutex<Option<Box<dyn Write + Send>>> = Mutex::new(None);

/// The log, once it is open, for the panic hook.
static LOG: OnceLock<log::Log> = OnceLock::new();

/// Says `line` on the report and lets it go: the starter reads one line.
/// Answers whether the starter is still there to read it.
fn report(line: &str) -> bool {
    let taken = REPORT.lock().unwrap_or_else(PoisonError::into_inner).take();
    taken.is_some_and(|mut report| writeln!(report, "{}", line.replace('\n', " ")).is_ok())
}

/// Runs `work` on a thread of its own named `name`.
fn spawn_named(name: &str, work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .unwrap_or_else(|error| panic!("the holder could not start its {name} thread: {error}"));
}

fn on_panic(info: &std::panic::PanicHookInfo<'_>) {
    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_default();
    let at = info
        .location()
        .map(|location| format!("{}:{}", location.file(), location.line()))
        .unwrap_or_default();
    let thread = std::thread::current().name().unwrap_or("").to_owned();
    if let Some(log) = LOG.get() {
        log.event_now(
            "holder.panicked",
            &[
                ("thread", thread.as_str().into()),
                ("message", message.as_str().into()),
                ("at", at.as_str().into()),
            ],
        );
    }
    // Never waits: the panicking thread may hold the report.
    let mut held = match REPORT.try_lock() {
        Ok(held) => held,
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        Err(TryLockError::WouldBlock) => std::process::abort(),
    };
    if let Some(report) = held.as_mut() {
        let _ = writeln!(
            report,
            "failed the holder panicked on {thread:?}: {message}"
        );
    }
    std::process::abort();
}

/// The helper's mode (`console_input.rs`): attached to the console `pid`
/// runs in, it answers on its standard streams until its input ends.
#[cfg(windows)]
#[allow(
    clippy::disallowed_methods,
    reason = "the helper answers on its standard streams, and the writes' results are ignored, so a stderr that cannot be written loses the line and never unwinds it"
)]
fn console_input_helper(pid: Option<std::ffi::OsString>) -> ExitCode {
    let Some(pid) = pid.and_then(|pid| pid.to_str()?.parse::<u32>().ok()) else {
        let _ = writeln!(std::io::stderr(), "--console-input needs a process id");
        return ExitCode::from(2);
    };
    match hide_platform::process::console_input::serve(pid, std::io::stdin(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "the console could not be read: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The first argument of a holder its starter tells to answer macOS's
/// consent for itself, and what the start it then makes of itself carries in
/// its place, so that start does not start again.
const ANSWER: &str = "--answer-for-itself";
const ANSWERED: &str = "--answered-for-itself";

/// What became of the starter's word to answer for itself.
enum Answering {
    /// This is the second start: the program macOS holds responsible for
    /// what the pane's program asks is this holder.
    Itself,
    /// Asked, and it could not be done; the holder goes on as it was.
    Refused(hide_platform::privacy::NotAnswering),
}

/// Starts this holder again as the program responsible for itself when its
/// starter asked (`hide_platform::privacy`). Only a core no app is above
/// asks: its panes are otherwise asked about under the path of each build.
/// It runs before anything is opened or taken, because the second start
/// takes over only what is not marked to close.
fn answer_for_itself() -> Option<Answering> {
    let mut arguments: Vec<_> = std::env::args_os().skip(1).collect();
    match arguments.first()?.to_str()? {
        ANSWERED => Some(Answering::Itself),
        ANSWER => {
            arguments[0] = ANSWERED.into();
            let refused = match std::env::current_exe() {
                Ok(program) => hide_platform::privacy::answer_for_itself(&program, &arguments),
                Err(error) => hide_platform::privacy::NotAnswering::Start(error),
            };
            Some(Answering::Refused(refused))
        }
        _ => None,
    }
}

/// A record of the platform layer, written to the holder's log under its
/// `kind`; dropped while this thread is writing the log already, since the
/// write that would take it is the one that sent it.
fn platform_record(record: serde_json::Value) {
    let Some(log) = LOG.get() else { return };
    let kind = record["kind"]
        .as_str()
        .unwrap_or("platform.record")
        .to_owned();
    let fields: Vec<(String, serde_json::Value)> = match record {
        serde_json::Value::Object(fields) => fields
            .into_iter()
            .filter(|(name, _)| name != "kind")
            .collect(),
        _ => Vec::new(),
    };
    let fields: Vec<(&str, serde_json::Value)> = fields
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    log.event_now(&kind, &fields);
}

fn main() -> ExitCode {
    let begun = std::time::Instant::now();
    #[cfg(windows)]
    {
        let mut arguments = std::env::args_os().skip(1);
        if arguments.next().as_deref() == Some(console_input::HELPER_ARGUMENT.as_ref()) {
            return console_input_helper(arguments.next());
        }
    }
    let answering = answer_for_itself();
    std::panic::set_hook(Box::new(on_panic));
    // The pipe the starter reads this holder's start from; a holder started
    // by hand has none and says it on its standard error instead.
    let lent = hide_platform::process::take_lent();
    #[allow(
        clippy::disallowed_methods,
        reason = "a holder started by hand has no report pipe and says so on its standard error, whose writes' results are ignored or handled by the report that writes to it"
    )]
    let pipe: Box<dyn Write + Send> = match lent {
        Ok(mut lent) if !lent.is_empty() => Box::new(std::fs::File::from(lent.remove(0))),
        Ok(_) => Box::new(std::io::stderr()),
        Err(error) => {
            let _ = writeln!(
                std::io::stderr(),
                "failed the report pipe it was lent is not there: {error}"
            );
            return ExitCode::FAILURE;
        }
    };
    *REPORT.lock().unwrap_or_else(PoisonError::into_inner) = Some(pipe);
    let config = match parse(std::env::args_os().skip(1)) {
        Ok(config) => config,
        Err(reason) => {
            report(&format!("failed {reason}"));
            return ExitCode::from(2);
        }
    };
    let subject = match config.holds {
        Holds::Pane(_) => "pane",
        Holds::Room(_) => "room",
    };
    let log = match log::Log::open(config.log.as_deref(), (subject, &config.id)) {
        Ok(log) => log,
        Err(reason) => {
            report(&format!("failed {reason}"));
            return ExitCode::FAILURE;
        }
    };
    let _ = LOG.set(log.clone());
    // The platform layer's records in this holder (a tied child's end, the
    // login shell's read) go to its own log, as the daemon's go to the core's.
    hide_platform::diagnostic::install(platform_record);
    match &answering {
        None => {}
        Some(Answering::Itself) => {
            log.event("holder.responsible", &[("outcome", "reexecuted".into())]);
        }
        Some(Answering::Refused(refused)) => {
            let error = match refused {
                hide_platform::privacy::NotAnswering::Start(error) => Some(error.to_string()),
                _ => None,
            };
            log.event(
                "holder.responsible",
                &[
                    ("outcome", refused.reason().into()),
                    ("error", error.into()),
                ],
            );
        }
    }
    if let Err(reason) = leave_start_folder() {
        log.event("holder.start_failed", &[("reason", reason.as_str().into())]);
        report(&format!("failed {reason}"));
        return ExitCode::FAILURE;
    }
    let job = match hide_platform::process::own_job() {
        Ok(job) => job.map_or_else(|| "none".to_owned(), |limits| limits.to_string()),
        Err(error) => {
            let reason = format!("the job holding the holder could not be read: {error}");
            log.event("holder.start_failed", &[("reason", reason.as_str().into())]);
            report(&format!("failed {reason}"));
            return ExitCode::FAILURE;
        }
    };
    match &config.holds {
        Holds::Pane(pane) => hold_pane(&config, pane, &log, &job, begun),
        Holds::Room(files) => hold_room(&config, files, &log, &job),
    }
}

/// The start's line for a program that runs and a socket that listens.
fn ready(program: u32, job: &str) -> String {
    format!(
        "ready holder={} program={program} job={job}",
        std::process::id()
    )
}

/// Holds a bot's room until it ends. A room whose starter is gone before it
/// heard the room runs is ended: nobody knows of it, and the next hided would
/// find an agent nobody spoke to.
fn hold_room(config: &Config, files: &room::Files, log: &log::Log, job: &str) -> ExitCode {
    match room::Room::start(config, files.clone(), log.clone(), job) {
        Ok(room) if report(&ready(room.program(), job)) => room.run(),
        Ok(room) => room.unheard(),
        Err(reason) => {
            log.event("holder.start_failed", &[("reason", reason.as_str().into())]);
            report(&format!("failed {reason}"));
            ExitCode::FAILURE
        }
    }
}

/// Holds a pane until it ends.
fn hold_pane(
    config: &Config,
    pane: &PaneArgs,
    log: &log::Log,
    job: &str,
    begun: std::time::Instant,
) -> ExitCode {
    let claim = match &pane.record {
        Some(args) => {
            match record::Claim::take(args.record.clone(), args.lock.clone(), args.incarnation) {
                Ok(claim) => Some(claim),
                Err(reason) => {
                    let reason = format!("the pane's record: {reason}");
                    log.event("holder.start_failed", &[("reason", reason.as_str().into())]);
                    report(&format!("failed {reason}"));
                    return ExitCode::FAILURE;
                }
            }
        }
        None => None,
    };
    // The start's own failure goes into the record too, so the node reads
    // why rather than a holder that ended without a word.
    let failure = claim.clone();
    let clock = holder::StartClock {
        begun,
        claimed: begun.elapsed(),
    };
    match holder::Holder::start(config, pane, log.clone(), job, claim, &clock) {
        Ok(holder) => {
            report(&ready(holder.program(), job));
            holder.run()
        }
        Err(reason) => {
            log.event("holder.start_failed", &[("reason", reason.as_str().into())]);
            // Report to the starter first (after `Holder::start` has already
            // ended any started child session) so a contended records lock in
            // `claim.end` cannot stall past START_LIMIT and turn a known
            // failure into silence.
            report(&format!("failed {reason}"));
            if let Some(claim) = failure {
                let end = hide_holder_protocol::record::End::new(
                    hide_holder_protocol::record::EndReason::StartFailed,
                    reason.as_str(),
                );
                if let Err(error) = claim.end(end) {
                    log.event(
                        record::UNWRITTEN_EVENT,
                        &[
                            (
                                "reason",
                                hide_holder_protocol::record::EndReason::StartFailed
                                    .name()
                                    .into(),
                            ),
                            ("incarnation", claim.incarnation().into()),
                            ("error", error.as_str().into()),
                        ],
                    );
                }
            }
            ExitCode::FAILURE
        }
    }
}

/// Moves the holder into the folder its program file is in, so the folder
/// it was started from (an app's, on Windows kept open by a working folder)
/// is not held for as long as the pane lives.
fn leave_start_folder() -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|error| format!("the holder's own file could not be found: {error}"))?;
    let folder = program
        .parent()
        .ok_or_else(|| format!("{} is in no folder", program.display()))?;
    std::env::set_current_dir(folder)
        .map_err(|error| format!("{} could not be worked in: {error}", folder.display()))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{Holds, PaneArgs, parse};

    fn arguments(socket: &str, cwd: &str, log: &str) -> Vec<OsString> {
        [
            "--socket", socket, "--rows", "24", "--cols", "80", "--cwd", cwd, "--log", log, "--",
            "sh",
        ]
        .into_iter()
        .map(OsString::from)
        .collect()
    }

    #[test]
    fn a_record_is_named_with_its_lock_and_its_start_or_not_at_all() {
        let root = if cfg!(windows) { "C:\\h" } else { "/h" };
        let at = |name: &str| format!("{root}/{name}");
        let with = |extra: &[&str]| {
            let mut words = arguments(&at("p.s"), &at("w"), &at("p.log"));
            let program = words.split_off(words.len() - 2);
            words.extend(extra.iter().map(OsString::from));
            words.extend(program);
            parse(words.into_iter())
        };
        let record = at("r/p.json");
        let lock = at("r/.lock");
        let parsed = with(&[
            "--record",
            &record,
            "--record-lock",
            &lock,
            "--incarnation",
            "9",
        ])
        .unwrap();
        let Holds::Pane(PaneArgs {
            record: Some(parsed),
            ..
        }) = parsed.holds
        else {
            panic!("a pane with a record was read as something else");
        };
        assert_eq!(parsed.incarnation, 9);
        for partial in [
            vec!["--record", record.as_str()],
            vec!["--record", record.as_str(), "--record-lock", lock.as_str()],
            vec!["--incarnation", "9"],
        ] {
            assert!(with(&partial).is_err(), "{partial:?} was taken");
        }
        assert!(
            with(&[
                "--record",
                "r.json",
                "--record-lock",
                &lock,
                "--incarnation",
                "9"
            ])
            .is_err()
        );
    }

    /// `--lines` alone makes a room, which takes nothing of a pane's.
    #[test]
    fn a_room_is_named_by_its_lines_and_takes_no_option_of_a_panes() {
        let root = if cfg!(windows) { "C:\\h" } else { "/h" };
        let at = |name: &str| format!("{root}/{name}");
        let (socket, cwd, record, lines) = (at("r.sock"), at("w"), at("r.json"), at("r.lines"));
        let with = |extra: &[&str]| {
            let mut words = vec!["--socket", &socket, "--cwd", &cwd, "--lines", &lines];
            words.extend(extra);
            words.extend(["--", "agent"]);
            parse(words.into_iter().map(OsString::from))
        };
        let Holds::Room(files) = with(&["--record", &record]).unwrap().holds else {
            panic!("a room was read as a pane");
        };
        assert_eq!(files.record.to_str(), Some(record.as_str()));
        assert_eq!(files.lines.to_str(), Some(lines.as_str()));
        for mixed in [
            &[][..],
            &["--record", &record, "--rows", "24", "--cols", "80"],
            &["--record", &record, "--record-lock", &record],
            &["--record", &record, "--incarnation", "1"],
        ] {
            assert!(with(mixed).is_err(), "{mixed:?} was taken");
        }
    }

    #[test]
    fn a_relative_socket_cwd_or_log_is_refused() {
        let root = if cfg!(windows) { "C:\\h" } else { "/h" };
        let at = |name: &str| format!("{root}/{name}");
        assert!(parse(arguments(&at("p.s"), &at("w"), &at("p.log")).into_iter()).is_ok());
        for (socket, cwd, log, named) in [
            ("p.s".to_owned(), at("w"), at("p.log"), "--socket"),
            (at("p.s"), "w".to_owned(), at("p.log"), "--cwd"),
            (at("p.s"), at("w"), "p.log".to_owned(), "--log"),
        ] {
            let refused = parse(arguments(&socket, &cwd, &log).into_iter())
                .err()
                .unwrap_or_else(|| panic!("a relative {named} was taken"));
            assert!(refused.starts_with(named), "{refused}");
        }
    }
}
