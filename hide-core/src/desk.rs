//! Desk (PRD Desk 1차): the operator talks to an agent of their choice over
//! ACP, and that agent starts and follows real sessions through the `hide`
//! CLI. The ACP boundary is `hide-desk`; the core owns the conversation,
//! the choices, the approvals and the one Desk process (`runtime/desk.rs`),
//! and `hided` installs the [`DeskPlatform`] that gives the process its
//! identity.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::latest_file::{LatestFile, read_or_set_aside};
use crate::model::{
    DeskChoiceSnapshot, DeskCompaction, DeskItem, DeskNotice, DeskSelection, DeskSettings,
    DeskTurnLine,
};

pub(crate) mod bots;
pub(crate) mod carry;
pub(crate) mod left_rooms;
pub(crate) use carry::{Carry, Summary};
pub(crate) mod thread_store;

pub use hide_desk::AdapterId;

/// What `hided` provides Desk: the capability its process acts with, and
/// where it runs from. Every call may touch the disk, so the core makes them
/// on Desk's worker, never under the runtime lock.
pub trait DeskPlatform: Send + Sync {
    /// Issues a capability for a seat's process about to start under
    /// `grant`, acting as `hide:desk:<grant>`
    /// ([`crate::workspace_control::desk_caller_id`]); its reference file is
    /// what the process's `hide` presents. It is refused until
    /// [`DeskPlatform::bind`] names the process.
    fn issue(&self, grant: u64) -> Result<DeskCredential, String>;
    /// Binds the capability to the process that started, so it is valid
    /// while that process runs and never for another.
    fn bind(&self, credential: &DeskCredential, pid: u32, started: u64) -> Result<(), String>;
    /// Gives the process of a room this Hide took over the capability it had
    /// under the earlier one again: at the same reference, which its
    /// environment names by `nonce`, acting as the same `hide:desk:<grant>`,
    /// and bound to it at once. Asked only for a room this Hide holds a
    /// connection to (`left_rooms`), never for a record alone.
    fn issue_again(
        &self,
        grant: u64,
        nonce: &str,
        pid: u32,
        started: u64,
    ) -> Result<DeskCredential, String>;
    /// Ends the capability: the process ended or is about to.
    fn revoke(&self, credential: &DeskCredential);
    fn places(&self) -> DeskPlaces;
    /// Where the processes run: this state folder's bot rooms, and the
    /// holder program that comes with this build (docs/adr/0073).
    fn house(&self) -> Result<hide_desk::host::House, String>;
}

/// The context a Desk capability carries: Hide's own `hide:desk` identity on
/// `node`, with no checkout ([`crate::workspace_control::DESK_CALLER`]).
pub fn desk_context(node: &str) -> crate::workspace_control::Context {
    let caller = crate::workspace_control::DESK_CALLER;
    crate::workspace_control::Context {
        device_id: node.into(),
        workspace_id: caller.into(),
        checkout_id: caller.into(),
        checkout_path: String::new(),
    }
}

/// `text` with each chip `mentions` names read as `@<name>`, as a window
/// draws it (`namedMention` in `web/src/desk.ts`): a thread's row and
/// `hide thread read` show the operator's words, not the chips' marks
/// (`@<kind>(<id> <name>)`).
pub fn named_text(text: &str, mentions: &[crate::model::DeskMention]) -> String {
    use crate::model::DeskMentionKind;
    mentions.iter().fold(text.to_owned(), |text, mention| {
        let kind = match mention.kind {
            DeskMentionKind::Session => "session",
            DeskMentionKind::Project => "project",
            DeskMentionKind::Thread => "thread",
        };
        text.replace(
            &format!("@{kind}({} {})", mention.id, mention.name),
            &format!("@{}", mention.name),
        )
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeskCredential {
    /// The reference file the process's `HIDE_CAP_REF` names.
    pub reference: PathBuf,
    pub nonce: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeskPlaces {
    /// Where adapters are installed (`hide_kit::layout::desk_adapters`).
    pub adapters: PathBuf,
    /// Desk's own folder (`hide_kit::layout::desk_dir`).
    pub desk: PathBuf,
    /// The folder of the `hide` program the Desk agent runs.
    pub hide_dir: PathBuf,
}

/// Items other than child-session ends in the live tail. Older items move to parts.
pub(crate) const MAX_ITEMS: usize = 500;
/// Child-session ends can arrive together when a thread's body loads, at
/// most one per ledger registration. Keep room for that batch. Older ends
/// move to parts first beyond it, retaining their placement.
pub(crate) const MAX_END_ITEMS: usize = crate::coordination::AGENT_LIMIT;
/// Text the conversation keeps, summed over its items.
pub(crate) const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
/// One message's text; a longer message is refused.
pub(crate) const MAX_MESSAGE_BYTES: usize = 64 * 1024;
/// Mentions one message names.
pub(crate) const MAX_MENTIONS: usize = 16;
/// The conversation carried to the next agent on a switch; the oldest part
/// is left behind.
pub(crate) const MAX_CARRIED_BYTES: usize = 64 * 1024;
/// One reply's text; the rest of a longer reply is cut.
pub(crate) const MAX_REPLY_BYTES: usize = 256 * 1024;

/// Lines one turn keeps besides its words (`DeskItem::Reply::lines`): a Desk
/// turn reads and hands off, so a few dozen calls is a long one, and a
/// hundred keeps any ordinary turn whole; past it the oldest go first and
/// the turn counts them (`lines_cut`), so its gray line says so.
pub(crate) const MAX_TURN_LINES: usize = 100;
/// The bytes one turn's lines hold, which the reply being written resends
/// with each chunk (`desk_live`); past it the oldest go first.
pub(crate) const MAX_TURN_LINE_BYTES: usize = 128 * 1024;
/// Lines in the live tail and their bytes. Roll the oldest replies into parts
/// with their lines intact before either total can grow further.
pub(crate) const MAX_RECORD_LINES: usize = 1000;
pub(crate) const MAX_RECORD_LINE_BYTES: usize = 1024 * 1024;
/// A letter Desk sent or a thread received, as its band opens to it; a
/// longer one is cut with `…`.
pub(crate) const MAX_LETTER_BYTES: usize = 4 * 1024;
/// What a thread's agent typed into a session's prompt, as its line keeps
/// it (PRD Hide Bot 2 B17); a longer one is cut with `…`.
pub(crate) const MAX_ANSWERED_BYTES: usize = 512;
/// A mission's question as the operator's answer to it keeps it
/// (`DeskItem::MissionAnswer`); a longer one is cut with `…`. The answer
/// itself is held to the mission's own cap (`missions::ANSWER_LIMIT`).
pub(crate) const MAX_MISSION_QUESTION_BYTES: usize = 512;
/// One thought's words; a longer thought is cut with `…`.
pub(crate) const MAX_THOUGHT_BYTES: usize = 2 * 1024;
/// One line at most, whatever its kind, so the turn's byte cap always has a
/// line it can drop and never keeps one larger than itself: a kept call is
/// built to fit (its parts below add up under it), a thought is cut shorter,
/// and a line read from a saved record past it is dropped and counted.
pub(crate) const MAX_LINE_BYTES: usize = 16 * 1024;
/// Progress text leaves room in the line for its ACP fields and truncation mark.
const MAX_PROGRESS_TEXT_BYTES: usize = MAX_LINE_BYTES - 256;
/// A call's title, its inputs together and its place; longer ones are cut
/// with `…`.
const MAX_CALL_TEXT_BYTES: usize = 2 * 1024;
/// A call's id, kind and status: short words an agent never makes long.
const MAX_CALL_WORD_BYTES: usize = 256;
/// The file changes a call keeps whole, their old and new text together, for
/// the `+n −m` its line counts; a change past what is left keeps only its
/// path, in the call's places.
const MAX_CALL_DIFF_BYTES: usize = 8 * 1024;

/// The inputs a call keeps, the ones a line names it by (`subjectOf` and
/// `commandOf` in `web/src/desk.ts`): a command, under `command` whichever
/// word its agent used (`hide_session::calls::with_command`), a term, a
/// place.
const CALL_INPUTS: [&str; 13] = [
    "command",
    "pattern",
    "query",
    "q",
    "regex",
    "glob",
    "url",
    "path",
    "file_path",
    "filepath",
    "searchpath",
    "directorypath",
    "directory",
];

/// `text` cut on a character at `max` bytes, ending with `…` when cut.
pub(crate) fn cut_text(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// A tool call as a turn's line keeps it (`DeskTurnLine::Tool`): the ACP
/// `tool_call` a session's thread holds, its updates merged, with only what
/// its line shows (its id, title, kind and status, the inputs that name it,
/// its first place and the files it changed) and each cut, so one line costs
/// a few KiB at most. What came out of it is not kept: an opened run shows
/// one head line per call, and the output stays in the agent's own record. `at_ms` is when the turn first saw
/// it, which a running command's clock counts from; none for one made while no
/// Hide was there to see it.
pub(crate) fn kept_call(
    call: &serde_json::Value,
    at_ms: impl Into<Option<u64>>,
) -> serde_json::Value {
    use serde_json::{Map, Value, json};
    let text = |key: &str| call.get(key).and_then(Value::as_str);
    let mut kept = Map::new();
    kept.insert("sessionUpdate".into(), json!("tool_call"));
    kept.insert(
        "toolCallId".into(),
        json!(cut_text(
            text("toolCallId").unwrap_or_default(),
            MAX_CALL_WORD_BYTES
        )),
    );
    kept.insert(
        "title".into(),
        json!(cut_text(
            text("title").unwrap_or_default(),
            MAX_CALL_TEXT_BYTES
        )),
    );
    for key in ["kind", "status"] {
        if let Some(value) = text(key) {
            kept.insert(key.into(), json!(cut_text(value, MAX_CALL_WORD_BYTES)));
        }
    }
    match call.get("rawInput").map(hide_session::calls::with_command) {
        Some(Value::String(input)) => {
            kept.insert(
                "rawInput".into(),
                json!(cut_text(&input, MAX_CALL_TEXT_BYTES)),
            );
        }
        Some(Value::Object(input)) => {
            // The inputs share one budget, in the order the call holds them.
            let mut left = MAX_CALL_TEXT_BYTES;
            let mut inputs = Map::new();
            for (key, value) in input {
                if left == 0 {
                    break;
                }
                if !CALL_INPUTS.contains(&key.to_lowercase().as_str()) {
                    continue;
                }
                let Value::String(value) = value else {
                    continue;
                };
                let value = cut_text(&value, left);
                left = left.saturating_sub(key.len() + value.len());
                inputs.insert(key, Value::String(value));
            }
            if !inputs.is_empty() {
                kept.insert("rawInput".into(), Value::Object(inputs));
            }
        }
        _ => {}
    }
    if let Some(first) = call
        .get("locations")
        .and_then(Value::as_array)
        .and_then(|places| places.first())
        .and_then(|place| place.get("path"))
        .and_then(Value::as_str)
    {
        kept.insert(
            "locations".into(),
            json!([{ "path": cut_text(first, MAX_CALL_TEXT_BYTES) }]),
        );
    }
    // The changes share one budget: each that still fits is kept whole.
    let mut left = MAX_CALL_DIFF_BYTES;
    let content: Vec<Value> = call
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some("diff"))
        .filter_map(|item| {
            let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default();
            let (path, old, new) = (text("path"), text("oldText"), text("newText"));
            // Its own fields count too, so empty changes cannot pile up.
            let size = 32 + path.len() + old.len() + new.len();
            (size <= left).then(|| {
                left -= size;
                json!({"type": "diff", "path": path, "oldText": old, "newText": new})
            })
        })
        .collect();
    if !content.is_empty() {
        kept.insert("content".into(), Value::Array(content));
    }
    if let Some(at_ms) = at_ms.into() {
        kept.insert("_meta".into(), json!({"hide": {"at_ms": at_ms}}));
    }
    Value::Object(kept)
}

/// What a subagent handed back, as a background end's line keeps it; a
/// longer answer is cut on a character and marked `truncated`, as a session's
/// thread marks a text it cut.
const MAX_BACKGROUND_OUTPUT_BYTES: usize = 8 * 1024;

/// What Desk's agent's own record says that its ACP stream leaves out, as
/// the reader a session's conversation is read by says it
/// (`hide_session::thread`): where its background work started or ended, the
/// reader's `bg:<task>` update, a `tool_call` with
/// `_meta.hide.background_end` or a `tool_call_update` with
/// `_meta.hide.background_start`, and where it compacted its conversation,
/// the `tool_call_update` marked `_meta.hide.compaction`; kept as a turn's
/// line with each word cut and a subagent's answer within
/// [`MAX_BACKGROUND_OUTPUT_BYTES`], so one stays under [`MAX_LINE_BYTES`].
/// `None` for any other update; the one place Desk decides what is a mark
/// (`record.rs` keeps what this keeps). The facts are the reader's
/// (`Thread::background_end` and `Thread::compacted` in
/// `hide-session/src/thread/build.rs`); a test reads a real record through
/// the reader to hold the two lists equal.
pub(crate) fn kept_mark(update: &serde_json::Value) -> Option<serde_json::Value> {
    use serde_json::{Map, Value, json};
    let hide = update.pointer("/_meta/hide")?;
    let word = |value: &Value, max| value.as_str().map(|text| json!(cut_text(text, max)));
    let mut kept_hide = Map::new();
    if let Some(at) = hide.get("at_ms").filter(|at| at.is_u64()) {
        kept_hide.insert("at_ms".into(), at.clone());
    }
    if hide.get("compaction") == Some(&json!(true)) {
        kept_hide.insert("compaction".into(), json!(true));
    } else {
        let (mark, facts) = background_facts(hide)?;
        let mut kept_facts = Map::new();
        for (key, value) in facts {
            let value = match key.as_str() {
                "description" => word(value, MAX_CALL_TEXT_BYTES),
                "kind" | "result" | "call" => word(value, MAX_CALL_WORD_BYTES),
                "exit_code" | "duration_ms" | "tool_uses" => {
                    value.is_number().then(|| value.clone())
                }
                _ => None,
            };
            if let Some(value) = value {
                kept_facts.insert(key.clone(), value);
            }
        }
        kept_hide.insert(mark.into(), Value::Object(kept_facts));
    }
    let mut kept = Map::new();
    for key in ["sessionUpdate", "toolCallId", "kind", "status"] {
        if let Some(value) = update
            .get(key)
            .and_then(|value| word(value, MAX_CALL_WORD_BYTES))
        {
            kept.insert(key.into(), value);
        }
    }
    if update.get("title").is_some() {
        kept.insert("title".into(), json!(""));
    }
    let answer = update
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find_map(|item| Some((item.pointer("/content/text")?.as_str()?, item)));
    if let Some((text, item)) = answer {
        let cut = text.len() > MAX_BACKGROUND_OUTPUT_BYTES
            || item.pointer("/content/_meta/hide/truncated") == Some(&json!(true));
        let mut block =
            json!({"type": "text", "text": cut_text(text, MAX_BACKGROUND_OUTPUT_BYTES)});
        if cut {
            block["_meta"] = json!({"hide": {"truncated": true}});
        }
        kept.insert(
            "content".into(),
            json!([{"type": "content", "content": block}]),
        );
    }
    kept.insert("_meta".into(), json!({"hide": Value::Object(kept_hide)}));
    Some(Value::Object(kept))
}

fn background_facts(
    hide: &serde_json::Value,
) -> Option<(&'static str, &serde_json::Map<String, serde_json::Value>)> {
    ["background_end", "background_start"]
        .into_iter()
        .find_map(|mark| Some((mark, hide.get(mark)?.as_object()?)))
}

/// When a kept call or mark was seen (`_meta.hide.at_ms`).
fn seen_at(call: &serde_json::Value) -> Option<u64> {
    call.pointer("/_meta/hide/at_ms")
        .and_then(serde_json::Value::as_u64)
}

/// When a turn's line was seen, for a call or a mark.
fn seen_at_line(line: &DeskTurnLine) -> Option<u64> {
    match line {
        DeskTurnLine::Tool { call, .. } => seen_at(call),
        DeskTurnLine::Thought { .. } | DeskTurnLine::Item { .. } => None,
    }
}

/// A span of progress words between actual activities. The offsets inside it
/// locate a background mark that lands after settlement. They never make
/// separate Markdown blocks on their own.
fn progress_line(
    text: &str,
    mut at_ms: Option<u64>,
    starts: impl IntoIterator<Item = (u64, usize)>,
) -> Option<DeskTurnLine> {
    let content = text.trim_start_matches(['\r', '\n']);
    let start = text.len() - content.len();
    let content = content.trim_end_matches(['\r', '\n']);
    if content.trim().is_empty() {
        return None;
    }
    let mut starts: Vec<_> = starts
        .into_iter()
        .filter_map(|(when, offset)| {
            if offset <= start {
                at_ms = Some(when);
                return None;
            }
            let offset = offset - start;
            (offset < content.len()).then_some((when, offset))
        })
        .take(MAX_WORD_STARTS)
        .collect();
    // Each entry holds two numbers under desk_value_bytes. The line's
    // keys, timestamp and ellipsis fit in the existing fixed allowance.
    let max_text = MAX_PROGRESS_TEXT_BYTES - starts.len() * 16;
    let text = cut_text(content, max_text);
    let kept_len = if content.len() > max_text {
        text.len() - '…'.len_utf8()
    } else {
        text.len()
    };
    starts.retain(|(_, offset)| *offset < kept_len);
    Some(DeskTurnLine::Tool {
        at: 0,
        call: serde_json::json!({
            "sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": text},
            "_meta": {"hide": {"at_ms": at_ms, "word_starts": starts}},
        }),
    })
}

/// A background mark can split between Markdown blocks. If its time falls
/// inside one, it goes after the whole block. Both screens parse each line
/// on its own, so an incomplete fence, quote or list changes what they draw.
fn after_markdown_block(text: &str, offset: usize) -> usize {
    use pulldown_cmark::{Event, Options, Parser};
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut depth = 0;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(_) => {
                if depth == 0 {
                    if range.start >= offset {
                        break;
                    }
                    if range.end > offset {
                        return range.end;
                    }
                }
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    offset
}

/// Where a stored progress span straddles a background mark's time. The
/// original line stays whole unless a mark can sit between two of its blocks.
fn split_progress(line: &DeskTurnLine, when: u64) -> Option<[Option<DeskTurnLine>; 2]> {
    let DeskTurnLine::Tool { call, .. } = line else {
        return None;
    };
    let starts = call.pointer("/_meta/hide/word_starts")?.as_array()?;
    let text = call.pointer("/content/text")?.as_str()?;
    let starts = || {
        starts.iter().filter_map(|entry| {
            let when = entry.get(0)?.as_u64()?;
            let offset = usize::try_from(entry.get(1)?.as_u64()?).ok()?;
            (offset < text.len() && text.is_char_boundary(offset)).then_some((when, offset))
        })
    };
    let (right_at, offset) = starts().find(|(began, _)| *began > when)?;
    let offset = after_markdown_block(text, offset);
    if offset == text.len() {
        return None;
    }
    let right_at = starts()
        .take_while(|&(_, at)| at <= offset)
        .last()
        .map_or(right_at, |(began, _)| began);
    let before = progress_line(
        &text[..offset],
        seen_at(call),
        starts().take_while(|&(_, at)| at < offset),
    );
    let after = progress_line(
        &text[offset..],
        Some(right_at),
        starts()
            .filter(|&(_, at)| at > offset)
            .map(|(when, at)| (when, at - offset)),
    );
    Some([before, after])
}

/// A turn's lines as it gains them, within [`MAX_TURN_LINES`] and
/// [`MAX_TURN_LINE_BYTES`]: past either the oldest goes first and is
/// counted in `cut`.
#[derive(Debug, Default)]
pub(crate) struct TurnLines {
    pub lines: std::sync::Arc<Vec<DeskTurnLine>>,
    pub cut: u32,
    /// Where the agent compacted during the turn, by its place among the
    /// lines, kept beside them (`DeskCompaction`); at most
    /// [`MAX_TURN_COMPACTIONS`], one past it dropped from the front.
    pub compactions: Vec<DeskCompaction>,
    bytes: usize,
    /// Newest tool identities, even if their lines have been dropped.
    calls: std::collections::VecDeque<String>,
    closing_start: usize,
    /// When each piece of the words began, with where in them: kept only
    /// while the turn runs (and for the read that lands as it ends), so a
    /// mark the agent's record dates is placed where the words stood then;
    /// the newest [`MAX_WORD_STARTS`].
    words: std::collections::VecDeque<(u64, usize)>,
}

/// Starts of the words' pieces a turn remembers ([`TurnLines::words`]); past
/// it the oldest goes, and a mark older than every one kept stands before
/// the oldest piece kept.
const MAX_WORD_STARTS: usize = 256;

/// The compactions one turn keeps; past it the one standing first goes.
/// The separate cap keeps older clients' activity counts intact.
pub(crate) const MAX_TURN_COMPACTIONS: usize = 16;

/// Move the compactions of a turn whose lines lost a prefix.
fn line_prefix_gone(compactions: &mut [DeskCompaction], count: usize) {
    for compaction in compactions {
        compaction.before = compaction.before.saturating_sub(count);
    }
}

impl TurnLines {
    /// The lines a finished turn left, to place one more among them.
    fn of(
        lines: Vec<DeskTurnLine>,
        cut: u32,
        compactions: Vec<DeskCompaction>,
        words: std::collections::VecDeque<(u64, usize)>,
    ) -> Self {
        let bytes = lines.iter().map(DeskTurnLine::bytes).sum();
        Self {
            lines: std::sync::Arc::new(lines),
            cut,
            compactions,
            bytes,
            words,
            ..Self::default()
        }
    }

    /// Words came at `at_ms`, from `offset` bytes into them: they begin a
    /// piece when they are the first, open a paragraph (`paragraph`), or
    /// follow a line placed since the last piece began, so a mark never
    /// splits a sentence.
    pub(crate) fn words(&mut self, at_ms: u64, offset: usize, paragraph: bool) {
        let begins = match self.words.back() {
            None => true,
            Some(&(_, last)) if last == offset => false,
            Some(&(_, last)) => {
                paragraph
                    || self.lines.last().is_some_and(|line| line.at() > last)
                    || self.compactions.last().is_some_and(|mark| mark.at > last)
            }
        };
        if !begins {
            return;
        }
        if self.words.len() == MAX_WORD_STARTS {
            self.words.pop_front();
        }
        self.words.push_back((at_ms, offset));
    }

    /// When each piece of the words began, for the read that lands after the
    /// turn ended.
    pub(crate) fn word_starts(&self) -> std::collections::VecDeque<(u64, usize)> {
        self.words.clone()
    }

    /// The call `call` (already [`kept_call`]) the turn made or moved, at
    /// `at` in its words: a new one joins the end, one it holds is replaced
    /// where it stands. Answers whether anything changed.
    pub(crate) fn call(&mut self, at: usize, call: serde_json::Value) -> bool {
        let Some(id) = call.get("toolCallId").and_then(serde_json::Value::as_str) else {
            return false;
        };
        let lines = std::sync::Arc::make_mut(&mut self.lines);
        if let Some(held) = lines.iter_mut().find(|line| {
            matches!(line, DeskTurnLine::Tool { call: held, .. } if held.get("toolCallId").and_then(serde_json::Value::as_str) == Some(id))
        }) {
            let DeskTurnLine::Tool { call: held, .. } = held else {
                unreachable!("found as a tool line");
            };
            // The time it was first seen stays, so its clock does not restart.
            let mut call = call;
            if let Some(meta) = held.get("_meta").cloned() {
                call["_meta"] = meta;
            }
            if *held == call {
                return false;
            }
            self.bytes = self.bytes - crate::model::desk_value_bytes(held) + crate::model::desk_value_bytes(&call);
            *held = call;
        } else {
            if self.calls.iter().any(|held| held == id) {
                return false;
            }
            if self.calls.len() == hide_desk::session::MAX_TURN_CALLS {
                self.calls.pop_front();
            }
            self.calls.push_back(id.to_owned());
            self.closing_start = at;
            self.push(DeskTurnLine::Tool { at, call });
        }
        self.trim();
        true
    }

    /// Moves the words up to the last new call to their own activity lines and
    /// returns the remaining text, with every stored position now relative to it.
    pub(crate) fn finish<'a>(&mut self, text: &'a str) -> &'a str {
        let boundary = self.closing_start;
        if boundary == 0 {
            return text;
        }
        let closing = text[boundary..].trim_start_matches(['\r', '\n']);
        let start = text.len() - closing.len();
        let mut cursor = 0;
        let mut words = self.words.iter().copied().peekable();
        let mut lines = Vec::new();
        let mut marks = Vec::new();
        let mut at_ms = None;
        let mut progress = |until: usize, lines: &mut Vec<DeskTurnLine>| {
            let until = until.min(boundary);
            if cursor >= until {
                return;
            }
            let mut starts = Vec::new();
            while let Some((when, offset)) = words.next_if(|(_, offset)| *offset < until) {
                starts.push((when, offset - cursor));
            }
            lines.extend(progress_line(
                &text[cursor..until],
                at_ms,
                starts.iter().copied(),
            ));
            at_ms = starts.last().map(|&(when, _)| when).or(at_ms);
            cursor = until;
        };
        let mut compactions = self.compactions.iter_mut().peekable();
        let turn_lines = std::sync::Arc::unwrap_or_clone(std::mem::take(&mut self.lines));
        for (index, line) in turn_lines.into_iter().map(Some).chain([None]).enumerate() {
            // Compactions refer to the live lines. Re-anchor them after any
            // progress text moved from the reply and before the next line.
            while let Some(mark) = compactions.next_if(|mark| mark.before <= index) {
                progress(mark.at, &mut lines);
                mark.at = mark.at.saturating_sub(start);
                mark.before = lines.len();
            }
            let Some(line) = line else { break };
            match line {
                DeskTurnLine::Tool { at, call }
                    if at <= boundary
                        && seen_at(&call).is_some()
                        && call
                            .pointer("/_meta/hide")
                            .and_then(background_facts)
                            .is_some() =>
                {
                    marks.push(call);
                }
                mut line => {
                    progress(line.at(), &mut lines);
                    line.rebase(start);
                    lines.push(line);
                }
            }
        }
        progress(boundary, &mut lines);
        self.bytes = lines.iter().map(DeskTurnLine::bytes).sum();
        self.lines = std::sync::Arc::new(lines);
        // Progress lines now carry these starts. Only the closing text
        // still needs word offsets when a background mark arrives late.
        self.words.retain(|(_, offset)| *offset >= boundary);
        for (_, at) in &mut self.words {
            *at = at.saturating_sub(start);
        }
        // The same placement rule serves marks that reach an active turn
        // and marks that reach the stored reply. Settle the original
        // Markdown first, then place the marks between intact blocks.
        for mark in marks {
            self.background(mark, closing.len());
        }
        self.trim();
        closing
    }

    /// Where background work started or ended, `line` (already
    /// [`kept_mark`]), placed where the turn stood when the agent's
    /// record wrote it (`_meta.hide.at_ms`, the agent's clock, which is this
    /// machine's, since Desk's agent runs beside its core): after the words
    /// begun before then and the calls Desk saw before then, so it reads
    /// above the words the agent wrote after it, however late the record was
    /// read. `written` is how far the words reach now, where a mark with no
    /// time, or one newer than every piece, stands. A compaction's mark is
    /// kept beside the lines at the same place ([`TurnLines::compacted`]). A
    /// mark the turn holds already changes nothing. Answers whether anything
    /// changed.
    pub(crate) fn background(&mut self, line: serde_json::Value, written: usize) -> bool {
        if line.pointer("/_meta/hide/compaction") == Some(&serde_json::Value::Bool(true)) {
            return self.compacted(seen_at(&line), written);
        }
        let same = |held: &DeskTurnLine| {
            matches!(held, DeskTurnLine::Tool { call, .. }
                if call.get("toolCallId") == line.get("toolCallId")
                    && call.get("sessionUpdate") == line.get("sessionUpdate"))
        };
        if self.lines.iter().any(same) {
            return false;
        }
        let when = seen_at(&line);
        let (at, index) = self.place(when, written);
        let split = when.and_then(|when| {
            self.lines[..index]
                .iter()
                .enumerate()
                .find_map(|(i, held)| {
                    if held.at() == at {
                        return split_progress(held, when).map(|parts| (i, parts));
                    }
                    None
                })
        });
        let (index, split) = split.map_or((index, None), |(i, parts)| (i, Some(parts)));
        let added = split
            .as_ref()
            .map_or(1, |parts| parts.iter().flatten().count());
        // A compaction standing where the mark goes keeps the one of the two
        // the record wrote first before the other. A split preserves which
        // side of the original progress span the compaction was on.
        for mark in &mut self.compactions {
            let first = at < mark.at
                || (at == mark.at
                    && matches!((when, mark.at_ms), (Some(when), Some(then)) if when < then));
            if mark.before > index || (split.is_none() && mark.before == index && first) {
                mark.before += added;
            }
        }
        let line = DeskTurnLine::Tool { at, call: line };
        self.bytes += line.bytes();
        let lines = std::sync::Arc::make_mut(&mut self.lines);
        if let Some([before, after]) = split {
            self.bytes -= lines[index].bytes();
            for part in before.iter().chain(&after) {
                self.bytes += part.bytes();
            }
            lines.splice(index..=index, before.into_iter().chain([line]).chain(after));
        } else {
            lines.insert(index, line);
        }
        self.trim();
        true
    }

    /// Where the agent compacted, written at `when` by its record, placed as
    /// [`TurnLines::background`] places a mark and kept beside the lines; one
    /// the turn holds already (the same time, read again) changes nothing.
    fn compacted(&mut self, when: Option<u64>, written: usize) -> bool {
        if self.compactions.iter().any(|mark| mark.at_ms == when) {
            return false;
        }
        let (at, before) = self.place(when, written);
        let place = self
            .compactions
            .iter()
            .position(|mark| (mark.before, mark.at) > (before, at))
            .unwrap_or(self.compactions.len());
        self.compactions.insert(
            place,
            DeskCompaction {
                at,
                before,
                at_ms: when,
            },
        );
        if self.compactions.len() > MAX_TURN_COMPACTIONS {
            self.compactions.remove(0);
        }
        true
    }

    /// Where a mark the agent's record wrote at `when` stands: the bytes of
    /// the words begun before then, and the place among the lines after the
    /// ones Desk saw before then; with no time, at `written` after every
    /// line.
    fn place(&self, when: Option<u64>, written: usize) -> (usize, usize) {
        let Some(when) = when else {
            return (written, self.lines.len());
        };
        let at = self
            .words
            .iter()
            .find(|(began, _)| *began > when)
            .map_or(written, |(_, offset)| *offset);
        let index = self
            .lines
            .iter()
            .position(|held| {
                held.at() > at
                    || (held.at() == at && seen_at_line(held).is_some_and(|seen| seen > when))
            })
            .unwrap_or(self.lines.len());
        (at, index)
    }

    /// A piece of a thought at `at`: it joins the thought just before it
    /// when no words or call came between, else starts one.
    pub(crate) fn thought(&mut self, at: usize, piece: &str) -> bool {
        if piece.is_empty() {
            return false;
        }
        let lines = std::sync::Arc::make_mut(&mut self.lines);
        if let Some(DeskTurnLine::Thought { at: held, text }) = lines.last_mut()
            && *held == at
        {
            if text.len() >= MAX_THOUGHT_BYTES {
                return false;
            }
            let before = text.len();
            *text = cut_text(&format!("{text}{piece}"), MAX_THOUGHT_BYTES);
            self.bytes += text.len() - before;
        } else {
            self.push(DeskTurnLine::Thought {
                at,
                text: cut_text(piece, MAX_THOUGHT_BYTES),
            });
        }
        self.trim();
        true
    }

    /// How many lines were placed in the turn so far, those dropped since
    /// among them.
    pub(crate) fn placed(&self) -> usize {
        self.cut as usize + self.lines.len()
    }

    /// Whether the turn made a call or showed a thought, not only came with
    /// the conversation's items.
    pub(crate) fn worked(&self) -> bool {
        self.lines
            .iter()
            .any(|line| !matches!(line, DeskTurnLine::Item { .. }))
    }

    /// The conversation's item `id` came at `at`.
    pub(crate) fn item(&mut self, at: usize, id: u64) {
        self.push(DeskTurnLine::Item { at, id });
        self.trim();
    }

    fn push(&mut self, line: DeskTurnLine) {
        self.bytes += line.bytes();
        std::sync::Arc::make_mut(&mut self.lines).push(line);
    }

    fn trim(&mut self) {
        let lines = std::sync::Arc::make_mut(&mut self.lines);
        let mut drop = 0;
        while lines.len() - drop > MAX_TURN_LINES
            || (self.bytes > MAX_TURN_LINE_BYTES && lines.len() - drop > 1)
        {
            self.bytes -= lines[drop].bytes();
            drop += 1;
        }
        if drop > 0 {
            lines.drain(..drop);
            self.cut = self.cut.saturating_add(drop as u32);
            line_prefix_gone(&mut self.compactions, drop);
        }
    }
}

/// Context carried into a newly opened thread, also when it first
/// waits for a seat or its process must be opened again.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Initial {
    pub start: Option<u64>,
    pub carried: Option<String>,
}

/// A durable receipt for a single completed turn. The result itself stays
/// pending until a conversation turn ends normally. After the first attempt
/// it rides an ordinary turn, without generating another wake.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadResult {
    pub thread: u64,
    pub reply: u64,
    pub item: u64,
    pub text: Option<String>,
    pub attempted: bool,
    /// The bot automations the thread's turn changed (its reply's
    /// `changed_automations`, round-3 정한 것 3), taken with the result while
    /// its body is loaded, so the main bot's reply that tells it carries
    /// them however long the thread's body stays in memory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// A bot's call to the room's bot from a thread it opened (PRD
    /// bot-to-bot-talk 3), whose `text` is the whole prompt, rather than a
    /// result: its thread still owes its result.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub call: bool,
    /// What a bot the operator called here with `@` answered in this
    /// conversation, `item` its copy: the room's next turn reads it, which
    /// ends the receipt, and it wakes none. Without `text` its words were let
    /// go for newer ones (`runtime/desk/in_room.rs`). An older Hide reads it
    /// as a result still to tell.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answered: bool,
}

