//! What hided and a bot's room say to each other, and the record a room is
//! found by.
//!
//! A bot's room is the holder program holding an agent that talks in lines on
//! three plain pipes, where a pane's holder keeps a terminal (docs/adr/0073).
//! It carries whole lines both ways between that program and the one hided
//! connected to it, keeps every line of the turn under way in a private
//! file, and lives on while hided ends and starts again.
//!
//! The frames are the holder protocol's ([`crate::read_frame`]) and so is
//! [`Closed`]; the messages and their version are the room's own, since a
//! room of an older build lives through an update and a pane's protocol
//! changes without it. The first message is hided's [`Hello`], kept to the
//! same bounds as a pane's ([`crate::HELLO_LIMIT`], [`crate::MAX_HELLO`]).
//!
//! Lines of both directions count in one sequence from 1, in the order the
//! room took them, and a connection is sent every one from the number it
//! asked for, its own lines among them, so what it is sent is the whole order
//! of the talk and a gap or a repeat shows in the numbers. The room sends a
//! live line from the same file it reads an old one from, so where the old
//! ones end and the live ones begin is only [`Welcome::next`].

use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Instant;

use hide_platform::fs::Access;
use hide_platform::fs::atomic::{WriteOptions, open_when_free, write_file};
use hide_platform::ipc::LocalStream;
use serde::{Deserialize, Serialize};

use crate::record::{Identity, MAX_RECORD};
use crate::{
    CloseReason, Closed, FrameError, MAX_HELLO, OpenError, Payload, kind, read_frame,
    write_frame_within,
};

/// The version of this protocol this build speaks, as a room and as hided.
/// A room keeps the version it was started with for its whole life, so a
/// later build goes on speaking every version a running room may have.
pub const VERSION: u16 = 1;

/// The longest line the room carries, without its line end. A `session/load`
/// replays a whole conversation as separate updates, so no single message of
/// an agent needs more; a longer one is a broken stream.
pub const MAX_LINE: usize = 8 * 1024 * 1024;

/// A line and its number and side.
const MAX_ROOM_FRAME: usize = MAX_LINE + 64;

/// What opens a room's [`Hello`], so a pane's node and a room refuse each
/// other at the first bytes.
const MAGIC: &[u8; 8] = b"HIDEROOM";

/// The kinds of the room's frames beside [`kind::HELLO`], [`kind::WELCOME`]
/// and [`kind::CLOSED`].
mod room_kind {
    /// One line, either way.
    pub const LINE: u8 = 0x02;
    pub const TAKEN: u8 = 0x03;
    pub const END: u8 = 0x05;
    pub const ENDED: u8 = 0x85;
}

/// Who wrote a line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    /// The room's program.
    Program,
    /// The hided connected then.
    Hided,
}

impl Side {
    pub fn code(self) -> u8 {
        match self {
            Self::Program => 0,
            Self::Hided => 1,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        [Self::Program, Self::Hided]
            .into_iter()
            .find(|side| side.code() == code)
    }
}

/// hided's first message on a connection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hello {
    /// The oldest and newest versions hided speaks.
    pub versions: (u16, u16),
    /// The number of the first line it wants, or `None` for the oldest line
    /// kept, which is where the turn under way begins.
    pub from: Option<u64>,
}

/// The room's answer to an accepted [`Hello`]: this connection holds the room
/// now, and the lines follow.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Welcome {
    /// The version both speak from here on.
    pub version: u16,
    /// Which connection this is: one more than the one it took over.
    pub generation: u64,
    /// The number of the first line hided has not said it took
    /// ([`ToRoom::Taken`]): where the turn under way begins.
    pub turn: u64,
    /// The number of the first line this connection is sent. Past [`turn`]
    /// on a connection that asked for the turn's start, lines of the turn
    /// were let go for want of room (docs/adr/0073); past the number asked
    /// for, that line is no longer kept.
    ///
    /// [`turn`]: Self::turn
    pub from: u64,
    /// The number the next new line gets: every line before it was already
    /// there when this connection opened.
    pub next: u64,
}

/// What hided sends after its hello. It lets go of the room by closing the
/// connection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ToRoom {
    /// One line for the program, without its line end.
    Line(Vec<u8>),
    /// Every line up to and including this number need not be kept any more.
    Taken(u64),
    /// End the program and everything it started, then the room.
    End,
}

/// One line the room carried.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    pub number: u64,
    pub side: Side,
    /// Without its line end.
    pub bytes: Vec<u8>,
}

