//! A bot's room: the holder's second mode, which keeps an agent that talks
//! in lines on three plain pipes, and what it and hided said in the turn
//! under way, while hided ends and starts again (docs/adr/0073).
//!
//! Every line, of either direction, is put in one file ([`crate::kept`])
//! under one lock and read from there by whoever it is for: the thread that
//! writes the program's input and the one that writes the connection each
//! follow the file with a place of their own ([`Talk`]). A line is therefore
//! in the file before anyone hears it, a connection that asks for an old
//! line and one that follows the live talk are the same reader, and nothing
//! waits in memory. The room reads no line's meaning.
//!
//! The run thread owns the program and decides which connection holds the
//! room and when the room ends; the others are the program's output, input
//! and error output, the listener with a short thread for each opening
//! connection, and the holding connection's reader and writer.
//!
//! The program runs as [`OwnedChild::spawn_tied`] starts it, as it did under
//! hided: its whole tree ends with the room however the room ends, killed
//! outright included.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{ChildStdin, ChildStdout, Command, ExitCode, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hide_holder_protocol::record::Identity;
use hide_holder_protocol::room::{
    self, FromRoom, MAX_LINE, RoomEnd, RoomRecord, Side, ToRoom, VERSION, Welcome, agree, closed,
    read_hello, read_to_room, write_from_room,
};
use hide_holder_protocol::{CloseReason, Closed, FrameError, HELLO_LIMIT};
use hide_platform::ipc::{ListenerCloser, LocalListener, LocalStream, ShutdownHandle};
use hide_platform::process::OwnedChild;
use serde_json::json;

use crate::kept::{Kept, Place};
use crate::log::Log;
use crate::opening::{self, Opening, OpeningSlot, first_message, refuse};
use crate::{Config, spawn_named};

/// The most bytes of lines a room keeps on disk. It counts the lines of the
/// turn under way hided has not taken yet. At it:
///
/// - With no connection the room reads no more of the program's output until
///   a hided comes and takes lines, so the program waits at its next write
///   and nothing it said is lost.
/// - With a connection the oldest lines that connection was sent go first, so
///   a hided that keeps up never holds the program back however long its turn
///   is; a later connection is told that the turn's start is gone
///   ([`Welcome::from`]). One that does not read holds the program back, as a
///   full pipe did.
const LINES_CAP: u64 = 256 * 1024 * 1024;

/// How long a room lives that nobody holds and whose program says nothing.
/// Nobody may ever come for it, Hide having been removed, and a room cannot
/// tell that from a long wait. A program that still says something is at
/// work and is never cut; one silent for this long is over, waiting at a
/// question nobody will answer, or held at [`LINES_CAP`], since no agent runs
/// a command for a day without a word on its connection. The room's record
/// then says so ([`room::END_QUIET`]), for a hided that comes after all to ask
/// the person about the work.
const QUIET_LIMIT: Duration = Duration::from_secs(24 * 60 * 60);

/// How often a room nobody holds looks whether its program said something.
/// The looks are counted rather than the clock read, so a machine that slept
/// through days wakes with the room as quiet as it was.
const QUIET_LOOK: Duration = Duration::from_secs(60 * 60);

/// Windows: how often the room looks whether its program has exited. A
/// process the program left keeps its output open there, so the output's end
/// does not come; on Unix the program's supervisor ends what it left as it
/// exits, and the output with it.
const EXIT_LOOK: Duration = Duration::from_secs(1);

/// How long a program whose pipes closed is given to exit by itself, so its
/// exit code is told, and its last error output to arrive.
const EXIT_GRACE: Duration = Duration::from_secs(1);

/// How long a closing connection is given to take what is being written to
/// it, and then its last message.
const FLUSH_LIMIT: Duration = Duration::from_secs(2);

/// How long the connections still opening are given as the room ends.
const OPENING_LIMIT: Duration = Duration::from_secs(5);

/// The error output kept for the program's end, and how much of its last
/// line is told.
const ERRORS_KEPT: usize = 16 * 1024;
const ERROR_LINE_CHARS: usize = 400;

/// A line buffer larger than this is not kept for the next line.
const BUFFER_KEPT: usize = 1024 * 1024;

/// Debug builds only: a room started with one of these set keeps that many
/// bytes of lines, or is over after that many quiet milliseconds, so a test
/// reaches the bound. A release room never reads them, and the program never
/// gets them.
const TEST_LINES_CAP: &str = "HIDE_HOLDER_TEST_ROOM_LINES_CAP";
const TEST_QUIET_MS: &str = "HIDE_HOLDER_TEST_ROOM_QUIET_MS";

fn for_a_test(name: &str) -> Option<u64> {
    let value = std::env::var(name)
        .ok()
        .filter(|_| cfg!(debug_assertions))?;
    value.parse().ok()
}

/// The files of a room beside its socket and log.
#[derive(Clone)]
pub struct Files {
    pub record: PathBuf,
    pub lines: PathBuf,
}

/// What was said, and how far each side has heard it.
struct Talk {
    kept: Kept,
    /// The newest line hided said it took. Nothing before it is kept once
    /// the program and the connection are past it.
    taken: u64,
    /// The next line to look at for the program's input: every line hided
    /// sent before it is written.
    input: Place,
    holding: Option<Holding>,
    /// Set once the program is over and every line it wrote is kept.
    over: Option<Closed>,
}

