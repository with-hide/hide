//! A state folder's bot rooms: starting one, finding the ones that live
//! after hided ended and started again, taking one over and ending it
//! (docs/adr/0073).
//!
//! A room is the holder program in its second mode, keeping a bot's agent and
//! the lines of its turn (`hide_holder_protocol::room`), so it starts from the
//! same version folders as a pane's holder does. It is no pane: its files are
//! in a folder of their own (`layout::bot_rooms`), nothing here reads or
//! writes a pane's record, and [`super::Panes::live`] never counts one.
//!
//! One hided owns a state folder and its rooms, and a room's id is made here
//! and never given twice, so no two starts meet on one record and none needs
//! a lock. Whether a room lives is asked of one fact, the lock its listener
//! holds from before its program starts until the program has ended and the
//! record says why, or the system ended the process; a reboot, a copy of the
//! state folder and a pid used again all read as gone from it. A room's program ends with the room, so nothing here ends a
//! process whose room is gone; it only waits for that end.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hide_holder_protocol::record::{Identity, Liveness, now_unix_ms};
use hide_holder_protocol::room::{
    self, FromRoom, RECORD_FORMAT, RoomRecord, ToRoom, Welcome, read_from_room, write_to_room,
};
use hide_holder_protocol::{CloseReason, FrameError, OpenError, PROTOCOL_VERSION};
use hide_platform::ipc::{LocalStream, listener_lives, remove_leftover};
use hide_platform::process::ResidentCommand;
use serde_json::json;

use super::{
    ANSWER_FOR_ITSELF, Asked, CLOSE_LIMIT, HOLDER_CAP, LEFTOVER_LIMIT, LOCK_RELEASE, Report,
    START_LIMIT, Sink, asked_to_end, dropped_connection, emit, end_holder_tree, first_line,
    identity_said, millis, owner_of, start_reporting, this_boot, wait_gone,
};
use crate::{holders, layout};

/// The most rooms a state folder keeps, as many as it keeps panes. A room
/// that is over and not yet [ended](Rooms::end) counts, and the oldest of
/// those goes to make place; a start past that many living rooms is refused.
pub const ROOM_CAP: usize = HOLDER_CAP;

/// The most logs kept of rooms that are gone, for a failure's diagnosis; the
/// oldest go first. A log never holds what was said.
const LOGS_KEPT: usize = 32;

/// How long taking a room over may take: a room whose earlier connection
/// takes nothing gives it 2 s first.
const OPEN_LIMIT: Duration = Duration::from_secs(10);

/// What a room is started with.
#[derive(Clone, Debug)]
pub struct RoomRequest {
    pub program: Vec<OsString>,
    pub cwd: PathBuf,
    /// The program's whole environment: nothing of the starter's own reaches
    /// the room or its program beside it.
    pub env: Vec<(OsString, OsString)>,
    /// What the starter wants back when it finds the room again
    /// ([`RoomRecord::note`]), kept in a file only this account reads and never
    /// on a command line.
    pub note: String,
}

/// A room found by its record.
#[derive(Clone, Debug)]
pub struct Found {
    pub record: RoomRecord,
    /// It runs and can be taken over. One that does not is over:
    /// [`RoomRecord::end`] says why, or that it was killed outright or the
    /// machine restarted when it says nothing. Its lines are gone; its record
    /// stays until [`Rooms::end`], whose answer says that its program is gone
    /// too, which a next agent on the same session waits for.
    pub lives: bool,
}

/// A state folder's bot rooms.
pub struct Rooms {
    home: PathBuf,
    state_dir: PathBuf,
    owner: String,
    sink: Sink,
    names: holders::VersionNames,
}

impl Rooms {
    /// The rooms of `state_dir`, whose holders run from version folders under
    /// `home`. Makes the rooms' folder.
    pub fn open(home: &Path, state_dir: &Path, sink: Sink) -> Result<Self, String> {
        let rooms = layout::bot_rooms(state_dir);
        hide_platform::fs::private::create_dir_all(&rooms)
            .map_err(|error| format!("{} could not be made: {error}", rooms.display()))?;
        Ok(Self {
            home: home.to_owned(),
            state_dir: state_dir.to_owned(),
            owner: owner_here(state_dir)?,
            sink,
            names: holders::VersionNames::default(),
        })
    }

