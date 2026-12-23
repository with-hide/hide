//! A bot's room as hided works with one (docs/adr/0073), through the kit it
//! starts, finds, takes over and ends rooms with: real rooms of the built
//! holder, each keeping an agent played by this binary (`role::agent`).

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hide_holder_protocol::record::{Identity, Liveness};
use hide_holder_protocol::room::{
    self, END_QUIET, FromRoom, Line, MAX_LINE, RoomRecord, Side, ToRoom, Welcome, read_from_room,
    write_to_room,
};
use hide_holder_protocol::{CloseReason, Closed, OpenError};
use hide_kit::layout;
use hide_kit::panes::rooms::{RoomRequest, Rooms};
use hide_kit::panes::{Panes, StartRequest};
use hide_platform::ipc::LocalStream;
use hide_platform::process::{OwnedChild, ResidentCommand, start_resident};

use crate::role::GO;
use crate::support::{
    HANG_LIMIT, Home, PIDS_FILE, ROLE, Running, current_version, node_theme, pids_in, role_program,
    shell, source, wait_until,
};

/// Debug holders only: a room's bounds (`hide-holder/src/room.rs`).
const LINES_CAP: &str = "HIDE_HOLDER_TEST_ROOM_LINES_CAP";
const QUIET_MS: &str = "HIDE_HOLDER_TEST_ROOM_QUIET_MS";

/// What `room_client` reads: the state folder, the room, the line it says,
/// and the file it writes each line it took in to.
const CLIENT_STATE: &str = "HIDE_HOLDER_TEST_CLIENT_STATE";
const CLIENT_ROOM: &str = "HIDE_HOLDER_TEST_CLIENT_ROOM";
const CLIENT_SAYS: &str = "HIDE_HOLDER_TEST_CLIENT_SAYS";
const CLIENT_TOOK: &str = "HIDE_HOLDER_TEST_CLIENT_TOOK";

/// The rooms of a state folder. Dropping it ends every one of them.
pub struct House {
    home: PathBuf,
    state: PathBuf,
    pub rooms: Rooms,
}

impl House {
    pub fn new(home: &Path, state: &Path) -> Self {
        Self {
            home: home.to_owned(),
            state: state.to_owned(),
            rooms: Rooms::open(home, state, |event| println!("{event}")).unwrap(),
        }
    }

    fn pids(&self) -> PathBuf {
        self.home.join("room-pids")
    }

    fn go(&self) -> PathBuf {
        self.home.join("room-go")
    }

    fn request(&self, env: &[(&str, &str)]) -> RoomRequest {
        let mut whole: Vec<(OsString, OsString)> = std::env::vars_os().collect();
        whole.extend([
            (ROLE.into(), "agent".into()),
            (PIDS_FILE.into(), self.pids().into()),
            (GO.into(), self.go().into()),
        ]);
        whole.extend(env.iter().map(|(name, value)| (name.into(), value.into())));
        RoomRequest {
            program: role_program("agent"),
            cwd: self.home.clone(),
            env: whole,
            note: "{\"thread\":7}".to_owned(),
        }
    }

    pub fn start(&self, env: &[(&str, &str)]) -> RoomRecord {
        self.rooms.start(&self.request(env), &source()).unwrap()
    }

    fn connect(&self, room: &str, from: Option<u64>) -> Client {
        let (stream, welcome) = self.rooms.connect(room, from).unwrap();
        Client::new(stream, welcome)
    }

    fn log(&self, room: &str) -> String {
        std::fs::read_to_string(layout::bot_room_log(&self.state, room)).unwrap_or_default()
    }

    fn wait_logged(&self, room: &str, event: &str) {
        let event = format!("\"event\":\"{event}\"");
        wait_until(&event, || self.log(room).contains(&event));
    }

    /// The rooms found, each with whether it lives.
    pub fn found(&self) -> Vec<(String, bool)> {
        let found = self.rooms.find().unwrap();
        found
            .into_iter()
            .map(|found| (found.record.room, found.lives))
            .collect()
    }

    /// What of `room` is in the folder beside its log.
    fn left_of(&self, room: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(layout::bot_rooms(&self.state))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(room) && !name.ends_with(".log"))
            .collect();
        names.sort();
        names
    }
}

impl Drop for House {
    fn drop(&mut self) {
        for found in self.rooms.find().unwrap_or_default() {
            let _ = self.rooms.end(&found.record.room);
        }
    }
}

struct OwnHouse {
    house: House,
    /// Dropped after the house, whose rooms run from it.
    _home: Home,
}

