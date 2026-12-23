//! One agent process and the room it runs in (docs/adr/0073): the holder
//! program keeps the agent and what is said, so both go on while hided ends
//! and starts again, and hided talks to the agent through the room
//! ([`crate::rpc`]).
//!
//! The agent's environment is the one an agent the operator starts in a
//! terminal has: what it keeps from hided ([`KEPT_VARIABLES`] and the login
//! variables), then the account's environment as a new terminal gets it
//! ([`crate::adapter::Paths::account`]), then what Desk sets. No pane's
//! identity (`HERDR_*`) and nothing of Hide's own (`HIDE_*`) reaches it from
//! either side, so no pane hook reads the Desk process as a pane session;
//! Desk sets its capability (`HIDE_CAP_REF`) itself.
//!
//! Its owner (the core's Desk worker) holds the [`Host`]; ending or dropping
//! it ends the whole tree and the room, and only [`Host::leave`] lets the
//! agent go on for the hided that comes next. The tree is measured after each
//! turn against [`MAX_DESCENDANTS`] and [`MAX_RSS_BYTES`]; crossing either is
//! the owner's failure to report, and the owner ends the host.

use std::ffi::{OsStr, OsString};
use std::io::BufReader;
use std::sync::Arc;
use std::thread::JoinHandle;

use hide_holder_protocol::record::{Identity, Liveness};
use hide_holder_protocol::room::{FromRoom, RoomRecord, Side, Welcome, read_from_room};
use hide_kit::holders::Source;
use hide_kit::panes::rooms::{RoomRequest, Rooms};
use hide_platform::ipc::{LocalStream, ShutdownHandle};
/// What [`Host::measure`] reads of the process tree.
pub use hide_platform::process::TreeMeasure;
use hide_platform::process::{self, is_foreign_pane_identity};

use crate::adapter::Launch;
use crate::rpc::{Connection, Message, Sink};

/// Processes one Desk process may run under it: the adapter's agent and
/// the commands a turn runs. A turn that leaves more is a leak.
pub const MAX_DESCENDANTS: usize = 48;
/// Memory the whole tree may hold. The room is above the tree and does not
/// count.
pub const MAX_RSS_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Where agents run: a state folder's rooms, and the holder program a new
/// room starts from.
#[derive(Clone)]
pub struct House {
    pub rooms: Arc<Rooms>,
    pub holder: Source,
}

/// Variables a Desk process keeps from hided besides the login ones: its
/// shell, its language and the operator's network route, which a Dock's
/// launch may set where no startup file does. Every other variable of
/// hided's stays out: hided started from a terminal carries that terminal's
/// session, and one started from the Dock lacks what the startup files
/// export, so the rest comes from the account's environment.
const KEPT_VARIABLES: &[&str] = &[
    "SHELL",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "all_proxy",
    "NODE_EXTRA_CA_CERTS",
];

/// Name prefixes no variable a Desk process gets carries, whether hided or
/// the account's environment has it: Hide's own. A pane's identity is
/// the foreign pane identity, checked by `is_foreign_pane_identity`.
const NEVER_PREFIXES: &[&str] = &["HIDE_"];

/// Whether two variable names name one variable: case decides on macOS and
/// Linux, and not on Windows.
pub fn same_name(one: &OsStr, other: &OsStr) -> bool {
    if cfg!(windows) {
        one.to_string_lossy()
            .eq_ignore_ascii_case(&other.to_string_lossy())
    } else {
        one == other
    }
}

fn never(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    is_foreign_pane_identity(&name)
        || NEVER_PREFIXES.iter().any(|prefix| {
            name.get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
        })
}

fn kept(name: &OsStr) -> bool {
    !never(name)
        && process::LOGIN_CHILD_VARIABLES
            .iter()
            .chain(KEPT_VARIABLES)
            .any(|kept| same_name(OsStr::new(kept), name))
}

/// Whether a variable of the account's environment reaches the Desk
/// process: every one but a pane's identity and Hide's own.
pub fn from_account(name: &OsStr) -> bool {
    !never(name)
}