    fn emit(&self, event: &str, fields: serde_json::Value) {
        emit(self.sink, &self.state_dir, event, fields);
    }

    fn socket(&self, room: &str) -> PathBuf {
        layout::bot_room_socket(&self.state_dir, room)
    }

    /// Starts a room from `source`'s version folder and answers its record,
    /// which names the room and its program. A start that fails leaves
    /// nothing running and only its log.
    pub fn start(
        &self,
        request: &RoomRequest,
        source: &holders::Source,
    ) -> Result<RoomRecord, String> {
        let begun = Instant::now();
        self.make_place()?;
        let reservation = holders::prepare(&self.home, PROTOCOL_VERSION, source, &self.names)?;
        if let Some(said) = identity_said(&reservation) {
            self.emit("pane_holder.identity", said);
        }
        let room = new_id()?;
        let record = RoomRecord {
            format: RECORD_FORMAT,
            room: room.clone(),
            owner: self.owner.clone(),
            started_at_unix_ms: now_unix_ms(),
            holder: None,
            program: None,
            note: request.note.clone(),
            end: None,
        };
        let path = layout::bot_room_record(&self.state_dir, &room);
        room::write_record(&path, &record)
            .map_err(|error| format!("the room's record could not be written: {error}"))?;
        let started = self.start_holder(&room, request, &reservation);
        match &started {
            Ok(started) => self.emit(
                "bot_room.started",
                json!({
                    "room": room,
                    "holder": started.holder.map(|holder| holder.pid),
                    "took_ms": millis(begun.elapsed()),
                }),
            ),
            Err(reason) => {
                self.emit(
                    "bot_room.start_failed",
                    json!({ "room": room, "reason": reason }),
                );
                self.remove_files(&room);
            }
        }
        started
    }

    /// Runs the holder in its room mode until it says how its start went, and
    /// answers the record it wrote; one that is not ready is gone when this
    /// answers.
    fn start_holder(
        &self,
        room: &str,
        request: &RoomRequest,
        reservation: &holders::Reservation,
    ) -> Result<RoomRecord, String> {
        let mut command = ResidentCommand::new(&reservation.program);
        command.current_dir(&reservation.dir);
        // First, as in a pane's start: the holder reads it before the rest.
        if reservation.as_app {
            command.arg(ANSWER_FOR_ITSELF);
        }
        command
            .arg("--socket")
            .arg(self.socket(room))
            .arg("--cwd")
            .arg(&request.cwd)
            .arg("--log")
            .arg(layout::bot_room_log(&self.state_dir, room))
            .arg("--id")
            .arg(room)
            .arg("--record")
            .arg(layout::bot_room_record(&self.state_dir, room))
            .arg("--lines")
            .arg(layout::bot_room_lines(&self.state_dir, room))
            .arg("--")
            .args(&request.program);
        for (name, _) in std::env::vars_os() {
            command.env_remove(name);
        }
        for (name, value) in &request.env {
            command.env(name, value);
        }
        let (resident, reader) = start_reporting(&command, &reservation.program)?;
        let holder = Identity::of(resident.pid);
        let reason = match first_line(reader, START_LIMIT) {
            Report::Line(line) if line.starts_with("ready ") => {
                match room::read_record(&layout::bot_room_record(&self.state_dir, room)) {
                    Ok(Some(started)) if started.holder.is_some() => return Ok(started),
                    other => format!("the room is ready and its record reads {other:?}"),
                }
            }
            Report::Line(line) => line.strip_prefix("failed ").unwrap_or(&line).to_owned(),
            Report::Closed => "the room ended before it said it was ready or why".to_owned(),
            Report::Unreadable(error) => format!("the room's report could not be read: {error}"),
            Report::Silent => format!("the room said nothing within {} s", START_LIMIT.as_secs()),
        };
        // One that said why, or said nothing more, ends by itself; one that
        // still runs is ended here, since nothing will name it.
        if let Some(holder) = holder {
            wait_gone(|| holder.judge(), LEFTOVER_LIMIT);
            if let Err(left) = end_holder_tree(holder, &self.socket(room)) {
                return Err(format!("{reason}; {left:?} of it may still run"));
            }
        }
        Err(reason)
    }