/// What the room sends.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FromRoom {
    Welcome(Welcome),
    Line(Line),
    /// The program is over and every line it wrote was sent before this. Its
    /// detail is the last line of the program's error output, if any. The
    /// room stays, keeping its lines, until hided says [`ToRoom::End`], so a
    /// hided that ends before it took this in leaves it for the next.
    Ended(Closed),
    /// The room's last message on this connection. Where this connection
    /// asked for the end, its detail is the last line of the program's error
    /// output, or nothing.
    Closed(Closed),
}

/// A [`Closed`] a room sends, naming the room's own version.
pub fn closed(reason: CloseReason, detail: impl Into<String>) -> Closed {
    Closed {
        version: VERSION,
        ..Closed::new(reason, detail)
    }
}

fn check_line(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_LINE {
        return Err(format!(
            "a line of {} bytes is past the bound of {MAX_LINE}",
            bytes.len()
        ));
    }
    if bytes.contains(&b'\n') {
        return Err("a line holds a line end".to_owned());
    }
    Ok(())
}

fn write_frame(writer: &mut impl Write, kind: u8, parts: &[&[u8]]) -> io::Result<()> {
    write_frame_within(writer, kind, parts, MAX_ROOM_FRAME)
}

pub fn write_hello(writer: &mut impl Write, hello: &Hello) -> io::Result<()> {
    let mut payload = MAGIC.to_vec();
    payload.extend_from_slice(&hello.versions.0.to_le_bytes());
    payload.extend_from_slice(&hello.versions.1.to_le_bytes());
    payload.extend_from_slice(&hello.from.unwrap_or(0).to_le_bytes());
    write_frame(writer, kind::HELLO, &[&payload])
}

/// Reads a connection's first message. The caller bounds the time. What a
/// later version adds after the fields of this one is passed over, so a room
/// answers a newer hided's hello with the version both speak.
pub fn read_hello(reader: &mut impl Read) -> Result<Hello, FrameError> {
    let (kind, payload) = read_frame(reader, MAX_HELLO)?;
    let mut payload = Payload(&payload);
    if kind != kind::HELLO || payload.take(MAGIC.len())? != MAGIC {
        return Err(FrameError::Malformed(
            "the first message is not a hello to a bot's room".to_owned(),
        ));
    }
    let versions = (payload.u16()?, payload.u16()?);
    if versions.0 > versions.1 {
        return Err(FrameError::Malformed(format!(
            "the versions {}..{} are empty",
            versions.0, versions.1
        )));
    }
    Ok(Hello {
        versions,
        from: Some(payload.u64()?).filter(|from| *from != 0),
    })
}

/// The version a room answers `hello` with, or the [`Closed`] that refuses
/// it.
pub fn agree(hello: &Hello) -> Result<u16, Closed> {
    let (oldest, newest) = hello.versions;
    if (oldest..=newest).contains(&VERSION) {
        Ok(VERSION)
    } else {
        Err(closed(
            CloseReason::UnsupportedVersion,
            format!("hided speaks {oldest}..{newest}, this room {VERSION}"),
        ))
    }
}

pub fn write_to_room(writer: &mut impl Write, message: &ToRoom) -> io::Result<()> {
    match message {
        ToRoom::Line(bytes) => {
            check_line(bytes).map_err(|why| io::Error::new(io::ErrorKind::InvalidInput, why))?;
            write_frame(writer, room_kind::LINE, &[bytes])
        }
        ToRoom::Taken(through) => write_frame(writer, room_kind::TAKEN, &[&through.to_le_bytes()]),
        ToRoom::End => write_frame(writer, room_kind::END, &[]),
    }
}

pub fn read_to_room(reader: &mut impl Read) -> Result<ToRoom, FrameError> {
    let (kind, payload) = read_frame(reader, MAX_ROOM_FRAME)?;
    if kind == room_kind::LINE {
        check_line(&payload).map_err(FrameError::Malformed)?;
        return Ok(ToRoom::Line(payload));
    }
    let mut payload = Payload(&payload);
    let message = match kind {
        room_kind::TAKEN => ToRoom::Taken(payload.u64()?),
        room_kind::END => ToRoom::End,
        other => {
            return Err(FrameError::Malformed(format!(
                "an unknown message {other:#04x} to a bot's room"
            )));
        }
    };
    payload.end()?;
    Ok(message)
}

