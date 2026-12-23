//! What a machine tells the machines that may open it of its own work: the
//! body of [`crate::core::CoreMessage::Work`] (PRD device-connect-iroh D-50,
//! B49).
//!
//! Its agent rows, and its own mission, automation and Hide Bot lines, that
//! wait on a person or are to read (mission-135 peer, mission-181), each as
//! its counts and the first rows with bounded text. The sending core reads it
//! from its one notice list (`hide_core::peer_work::told`); the receiving
//! core keeps it only when [`valid`] holds. Every field after the first
//! three is one an older reader skips: a list from a build before `lines`
//! has none, and that machine is shown and counted by its agent rows alone;
//! one from a build before `done_lines` has none to read. The two groups'
//! lines are two lists because a build before `done_lines` refuses a list
//! whose `lines` are more than its `lines_needs_you`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most agent rows, and the most lines of a group, one machine tells, the
/// ones on top of its own lists; the counts say how many there are.
pub const MAX_ROWS: usize = 64;

const MAX_ID_BYTES: usize = 256;
/// The longest title, kind, place, mark or status code a row or line carries.
pub const MAX_NAME_CHARS: usize = 160;
/// The longest sentence a row or line carries.
pub const MAX_DETAIL_CHARS: usize = 400;
/// The longest word a line's kind is.
const MAX_KIND_BYTES: usize = 16;
/// The most bytes a row's line, and its turn, take, each written as JSON: a
/// row past it goes without, and reads as a build before them.
pub const MAX_ROW_LINE_BYTES: usize = 1024;
/// The most bytes one mission line's mission takes, written as JSON: a
/// mission past it goes without, and its line says its kind.
pub const MAX_LINE_MISSION_BYTES: usize = 16 * 1024;
/// The most bytes a line's reply takes, written as JSON: a reply past it goes
/// without, and its line says its kind.
pub const MAX_LINE_REPLY_BYTES: usize = 4 * 1024;
/// The most bytes the missions of one list take together, which a sender
/// keeps to so the list stays well within one message
/// ([`crate::frame::MAX_MESSAGE`]); a line past it goes without its mission.
pub const LINE_MISSIONS_BUDGET: usize = 128 * 1024;

/// The groups a machine tells of: the ones a person acts on.
pub const GROUPS: [&str; 2] = ["needs_you", "done"];

/// The kinds of line a machine of this build tells: the place its own list
/// puts it in, as its notice names it (`hide:<kind>`). A receiver takes a
/// kind it does not know as a line of that machine all the same.
pub const LINE_KINDS: [&str; 3] = ["mission", "automation", "bot"];

/// One agent row of a machine's own work that waits on a person or is done.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[schemars(rename = "PeerWorkRow")]
pub struct WorkRow {
    /// The work's id on its own machine: the pane its core knows it by. The
    /// machine that opens the row hands it back to say which work to show.
    pub id: String,
    /// `needs_you` or `done`.
    pub group: String,
    pub title: String,
    pub agent_kind: String,
    /// `project · branch`, or the project alone for a plain folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// The row's mark, as its own machine draws it.
    pub mark: String,
    pub status_code: String,
    /// The sentence its own core chose for the row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// An ask its operator read and has not answered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_at_unix_ms: Option<u64>,
    /// When its ask began, else when it last changed: the time its machine's
    /// own lists stand its own lines among its rows by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_since_unix_ms: Option<u64>,
    /// Where its task stands in its machine's 태스크 list, as one key that
    /// sorts as text (`tasks::Standing::key`), as its phones receive it. Both
    /// are absent from a build before them, whose rows keep the told order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing: Option<String>,
    /// The row's second line as its machine's phones receive it (the
    /// phone's row `line`: its text, mode, tone, pull request and subject),
    /// and with it the rest of what the shared row rules read to word it
    /// (`detailLine`, `lineText`): its turn, what it waits on and how many,
    /// and what its last turn left. Each is absent, or zero, when the row
    /// has none and from a build before them; `line` and `turn` are at most
    /// [`MAX_ROW_LINE_BYTES`] each, and a row past it carries neither.
    /// Their shapes are hide-core's (`tally::phone::Line`,
    /// `AgentTurnSnapshot`), carried whole: a change there is a change to
    /// this wire, which a reader of another build must survive by drawing
    /// the row as from a build that told none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<serde_json::Value>,
    /// What it asks the operator, as its machine's raised rows draw it on
    /// their second line (`state.ask`: the verb, its words, how many more and
    /// its subject); absent when it asks nothing and from a build before it,
    /// at most [`MAX_ROW_LINE_BYTES`]. Its shape is hide-core's
    /// (`agent_state::turn::Ask`), carried whole: a change there is a change
    /// to this wire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub wait_count: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub wait_subagents: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub background_left: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub children_left: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub subagents_left: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub asks_behind: u64,
}