impl std::ops::Deref for OwnHouse {
    type Target = House;

    fn deref(&self) -> &House {
        &self.house
    }
}

fn house() -> OwnHouse {
    let home = Home::new();
    let state = home.path().join("s");
    OwnHouse {
        house: House::new(home.path(), &state),
        _home: home,
    }
}

/// A connection that holds a room, checking that each line's number follows
/// the one before.
struct Client {
    stream: LocalStream,
    welcome: Welcome,
    next: u64,
    /// The last thing heard, for a test that waits in vain.
    last: String,
}

impl Client {
    fn new(stream: LocalStream, welcome: Welcome) -> Self {
        stream.set_read_timeout(Some(HANG_LIMIT)).unwrap();
        Self {
            stream,
            next: welcome.from,
            welcome,
            last: String::new(),
        }
    }

    fn send(&mut self, message: &ToRoom) {
        write_to_room(&mut self.stream, message).unwrap();
    }

    fn say(&mut self, text: &str) {
        self.send(&ToRoom::Line(text.as_bytes().to_vec()));
    }

    fn hear(&mut self) -> FromRoom {
        let heard = read_from_room(&mut self.stream)
            .unwrap_or_else(|error| panic!("{error}, after hearing {}", self.last));
        if let FromRoom::Line(line) = &heard {
            assert_eq!(line.number, self.next, "a line was missed or repeated");
            self.next += 1;
            let start = &line.bytes[..line.bytes.len().min(200)];
            self.last = format!("{:?} {:?}", line.side, String::from_utf8_lossy(start));
        }
        heard
    }

    fn line(&mut self) -> Line {
        match self.hear() {
            FromRoom::Line(line) => line,
            other => panic!("not a line: {other:?}"),
        }
    }

    /// Every line up to and including the first the program wrote that is
    /// `text`.
    fn until(&mut self, text: &str) -> Vec<Line> {
        let mut lines = Vec::new();
        loop {
            let line = self.line();
            let last = line.side == Side::Program && line.bytes == text.as_bytes();
            lines.push(line);
            if last {
                return lines;
            }
        }
    }

    /// Every line up to the one `count` and `talk` end with, and the last
    /// number they wrote.
    fn until_counted(&mut self) -> (Vec<Line>, u64) {
        let mut lines = Vec::new();
        loop {
            let line = self.line();
            let counted = (line.side == Side::Program)
                .then(|| String::from_utf8_lossy(&line.bytes).into_owned())
                .and_then(|text| {
                    let last = text.strip_prefix("{\"counted\":")?.strip_suffix('}')?;
                    last.parse().ok()
                });
            lines.push(line);
            if let Some(last) = counted {
                return (lines, last);
            }
        }
    }

    /// What ends the lines: the program's end, or the connection's.
    fn end(&mut self) -> FromRoom {
        loop {
            let heard = self.hear();
            if !matches!(heard, FromRoom::Line(_)) {
                return heard;
            }
        }
    }

    fn ended(&mut self) -> Closed {
        match self.end() {
            FromRoom::Ended(ended) => ended,
            other => panic!("the program's end was not told: {other:?}"),
        }
    }
}

/// The counts among `lines` that `role::agent`'s `count` wrote, in order.
fn counts(lines: &[Line]) -> Vec<u64> {
    lines
        .iter()
        .filter(|line| line.side == Side::Program)
        .filter_map(|line| count_in(&String::from_utf8_lossy(&line.bytes)))
        .collect()
}

fn count_in(text: &str) -> Option<u64> {
    text.strip_prefix("{\"n\":")?
        .split(',')
        .next()?
        .parse()
        .ok()
}

fn heard(count: usize) -> String {
    format!("{{\"heard\":{count}}}")
}

fn assert_counted(counts: &[u64], from: u64, to: u64) {
    assert!(
        counts.iter().copied().eq(from..=to),
        "not {from} to {to} once each in order: {} counts from {:?} to {:?}",
        counts.len(),
        counts.first(),
        counts.last()
    );
}

/// The room's program and every process its tree recorded.
fn tree(house: &House, record: &RoomRecord, client: &mut Client) -> Vec<Running> {
    client.say("child");
    client.until("{\"child\":true}");
    // The agent and its stubborn child, which starts more as it is told to
    // end, and on Windows at once.
    let mut tree: Vec<Running> = pids_in(&house.pids(), 2)
        .into_iter()
        .filter_map(Running::of)
        .collect();
    assert!(tree.len() >= 2, "the tree ended before it was looked at");
    tree.push(Running::named(record.program.unwrap()));
    tree
}

