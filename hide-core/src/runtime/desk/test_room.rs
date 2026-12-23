//! A bot's room played in the test's own process, over the real socket and
//! record: hided's side of the talk is the one that ships, and the test says
//! what the agent does. What a room does with a real process is proved in
//! `hide-holder/tests/it`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hide_desk::host::{Host, Joined};
use hide_holder_protocol::CloseReason;
use hide_holder_protocol::record::Identity;
use hide_holder_protocol::room::{
    self, FromRoom, Line, RECORD_FORMAT, RoomRecord, Side, ToRoom, Welcome, closed, read_hello,
    read_to_room, write_from_room,
};
use hide_kit::layout;
use hide_kit::panes::rooms::Rooms;
use hide_platform::ipc::{LocalListener, LocalStream};
use serde_json::Value;

/// The rooms played in this process, by id, for a test that has only the host
/// that holds one.
static PLAYED: Mutex<BTreeMap<String, TestRoom>> = Mutex::new(BTreeMap::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
pub(super) struct TestRoom {
    pub(super) id: String,
    pub(super) state_dir: PathBuf,
    talk: Arc<Mutex<Talk>>,
    _folder: Option<Arc<tempfile::TempDir>>,
}

#[derive(Default)]
struct Talk {
    /// Every line, the first numbered 1.
    lines: Vec<(Side, Vec<u8>)>,
    /// Lines before this one were let go for want of room.
    gone_before: u64,
    taken: u64,
    /// The connection that holds the room.
    stream: Option<LocalStream>,
    generation: u64,
    ended: bool,
    /// It speaks no version the one that connects does.
    foreign: bool,
}

/// A state folder short enough for a socket in it.
pub(super) fn state_folder() -> Arc<tempfile::TempDir> {
    let mut folder = tempfile::Builder::new();
    folder.prefix("hr");
    #[cfg(unix)]
    let folder = folder.tempdir_in("/tmp");
    #[cfg(not(unix))]
    let folder = folder.tempdir();
    Arc::new(folder.unwrap())
}

impl TestRoom {
    /// A room in a state folder of its own, noted `note`.
    pub(super) fn play(note: &str) -> Self {
        let folder = state_folder();
        let id = folder.path().file_name().unwrap().to_string_lossy();
        let mut room = Self::play_in(folder.path(), &id, note);
        room._folder = Some(folder);
        lock(&PLAYED).insert(room.id.clone(), room.clone());
        room
    }

    /// Room `id` of state folder `state_dir`.
    pub(super) fn play_in(state_dir: &std::path::Path, id: &str, note: &str) -> Self {
        let room = Self {
            id: id.to_owned(),
            state_dir: state_dir.to_owned(),
            talk: Arc::default(),
            _folder: None,
        };
        room.rooms();
        let own = std::process::id();
        let record = RoomRecord {
            format: RECORD_FORMAT,
            room: room.id.clone(),
            owner: "a test".into(),
            started_at_unix_ms: crate::links::now_ms(),
            holder: Identity::of(own),
            // No process: it reads as one that ended.
            program: Some(Identity {
                pid: own,
                started: 1,
            }),
            note: note.into(),
            end: None,
        };
        let path = layout::bot_room_record(&room.state_dir, &room.id);
        room::write_record(&path, &record).unwrap();
        let listener =
            LocalListener::bind(&layout::bot_room_socket(&room.state_dir, &room.id)).unwrap();
        let served = room.clone();
        std::thread::spawn(move || served.serve(listener));
        room
    }

    pub(super) fn of(host: &Host) -> Self {
        lock(&PLAYED)[host.room()].clone()
    }

    pub(super) fn rooms(&self) -> Arc<Rooms> {
        Arc::new(Rooms::open(&self.state_dir, &self.state_dir, |_| {}).unwrap())
    }

    /// The host that holds it, with everything said before heard already.
    pub(super) fn host(&self) -> Host {
        let rooms = self.rooms();
        let path = layout::bot_room_record(&self.state_dir, &self.id);
        let record = room::read_record(&path).unwrap().unwrap();
        let joined = Joined::join(&rooms, record).unwrap();
        let mut host = Host::take_over(rooms, joined);
        while host.old().unwrap().is_some() {}
        host.follow(Arc::new(|_, _| {})).unwrap();
        host
    }

    /// The agent, or an earlier hided, said `message`.
    pub(super) fn say(&self, side: Side, message: &Value) {
        let mut talk = lock(&self.talk);
        talk.put(side, message.to_string().into_bytes());
    }

    /// The Hide before took every line through `through`.
    pub(super) fn take(&self, through: u64) {
        lock(&self.talk).taken = through;
    }

    /// Lines before `number` are not kept any more.
    pub(super) fn let_go_before(&self, number: u64) {
        lock(&self.talk).gone_before = number;
    }

    /// Everything hided said that is a message of `method`, or an answer for
    /// `None`, in order.
    pub(super) fn heard(&self, method: Option<&str>) -> Vec<Value> {
        let talk = lock(&self.talk);
        talk.lines
            .iter()
            .filter(|(side, _)| *side == Side::Hided)
            .filter_map(|(_, line)| serde_json::from_slice::<Value>(line).ok())
            .filter(|message| message["method"].as_str() == method)
            .collect()
    }

    /// Waits until [`Self::heard`] has `count` messages of `method`.
    pub(super) fn wait_heard(&self, method: Option<&str>, count: usize) -> Vec<Value> {
        crate::runtime::tests::wait_for("the agent to hear hided", || {
            self.heard(method).len() >= count
        });
        self.heard(method)
    }

    /// From here on it refuses every connection, as a room of a version the
    /// other side does not speak.
    pub(super) fn foreign(&self) {
        lock(&self.talk).foreign = true;
    }

    pub(super) fn taken(&self) -> u64 {
        lock(&self.talk).taken
    }

    /// Whether hided asked it to end.
    pub(super) fn ended(&self) -> bool {
        lock(&self.talk).ended
    }

    /// The room goes at once, as one that is killed: nothing is told.
    pub(super) fn kill(&self) {
        let stream = {
            let mut talk = lock(&self.talk);
            talk.ended = true;
            talk.stream.take()
        };
        if let Some(stream) = stream {
            stream.shutdown_handle().shutdown();
        }
        // The listener looks again whether it goes on.
        let _ = LocalStream::connect(&layout::bot_room_socket(&self.state_dir, &self.id));
    }

    fn serve(&self, listener: LocalListener) {
        while let Ok(mut stream) = listener.accept() {
            if self.ended() {
                return;
            }
            let Ok(hello) = read_hello(&mut stream) else {
                continue;
            };
            if lock(&self.talk).foreign {
                let told = closed(CloseReason::UnsupportedVersion, "");
                let _ = write_from_room(&mut stream, &FromRoom::Closed(told));
                continue;
            }
            {
                let mut talk = lock(&self.talk);
                talk.generation += 1;
                let turn = talk.taken + 1;
                let from = hello.from.unwrap_or(turn).max(talk.gone_before);
                let welcome = Welcome {
                    version: room::VERSION,
                    generation: talk.generation,
                    turn,
                    from,
                    next: talk.lines.len() as u64 + 1,
                };
                write_from_room(&mut stream, &FromRoom::Welcome(welcome)).unwrap();
                talk.stream = Some(stream.duplicate());
                for at in from..=talk.lines.len() as u64 {
                    talk.send(at);
                }
            }
            if self.hear(stream) {
                return;
            }
        }
    }

    /// Hears one connection until it goes, before the next is let in; whether
    /// it asked for the end.
    fn hear(&self, mut stream: LocalStream) -> bool {
        loop {
            match read_to_room(&mut stream) {
                Ok(ToRoom::Line(bytes)) => {
                    lock(&self.talk).put(Side::Hided, bytes);
                }
                Ok(ToRoom::Taken(through)) => {
                    let mut talk = lock(&self.talk);
                    talk.taken = talk.taken.max(through);
                }
                Ok(ToRoom::End) => {
                    let mut talk = lock(&self.talk);
                    talk.ended = true;
                    talk.stream = None;
                    let path = layout::bot_room_record(&self.state_dir, &self.id);
                    let _ = std::fs::remove_file(path);
                    let told = closed(CloseReason::Terminated, "");
                    let _ = write_from_room(&mut stream, &FromRoom::Closed(told));
                    return true;
                }
                Err(_) => return false,
            }
        }
    }
}

impl Talk {
    fn put(&mut self, side: Side, bytes: Vec<u8>) {
        self.lines.push((side, bytes));
        self.send(self.lines.len() as u64);
    }

    fn send(&mut self, number: u64) {
        let (side, bytes) = self.lines[number as usize - 1].clone();
        let line = FromRoom::Line(Line {
            number,
            side,
            bytes,
        });
        if let Some(stream) = &mut self.stream {
            let _ = write_from_room(stream, &line);
        }
    }
}