fn is_zero_u64(number: &u64) -> bool {
    *number == 0
}

/// Whether `value` is a JSON object of at most `bytes` bytes.
fn small_object(value: &serde_json::Value, bytes: usize) -> bool {
    value.is_object() && serde_json::to_vec(value).is_ok_and(|written| written.len() <= bytes)
}

/// One of a machine's own mission, automation or Hide Bot lines in its
/// 내 차례 or its 읽을 것, as that machine words it.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[schemars(rename = "PeerWorkLine")]
pub struct WorkLine {
    /// What the line is about there ([`LINE_KINDS`]).
    pub kind: String,
    /// Its id there: a mission's, an automation's or a Hide Bot question's
    /// (`desk:<thread>:<item>`), the one its notice names it by; in 읽을 것, a
    /// thread's (`desk:<thread>`) or an automation's with the ended run
    /// (`<automation>:<run>`). The machine that opens the line hands the two
    /// back to say what to show.
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Since when it waits, when its core knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_at_unix_ms: Option<u64>,
    /// The project it works in, as its own row names it, or the bot whose
    /// thread a reply is in; absent when it names none, and from a build
    /// before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// A mission line's mission as its machine's phones receive it (the
    /// phone's missions frame item), which the shared mission rules read to
    /// word what it asks in the reader's own language; at most
    /// [`MAX_LINE_MISSION_BYTES`], absent past it and from a build before it.
    /// Its shape is hide-core's (`tally::phone::PhoneMission`), carried
    /// whole: a change there is a change to this wire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission: Option<serde_json::Value>,
    /// What a Hide Bot thread asks as its own row there reads it: `ask`,
    /// `device_bot` and `lost` as its machine's phones receive them
    /// (hide-core's `PhoneBotAsk`), and `bot`, the name of the bot whose room
    /// it is in, absent where the title is that name. The reader words it by
    /// the rule of its own rows; `detail` keeps its notice's words, which a
    /// build before it draws. At most [`MAX_ROW_LINE_BYTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<serde_json::Value>,
    /// The mark its own row there wears when its group alone does not say
    /// it: a thread's reply to read, finished (`done`) or cut (`unread`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// A thread's last reply as its own row reads it (`summary` and
    /// `preview` of hide-core's `DeskThreadRow`, a session it started already
    /// named), which the reader words by the rule of its own rows; at most
    /// [`MAX_LINE_REPLY_BYTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<serde_json::Value>,
    /// An automation's ended run as its machine's phones receive it
    /// (hide-core's `PhoneRun`), which says how it ended by the rule of the
    /// reader's own rows; at most [`MAX_ROW_LINE_BYTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<serde_json::Value>,
}

/// What one machine tells: how many of its own top agent rows stand in
/// Needs You and in Done and the first [`MAX_ROWS`] of them, and how many of
/// its own lines stand in each and the newest [`MAX_ROWS`] of those, all in
/// the order its own lists stand them. The reader stands the lines among the
/// rows by the rule of those lists, which its own lists follow too.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
pub struct Told {
    pub needs_you: u32,
    pub done: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<WorkRow>,
    /// How many of its own lines stand in Needs You: absent from a build
    /// before them, which tells none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lines_needs_you: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<WorkLine>,
    /// How many of its own lines stand in Done: absent from a build before
    /// them, which tells none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lines_done: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub done_lines: Vec<WorkLine>,
}

fn is_zero(number: &u32) -> bool {
    *number == 0
}