/// Every process the tree ever recorded is gone.
fn assert_tree_gone(house: &House, tree: &[Running]) {
    for process in tree {
        process.wait_gone();
    }
    for pid in pids_in(&house.pids(), 2) {
        if let Some(process) = Running::of(pid) {
            process.wait_gone();
        }
    }
}

/// Lines go both ways, each in the order it was said under one count that
/// goes on across connections; a later one hears the turn again from its
/// start or from a number; and what hided took is kept no longer.
#[test]
fn a_room_carries_both_sides_in_one_count_and_says_the_turn_again_until_it_is_taken() {
    let house = house();
    let record = house.start(&[]);
    assert_eq!(record.note, "{\"thread\":7}");
    assert_eq!(house.found(), [(record.room.clone(), true)]);

    let mut first = house.connect(&record.room, None);
    assert_eq!((first.welcome.turn, first.welcome.from), (1, 1));
    first.say("hello");
    first.say("wide world");
    let said = first.until(&heard(10));
    let order: Vec<(Side, String)> = said
        .iter()
        .map(|line| (line.side, String::from_utf8_lossy(&line.bytes).into_owned()))
        .filter(|(side, text)| *side == Side::Hided || text.starts_with('{'))
        .collect();
    let at = |side, text: &str| {
        order
            .iter()
            .position(|said| *said == (side, text.to_owned()))
            .unwrap_or_else(|| panic!("{text} was not said: {order:?}"))
    };
    assert!(at(Side::Hided, "hello") < at(Side::Program, &heard(5)));
    assert!(at(Side::Program, &heard(5)) < at(Side::Program, &heard(10)));
    let lines = layout::bot_room_lines(&house.state, &record.room);
    assert!(hide_platform::fs::private::is_private(&lines).unwrap());
    drop(first);

    let mut again = house.connect(&record.room, None);
    assert_eq!(again.welcome.generation, 2);
    assert_eq!(again.until(&heard(10)), said, "the turn from its start");
    let middle = said[said.len() / 2].number;
    let mut part = house.connect(&record.room, Some(middle));
    assert_eq!((part.welcome.turn, part.welcome.from), (1, middle));
    assert_eq!(part.until(&heard(10))[..], said[said.len() / 2..]);

    // Taken: gone from the file, and the next turn begins after it.
    part.say("last of the turn");
    let last = part.until(&heard(16)).pop().unwrap().number;
    part.send(&ToRoom::Taken(last));
    part.say("next turn");
    part.until(&heard(9));
    let mut next = house.connect(&record.room, None);
    assert_eq!(next.welcome.turn, last + 1);
    assert_eq!(next.welcome.from, last + 1);
    let begun = next.line();
    assert_eq!(
        (begun.side, &begun.bytes[..]),
        (Side::Hided, &b"next turn"[..])
    );
    let last = next.until(&heard(9)).pop().unwrap().number;
    next.send(&ToRoom::Taken(last));
    wait_until("the file to be let go", || {
        std::fs::metadata(&lines).unwrap().len() == 0
    });

    house.rooms.end(&record.room).unwrap();
    assert_eq!(house.found(), []);
    assert_eq!(house.left_of(&record.room), Vec::<String>::new());
}