    /// Makes place for one more room ([`ROOM_CAP`]).
    fn make_place(&self) -> Result<(), String> {
        let found = self.find()?;
        let past = (found.len() + 1).saturating_sub(ROOM_CAP);
        let mut over = found.iter().filter(|found| !found.lives);
        for _ in 0..past {
            let Some(oldest) = over.next() else {
                return Err(format!(
                    "{} rooms run in this state folder, the most it keeps ({ROOM_CAP})",
                    found.len()
                ));
            };
            self.emit(
                "bot_room.over_dropped",
                json!({ "room": oldest.record.room }),
            );
            self.remove_files(&oldest.record.room);
        }
        Ok(())
    }

    /// Every room of the state folder, the oldest first: the ones that live
    /// and the ones that are over and not yet [ended](Self::end). What was
    /// said in a room that is over is removed here, as is whatever a room left
    /// without a record. A start under way is not among them.
    pub fn find(&self) -> Result<Vec<Found>, String> {
        let mut found = Vec::new();
        for room in self.recorded()? {
            let read = || room::read_record(&layout::bot_room_record(&self.state_dir, &room));
            let mut record = read();
            match &record {
                Ok(None) => continue,
                // A room writes itself in once it listens, so only a record
                // that already named it says that one not listening is over.
                Ok(Some(record)) if record.holder.is_none() => {
                    let age = now_unix_ms().saturating_sub(record.started_at_unix_ms);
                    if Duration::from_millis(age) < START_LIMIT {
                        continue;
                    }
                }
                _ => {}
            }
            let lives = self.lives(&room);
            if !lives {
                // For why it ended, which it wrote before it was seen gone.
                record = read();
            }
            let record = match record {
                Ok(Some(record)) => record,
                Ok(None) => continue,
                Err(error) => {
                    // A room of a newer build that lives is that build's.
                    self.emit(
                        "bot_room.record_unreadable",
                        json!({ "room": room, "lives": lives, "error": error.to_string() }),
                    );
                    if !lives {
                        self.remove_files(&room);
                    }
                    continue;
                }
            };
            if !lives {
                self.settle_over(&record);
            }
            found.push(Found { record, lives });
        }
        found.sort_by(|left, right| {
            let key = |found: &Found| (found.record.started_at_unix_ms, found.record.room.clone());
            key(left).cmp(&key(right))
        });
        self.sweep();
        Ok(found)
    }

    /// Takes the room over: the connection that held it is closed, and this
    /// one is sent every line kept `from` a number on, or from the turn's
    /// start, and the live ones after them ([`Welcome`]). Read it with
    /// [`read_from_room`] and write it with [`write_to_room`]. A room that is
    /// ending by itself refuses it, and is found over a moment later.
    ///
    /// Read the stream with no timeout, as it comes: Windows reads one with a
    /// timeout by looking again every millisecond or two, which each line of
    /// the live talk would wait for. A room that ends closes the stream.
    pub fn connect(
        &self,
        room: &str,
        from: Option<u64>,
    ) -> Result<(LocalStream, Welcome), OpenError> {
        room::open(&self.socket(room), from, Instant::now() + OPEN_LIMIT)
    }

    /// Replaces what the starter wants back of a room that runs
    /// ([`RoomRequest::note`]): only the hided that holds it changes its note,
    /// and the room writes its record only as it starts and as it ends.
    pub fn note(&self, room: &str, note: &str) -> Result<(), String> {
        let path = layout::bot_room_record(&self.state_dir, room);
        let record = room::read_record(&path)
            .map_err(|error| format!("the room's record could not be read: {error}"))?
            .ok_or("the room has no record any more")?;
        let note = note.to_owned();
        room::write_record(&path, &RoomRecord { note, ..record })
            .map_err(|error| format!("the room's record could not be written: {error}"))
    }