impl ThreadResult {
    /// Whether it is a thread's result, which wakes the room's bot and which
    /// that bot tells.
    pub(crate) fn is_result(&self) -> bool {
        !self.call && !self.answered
    }
}

/// The conversation as Desk keeps it.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Conversation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_retry: Option<carry::Retry>,
    /// A conversation's received results. A present key with no text is a
    /// receipt, kept across paging until the originating thread is removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<ThreadResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    pub generation: u64,
    pub items: Vec<DeskItem>,
    /// Loss already reported by older builds, never incremented for paging.
    pub dropped: u64,
    #[serde(default, skip_serializing_if = "thread_store::archive::Archive::empty")]
    pub archive: thread_store::archive::Archive,
    pub next_id: u64,
    /// How many of the operator's messages started a turn
    /// ([`Self::next_turn`]).
    #[serde(default)]
    pub turns: u64,
}

/// Reads a conversation item by item: one this build does not know (a
/// kind a later Hide added, or the agent switch an earlier Desk kept, D-21)
/// is dropped alone with a diagnostic, never the store or thread it is in.
pub(crate) fn conversation_leniently<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Conversation, D::Error> {
    #[derive(Deserialize)]
    struct Loose {
        #[serde(default)]
        summary: serde_json::Value,
        #[serde(default)]
        summary_retry: serde_json::Value,
        #[serde(default)]
        results: Vec<ThreadResult>,
        #[serde(default)]
        initial: Option<String>,
        generation: u64,
        items: Vec<serde_json::Value>,
        dropped: u64,
        #[serde(default)]
        archive: thread_store::archive::Archive,
        next_id: u64,
        #[serde(default)]
        turns: u64,
    }
    let loose = Loose::deserialize(deserializer)?;
    Ok(Conversation {
        summary: Summary::read(loose.summary),
        summary_retry: serde_json::from_value(loose.summary_retry).ok(),
        results: loose.results,
        initial: loose.initial,
        generation: loose.generation,
        items: decode_items(loose.items),
        dropped: loose.dropped,
        archive: loose.archive,
        next_id: loose.next_id,
        turns: loose.turns,
    })
}

/// The live tail and older parts tolerate the same future item kinds.
fn decode_items(values: Vec<serde_json::Value>) -> Vec<DeskItem> {
    let total = values.len();
    let items: Vec<DeskItem> = values
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect();
    if items.len() < total {
        crate::diagnostic!(serde_json::json!({
            "component": "desk", "kind": "desk_store.items_dropped",
            "dropped": total - items.len(),
        }));
    }
    items
}

impl Conversation {
    /// Whether it says that letter `id` went from it.
    pub(crate) fn handed(&self, id: &str) -> bool {
        self.items.iter().any(
            |item| matches!(item, DeskItem::Handed { letter_id: Some(sent), .. } if sent == id),
        )
    }

    /// Whether a question card stands after the last reply: the turn that
    /// leaves its reply now put it up.
    pub(crate) fn carded(&self) -> bool {
        self.items
            .iter()
            .rev()
            .take_while(|item| !matches!(item, DeskItem::Reply { .. }) || item.called_answer())
            .any(|item| matches!(item, DeskItem::Ask { .. }))
    }

    /// Whether the turn that left `reply` put up a question card and left
    /// nothing else to tell: no words, or its agent said so as it asked
    /// (`no_result`). A reply with a file or an automation of its turn on it
    /// always tells something.
    pub(crate) fn only_asked(&self, reply: u64) -> bool {
        let mut turn = self
            .items
            .iter()
            .rev()
            .skip_while(|item| item.id() != reply);
        let Some(DeskItem::Reply {
            text,
            files,
            automation_drafts,
            changed_automations,
            ..
        }) = turn.next()
        else {
            return false;
        };
        if !(files.is_empty() && automation_drafts.is_empty() && changed_automations.is_empty()) {
            return false;
        }
        let silent = text.trim().is_empty();
        // The turn's last card says it: one asked again without the word takes
        // back what the first said.
        turn.take_while(|item| !matches!(item, DeskItem::Reply { .. } | DeskItem::User { .. }))
            .find_map(|item| match item {
                DeskItem::Ask { no_result, .. } => Some(silent || *no_result),
                _ => None,
            })
            .unwrap_or(false)
    }

    /// Whether the operator's answer to a question card began the turn that
    /// left `reply`.
    pub(crate) fn follows_answer(&self, reply: u64) -> bool {
        let turn = self
            .items
            .iter()
            .rev()
            .skip_while(|item| item.id() != reply)
            .skip(1)
            .take_while(|item| !matches!(item, DeskItem::Reply { .. }));
        let messages: Vec<u64> = turn
            .filter(|item| matches!(item, DeskItem::User { .. }))
            .map(DeskItem::id)
            .collect();
        self.items.iter().any(|item| {
            matches!(item, DeskItem::Ask { answer: Some(answer), .. }
                if messages.contains(&answer.message))
        })
    }

    /// A card after the last reply is of a turn that left none, silent or cut
    /// by an end of Hide: what it said of that reply (`no_result`) says
    /// nothing of the next one's.
    pub(crate) fn spend_no_result(&mut self) {
        for item in self.items.iter_mut().rev() {
            if item.called_answer() {
                continue;
            }
            match item {
                DeskItem::Reply { .. } => break,
                DeskItem::Ask { no_result, .. } => *no_result = false,
                _ => {}
            }
        }
    }