/// hided is killed outright while the agent talks. The next one, told what
/// the first had taken in, hears the rest and then the live lines, every one
/// once and in order, and the whole turn again when it asks for that.
#[test]
fn a_hided_killed_while_the_bot_talks_leaves_the_next_every_line_once_and_in_order() {
    let house = house();
    let record = house.start(&[]);
    let took = house.home.join("took");
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "role::play", "--nocapture", "--test-threads=1"])
        .env(ROLE, "room_client")
        .env(CLIENT_STATE, &house.state)
        .env(CLIENT_ROOM, &record.room)
        .env(CLIENT_SAYS, "talk")
        .env(CLIENT_TOOK, &took);
    let mut client = OwnedChild::spawn(&mut command).unwrap();
    // Whole lines only: the last may be cut where the kill found it.
    let taken_in = || -> Vec<(u64, String)> {
        let text = std::fs::read_to_string(&took).unwrap_or_default();
        text.split_inclusive('\n')
            .filter_map(|line| line.strip_suffix('\n'))
            .map(|line| {
                let (number, said) = line.split_once(' ').unwrap();
                (number.parse().unwrap(), said.to_owned())
            })
            .collect()
    };
    wait_until("the first hided to take lines in", || {
        taken_in().len() > 500
    });
    client.kill_tree().unwrap();
    client.wait().unwrap();
    // The bot talks until it is told to stop, which it is only once it has
    // said more with nobody there.
    let lines = layout::bot_room_lines(&house.state, &record.room);
    let kept = || std::fs::metadata(&lines).unwrap().len();
    let at_the_kill = kept();
    wait_until("the bot to say more after the kill", || {
        kept() > at_the_kill
    });
    std::fs::write(house.go(), b"go").unwrap();
    let before = taken_in();
    let last = before.last().unwrap().0;
    let counted: Vec<u64> = before
        .iter()
        .filter_map(|(_, said)| count_in(said))
        .collect();
    let next = counted.last().map_or(1, |count| count + 1);
    assert_counted(&counted, 1, next - 1);

    let mut second = house.connect(&record.room, Some(last + 1));
    assert_eq!(second.welcome.from, last + 1);
    let (rest, last) = second.until_counted();
    assert!(last >= next, "nothing was said after the kill");
    assert_counted(&counts(&rest), next, last);

    let mut whole = house.connect(&record.room, None);
    assert_eq!((whole.welcome.turn, whole.welcome.from), (1, 1));
    let (whole, _) = whole.until_counted();
    assert_counted(&counts(&whole), 1, last);
}

/// The `room_client` role: a hided that takes the room over, says one line
/// and writes down each line it took in, until it is killed.
pub fn room_client() {
    let variable = |name| std::env::var_os(name).unwrap();
    let socket = layout::bot_room_socket(
        Path::new(&variable(CLIENT_STATE)),
        variable(CLIENT_ROOM).to_str().unwrap(),
    );
    let (mut stream, _) = room::open(&socket, None, Instant::now() + HANG_LIMIT).unwrap();
    let says = variable(CLIENT_SAYS).into_string().unwrap();
    write_to_room(&mut stream, &ToRoom::Line(says.into_bytes())).unwrap();
    let mut took = std::fs::File::create(variable(CLIENT_TOOK)).unwrap();
    while let Ok(heard) = read_from_room(&mut stream) {
        if let FromRoom::Line(line) = heard {
            let said = String::from_utf8_lossy(&line.bytes).into_owned();
            took.write_all(format!("{} {said}\n", line.number).as_bytes())
                .unwrap();
        }
    }
}

/// The later of two connections holds the room: the earlier is told, and
/// what it says after that never reaches the program.
#[test]
fn a_later_hided_takes_the_room_over_and_the_earlier_is_told_and_not_heard() {
    let house = house();
    let record = house.start(&[]);
    let mut first = house.connect(&record.room, None);
    let mut second = house.connect(&record.room, None);
    assert_eq!(second.welcome.generation, first.welcome.generation + 1);
    let FromRoom::Closed(closed) = first.end() else {
        panic!("the earlier connection was not told");
    };
    assert_eq!(closed.reason, CloseReason::TakenOver, "{closed:?}");
    assert_eq!(closed.version, room::VERSION);
    // The room has shut the stream, so the write fails or goes nowhere.
    let _ = write_to_room(&mut first.stream, &ToRoom::Line(b"too late".to_vec()));
    second.say("in time");
    let said = second.until(&heard(7));
    assert!(
        said.iter().all(|line| line.bytes != b"too late"),
        "the earlier connection was heard"
    );
}

/// What an earlier hided wrote is in the room by the time the next one is
/// welcomed, numbered before its first new line, or never gets there: so what
/// the next one reads of before is all the program was ever given.
#[test]
fn what_an_earlier_hided_wrote_is_there_by_the_welcome_or_never() {
    let house = house();
    let record = house.start(&[]);
    let mut client = house.connect(&record.room, None);
    for round in 0..40 {
        let last = format!("last {round}");
        client.say(&last);
        client = house.connect(&record.room, None);
        let mark = "m".repeat(100 + round);
        client.say(&mark);
        let lines = client.until(&heard(mark.len()));
        let mut there = lines.iter().filter(|line| line.bytes == last.as_bytes());
        if let Some(line) = there.next() {
            assert!(line.number < client.welcome.next, "{round}: {line:?}");
            assert!(there.next().is_none(), "{round}: twice");
        }
    }
}