/// The agent's whole environment: what is kept of hided's, with `set` over
/// it.
fn environment(set: &[(OsString, OsString)]) -> Vec<(OsString, OsString)> {
    let mut whole: Vec<(OsString, OsString)> =
        std::env::vars_os().filter(|(name, _)| kept(name)).collect();
    for (name, value) in set {
        whole.retain(|(held, _)| !same_name(held, name));
        whole.push((name.clone(), value.clone()));
    }
    whole
}

/// A line an earlier hided left in the room, as it is read again.
#[derive(Debug)]
pub struct Old {
    pub number: u64,
    /// Whose it is: the agent's, or an earlier hided's.
    pub side: Side,
    pub message: Message,
}

/// A room this hided holds and has read nothing of yet.
pub struct Joined {
    pub record: RoomRecord,
    pub welcome: Welcome,
    program: Identity,
    stream: LocalStream,
}

impl Joined {
    /// Takes over the room `record` names. A record is a file, and the agent
    /// is given its identity again, so the process that answers must be the
    /// one it names, with the program it names running under it.
    pub fn join(rooms: &Rooms, record: RoomRecord) -> Result<Self, String> {
        let (Some(holder), Some(program)) = (record.holder, record.program) else {
            return Err("its record names no process".to_owned());
        };
        let joined = rooms.connect(&record.room, None);
        let (stream, welcome) = joined.map_err(|error| error.to_string())?;
        let answers = stream
            .peer_pid()
            .map_err(|error| format!("its process could not be read: {error}"))?;
        if answers != holder.pid {
            return Err(format!(
                "process {answers} answers for it, and its record names {}",
                holder.pid
            ));
        }
        // A program that ended leaves its last words in its room, and no
        // process an identity could be given to.
        if program.judge() != Liveness::Gone && !process::descends_from(program.pid, holder.pid) {
            return Err("its program does not run under it".to_owned());
        }
        Ok(Self {
            record,
            welcome,
            program,
            stream,
        })
    }
}

impl Joined {
    /// The process an identity is bound to: it runs as long as the tree.
    pub fn pid(&self) -> u32 {
        self.program.pid
    }

    pub fn started(&self) -> u64 {
        self.program.started
    }
}

pub struct Host {
    rooms: Arc<Rooms>,
    room: String,
    program: Identity,
    connection: Arc<Connection>,
    shutdown: ShutdownHandle,
    /// The stream until [`Self::follow`] reads it, with the number of the
    /// first line that is not old.
    unread: Option<(BufReader<LocalStream>, u64)>,
    reader: Option<JoinHandle<()>>,
    /// Its room was ended, or left for the next hided.
    let_go: bool,
}

impl Host {
    /// Starts the agent `launch` names in a room of its own. `note` is what
    /// the next hided is told of it ([`RoomRecord::note`]); `sink` receives
    /// everything the agent sends that no call waits for.
    pub fn start(house: &House, launch: &Launch, note: String, sink: Sink) -> Result<Self, String> {
        std::fs::create_dir_all(&launch.cwd)
            .map_err(|error| format!("its folder could not be made: {error}"))?;
        let mut program = vec![launch.program.clone().into_os_string()];
        program.extend(launch.args.iter().cloned());
        let started = house.rooms.start(
            &RoomRequest {
                program,
                cwd: launch.cwd.clone(),
                env: environment(&launch.env),
                note,
            },
            &house.holder,
        )?;
        let room = started.room.clone();
        let joined = Joined::join(&house.rooms, started).inspect_err(|_| {
            let _ = house.rooms.end(&room);
        })?;
        let mut host = Self::take_over(Arc::clone(&house.rooms), joined);
        host.follow(sink)
            .map_err(|error| format!("its lines could not be read: {error}"))?;
        Ok(host)
    }

    /// The agent of a room this hided just connected to. What an earlier
    /// hided and the agent said comes from [`Self::old`]; the agent is heard
    /// from [`Self::follow`] on.
    pub fn take_over(rooms: Arc<Rooms>, joined: Joined) -> Self {
        let Joined {
            record,
            welcome,
            program,
            stream,
        } = joined;
        Self {
            rooms,
            room: record.room,
            program,
            connection: Connection::new(stream.duplicate(), welcome.from, welcome.next),
            shutdown: stream.shutdown_handle(),
            unread: Some((BufReader::new(stream), welcome.next)),
            reader: None,
            let_go: false,
        }
    }