    /// The files the operator's message `item` carried, which `다시 시도`
    /// sends again; none for any other item.
    pub(crate) fn attachments_of(&self, item: u64) -> Vec<crate::model::DeskAttachment> {
        self.items
            .iter()
            .find_map(|candidate| match candidate {
                DeskItem::User {
                    id, attachments, ..
                } if *id == item => Some(attachments.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// The number an item is given when it is accepted, which it keeps. A
    /// number names an item and never orders it, since a message that waited
    /// is placed after replies numbered later: anything a connection reads
    /// on from an item reads by where items stand
    /// ([`crate::desk::thread_store::ThreadBody::placed_after`]), and a read
    /// mark compares only numbers given at placement.
    pub(crate) fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The place in the order turns start that a message takes when it
    /// first starts one, and keeps when it is put back in line
    /// (`DeskQueuedMessage::turn`): a message's number is given when it is
    /// accepted and orders no turn, since one that waited may start after
    /// a later one.
    pub(crate) fn next_turn(&mut self) -> u64 {
        self.turns += 1;
        self.turns
    }

    /// Adds an item and stages older placements past a live cap.
    pub(crate) fn push(&mut self, item: DeskItem) {
        if matches!(item, DeskItem::Topic { .. }) {
            self.summary = None;
            self.summary_retry = None;
        }
        self.items.push(item);
        self.trim();
    }

    /// Adds an item made elsewhere under its own id, a question card the
    /// thread's line kept when the body lost it, so no later item takes
    /// that id.
    pub(crate) fn keep(&mut self, item: DeskItem) {
        self.next_id = self.next_id.max(item.id());
        self.push(item);
    }

    /// Reserve live cards in place, then move complete older turns to
    /// the writer. The pending copies remain readable until it succeeds.
    pub(crate) fn trim(&mut self) {
        self.trim_lines();
        self.archive.split(&mut self.items);
    }

    /// Where background work started or ended, read from the agent's record
    /// after the turn that owns it ended, placed among the lines of the
    /// reply `id` it left as [`TurnLines::background`] places it in a
    /// running turn, by when the turn's pieces of words began (`words`).
    /// Answers whether anything changed.
    pub(crate) fn background(
        &mut self,
        id: u64,
        words: std::collections::VecDeque<(u64, usize)>,
        line: serde_json::Value,
    ) -> bool {
        let Some(DeskItem::Reply {
            lines,
            lines_cut,
            compactions,
            text,
            ..
        }) = self.items.iter_mut().find(|item| item.id() == id)
        else {
            return false;
        };
        let mut turn = TurnLines::of(
            std::mem::take(lines),
            *lines_cut,
            std::mem::take(compactions),
            words,
        );
        let changed = turn.background(line, text.len());
        *lines = std::sync::Arc::unwrap_or_clone(turn.lines);
        *lines_cut = turn.cut;
        *compactions = turn.compactions;
        if changed {
            self.trim();
        }
        changed
    }

    /// Apply the per-turn limits to older records as well as live turns.
    fn trim_lines(&mut self) {
        for item in &mut self.items {
            if let DeskItem::Reply {
                lines,
                lines_cut,
                compactions,
                ..
            } = item
            {
                // A line past the one-line cap (a record from before it) is
                // dropped wherever it stands.
                let mut index = 0;
                lines.retain(|line| {
                    if line.bytes() <= MAX_LINE_BYTES {
                        index += 1;
                        return true;
                    }
                    for mark in &mut *compactions {
                        if mark.before > index {
                            mark.before -= 1;
                        }
                    }
                    *lines_cut = lines_cut.saturating_add(1);
                    false
                });
                let excess = compactions.len().saturating_sub(MAX_TURN_COMPACTIONS);
                compactions.drain(..excess);
                let mut turn_bytes: usize = lines.iter().map(DeskTurnLine::bytes).sum();
                let mut drop = 0;
                while lines.len() - drop > MAX_TURN_LINES
                    || (turn_bytes > MAX_TURN_LINE_BYTES && lines.len() - drop > 1)
                {
                    turn_bytes -= lines[drop].bytes();
                    drop += 1;
                }
                if drop > 0 {
                    lines.drain(..drop);
                    *lines_cut = lines_cut.saturating_add(drop as u32);
                    line_prefix_gone(compactions, drop);
                }
            }
        }
    }

    /// Takes an item out again, such as a message no agent received.
    pub(crate) fn remove(&mut self, id: u64) {
        if self.summary.as_ref().is_some_and(|s| s.cover == id) {
            self.summary = None;
        }
        if self.summary_retry.as_ref().is_some_and(|r| r.through == id) {
            self.summary_retry = None;
        }
        self.items.retain(|item| item.id() != id);
    }

    #[cfg(test)]
    pub(crate) fn carried(&self) -> Option<String> {
        let mut carry = self.carry();
        carry.take(&self.items);
        carry.finish(1)
    }
}

/// The models and efforts an agent's last session offered, kept so the
/// selector lists them before a session opens.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct KnownChoices {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_version: Option<u64>,
    pub model_config: Option<String>,
    pub models: Vec<DeskChoiceSnapshot>,
    pub effort_config: Option<String>,
    pub efforts: Vec<DeskChoiceSnapshot>,
}

/// Everything Desk keeps across a restart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stored {
    pub selection: DeskSelection,
    #[serde(with = "crate::model::settings_file")]
    pub settings: DeskSettings,
    /// Empty since its conversation moved to thread 1 (ADR 0066, D-17), and
    /// written whole so an older Hide still reads the store; what an older
    /// Hide wrote in it since becomes one more thread at the next start.
    #[serde(deserialize_with = "conversation_leniently")]
    pub conversation: Conversation,
    /// Each agent's last ACP session, loaded again on the next start (B11).
    pub sessions: Vec<(AdapterId, String)>,
    pub choices: Vec<(AdapterId, KnownChoices)>,
    /// Separate so a build that predates profiles never offers another account's list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile_choices: Vec<(AdapterId, KnownChoices)>,
    /// Spawns waiting for a place, in order (B21); kept across a restart.
    #[serde(default)]
    pub queue: Vec<QueuedJob>,
    /// What the core remembers of each job beyond the ledger, by intent.
    #[serde(default)]
    pub marks: Vec<JobMark>,
    /// The widths of Desk's two panels (PRD desk-2-ui B23), under a key of
    /// their own: Desk 1차 kept a pin and kept tabs under `lane`, which this
    /// build does not read and the next save leaves out, and Desk 1차 reads a
    /// store with no `lane` as an empty one, so a downgrade keeps the
    /// conversation and queue (B29).
    #[serde(default, rename = "panel_widths")]
    pub lane: crate::model::DeskLane,
    /// Messages the operator sent while a reply was being written, in order,
    /// kept across a restart; each goes once the turn before it ended. An
    /// older Hide reads past the key.
    #[serde(default)]
    pub queued: Vec<crate::model::DeskQueuedMessage>,
    /// The waiting messages stopped with Desk's ■ (`멈춤`, PRD desk-queue
    /// D-10): none goes until the operator sends one or resumes the line.
    #[serde(default)]
    pub queued_paused: bool,
    /// The sessions the conversation's chips name, by pane, the one named
    /// least recently first, so a chip whose pane is gone still reads its
    /// session's record and thread (feedback 2, frame K). An older Hide
    /// reads past the key, and an entry a later Hide wrote in a shape this
    /// one cannot read is dropped alone (`named_leniently`).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "named_leniently"
    )]
    pub named: Vec<NamedSession>,
    /// The bots each device this one opens last told (PRD
    /// bot-other-device), at most the devices it is paired with, 32 bots
    /// each. An older Hide reads past the key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peer_bots: Vec<crate::runtime::PeerBots>,
    /// The hidden seats of other devices whose thread here is gone, until
    /// each device has heard it. An older Hide reads past the key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seats_gone: Vec<crate::runtime::SeatGone>,
    /// Migration input only. Older builds left unowned tabs under `views`.
    /// Never opened on directly, omitted once drained.
    #[serde(
        default,
        skip_serializing_if = "desk_views_empty",
        deserialize_with = "views_leniently"
    )]
    pub views: crate::view_layout::Layout,
    /// Only while the first room has more old tabs than available places.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views_owner: Option<u64>,
    /// Each Hide Bot thread's own desk (operator decision 2026-12-04), the
    /// same tree as `views` under the thread's own key ([`DeskSlot`]): what
    /// its bot, its sessions and the operator opened in that thread. Only a
    /// desk holding a tab is kept, at most [`MAX_THREAD_DESKS`], in the order
    /// they changed, the one changed longest ago first and going first. Read
    /// on its own (`thread_views_leniently`), and an older Hide reads past
    /// the key.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "thread_views_leniently"
    )]
    pub thread_views: Vec<ThreadDesk>,
    /// The sessions 한눈에 lists at Desk's right: the
    /// ones Desk started and the ones the operator opened beside Desk, by
    /// pane, the oldest first, at most [`MAX_GLANCE_SESSIONS`]. Each entry is
    /// read on its own (`glance_leniently`), and an older Hide reads past the
    /// key.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "glance_leniently"
    )]
    pub glance: Vec<GlanceSession>,
}

/// The sessions [`Stored::glance`] keeps; past it the oldest goes
/// (engineering principle 15).
pub(crate) const MAX_GLANCE_SESSIONS: usize = 32;

/// A session 한눈에 lists: its pane, and when Desk started it or the operator
/// last opened it beside Desk.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct GlanceSession {
    pub pane_id: String,
    pub at_ms: u64,
}

/// Reads each kept 한눈에 session on its own, as [`named_leniently`] does,
/// then holds the list to its order, one entry a pane, and its cap.
fn glance_leniently<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<GlanceSession>, D::Error> {
    let entries = match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Array(entries) => entries,
        _ => {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk_store.glance_unreadable",
            }));
            return Ok(Vec::new());
        }
    };
    let total = entries.len();
    let mut glance: Vec<GlanceSession> = entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value::<GlanceSession>(entry).ok())
        .filter(|entry| !entry.pane_id.is_empty() && entry.pane_id.len() <= 1024)
        .collect();
    if glance.len() < total {
        crate::diagnostic!(serde_json::json!({
            "component": "desk", "kind": "desk_store.glance_dropped",
            "dropped": total - glance.len(),
        }));
    }
    let mut settled = Vec::with_capacity(glance.len());
    glance.sort_by_key(|entry| entry.at_ms);
    for entry in glance {
        settled.retain(|kept: &GlanceSession| kept.pane_id != entry.pane_id);
        settled.push(entry);
    }
    let excess = settled.len().saturating_sub(MAX_GLANCE_SESSIONS);
    settled.drain(..excess);
    Ok(settled)
}

fn desk_views_empty(layout: &crate::view_layout::Layout) -> bool {
    layout.display_count() == 0
}

/// Desk paths on the wire. `Room` is the alias older windows use before
/// the first message. All storage uses the conversation or thread number.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum DeskSlot {
    #[default]
    Room,
    Thread(u64),
}

/// The folder a thread's desk is keyed under, before the thread's number.
const DESK_THREAD_PREFIX: &str = "hide:desk/thread/";

impl DeskSlot {
    /// The desk of `thread`, the room's for none.
    pub fn of_thread(thread: Option<u64>) -> Self {
        thread.map_or(Self::Room, Self::Thread)
    }

    /// The thread whose desk this is, none for the room's.
    pub fn thread(self) -> Option<u64> {
        match self {
            Self::Room => None,
            Self::Thread(thread) => Some(thread),
        }
    }

    /// The folder the desk is keyed under on the core's node: Desk's caller
    /// name for the room's, which no checkout's absolute path can be on any
    /// system, and under it `/thread/<n>` for a thread's, which no seat's
    /// caller id (`hide:desk:<grant>`) can be either.
    pub fn path(self) -> String {
        match self {
            Self::Room => crate::workspace_control::DESK_CALLER.to_owned(),
            Self::Thread(thread) => format!("{DESK_THREAD_PREFIX}{thread}"),
        }
    }

    /// The desk `path` names, spelled as [`Self::path`] spells it, or none
    /// for any other folder.
    pub fn of_path(path: &str) -> Option<Self> {
        if path == crate::workspace_control::DESK_CALLER {
            return Some(Self::Room);
        }
        let number = path.strip_prefix(DESK_THREAD_PREFIX)?;
        let thread: u64 = number.parse().ok()?;
        (thread > 0 && thread.to_string() == number).then_some(Self::Thread(thread))
    }
}

/// The thread desks Desk's store keeps; past it the one changed longest ago
/// goes, its tabs closed (engineering principle 15).
pub(crate) const MAX_THREAD_DESKS: usize = 16;

/// One thread's own desk in Desk's store.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadDesk {
    pub thread: u64,
    /// When it last changed, which decides the one that goes past
    /// [`MAX_THREAD_DESKS`].
    pub used_ms: u64,
    pub views: crate::view_layout::Layout,
}

/// Reads Desk's desk on its own and settles it as a Workspace's stored desk
/// is settled (`Layout::repair`): a View this build would never write (an
/// outside file, a diff, a run's summary, a file with no checkout, a card
/// with no card) goes, and past `MAX_VIEW_DISPLAYS` the Views looked at
/// longest ago go. A tree that does not read at all is an empty desk, said
/// in the log (B29).
fn views_leniently<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<crate::view_layout::Layout, D::Error> {
    Ok(desk_views_of(serde_json::Value::deserialize(deserializer)?))
}

/// One desk's tree read as [`views_leniently`] reads it.
fn desk_views_of(value: serde_json::Value) -> crate::view_layout::Layout {
    let mut layout: crate::view_layout::Layout = match serde_json::from_value(value) {
        Ok(layout) => layout,
        Err(error) => {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk_store.views_unreadable",
                "error": error.to_string(),
            }));
            return crate::view_layout::Layout::default();
        }
    };
    let notes = settle_desk_views(&mut layout);
    if !notes.is_empty() {
        crate::diagnostic!(serde_json::json!({
            "component": "desk", "kind": "desk_store.views_repaired",
            "notes": notes,
        }));
    }
    layout
}

/// Reads each thread's desk on its own, its tree as [`views_leniently`]
/// reads one, then holds the list to one desk a thread, each holding a tab,
/// and to the [`MAX_THREAD_DESKS`] changed last, oldest first.
fn thread_views_leniently<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<ThreadDesk>, D::Error> {
    let entries = match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Array(entries) => entries,
        _ => {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk_store.thread_views_unreadable",
            }));
            return Ok(Vec::new());
        }
    };
    let total = entries.len();
    let mut desks: Vec<ThreadDesk> = entries
        .into_iter()
        .filter_map(|mut entry| {
            let thread = entry.get("thread")?.as_u64().filter(|thread| *thread > 0)?;
            let used_ms = entry.get("used_ms")?.as_u64()?;
            let views = desk_views_of(entry.get_mut("views")?.take());
            (views.display_count() > 0).then_some(ThreadDesk {
                thread,
                used_ms,
                views,
            })
        })
        .collect();
    desks.sort_by_key(|desk| desk.used_ms);
    let mut settled: Vec<ThreadDesk> = Vec::with_capacity(desks.len());
    for desk in desks {
        settled.retain(|kept| kept.thread != desk.thread);
        settled.push(desk);
    }
    let excess = settled.len().saturating_sub(MAX_THREAD_DESKS);
    settled.drain(..excess);
    if settled.len() < total {
        crate::diagnostic!(serde_json::json!({
            "component": "desk", "kind": "desk_store.thread_views_dropped",
            "dropped": total - settled.len(),
        }));
    }
    Ok(settled)
}

/// What [`views_leniently`] does to a read tree, with a note per repair.
pub(crate) fn settle_desk_views(layout: &mut crate::view_layout::Layout) -> Vec<String> {
    use crate::view_layout::{DisplayKind, MAX_VIEW_DISPLAYS};
    let mut notes = Vec::new();
    let stray: Vec<String> = layout
        .displays()
        .filter(|display| match display.kind {
            DisplayKind::File => display.origin.is_none(),
            DisplayKind::Diff | DisplayKind::External => true,
            // A page names the session's checkout it loads from, or none
            // when Desk opened it itself.
            DisplayKind::Browser => false,
            DisplayKind::Card => display.card.is_none() || display.is_run_summary(),
        })
        .map(|display| display.id.clone())
        .collect();
    for id in &stray {
        layout.remove(id);
    }
    if !stray.is_empty() {
        notes.push(format!("{} views Desk's desk never holds", stray.len()));
    }
    // Past the cap the Views looked at longest ago go, before the tree's
    // own repair, which would cut the last ones in tree order instead.
    let excess = layout.display_count().saturating_sub(MAX_VIEW_DISPLAYS);
    if excess > 0 {
        let mut oldest: Vec<(u64, String)> = layout
            .displays()
            .map(|display| (display.last_focused_unix_ms, display.id.clone()))
            .collect();
        oldest.sort();
        for (_, id) in oldest.into_iter().take(excess) {
            layout.remove(&id);
        }
        notes.push(format!(
            "{excess} views past {MAX_VIEW_DISPLAYS} were closed"
        ));
    }
    notes.extend(layout.repair());
    notes
}

/// The sessions [`Stored::named`] keeps; past it the one named least
/// recently that no chip of the newest lines names goes.
pub(crate) const MAX_NAMED_SESSIONS: usize = 64;

/// Reads each kept session on its own: one a later build wrote with an agent
/// or a field this build does not know is dropped with a diagnostic, never
/// the whole store, which holds the conversation a downgrade keeps (B29).
fn named_leniently<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<NamedSession>, D::Error> {
    let entries = match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Array(entries) => entries,
        _ => {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk_store.named_unreadable",
            }));
            return Ok(Vec::new());
        }
    };
    let total = entries.len();
    let named: Vec<NamedSession> = entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .collect();
    if named.len() < total {
        crate::diagnostic!(serde_json::json!({
            "component": "desk", "kind": "desk_store.named_dropped",
            "dropped": total - named.len(),
        }));
    }
    Ok(named)
}

/// A session a chip of the conversation names, as its pane last ran it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct NamedSession {
    pub pane_id: String,
    pub session: crate::links::ledger::SessionIdentity,
    /// The Hide agent kind its row had, which its chip's agent mark draws.
    pub agent_kind: String,
    /// Where its thread is read on its machine; none for an agent Hide reads
    /// no thread of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<crate::runtime::ThreadReference>,
}

impl Stored {
    /// Keeps the sessions the newest lines' chips name, `chipped` newest
    /// first, as their panes run them now: a pane named again moves to the
    /// recent end, taking the new session if it changed. Only the newest
    /// [`MAX_NAMED_SESSIONS`] chipped are kept, and past the cap the one named
    /// least recently that no chip names goes, so an entry in use is never
    /// dropped and the same chips do not churn the store. Where a session's
    /// thread is read is the session's own: a pass that cannot see it (its
    /// agent gone from the engine's listing before its sleep record holds
    /// it) keeps the one an earlier pass kept for that session, so its
    /// conversation still reads once its pane is gone. Whether a session
    /// changed, for a save; an order alone saves nothing.
    pub(crate) fn keep_named(&mut self, mut chipped: Vec<NamedSession>) -> bool {
        chipped.truncate(MAX_NAMED_SESSIONS);
        let mut changed = false;
        for mut named in chipped.into_iter().rev() {
            match self
                .named
                .iter()
                .position(|kept| kept.pane_id == named.pane_id)
            {
                Some(at) => {
                    let kept = self.named.remove(at);
                    if named.thread.is_none() && kept.session == named.session {
                        named.thread.clone_from(&kept.thread);
                    }
                    changed |= kept != named;
                }
                None => changed = true,
            }
            self.named.push(named);
        }
        // The chipped, at most the cap, now stand at the recent end, so the
        // oldest past the cap are never ones a chip names.
        let excess = self.named.len().saturating_sub(MAX_NAMED_SESSIONS);
        self.named.drain(..excess);
        changed
    }

    /// Keeps `pane` among 한눈에's sessions as of `at_ms`: one kept already
    /// moves to a later `at_ms` and stays at an earlier one, the list stays
    /// oldest first, and past [`MAX_GLANCE_SESSIONS`] the oldest goes, so a
    /// session older than every one of a full list is not taken and the same
    /// sessions asked again never churn the store. Whether it changed.
    pub(crate) fn keep_glance(&mut self, pane: &str, at_ms: u64) -> bool {
        if let Some(at) = self.glance.iter().position(|kept| kept.pane_id == pane) {
            if self.glance[at].at_ms >= at_ms {
                return false;
            }
            self.glance.remove(at);
        } else if self.glance.len() >= MAX_GLANCE_SESSIONS
            && self
                .glance
                .first()
                .is_some_and(|oldest| oldest.at_ms >= at_ms)
        {
            return false;
        }
        let index = self.glance.partition_point(|kept| kept.at_ms <= at_ms);
        self.glance.insert(
            index,
            GlanceSession {
                pane_id: pane.to_owned(),
                at_ms,
            },
        );
        let excess = self.glance.len().saturating_sub(MAX_GLANCE_SESSIONS);
        for dropped in self.glance.drain(..excess) {
            crate::diagnostic!(serde_json::json!({
                "component": "desk_store",
                "kind": "desk_store.glance_oldest_dropped",
                "pane": dropped.pane_id,
            }));
        }
        true
    }

    /// With 한눈에's list full, the oldest kept session that `ended` says has
    /// ended goes, so the next one kept never pushes out a session at work
    /// while an ended one keeps its place (engineering principle 15).
    /// Whether one went.
    pub(crate) fn glance_room(&mut self, ended: impl Fn(&str) -> bool) -> bool {
        if self.glance.len() < MAX_GLANCE_SESSIONS {
            return false;
        }
        let Some(at) = self.glance.iter().position(|kept| ended(&kept.pane_id)) else {
            return false;
        };
        let dropped = self.glance.remove(at);
        crate::diagnostic!(serde_json::json!({
            "component": "desk_store",
            "kind": "desk_store.glance_ended_dropped",
            "pane": dropped.pane_id,
        }));
        true
    }
}

/// Spawns the queue holds; one past it is refused `desk_queue_full`.
pub(crate) const MAX_QUEUE: usize = 64;
/// Jobs remembered; the oldest ended ones are forgotten first.
pub(crate) const MAX_MARKS: usize = 256;

/// A spawn Desk asked for while every place was taken.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredJob", into = "StoredJob")]
pub(crate) struct QueuedJob {
    pub intent: String,
    /// The spawn as Desk asked it, run as `hide:desk` when a place frees.
    pub command: crate::coordination::Command,
    pub queued_at_ms: u64,
    pub state: QueuedState,
    /// The code its start failed with.
    pub code: Option<String>,
}

/// A [`QueuedJob`] as Desk's store keeps it: the profile its spawn names
/// (`Command::Spawn::profile`) beside the spawn rather than in it. Desk
/// before profiles (1.2.4) reads a spawn that names no field it does not
/// know, and a store it cannot read starts Desk empty and is written over;
/// it reads past a field beside the spawn and starts the job with the only
/// profile it has.
#[derive(Serialize, Deserialize)]
struct StoredJob {
    intent: String,
    command: crate::coordination::Command,
    queued_at_ms: u64,
    state: QueuedState,
    #[serde(default)]
    code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profile: Option<String>,
}

impl From<QueuedJob> for StoredJob {
    fn from(job: QueuedJob) -> Self {
        let mut command = job.command;
        let profile = match &mut command {
            crate::coordination::Command::Spawn { profile, .. } => profile.take(),
            _ => None,
        };
        Self {
            intent: job.intent,
            command,
            queued_at_ms: job.queued_at_ms,
            state: job.state,
            code: job.code,
            profile,
        }
    }
}