    /// Ends the room, its program and everything that started, if it lives,
    /// and removes what is left of it. A room that is gone already answers the
    /// same, so asking again converges. Answers the last line of the program's
    /// error output, empty when it has none or the room was gone. An error
    /// names what still runs, and the room's record stays for the next ask.
    pub fn end(&self, room: &str) -> Result<String, String> {
        let path = layout::bot_room_record(&self.state_dir, room);
        // Read first: a room asked to end removes it.
        let record = room::read_record(&path).ok().flatten();
        let mut said = String::new();
        if self.lives(room) {
            let asked = self.ask_to_end(room);
            let deadline = Instant::now() + CLOSE_LIMIT;
            while asked.is_ok() && self.lives(room) && Instant::now() < deadline {
                std::thread::park_timeout(Duration::from_millis(5));
            }
            if self.lives(room) {
                let why = asked.err().unwrap_or_else(|| "it did not end".to_owned());
                let holder = record.as_ref().and_then(|record| record.holder);
                let left = holder.map_or(Err(Vec::new()), |holder| {
                    end_holder_tree(holder, &self.socket(room))
                });
                self.emit(
                    "bot_room.ended_by_pids",
                    json!({ "room": room, "why": why, "left": left.as_ref().err() }),
                );
                if let Err(left) = left {
                    return Err(format!(
                        "the room could not be ended ({why}): {left:?} runs"
                    ));
                }
            } else {
                said = asked.unwrap_or_default();
            }
        }
        if let Some(record) = &record
            && self.program_left(record)
        {
            return Err("the room is over and its program may still run".to_owned());
        }
        self.remove_files(room);
        self.emit("bot_room.ended", json!({ "room": room }));
        Ok(said)
    }

    /// Asks the room to end until it says it did, and answers the last line of
    /// its program's error output.
    fn ask_to_end(&self, room: &str) -> Result<String, String> {
        let socket = self.socket(room);
        let deadline = Instant::now() + CLOSE_LIMIT;
        loop {
            let (mut stream, _) = match room::open(&socket, None, deadline) {
                Ok(opened) => opened,
                // Ending already, by itself or for another ask: it is gone
                // once it has ended its program.
                Err(OpenError::Refused(closed))
                    if matches!(
                        closed.reason,
                        CloseReason::Terminated | CloseReason::HolderFailed
                    ) =>
                {
                    return Ok(String::new());
                }
                Err(error) => return Err(error.to_string()),
            };
            stream.set_deadline(deadline);
            let mut said = String::new();
            let answer = match write_to_room(&mut stream, &ToRoom::End) {
                Ok(()) => loop {
                    match read_from_room(&mut stream) {
                        Ok(FromRoom::Closed(closed)) => {
                            said = closed.detail;
                            break asked_to_end(closed.reason);
                        }
                        Ok(_) => {}
                        Err(error) => break dropped_connection(error),
                    }
                },
                Err(error) => dropped_connection(FrameError::Io(error)),
            };
            match answer {
                Asked::Ended(_) => return Ok(said),
                Asked::Again(_) if self.lives(room) && Instant::now() < deadline => {}
                Asked::Again(why) | Asked::Refused(why) => return Err(why),
            }
        }
    }

    /// Whether the room's process lives. A lock that cannot be asked may be
    /// held, so it is never read as gone.
    fn lives(&self, room: &str) -> bool {
        listener_lives(&self.socket(room)).unwrap_or_else(|error| {
            self.emit(
                "bot_room.unconfirmed",
                json!({ "room": room, "error": error.to_string() }),
            );
            true
        })
    }

    /// A room found gone that did not end by itself, which its lines still
    /// being there says: waits for its program to be gone too, which its
    /// supervisor or its job is ending, and removes what was said in it.
    fn settle_over(&self, record: &RoomRecord) {
        if !layout::bot_room_lines(&self.state_dir, &record.room).exists() {
            return;
        }
        let left = self.program_left(record);
        self.remove_said(&record.room);
        self.emit(
            "bot_room.over",
            json!({
                "room": record.room,
                "reason": record.end.as_ref().map(|end| &end.reason),
                "detail": record.end.as_ref().map(|end| &end.detail),
                "program_left": left,
            }),
        );
    }

    /// Whether the program of a room that is gone still runs once its end had
    /// its time. A record of another boot or folder names no process here.
    fn program_left(&self, record: &RoomRecord) -> bool {
        let Some(program) = record.program.filter(|_| record.owner == self.owner) else {
            return false;
        };
        wait_gone(|| program.judge(), LEFTOVER_LIMIT);
        program.judge() != Liveness::Gone
    }

    /// Removes the room's lines and the socket a killed room left.
    fn remove_said(&self, room: &str) {
        self.remove(&layout::bot_room_lines(&self.state_dir, room));
        let _ = remove_leftover(&self.socket(room), LOCK_RELEASE);
    }