    /// The next line that was in the room before this hided came, whichever
    /// side wrote it; none once they are all read. A line that is no message
    /// is passed over.
    pub fn old(&mut self) -> Result<Option<Old>, String> {
        loop {
            let Some((stream, live)) = self.unread.as_mut() else {
                return Ok(None);
            };
            if self.connection.heard_all_before(*live) {
                return Ok(None);
            }
            let line = match read_from_room(stream) {
                Ok(FromRoom::Line(line)) => line,
                Ok(other) => return Err(format!("the room broke off its lines: {other:?}")),
                Err(error) => return Err(format!("the room's lines could not be read: {error}")),
            };
            self.connection.heard(line.number);
            if let Some(message) = Message::read(&line.bytes) {
                return Ok(Some(Old {
                    number: line.number,
                    side: line.side,
                    message,
                }));
            }
        }
    }

    /// Whether lines of before this hided are still to be read.
    pub fn has_old(&self) -> bool {
        self.unread.is_some()
    }

    /// Hears the agent from here on, on a thread of its own.
    pub fn follow(&mut self, sink: Sink) -> std::io::Result<()> {
        if let Some((stream, _)) = self.unread.take() {
            self.reader = Some(self.connection.follow(stream, sink)?);
        }
        Ok(())
    }

    pub fn connection(&self) -> &Arc<Connection> {
        &self.connection
    }

    /// The process the capability is bound to: it runs as long as the tree.
    pub fn pid(&self) -> u32 {
        self.program.pid
    }

    pub fn started(&self) -> u64 {
        self.program.started
    }

    pub fn room(&self) -> &str {
        &self.room
    }

    /// Replaces what the next hided is told of the room.
    pub fn note(&self, note: &str) -> Result<(), String> {
        self.rooms.note(&self.room, note)
    }

    pub fn measure(&self) -> std::io::Result<TreeMeasure> {
        process::measure_tree(self.program.pid)
    }

    /// Ends the tree and its room, and answers the last line of the agent's
    /// error output. An end the system could not confirm is the error; the
    /// room's record then stays, and the next agent of the same session waits
    /// for it.
    pub fn end(mut self) -> Result<String, String> {
        self.finish()
    }

    /// Lets the agent go on in its room, for the hided that comes next.
    pub fn leave(mut self) {
        self.let_go = true;
        self.hear_no_more();
    }

    fn hear_no_more(&mut self) {
        self.shutdown.shutdown();
        self.unread = None;
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }

    fn finish(&mut self) -> Result<String, String> {
        self.let_go = true;
        self.hear_no_more();
        self.rooms.end(&self.room)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if !self.let_go {
            // Nobody is left to tell; the next start finds the room.
            let _ = self.finish();
        }
    }
}

/// A variable kept by name, for a test to check what the child sees.
#[doc(hidden)]
pub fn keeps(name: &str) -> bool {
    kept(&OsString::from(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_s_identity_and_hide_s_own_variables_do_not_reach_the_desk_process() {
        for name in [
            "HERDR_PANE_ID",
            "HERDR_SOCKET_PATH",
            "HIDE_CAP_REF",
            "CLAUDECODE",
        ] {
            assert!(!keeps(name), "{name}");
        }
        for name in ["HOME", "PATH", "SHELL", "LANG", "HTTPS_PROXY"] {
            if cfg!(windows) && ["HOME", "SHELL"].contains(&name) {
                continue;
            }
            assert!(keeps(name), "{name}");
        }
    }

    /// What Desk sets replaces what is kept of hided's, under one name.
    #[test]
    fn what_desk_sets_goes_over_what_is_kept() {
        let set = |name: &str, value: &str| (OsString::from(name), OsString::from(value));
        let whole = environment(&[
            set("PATH", "first"),
            set("PATH", "desk"),
            set("HIDE_CAP_REF", "r"),
        ]);
        let of = |name: &str| -> Vec<&OsString> {
            let named = whole
                .iter()
                .filter(|(held, _)| same_name(held, OsStr::new(name)));
            named.map(|(_, value)| value).collect()
        };
        assert_eq!(of("PATH"), ["desk"]);
        assert_eq!(of("HIDE_CAP_REF"), ["r"]);
    }
}