impl From<StoredJob> for QueuedJob {
    fn from(stored: StoredJob) -> Self {
        let mut command = stored.command;
        if let crate::coordination::Command::Spawn { profile, .. } = &mut command
            && profile.is_none()
        {
            *profile = stored.profile;
        }
        Self {
            intent: stored.intent,
            command,
            queued_at_ms: stored.queued_at_ms,
            state: stored.state,
            code: stored.code,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum QueuedState {
    Waiting,
    /// Taken from the queue and being started.
    Starting,
    Cancelled,
    /// Its start failed, whether it came from the queue or Desk's own
    /// spawn; `다시 시도` puts it back in the queue (B22). Once the ledger
    /// holds the start, its record says that it failed and this job only
    /// keeps why.
    Failed,
}

/// A job's facts the ledger does not hold.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct JobMark {
    pub intent: String,
    /// The pane `grouped`, `moved_out` and `glanced` are about. A start that
    /// failed and was started again runs in a new pane, in a tab Desk has not
    /// placed and a session 한눈에 does not list, so a new pane starts the
    /// three over. Absent in a mark an older Hide saved, which is taken as
    /// about the pane the job holds now. A device's pane id spells the device
    /// (`DESK_MACHINE_FIELDS`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    /// Its pane was placed in its bot's group once (an older Hide's: the
    /// group every bot shared); leaving it after that is the operator's
    /// move (B37).
    pub grouped: bool,
    /// Hide placed its pane where its thread's sessions go, in its bot's own
    /// group (ADR 0066, A thread's tab), recorded as it did so; anywhere else
    /// after that is the operator's move, another bot's group too. False in
    /// a mark an older Hide saved, whose `grouped` can be the group every
    /// bot shared, which the update hands to each session's own bot.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bot_placed: bool,
    pub moved_out: bool,
    pub closed: bool,
    /// The operator typed into its terminal (B36).
    pub joined: bool,
    /// Desk watches it.
    pub watched: bool,
    /// The operator saw it since it ended.
    pub read: bool,
    /// It was put among 한눈에's sessions once, when a refresh first found
    /// its pane; one pushed out of that list after it is not put back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub glanced: bool,
    pub changed_at_ms: u64,
}

impl JobMark {
    /// Makes the mark about `pane`: a start retried in a new pane is placed
    /// and listed again, so what it said of the pane before starts over; a
    /// mark saved before it named its pane is about the pane there now.
    pub(crate) fn follow_pane(&mut self, pane: &str) {
        if self.pane.as_deref() == Some(pane) {
            return;
        }
        if self.pane.is_some() {
            self.grouped = false;
            self.bot_placed = false;
            self.moved_out = false;
            self.glanced = false;
        }
        self.pane = Some(pane.to_owned());
    }
}

const SCHEMA_VERSION: u32 = 1;
/// The store's cap: the conversation's text cap with room for its framing.
const READ_CAP: u64 = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct File {
    schema_version: u32,
    #[serde(flatten)]
    stored: Stored,
}

fn encode(stored: &Stored) -> Result<Vec<u8>, String> {
    let mut stored = stored.clone();
    leave_out_outside_files(&mut stored);
    serde_json::to_vec(&File {
        schema_version: SCHEMA_VERSION,
        stored,
    })
    .map_err(|error| format!("could not be encoded: {error}"))
}

/// Takes every outside file's tab off Desk's desks, as a Workspace's stored
/// Views leave them out (`workspace_views::save`): its grant lives in the
/// desktop host that made it, and a stored one has none behind it. Answers
/// how many went.
fn leave_out_outside_files(stored: &mut Stored) -> usize {
    std::iter::once(&mut stored.views)
        .chain(stored.thread_views.iter_mut().map(|desk| &mut desk.views))
        .map(|layout| layout.remove_external(|_| false))
        .sum()
}

/// Per list, leave room for all built-in and user-defined agents plus
/// retired definitions. Sessions and built-in choices count agents. Profile
/// choices and transient read failures each count (agent, profile) pairs
/// separately. At capacity a write evicts the earliest written entry, even
/// for a live profile. A read never changes that order. An evicted account
/// can load its list again without displacing another account's selection.
pub(crate) const MAX_AGENTS_KEPT: usize = 128;

/// Keeps the [`MAX_AGENTS_KEPT`] entries written last; the oldest go first.
pub(crate) fn keep_newest_agents<T>(entries: &mut Vec<T>) {
    let excess = entries.len().saturating_sub(MAX_AGENTS_KEPT);
    entries.drain(..excess);
}

/// Leaves out of a stored Desk, read as JSON, what names as an agent a text
/// that is no kind at all (one a later build's rule allows, or a hand edit),
/// so the rest of the store reads as it was: the selection and the default
/// agent fall back to none, and that text's last session and choices go. A
/// conversation item that names one is dropped on its own
/// ([`decode_items`]). Answers how many values it left out.
fn leave_out_what_is_no_kind(file: &mut serde_json::Value) -> usize {
    use serde_json::Value;
    let no_kind = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .is_some_and(|id| AdapterId::named(id).is_none())
    };
    let mut left_out = 0;
    for (section, key) in [("selection", "agent"), ("settings", "default_agent")] {
        if let Some(section) = file.get_mut(section).and_then(Value::as_object_mut)
            && no_kind(section.get(key))
        {
            section.insert(key.to_owned(), Value::Null);
            left_out += 1;
        }
    }
    for list in ["sessions", "choices", "profile_choices"] {
        if let Some(entries) = file.get_mut(list).and_then(Value::as_array_mut) {
            let before = entries.len();
            entries.retain(|entry| !no_kind(entry.get(0)));
            left_out += before - entries.len();
        }
    }
    left_out
}

fn decode(bytes: &[u8]) -> Result<Stored, String> {
    // An agent kind is kept as written, whether or not this build speaks
    // with it: which kinds are agents is known only once the definition
    // files are read, after this store, and is asked where one is used.
    let mut file: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| format!("could not be decoded: {error}"))?;
    let left_out = leave_out_what_is_no_kind(&mut file);
    if left_out > 0 {
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk_store.unknown_agent_left_out",
            "values": left_out,
        }));
    }
    let file: File =
        serde_json::from_value(file).map_err(|error| format!("could not be decoded: {error}"))?;
    if file.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "has schema version {}, expected {SCHEMA_VERSION}",
            file.schema_version
        ));
    }
    let mut stored = file.stored;
    let outside = leave_out_outside_files(&mut stored);
    if outside > 0 {
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk_store.outside_files_left_out",
            "views": outside,
        }));
    }
    // A notice this build no longer makes is never shown again.
    stored.conversation.items.retain(|item| {
        !matches!(
            item,
            DeskItem::Notice {
                notice: DeskNotice::Retired,
                ..
            }
        )
    });
    stored.conversation.trim();
    keep_newest_agents(&mut stored.sessions);
    stored.queue.truncate(MAX_QUEUE);
    // A start is a fact of the thread running it, which no hided before
    // this one left behind: read from the file, it waits again, and asking
    // the same intent again converges on what the ledger already holds.
    for job in &mut stored.queue {
        if job.state == QueuedState::Starting {
            job.state = QueuedState::Waiting;
        }
    }
    stored.queued.retain(|message| {
        (!message.text.is_empty() || !message.attachments.is_empty())
            && message.text.len() <= MAX_MESSAGE_BYTES
    });
    // One past the cap: a message the agent did not take goes back ahead
    // of a full line.
    stored.queued.truncate(crate::model::DESK_QUEUED_MAX + 1);
    let excess = stored.marks.len().saturating_sub(MAX_MARKS);
    stored.marks.drain(..excess);
    stored.named.retain(|named| {
        named.pane_id.len() <= 1024
            && named.agent_kind.len() <= 64
            && named
                .thread
                .as_ref()
                .is_none_or(crate::runtime::ThreadReference::bounded)
    });
    let excess = stored.named.len().saturating_sub(MAX_NAMED_SESSIONS);
    stored.named.drain(..excess);
    let width = |width: Option<u32>| {
        width.filter(|width| (1..=crate::model::DESK_LANE_WIDTH_MAX).contains(width))
    };
    stored.lane.view_width = width(stored.lane.view_width);
    stored.lane.session_width = width(stored.lane.session_width);
    stored.lane.list_width = width(stored.lane.list_width);
    if std::mem::take(&mut stored.lane.shared_glance_folded) {
        stored
            .lane
            .change_side(bots::DEFAULT_BOT.to_owned(), |side| {
                side.glance_folded = true;
            });
    }
    // The sides of bots no longer kept go once the bots are read
    // (`Runtime::desk_sides_settle`).
    for side in stored.lane.bot_sides.values_mut() {
        side.session = side
            .session
            .take()
            .filter(|pane| !pane.is_empty() && pane.len() <= crate::model::DESK_SIDE_PANE_BYTES);
    }
    stored
        .lane
        .bot_sides
        .retain(|_, side| *side != crate::model::DeskBotSide::default());
    keep_newest_agents(&mut stored.choices);
    keep_newest_agents(&mut stored.profile_choices);
    for (_, choices) in stored.choices.iter_mut().chain(&mut stored.profile_choices) {
        choices.models.truncate(hide_desk::session::MAX_CHOICES);
        choices.efforts.truncate(hide_desk::session::MAX_CHOICES);
    }
    Ok(stored)
}

#[cfg(test)]
pub(crate) fn encode_for_test(stored: &Stored) -> Vec<u8> {
    encode(stored).expect("encodes")
}

#[cfg(test)]
pub(crate) fn decode_for_test(bytes: &[u8]) -> Result<Stored, String> {
    decode(bytes)
}

/// Desk's stores as a start reads them, before the lock: `desk.json`, the
/// bots (`bots.json`, made from `desk.json` on the first start of a build
/// with many bots) and the threads, whose lines get back the bot an older
/// Hide left out ([`thread_store::restore`]).
pub(crate) struct Restored {
    /// Desk's folder (`hide_kit::layout::desk_dir`).
    pub folder: std::path::PathBuf,
    /// Desk's sent files (`hide_kit::layout::desk_attachments`), where a
    /// bot's picture is kept.
    pub files: std::path::PathBuf,
    /// Desk's folder with its links followed, when it is there.
    pub folder_canonical: Option<std::path::PathBuf>,
    pub store: DeskStore,
    pub stored: Stored,
    pub bots_restored: bots::BotsRestored,
    pub threads: thread_store::ThreadStore,
    pub threads_restored: thread_store::ThreadsRestored,
    /// The rooms this Hide took over, each of a thread whose turn goes on.
    pub taken: Vec<left_rooms::TakenRoom>,
    /// The highest grant an agent an earlier Hide left acts under.
    pub grant: u64,
}

/// Reads Desk's stores under `state_dir`, off the lock.
pub(crate) fn restore(state_dir: &std::path::Path) -> Restored {
    use hide_kit::layout;
    let store = DeskStore::new(layout::desk_store(state_dir));
    let read = store.read();
    let unread = read.is_none();
    let mut stored = read.unwrap_or_default();
    let bots_path = layout::desk_bots_store(state_dir);
    let bots_restored = bots::restore(&bots_path, &stored);
    if unread && let Some(copy) = &bots_restored.list.copy {
        // `desk.json` holds a copy of the default bot's agent. Unread or
        // gone, it is no older Hide's change to it
        // (`Runtime::desk_bot_copy_matched`): it counts as what this build
        // last wrote there.
        stored.settings.default_agent = copy.copied;
    }
    // Before any thread is read: a turn that goes on in its room is settled
    // as nothing.
    let mut left = left_rooms::LeftRooms::find(state_dir, stored.settings.enabled);
    // Hide Bot's threads, and the move of an older Desk's one conversation
    // into thread 1 (D-17).
    let threads_dir = layout::desk_threads_dir(state_dir);
    let mut threads_restored = match &bots_restored.unreadable {
        // Read against a list that lacks them, the made bots' conversations
        // and threads would lose their lines at the next save.
        Some(reason) => thread_store::ThreadsRestored::unread(reason.clone()),
        None => thread_store::restore(
            &threads_dir,
            &layout::desk_store(state_dir),
            &layout::desk_store_backup(state_dir),
            &mut stored,
            bots_restored.list.first_thread,
            &mut left,
        ),
    };
    if threads_restored.unreadable.is_none()
        && let Err(reason) = thread_store::rooms::restore(
            &threads_dir,
            &bots_restored.list,
            &stored.selection,
            &mut threads_restored,
            &mut left,
        )
    {
        crate::diagnostic!(
            serde_json::json!({"component":"desk","kind":"desk.rooms_unreadable","message":reason})
        );
        threads_restored.unreadable = Some(reason);
    }
    let (taken, grant) = left.at_work(|number| {
        threads_restored
            .index
            .lines
            .iter()
            .find(|line| line.number == number)
    });
    Restored {
        taken,
        grant,
        folder: layout::desk_dir(state_dir),
        files: layout::desk_attachments(state_dir),
        folder_canonical: bots::canonical_folder(&layout::desk_dir(state_dir)),
        store,
        stored,
        bots_restored,
        threads: thread_store::ThreadStore::new(threads_dir, bots_path),
        threads_restored,
    }
}

/// Desk's file (`hide_kit::layout::desk_store`), written off the lock.
pub(crate) struct DeskStore {
    path: PathBuf,
    file: LatestFile<Stored>,
}