    /// Removes everything of the room but its log.
    fn remove_files(&self, room: &str) {
        self.remove_said(room);
        self.remove(&layout::bot_room_record(&self.state_dir, room));
    }

    fn remove(&self, path: &Path) {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => self.emit(
                "bot_room.file_left",
                json!({
                    "file": path.file_name().map(|name| name.to_string_lossy()),
                    "error": error.to_string(),
                }),
            ),
            _ => {}
        }
    }

    /// The rooms a record names.
    fn recorded(&self) -> Result<Vec<String>, String> {
        let names = self.names_in_folder()?;
        Ok(names
            .iter()
            .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
            .collect())
    }

    fn names_in_folder(&self) -> Result<Vec<String>, String> {
        let folder = layout::bot_rooms(&self.state_dir);
        std::fs::read_dir(&folder)
            .and_then(|entries| {
                entries
                    .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
                    .collect()
            })
            .map_err(|error| format!("{} could not be listed: {error}", folder.display()))
    }

    /// Removes the lines no record names, which nobody can hear again, and
    /// all but the newest [`LOGS_KEPT`] logs no record names. A room's record
    /// is written before anything else of it, so neither is a start's.
    fn sweep(&self) {
        let Ok(names) = self.names_in_folder() else {
            return;
        };
        let folder = layout::bot_rooms(&self.state_dir);
        let recorded = |room: &str| layout::bot_room_record(&self.state_dir, room).exists();
        let mut logs = Vec::new();
        for name in names {
            let Some((room, kind)) = name.split_once('.') else {
                continue;
            };
            if !matches!(kind, "lines" | "log" | "log.1") || recorded(room) {
                continue;
            }
            let path = folder.join(&name);
            if kind == "lines" {
                self.remove(&path);
            } else {
                let written = path.metadata().and_then(|metadata| metadata.modified());
                logs.push((written.ok(), path));
            }
        }
        logs.sort();
        let past = logs.len().saturating_sub(LOGS_KEPT);
        for (_, path) in &logs[..past] {
            self.remove(path);
        }
    }
}