/// Whether `told` is what a machine may tell: bounded, each row in a group
/// a machine tells of, no work twice, every line one short word of a kind
/// and an id, and no line twice in its group. A receiver keeps nothing of a list that is
/// not, whoever sent it.
pub fn valid(told: &Told) -> bool {
    let mut ids = std::collections::HashSet::new();
    let name = |text: &str| text.chars().count() <= MAX_NAME_CHARS;
    let detail =
        |text: Option<&str>| text.is_none_or(|text| text.chars().count() <= MAX_DETAIL_CHARS);
    let id = |id: &str| !id.is_empty() && id.len() <= MAX_ID_BYTES;
    let rows = told.rows.len() <= MAX_ROWS
        && told.rows.iter().all(|row| {
            id(&row.id)
                && ids.insert(row.id.as_str())
                && GROUPS.contains(&row.group.as_str())
                && name(&row.title)
                && name(&row.agent_kind)
                && row.place.as_deref().is_none_or(name)
                && name(&row.mark)
                && name(&row.status_code)
                && detail(row.detail.as_deref())
                && row
                    .line
                    .as_ref()
                    .is_none_or(|line| small_object(line, MAX_ROW_LINE_BYTES))
                && row
                    .turn
                    .as_ref()
                    .is_none_or(|turn| small_object(turn, MAX_ROW_LINE_BYTES))
                && row
                    .ask
                    .as_ref()
                    .is_none_or(|ask| small_object(ask, MAX_ROW_LINE_BYTES))
                && row.wait.as_deref().is_none_or(name)
                && row.standing.as_deref().is_none_or(name)
        });
    let lines = |lines: &[WorkLine], count: u32| {
        let mut told = std::collections::HashSet::new();
        lines.len() <= MAX_ROWS
            && lines.len() <= count as usize
            && lines.iter().all(|line| {
                !line.kind.is_empty()
                    && line.kind.len() <= MAX_KIND_BYTES
                    && line
                        .kind
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
                    && id(&line.id)
                    && told.insert((line.kind.clone(), line.id.clone()))
                    && name(&line.title)
                    && detail(line.detail.as_deref())
                    && line.place.as_deref().is_none_or(name)
                    && line.mark.as_deref().is_none_or(name)
                    && line
                        .ask
                        .as_ref()
                        .is_none_or(|ask| small_object(ask, MAX_ROW_LINE_BYTES))
                    && line
                        .reply
                        .as_ref()
                        .is_none_or(|reply| small_object(reply, MAX_LINE_REPLY_BYTES))
                    && line
                        .run
                        .as_ref()
                        .is_none_or(|run| small_object(run, MAX_ROW_LINE_BYTES))
                    && line.mission.as_ref().is_none_or(|mission| {
                        line.kind == "mission"
                            && mission.get("id").and_then(serde_json::Value::as_str)
                                == Some(line.id.as_str())
                            && serde_json::to_vec(mission)
                                .is_ok_and(|bytes| bytes.len() <= MAX_LINE_MISSION_BYTES)
                    })
            })
    };
    rows && lines(&told.lines, told.lines_needs_you) && lines(&told.done_lines, told.lines_done)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(id: &str, group: &str) -> WorkRow {
        WorkRow {
            id: id.to_owned(),
            group: group.to_owned(),
            title: "t".into(),
            agent_kind: "claude".into(),
            place: None,
            mark: "turn".into(),
            status_code: "question".into(),
            detail: None,
            read: false,
            changed_at_unix_ms: None,
            ..Default::default()
        }
    }

    fn line(kind: &str, id: &str) -> WorkLine {
        WorkLine {
            kind: kind.to_owned(),
            id: id.to_owned(),
            title: "Fix the bug".into(),
            changed_at_unix_ms: Some(7),
            ..Default::default()
        }
    }

    fn told(rows: Vec<WorkRow>, lines: Vec<WorkLine>) -> Told {
        Told {
            needs_you: rows.len() as u32,
            done: 0,
            rows,
            lines_needs_you: lines.len() as u32,
            lines,
            ..Default::default()
        }
    }

    #[test]
    fn a_list_no_machine_tells_is_refused() {
        assert!(valid(&told(vec![row("w1:p1", "needs_you")], Vec::new())));
        // A group no machine tells of, the same work twice, no id.
        assert!(!valid(&told(vec![row("w1:p1", "working")], Vec::new())));
        assert!(!valid(&told(
            vec![row("w1:p1", "done"), row("w1:p1", "done")],
            Vec::new()
        )));
        assert!(!valid(&told(vec![row("", "done")], Vec::new())));
        let mut long = row("w1:p1", "done");
        long.detail = Some("x".repeat(MAX_DETAIL_CHARS + 1));
        assert!(!valid(&told(vec![long], Vec::new())));
        // A row's line is a small object.
        let mut lined = row("w1:p1", "needs_you");
        lined.line = Some(json!({"text": "", "mode": "request", "tone": "warning"}));
        lined.wait_count = 2;
        assert!(valid(&told(vec![lined.clone()], Vec::new())));
        lined.line = Some(json!({"text": "x".repeat(MAX_ROW_LINE_BYTES)}));
        assert!(!valid(&told(vec![lined.clone()], Vec::new())));
        lined.line = Some(json!("request"));
        assert!(!valid(&told(vec![lined], Vec::new())));
        assert!(!valid(&told(
            (0..=MAX_ROWS)
                .map(|at| row(&format!("p{at}"), "done"))
                .collect(),
            Vec::new()
        )));
    }

    #[test]
    fn a_line_is_one_kind_and_id_once_within_its_count() {
        let lines = vec![
            line("mission", "mission-1"),
            line("automation", "mission-1"),
        ];
        assert!(valid(&told(Vec::new(), lines)));
        // A kind a later build tells is still a line of that machine.
        assert!(valid(&told(Vec::new(), vec![line("pull_request", "7")])));
        assert!(!valid(&told(
            Vec::new(),
            vec![line("mission", "m"), line("mission", "m")]
        )));
        assert!(!valid(&told(Vec::new(), vec![line("Mission!", "m")])));
        assert!(!valid(&told(Vec::new(), vec![line("mission", "")])));
        // A mission line carries its own mission, within its bytes.
        let mut carried = line("mission", "m");
        carried.place = Some("herdr-ide".into());
        carried.mission = Some(json!({"id": "m", "title": "Fix the bug"}));
        assert!(valid(&told(Vec::new(), vec![carried.clone()])));
        let mut other = carried.clone();
        other.mission = Some(json!({"id": "n"}));
        assert!(!valid(&told(Vec::new(), vec![other])));
        let mut bot = carried.clone();
        bot.kind = "bot".into();
        assert!(!valid(&told(Vec::new(), vec![bot])));
        let mut long = carried;
        long.mission = Some(json!({"id": "m", "title": "x".repeat(MAX_LINE_MISSION_BYTES)}));
        assert!(!valid(&told(Vec::new(), vec![long])));
        let mut uncounted = told(Vec::new(), vec![line("mission", "m")]);
        uncounted.lines_needs_you = 0;
        assert!(!valid(&uncounted));
        assert!(!valid(&told(
            Vec::new(),
            (0..=MAX_ROWS)
                .map(|at| line("bot", &format!("q{at}")))
                .collect()
        )));
    }

    /// Mixed builds: a list from a build before the lines reads as no
    /// lines, and a build before them reads a list with lines as its agent
    /// rows alone, the shape it had.
    #[test]
    fn the_lines_are_fields_an_older_reader_skips() {
        let older = json!({"needs_you": 1, "done": 0, "rows": [row("w1:p1", "needs_you")]});
        let read: Told = serde_json::from_value(older).unwrap();
        assert_eq!((read.lines_needs_you, read.lines.len()), (0, 0));
        assert!(valid(&read));

        /// `Told` as a build before the lines had it.
        #[derive(Debug, Deserialize, PartialEq)]
        struct Before {
            needs_you: u32,
            done: u32,
            #[serde(default)]
            rows: Vec<WorkRow>,
        }
        let newer = told(vec![row("w1:p1", "needs_you")], vec![line("mission", "m")]);
        let read: Before = serde_json::from_value(serde_json::to_value(&newer).unwrap()).unwrap();
        assert_eq!(
            read,
            Before {
                needs_you: 1,
                done: 0,
                rows: vec![row("w1:p1", "needs_you")],
            }
        );
        // A list with no lines is the bytes a build before them sent.
        let plain = told(vec![row("w1:p1", "needs_you")], Vec::new());
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            json!({"needs_you": 1, "done": 0, "rows": [serde_json::to_value(row("w1:p1", "needs_you")).unwrap()]})
        );
    }

    /// mission-181, mixed builds: a build before the lines to read takes a
    /// list that has them as it took one before, by its own rule for `lines`,
    /// and its list reads here as having none.
    #[test]
    fn the_lines_to_read_are_fields_an_older_reader_skips() {
        /// A line and `Told` as the build before the lines to read had them.
        #[derive(Debug, Deserialize, PartialEq, Serialize)]
        struct LineBefore {
            kind: String,
            id: String,
            title: String,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            detail: Option<String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            changed_at_unix_ms: Option<u64>,
        }
        #[derive(Debug, Deserialize, PartialEq, Serialize)]
        struct Before {
            needs_you: u32,
            done: u32,
            #[serde(default)]
            rows: Vec<WorkRow>,
            #[serde(default)]
            lines_needs_you: u32,
            #[serde(default)]
            lines: Vec<LineBefore>,
        }
        let asks = || LineBefore {
            kind: "bot".into(),
            id: "desk:7:12".into(),
            title: "Fix the bug".into(),
            detail: None,
            changed_at_unix_ms: Some(7),
        };
        let mut reply = line("bot", "desk:9");
        reply.mark = Some("unread".into());
        reply.reply = Some(json!({"summary": "Fixed.", "preview": null}));
        let newer = Told {
            lines_done: 2,
            done_lines: vec![reply, line("automation", "migrate")],
            ..told(vec![row("w1:p1", "done")], vec![line("bot", "desk:7:12")])
        };
        assert!(valid(&newer));
        let read: Before = serde_json::from_value(serde_json::to_value(&newer).unwrap()).unwrap();
        assert_eq!((read.needs_you, read.done, read.rows.len()), (1, 0, 1));
        assert_eq!(read.lines, [asks()]);
        // Its rule, which a line more in `lines` would break for the whole list.
        assert!(read.lines.len() <= read.lines_needs_you as usize);

        // The other way: what that build sends.
        let older = Before {
            needs_you: 0,
            done: 0,
            rows: Vec::new(),
            lines_needs_you: 1,
            lines: vec![asks()],
        };
        let read: Told = serde_json::from_value(serde_json::to_value(&older).unwrap()).unwrap();
        assert!(valid(&read));
        assert_eq!((read.lines_done, read.done_lines.len()), (0, 0));
        // A list with none to read is the bytes that build sent.
        assert_eq!(
            serde_json::to_value(told(Vec::new(), vec![line("bot", "desk:7:12")])).unwrap(),
            json!({"needs_you": 0, "done": 0, "lines_needs_you": 1, "lines": [asks()]})
        );
    }

    /// Every row and line a list may hold, each as long as Korean words make
    /// it, with the missions' whole budget, is one message: a longer one
    /// would be refused with everything in it. The lines to read are replies,
    /// the longest a line tells: its words after its summary (`reply` in
    /// `hide_core::peer_work`).
    #[test]
    fn the_fullest_list_is_one_message() {
        let name = "가".repeat(MAX_NAME_CHARS);
        let detail = "가".repeat(MAX_DETAIL_CHARS);
        let shape = json!({"text": "x".repeat(MAX_ROW_LINE_BYTES - 11)});
        let rows = (0..MAX_ROWS)
            .map(|at| WorkRow {
                title: name.clone(),
                place: Some(name.clone()),
                detail: Some(detail.clone()),
                line: Some(shape.clone()),
                turn: Some(shape.clone()),
                ask: Some(shape.clone()),
                changed_at_unix_ms: Some(u64::MAX),
                request_since_unix_ms: Some(u64::MAX),
                standing: Some("9".repeat(MAX_NAME_CHARS)),
                ..row(&format!("w1:p{at}"), "needs_you")
            })
            .collect();
        let lines = |said: WorkLine| -> Vec<WorkLine> {
            (0..MAX_ROWS)
                .map(|at| WorkLine {
                    id: format!("{at:0>MAX_ID_BYTES$}"),
                    title: name.clone(),
                    place: Some(name.clone()),
                    ..said.clone()
                })
                .collect()
        };
        let asks = lines(WorkLine {
            detail: Some(detail.clone()),
            ask: Some(shape.clone()),
            ..line("bot", "")
        });
        let replies = lines(WorkLine {
            mark: Some("unread".into()),
            reply: Some(json!({
                "summary": detail,
                "preview": {"kind": "handed", "name": name, "line": detail},
            })),
            ..line("bot", "")
        });
        let full = Told {
            lines_done: MAX_ROWS as u32,
            done_lines: replies,
            ..told(rows, asks)
        };
        assert!(valid(&full));
        let bytes = serde_json::to_vec(&full).unwrap().len();
        // Its envelope, the message's own fields, is a few hundred bytes.
        assert!(bytes + LINE_MISSIONS_BUDGET + 1024 <= crate::frame::MAX_MESSAGE);
    }

    #[test]
    fn the_lines_to_read_are_held_to_the_same_bounds() {
        let done = |count: u32, lines: Vec<WorkLine>| Told {
            lines_done: count,
            done_lines: lines,
            ..Default::default()
        };
        assert!(valid(&done(70, vec![line("bot", "desk:9")])));
        assert!(!valid(&done(0, vec![line("bot", "desk:9")])));
        assert!(!valid(&done(
            2,
            vec![line("bot", "desk:9"), line("bot", "desk:9")]
        )));
        let mut long = line("bot", "desk:9");
        long.reply = Some(json!({"summary": "x".repeat(MAX_LINE_REPLY_BYTES)}));
        assert!(!valid(&done(1, vec![long])));
        assert!(!valid(&done(
            100,
            (0..=MAX_ROWS)
                .map(|at| line("bot", &format!("desk:{at}")))
                .collect()
        )));
        // An automation stopped with an ended run to read is a line of each.
        let mut both = done(1, vec![line("automation", "a")]);
        both.lines_needs_you = 1;
        both.lines = vec![line("automation", "a")];
        assert!(valid(&both));
    }
}