/// With nobody there, a full file holds the bot: it waits at its next write
/// and nothing is dropped. The next hided hears the turn whole from its
/// start, and the bot goes on as room comes.
#[test]
fn at_the_cap_with_nobody_there_the_bot_waits_and_nothing_it_said_is_lost() {
    const CAP: u64 = 200_000;
    const LAST: u64 = 30_000;
    let house = house();
    let record = house.start(&[(LINES_CAP, &CAP.to_string())]);
    let mut first = house.connect(&record.room, None);
    first.say(&format!("after-go count {LAST}"));
    while first.line().side != Side::Hided {}
    drop(first);
    house.wait_logged(&record.room, "room.connection_lost");
    std::fs::write(house.go(), b"go").unwrap();
    house.wait_logged(&record.room, "room.full");
    // The count is many times the file and every pipe between, so the bot
    // is not done: it waits.
    let counted = house.home.join("counted");
    assert!(!counted.exists(), "the bot finished past the cap");
    let kept = std::fs::metadata(layout::bot_room_lines(&house.state, &record.room)).unwrap();
    assert!(kept.len() <= CAP, "{} bytes kept", kept.len());

    let mut second = house.connect(&record.room, None);
    assert_eq!((second.welcome.turn, second.welcome.from), (1, 1));
    let (said, _) = second.until_counted();
    assert_counted(&counts(&said), 1, LAST);
    house.wait_logged(&record.room, "room.reads_again");
    assert!(counted.exists());
}

/// A turn many times the cap flows whole to a hided that keeps up. One that
/// comes after hears the newest lines, and the numbers tell it that the
/// turn's start is gone.
#[test]
fn at_the_cap_a_hided_that_keeps_up_hears_all_and_a_later_one_is_told_what_is_gone() {
    const CAP: u64 = 200_000;
    const LAST: u64 = 30_000;
    let house = house();
    let record = house.start(&[(LINES_CAP, &CAP.to_string())]);
    let mut first = house.connect(&record.room, None);
    first.say(&format!("count {LAST}"));
    let (said, _) = first.until_counted();
    assert_counted(&counts(&said), 1, LAST);

    let mut later = house.connect(&record.room, None);
    assert_eq!(later.welcome.turn, 1);
    assert!(later.welcome.from > 1, "{:?}", later.welcome);
    let kept = counts(&later.until_counted().0);
    assert!(kept.len() > 1000, "only {} lines were kept", kept.len());
    assert_counted(&kept, LAST - kept.len() as u64 + 1, LAST);
}

/// The longest line an agent's connection takes goes whole both ways; one
/// longer is a broken stream, which ends the program and is told.
#[test]
fn a_line_of_eight_mebibytes_goes_whole_and_a_longer_one_ends_the_program() {
    let house = house();
    let record = house.start(&[]);
    let mut client = house.connect(&record.room, None);
    client.send(&ToRoom::Line(vec![b'x'; MAX_LINE]));
    let said = client.until(&heard(MAX_LINE));
    assert!(
        said.iter()
            .any(|line| line.side == Side::Hided && line.bytes.len() == MAX_LINE)
    );
    client.say(&format!("long {MAX_LINE}"));
    loop {
        let line = client.line();
        if line.side == Side::Program && line.bytes.len() == MAX_LINE {
            assert!(line.bytes.iter().all(|byte| *byte == b'y'));
            break;
        }
    }
    client.say(&format!("long {}", MAX_LINE + 1));
    let ended = client.ended();
    assert_eq!(ended.reason, CloseReason::FrameTooLarge, "{ended:?}");
    Running::named(record.program.unwrap()).wait_gone();
}

/// The program exits with nobody there: the room keeps what it said and why
/// it ended for as many as ask, until one says it is done.
#[test]
fn a_bot_that_exits_with_nobody_there_is_heard_to_its_end_by_whoever_comes() {
    let house = house();
    let record = house.start(&[]);
    let mut first = house.connect(&record.room, None);
    first.say("error out of credit");
    first.say("after-go exit 3");
    while first.line().bytes != b"after-go exit 3" {}
    drop(first);
    house.wait_logged(&record.room, "room.connection_lost");
    std::fs::write(house.go(), b"go").unwrap();
    house.wait_logged(&record.room, "room.program_ended");
    Running::named(record.program.unwrap()).wait_gone();
    assert_eq!(house.found(), [(record.room.clone(), true)]);

    for _ in 0..2 {
        let mut client = house.connect(&record.room, None);
        let before = client.until("{\"exit\":3}");
        assert!(before.iter().any(|line| line.bytes == b"after-go exit 3"));
        let ended = client.ended();
        assert_eq!(ended.reason, CloseReason::ProgramExited, "{ended:?}");
        assert_eq!(ended.exit_code, Some(3), "{ended:?}");
        assert_eq!(ended.detail, "out of credit");
        // Nobody reads it any more, and nothing waits on it.
        client.say("anyone there");
    }
    house.rooms.end(&record.room).unwrap();
    assert_eq!(house.found(), []);
    // What the program wrote is never in the log.
    let log = house.log(&record.room);
    assert!(
        !log.contains("credit") && !log.contains("after-go"),
        "{log}"
    );
}