/// Whether the process `pid` that started at `started` is a room of
/// `state_dir`, by the records of its rooms. A record that cannot be read is
/// an error: the process may be its room.
pub fn is_room(state_dir: &Path, pid: u32, started: u64) -> std::io::Result<bool> {
    let entries = match std::fs::read_dir(layout::bot_rooms(state_dir)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let process = Identity { pid, started };
    for entry in entries {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
            && room::read_record(&path)?.is_some_and(|record| record.holder == Some(process))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What a record of a room started here now names as its owner: the state
/// folder's identity and this boot, where the system names one.
fn owner_here(state_dir: &Path) -> Result<String, String> {
    let folder = owner_of(state_dir)?;
    Ok(match this_boot()? {
        Some(boot) => format!("{folder}@{boot}"),
        None => folder,
    })
}

/// A room's id: 16 hex digits no other room has, so a file name on every
/// system and a short socket path.
fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| format!("the room could not be named: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_holder_protocol::room::{END_QUIET, RoomEnd};
    use hide_platform::ipc::LocalListener;
    use std::sync::{Mutex, PoisonError};

    static EVENTS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

    fn sink(event: serde_json::Value) {
        EVENTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }

    struct Folder {
        _home: tempfile::TempDir,
        state: PathBuf,
        rooms: Rooms,
    }

    impl Folder {
        fn new() -> Self {
            let home = crate::short_tempdir();
            let state = home.path().join("s");
            let rooms = Rooms::open(home.path(), &state, sink).unwrap();
            Self {
                _home: home,
                state,
                rooms,
            }
        }

        fn events(&self, name: &str) -> usize {
            EVENTS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .filter(|event| event["state_dir"] == json!(self.state) && event["event"] == name)
                .count()
        }

        /// A room's record as a room that ran leaves it, and its lines.
        fn recorded(&self, room: &str, at: u64) -> RoomRecord {
            let record = RoomRecord {
                format: RECORD_FORMAT,
                room: room.to_owned(),
                owner: self.rooms.owner.clone(),
                started_at_unix_ms: at,
                holder: Some(Identity { pid: 1, started: 2 }),
                program: None,
                note: format!("note of {room}"),
                end: None,
            };
            self.write(&record);
            record
        }

        fn write(&self, record: &RoomRecord) {
            let path = layout::bot_room_record(&self.state, &record.room);
            room::write_record(&path, record).unwrap();
            std::fs::write(
                layout::bot_room_lines(&self.state, &record.room),
                b"said here",
            )
            .unwrap();
        }

        fn found(&self) -> Vec<(String, bool)> {
            let found = self.rooms.find().unwrap();
            found
                .into_iter()
                .map(|found| (found.record.room, found.lives))
                .collect()
        }

        fn files(&self) -> Vec<String> {
            let mut names = self.rooms.names_in_folder().unwrap();
            names.sort();
            names
        }
    }

    /// The listener's lock decides, not the record: a room whose process is
    /// gone, whatever ended it, is over, what was said in it is removed at
    /// once, and its record stays with why until it is ended.
    #[test]
    fn a_room_that_is_gone_is_found_over_with_why_and_without_what_was_said() {
        let folder = Folder::new();
        let listener = LocalListener::bind(&layout::bot_room_socket(&folder.state, "a")).unwrap();
        folder.recorded("a", 1);
        folder.recorded("b", 2);
        let quiet = RoomEnd {
            reason: END_QUIET.to_owned(),
            detail: "nobody came".to_owned(),
        };
        folder.write(&RoomRecord {
            end: Some(quiet.clone()),
            ..folder.recorded("c", 3)
        });

        let found = folder.rooms.find().unwrap();
        let seen: Vec<_> = found
            .iter()
            .map(|found| (&*found.record.room, found.lives, found.record.end.clone()))
            .collect();
        assert_eq!(
            seen,
            [
                ("a", true, None),
                ("b", false, None),
                ("c", false, Some(quiet))
            ]
        );
        assert_eq!(found[2].record.note, "note of c");
        let lines = |room: &str| layout::bot_room_lines(&folder.state, room).exists();
        assert_eq!((lines("a"), lines("b"), lines("c")), (true, false, false));

        // Ending one that is gone removes the rest of it, once or twice.
        folder.rooms.end("b").unwrap();
        folder.rooms.end("b").unwrap();
        assert_eq!(folder.found(), [("a".into(), true), ("c".into(), false)]);
        drop(listener);
        assert_eq!(folder.found(), [("a".into(), false), ("c".into(), false)]);
        // Each is told in the log once, however often it is found.
        assert_eq!(folder.events("bot_room.over"), 3);
    }

    /// After a reboot, when macOS may number the folder's volume anew, a
    /// room's record still says whose work was cut, and the process now at
    /// its program's pid is neither waited for nor taken for it.
    #[test]
    fn a_room_of_an_earlier_boot_is_found_over_and_its_pids_name_nothing() {
        let folder = Folder::new();
        let this_test = Identity::of(std::process::id());
        folder.write(&RoomRecord {
            owner: "1000012:12a9ed47@an-earlier-boot".to_owned(),
            program: this_test,
            ..folder.recorded("cut", 1)
        });
        let begun = Instant::now();
        let found = folder.rooms.find().unwrap();
        assert_eq!(found.len(), 1);
        assert!(!found[0].lives);
        assert_eq!(found[0].record.note, "note of cut");
        assert!(!layout::bot_room_lines(&folder.state, "cut").exists());
        folder.rooms.end("cut").unwrap();
        assert_eq!(folder.found(), []);
        assert!(begun.elapsed() < LEFTOVER_LIMIT, "it waited for this test");
    }

    /// The program of a room of this boot that still runs is not called gone:
    /// the room is not ended until it is.
    #[test]
    fn a_room_whose_program_still_runs_is_not_ended() {
        let folder = Folder::new();
        folder.write(&RoomRecord {
            program: Identity::of(std::process::id()),
            ..folder.recorded("left", 1)
        });
        assert!(folder.rooms.end("left").is_err());
        assert_eq!(folder.found(), [("left".into(), false)]);
    }

    /// A room that is ending by itself refuses the ask to end. It is waited
    /// for, not ended by its pids, and nothing of it is left after.
    #[test]
    fn a_room_that_is_ending_already_is_waited_for_and_not_killed() {
        for reason in [CloseReason::Terminated, CloseReason::HolderFailed] {
            let folder = Folder::new();
            let listener =
                LocalListener::bind(&layout::bot_room_socket(&folder.state, "ending")).unwrap();
            folder.recorded("ending", 1);
            let room = std::thread::spawn(move || {
                let mut stream = listener.accept().unwrap();
                room::read_hello(&mut stream).unwrap();
                let refusal = room::closed(reason, "the room is ending");
                room::write_from_room(&mut stream, &FromRoom::Closed(refusal)).unwrap();
                // Its caller has the refusal before the room is gone.
                let _ = std::io::Read::read(&mut stream, &mut [0]);
                drop(listener);
            });
            assert_eq!(folder.rooms.end("ending").unwrap(), "");
            room.join().unwrap();
            assert_eq!(folder.events("bot_room.ended_by_pids"), 0, "{reason:?}");
            assert_eq!(folder.found(), []);
        }
    }

    /// A record cut off or of another format, and lines without a record,
    /// say nothing to anyone. Each goes, unless a room lives behind it.
    #[test]
    fn what_cannot_be_read_is_removed_unless_a_room_lives_there() {
        let folder = Folder::new();
        let path = |room: &str| layout::bot_room_record(&folder.state, room);
        std::fs::write(path("cut"), b"{\"format\":1").unwrap();
        std::fs::write(path("newer"), b"{\"format\":9}").unwrap();
        std::fs::write(path("newer-lives"), b"{\"format\":9}").unwrap();
        let _lives =
            LocalListener::bind(&layout::bot_room_socket(&folder.state, "newer-lives")).unwrap();
        std::fs::write(layout::bot_room_lines(&folder.state, "stray"), b"said").unwrap();

        assert_eq!(folder.found(), []);
        let mut left = folder.files();
        left.retain(|name| name.ends_with(".json") || name.ends_with(".lines"));
        assert_eq!(left, ["newer-lives.json"]);
        assert_eq!(folder.events("bot_room.record_unreadable"), 3);
    }

    /// A start under way has a record and no process in it yet. It is neither
    /// shown nor removed until its bound passed, as a start cut short is.
    #[test]
    fn a_start_under_way_is_left_alone_until_its_bound_passed() {
        let folder = Folder::new();
        let now = now_unix_ms();
        folder.write(&RoomRecord {
            holder: None,
            ..folder.recorded("starting", now)
        });
        folder.write(&RoomRecord {
            holder: None,
            ..folder.recorded("cut-short", now - 2 * START_LIMIT.as_millis() as u64)
        });
        assert_eq!(folder.found(), [("cut-short".into(), false)]);
        assert!(layout::bot_room_lines(&folder.state, "starting").exists());
    }

    /// At the cap the oldest rooms that are over go, never one that lives.
    #[test]
    fn at_the_cap_the_oldest_room_that_is_over_makes_place_and_a_living_one_never_does() {
        let folder = Folder::new();
        let _lives = LocalListener::bind(&layout::bot_room_socket(&folder.state, "r0")).unwrap();
        for at in 0..ROOM_CAP {
            folder.recorded(&format!("r{at}"), at as u64);
        }
        folder.rooms.make_place().unwrap();
        let found = folder.found();
        assert_eq!(found.len(), ROOM_CAP - 1);
        assert_eq!(found[0], ("r0".into(), true));
        assert_eq!(
            found[1],
            ("r2".into(), false),
            "the oldest that is over went"
        );
        assert_eq!(folder.events("bot_room.over_dropped"), 1);
    }

    #[test]
    fn only_the_newest_logs_of_rooms_that_are_gone_are_kept() {
        let folder = Folder::new();
        folder.recorded("kept", 1);
        std::fs::write(layout::bot_room_log(&folder.state, "kept"), b"").unwrap();
        let begun = std::time::SystemTime::now() - Duration::from_secs(1000);
        for at in 0..LOGS_KEPT + 3 {
            let path = layout::bot_room_log(&folder.state, &format!("r{at:02}"));
            let file = std::fs::File::create(&path).unwrap();
            file.set_modified(begun + Duration::from_secs(at as u64))
                .unwrap();
        }
        folder.rooms.find().unwrap();
        let mut logs = folder.files();
        logs.retain(|name| name.ends_with(".log"));
        assert_eq!(logs.len(), LOGS_KEPT + 1);
        assert_eq!(logs[0], "kept.log");
        assert_eq!(logs[1], "r03.log", "the oldest went first");
    }
}