/// The connection that holds the room, and the next line it is sent.
struct Holding {
    generation: u64,
    next: Place,
    /// It was told the program is over.
    told: bool,
}

impl Talk {
    fn new(kept: Kept) -> Self {
        Self {
            input: kept.end(),
            kept,
            taken: 0,
            holding: None,
            over: None,
        }
    }

    fn holds(&self, generation: u64) -> bool {
        self.holding
            .as_ref()
            .is_some_and(|holding| holding.generation == generation)
    }

    /// The first line someone has yet to hear. With nobody connected that is
    /// a later hided, for every line not taken, which [`Self::make_room`] and
    /// [`Self::let_taken_go`] each see to.
    fn unheard(&self) -> Place {
        self.holding
            .as_ref()
            .map_or(self.input, |holding| holding.next.min(self.input))
    }

    /// Makes room for a line of `length` bytes as [`LINES_CAP`] says, and
    /// answers whether there is.
    fn make_room(&mut self, length: usize) -> io::Result<bool> {
        while !self.kept.fits(length) {
            let oldest = self.kept.start();
            if self.holding.is_none() || oldest >= self.unheard() {
                return Ok(false);
            }
            let after = self.kept.header(oldest)?.1;
            self.kept.let_go(after)?;
        }
        Ok(true)
    }

    /// Lets go of the lines hided took and everyone has heard.
    fn let_taken_go(&mut self) -> io::Result<()> {
        let heard = self.unheard();
        let place = if heard.number <= self.taken + 1 {
            heard
        } else {
            self.kept.place(self.taken + 1)?
        };
        self.kept.let_go(place)
    }

    /// Puts a line that has room.
    fn put(&mut self, side: Side, bytes: &[u8]) -> io::Result<()> {
        let nothing_to_write = self.input == self.kept.end();
        self.kept.push(side, bytes)?;
        if nothing_to_write && side == Side::Program {
            self.input = self.kept.end();
        }
        Ok(())
    }

    /// Moves the input's place to the next line hided sent.
    fn find_input(&mut self) -> io::Result<()> {
        while self.input < self.kept.end() {
            let (side, after) = self.kept.header(self.input)?;
            if side == Side::Hided {
                break;
            }
            self.input = after;
        }
        Ok(())
    }

    /// Gives the room to a connection that asked for the lines `from` a
    /// number on, or from the turn's start.
    fn hold(&mut self, generation: u64, from: Option<u64>) -> io::Result<Welcome> {
        let turn = self.taken + 1;
        let next = self.kept.place(from.unwrap_or(turn))?;
        self.holding = Some(Holding {
            generation,
            next,
            told: false,
        });
        Ok(Welcome {
            version: VERSION,
            generation,
            turn,
            from: next.number,
            next: self.kept.end().number,
        })
    }
}

/// The talk, and who waits for it to move.
struct Shared {
    talk: Mutex<Talk>,
    /// There is something for the connection, or it holds the room no more.
    for_hided: Condvar,
    /// There is a line for the program.
    for_program: Condvar,
    /// There may be room in the file, or no use in waiting for it.
    for_room: Condvar,
    log: Log,
}