impl DeskStore {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self::with_encoder(path, encode)
    }

    pub(crate) fn with_encoder(
        path: PathBuf,
        encode: fn(&Stored) -> Result<Vec<u8>, String>,
    ) -> Self {
        Self {
            file: LatestFile::new(path.clone(), "hide-desk-save", "desk", "desk_store", encode),
            path,
        }
    }

    /// The last run's Desk, read before the runtime lock is taken. A file
    /// that cannot be read is kept, says why in the log and is none, as one
    /// that is not there is.
    fn read(&self) -> Option<Stored> {
        match read_or_set_aside(&self.path, READ_CAP, decode) {
            Ok(stored) => stored,
            Err(unread) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "desk",
                    "kind": "desk_store.restore_failed",
                    "message": unread.to_string(),
                }));
                None
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn restore(&self) -> Stored {
        self.read().unwrap_or_default()
    }

    pub(crate) fn save(&self, stored: Stored) {
        self.file.save(stored);
    }

    /// [`Self::save`], with the wait for that write.
    pub(crate) fn save_written(&self, stored: Stored) -> crate::latest_file::Written {
        self.file.save_written(stored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DeskMention, DeskReplyState};

    /// PRD external-connections B43: settings saved off stay off whatever
    /// the default, and a store written before the switch existed reads
    /// as the off it was then.
    #[test]
    fn hide_bots_saved_switch_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("desk.json");
        let mut stored = Stored::default();
        stored.settings.enabled = false;
        std::fs::write(&path, encode(&stored).unwrap()).unwrap();
        assert!(!DeskStore::new(path.clone()).restore().settings.enabled);

        let mut value: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        value["settings"].as_object_mut().unwrap().remove("enabled");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(!DeskStore::new(path).restore().settings.enabled);
    }

    /// PRD desk-own-desk B29, B30: Desk's desk is read on its own. A tree this
    /// build cannot read is an empty desk and the conversation stays; a
    /// store from before Desk's desk reads as an empty one; a View this
    /// build never writes there goes.
    #[test]
    fn desks_desk_is_read_on_its_own_and_an_unreadable_one_leaves_the_rest() {
        let mut stored = Stored::default();
        stored.conversation.push(user(1, "kept"));
        let mut value: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        value["views"] = serde_json::json!({"root": "not a tree"});
        let read = decode(&serde_json::to_vec(&value).unwrap()).expect("the store reads");
        assert_eq!(read.views.display_count(), 0);
        assert_eq!(read.conversation.items.len(), 1, "the conversation stays");

        value.as_object_mut().unwrap().remove("views");
        let read = decode(&serde_json::to_vec(&value).unwrap()).expect("an older store reads");
        assert_eq!(read.views.display_count(), 0);

        let mut views = crate::view_layout::Layout::default();
        let area = views.active_area().id.clone();
        let mut kept = views.new_display(
            "/p/a.md",
            crate::view_layout::DisplayKind::File,
            None,
            false,
        );
        kept.origin = Some(crate::view_layout::ViewOrigin {
            device_id: "d".into(),
            path: "/p".into(),
        });
        let stray = views.new_display(
            "/p/b.md",
            crate::view_layout::DisplayKind::File,
            None,
            false,
        );
        let diff = views.new_display(
            "/p/c.md",
            crate::view_layout::DisplayKind::Diff,
            Some(false),
            false,
        );
        for display in [kept, stray, diff] {
            views.append(&area, display).unwrap();
        }
        value["views"] = serde_json::to_value(&views).unwrap();
        let read = decode(&serde_json::to_vec(&value).unwrap()).unwrap();
        let paths: Vec<_> = read
            .views
            .displays()
            .map(|display| display.path.clone())
            .collect();
        assert_eq!(
            paths,
            vec!["/p/a.md".to_owned()],
            "a file with no checkout and a diff go"
        );
    }

    #[test]
    fn restarting_with_excess_profile_lists_keeps_the_latest_writes() {
        let mut store = Stored::default();
        for i in 0..=MAX_AGENTS_KEPT {
            store.profile_choices.push((
                AdapterId::CLAUDE,
                KnownChoices {
                    profile: Some(i.to_string()),
                    profile_version: Some(7),
                    ..Default::default()
                },
            ));
        }
        let saved = decode(&encode(&store).unwrap()).unwrap();
        assert_eq!(saved.profile_choices.len(), MAX_AGENTS_KEPT);
        assert_eq!(saved.profile_choices[0].1.profile.as_deref(), Some("1"));
        let newest = &saved.profile_choices.last().unwrap().1;
        assert_eq!(newest.profile, Some(MAX_AGENTS_KEPT.to_string()));
        assert_eq!(newest.profile_version, Some(7));
    }

    #[test]
    fn saved_acp_choices_restart_separately_by_account_and_stay_bounded() {
        let mut store = Stored::default();
        let make = |profile: Option<&str>, prefix: &str| {
            let values: Vec<_> = (1..=69)
                .map(|i| DeskChoiceSnapshot {
                    id: format!("{prefix}-{i}"),
                    label: i.to_string(),
                    runs: None,
                    cli_default: false,
                    default_effort: None,
                })
                .collect();
            KnownChoices {
                profile: profile.map(str::to_owned),
                models: values.clone(),
                efforts: values,
                ..Default::default()
            }
        };
        for agent in AdapterId::all() {
            store.choices.push((agent, make(None, "home")));
            store
                .profile_choices
                .push((agent, make(Some("work"), "office")));
        }
        let saved = decode(&encode(&store).unwrap()).unwrap();
        for (list, profile, last) in [
            (&saved.choices, None, "home-64"),
            (&saved.profile_choices, Some("work"), "office-64"),
        ] {
            assert_eq!(list.len(), AdapterId::all().count());
            for (_, choices) in list {
                assert_eq!(choices.profile.as_deref(), profile);
                assert_eq!(choices.models.len(), 64);
                assert_eq!(choices.efforts.len(), 64);
                assert_eq!(choices.models[63].id, last);
            }
        }
    }

    /// An agent's kind is the id of a definition file, which is read after
    /// this store and can be gone the next start (mission-164): a store
    /// naming a kind this build lists no agent for (Goose, which Hide
    /// stopped supporting, or an operator's file since removed) reads whole
    /// and is written back naming it, so the agent is there again when its
    /// file is. Only an item of a kind this build does not make (the switch
    /// to it) is passed by, and nothing else with it.
    #[test]
    fn a_store_naming_a_kind_no_agent_is_listed_for_reads_and_writes_back_as_written() {
        let goose = AdapterId::named("goose").expect("a well-formed kind");
        assert!(!goose.listed());
        let mut stored = Stored::default();
        stored.conversation.push(user(1, "kept"));
        stored.conversation.push(reply(2, Vec::new()));
        stored
            .sessions
            .push((AdapterId::CLAUDE, "claude-session".into()));
        let mut value: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        value["selection"]["agent"] = "goose".into();
        value["settings"]["default_agent"] = "goose".into();
        value["sessions"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(["goose", "ses_1"]));
        value["choices"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(["goose", {
                "model_config": null, "models": [], "effort_config": null, "efforts": []
            }]));
        let items = value["conversation"]["items"].as_array_mut().unwrap();
        let mut theirs = items[1].clone();
        theirs["id"] = 3.into();
        theirs["agent"] = "goose".into();
        items.push(theirs);
        items.push(serde_json::json!({
            "kind": "switch", "id": 4, "from": "claude", "to": "goose", "carried": "none"
        }));

        let read = decode(&serde_json::to_vec(&value).unwrap()).expect("the store reads");

        assert_eq!(read.selection.agent, Some(goose));
        assert_eq!(read.settings.default_agent, Some(goose));
        assert_eq!(
            read.sessions,
            [
                (AdapterId::CLAUDE, "claude-session".to_owned()),
                (goose, "ses_1".to_owned())
            ]
        );
        assert_eq!(
            read.choices.iter().map(|one| one.0).collect::<Vec<_>>(),
            [goose]
        );
        let agents: Vec<_> = read
            .conversation
            .items
            .iter()
            .map(|item| match item {
                DeskItem::User { .. } => "operator",
                DeskItem::Reply { agent, .. } => agent.as_str(),
                other => panic!("an item the store did not hold: {other:?}"),
            })
            .collect();
        assert_eq!(agents, ["operator", "claude", "goose"]);

        let written: serde_json::Value = serde_json::from_slice(&encode(&read).unwrap()).unwrap();
        assert_eq!(written["selection"]["agent"], "goose");
        assert_eq!(written["settings"]["default_agent"], "goose");
        assert_eq!(
            written["sessions"][1],
            serde_json::json!(["goose", "ses_1"])
        );
        assert_eq!(written["choices"][0][0], "goose");
        assert_eq!(written["conversation"]["items"][2]["agent"], "goose");
    }

    /// Review round 1 of mission-164: a text that is no kind at all (a later
    /// build's rule for an id, a hand edit) costs the store only what names
    /// it. Read as a kind it failed the whole file, and the next save wrote
    /// the operator's selection, settings and conversation over.
    #[test]
    fn a_store_naming_a_text_that_is_no_kind_leaves_only_that_out() {
        assert!(AdapterId::named("Open Code!").is_none());
        let mut stored = Stored::default();
        stored.conversation.push(user(1, "kept"));
        stored.conversation.push(reply(2, Vec::new()));
        stored
            .sessions
            .push((AdapterId::CLAUDE, "claude-session".into()));
        let mut value: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        value["selection"]["agent"] = "Open Code!".into();
        value["settings"]["default_agent"] = "Open Code!".into();
        value["sessions"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(["Open Code!", "ses_1"]));
        value["choices"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(["Open Code!", {
                "model_config": null, "models": [], "effort_config": null, "efforts": []
            }]));
        let items = value["conversation"]["items"].as_array_mut().unwrap();
        let mut theirs = items[1].clone();
        theirs["id"] = 3.into();
        theirs["agent"] = "Open Code!".into();
        items.push(theirs);

        let read = decode(&serde_json::to_vec(&value).unwrap()).expect("the store reads");

        assert_eq!(read.selection.agent, None);
        assert_eq!(read.settings.default_agent, None);
        assert_eq!(
            read.sessions,
            [(AdapterId::CLAUDE, "claude-session".to_owned())]
        );
        assert!(read.choices.is_empty());
        assert_eq!(read.conversation.items.len(), 2);
    }

    /// The sessions and choices kept per agent are bounded (the kinds are
    /// open now): past the cap the ones written longest ago go.
    #[test]
    fn the_agents_a_store_keeps_a_session_of_are_capped_at_the_newest() {
        let mut stored = Stored::default();
        for n in 0..MAX_AGENTS_KEPT + 3 {
            let kind = AdapterId::named(&format!("agent-{n}")).expect("a well-formed kind");
            stored.sessions.push((kind, format!("s{n}")));
        }
        let read = decode(&encode(&stored).unwrap()).expect("the store reads");
        assert_eq!(read.sessions.len(), MAX_AGENTS_KEPT);
        assert_eq!(read.sessions[0].1, "s3");
        assert_eq!(
            read.sessions.last().unwrap().1,
            format!("s{}", MAX_AGENTS_KEPT + 2)
        );
    }

    /// PRD desk-own-desk B28, D-10: a saved tree past the 32 Views closes the
    /// ones looked at longest ago as it is read, and a page keeps the
    /// session's checkout it loads from.
    #[test]
    fn a_saved_desk_past_thirty_two_views_reads_back_its_newest_and_a_page_keeps_its_checkout() {
        use crate::view_layout::{DisplayKind, Layout, MAX_VIEW_DISPLAYS, ViewOrigin};
        let origin = ViewOrigin {
            device_id: "d".into(),
            path: "/p".into(),
        };
        let mut views = Layout::default();
        let area = views.active_area().id.clone();
        for n in 0..MAX_VIEW_DISPLAYS {
            let mut file =
                views.new_display(&format!("/p/f{n:02}.md"), DisplayKind::File, None, false);
            file.origin = Some(origin.clone());
            file.last_focused_unix_ms = 10 + n as u64;
            views.append(&area, file).unwrap();
        }
        let mut page = views.new_browser_display("http://localhost:5173/", 1);
        page.origin = Some(origin.clone());
        page.last_focused_unix_ms = 100;
        // The 33rd View, which no tree this build keeps would hold, written
        // into the saved file's one area.
        let mut tree = serde_json::to_value(&views).unwrap();
        fn displays(value: &mut serde_json::Value) -> Option<&mut Vec<serde_json::Value>> {
            match value {
                serde_json::Value::Object(map) => {
                    if map.get("displays").is_some_and(serde_json::Value::is_array) {
                        return map.get_mut("displays")?.as_array_mut();
                    }
                    map.values_mut().find_map(displays)
                }
                serde_json::Value::Array(items) => items.iter_mut().find_map(displays),
                _ => None,
            }
        }
        displays(&mut tree)
            .expect("the area's Views")
            .push(serde_json::to_value(&page).unwrap());
        let mut value: serde_json::Value =
            serde_json::from_slice(&encode(&Stored::default()).unwrap()).unwrap();
        value["views"] = tree;

        let read = decode(&serde_json::to_vec(&value).unwrap()).unwrap();

        assert_eq!(read.views.display_count(), MAX_VIEW_DISPLAYS);
        let paths: Vec<_> = read
            .views
            .displays()
            .map(|display| display.path.clone())
            .collect();
        assert!(!paths.contains(&"/p/f00.md".to_owned()), "the oldest went");
        let page = read
            .views
            .displays()
            .find(|display| display.kind == DisplayKind::Browser)
            .expect("the page stays");
        assert_eq!(page.origin.as_ref(), Some(&origin));
    }

    /// Operator decision 2026-12-04: the room's desk keeps Desk's caller
    /// name and each thread's desk is keyed under it by its number, spelled
    /// one way only, so no checkout's path and no seat's caller id
    /// (`hide:desk:<grant>`) reads as a desk.
    #[test]
    fn a_desk_key_reads_as_the_room_or_one_thread_and_nothing_else_does() {
        assert_eq!(DeskSlot::of_path("hide:desk"), Some(DeskSlot::Room));
        assert_eq!(
            DeskSlot::of_path("hide:desk/thread/12"),
            Some(DeskSlot::Thread(12))
        );
        for slot in [
            DeskSlot::Room,
            DeskSlot::Thread(1),
            DeskSlot::Thread(u64::MAX),
        ] {
            assert_eq!(DeskSlot::of_path(&slot.path()), Some(slot));
        }
        for other in [
            "hide:desk:12",
            "hide:desk/thread/",
            "hide:desk/thread/0",
            "hide:desk/thread/012",
            "hide:desk/thread/+1",
            "hide:desk/thread/12/x",
            "hide:desk/thread/18446744073709551616",
            "/work/hide:desk",
            "C:/hide:desk/thread/1",
            "",
        ] {
            assert_eq!(DeskSlot::of_path(other), None, "{other}");
        }
    }

    /// A restart keeps each thread's desk as it was saved, one desk a
    /// thread, and at most [`MAX_THREAD_DESKS`] of them, the ones changed
    /// last; a desk with no tab or that does not read is dropped alone, and
    /// an older Hide's store with no thread desks reads as none.
    #[test]
    fn a_restart_reads_back_the_sixteen_thread_desks_changed_last() {
        use crate::view_layout::{DisplayKind, Layout, ViewOrigin};
        let desk = |thread: u64, used_ms: u64| {
            let mut views = Layout::default();
            let area = views.active_area().id.clone();
            let mut file =
                views.new_display(&format!("/p/t{thread}.md"), DisplayKind::File, None, false);
            file.origin = Some(ViewOrigin {
                device_id: "d".into(),
                path: "/p".into(),
            });
            views.append(&area, file).unwrap();
            ThreadDesk {
                thread,
                used_ms,
                views,
            }
        };
        let stored = Stored {
            thread_views: (1..=18).map(|thread| desk(thread, thread * 10)).collect(),
            ..Stored::default()
        };
        let mut value: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        let desks = value["thread_views"].as_array_mut().unwrap();
        // An older copy of thread 18's desk, an empty one and one that does
        // not read.
        desks.push(serde_json::to_value(desk(18, 1)).unwrap());
        desks.push(
            serde_json::to_value(ThreadDesk {
                thread: 30,
                used_ms: 999,
                views: Layout::default(),
            })
            .unwrap(),
        );
        desks.push(serde_json::json!({"thread": "x", "used_ms": 1000, "views": {}}));

        let read = decode(&serde_json::to_vec(&value).unwrap()).unwrap();

        let threads: Vec<u64> = read.thread_views.iter().map(|desk| desk.thread).collect();
        assert_eq!(threads, (3..=18).collect::<Vec<_>>(), "the 16 changed last");
        assert_eq!(
            read.thread_views.last().unwrap().used_ms,
            180,
            "the newest copy"
        );
        assert_eq!(read.thread_views[0].views.display_count(), 1);

        let mut older: serde_json::Value =
            serde_json::from_slice(&encode(&Stored::default()).unwrap()).unwrap();
        assert!(
            older.get("thread_views").is_none(),
            "no key while there is none"
        );
        older.as_object_mut().unwrap().remove("thread_views");
        assert!(
            decode(&serde_json::to_vec(&older).unwrap())
                .unwrap()
                .thread_views
                .is_empty()
        );
    }

    /// The fields of Desk's store that name a machine, which the node-id
    /// migration does not map yet (with-hide/hide issue 3044): a View's
    /// checkout's machine and the machine of the agent that opened it (Desk's
    /// own agent's is the core's node), a 한눈에 session on a connected device
    /// and the pane a job's mark is about (each pane id spells the device), a
    /// named session's machine, a queued spawn's machine and the session a
    /// bot room keeps open at its right (`*` there is any bot's id). A new
    /// field that names a machine fails here, so it reaches that issue's list
    /// instead of a renamed device unnoticed.
    const DESK_MACHINE_FIELDS: &[&str] = &[
        "/glance/*/pane_id",
        "/marks/*/pane",
        "/named/*/session/device_id",
        "/panel_widths/bot_sides/*/session",
        "/queue/*/command/machine",
        "/thread_views/*/views/root/area/displays/*/opener/device_id",
        "/thread_views/*/views/root/area/displays/*/openers/*/device_id",
        "/thread_views/*/views/root/area/displays/*/origin/device_id",
        "/views/root/area/displays/*/opener/device_id",
        "/views/root/area/displays/*/openers/*/device_id",
        "/views/root/area/displays/*/origin/device_id",
    ];

    #[test]
    fn the_machine_ids_desks_store_saves_are_the_listed_ones() {
        use crate::view_layout::{DisplayKind, ViewOrigin};
        let origin = ViewOrigin {
            device_id: "d".into(),
            path: "/p".into(),
        };
        let mut stored = Stored::default();
        let area = stored.views.active_area().id.clone();
        let mut file = stored
            .views
            .new_display("/p/a.md", DisplayKind::File, None, false);
        file.origin = Some(origin.clone());
        file.opened_by(
            crate::view_feedback::Opener {
                device_id: "d".into(),
                terminal_id: crate::workspace_control::DESK_CALLER.into(),
                session: None,
                resume: None,
                resume_path: None,
                provider: "codex".into(),
                name: "Desk".into(),
                profile: None,
                thread: None,
                proved_terminal: None,
            },
            1,
        );
        stored.views.append(&area, file).unwrap();
        stored.keep_glance("remote:d:pane:p2", 1);
        stored.marks.push(JobMark {
            intent: "desk:2".into(),
            pane: Some("remote:d:pane:p3".into()),
            ..JobMark::default()
        });
        stored.lane.change_side("b1".into(), |side| {
            side.thread = Some(1);
            side.session = Some("remote:d:pane:p4".into());
        });
        let mut page = stored
            .views
            .new_browser_display("http://localhost:5173/", 1);
        page.origin = Some(origin);
        stored.views.append(&area, page).unwrap();
        stored.named.push(NamedSession {
            pane_id: "p1".into(),
            session: crate::links::ledger::SessionIdentity {
                device_id: "d".into(),
                agent: "codex".into(),
                session_id: "s1".into(),
            },
            agent_kind: "codex".into(),
            thread: None,
        });
        stored.queue.push(QueuedJob {
            intent: "desk:1".into(),
            command: crate::coordination::Command::Spawn {
                pick: None,
                parent: None,
                machine: Some("d".into()),
                name: "worker".into(),
                intent: "desk:1".into(),
                kind: "codex".into(),
                repo: Some("/r".into()),
                branch: Some("main".into()),
                path: None,
                args: Vec::new(),
                launch: Default::default(),
                task: None,
                brief: Some("go".into()),
                beside: false,
                group: None,
                mission: None,
                plan_node: None,
                plan: None,
                profile: None,
            },
            queued_at_ms: 1,
            state: QueuedState::Waiting,
            code: None,
        });
        // A thread's desk holds the same Views as the room's.
        stored.thread_views.push(ThreadDesk {
            thread: 1,
            used_ms: 1,
            views: stored.views.clone(),
        });
        let saved: serde_json::Value = serde_json::from_slice(&encode(&stored).unwrap()).unwrap();

        fn walk(
            value: &serde_json::Value,
            at: String,
            found: &mut std::collections::BTreeSet<String>,
        ) {
            match value {
                serde_json::Value::Object(map) => {
                    // A map keyed by bot id names any bot's entry.
                    let by_id = at.ends_with("/bot_sides");
                    for (key, value) in map {
                        let here = if by_id {
                            format!("{at}/*")
                        } else {
                            format!("{at}/{key}")
                        };
                        if matches!(key.as_str(), "device_id" | "machine" | "node" | "device") {
                            found.insert(here.clone());
                        }
                        walk(value, here, found);
                    }
                }
                serde_json::Value::Array(items) => {
                    for item in items {
                        walk(item, format!("{at}/*"), found);
                    }
                }
                // A connected device's pane id spells its machine.
                serde_json::Value::String(text) if text.starts_with("remote:") => {
                    found.insert(at);
                }
                _ => {}
            }
        }
        let mut found = std::collections::BTreeSet::new();
        walk(&saved, String::new(), &mut found);

        assert_eq!(
            found.iter().map(String::as_str).collect::<Vec<_>>(),
            DESK_MACHINE_FIELDS,
            "a field of desk.json that names a machine is listed in DESK_MACHINE_FIELDS and issue 3044"
        );
    }

    /// A job's mark naming its device's pane, as this build saves it, over
    /// every folder a release wrote: the start's migrations leave it as it
    /// was, a second start writes nothing, and Desk reads the same pane back.
    /// No release writes `marks[].pane` yet, so this build's own code writes
    /// it (docs/TESTING.md, Upgrading a released state folder).
    #[test]
    fn a_marks_device_pane_over_a_released_state_folder_is_the_same_at_the_next_start() {
        use crate::node_migration::upgrade_tests::{fixtures, second_start, started};
        let folders = fixtures();
        assert!(!folders.is_empty(), "no released state folder was found");
        let pane = "remote:de510000000000000000000000000002:pane:p1";
        for folder in folders {
            let tag = folder.file_name().unwrap().to_string_lossy().into_owned();
            let state = started(&folder);
            let path = hide_kit::layout::desk_store(state.path());
            let mut stored = DeskStore::new(path.clone()).restore();
            stored.marks.push(JobMark {
                intent: "release-state-desk-job".into(),
                pane: Some(pane.into()),
                grouped: true,
                glanced: true,
                ..JobMark::default()
            });
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, encode(&stored).unwrap()).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            }

            assert_eq!(second_start(state.path()), Vec::<String>::new(), "{tag}");
            let read = DeskStore::new(path).restore();
            let mark = read
                .marks
                .iter()
                .find(|mark| mark.intent == "release-state-desk-job")
                .unwrap_or_else(|| panic!("{tag}: the mark is read"));
            assert_eq!(mark.pane.as_deref(), Some(pane), "{tag}");
            assert!(mark.grouped && mark.glanced, "{tag}");
        }
    }

    /// A thread's desk naming its device, as this build saves it, over every
    /// folder a release wrote: a page loading from a connected device's
    /// checkout and opened by an agent there. The start's migrations leave
    /// both machine ids as they were, a second start writes nothing, and the
    /// desk reads back the same. No release writes `thread_views` yet, so this
    /// build's own code writes it (docs/TESTING.md, Upgrading a released state
    /// folder).
    #[test]
    fn a_thread_desks_device_over_a_released_state_folder_is_the_same_at_the_next_start() {
        use crate::node_migration::upgrade_tests::{fixtures, second_start, started};
        use crate::view_feedback::Opener;
        use crate::view_layout::{DisplayKind, Layout, ViewOrigin};
        let folders = fixtures();
        assert!(!folders.is_empty(), "no released state folder was found");
        let device = "de510000000000000000000000000002";
        let opener = Opener {
            device_id: device.into(),
            terminal_id: "p1".into(),
            session: None,
            resume: None,
            resume_path: None,
            provider: "claude".into(),
            name: "release-state-session".into(),
            profile: None,
            thread: Some(1),
            proved_terminal: None,
        };
        for folder in folders {
            let tag = folder.file_name().unwrap().to_string_lossy().into_owned();
            let state = started(&folder);
            let path = hide_kit::layout::desk_store(state.path());
            let mut stored = DeskStore::new(path.clone()).restore();
            let mut views = Layout::default();
            let area = views.active_area().id.clone();
            let mut page = views.new_display("", DisplayKind::Browser, None, false);
            page.url = Some("file:///work/report.html".into());
            page.origin = Some(ViewOrigin {
                device_id: device.into(),
                path: "/work".into(),
            });
            page.opener = Some(opener.clone());
            page.openers = vec![opener.clone()];
            views.append(&area, page).unwrap();
            stored.thread_views.push(ThreadDesk {
                thread: 1,
                used_ms: 1,
                views,
            });
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, encode(&stored).unwrap()).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            }

            assert_eq!(second_start(state.path()), Vec::<String>::new(), "{tag}");
            let read = DeskStore::new(path).restore();
            let desk = read
                .thread_views
                .iter()
                .find(|desk| desk.thread == 1)
                .unwrap_or_else(|| panic!("{tag}: the thread's desk is read"));
            let page = desk
                .views
                .displays()
                .next()
                .unwrap_or_else(|| panic!("{tag}: its page is read"));
            assert_eq!(
                page.origin.as_ref().map(|origin| origin.device_id.as_str()),
                Some(device),
                "{tag}"
            );
            assert_eq!(
                page.opener.as_ref().map(|opener| opener.device_id.as_str()),
                Some(device),
                "{tag}"
            );
            assert_eq!(page.openers, std::slice::from_ref(&opener), "{tag}");
        }
    }

    /// A bot room's session on a connected device, kept at its right as this
    /// build saves it, over every folder a release wrote: the start's
    /// migrations leave the pane id, which spells the device, as it was, a
    /// second start writes nothing, and the room reads back the same side.
    /// No release writes `lane.bot_sides` yet, so this build's own code
    /// writes it (docs/TESTING.md, Upgrading a released state folder).
    #[test]
    fn a_bot_rooms_device_session_over_a_released_state_folder_is_the_same_at_the_next_start() {
        use crate::node_migration::upgrade_tests::{fixtures, second_start, started};
        let folders = fixtures();
        assert!(!folders.is_empty(), "no released state folder was found");
        let pane = "remote:de510000000000000000000000000002:pane:p1";
        for folder in folders {
            let tag = folder.file_name().unwrap().to_string_lossy().into_owned();
            let state = started(&folder);
            let path = hide_kit::layout::desk_store(state.path());
            let mut stored = DeskStore::new(path.clone()).restore();
            stored.lane.change_side(bots::DEFAULT_BOT.into(), |side| {
                side.session = Some(pane.into());
                side.from = Some(1);
            });
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, encode(&stored).unwrap()).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            }

            assert_eq!(second_start(state.path()), Vec::<String>::new(), "{tag}");
            let read = DeskStore::new(path).restore();
            let side = read
                .lane
                .bot_sides
                .get(bots::DEFAULT_BOT)
                .unwrap_or_else(|| panic!("{tag}: the room's side is read"));
            assert_eq!(side.session.as_deref(), Some(pane), "{tag}");
            assert_eq!(side.from, Some(1), "{tag}");
        }
    }

    fn user(id: u64, text: &str) -> DeskItem {
        DeskItem::User {
            id,
            text: text.into(),
            at_ms: 0,
            mentions: Vec::<DeskMention>::new(),
            attachments: Vec::new(),
            author: Default::default(),
            intent: None,
            spoken: false,
            call: None,
        }
    }

    #[test]
    fn a_room_handover_bounds_utf8_and_keeps_the_latest_placed_words_and_read_address() {
        let mut carry = super::Carry::default();
        let latest = "가".repeat(24_000) + "끝";
        assert!(!carry.take(&[user(8, "earlier"), user(5, &latest)]));
        let text = carry.finish(123).unwrap();
        assert!(text.len() <= 64 * 1024);
        assert!(text.contains("hide thread read 123 --before 5"));
        assert!(text.contains("partial") && text.contains("Operator: "));
        assert!(text.ends_with("끝"));
        assert!(!text.contains("earlier"));
    }

    #[test]
    fn the_oldest_items_move_to_parts_past_the_item_cap() {
        let mut conversation = Conversation::default();
        for id in 0..(MAX_ITEMS as u64 + 3) {
            conversation.push(user(id, "hi"));
        }
        assert!(conversation.items.len() <= MAX_ITEMS);
        assert_eq!(conversation.dropped, 0);
        assert_eq!(conversation.archive.parts, 1);
        assert_eq!(
            conversation.items.last().unwrap().id(),
            MAX_ITEMS as u64 + 2
        );
    }

    #[test]
    fn the_oldest_items_move_past_the_text_cap_but_the_newest_stays() {
        let mut conversation = Conversation::default();
        let big = "x".repeat(MAX_TEXT_BYTES / 2 + 1);
        conversation.push(user(1, &big));
        conversation.push(user(2, &big));
        assert_eq!(conversation.items.len(), 1);
        assert_eq!(conversation.items[0].id(), 2);
        conversation.push(user(3, &"y".repeat(MAX_TEXT_BYTES + 1)));
        assert_eq!(conversation.items.len(), 1);
        assert_eq!(conversation.items[0].id(), 3);
    }

    /// A subagent's answer past the cap is cut and says so, its facts kept
    /// and nothing else of the reader's update; a call that is no mark is
    /// not kept as one.
    #[test]
    fn a_background_end_keeps_its_facts_and_a_subagent_s_answer_within_the_cap() {
        let answer = "끝났어요 ".repeat(MAX_BACKGROUND_OUTPUT_BYTES / 4);
        let end = serde_json::json!({"sessionUpdate": "tool_call", "toolCallId": "bg:a1", "title": "",
            "kind": "think", "status": "completed", "rawOutput": "dropped",
            "content": [{"type": "content", "content": {"type": "text", "text": answer}}],
            "_meta": {"hide": {"at_ms": 5, "background_end": {"result": "ended", "kind": "subagent",
                "duration_ms": 1200, "tool_uses": 3, "description": "Review", "call": "toolu_9"}}}});
        let kept = kept_mark(&end).unwrap();
        assert_eq!(kept["_meta"], end["_meta"]);
        assert_eq!(kept.get("rawOutput"), None);
        let block = &kept["content"][0]["content"];
        assert_eq!(block["_meta"]["hide"]["truncated"], true);
        let text = block["text"].as_str().unwrap();
        assert!(answer.starts_with(text.trim_end_matches('…')));
        let line = DeskTurnLine::Tool { at: 0, call: kept };
        assert!(line.bytes() <= MAX_LINE_BYTES);
        assert_eq!(kept_mark(&call(1)), None);
    }

    /// Where background work ended stands where the turn stood when the
    /// record wrote it: before the call Desk saw later, after the words
    /// begun before it and never inside a sentence; one newer than every
    /// piece, or with no time, at the words' end; once only.
    #[test]
    fn a_background_mark_stands_where_the_turn_stood_when_the_record_wrote_it_once() {
        let mark = |task: &str, at_ms: Option<u64>| {
            let mut hide = serde_json::json!({"background_end": {"result": "ended"}});
            if let Some(at_ms) = at_ms {
                hide["at_ms"] = at_ms.into();
            }
            kept_mark(&serde_json::json!({"sessionUpdate": "tool_call",
                "toolCallId": format!("bg:{task}"), "_meta": {"hide": hide}}))
            .unwrap()
        };
        let call_at = |id: usize, at_ms: u64| {
            kept_call(
                &serde_json::json!({"toolCallId": format!("c{id}"), "title": "Bash", "kind": "execute",
                    "status": "completed"}),
                at_ms,
            )
        };
        let mut turn = TurnLines::default();
        turn.words(100, 0, false);
        turn.call(10, call_at(1, 150));
        turn.words(200, 10, false);
        // The same sentence going on begins no piece.
        turn.words(210, 30, false);
        turn.words(300, 50, true);
        turn.call(80, call_at(2, 400));
        assert!(turn.background(mark("a", Some(120)), 90));
        assert!(turn.background(mark("b", Some(250)), 90));
        assert!(turn.background(mark("e", Some(205)), 90));
        assert!(turn.background(mark("c", Some(500)), 90));
        assert!(turn.background(mark("d", None), 90));
        assert!(!turn.background(mark("a", Some(120)), 95));
        let read: Vec<(usize, &str)> = turn
            .lines
            .iter()
            .map(|line| match line {
                DeskTurnLine::Tool { at, call } => (*at, call["toolCallId"].as_str().unwrap()),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            read,
            [
                (10, "bg:a"),
                (10, "c1"),
                (50, "bg:e"),
                (50, "bg:b"),
                (80, "c2"),
                (90, "bg:c"),
                (90, "bg:d")
            ]
        );
    }

    #[test]
    fn a_streamed_markdown_block_keeps_its_fence_and_indentation_in_one_progress_line() {
        use serde_json::json;

        let mut turn = TurnLines::default();
        let mut text = String::new();
        for (when, chunk) in [(100, "```sh"), (110, "\n  printf ok"), (120, "\n```")] {
            turn.words(when, text.len(), chunk.starts_with('\n'));
            text.push_str(chunk);
        }
        turn.call(text.len(), kept_call(&json!({"toolCallId": "call:1"}), 200));
        text.push_str("\n\nThe command ran.");
        assert_eq!(turn.finish(&text), "The command ran.");

        let [
            DeskTurnLine::Tool { call: progress, .. },
            DeskTurnLine::Tool { call, .. },
        ] = turn.lines.as_slice()
        else {
            panic!("one complete progress line and its call: {:?}", turn.lines);
        };
        assert_eq!(seen_at(progress), Some(100));
        assert_eq!(progress["content"]["text"], "```sh\n  printf ok\n```");
        assert_eq!(call["toolCallId"], "call:1");
    }

    #[test]
    fn background_ends_go_after_an_intact_markdown_block_at_either_read_time() {
        use serde_json::json;

        let ends = [("bg:2", 115), ("bg:1", 105)].map(|(id, at_ms)| {
            kept_mark(&json!({"sessionUpdate": "tool_call", "toolCallId": id,
                "_meta": {"hide": {"at_ms": at_ms, "background_end": {"result": "ended"}}}}))
            .unwrap()
        });
        for (block, chunks) in [
            (
                "```sh\n  printf ok\n```",
                ["```sh", "\n  printf ok", "\n```"],
            ),
            (
                "> Résumé\n> a second line\n> a third line",
                ["> Résumé", "\n> a second line", "\n> a third line"],
            ),
        ] {
            for early in [true, false] {
                let mut turn = TurnLines::default();
                let mut text = String::new();
                for (when, chunk) in [100, 110, 120].into_iter().zip(chunks) {
                    turn.words(when, text.len(), chunk.starts_with('\n'));
                    text.push_str(chunk);
                }
                turn.words(130, text.len(), true);
                text.push_str("\n\nMore progress.");
                turn.call(text.len(), kept_call(&json!({"toolCallId": "call:1"}), 140));
                turn.words(150, text.len(), true);
                text.push_str("\n\nWhich option?");
                if early {
                    for end in &ends {
                        assert!(turn.background(end.clone(), text.len()));
                    }
                }
                let closing = turn.finish(&text);
                assert_eq!(closing, "Which option?");
                let words = turn.word_starts();
                let mut saved = reply(7, std::sync::Arc::unwrap_or_clone(turn.lines));
                let DeskItem::Reply { text, .. } = &mut saved else {
                    unreachable!()
                };
                *text = closing.to_owned();
                let mut conversation = Conversation::default();
                conversation.push(saved);
                if !early {
                    for end in &ends {
                        assert!(conversation.background(7, words.clone(), end.clone()));
                    }
                }
                let DeskItem::Reply { lines, .. } = conversation.items.last().unwrap() else {
                    unreachable!()
                };
                let shown: Vec<_> = lines
                    .iter()
                    .map(|line| {
                        let DeskTurnLine::Tool { call, .. } = line else {
                            unreachable!()
                        };
                        let label = call
                            .pointer("/content/text")
                            .or_else(|| call.get("toolCallId"))
                            .unwrap();
                        (seen_at(call).unwrap(), label.as_str().unwrap())
                    })
                    .collect();
                assert_eq!(
                    shown,
                    [
                        (100, block),
                        (105, "bg:1"),
                        (115, "bg:2"),
                        (130, "More progress."),
                        (140, "call:1")
                    ],
                    "early={early}"
                );
            }
        }
    }

    #[test]
    fn a_background_end_splits_the_same_progress_blocks_before_and_after_settlement() {
        use serde_json::json;

        let text = "첫 작업을 확인했어요.\n\n두 번째 작업을 확인할게요.\n\n세 번째 작업을 시작해요.\n\n어느 쪽으로 할까요?";
        let offsets: Vec<_> = text.match_indices("\n\n").map(|(at, _)| at).collect();
        let ends = [("bg:2", 250), ("bg:1", 150)].map(|(id, at_ms)| {
            kept_mark(&json!({"sessionUpdate": "tool_call", "toolCallId": id,
                "_meta": {"hide": {"at_ms": at_ms, "background_end": {"result": "ended"}}}}))
            .unwrap()
        });
        let ordered = |read_before_settlement: bool| {
            let mut turn = TurnLines::default();
            turn.words(100, 0, false);
            turn.words(200, offsets[0], true);
            turn.words(300, offsets[1], true);
            turn.call(offsets[2], kept_call(&json!({"toolCallId": "call:1"}), 400));
            turn.words(500, offsets[2], true);
            if read_before_settlement {
                for end in &ends {
                    assert!(turn.background(end.clone(), text.len()));
                }
            }
            let closing = turn.finish(text);
            assert_eq!(closing, "어느 쪽으로 할까요?");
            let words = turn.word_starts();
            let mut saved = reply(7, std::sync::Arc::unwrap_or_clone(turn.lines));
            if let DeskItem::Reply { text, .. } = &mut saved {
                *text = closing.to_owned();
            }
            let mut conversation = Conversation::default();
            conversation.push(saved);
            if !read_before_settlement {
                for end in &ends {
                    assert!(conversation.background(7, words.clone(), end.clone()));
                }
            }
            let DeskItem::Reply { lines, .. } = conversation.items.pop().unwrap() else {
                unreachable!();
            };
            lines
                .into_iter()
                .map(|line| {
                    let DeskTurnLine::Tool { call, .. } = line else {
                        unreachable!()
                    };
                    let stamp = seen_at(&call).unwrap();
                    let words = call
                        .pointer("/content/text")
                        .or_else(|| call.get("toolCallId"));
                    (stamp, words.unwrap().as_str().unwrap().to_owned())
                })
                .collect::<Vec<_>>()
        };
        let expected = [
            (100, "첫 작업을 확인했어요.".to_owned()),
            (150, "bg:1".to_owned()),
            (200, "두 번째 작업을 확인할게요.".to_owned()),
            (250, "bg:2".to_owned()),
            (300, "세 번째 작업을 시작해요.".to_owned()),
            (400, "call:1".to_owned()),
        ];
        assert_eq!(ordered(true), expected);
        assert_eq!(ordered(false), expected);
    }

    fn compaction_mark(at_ms: Option<u64>) -> serde_json::Value {
        let mut hide = serde_json::json!({"compaction": true});
        if let Some(at_ms) = at_ms {
            hide["at_ms"] = at_ms.into();
        }
        kept_mark(&serde_json::json!({"sessionUpdate": "tool_call_update",
            "toolCallId": format!("compaction:{}", at_ms.unwrap_or(0)), "_meta": {"hide": hide}}))
        .unwrap()
    }

    fn seen_call(id: &str, at_ms: u64) -> serde_json::Value {
        kept_call(
            &serde_json::json!({"toolCallId": id, "title": "Bash", "kind": "execute", "status": "completed"}),
            at_ms,
        )
    }

    /// Where the agent compacted stays beside the turn's lines, never among
    /// them, so an older screen draws the turn as before; it stands where
    /// the turn stood when the record wrote it, after the calls Desk saw
    /// before then at the same place in the words and before the ones it saw
    /// after, and a mark read later keeps that order around it.
    #[test]
    fn a_compaction_stands_beside_the_lines_in_the_order_the_turn_saw_them() {
        let mut turn = TurnLines::default();
        turn.words(100, 0, false);
        turn.call(10, seen_call("c1", 150));
        turn.words(200, 10, false);
        turn.call(20, seen_call("c2", 260));
        assert!(turn.background(compaction_mark(Some(250)), 20));
        turn.call(20, seen_call("c3", 300));
        assert_eq!(turn.lines.len(), 3);
        assert_eq!(
            turn.compactions,
            [DeskCompaction {
                at: 20,
                before: 1,
                at_ms: Some(250)
            }]
        );
        // A background end written before the compaction, at its place in
        // the words, goes before it; one written after it goes after.
        let end = |task: &str, at_ms: u64| {
            kept_mark(&serde_json::json!({"sessionUpdate": "tool_call", "toolCallId": format!("bg:{task}"),
                "_meta": {"hide": {"at_ms": at_ms, "background_end": {"result": "ended"}}}}))
            .unwrap()
        };
        assert!(turn.background(end("early", 240), 20));
        assert!(turn.background(end("late", 255), 20));
        let order: Vec<&str> = turn
            .lines
            .iter()
            .map(|line| match line {
                DeskTurnLine::Tool { call, .. } => call["toolCallId"].as_str().unwrap(),
                _ => "",
            })
            .collect();
        assert_eq!(order, ["c1", "bg:early", "bg:late", "c2", "c3"]);
        assert_eq!(turn.compactions[0].before, 2);
        // The same mark read again changes nothing.
        assert!(!turn.background(compaction_mark(Some(250)), 20));
        assert_eq!(turn.compactions.len(), 1);
    }

    #[test]
    fn a_compaction_keeps_its_place_when_progress_moves_out_of_the_reply() {
        let text = "First.\n\nSecond.\n\nThird.\n\nWhich option?";
        let offsets: Vec<_> = text.match_indices("\n\n").map(|(at, _)| at).collect();
        for early in [true, false] {
            let mut turn = TurnLines::default();
            turn.words(100, 0, false);
            turn.words(200, offsets[0], true);
            turn.words(300, offsets[1], true);
            turn.call(offsets[2], seen_call("call:1", 400));
            turn.words(500, offsets[2], true);
            assert!(turn.background(compaction_mark(Some(250)), text.len()));
            let end = kept_mark(
                &serde_json::json!({"sessionUpdate": "tool_call", "toolCallId": "bg:1",
                "_meta": {"hide": {"at_ms": 150, "background_end": {"result": "ended"}}}}),
            )
            .unwrap();
            if early {
                assert!(turn.background(end.clone(), text.len()));
            }
            let closing = turn.finish(text);
            assert_eq!(closing, "Which option?");
            if !early {
                assert!(turn.background(end, closing.len()));
            }
            let [one, end, two, three, call] = turn.lines.as_slice() else {
                panic!(
                    "three progress lines, the background end and the call: {:?}",
                    turn.lines
                );
            };
            for (line, pointer, expected) in [
                (one, "/content/text", "First."),
                (end, "/toolCallId", "bg:1"),
                (two, "/content/text", "Second."),
                (three, "/content/text", "Third."),
                (call, "/toolCallId", "call:1"),
            ] {
                let DeskTurnLine::Tool { call, .. } = line else {
                    unreachable!()
                };
                assert_eq!(call.pointer(pointer).unwrap(), expected);
            }
            assert_eq!(
                turn.compactions,
                [DeskCompaction {
                    at: 0,
                    before: 3,
                    at_ms: Some(250)
                }]
            );
        }
    }

    /// Past [`MAX_TURN_COMPACTIONS`] the one standing first goes without
    /// changing the activity count. Lines a cap drops from the front move every
    /// compaction's place with them.
    #[test]
    fn a_turn_caps_compactions_without_changing_the_activity_cut() {
        let mut turn = TurnLines::default();
        for at in 0..=MAX_TURN_COMPACTIONS as u64 {
            assert!(turn.background(compaction_mark(Some(at)), 0));
        }
        assert_eq!(turn.compactions.len(), MAX_TURN_COMPACTIONS);
        assert_eq!(turn.compactions[0].at_ms, Some(1));
        assert_eq!(turn.cut, 0);

        let mut turn = TurnLines::default();
        for id in 0..10 {
            turn.call(0, seen_call(&format!("c{id}"), 1));
        }
        assert!(turn.background(compaction_mark(None), 0));
        assert_eq!(turn.compactions[0].before, 10);
        for id in 10..MAX_TURN_LINES + 3 {
            turn.call(0, seen_call(&format!("c{id}"), 1));
        }
        let dropped = turn.cut as usize;
        assert!(dropped > 0);
        assert_eq!(turn.compactions[0].before, 10 - dropped.min(10));
    }

    /// Past [`MAX_WORD_STARTS`] the oldest piece goes, and a mark older
    /// than every piece kept stands before the oldest kept.
    #[test]
    fn a_turn_remembers_its_newest_word_starts_only() {
        let mut turn = TurnLines::default();
        for piece in 0..=MAX_WORD_STARTS {
            turn.words(10 + 10 * piece as u64, piece, true);
        }
        assert_eq!(turn.word_starts().len(), MAX_WORD_STARTS);
        let mark = kept_mark(
            &serde_json::json!({"sessionUpdate": "tool_call", "toolCallId": "bg:a",
            "_meta": {"hide": {"at_ms": 5, "background_end": {"result": "ended"}}}}),
        )
        .unwrap();
        assert!(turn.background(mark, 300));
        assert_eq!(turn.lines[0].at(), 1);
    }

    /// What Desk keeps of the reader's own output for a real Claude Code
    /// record (hide-session's sample, cut from real records, with the summary
    /// a compaction writes after it): each mark with every fact the reader
    /// wrote, its time and a subagent's answer, the compaction whole, and
    /// nothing of any other update; a fact the reader adds or renames fails
    /// here before Desk alone draws it blank.
    #[test]
    #[cfg_attr(
        windows,
        ignore = "the fixture puts native paths into a session file's JSON unescaped"
    )]
    fn desk_keeps_every_fact_the_reader_writes_for_a_real_claude_code_record() {
        let id = "0b9d1c3e-5a2f-4c7d-9e11-2b6f8a4d7c35";
        let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../hide-session/tests/fixtures/thread/background-end/claude-2.1.332/projects/-work-app/{id}.jsonl"
        ));
        let home = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let cwd = root.join("app");
        std::fs::create_dir(&cwd).unwrap();
        let path = root.join(format!(".claude/projects/-work-app/{id}.jsonl"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let compaction = serde_json::json!({"type": "user", "uuid": "c1", "isCompactSummary": true,
            "timestamp": "2026-11-01T00:00:00.000Z", "message": {"role": "user", "content": "요약"}});
        std::fs::write(
            &path,
            std::fs::read_to_string(sample)
                .unwrap()
                .replace("/work/app", cwd.to_str().unwrap())
                + &format!("{compaction}\n"),
        )
        .unwrap();
        let page = hide_session::thread::read_thread(
            &hide_session::Accounts::new(&root),
            hide_session::Agent::Claude,
            Some(&path),
            &hide_session::SessionReadScope {
                id: id.into(),
                cwd: cwd.to_str().unwrap().into(),
            },
            None,
        )
        .unwrap();
        let mut ends = 0;
        let mut compactions = 0;
        for update in &page.updates {
            let update = serde_json::to_value(update).unwrap();
            let hide = &update["_meta"]["hide"];
            if hide.get("compaction").is_some() {
                assert_eq!(kept_mark(&update).as_ref(), Some(&update));
                compactions += 1;
                continue;
            }
            let mark = ["background_end", "background_start"]
                .into_iter()
                .find(|mark| hide.get(*mark).is_some());
            let kept = kept_mark(&update);
            let Some(mark) = mark else {
                assert_eq!(kept, None, "{update}");
                continue;
            };
            let kept = kept.unwrap();
            assert_eq!(kept["_meta"]["hide"][mark], hide[mark], "{update}");
            assert_eq!(kept["_meta"]["hide"]["at_ms"], hide["at_ms"]);
            assert_eq!(kept["toolCallId"], update["toolCallId"]);
            assert_eq!(
                kept.pointer("/content/0/content/text"),
                update.pointer("/content/0/content/text")
            );
            ends += usize::from(mark == "background_end");
        }
        assert_eq!(ends, 5);
        assert_eq!(compactions, 1);
    }

    fn call(id: usize) -> serde_json::Value {
        kept_call(
            &serde_json::json!({"toolCallId": format!("c{id}"), "title": "Bash", "kind": "execute",
                "status": "completed", "rawInput": {"command": format!("hide agent show agent-{id}")}}),
            1,
        )
    }

    fn reply(id: u64, lines: Vec<DeskTurnLine>) -> DeskItem {
        DeskItem::Reply {
            end: None,
            id,
            agent: AdapterId::CLAUDE,
            text: "done".into(),
            at_ms: 0,
            state: DeskReplyState::Done,
            thought_ms: None,
            lines,
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions: Vec::new(),
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        }
    }

    fn call_ids(lines: &[DeskTurnLine]) -> Vec<String> {
        lines
            .iter()
            .filter_map(|line| match line {
                DeskTurnLine::Tool { call, .. } => call["toolCallId"].as_str().map(str::to_owned),
                _ => None,
            })
            .collect()
    }

    /// c2, engineering principle 15: one turn keeps its newest
    /// `MAX_TURN_LINES` lines; past it the oldest go first and the turn
    /// counts them, so its gray line can say some were dropped.
    #[test]
    fn a_turn_past_its_line_cap_drops_its_oldest_lines_and_counts_them() {
        let mut turn = TurnLines::default();
        for id in 0..MAX_TURN_LINES + 5 {
            assert!(turn.call(id, call(id)));
        }
        assert_eq!(turn.lines.len(), MAX_TURN_LINES);
        assert_eq!(turn.cut, 5);
        assert_eq!(call_ids(&turn.lines)[0], "c5", "the oldest went first");
        assert_eq!(
            call_ids(&turn.lines).last().unwrap(),
            &format!("c{}", MAX_TURN_LINES + 4)
        );

        // A call it still holds that moves is replaced where it stands and drops nothing.
        let mut moved = call(50);
        moved["status"] = "failed".into();
        assert!(turn.call(999, moved));
        assert_eq!((turn.lines.len(), turn.cut), (MAX_TURN_LINES, 5));
        assert!(
            matches!(&turn.lines[45], DeskTurnLine::Tool { at: 50, call } if call["status"] == "failed")
        );
        // A late update of a dropped call must not move the start of the reply.
        let mut dropped = call(0);
        dropped["status"] = "completed".into();
        let progress = "x".repeat(MAX_TURN_LINES + 4);
        let full = format!("{progress}\n\nDone.");
        assert!(!turn.call(full.len(), dropped));
        assert_eq!(turn.finish(&full), "Done.");

        // Bytes cap too: a few large calls push the oldest out.
        let mut heavy = TurnLines::default();
        let big = |id: usize| {
            kept_call(
                &serde_json::json!({"toolCallId": format!("b{id}"), "title": "x".repeat(4000),
                    "content": [{"type": "content", "content": {"type": "text", "text": "y".repeat(4000)}}],
                    "rawInput": {"command": "z".repeat(4000)}}),
                1,
            )
        };
        for id in 0..60 {
            heavy.call(id, big(id));
        }
        let bytes: usize = heavy.lines.iter().map(DeskTurnLine::bytes).sum();
        assert!(bytes <= MAX_TURN_LINE_BYTES, "{bytes}");
        assert_eq!(heavy.cut as usize + heavy.lines.len(), 60);
        assert!(heavy.cut > 0);
    }

    #[test]
    fn the_record_past_its_line_cap_moves_whole_turns_first() {
        let mut conversation = Conversation::default();
        let turns = MAX_RECORD_LINES / MAX_TURN_LINES;
        for turn in 0..=turns {
            let lines = (0..MAX_TURN_LINES)
                .map(|at| DeskTurnLine::Tool {
                    at,
                    call: call(turn * 1000 + at),
                })
                .collect();
            conversation.push(reply(turn as u64, lines));
        }
        let kept: Vec<(usize, u32)> = conversation
            .items
            .iter()
            .map(|item| match item {
                DeskItem::Reply {
                    lines,
                    lines_cut,
                    text,
                    ..
                } => {
                    assert_eq!(text, "done", "the words stay");
                    (lines.len(), *lines_cut)
                }
                _ => unreachable!(),
            })
            .collect();
        assert!(!kept.is_empty() && kept.len() <= turns);
        assert!(kept.iter().all(|turn| *turn == (MAX_TURN_LINES, 0)));
        assert!(conversation.archive.parts > 0);
        assert_eq!(conversation.dropped, 0);
    }

    /// A reply a build before turn lines kept (`steps` counts, no `lines`)
    /// still reads, with no lines; and a reply with lines is read past by a
    /// reader that knows only the fields that build had.
    #[test]
    fn a_reply_kept_before_turn_lines_reads_and_an_older_reader_reads_past_them() {
        let mut stored = Stored::default();
        stored.conversation.push(reply(
            1,
            vec![DeskTurnLine::Tool {
                at: 0,
                call: call(1),
            }],
        ));
        let mut value: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        let item = &mut value["conversation"]["items"][0];
        assert_eq!(item["lines"][0]["kind"], "tool");

        #[derive(serde::Deserialize)]
        #[allow(dead_code)]
        struct OlderReply {
            id: u64,
            text: String,
            #[serde(default)]
            thought_ms: Option<u64>,
        }
        let older: OlderReply =
            serde_json::from_value(item.clone()).expect("an older reader reads past the lines");
        assert_eq!(older.text, "done");

        let object = item.as_object_mut().unwrap();
        object.remove("lines");
        object.insert(
            "steps".into(),
            serde_json::json!({"sessions": 2, "files": 0, "letters": 1, "starts": 0, "other": 3}),
        );
        let read = decode(&serde_json::to_vec(&value).unwrap()).expect("the older store reads");
        assert!(matches!(
            &read.conversation.items[0],
            DeskItem::Reply { text, lines, lines_cut: 0, .. } if text == "done" && lines.is_empty()
        ));
    }

    /// A call keeps only what its line shows, each piece cut.
    #[test]
    fn a_kept_call_holds_what_its_line_shows_and_cuts_the_rest() {
        let kept = kept_call(
            &serde_json::json!({"sessionUpdate": "tool_call_update", "toolCallId": "t1", "title": "Read",
            "kind": "read", "status": "completed",
            "rawInput": {"file_path": "/p/a.md", "limit": 20, "huge": "x".repeat(10_000)},
            "locations": [{"path": "/p/a.md"}, {"path": "/p/b.md"}],
            "content": [
                {"type": "content", "content": {"type": "text", "text": "y".repeat(5000)}},
                {"type": "diff", "path": "/p/a.md", "oldText": "a", "newText": "b"},
                {"type": "diff", "path": "/p/big.md", "newText": "z".repeat(MAX_CALL_DIFF_BYTES + 1)}
            ]}),
            42,
        );
        assert_eq!(kept["sessionUpdate"], "tool_call");
        assert_eq!(
            kept["rawInput"],
            serde_json::json!({"file_path": "/p/a.md"})
        );
        assert_eq!(kept["locations"], serde_json::json!([{"path": "/p/a.md"}]));
        let content = kept["content"].as_array().unwrap();
        // What came out is not kept, and the large diff keeps only its place.
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["path"], "/p/a.md");
        assert_eq!(kept["_meta"]["hide"]["at_ms"], 42);
    }

    /// A live call keeps its shell command under `command`, whichever word
    /// its agent's adapter sent it under, as a session's thread does
    /// (`hide_session::calls::with_command`): the screen reads that one word.
    #[test]
    fn a_kept_call_keeps_its_command_line_under_command_whatever_its_agent_named_it() {
        for input in [
            serde_json::json!({"command": "git status", "description": "Show changes"}),
            serde_json::json!({"cmd": "git status", "workdir": "app"}),
            serde_json::json!({"CommandLine": "git status", "Cwd": "/p"}),
            serde_json::json!({"command": ["git", "status"]}),
        ] {
            let kept = kept_call(
                &serde_json::json!({"toolCallId": "t1", "kind": "execute", "rawInput": input}),
                1,
            );
            assert_eq!(
                kept["rawInput"],
                serde_json::json!({"command": "git status"}),
                "{input}"
            );
        }
    }

    #[test]
    fn a_kept_call_stays_within_one_line_however_large_the_call_is() {
        let long = "x".repeat(100_000);
        let inputs: serde_json::Map<String, serde_json::Value> = CALL_INPUTS
            .iter()
            .map(|key| (key.to_string(), serde_json::json!(long)))
            .collect();
        let diffs: Vec<serde_json::Value> = (0..2000)
            .map(|at| {
                if at % 2 == 0 {
                    serde_json::json!({"type": "diff", "path": "", "newText": ""})
                } else {
                    serde_json::json!({"type": "diff", "path": format!("/p/{at}"), "oldText": "a".repeat(2000), "newText": "b".repeat(2000)})
                }
            })
            .collect();
        let call = serde_json::json!({"sessionUpdate": "tool_call", "toolCallId": long, "title": long,
            "kind": long, "status": long, "rawInput": inputs, "locations": [{"path": long}], "content": diffs});
        let line = DeskTurnLine::Tool {
            at: 0,
            call: kept_call(&call, 7),
        };
        assert!(line.bytes() <= MAX_LINE_BYTES, "{} bytes", line.bytes());
        // So one turn of such calls keeps as many as its byte cap holds, and
        // never one larger than the cap.
        let mut turn = TurnLines::default();
        for at in 0..20 {
            let mut call = call.clone();
            call["toolCallId"] = serde_json::json!(format!("t{at}"));
            turn.call(0, kept_call(&call, 7));
        }
        assert!(turn.lines.iter().map(DeskTurnLine::bytes).sum::<usize>() <= MAX_TURN_LINE_BYTES);
        assert!(turn.cut > 0);
    }

    /// A screen loaded before `lines` reads `steps[kind]` on every reply and
    /// is not reloaded when the core is replaced (review round 1 of pull
    /// request 3190, R4): the reply still carries the counts, as zeros.
    #[test]
    fn a_reply_still_carries_zero_step_counts_for_a_screen_from_before_its_lines() {
        let mut conversation = Conversation::default();
        conversation.push(DeskItem::Reply {
            end: None,
            id: 1,
            agent: AdapterId::CLAUDE,
            text: "done".into(),
            at_ms: 0,
            state: DeskReplyState::Done,
            thought_ms: Some(8_000),
            lines: vec![DeskTurnLine::Thought {
                at: 0,
                text: "look".into(),
            }],
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions: Vec::new(),
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
        let sent = serde_json::to_value(&conversation.items[0]).unwrap();
        assert_eq!(
            sent["steps"],
            serde_json::json!({"sessions": 0, "files": 0, "letters": 0, "starts": 0, "other": 0})
        );
        // Read back, it is the same reply.
        let read: DeskItem = serde_json::from_value(sent).unwrap();
        assert_eq!(read, conversation.items[0]);
    }

    #[test]
    fn a_saved_line_past_the_one_line_cap_is_dropped_and_counted() {
        let mut conversation = Conversation::default();
        conversation.items.push(DeskItem::Reply {
            end: None,
            id: 1,
            agent: AdapterId::CLAUDE,
            text: "done".into(),
            at_ms: 0,
            state: DeskReplyState::Done,
            thought_ms: None,
            lines: vec![
                DeskTurnLine::Thought {
                    at: 0,
                    text: "x".repeat(MAX_LINE_BYTES + 1),
                },
                DeskTurnLine::Thought {
                    at: 0,
                    text: "kept".into(),
                },
            ],
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions: Vec::new(),
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
        conversation.trim();
        let DeskItem::Reply {
            lines, lines_cut, ..
        } = &conversation.items[0]
        else {
            panic!("a reply");
        };
        assert_eq!(
            lines,
            &vec![DeskTurnLine::Thought {
                at: 0,
                text: "kept".into()
            }]
        );
        assert_eq!(*lines_cut, 1);
    }

    #[test]
    fn a_switch_carries_the_newest_messages_within_its_cap() {
        let mut conversation = Conversation::default();
        conversation.push(user(1, &"old ".repeat(MAX_CARRIED_BYTES / 4)));
        conversation.push(user(2, "what runs now?"));
        conversation.push(DeskItem::Reply {
            end: None,
            id: 3,
            agent: AdapterId::CODEX,
            text: "two sessions".into(),
            at_ms: 0,
            state: DeskReplyState::Done,
            thought_ms: None,
            lines: Vec::new(),
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions: Vec::new(),
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
        let carried = conversation.carried().unwrap();
        assert!(carried.contains("hide thread read 1 --before 2"));
        assert!(carried.ends_with("Operator: what runs now?\nCodex: two sessions"));
        assert!(carried.contains("No summary") && carried.contains("before any external action"));
    }

    /// A queued spawn that names a profile is stored so that Desk 1.2.4
    /// still reads the store: its spawn refuses a field it does not know
    /// (`deny_unknown_fields`), and a store it cannot read starts Desk empty
    /// (with-hide/hide#2281 review). `Released` is that release's spawn as
    /// its reader takes it, kept as it shipped.
    #[test]
    fn a_queued_spawn_with_a_profile_is_stored_as_desk_1_2_4_reads_it() {
        #[allow(dead_code)]
        #[derive(serde::Deserialize)]
        #[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
        enum Released {
            Spawn {
                parent: Option<String>,
                machine: Option<String>,
                name: String,
                intent: String,
                kind: String,
                repo: String,
                branch: String,
                path: Option<String>,
                args: Vec<String>,
                #[serde(default)]
                launch: serde_json::Value,
                #[serde(default)]
                task: serde_json::Value,
                #[serde(default)]
                brief: Option<String>,
                #[serde(default)]
                beside: bool,
                #[serde(default)]
                plan_node: Option<String>,
            },
        }
        let spawn = |profile: Option<&str>| crate::coordination::Command::Spawn {
            pick: None,
            parent: None,
            machine: None,
            name: "worker".into(),
            intent: "desk:1".into(),
            kind: "codex".into(),
            repo: Some("/r".into()),
            branch: Some("main".into()),
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            task: None,
            brief: Some("go".into()),
            beside: false,
            group: None,
            mission: None,
            plan_node: None,
            plan: None,
            profile: profile.map(str::to_owned),
        };
        let job = QueuedJob {
            intent: "desk:1".into(),
            command: spawn(Some("work")),
            queued_at_ms: 1,
            state: QueuedState::Waiting,
            code: None,
        };
        let mut stored = Stored::default();
        stored.queue.push(job.clone());

        let written: serde_json::Value = serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        let command = written["queue"][0]["command"].clone();
        assert!(
            serde_json::from_value::<Released>(command).is_ok(),
            "{written}"
        );
        assert_eq!(written["queue"][0]["profile"], "work");
        assert_eq!(decode(&encode(&stored).unwrap()).unwrap().queue, [job]);
    }

    #[test]
    fn a_store_from_a_newer_schema_is_not_read() {
        let bytes = br#"{"schema_version": 2}"#;
        assert!(decode(bytes).is_err());
        let stored = Stored::default();
        assert_eq!(decode(&encode(&stored).unwrap()).unwrap(), stored);
    }

    /// mission-135: an older Hide requires its sessions cap and reads the
    /// conversation cap as 1..8, so no limit and a number past eight are
    /// written there as eight, its most; this build reads its own value
    /// back, and a store an older Hide wrote reads its default eight as no
    /// limit and a smaller number as that number.
    #[test]
    fn the_conversation_cap_reads_back_and_an_older_hide_reads_it_within_one_to_eight() {
        for (cap, older, own) in [
            (None, 8, serde_json::json!("none")),
            (Some(12), 8, serde_json::json!(12)),
            (Some(8), 8, serde_json::json!(8)),
            (Some(3), 3, serde_json::json!(3)),
        ] {
            let mut stored = Stored::default();
            stored.settings.threads_cap = cap;
            let bytes = encode(&stored).unwrap();
            let written: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let settings = &written["settings"];
            assert_eq!(
                (
                    &settings["cap"],
                    &settings["threads_cap"],
                    &settings["threads_limit"]
                ),
                (&serde_json::json!(8), &serde_json::json!(older), &own),
                "{cap:?}"
            );
            assert_eq!(decode(&bytes).unwrap().settings.threads_cap, cap);
        }
        assert_eq!(
            Stored::default().settings.threads_cap,
            None,
            "no limit by default"
        );
        for (older, read) in [(8, None), (3, Some(3)), (1, Some(1))] {
            let mut written: serde_json::Value =
                serde_json::from_slice(&encode(&Stored::default()).unwrap()).unwrap();
            let settings = written["settings"].as_object_mut().unwrap();
            settings.remove("threads_limit");
            settings.insert("threads_cap".into(), older.into());
            let bytes = serde_json::to_vec(&written).unwrap();
            assert_eq!(
                decode(&bytes).unwrap().settings.threads_cap,
                read,
                "{older}"
            );
        }
    }

    #[test]
    fn old_box_permissions_are_ignored_and_do_not_survive_a_save() {
        use crate::model::{DeskApprovalState, DeskCardKind, DeskOptionKind};

        // A store #2972's build wrote: its permission table, a card it kept
        // allowed for the conversation, and notices this build no longer
        // makes, which go.
        let older = serde_json::json!({
            "schema_version": 1,
            "selection": {"agent": "claude", "model": null, "effort": null},
            "settings": {"enabled": true, "default_agent": "claude", "location": "desk", "cap": 8,
                "permissions": {"hide": "ask", "read": "run", "shell": "ask", "edit": "ask"}},
            "conversation": {"generation": 1, "dropped": 0, "next_id": 3, "items": [
                {"kind": "approval", "id": 1, "card": "command", "command": "touch x",
                    "folder": "/r", "reason": null, "row": "shell",
                    "state": "allowed_conversation", "asks": [{"kind": "row", "value": "shell"}],
                    "subject": null, "refusal": null},
                {"kind": "notice", "id": 2, "notice": "blocked", "agent": "claude", "detail": "x"},
                {"kind": "notice", "id": 3, "notice": "no_ask_mode", "agent": "grok", "detail": null},
            ]},
            "sessions": [],
            "choices": [],
        });
        let restored = decode(&serde_json::to_vec(&older).unwrap()).unwrap();
        for word in ["allow_all", "agent", "ask_more"] {
            let mut legacy = older.clone();
            legacy["settings"]["permission"] = word.into();
            let saved = decode(&serde_json::to_vec(&legacy).unwrap()).unwrap();
            assert_eq!(saved.settings, restored.settings);
            let wire: serde_json::Value = serde_json::from_slice(&encode(&saved).unwrap()).unwrap();
            assert!(wire["settings"].get("permission").is_none());
        }
        assert_eq!(
            restored.conversation.items,
            [DeskItem::Approval {
                id: 1,
                card: DeskCardKind::Command,
                command: "touch x".into(),
                folder: Some("/r".into()),
                reason: None,
                options: Vec::new(),
                state: DeskApprovalState::Allowed,
                chosen: None,
                answer: None,
                refusal: None,
                runs: Vec::new(),
                plan_runs: Vec::new(),
                bot: None,
            }]
        );
        // What this build writes, an older one reads past: no value it
        // does not know.
        let written: serde_json::Value = serde_json::from_slice(
            &encode(&Stored {
                conversation: Conversation {
                    items: vec![DeskItem::Approval {
                        id: 1,
                        card: DeskCardKind::Command,
                        command: "touch x".into(),
                        folder: None,
                        reason: None,
                        options: Vec::new(),
                        state: DeskApprovalState::Allowed,
                        chosen: Some(DeskOptionKind::AllowAlways),
                        answer: Some("Yes, and don't ask again".into()),
                        refusal: None,
                        runs: Vec::new(),
                        plan_runs: Vec::new(),
                        bot: None,
                    }],
                    ..Conversation::default()
                },
                ..restored
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(written["conversation"]["items"][0]["state"], "allowed");
    }

    /// The largest card a request can make, its most options each at its
    /// longest, stores and comes back, and its options count against the
    /// conversation's bytes.
    #[test]
    fn a_card_with_the_most_and_longest_options_stores_and_comes_back() {
        use hide_desk::permission::{
            MAX_OPTION_ID_BYTES, MAX_OPTION_NAME_BYTES, MAX_OPTIONS, read_request,
        };

        use crate::model::{DeskApprovalState, DeskCardKind};
        let options: Vec<serde_json::Value> = (0..MAX_OPTIONS + 4)
            .map(|n| {
                serde_json::json!({
                    "optionId": format!("{n:0>MAX_OPTION_ID_BYTES$}"),
                    "kind": "allow_once",
                    "name": "가".repeat(MAX_OPTION_NAME_BYTES),
                })
            })
            .collect();
        let request = read_request(
            &serde_json::json!({"toolCall": {"toolCallId": "t", "kind": "execute", "title": "ls"},
                "options": options}),
            None,
        );
        assert_eq!(request.choices.len(), MAX_OPTIONS);
        let card = DeskItem::Approval {
            id: 1,
            card: DeskCardKind::Command,
            command: "ls".into(),
            folder: None,
            reason: None,
            options: request.choices,
            state: DeskApprovalState::Waiting,
            chosen: None,
            answer: None,
            refusal: None,
            runs: Vec::new(),
            plan_runs: Vec::new(),
            bot: None,
        };
        assert!(card.text_bytes() > MAX_OPTIONS * MAX_OPTION_ID_BYTES);
        let mut stored = Stored::default();
        stored.conversation.push(card.clone());
        let restored = decode(&encode(&stored).unwrap()).unwrap();
        assert_eq!(restored.conversation.items, [card]);
    }

    #[test]
    fn the_lanes_widths_come_back_after_a_restart_and_desk_1_still_reads_the_store() {
        /// The store as Desk 1차's reader takes it, kept as it shipped: a
        /// `lane` it requires the fields of, defaulted when absent.
        #[allow(dead_code)]
        #[derive(serde::Deserialize)]
        struct Released {
            conversation: serde_json::Value,
            #[serde(default)]
            lane: Option<ReleasedLane>,
        }
        #[allow(dead_code)]
        #[derive(serde::Deserialize)]
        struct ReleasedLane {
            pinned: bool,
            kept: Vec<serde_json::Value>,
        }
        let stored = Stored {
            lane: crate::model::DeskLane {
                view_width: Some(720),
                session_width: Some(480),
                ..Default::default()
            },
            ..Stored::default()
        };
        let bytes = encode(&stored).unwrap();
        assert_eq!(decode(&bytes).unwrap().lane, stored.lane);
        assert!(
            serde_json::from_slice::<Released>(&bytes).is_ok(),
            "{}",
            String::from_utf8_lossy(&bytes)
        );
    }

    #[test]
    fn a_width_out_of_range_in_the_file_reads_as_unset() {
        let mut file: serde_json::Value =
            serde_json::from_slice(&encode(&Stored::default()).unwrap()).unwrap();
        file["panel_widths"] = serde_json::json!({"view_width": 0, "session_width": 99_999});
        let restored = decode(&serde_json::to_vec(&file).unwrap()).unwrap();
        assert_eq!(restored.lane, crate::model::DeskLane::default());
    }

    /// 한눈에's tab and group folds are read field by field: a value a later
    /// Hide wrote (a third tab, a fold that is no bool) is that field's
    /// default, and the widths and the rest of the store read as they were.
    #[test]
    fn a_glance_field_this_build_cannot_read_is_its_default_and_the_rest_of_the_lane_stays() {
        let mut stored = Stored::default();
        stored.conversation.push(user(1, "kept"));
        let mut file: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        file["panel_widths"] = serde_json::json!({
            "view_width": 720, "session_width": null, "glance_folded": true,
            "glance_tab": "threads",
            "glance_groups": {"turn": "yes", "working": true, "ended": false, "later": true},
        });
        let restored = decode(&serde_json::to_vec(&file).unwrap()).expect("the store reads");
        // The one fold an older Hide kept for the room is the default bot's.
        let default_folded = std::collections::BTreeMap::from([(
            bots::DEFAULT_BOT.to_owned(),
            crate::model::DeskBotSide {
                glance_folded: true,
                ..Default::default()
            },
        )]);
        assert_eq!(
            restored.lane,
            crate::model::DeskLane {
                view_width: Some(720),
                session_width: None,
                bot_sides: default_folded,
                glance_tab: crate::model::GlanceTab::Sessions,
                glance_groups: crate::model::GlanceFolds {
                    turn: false,
                    working: true,
                    ended: false,
                },
                ..Default::default()
            }
        );
        assert_eq!(
            restored.conversation.items.len(),
            1,
            "the conversation stays"
        );
        file["panel_widths"]["glance_groups"] = serde_json::json!(["ended"]);
        let restored = decode(&serde_json::to_vec(&file).unwrap()).expect("the store reads");
        assert_eq!(
            restored.lane.glance_groups,
            crate::model::GlanceFolds::default()
        );
    }

    /// An 끝남 fold that is missing or unreadable starts folded, as 끝남
    /// does, never `bool`'s false, while the folds written as bools and the
    /// rest of the lane and the store read as they were.
    #[test]
    fn a_missing_or_unreadable_ended_fold_starts_folded_and_the_written_folds_stay() {
        let mut stored = Stored::default();
        stored.conversation.push(user(1, "kept"));
        let mut file: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        for ended in [
            None,
            Some(serde_json::json!("later")),
            Some(serde_json::Value::Null),
        ] {
            let mut groups = serde_json::json!({"turn": true, "working": true});
            if let Some(ended) = ended.clone() {
                groups["ended"] = ended;
            }
            file["panel_widths"] = serde_json::json!({
                "view_width": 640, "session_width": null,
                "glance_tab": "files", "glance_groups": groups,
            });
            let restored = decode(&serde_json::to_vec(&file).unwrap()).expect("the store reads");
            assert_eq!(
                restored.lane,
                crate::model::DeskLane {
                    view_width: Some(640),
                    session_width: None,
                    glance_tab: crate::model::GlanceTab::Files,
                    glance_groups: crate::model::GlanceFolds {
                        turn: true,
                        working: true,
                        ended: true,
                    },
                    ..Default::default()
                },
                "ended {ended:?}"
            );
            assert_eq!(restored.conversation.items.len(), 1, "ended {ended:?}");
        }
    }

    /// B29: a store Desk 1차 wrote, its lane pinned with sixteen kept tabs,
    /// opens as it was but for two unset widths, its conversation, queue,
    /// marks and settings kept, and the next save writes no tab.
    #[test]
    fn an_old_lane_with_a_pin_and_sixteen_kept_tabs_loads_as_two_unset_widths() {
        let output = |index: usize| {
            serde_json::json!({"kind": "output", "job": format!("desk:{index}"), "output": {
                "id": format!("view-{index}"), "kind": "image", "label": "shot.png",
                "thumb": null, "seen": true, "pr_state": null, "device_id": "node",
                "checkout": "/repo", "path": "/repo/shot.png", "url": null,
            }})
        };
        let mission = |index: usize| serde_json::json!({"kind": "mission", "mission": format!("mission-{index}"), "title": "Desk"});
        let kept: Vec<_> = (0..16)
            .map(|index| {
                if index % 2 == 0 {
                    output(index)
                } else {
                    mission(index)
                }
            })
            .collect();
        let mut stored = Stored::default();
        stored.conversation.push(user(1, "what runs now?"));
        stored.settings.threads_cap = Some(3);
        stored.queue.push(QueuedJob {
            intent: "desk:1".into(),
            command: crate::coordination::Command::Spawn {
                pick: None,
                parent: None,
                machine: None,
                name: "worker".into(),
                intent: "desk:1".into(),
                kind: "codex".into(),
                repo: Some("/r".into()),
                branch: Some("main".into()),
                path: None,
                args: Vec::new(),
                launch: Default::default(),
                task: None,
                brief: Some("go".into()),
                beside: false,
                group: None,
                mission: None,
                plan_node: None,
                plan: None,
                profile: None,
            },
            queued_at_ms: 1,
            state: QueuedState::Waiting,
            code: None,
        });
        stored.marks.push(JobMark {
            intent: "desk:0".into(),
            grouped: true,
            watched: true,
            changed_at_ms: 2,
            ..JobMark::default()
        });
        let mut file: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        file.as_object_mut().unwrap().remove("panel_widths");
        file["lane"] = serde_json::json!({"pinned": true, "kept": kept});

        let restored = decode(&serde_json::to_vec(&file).unwrap()).unwrap();
        assert_eq!(restored, stored);
        let written: serde_json::Value =
            serde_json::from_slice(&encode(&restored).unwrap()).unwrap();
        assert_eq!(written.get("lane"), None);
        assert_eq!(
            written["panel_widths"],
            serde_json::json!({"view_width": null, "session_width": null})
        );
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;

    /// A spawn a hided ended while it started, read again: no thread will
    /// answer it, so it waits again and the queue goes on, rather than
    /// stand starting for ever and hold the whole queue.
    #[test]
    fn a_start_hided_ended_under_reads_as_waiting_again() {
        let job = |intent: &str, state: QueuedState| QueuedJob {
            intent: intent.into(),
            command: crate::coordination::Command::Spawn {
                pick: None,
                parent: None,
                machine: None,
                name: "worker".into(),
                intent: intent.into(),
                kind: "codex".into(),
                repo: Some("/r".into()),
                branch: Some("main".into()),
                path: None,
                args: Vec::new(),
                launch: Default::default(),
                task: None,
                brief: None,
                beside: false,
                group: None,
                mission: None,
                plan_node: None,
                plan: None,
                profile: None,
            },
            queued_at_ms: 1,
            state,
            code: None,
        };
        let mut stored = Stored::default();
        stored.queue.push(job("starting", QueuedState::Starting));
        stored.queue.push(job("waiting", QueuedState::Waiting));
        stored.queue.push(job("failed", QueuedState::Failed));
        let read = decode(&encode(&stored).unwrap()).unwrap();
        let states: Vec<_> = read
            .queue
            .iter()
            .map(|job| (job.intent.as_str(), job.state))
            .collect();
        assert_eq!(
            states,
            [
                ("starting", QueuedState::Waiting),
                ("waiting", QueuedState::Waiting),
                ("failed", QueuedState::Failed)
            ]
        );
    }

    /// A session a chip names is kept by its pane: the same pane with a new
    /// session takes it in its place, past the cap the one named longest ago
    /// goes, and the store reads back what it kept within the cap (feedback
    /// 2, frame K).
    #[test]
    fn named_sessions_keep_the_newest_sixty_four_and_read_back_within_the_cap() {
        let named = |pane: usize, session: &str| NamedSession {
            pane_id: format!("p{pane}"),
            session: crate::links::ledger::SessionIdentity {
                device_id: "node".into(),
                agent: "codex".into(),
                session_id: session.into(),
            },
            agent_kind: "codex".into(),
            thread: Some(
                serde_json::from_value(serde_json::json!({
                    "agent": "codex", "account": "default", "reference_kind": "id",
                    "reference_value": session, "cwd": "/repo",
                }))
                .unwrap(),
            ),
        };
        let panes = |stored: &Stored| {
            stored
                .named
                .iter()
                .map(|named| named.pane_id.clone())
                .collect::<Vec<_>>()
        };
        let mut stored = Stored::default();
        for pane in 0..=MAX_NAMED_SESSIONS {
            assert!(stored.keep_named(vec![named(pane, &format!("s{pane}"))]));
        }
        assert_eq!(stored.named.len(), MAX_NAMED_SESSIONS);
        assert_eq!(stored.named[0].pane_id, "p1");
        assert_eq!(
            stored.named.last().unwrap().pane_id,
            format!("p{MAX_NAMED_SESSIONS}")
        );
        // Named again, p5 moves to the recent end without a save, and its new session is kept.
        assert!(!stored.keep_named(vec![named(5, "s5")]));
        assert_eq!(stored.named.last().unwrap().pane_id, "p5");
        assert!(stored.keep_named(vec![named(5, "s5-cleared")]));
        assert_eq!(
            stored.named.last().unwrap().session.session_id,
            "s5-cleared"
        );
        // One more named lets p1 go, the least recently named, not p5.
        assert!(stored.keep_named(vec![named(100, "s100")]));
        assert!(
            !panes(&stored).contains(&"p1".to_owned()) && panes(&stored).contains(&"p5".to_owned())
        );
        // A session a chip still names is never the one that goes, though it is the oldest kept.
        let oldest = stored.named[0].clone();
        assert!(stored.keep_named(vec![named(101, "s101"), oldest.clone()]));
        assert_eq!(stored.named.len(), MAX_NAMED_SESSIONS);
        assert!(panes(&stored).contains(&oldest.pane_id));
        // More chips than the cap keep their newest 64, and the same chips again change nothing.
        let many: Vec<_> = (200..200 + MAX_NAMED_SESSIONS + 6)
            .rev()
            .map(|pane| named(pane, &format!("s{pane}")))
            .collect();
        assert!(stored.keep_named(many.clone()));
        assert_eq!(stored.named.len(), MAX_NAMED_SESSIONS);
        assert!(!stored.keep_named(many));
        assert_eq!(
            decode(&encode(&stored).unwrap()).unwrap().named,
            stored.named
        );

        // A file holding more than the cap, from a hand edit, reads its newest.
        let mut over: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        over["named"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::to_value(named(99, "s99")).unwrap());
        let read = decode(&serde_json::to_vec(&over).unwrap()).unwrap();
        assert_eq!(read.named.len(), MAX_NAMED_SESSIONS);
        assert_eq!(read.named.last().unwrap().pane_id, "p99");
        assert_eq!(
            read.named[0].pane_id, stored.named[1].pane_id,
            "the oldest kept goes"
        );
    }

    /// Where a session's thread is read stays with the session: a pass that
    /// names the same session without it (its agent gone from the engine's
    /// listing before its sleep record holds it) keeps the one kept, and a
    /// new session in the pane takes none of the old one's.
    #[test]
    fn a_pass_that_cannot_see_a_sessions_thread_keeps_the_one_kept_for_it() {
        let named = |session: &str, thread: bool| NamedSession {
            pane_id: "p1".into(),
            session: crate::links::ledger::SessionIdentity {
                device_id: "node".into(),
                agent: "claude".into(),
                session_id: session.into(),
            },
            agent_kind: "claude".into(),
            thread: thread.then(|| {
                serde_json::from_value(serde_json::json!({
                    "agent": "claude", "account": "default", "reference_kind": "id",
                    "reference_value": session, "cwd": "/repo",
                }))
                .unwrap()
            }),
        };
        let mut stored = Stored::default();
        assert!(stored.keep_named(vec![named("s1", true)]));
        assert!(
            !stored.keep_named(vec![named("s1", false)]),
            "nothing changed"
        );
        assert_eq!(stored.named, [named("s1", true)]);
        assert!(stored.keep_named(vec![named("s2", false)]));
        assert_eq!(stored.named, [named("s2", false)]);
    }

    /// A full list makes room by its oldest ended session, not by its
    /// oldest one; with room left, or none ended, nothing goes.
    #[test]
    fn a_full_glance_lets_its_oldest_ended_session_go_first() {
        let mut stored = Stored::default();
        for at in 1..MAX_GLANCE_SESSIONS as u64 {
            stored.keep_glance(&format!("p{at}"), at);
        }
        assert!(!stored.glance_room(|_| true), "room is left");
        stored.keep_glance("p32", 32);
        assert!(!stored.glance_room(|_| false), "none ended");
        assert!(stored.glance_room(|pane| pane == "p7" || pane == "p20"));
        assert_eq!(stored.glance.len(), MAX_GLANCE_SESSIONS - 1);
        assert!(!stored.glance.iter().any(|kept| kept.pane_id == "p7"));
        assert!(stored.glance.iter().any(|kept| kept.pane_id == "p20"));
        assert_eq!(stored.glance[0].pane_id, "p1", "the oldest shown stays");
    }

    /// A later Hide may keep a session with an agent or a field this build
    /// does not know: that entry goes alone, and the conversation, the
    /// queue and the settings a downgrade keeps are read (B29).
    /// 한눈에's sessions: a session asked again moves to its newest time, the
    /// list keeps the newest 32 in order, one older than a full list is not
    /// taken, and the same sessions asked again change nothing to save.
    #[test]
    fn glance_keeps_the_newest_thirty_two_sessions_in_order_without_churn() {
        let mut stored = Stored::default();
        let panes = |stored: &Stored| -> Vec<String> {
            stored
                .glance
                .iter()
                .map(|kept| kept.pane_id.clone())
                .collect()
        };
        for at in 1..=40u64 {
            assert!(stored.keep_glance(&format!("p{at}"), at * 10));
        }
        assert_eq!(stored.glance.len(), MAX_GLANCE_SESSIONS);
        assert_eq!(stored.glance[0].pane_id, "p9", "the oldest eight went");
        assert_eq!(stored.glance.last().unwrap().pane_id, "p40");
        let before = panes(&stored);
        // A session older than every kept one, as Desk's oldest jobs are on
        // each refresh, is not taken and drops nothing.
        assert!(!stored.keep_glance("p1", 10));
        assert_eq!(panes(&stored), before);
        // Asked again at the same or an earlier time, nothing moves.
        assert!(!stored.keep_glance("p20", 200));
        assert!(!stored.keep_glance("p20", 5));
        // Opened beside Desk again later, it is the newest.
        assert!(stored.keep_glance("p20", 1_000));
        assert_eq!(stored.glance.last().unwrap().pane_id, "p20");
        assert_eq!(stored.glance.len(), MAX_GLANCE_SESSIONS);
        // A session started between two kept ones stands between them.
        assert!(stored.keep_glance("between", 155));
        let at = panes(&stored);
        let between = at.iter().position(|pane| pane == "between").unwrap();
        assert_eq!(
            (at[between - 1].as_str(), at[between + 1].as_str()),
            ("p15", "p16")
        );
        assert_eq!(
            decode(&encode(&stored).unwrap()).unwrap().glance,
            stored.glance
        );
    }

    /// A restart reads each 한눈에 entry on its own: one a later build wrote
    /// in a shape this one cannot read goes alone, a pane twice is kept once
    /// at its newest, and past the cap the oldest go; a list that does not
    /// read at all leaves the rest of Desk's store as it was.
    #[test]
    fn glance_is_read_back_entry_by_entry_in_order_and_within_its_cap() {
        let mut file: serde_json::Value =
            serde_json::from_slice(&encode(&Stored::default()).unwrap()).unwrap();
        let mut entries: Vec<serde_json::Value> = (0..40u64)
            .map(|at| serde_json::json!({"pane_id": format!("p{at}"), "at_ms": at}))
            .collect();
        entries.push(serde_json::json!({"pane_id": "p5", "at_ms": 100}));
        entries.push(serde_json::json!({"pane": "later shape"}));
        entries.push(serde_json::json!({"pane_id": "", "at_ms": 101}));
        entries.reverse();
        file["glance"] = serde_json::Value::Array(entries);
        let read = decode(&serde_json::to_vec(&file).unwrap()).unwrap();
        assert_eq!(read.glance.len(), MAX_GLANCE_SESSIONS);
        assert_eq!(read.glance.last().unwrap().pane_id, "p5");
        assert_eq!(read.glance[0].pane_id, "p9");
        assert!(
            read.glance
                .windows(2)
                .all(|pair| pair[0].at_ms <= pair[1].at_ms)
        );
        assert_eq!(
            read.glance
                .iter()
                .filter(|kept| kept.pane_id == "p5")
                .count(),
            1
        );

        file["glance"] = "a shape a later Hide chose".into();
        let mut kept = Stored::default();
        kept.conversation.push(DeskItem::User {
            id: 1,
            text: "kept".into(),
            at_ms: 0,
            mentions: Vec::new(),
            attachments: Vec::new(),
            author: Default::default(),
            intent: None,
            spoken: false,
            call: None,
        });
        file["conversation"] = serde_json::to_value(&kept.conversation).unwrap();
        let read = decode(&serde_json::to_vec(&file).unwrap()).unwrap();
        assert!(read.glance.is_empty());
        assert_eq!(read.conversation.items.len(), 1);
    }

    #[test]
    fn a_named_session_this_build_cannot_read_is_dropped_and_the_rest_of_desk_is_restored() {
        let mut stored = Stored::default();
        stored.conversation.push(DeskItem::User {
            id: 1,
            text: "어제 끝난 일 정리해줘".into(),
            at_ms: 0,
            mentions: Vec::new(),
            attachments: Vec::new(),
            author: Default::default(),
            intent: None,
            spoken: false,
            call: None,
        });
        let known = serde_json::json!({
            "pane_id": "p1",
            "session": {"device_id": "node", "agent": "codex", "session_id": "s1"},
            "agent_kind": "codex",
            "thread": {"agent": "codex", "account": "default", "reference_kind": "id", "reference_value": "s1", "cwd": "/repo"},
        });
        let mut later_agent = known.clone();
        later_agent["pane_id"] = "p2".into();
        later_agent["thread"]["agent"] = "an-agent-added-later".into();
        let mut later_field = known.clone();
        later_field["pane_id"] = "p3".into();
        later_field["chosen_name"] = "a field added later".into();
        let mut file: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        file["named"] = serde_json::json!([later_agent, known, later_field]);
        let read = decode(&serde_json::to_vec(&file).unwrap()).unwrap();
        assert_eq!(read.conversation.items, stored.conversation.items);
        let panes: Vec<_> = read
            .named
            .iter()
            .map(|named| named.pane_id.as_str())
            .collect();
        assert_eq!(
            panes,
            ["p1", "p3"],
            "an unknown agent drops its entry; an unknown field is read past"
        );

        file["named"] = "a shape a later Hide chose".into();
        let read = decode(&serde_json::to_vec(&file).unwrap()).unwrap();
        assert_eq!(
            (read.conversation.items, read.named),
            (stored.conversation.items, Vec::new())
        );
    }

    /// The waiting messages read back as they were kept, within the line's
    /// cap and the message cap.
    #[test]
    fn queued_messages_are_kept_and_held_to_their_caps_when_read() {
        let message = |id: u64, text: String| crate::model::DeskQueuedMessage {
            id,
            text,
            at_ms: 0,
            mentions: Vec::new(),
            attachments: Vec::new(),
            once: false,
            to_agent: None,
            author: Default::default(),
            intent: None,
            hotkey: None,
            turn: None,
            spoken: false,
            call: None,
            placed: false,
            handing: false,
        };
        let mut stored = Stored::default();
        stored
            .queued
            .push(message(1, "x".repeat(MAX_MESSAGE_BYTES + 1)));
        for id in 2..20 {
            stored.queued.push(message(id, format!("m{id}")));
        }
        let read = decode(&encode(&stored).unwrap()).unwrap();
        assert_eq!(read.queued.len(), crate::model::DESK_QUEUED_MAX + 1);
        assert_eq!(read.queued[0].text, "m2");
    }

    /// A waiting message is kept with its files, one of files alone
    /// included (sent with no words, or come back first in line after a
    /// refused start), across hided's restart; a record from before the
    /// files were kept reads as a message with none.
    #[test]
    fn a_waiting_message_s_files_are_kept_across_a_restart_and_an_older_record_reads() {
        let file = |name: &str| crate::model::DeskAttachment {
            name: name.into(),
            bytes: 3,
            path: format!("/state/desk-attachments/r-0-{name}"),
        };
        let mut stored = Stored::default();
        stored.queued.push(crate::model::DeskQueuedMessage {
            id: 1,
            text: "look".into(),
            at_ms: 5,
            mentions: Vec::new(),
            attachments: vec![file("shot.png"), file("install.log")],
            once: false,
            to_agent: None,
            author: Default::default(),
            intent: None,
            hotkey: None,
            turn: None,
            spoken: false,
            call: None,
            placed: false,
            handing: false,
        });
        stored.queued.push(crate::model::DeskQueuedMessage {
            id: 2,
            text: String::new(),
            at_ms: 6,
            mentions: Vec::new(),
            attachments: vec![file("only.png")],
            once: false,
            to_agent: None,
            author: Default::default(),
            intent: None,
            hotkey: None,
            turn: None,
            spoken: false,
            call: None,
            placed: false,
            handing: false,
        });
        let read = decode(&encode(&stored).unwrap()).unwrap();
        assert_eq!(read.queued, stored.queued);

        // An older build wrote no `attachments`.
        let mut older: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        for message in older["queued"].as_array_mut().unwrap() {
            message.as_object_mut().unwrap().remove("attachments");
        }
        let read = decode(&serde_json::to_vec(&older).unwrap()).unwrap();
        assert_eq!(
            read.queued
                .iter()
                .map(|message| (message.text.as_str(), message.attachments.len()))
                .collect::<Vec<_>>(),
            [("look", 0)]
        );
    }
}