/// Asked to end, the room ends what ignores its signals and what that starts
/// meanwhile, and leaves nothing but its log.
#[test]
fn a_room_asked_to_end_ends_its_whole_tree() {
    let house = house();
    let record = house.start(&[]);
    let mut client = house.connect(&record.room, None);
    let tree = tree(&house, &record, &mut client);
    client.say("error not signed in");
    client.say("ping");
    client.until(&heard(4));
    // A bot that lived until now says why it was no use, as its error
    // output does today.
    assert_eq!(house.rooms.end(&record.room).unwrap(), "not signed in");
    assert_tree_gone(&house, &tree);
    assert!(matches!(client.end(), FromRoom::Closed(_)));
    assert_eq!(house.found(), []);
    assert_eq!(house.left_of(&record.room), Vec::<String>::new());
    // Again, for a hided that did not hear the first answer.
    assert_eq!(house.rooms.end(&record.room).unwrap(), "");
}

/// A room that can no longer keep its lines ends with its tree, tells the
/// connection and leaves why in its record.
#[test]
fn a_room_that_loses_its_lines_ends_and_says_why() {
    let house = house();
    let record = house.start(&[]);
    let mut client = house.connect(&record.room, None);
    client.say("hello");
    client.until(&heard(5));
    drop(client);
    std::fs::OpenOptions::new()
        .write(true)
        .open(layout::bot_room_lines(&house.state, &record.room))
        .unwrap()
        .set_len(0)
        .unwrap();
    let mut client = house.connect(&record.room, None);
    let FromRoom::Closed(closed) = client.end() else {
        panic!("the connection was not told");
    };
    assert_eq!(closed.reason, CloseReason::HolderFailed, "{closed:?}");
    Running::named(record.program.unwrap()).wait_gone();
    let found = found_over(&house);
    let end = found.record.end.unwrap();
    assert_eq!(end.reason, "holder_failed", "{end:?}");
    assert_eq!(end.detail, closed.detail);
}

/// The one room of the house as it is first found over. A room says why it
/// ends before it is seen gone, so what is found then is already whole; it is
/// looked at without a pause, since that first moment is what is tested.
fn found_over(house: &House) -> hide_kit::panes::rooms::Found {
    let begun = Instant::now();
    loop {
        let mut found = house.rooms.find().unwrap();
        assert_eq!(found.len(), 1);
        if !found[0].lives {
            return found.remove(0);
        }
        assert!(begun.elapsed() < HANG_LIMIT, "the room never ended");
        std::thread::yield_now();
    }
}

/// The program exits and leaves a process that holds its output open: that
/// process ends with it, and the end is told.
#[test]
fn a_bot_that_exits_takes_what_it_left_with_it() {
    let house = house();
    let record = house.start(&[]);
    let mut client = house.connect(&record.room, None);
    let tree = tree(&house, &record, &mut client);
    client.say("exit 0");
    let ended = client.ended();
    assert_eq!(ended.reason, CloseReason::ProgramExited, "{ended:?}");
    assert_eq!(ended.exit_code, Some(0), "{ended:?}");
    assert_tree_gone(&house, &tree);
}

/// The room is killed outright: its whole tree ends with it, and the next
/// hided finds the room over, its note there and what was said removed.
#[test]
fn a_room_killed_outright_takes_its_tree_with_it_and_is_found_over() {
    let house = house();
    let record = house.start(&[]);
    let mut client = house.connect(&record.room, None);
    let tree = tree(&house, &record, &mut client);
    let holder = record.holder.unwrap();
    #[cfg(unix)]
    // SAFETY: a plain call naming the room this test started.
    unsafe {
        libc::kill(holder.pid as libc::pid_t, libc::SIGKILL);
    }
    #[cfg(windows)]
    hide_platform::process::terminate(holder.pid).unwrap();
    Running::named(holder).wait_gone();
    assert_tree_gone(&house, &tree);
    // Windows releases a dead process's lock a moment after its end.
    wait_until("the room to be found over", || {
        house.found() == [(record.room.clone(), false)]
    });
    let found = house.rooms.find().unwrap();
    assert_eq!(found[0].record.end, None);
    assert_eq!(found[0].record.note, record.note);
    assert_eq!(
        house.left_of(&record.room),
        [format!("{}.json", record.room)]
    );
    house.rooms.end(&record.room).unwrap();
    assert_eq!(house.found(), []);
}