impl Shared {
    fn talk(&self) -> MutexGuard<'_, Talk> {
        self.talk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(turn: &Condvar, talk: MutexGuard<'a, Talk>) -> MutexGuard<'a, Talk> {
        turn.wait(talk).unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps a line the program wrote, once there is room.
    fn hear_program(&self, bytes: &[u8]) -> io::Result<()> {
        let mut talk = self.talk();
        let mut waited = false;
        while !talk.make_room(bytes.len())? {
            if !waited {
                waited = true;
                self.log.event(
                    "room.full",
                    &[
                        ("held_bytes", talk.kept.held().into()),
                        ("connected", talk.holding.is_some().into()),
                    ],
                );
            }
            talk = Self::wait(&self.for_room, talk);
        }
        talk.put(Side::Program, bytes)?;
        drop(talk);
        self.for_hided.notify_all();
        if waited {
            self.log.event("room.reads_again", &[]);
        }
        Ok(())
    }

    /// Keeps a line `generation` sent for the program, once there is room.
    /// Answers whether that connection still holds the room. A line for a
    /// program that is over is dropped: the connection is told of the end.
    fn hear_hided(&self, generation: u64, bytes: &[u8]) -> io::Result<bool> {
        let mut talk = self.talk();
        loop {
            if !talk.holds(generation) {
                return Ok(false);
            }
            if talk.over.is_some() {
                return Ok(true);
            }
            if talk.make_room(bytes.len())? {
                break;
            }
            talk = Self::wait(&self.for_room, talk);
        }
        talk.put(Side::Hided, bytes)?;
        drop(talk);
        self.for_program.notify_all();
        self.for_hided.notify_all();
        Ok(true)
    }

    /// `generation` took every line through a number. Answers whether that
    /// connection still holds the room.
    fn taken(&self, generation: u64, through: u64) -> io::Result<bool> {
        let mut talk = self.talk();
        if !talk.holds(generation) {
            return Ok(false);
        }
        let newest = talk.kept.end().number - 1;
        talk.taken = talk.taken.max(through.min(newest));
        talk.let_taken_go()?;
        drop(talk);
        self.for_room.notify_all();
        Ok(true)
    }

    /// The next thing to send `generation`, once there is one; `None` when it
    /// holds the room no more.
    fn next_for(&self, generation: u64) -> io::Result<Option<FromRoom>> {
        let mut guard = self.talk();
        loop {
            let talk = &mut *guard;
            let Some(holding) = &mut talk.holding else {
                return Ok(None);
            };
            if holding.generation != generation {
                return Ok(None);
            }
            if holding.next < talk.kept.end() {
                let (line, after) = talk.kept.read(holding.next)?;
                holding.next = after;
                if talk.kept.start().number <= talk.taken {
                    talk.let_taken_go()?;
                }
                drop(guard);
                self.for_room.notify_all();
                return Ok(Some(FromRoom::Line(line)));
            }
            if let Some(over) = &talk.over
                && !holding.told
            {
                holding.told = true;
                return Ok(Some(FromRoom::Ended(over.clone())));
            }
            guard = Self::wait(&self.for_hided, guard);
        }
    }

    /// The next line for the program and the place after it, once there is
    /// one.
    fn next_input(&self) -> io::Result<(Vec<u8>, Place)> {
        let mut talk = self.talk();
        loop {
            talk.find_input()?;
            let place = talk.input;
            if place < talk.kept.end() {
                let (line, after) = talk.kept.read(place)?;
                return Ok((line.bytes, after));
            }
            talk = Self::wait(&self.for_program, talk);
        }
    }

    /// The program took its input up to `after`.
    fn input_written(&self, after: Place) -> io::Result<()> {
        let mut talk = self.talk();
        talk.input = talk.input.max(after);
        talk.find_input()?;
        talk.let_taken_go()?;
        drop(talk);
        self.for_room.notify_all();
        Ok(())
    }

    /// The program is over: nothing more is written to it, and the holding
    /// connection hears why after the last line.
    fn program_over(&self, over: Closed) -> io::Result<()> {
        let mut talk = self.talk();
        talk.input = talk.kept.end();
        talk.over = Some(over);
        talk.let_taken_go()?;
        drop(talk);
        self.for_hided.notify_all();
        self.for_room.notify_all();
        Ok(())
    }

    /// Nobody holds the room from here on.
    fn let_go(&self) {
        self.talk().holding = None;
        self.for_hided.notify_all();
        self.for_room.notify_all();
    }
}

enum Event {
    /// A connection whose hello was accepted.
    Opened {
        stream: LocalStream,
        from: Option<u64>,
        slot: OpeningSlot,
    },
    /// A connection's stream ended or failed.
    Gone { generation: u64, error: FrameError },
    /// A connection asked for the room's end.
    End { generation: u64 },
    /// The program's output ended, and every line of it is kept; or it wrote
    /// what the room cannot carry, and why.
    OutputEnded {
        refused: Option<(CloseReason, String)>,
    },
    /// The program took no more input.
    InputFailed { error: String },
    /// Nobody came and the program said nothing for [`QUIET_LIMIT`].
    Quiet,
    /// The room cannot keep its lines.
    Failed { error: String },
}

fn unkept(error: &io::Error) -> String {
    format!("the lines could not be kept: {error}")
}

fn failed(error: &io::Error) -> Event {
    Event::Failed {
        error: unkept(error),
    }
}

/// Why the room ends.
enum Finish {
    /// hided asked it to.
    Asked,
    /// [`QUIET_LIMIT`] passed.
    Quiet,
    Failed(String),
}

/// How long nobody held the room and its program said nothing.
struct Quiet {
    limit: Duration,
    passed: Duration,
    /// The number the next line had at the last look.
    next: u64,
}

impl Quiet {
    /// A look after `waited` with nobody there: whether the room is over.
    fn looked(&mut self, waited: Duration, next: u64) -> bool {
        if next == self.next {
            self.passed += waited;
        } else {
            self.next = next;
            self.passed = Duration::ZERO;
        }
        self.passed >= self.limit
    }

    /// Someone is or was there.
    fn broken(&mut self) {
        self.passed = Duration::ZERO;
    }
}

/// The connection that holds the room, as the run thread sees it.
struct Connection {
    generation: u64,
    stream: LocalStream,
    shutdown: ShutdownHandle,
    /// Disconnected once its writer has ended.
    writing: Receiver<()>,
}

/// The program's last error output.
#[derive(Clone, Default)]
struct Errors(Arc<Mutex<Vec<u8>>>);

impl Errors {
    fn read(&self, mut from: impl Read) {
        let mut buffer = [0; 4096];
        while let Ok(count) = from.read(&mut buffer) {
            if count == 0 {
                return;
            }
            let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            kept.extend_from_slice(&buffer[..count]);
            let excess = kept.len().saturating_sub(ERRORS_KEPT);
            kept.drain(..excess);
        }
    }

    fn last_line(&self) -> Option<String> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&kept)
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| line.chars().take(ERROR_LINE_CHARS).collect())
    }
}