pub fn write_from_room(writer: &mut impl Write, message: &FromRoom) -> io::Result<()> {
    match message {
        FromRoom::Welcome(welcome) => {
            let mut payload = welcome.version.to_le_bytes().to_vec();
            for number in [welcome.generation, welcome.turn, welcome.from, welcome.next] {
                payload.extend_from_slice(&number.to_le_bytes());
            }
            write_frame(writer, kind::WELCOME, &[&payload])
        }
        FromRoom::Line(line) => {
            check_line(&line.bytes)
                .map_err(|why| io::Error::new(io::ErrorKind::InvalidInput, why))?;
            let mut header = line.number.to_le_bytes().to_vec();
            header.push(line.side.code());
            write_frame(writer, room_kind::LINE, &[&header, &line.bytes])
        }
        FromRoom::Ended(ended) => write_frame(writer, room_kind::ENDED, &[&ended.payload()]),
        FromRoom::Closed(closed) => write_frame(writer, kind::CLOSED, &[&closed.payload()]),
    }
}

pub fn read_from_room(reader: &mut impl Read) -> Result<FromRoom, FrameError> {
    let (kind, payload) = read_frame(reader, MAX_ROOM_FRAME)?;
    let mut payload = Payload(&payload);
    let message = match kind {
        kind::WELCOME => FromRoom::Welcome(Welcome {
            version: payload.u16()?,
            generation: payload.u64()?,
            turn: payload.u64()?,
            from: payload.u64()?,
            next: payload.u64()?,
        }),
        room_kind::LINE => {
            let number = payload.u64()?;
            let code = payload.u8()?;
            let side = Side::from_code(code).ok_or_else(|| {
                FrameError::Malformed(format!("a line of an unknown side {code}"))
            })?;
            let bytes = payload.rest_bounded("line", MAX_LINE)?;
            FromRoom::Line(Line {
                number,
                side,
                bytes,
            })
        }
        room_kind::ENDED => FromRoom::Ended(Closed::read(&mut payload)?),
        kind::CLOSED => FromRoom::Closed(Closed::read(&mut payload)?),
        other => {
            return Err(FrameError::Malformed(format!(
                "an unknown message {other:#04x} from a bot's room"
            )));
        }
    };
    payload.end()?;
    Ok(message)
}

/// Takes the room at `path` over: connects, says [`Hello`] and reads the
/// [`Welcome`], all by `deadline`. The stream it answers has no deadline of
/// its own, and the lines from [`Welcome::from`] come on it next.
pub fn open(
    path: &Path,
    from: Option<u64>,
    deadline: Instant,
) -> Result<(LocalStream, Welcome), OpenError> {
    let stream = LocalStream::connect_until(path, deadline).map_err(OpenError::Io)?;
    // The opening is bounded on a handle of its own; the connection goes on
    // past the deadline.
    let mut bounded = stream.duplicate();
    stream.clear_deadline();
    let hello = Hello {
        versions: (VERSION, VERSION),
        from,
    };
    write_hello(&mut bounded, &hello).map_err(OpenError::Io)?;
    match read_from_room(&mut bounded)? {
        FromRoom::Welcome(welcome) => Ok((stream, welcome)),
        FromRoom::Closed(closed) => Err(OpenError::Refused(closed)),
        FromRoom::Line(_) | FromRoom::Ended(_) => Err(OpenError::Protocol(FrameError::Malformed(
            "a line before the welcome".to_owned(),
        ))),
    }
}

/// The format of a [`RoomRecord`] this build writes and reads.
pub const RECORD_FORMAT: u64 = 1;

/// What a state folder keeps of a room, in a file of the room's own that
/// only this account reads. The starter writes it before the room starts and
/// the room writes itself and its program in once the program runs. A room
/// asked to end removes it; one that ends for any other reason writes that
/// reason in ([`Self::end`]), and one killed leaves it as it was, for the
/// next hided to find what became of the work. Whether the room runs is never
/// read from it: the lock of the room's listener says
/// (`hide_platform::ipc::listener_lives`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RoomRecord {
    /// [`RECORD_FORMAT`].
    pub format: u64,
    /// The room's id, which names its files.
    pub room: String,
    /// The state folder and the boot the room was started in, by the
    /// identity of the folder itself. Only where both are the reader's do
    /// [`Self::holder`] and [`Self::program`] name processes: after a reboot,
    /// or in a copy of the folder, their pids are other programs'.
    pub owner: String,
    pub started_at_unix_ms: u64,
    /// The room's process.
    pub holder: Option<Identity>,
    /// The process the program's whole tree runs under: on Unix the
    /// program's supervisor, on Windows the program
    /// (`hide_platform::process::OwnedChild::spawn_tied`).
    pub program: Option<Identity>,
    /// What the starter wants to know of the room when it finds it again.
    /// The room never reads it.
    pub note: String,
    /// Why the room ended without being asked to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<RoomEnd>,
}