/// A room nobody comes for ends once its program has said nothing for its
/// limit, with its tree, and says so to a hided that comes after all.
#[test]
fn a_room_nobody_comes_for_ends_when_it_is_quiet_and_leaves_why() {
    let house = house();
    let record = house.start(&[(QUIET_MS, "300")]);
    let found = found_over(&house);
    let end = found.record.end.expect("found gone before it said why");
    assert_eq!(end.reason, END_QUIET, "{end:?}");
    assert_eq!(found.record.note, record.note);
    let program = Running::named(record.program.unwrap());
    assert!(!program.is_running(), "found gone before its program was");
    assert_eq!(
        house.left_of(&record.room),
        [format!("{}.json", record.room)]
    );
}

/// A room is no pane and a pane no room, in one state folder: neither
/// counts, lists, recovers or ends the other.
#[test]
fn a_room_is_in_no_list_and_no_count_of_the_terminals_beside_it() {
    let house = house();
    let panes = Panes::open(&house.home, &house.state, |_| {}).unwrap();
    let owner = panes.acquire(Duration::from_secs(5)).unwrap();
    let room = house.start(&[]);
    assert_eq!(panes.live().unwrap(), 0);
    let pane = panes
        .start(
            &owner,
            &StartRequest {
                pane: "p1".to_owned(),
                program: shell(),
                cwd: house.home.clone(),
                env: Vec::new(),
                size: hide_holder_protocol::Size { rows: 24, cols: 80 },
                theme: node_theme(),
            },
            &source(),
        )
        .unwrap();
    let hide_kit::panes::Started::Started(pane) = pane else {
        panic!("the pane did not start: {pane:?}");
    };
    let pane_holder = pane.holder.unwrap();
    assert_eq!(panes.live_ids().unwrap(), ["p1"]);
    assert_eq!(
        hide_kit::panes::live_holders(&house.state),
        [pane_holder.pid]
    );
    let reconciled = panes.reconcile(&owner, Duration::from_secs(10));
    assert_eq!(reconciled.panes.keys().collect::<Vec<_>>(), ["p1"]);
    assert_eq!(house.found(), [(room.room.clone(), true)]);

    // Each takes only its own opening.
    let deadline = || Instant::now() + HANG_LIMIT;
    let wrong = hide_holder_protocol::open(
        &layout::bot_room_socket(&house.state, &room.room),
        Vec::new(),
        deadline(),
    );
    assert!(
        matches!(&wrong, Err(OpenError::Refused(closed)) if closed.reason == CloseReason::HelloInvalid),
        "{wrong:?}"
    );
    let wrong = room::open(&layout::holder_socket(&house.state, "p1"), None, deadline());
    assert!(
        matches!(&wrong, Err(OpenError::Refused(closed)) if closed.reason == CloseReason::HelloInvalid),
        "{wrong:?}"
    );

    house.rooms.end(&room.room).unwrap();
    assert_eq!(pane_holder.judge(), Liveness::Runs, "the pane was ended");
    let room = house.start(&[]);
    panes.close(&owner, "p1").unwrap();
    assert_eq!(house.found(), [(room.room, true)], "the room was ended");
    assert_eq!(panes.live().unwrap(), 0);
}

/// A start that fails says why and leaves nothing of the room but its log.
#[test]
fn a_room_whose_program_cannot_start_says_why_and_leaves_nothing() {
    let house = house();
    let mut request = house.request(&[]);
    request.program = vec![house.home.join("no-such-agent").into()];
    let refused = house.rooms.start(&request, &source()).unwrap_err();
    assert!(refused.contains("the program could not start"), "{refused}");
    assert_eq!(house.found(), []);
    let left: Vec<_> = std::fs::read_dir(layout::bot_rooms(&house.state))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.ends_with(".log"))
        .collect();
    assert_eq!(left, Vec::<String>::new());
}