pub struct Room {
    log: Log,
    socket: PathBuf,
    files: Files,
    /// Disconnected once the listener's thread has dropped it.
    listening: Receiver<()>,
    closer: ListenerCloser,
    opening: Arc<Opening>,
    /// Set once the room ends: what a connection that opens from then on is
    /// closed with.
    ending: Arc<Mutex<Option<Closed>>>,
    program: OwnedChild,
    shared: Arc<Shared>,
    errors: Errors,
    /// Disconnected once the program's error output has ended.
    reading_errors: Receiver<()>,
    events: Receiver<Event>,
    sender: Sender<Event>,
    current: Option<Connection>,
    generation: u64,
    quiet: Quiet,
    /// How the program ended, once its tree has.
    over: Option<Closed>,
}

impl Room {
    /// Listens at the room's socket, starts the program and writes both into
    /// the room's record. An error leaves nothing running; the starter
    /// removes the files.
    pub fn start(config: &Config, files: Files, log: Log, job: &str) -> Result<Self, String> {
        let mut record = room::read_record(&files.record)
            .map_err(|error| format!("the room's record could not be read: {error}"))?
            .filter(|record| record.holder.is_none())
            .ok_or("the room's record no longer reserves this start")?;
        let cap = for_a_test(TEST_LINES_CAP).unwrap_or(LINES_CAP);
        let limit = for_a_test(TEST_QUIET_MS).map_or(QUIET_LIMIT, Duration::from_millis);
        let lines = hide_platform::fs::private::open_own_file(&files.lines, true)
            .map_err(|error| format!("the room's lines could not be kept: {error}"))?;
        let listener = LocalListener::bind(&config.socket).map_err(|error| {
            format!(
                "{} could not be listened on: {error}",
                config.socket.display()
            )
        })?;
        let closer = listener.closer();
        let mut command = Command::new(&config.program[0]);
        command
            .args(&config.program[1..])
            .current_dir(&config.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // The program gets the environment the room was started with, less
        // what the start itself put there.
        for key in [
            hide_platform::process::LENT_KEY,
            TEST_LINES_CAP,
            TEST_QUIET_MS,
        ]
        .iter()
        .chain(hide_platform::process::OWNER_LAUNCH_KEYS)
        {
            command.env_remove(key);
        }
        let mut program = OwnedChild::spawn_tied(&mut command)
            .map_err(|error| format!("the program could not start: {error}"))?;
        let pid = program.id();
        let (Some(stdin), Some(stdout), Some(stderr)) = (
            program.take_stdin(),
            program.take_stdout(),
            program.take_stderr(),
        ) else {
            return Err("the program started without its pipes".to_owned());
        };
        record.holder = Identity::of(std::process::id());
        record.program = Identity::of(pid);
        room::write_record(&files.record, &record)
            .map_err(|error| format!("the room's record could not be written: {error}"))?;

        let (sender, events) = mpsc::channel();
        let shared = Arc::new(Shared {
            talk: Mutex::new(Talk::new(Kept::new(lines, cap))),
            for_hided: Condvar::new(),
            for_program: Condvar::new(),
            for_room: Condvar::new(),
            log: log.clone(),
        });
        spawn_named("program-output", {
            let shared = shared.clone();
            let sender = sender.clone();
            move || {
                let _ = sender.send(read_output(stdout, &shared));
            }
        });
        spawn_named("program-input", {
            let shared = shared.clone();
            let sender = sender.clone();
            move || {
                let _ = sender.send(write_input(stdin, &shared));
            }
        });
        let errors = Errors::default();
        let reading_errors = spawn_watched("program-errors", {
            let errors = errors.clone();
            move || errors.read(stderr)
        });
        let ending = Arc::new(Mutex::new(None));
        let opening = Arc::new(Opening::default());
        let listening = spawn_watched("listener", {
            let opening = opening.clone();
            let log = log.clone();
            let open = Open {
                sender: sender.clone(),
                ending: ending.clone(),
                log: log.clone(),
            };
            move || {
                opening::serve(&listener, &opening, VERSION, &log, move |stream, slot| {
                    open.open(stream, slot)
                });
                // Dropped here, once the accept has ended: its endpoint goes.
                drop(listener);
            }
        });
        log.event(
            "room.started",
            &[("program", pid.into()), ("job", job.into())],
        );
        Ok(Self {
            log,
            socket: config.socket.clone(),
            files,
            listening,
            closer,
            opening,
            ending,
            program,
            shared,
            errors,
            reading_errors,
            events,
            sender,
            current: None,
            generation: 0,
            quiet: Quiet {
                limit,
                passed: Duration::ZERO,
                next: 1,
            },
            over: None,
        })
    }

    pub fn program(&self) -> u32 {
        self.program.id()
    }

    /// Ends a room whose starter was gone before it heard the room runs:
    /// nobody knows of it.
    pub fn unheard(self) -> ExitCode {
        self.finish(Finish::Failed("its starter is gone".to_owned()))
    }

    /// Serves until the room ends, and answers the holder's exit status.
    pub fn run(mut self) -> ExitCode {
        loop {
            match self.next_event() {
                Event::Opened { stream, from, slot } => {
                    // Taken: no longer opening, before it is welcomed.
                    drop(slot);
                    if let Err(error) = self.take_over(stream, from) {
                        return self.finish(Finish::Failed(unkept(&error)));
                    }
                }
                Event::Gone { generation, error } => self.gone(generation, &error),
                Event::End { generation } => {
                    if self.holds(generation) {
                        return self.finish(Finish::Asked);
                    }
                }
                Event::InputFailed { error } => {
                    self.log
                        .event("room.input_failed", &[("error", error.as_str().into())]);
                    // Its output ends with it, and is read to that end first.
                    self.end_program(CloseReason::InputFailed, EXIT_GRACE);
                }
                Event::OutputEnded { refused } => {
                    let grace = if refused.is_none() {
                        EXIT_GRACE
                    } else {
                        Duration::ZERO
                    };
                    let mut over = self.end_program(CloseReason::ProgramExited, grace);
                    match refused {
                        Some((reason, why)) if over.reason != CloseReason::TreeEndUnconfirmed => {
                            over.reason = reason;
                            over.detail = why;
                        }
                        _ if over.detail.is_empty() => {
                            over.detail = "the program ended".to_owned();
                        }
                        _ => {}
                    }
                    if let Err(error) = self.shared.program_over(over) {
                        return self.finish(Finish::Failed(unkept(&error)));
                    }
                }
                Event::Quiet => return self.finish(Finish::Quiet),
                Event::Failed { error } => return self.finish(Finish::Failed(error)),
            }
        }
    }

    /// Waits for the next event, and in a room nobody holds for the quiet to
    /// last ([`QUIET_LIMIT`]).
    fn next_event(&mut self) -> Event {
        loop {
            let look = if cfg!(windows) && self.over.is_none() {
                Some(EXIT_LOOK)
            } else if self.current.is_none() {
                Some(QUIET_LOOK.min(self.quiet.limit))
            } else {
                None
            };
            let waited = match look {
                Some(look) => self.events.recv_timeout(look),
                None => self
                    .events
                    .recv()
                    .map_err(|_| RecvTimeoutError::Disconnected),
            };
            match waited {
                Ok(event) => return event,
                Err(RecvTimeoutError::Disconnected) => {
                    return Event::Failed {
                        error: "the event queue ended".to_owned(),
                    };
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            // A program found exited has its whole job ended by the look, and
            // its output then ends.
            if cfg!(windows) && self.over.is_none() {
                let _ = self.program.try_wait();
            }
            if self.current.is_none() {
                let next = self.shared.talk().kept.end().number;
                if self.quiet.looked(look.unwrap_or_default(), next) {
                    return Event::Quiet;
                }
            }
        }
    }

    fn holds(&self, generation: u64) -> bool {
        self.current
            .as_ref()
            .is_some_and(|current| current.generation == generation)
    }

    /// The opened connection holds the room from now on: the one it replaces
    /// is told it was taken over, and nothing it sends from here on is kept.
    fn take_over(&mut self, stream: LocalStream, from: Option<u64>) -> io::Result<()> {
        self.generation += 1;
        self.quiet.broken();
        let generation = self.generation;
        if let Some(previous) = self.current.take() {
            self.log.event(
                "room.taken_over",
                &[
                    ("from", previous.generation.into()),
                    ("to", generation.into()),
                ],
            );
            self.close(
                previous,
                closed(
                    CloseReason::TakenOver,
                    format!("connection {generation} took the room over"),
                ),
            );
        }
        let welcome = self.shared.talk().hold(generation, from)?;
        self.log.event(
            "room.connected",
            &[
                ("generation", generation.into()),
                ("turn", welcome.turn.into()),
                ("from", welcome.from.into()),
                ("next", welcome.next.into()),
            ],
        );
        // What it is sent may go for room, which the program may wait for.
        self.shared.for_room.notify_all();
        let writing = spawn_watched("connection-writer", {
            let stream = stream.duplicate();
            let shared = self.shared.clone();
            let sender = self.sender.clone();
            move || {
                if let Some(event) = write_connection(stream, generation, welcome, &shared) {
                    let _ = sender.send(event);
                }
            }
        });
        spawn_named("connection-reader", {
            let stream = stream.duplicate();
            let shared = self.shared.clone();
            let sender = self.sender.clone();
            move || {
                if let Some(event) = read_connection(stream, generation, &shared) {
                    let _ = sender.send(event);
                }
            }
        });
        self.current = Some(Connection {
            generation,
            shutdown: stream.shutdown_handle(),
            stream,
            writing,
        });
        Ok(())
    }

    fn gone(&mut self, generation: u64, error: &FrameError) {
        if !self.holds(generation) {
            return;
        }
        self.quiet.broken();
        self.log.event(
            "room.connection_lost",
            &[
                ("generation", generation.into()),
                ("reason", error.close_reason().name().into()),
                ("error", error.to_string().into()),
            ],
        );
        if let Some(connection) = self.current.take() {
            self.close(connection, closed(error.close_reason(), error.to_string()));
        }
    }

    /// Lets go of `connection` and tells it why, once what is being written
    /// to it is through; one that takes nothing is cut.
    fn close(&self, connection: Connection, closed: Closed) {
        self.shared.let_go();
        if connection.writing.recv_timeout(FLUSH_LIMIT) != Err(RecvTimeoutError::Timeout) {
            let mut stream = connection.stream.duplicate();
            stream.set_deadline(Instant::now() + FLUSH_LIMIT);
            // A connection that is gone hears nothing more.
            let _ = write_from_room(&mut stream, &FromRoom::Closed(closed));
        }
        connection.shutdown.shutdown();
    }

    /// Ends the program's whole tree, unless it ended already, and answers
    /// how: a program that exits by itself within `grace` is told by its exit
    /// code, any other by `reason`, each with the last line of its error
    /// output.
    fn end_program(&mut self, reason: CloseReason, grace: Duration) -> Closed {
        if let Some(over) = &self.over {
            return over.clone();
        }
        let ended = match self.exited_within(grace) {
            Ok(None) => self
                .program
                .kill_tree()
                .and_then(|_| self.program.wait())
                .map(|_| None),
            exited => exited,
        };
        let _ = self.reading_errors.recv_timeout(EXIT_GRACE);
        let detail = self.errors.last_line().unwrap_or_default();
        let over = match ended {
            Ok(Some(status)) => Closed {
                exit_code: status.code(),
                ..closed(CloseReason::ProgramExited, detail)
            },
            Ok(None) => closed(reason, detail),
            Err(error) => closed(
                CloseReason::TreeEndUnconfirmed,
                format!("the program's processes may still run: {error}"),
            ),
        };
        self.log.event(
            "room.program_ended",
            &[
                ("reason", over.reason.name().into()),
                ("exit_code", json!(over.exit_code)),
                (
                    "error",
                    json!((over.reason == CloseReason::TreeEndUnconfirmed).then_some(&over.detail)),
                ),
            ],
        );
        self.over = Some(over.clone());
        over
    }

    /// The program's status once it exits, whose tree has then ended too, or
    /// `None` when it still runs after `grace`.
    fn exited_within(&mut self, grace: Duration) -> io::Result<Option<ExitStatus>> {
        let until = Instant::now() + grace;
        loop {
            let status = self.program.try_wait()?;
            if status.is_some() || Instant::now() >= until {
                return Ok(status);
            }
            thread::park_timeout(Duration::from_millis(5));
        }
    }

    /// Ends the room: its program first, then its files, then the connection
    /// with why.
    fn finish(mut self, finish: Finish) -> ExitCode {
        let (reason, why) = match finish {
            Finish::Asked => (CloseReason::Terminated, "asked to end".to_owned()),
            Finish::Quiet => (
                CloseReason::Terminated,
                format!(
                    "nobody held it and its program said nothing for {} s",
                    self.quiet.limit.as_secs()
                ),
            ),
            Finish::Failed(ref why) => (CloseReason::HolderFailed, why.clone()),
        };
        // From here a connection that opens is closed with why, by its own
        // thread or, when it was already queued, by this one.
        let ending = closed(reason, format!("the room is ending: {why}"));
        *self.ending.lock().unwrap_or_else(PoisonError::into_inner) = Some(ending.clone());
        self.log
            .event("room.ending", &[("reason", reason.name().into())]);
        let over = self.end_program(reason, Duration::ZERO);
        let unconfirmed = over.reason == CloseReason::TreeEndUnconfirmed;
        let why = if unconfirmed {
            over.detail.clone()
        } else {
            why
        };
        let end = Closed {
            reason: if unconfirmed { over.reason } else { reason },
            detail: match finish {
                Finish::Asked => over.detail,
                _ => why.clone(),
            },
            ..over
        };
        let unasked = match finish {
            // What may still run is told to the next hided, asked or not.
            _ if unconfirmed => Some(end.reason.name()),
            Finish::Asked => None,
            Finish::Quiet => Some(room::END_QUIET),
            Finish::Failed(_) => Some(end.reason.name()),
        };
        self.leave_files(unasked.map(|reason| RoomEnd {
            reason: reason.to_owned(),
            detail: why.clone(),
        }));
        // Only now does the listener let go of its lock, by which the next
        // hided tells that the room is gone: the program has ended and the
        // record says why.
        self.closer.close();
        if let Some(connection) = self.current.take() {
            self.close(connection, end.clone());
        }
        let deadline = Instant::now() + OPENING_LIMIT;
        if self.listening.recv_timeout(OPENING_LIMIT) == Err(RecvTimeoutError::Timeout)
            || !self.opening.wait_idle(deadline)
        {
            self.log.event("holder.opening_unconfirmed", &[]);
        }
        while let Ok(event) = self.events.try_recv() {
            if let Event::Opened { stream, .. } = event {
                refuse(&stream, ending.clone(), deadline, &self.log);
            }
        }
        if hide_platform::ipc::is_endpoint(&self.socket).unwrap_or(false) {
            let _ = std::fs::remove_file(&self.socket);
        }
        let failed = matches!(
            end.reason,
            CloseReason::TreeEndUnconfirmed | CloseReason::HolderFailed
        );
        self.log.event(
            "room.ended",
            &[
                ("reason", end.reason.name().into()),
                ("why", why.into()),
                ("failed", failed.into()),
            ],
        );
        if failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }

    /// Removes the lines, which nobody hears any more, and the record, or
    /// writes `end` into it. What could not be is logged, and the next hided
    /// that looks for rooms removes it.
    fn leave_files(&self, end: Option<RoomEnd>) {
        let record = &self.files.record;
        let recorded = match end {
            None => std::fs::remove_file(record),
            Some(end) => room::read_record(record).and_then(|found| match found {
                Some(found) => room::write_record(
                    record,
                    &RoomRecord {
                        end: Some(end),
                        ..found
                    },
                ),
                None => Ok(()),
            }),
        };
        for (what, done) in [
            ("record", recorded),
            ("lines", std::fs::remove_file(&self.files.lines)),
        ] {
            if let Err(error) = done {
                self.log.event(
                    "room.file_left",
                    &[("file", what.into()), ("error", error.to_string().into())],
                );
            }
        }
    }
}

/// Runs `work` on a thread of its own; the receiver is disconnected once it
/// has ended.
fn spawn_watched(name: &str, work: impl FnOnce() + Send + 'static) -> Receiver<()> {
    let (running, ended) = mpsc::channel();
    spawn_named(name, move || {
        work();
        drop(running);
    });
    ended
}

/// Reads the program's output, a line at a time, until it ends.
fn read_output(stdout: ChildStdout, shared: &Shared) -> Event {
    let mut reader = BufReader::with_capacity(64 * 1024, stdout);
    let mut line = Vec::new();
    loop {
        line.clear();
        line.shrink_to(BUFFER_KEPT);
        let most = MAX_LINE as u64 + 1;
        match reader.by_ref().take(most).read_until(b'\n', &mut line) {
            Ok(0) => return Event::OutputEnded { refused: None },
            Ok(_) => {}
            Err(error) => {
                return Event::OutputEnded {
                    refused: Some((
                        CloseReason::HolderFailed,
                        format!("its output could not be read: {error}"),
                    )),
                };
            }
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        } else if line.len() > MAX_LINE {
            return Event::OutputEnded {
                refused: Some((
                    CloseReason::FrameTooLarge,
                    format!("it wrote a line of more than {MAX_LINE} bytes"),
                )),
            };
        }
        if let Err(error) = shared.hear_program(&line) {
            return failed(&error);
        }
    }
}

/// Writes the program what hided sent it, in order, until it takes no more.
fn write_input(mut stdin: ChildStdin, shared: &Shared) -> Event {
    loop {
        let (mut line, after) = match shared.next_input() {
            Ok(next) => next,
            Err(error) => return failed(&error),
        };
        line.push(b'\n');
        if let Err(error) = stdin.write_all(&line).and_then(|()| stdin.flush()) {
            return Event::InputFailed {
                error: error.to_string(),
            };
        }
        if let Err(error) = shared.input_written(after) {
            return failed(&error);
        }
    }
}

/// Sends a connection its welcome, the lines from there on and the program's
/// end, until it holds the room no more (`None`) or is gone.
fn write_connection(
    mut stream: LocalStream,
    generation: u64,
    welcome: Welcome,
    shared: &Shared,
) -> Option<Event> {
    let mut message = FromRoom::Welcome(welcome);
    loop {
        if let Err(error) = write_from_room(&mut stream, &message) {
            return Some(Event::Gone {
                generation,
                error: error.into(),
            });
        }
        message = match shared.next_for(generation) {
            Ok(Some(next)) => next,
            Ok(None) => return None,
            Err(error) => return Some(failed(&error)),
        };
    }
}

/// Takes what a connection sends until it asks for the end, is gone, or
/// holds the room no more (`None`).
fn read_connection(mut stream: LocalStream, generation: u64, shared: &Shared) -> Option<Event> {
    loop {
        let holds = match read_to_room(&mut stream) {
            Ok(ToRoom::Line(bytes)) => shared.hear_hided(generation, &bytes),
            Ok(ToRoom::Taken(through)) => shared.taken(generation, through),
            Ok(ToRoom::End) => return Some(Event::End { generation }),
            Err(error) => return Some(Event::Gone { generation, error }),
        };
        match holds {
            Ok(true) => {}
            Ok(false) => return None,
            Err(error) => return Some(failed(&error)),
        }
    }
}

/// What an opening connection's thread needs.
struct Open {
    sender: Sender<Event>,
    ending: Arc<Mutex<Option<Closed>>>,
    log: Log,
}

impl Open {
    fn open(&self, stream: LocalStream, slot: OpeningSlot) {
        let Some(hello) = first_message(&stream, VERSION, &self.log, read_hello) else {
            return;
        };
        let ending = || {
            self.ending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        };
        let refused = agree(&hello).err().or_else(ending);
        if let Some(closed) = refused {
            refuse(&stream, closed, Instant::now() + HELLO_LIMIT, &self.log);
            return;
        }
        // Queued once the room has begun to end, it is closed by the end; a
        // queue already gone means the room is past its end.
        let opened = Event::Opened {
            stream,
            from: hello.from,
            slot,
        };
        if let Err(mpsc::SendError(Event::Opened { stream, .. })) = self.sender.send(opened) {
            let closed =
                ending().unwrap_or_else(|| closed(CloseReason::HolderFailed, "the room has ended"));
            refuse(&stream, closed, Instant::now() + HELLO_LIMIT, &self.log);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(cap: u64) -> Talk {
        Talk::new(Kept::new(tempfile::tempfile().unwrap(), cap))
    }

    fn say(talk: &mut Talk, side: Side, text: &str) -> bool {
        let room = talk.make_room(text.len()).unwrap();
        if room {
            talk.put(side, text.as_bytes()).unwrap();
        }
        room
    }

    fn sent(talk: &mut Talk, lines: usize) {
        for _ in 0..lines {
            let holding = talk.holding.as_mut().unwrap();
            holding.next = talk.kept.read(holding.next).unwrap().1;
        }
    }

    /// At the cap the lines the connection was sent go, the oldest first,
    /// and only as many as the new line needs; what it was not sent never
    /// does, and neither does anything while nobody is connected.
    #[test]
    fn at_the_cap_only_what_the_connection_was_sent_goes_and_nothing_with_nobody_there() {
        // Three lines of ten bytes and their headers.
        let mut talk = talk(45);
        for _ in 0..3 {
            assert!(say(&mut talk, Side::Program, "0123456789"));
        }
        assert!(!say(&mut talk, Side::Program, "0123456789"));
        assert_eq!(talk.kept.start().number, 1, "nobody heard it");

        let welcome = talk.hold(1, None).unwrap();
        assert_eq!((welcome.turn, welcome.from, welcome.next), (1, 1, 4));
        assert!(!say(&mut talk, Side::Program, "0123456789"), "not sent yet");
        sent(&mut talk, 2);
        assert!(say(&mut talk, Side::Program, "0123456789"));
        assert_eq!(talk.kept.start().number, 2);

        // The next connection sees in the numbers that the start is gone.
        let welcome = talk.hold(2, None).unwrap();
        assert_eq!((welcome.turn, welcome.from, welcome.next), (1, 2, 5));
        assert_eq!(talk.hold(3, Some(4)).unwrap().from, 4);
        assert_eq!(talk.hold(4, Some(99)).unwrap().from, 5);
    }

    /// Lines hided took go, but never one the program has not been written
    /// yet, which goes once it is.
    #[test]
    fn taken_lines_go_once_the_program_was_written_what_is_among_them() {
        let mut talk = talk(1024);
        assert!(say(&mut talk, Side::Program, "one"));
        assert!(say(&mut talk, Side::Hided, "two"));
        assert!(say(&mut talk, Side::Program, "three"));
        talk.hold(1, None).unwrap();
        sent(&mut talk, 3);
        talk.taken = 3;
        talk.let_taken_go().unwrap();
        assert_eq!(talk.kept.start().number, 2, "the program has yet to read 2");
        let after = talk.kept.header(talk.input).unwrap().1;
        talk.input = after;
        talk.find_input().unwrap();
        talk.let_taken_go().unwrap();
        assert_eq!(talk.kept.held(), 0);
        assert_eq!(talk.hold(2, None).unwrap().turn, 4);
    }

    /// What a connection sent before another took the room over is kept, and
    /// nothing after: a line it had read, or one that waited for room, reaches
    /// nobody, and it takes no lines from the one that holds the room.
    #[test]
    fn a_connection_that_no_longer_holds_the_room_is_not_heard() {
        let shared = Shared {
            talk: Mutex::new(talk(1024)),
            for_hided: Condvar::new(),
            for_program: Condvar::new(),
            for_room: Condvar::new(),
            log: Log::open(None, ("room", "r")).unwrap(),
        };
        shared.talk().hold(1, None).unwrap();
        assert!(shared.hear_hided(1, b"in time").unwrap());
        shared.talk().hold(2, None).unwrap();
        assert!(!shared.hear_hided(1, b"too late").unwrap());
        assert!(!shared.taken(1, 1).unwrap());
        assert!(shared.next_for(1).unwrap().is_none());
        let Some(FromRoom::Line(line)) = shared.next_for(2).unwrap() else {
            panic!("the line in time is not there");
        };
        assert_eq!((line.number, &line.bytes[..]), (1, &b"in time"[..]));
        assert_eq!(shared.talk().kept.end().number, 2);
    }

    /// Only what passed with nobody there and not a word counts: a line or a
    /// connection starts the count again, however long the room has lived.
    #[test]
    fn a_room_is_quiet_only_after_a_whole_limit_without_a_word() {
        let hour = Duration::from_secs(3600);
        let mut quiet = Quiet {
            limit: 3 * hour,
            passed: Duration::ZERO,
            next: 1,
        };
        assert!(!quiet.looked(hour, 1));
        assert!(!quiet.looked(hour, 1));
        for line in 2..50 {
            assert!(!quiet.looked(hour, line), "it said line {line}");
        }
        assert!(!quiet.looked(hour, 49));
        assert!(!quiet.looked(hour, 49));
        quiet.broken();
        assert!(!quiet.looked(hour, 49));
        assert!(!quiet.looked(hour, 49));
        assert!(quiet.looked(hour, 49));
    }

    #[test]
    fn the_last_line_of_the_error_output_is_the_last_one_with_words() {
        let errors = Errors::default();
        assert_eq!(errors.last_line(), None);
        errors.read(&vec![b'x'; ERRORS_KEPT * 2][..]);
        errors.read(&b"\nwhy it ended\n  \n"[..]);
        assert_eq!(errors.last_line().as_deref(), Some("why it ended"));
    }
}