/// Why a room ended that nobody asked to end.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RoomEnd {
    /// [`END_QUIET`], or the name of the [`CloseReason`] the room failed
    /// with.
    pub reason: String,
    /// What happened, for the log; never what the program wrote.
    pub detail: String,
}

/// Nobody held the room and its program said nothing for a day.
pub const END_QUIET: &str = "quiet";

/// The record at `path`; `None` when there is no file.
pub fn read_record(path: &Path) -> io::Result<Option<RoomRecord>> {
    let file = match open_when_free(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(MAX_RECORD as u64 + 1).read_to_end(&mut bytes)?;
    let invalid = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
    if bytes.len() > MAX_RECORD {
        return Err(invalid(format!(
            "the record is more than {MAX_RECORD} bytes"
        )));
    }
    #[derive(Deserialize)]
    struct Head {
        format: u64,
    }
    let head: Head = serde_json::from_slice(&bytes)?;
    if head.format != RECORD_FORMAT {
        return Err(invalid(format!(
            "the record is in format {}, and this build reads {RECORD_FORMAT}",
            head.format
        )));
    }
    Ok(Some(serde_json::from_slice(&bytes)?))
}

/// Replaces the record at `path` whole, private to this account.
pub fn write_record(path: &Path, record: &RoomRecord) -> io::Result<()> {
    let bytes = serde_json::to_vec(record)?;
    if bytes.len() > MAX_RECORD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "a record of {} bytes is more than {MAX_RECORD}",
                bytes.len()
            ),
        ));
    }
    write_file(path, &bytes, WriteOptions::UntilReboot(Access::Private)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_room(message: &ToRoom) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_to_room(&mut bytes, message).unwrap();
        bytes
    }

    fn from_room(message: &FromRoom) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_from_room(&mut bytes, message).unwrap();
        bytes
    }

    /// A room of this version may run for as long as its bot works, whatever
    /// build of Hide comes next, so its bytes are written out here and never
    /// change: a change is a version of its own.
    #[test]
    fn version_one_stays_what_it_is_on_the_wire() {
        let mut hello = Vec::new();
        write_hello(
            &mut hello,
            &Hello {
                versions: (1, 1),
                from: Some(7),
            },
        )
        .unwrap();
        assert_eq!(
            hello,
            b"\x15\0\0\0\x01HIDEROOM\x01\0\x01\0\x07\0\0\0\0\0\0\0"
        );
        let mut turn = Vec::new();
        write_hello(
            &mut turn,
            &Hello {
                versions: (1, 1),
                from: None,
            },
        )
        .unwrap();
        assert_eq!(turn, b"\x15\0\0\0\x01HIDEROOM\x01\0\x01\0\0\0\0\0\0\0\0\0");

        let sent = [
            (ToRoom::Line(b"{}".to_vec()), &b"\x03\0\0\0\x02{}"[..]),
            (ToRoom::Taken(9), b"\x09\0\0\0\x03\x09\0\0\0\0\0\0\0"),
            (ToRoom::End, b"\x01\0\0\0\x05"),
        ];
        for (message, bytes) in sent {
            assert_eq!(to_room(&message), bytes, "{message:?}");
            assert_eq!(read_to_room(&mut &bytes[..]).unwrap(), message);
        }

        let ended = Closed {
            exit_code: Some(3),
            ..closed(CloseReason::ProgramExited, "x")
        };
        let answered = [
            (
                FromRoom::Welcome(Welcome {
                    version: 1,
                    generation: 2,
                    turn: 3,
                    from: 4,
                    next: 5,
                }),
                &b"\x23\0\0\0\x81\x01\0\x02\0\0\0\0\0\0\0\x03\0\0\0\0\0\0\0\x04\0\0\0\0\0\0\0\x05\0\0\0\0\0\0\0"[..],
            ),
            (
                FromRoom::Line(Line {
                    number: 6,
                    side: Side::Program,
                    bytes: b"p".to_vec(),
                }),
                b"\x0b\0\0\0\x02\x06\0\0\0\0\0\0\0\0p",
            ),
            (
                FromRoom::Line(Line {
                    number: 7,
                    side: Side::Hided,
                    bytes: Vec::new(),
                }),
                b"\x0a\0\0\0\x02\x07\0\0\0\0\0\0\0\x01",
            ),
            (
                FromRoom::Ended(ended.clone()),
                b"\x0f\0\0\0\x85\x03\0\x01\0\x01\x03\0\0\0\0\0\x01\0x",
            ),
            (
                FromRoom::Closed(ended),
                b"\x0f\0\0\0\x83\x03\0\x01\0\x01\x03\0\0\0\0\0\x01\0x",
            ),
        ];
        for (message, bytes) in answered {
            assert_eq!(from_room(&message), bytes, "{message:?}");
            assert_eq!(read_from_room(&mut &bytes[..]).unwrap(), message);
        }
    }

    #[test]
    fn a_line_of_the_longest_length_goes_whole_and_a_longer_one_is_refused() {
        let longest = ToRoom::Line(vec![b'x'; MAX_LINE]);
        assert_eq!(read_to_room(&mut &to_room(&longest)[..]).unwrap(), longest);
        let answered = FromRoom::Line(Line {
            number: u64::MAX,
            side: Side::Program,
            bytes: vec![b'x'; MAX_LINE],
        });
        assert_eq!(
            read_from_room(&mut &from_room(&answered)[..]).unwrap(),
            answered
        );
        let mut none = Vec::new();
        for bytes in [vec![b'x'; MAX_LINE + 1], b"two\nlines".to_vec()] {
            assert!(write_to_room(&mut none, &ToRoom::Line(bytes)).is_err());
        }
        assert!(none.is_empty(), "a refused line was written in part");
    }

    /// The version is agreed at the first message: a hided that speaks this
    /// room's among others is answered, one that does not is told the room's.
    #[test]
    fn a_room_answers_every_hided_that_speaks_its_version() {
        let hello = |versions| Hello {
            versions,
            from: None,
        };
        assert_eq!(agree(&hello((1, 1))), Ok(1));
        assert_eq!(agree(&hello((1, 9))), Ok(1));
        let refused = agree(&hello((2, 9))).unwrap_err();
        assert_eq!(refused.reason, CloseReason::UnsupportedVersion);
        assert_eq!(refused.version, VERSION);
        // A newer hided's hello carries more than this version reads.
        let mut longer = Vec::new();
        write_frame(
            &mut longer,
            kind::HELLO,
            &[MAGIC, &[1, 0, 9, 0], &[0; 8], b"more"],
        )
        .unwrap();
        assert_eq!(read_hello(&mut &longer[..]).unwrap(), hello((1, 9)));
    }

    /// A pane's node and a room never take each other for their own.
    #[test]
    fn a_panes_hello_is_no_rooms_and_a_rooms_is_no_panes() {
        let mut pane = Vec::new();
        crate::write_opening(
            &mut pane,
            &crate::Opening::Hello(crate::Hello::current(Vec::new())),
        )
        .unwrap();
        assert!(matches!(
            read_hello(&mut &pane[..]),
            Err(FrameError::Malformed(_))
        ));
        let mut room = Vec::new();
        write_hello(
            &mut room,
            &Hello {
                versions: (1, 1),
                from: None,
            },
        )
        .unwrap();
        assert!(matches!(
            crate::read_opening(&mut &room[..]),
            Err(FrameError::Malformed(_))
        ));
    }

    #[test]
    fn a_record_reads_back_and_one_of_another_format_or_cut_off_says_why() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("r.json");
        assert!(read_record(&path).unwrap().is_none(), "no file, no record");
        let record = RoomRecord {
            format: RECORD_FORMAT,
            room: "r".to_owned(),
            owner: "1:2".to_owned(),
            started_at_unix_ms: 3,
            holder: Some(Identity { pid: 4, started: 5 }),
            program: Some(Identity { pid: 6, started: 7 }),
            note: "{\"thread\":1}".to_owned(),
            end: None,
        };
        write_record(&path, &record).unwrap();
        assert_eq!(read_record(&path).unwrap(), Some(record.clone()));
        let over = RoomRecord {
            end: Some(RoomEnd {
                reason: END_QUIET.to_owned(),
                detail: "nobody came".to_owned(),
            }),
            ..record.clone()
        };
        write_record(&path, &over).unwrap();
        assert_eq!(read_record(&path).unwrap(), Some(over));
        write_record(&path, &record).unwrap();
        let longer = RoomRecord {
            note: "n".repeat(MAX_RECORD),
            ..record.clone()
        };
        assert!(write_record(&path, &longer).is_err());
        assert_eq!(read_record(&path).unwrap(), Some(record));
        for bytes in [&b"{\"format\":2,\"room\":1}"[..], b"{\"format\":1,", b""] {
            std::fs::write(&path, bytes).unwrap();
            assert!(read_record(&path).is_err(), "{bytes:?} was read");
        }
    }
}