/// hided ends between the start and the room's word that it runs: the room
/// ends itself, since no record hided keeps names it yet.
#[test]
fn a_room_whose_starter_is_gone_before_it_runs_ends_itself() {
    let house = house();
    let request = house.request(&[]);
    let record = RoomRecord {
        format: room::RECORD_FORMAT,
        room: "left".to_owned(),
        owner: String::new(),
        started_at_unix_ms: 1,
        holder: None,
        program: None,
        note: String::new(),
        end: None,
    };
    let path = layout::bot_room_record(&house.state, "left");
    room::write_record(&path, &record).unwrap();
    let folder = hide_kit::holders::prepare(
        &house.home,
        current_version(),
        &source(),
        &Default::default(),
    )
    .unwrap();
    let mut command = ResidentCommand::new(&folder.program);
    command
        .arg("--socket")
        .arg(layout::bot_room_socket(&house.state, "left"))
        .arg("--cwd")
        .arg(&house.home)
        .arg("--log")
        .arg(layout::bot_room_log(&house.state, "left"))
        .args(["--id", "left", "--record"])
        .arg(&path)
        .arg("--lines")
        .arg(layout::bot_room_lines(&house.state, "left"))
        .arg("--")
        .args(&request.program);
    for (name, value) in &request.env {
        command.env(name, value);
    }
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    #[cfg(unix)]
    let lent = [std::os::fd::AsFd::as_fd(&writer)];
    #[cfg(windows)]
    let lent = [std::os::windows::io::AsHandle::as_handle(&writer)];
    let started = Identity::of(start_resident(&command, &lent).unwrap().pid);
    drop(writer);
    if let Some(started) = started {
        Running::named(started).wait_gone();
    }
    let left = room::read_record(&path).unwrap().unwrap();
    let end = left.end.unwrap();
    assert_eq!(
        (&*end.reason, &*end.detail),
        ("holder_failed", "its starter is gone")
    );
    if let Some(program) = left.program {
        Running::named(program).wait_gone();
    }
}

/// How much later a line reaches hided through a room than through the pipe
/// it came on before, and what a round trip takes, printed for the pull
/// request; not a check, since a busy machine decides both.
#[test]
#[ignore = "a measurement: run alone on a quiet machine with a release holder (docs/testing/holder-lanes.md)"]
fn measure_a_line_through_a_room_beside_a_plain_pipe() {
    const LINES: usize = 2000;
    const EVERY_US: u64 = 2000;
    let asks = format!("stamp {LINES} {EVERY_US}");
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
    };
    let late = |text: &str| -> Option<u64> {
        let at = text.strip_prefix("{\"at\":")?.split(',').next()?;
        Some(now().saturating_sub(at.parse().ok()?))
    };
    let say = |what: &str, mut late: Vec<u64>| {
        late.sort_unstable();
        let at = |part: f64| late[((late.len() - 1) as f64 * part) as usize] as f64 / 1000.0;
        println!(
            "{what}: {} lines, p50 {:.0} us, p95 {:.0} us, p99 {:.0} us, max {:.0} us",
            late.len(),
            at(0.5),
            at(0.95),
            at(0.99),
            at(1.0)
        );
    };
    let house = house();
    for round in 1..=3 {
        let request = house.request(&[]);
        let mut command = std::process::Command::new(&request.program[0]);
        command
            .args(&request.program[1..])
            .envs(request.env)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = OwnedChild::spawn_tied(&mut command).unwrap();
        let mut stdin = child.take_stdin().unwrap();
        stdin.write_all(format!("{asks}\n").as_bytes()).unwrap();
        let stdout = std::io::BufReader::new(child.take_stdout().unwrap());
        let direct: Vec<u64> = std::io::BufRead::lines(stdout)
            .filter_map(|line| late(&line.unwrap()))
            .take(LINES)
            .collect();
        drop(child);
        say(&format!("round {round}, pipe"), direct);

        let record = house.start(&[]);
        let mut client = house.connect(&record.room, None);
        // As hided reads it: a bounded read is a poll on Windows.
        client.stream.set_read_timeout(None).unwrap();
        client.say(&asks);
        let mut through = Vec::new();
        while through.len() < LINES {
            let line = client.line();
            through.extend(late(&String::from_utf8_lossy(&line.bytes)));
        }
        say(&format!("round {round}, room"), through);
        let mut trips = Vec::new();
        for _ in 0..500 {
            let begun = Instant::now();
            client.say("ping");
            client.until(&heard(4));
            trips.push(begun.elapsed().as_nanos() as u64);
        }
        say(&format!("round {round}, room round trip"), trips);
        house.rooms.end(&record.room).unwrap();
    }
}
