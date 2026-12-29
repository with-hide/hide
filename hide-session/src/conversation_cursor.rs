use crate::rows::{Ask, Span};
use crate::source::frame::{Frame, Framer};
use crate::source::window::Witness;
use crate::source::{FileIdentity, SessionFile};
use crate::store::Records;
use crate::turns::native::TOOL_MARK_LIMIT;
use crate::turns::wake::{Record, starts_work, stops_work};
use crate::turns::{
    NATIVE_ID_LIMIT_BYTES, StopOutcome, ToolTurnMark, TurnMark, TurnMode, WakeMark,
};
use crate::{
    Agent, ParsedSession, Result, SESSION_LINE_LIMIT_BYTES, SessionError, SkipReason,
    parse_record_followed,
};
use std::borrow::Cow;
use std::path::Path;

/// Search-only durable progress, including a skipped oversized tool record.
/// No transcript bytes or Memory cursor state are retained.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConversationCheckpoint {
    cursor: crate::CursorCheckpoint,
    discarded_bytes: u64,
    has_more: bool,
    /// Boxed: a scan exists only inside an oversized record, and every
    /// label request carries a checkpoint.
    #[serde(default)]
    classifier: Option<Box<LargeRecord>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    native: Option<Box<crate::cursor::Checkpoint>>,
    /// The ids of calls that make a pull request whose output the next
    /// poll may hold (`links::LinkAccumulator`): an id the format pairs a
    /// call with its output by, never its text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    creating: Vec<String>,
}

impl ConversationCheckpoint {
    /// A node-proven JSONL turn boundary. Keep the current file identity so
    /// replacement cannot turn the saved byte offset into another turn.
    pub(crate) fn for_turn(agent: Agent, path: &Path, offset: u64) -> Result<Self> {
        match crate::store::of(agent).records {
            Records::Lines => Self::for_line(agent, path, offset),
            Records::Rows(read) => Self::for_row(read, path, offset),
            Records::Graph => Err(SessionError::Checkpoint("turn_offset_invalid".into())),
        }
    }

    fn for_row(read: crate::rows::Read, path: &Path, offset: u64) -> Result<Self> {
        let ask = Ask {
            span: Span::From(offset),
            taken: None,
            budget: 1,
            limit: 1,
        };
        let page = read(path, &ask)
            .map_err(|refusal| SessionError::unproven(&anyhow::Error::new(refusal)))?;
        if page.records.first().map(|record| record.at) != Some(offset) {
            return Err(SessionError::Checkpoint("turn_offset_invalid".into()));
        }
        Ok(crate::CursorCheckpoint {
            offset,
            identity: Some(page.held.identity),
            ..crate::CursorCheckpoint::default()
        }
        .into())
    }

    fn for_line(agent: Agent, path: &Path, offset: u64) -> Result<Self> {
        let file =
            crate::source::open(path).map_err(|error| SessionError::io("open", path, error))?;
        let metadata = file
            .metadata()
            .map_err(|error| SessionError::io("metadata", path, error))?;
        if offset >= metadata.len() {
            return Err(SessionError::Checkpoint("turn_offset_invalid".into()));
        }
        if !crate::source::window::record_starts_at(&file, offset)
            .map_err(|error| SessionError::io("read", path, error))?
        {
            return Err(SessionError::Checkpoint("turn_offset_invalid".into()));
        }
        Ok(crate::CursorCheckpoint {
            offset,
            identity: Some(
                FileIdentity::of_session(agent, path, &file)
                    .map_err(|error| SessionError::io("identity", path, error))?,
            ),
            witness: witness_at(agent, path, &file, offset)?,
            ..crate::CursorCheckpoint::default()
        }
        .into())
    }
    pub fn offset(&self) -> u64 {
        self.native
            .as_ref()
            .map(|native| native.offset())
            .unwrap_or(self.cursor.offset)
    }
    pub fn has_more(&self) -> bool {
        self.has_more
    }
}

/// A line cursor's position, for a reader that saved one before it read
/// through this cursor (Project Memory's): it resumes at the same offset of
/// the same file.
impl From<crate::CursorCheckpoint> for ConversationCheckpoint {
    fn from(cursor: crate::CursorCheckpoint) -> Self {
        Self {
            cursor,
            ..Self::default()
        }
    }
}

/// One provider-neutral page on an authenticated reader boundary.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ConversationRead {
    pub events: Vec<crate::ConversationEvent>,
    pub event_offsets: Vec<u64>,
    pub checkpoint: ConversationCheckpoint,
    pub has_more: bool,
    pub rescanned: bool,
    pub read_bytes: u64,
    /// The records this read passed over, by [`crate::SkipReason`]: a
    /// record past the line cap is read past without being held.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub skipped_reasons: std::collections::BTreeMap<String, usize>,
}

pub fn read_conversation(
    home: &Path,
    agent: Agent,
    path: &Path,
    scope: &crate::SessionReadScope,
    saved: Option<ConversationCheckpoint>,
) -> Result<ConversationRead> {
    let mut cursor = saved.map(ConversationCursor::restore).unwrap_or_default();
    let parsed = cursor.read_confirmed(home, agent, path, scope)?;
    Ok(ConversationRead {
        events: parsed.events,
        event_offsets: parsed.event_offsets,
        checkpoint: cursor.checkpoint(),
        has_more: cursor.has_more(),
        rescanned: parsed.rescan_reason.is_some(),
        read_bytes: cursor.read_bytes(),
        skipped_reasons: parsed
            .skipped_reasons
            .iter()
            .map(|(reason, count)| (reason.as_str().to_owned(), *count))
            .collect(),
    })
}

/// Incrementally reads conversation events without retaining unrelated records.
#[derive(Debug)]
pub struct ConversationCursor {
    /// Where the file is read on from, holding a record a read cut without
    /// its newline (`source::frame`).
    framer: Framer,
    /// The file the position is in; `None` reads from the start.
    identity: Option<FileIdentity>,
    /// What stood before the last byte read, and before the position a
    /// checkpoint keeps, which a record held without its newline sets apart
    /// (`source::window::Witness`).
    witness: Option<Witness>,
    settled_witness: Option<Witness>,
    has_more: bool,
    classifier: Option<Box<LargeRecord>>,
    read_bytes: u64,
    native: Option<Box<crate::cursor::Checkpoint>>,
    human_anchors: Vec<(u64, crate::cursor::Checkpoint)>,
    creating: Vec<String>,
}

impl Default for ConversationCursor {
    fn default() -> Self {
        Self {
            framer: Framer::new(SESSION_LINE_LIMIT_BYTES, 0),
            identity: None,
            witness: None,
            settled_witness: None,
            has_more: false,
            classifier: None,
            read_bytes: 0,
            native: None,
            human_anchors: Vec::new(),
            creating: Vec::new(),
        }
    }
}

impl ConversationCursor {
    pub fn new() -> Self {
        Self::default()
    }

    /// The position a durable checkpoint keeps: the start of a record held
    /// without its newline (its bytes are read again, never kept), or past
    /// every byte read.
    fn position(&self) -> crate::CursorCheckpoint {
        crate::CursorCheckpoint {
            offset: self.framer.settled(),
            identity: self.identity,
            witness: self.settled_witness.clone(),
            ..crate::CursorCheckpoint::default()
        }
    }

    /// Search owns a separate durable cursor; no Memory checkpoint is shared.
    pub fn checkpoint(&self) -> ConversationCheckpoint {
        ConversationCheckpoint {
            cursor: self.position(),
            discarded_bytes: self
                .framer
                .passing_from()
                .map_or(0, |start| self.framer.offset() - start),
            has_more: self.has_more,
            classifier: self.classifier.clone(),
            native: self.native.clone(),
            creating: self.creating.clone(),
        }
    }

    /// A checkpoint of this file that resumes at `offset`, an earlier record
    /// boundary this cursor already read past (an event offset). Reading
    /// from it again yields the records from there on; nothing beyond the
    /// file identity is carried, so no transcript bytes are kept.
    pub fn checkpoint_at(&self, offset: u64) -> Result<ConversationCheckpoint> {
        if self.native.is_some() {
            let native = self
                .human_anchors
                .iter()
                .find(|(at, _)| *at == offset)
                .map(|(_, checkpoint)| checkpoint.clone())
                .ok_or_else(|| SessionError::Checkpoint("cursor_anchor_unavailable".to_owned()))?;
            return Ok(ConversationCheckpoint {
                native: Some(Box::new(native)),
                ..ConversationCheckpoint::default()
            });
        }
        let mut cursor = self.position();
        cursor.offset = offset.min(cursor.offset);
        Ok(ConversationCheckpoint {
            cursor,
            discarded_bytes: 0,
            has_more: false,
            classifier: None,
            native: None,
            creating: Vec::new(),
        })
    }

    pub fn restore(checkpoint: ConversationCheckpoint) -> Self {
        // Old checkpoints included raw torn-line bytes after the stored
        // offset. Rewind once, discard those bytes, and reread them from the
        // provider-owned session file. New checkpoints have no `pending`
        // field and therefore restore at their exact offset.
        let mut offset = checkpoint
            .cursor
            .offset
            .saturating_sub(checkpoint.cursor.pending.len() as u64);
        let (discarded_bytes, classifier) = match checkpoint.classifier {
            // Older scans lack native ids, wake metadata, context boundaries
            // or the step index.
            // They cannot certify the discarded record. Reread that record
            // from its start rather than refuse it on every later read.
            Some(scan)
                if !scan.native_ids
                    || !scan.wake_aware
                    || !scan.context_aware
                    || !scan.step_aware =>
            {
                offset = offset.saturating_sub(checkpoint.discarded_bytes);
                (0, None)
            }
            classifier => (checkpoint.discarded_bytes, classifier),
        };
        let framer = if discarded_bytes > 0 {
            Framer::passing(
                SESSION_LINE_LIMIT_BYTES,
                offset.saturating_sub(discarded_bytes),
                offset,
            )
        } else {
            Framer::new(SESSION_LINE_LIMIT_BYTES, offset)
        };
        Self {
            framer,
            identity: checkpoint.cursor.identity,
            witness: checkpoint.cursor.witness.clone(),
            settled_witness: checkpoint.cursor.witness,
            has_more: false,
            classifier,
            read_bytes: 0,
            native: checkpoint.native,
            human_anchors: Vec::new(),
            creating: checkpoint.creating,
        }
    }

    pub fn reset(&mut self) {
        self.framer = Framer::new(SESSION_LINE_LIMIT_BYTES, 0);
        self.identity = None;
        self.witness = None;
        self.settled_witness = None;
        self.has_more = false;
        self.classifier = None;
        self.native = None;
        self.human_anchors.clear();
        self.creating.clear();
    }

    /// More bytes from the last observed file size remain to be read.
    /// A torn final record at EOF waits for an append instead of spinning.
    pub fn has_more(&self) -> bool {
        self.has_more
    }

    pub(crate) fn read_bytes(&self) -> u64 {
        self.read_bytes
    }

    pub fn read(&mut self, agent: Agent, path: &Path) -> Result<ParsedSession> {
        self.read_with_budget(agent, path, crate::SESSION_INCREMENT_READ_LIMIT_BYTES)
    }

    /// [`Self::read`] for a caller that knows the session's scope, which a
    /// graph is read by: it needs the node-owned root and the scope read now.
    pub fn read_confirmed(
        &mut self,
        home: &Path,
        agent: Agent,
        path: &Path,
        scope: &crate::SessionReadScope,
    ) -> Result<ParsedSession> {
        match crate::store::of(agent).records {
            Records::Lines | Records::Rows(_) => return self.read(agent, path),
            Records::Graph => {}
        }
        let result = crate::cursor::read(
            home,
            path,
            &scope.id,
            &scope.cwd,
            self.native.as_deref().cloned(),
            crate::SESSION_INCREMENT_READ_LIMIT_BYTES,
        )?;
        self.native = Some(Box::new(result.checkpoint));
        self.has_more = result.has_more;
        self.read_bytes = result.read_bytes;
        self.human_anchors = result.human_anchors;
        Ok(result.parsed)
    }

    /// A shared poll gives each file only its remaining byte allowance.
    pub(crate) fn read_with_budget(
        &mut self,
        agent: Agent,
        path: &Path,
        budget: u64,
    ) -> Result<ParsedSession> {
        self.read_bytes = 0;
        match crate::store::of(agent).records {
            Records::Lines => {
                let file = crate::source::open(path)
                    .map_err(|error| SessionError::io("open", path, error))?;
                self.read_file_with_budget(agent, path, &file, budget)
            }
            Records::Rows(read) => self.read_rows(read, agent, path, budget),
            Records::Graph => Err(SessionError::UnsupportedSessionKind),
        }
    }

    /// The messages written since the last read to a session kept as rows; a
    /// position taken before the agent changed what was read starts over.
    fn read_rows(
        &mut self,
        read: crate::rows::Read,
        agent: Agent,
        path: &Path,
        budget: u64,
    ) -> Result<ParsedSession> {
        self.has_more = false;
        let taken = self.identity.map(|saved| saved.incarnation());
        let ask = Ask {
            span: Span::From(self.framer.offset()),
            taken: taken.as_deref(),
            budget: budget.min(crate::SESSION_INCREMENT_READ_LIMIT_BYTES),
            limit: SESSION_LINE_LIMIT_BYTES,
        };
        let page = read(path, &ask).map_err(|refusal| match refusal.reason() {
            "session_file_missing" => SessionError::SessionFileMissing,
            _ => SessionError::unproven(&anyhow::Error::new(refusal)),
        })?;
        let rescan_reason = page.moved.then_some(crate::RescanReason::Replaced);
        let creating = match rescan_reason {
            Some(_) => Vec::new(),
            None => self.creating.clone(),
        };
        let mut found = crate::links::LinkAccumulator::resuming(creating);
        let mut parsed = crate::parse_values(
            agent,
            page.records.iter().map(|record| (record.at, &record.value)),
            &mut found,
        );
        // Read again whole once it is written; until then only what it asks.
        parsed.open_mark = page
            .open
            .and_then(|open| crate::open_mark(agent, open.at, &open.value));
        parsed.rescan_reason = rescan_reason;
        self.creating = found.creating().to_vec();
        parsed.links = found.finish();
        let (title, custom_title) = page.held.titles;
        parsed.title = Some(title);
        parsed.custom_title = Some(custom_title);
        self.framer = Framer::new(SESSION_LINE_LIMIT_BYTES, page.end);
        self.identity = Some(page.held.identity);
        self.classifier = None;
        self.has_more = page.more;
        self.read_bytes = page.bytes;
        Ok(parsed)
    }

    fn read_file_with_budget(
        &mut self,
        agent: Agent,
        path: &Path,
        file: &SessionFile,
        budget: u64,
    ) -> Result<ParsedSession> {
        let over = crate::Format::of(agent)
            .ok_or(SessionError::UnsupportedSessionKind)?
            .over;
        self.has_more = false;
        self.read_bytes = 0;
        let standing = match crate::store::of(agent).standing {
            Some(standing) => Some(standing(path, file, budget, &mut self.read_bytes)?),
            None => None,
        };
        let remaining = budget
            .saturating_sub(self.read_bytes)
            .min(crate::SESSION_INCREMENT_READ_LIMIT_BYTES);
        let mut appended_read_bytes = 0;
        let appended = crate::source::window::read_appended(
            agent,
            path,
            file,
            crate::source::window::Place {
                known: self.identity,
                offset: self.framer.offset(),
                witness: self.witness.as_ref(),
            },
            remaining,
            &mut appended_read_bytes,
        );
        self.read_bytes += appended_read_bytes;
        let window = appended?;
        let appended = window.contents.as_slice();
        let crate::source::window::Appended {
            start_offset,
            identity,
            rescan_reason,
            has_more,
            ..
        } = window;
        // Commit only a successful poll: a relevant capacity failure cannot
        // silently consume a Human turn or publish a partial result.
        let mut framer = self.framer.clone();
        let mut classifier = self.classifier.clone();
        let mut creating = self.creating.clone();
        if rescan_reason.is_some() || start_offset != framer.offset() {
            framer.rewind(start_offset);
        }
        if rescan_reason.is_some() {
            classifier = None;
            creating.clear();
        }
        let mut parsed = ParsedSession {
            rescan_reason,
            ..ParsedSession::default()
        };
        let mut found = crate::links::LinkAccumulator::resuming(creating);
        let window_start = start_offset.saturating_sub(framer.pending().len() as u64);
        let mut at = 0;
        while let Some(frame) = framer.next(appended, &mut at) {
            let (line_start, text) = match frame {
                Frame::Record { start, bytes } => (start, String::from_utf8_lossy(bytes)),
                Frame::Over {
                    start,
                    first,
                    kept,
                    bytes,
                    ended,
                } => match pass_over(
                    &over,
                    &mut classifier,
                    (first, kept, bytes, ended),
                    start,
                    &mut parsed,
                ) {
                    Some(line) => (start, Cow::Owned(line)),
                    None => continue,
                },
            };
            let mut line =
                parse_record_followed(agent, &text, line_start, &mut found, Some(&appended[at..]));
            if line.held_command && has_more && line_start <= window_start {
                // A command that opens a full window cannot wait for a reply
                // beyond it: holding would stall the reader, so it is decided
                // on what the window shows, as a whole-file reader does.
                line = parse_record_followed(agent, &text, line_start, &mut found, None);
            }
            if line.held_command {
                // A command whose reply is not written yet: read it again
                // with the poll that holds the reply, so neither is lost.
                framer.rewind(line_start);
                break;
            }
            parsed.events.extend(line.events);
            parsed.event_offsets.extend(line.event_offsets);
            parsed.skipped_lines += line.skipped_lines;
            for (reason, count) in line.skipped_reasons {
                *parsed.skipped_reasons.entry(reason).or_default() += count;
            }
            if line.title.is_some() {
                parsed.title = line.title;
            }
            if line.custom_title.is_some() {
                parsed.custom_title = line.custom_title;
            }
            parsed.pr_sightings.extend(line.pr_sightings);
            parsed.turn_marks.extend(line.turn_marks);
            parsed.tool_steps.extend(line.tool_steps);
        }
        let creating = found.creating().to_vec();
        parsed.links = found.finish();
        parsed.coalesce();
        if let Some(standing) = standing {
            let (title, custom_title) = standing.title;
            parsed.plan_hold = standing.plan_hold;
            parsed.title = Some(title);
            parsed.custom_title = Some(custom_title);
        }
        // A place this step went on from may stand before what it read: a
        // record begun in an earlier one. Its witness is the one it had.
        let held = [self.witness.as_ref(), self.settled_witness.as_ref()];
        let witness = |offset| {
            crate::store::of(agent).replaces_file.then(|| {
                window
                    .witness(offset)
                    .or_else(|| Witness::kept(held, offset, window.length))
            })?
        };
        let (at_offset, at_settled) = (witness(framer.offset()), witness(framer.settled()));
        self.witness = at_offset;
        self.settled_witness = at_settled;
        self.framer = framer;
        self.identity = Some(identity);
        self.classifier = classifier;
        self.has_more = has_more;
        self.creating = creating;
        Ok(parsed)
    }
}

/// The [`Witness`] of `offset` in `agent`'s open session file, for an agent
/// whose file is known by its header alone.
fn witness_at(
    agent: Agent,
    path: &Path,
    file: &SessionFile,
    offset: u64,
) -> Result<Option<Witness>> {
    if !crate::store::of(agent).replaces_file {
        return Ok(None);
    }
    // A file that ends before the offset is not the one it was found in.
    Witness::at(file, offset)
        .map_err(|error| SessionError::io("read", path, error))?
        .map(Some)
        .ok_or_else(|| SessionError::Checkpoint("turn_offset_invalid".into()))
}

/// One piece of a record over the line cap ([`Frame::Over`]): a bounded
/// structural scan continues across pieces and chunks, keeping only JSON
/// discriminators, never bodies; once the piece holds the record's newline
/// the record settles into `parsed`, and a Grok record that still reads
/// without its bodies comes back to be parsed as a record. Every reader
/// that cuts records (the cursor, a whole text) settles one this way.
pub(crate) fn pass_over(
    over: &Over,
    scan: &mut Option<Box<LargeRecord>>,
    (first, kept, bytes, ended): (bool, &[u8], &[u8], bool),
    line_start: u64,
    parsed: &mut ParsedSession,
) -> Option<String> {
    if first {
        let mut started = LargeRecord::of(over);
        started.feed(kept);
        started.feed(bytes);
        *scan = Some(Box::new(started));
    } else if let Some(scan) = scan.as_mut() {
        scan.feed(bytes);
    }
    if !ended {
        return None;
    }
    over_record(over, scan.take(), line_start, parsed)
}

/// How a format reads a record over the line cap, whose text is not kept.
#[derive(Clone, Copy)]
pub(crate) enum Over {
    /// It is read again without its bodies (`crate::grok::LargeLine`).
    Reduced,
    /// What the scan of its structure proves.
    Marks {
        /// The kind of record that replaces the context.
        reset: Option<&'static str>,
        /// What a certified record leaves of the background work its agent
        /// waits on, for a format that reports it.
        wake: Option<fn(&LargeRecord) -> Option<TurnMark>>,
        /// The skip reason and the turn mark of a certified record, `None`
        /// for one whose turn is not known from it.
        marks: Marks,
    },
}

type Marks = fn(LargeRecord) -> Option<(SkipReason, Discard)>;

impl Over {
    /// A format whose record over the cap says nothing the scan can prove, nor
    /// that it may have lost a wake the agent's definition declares.
    pub(crate) const UNREADABLE: Self = Self::Marks {
        reset: None,
        wake: None,
        marks: |_| None,
    };
}

/// What a record over the line cap leaves once its scan has seen all of it:
/// its marks and reasons go into `parsed`, and a Grok record that still
/// reads without its bodies comes back to be parsed as a record.
fn over_record(
    over: &Over,
    scan: Option<Box<LargeRecord>>,
    line_start: u64,
    parsed: &mut ParsedSession,
) -> Option<String> {
    let Over::Marks { reset, wake, marks } = over else {
        // The record still counts, without its bodies.
        if let Some(line) = scan
            .filter(|scan| !scan.invalid)
            .and_then(|scan| scan.grok)
            .and_then(|grok| grok.reduced())
        {
            parsed.skipped(SkipReason::BodyCapacity);
            return Some(line);
        }
        let (reason, turn) = LargeRecord::unreadable();
        parsed.skipped(reason);
        if let Ok(Some(mark)) = turn {
            parsed.turn_marks.push((line_start, mark));
        }
        return None;
    };
    let wake = wake.and_then(|wake| LargeRecord::wake_mark(scan.as_deref(), wake));
    let reset = reset.and_then(|kind| scan.as_deref()?.context_reset(kind));
    if let Some(event) = reset {
        parsed.events.push(event);
        parsed.event_offsets.push(line_start);
    }
    let (reason, turn) = scan.map_or_else(LargeRecord::unreadable, |scan| (*scan).discard(*marks));
    parsed.skipped(reason);
    match turn {
        Ok(Some(mark)) => parsed.turn_marks.push((line_start, mark)),
        Ok(None) => {}
        Err(reason) => parsed.skipped(reason),
    }
    if let Some(mark) = wake {
        parsed.turn_marks.push((line_start, mark));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gjc session of `messages` operator messages of `size` bytes, under a
    /// header with `pad` bytes more.
    fn gjc_session(pad: usize, messages: usize, size: usize) -> String {
        let header = serde_json::json!({"type":"session","version":5,"id":"s","cwd":"/r",
            "timestamp":"2026-10-03T01:03:00.000Z","pad":"x".repeat(pad)});
        let mut text = format!("{header}\n");
        for at in 0..messages {
            let said = format!("{at} {}", "y".repeat(size));
            let record = serde_json::json!({"type":"message","id":format!("{at:08}"),"parentId":null,
                "timestamp":"2026-10-03T01:03:00.000Z",
                "message":{"role":"user","content":[{"type":"text","text":said}]}});
            text.push_str(&format!("{record}\n"));
        }
        text
    }

    /// Every byte a step reads of a file known by its header alone is of its
    /// allowance and in its account: the header, what holds the place it goes
    /// on from, and the records. It leaves its place without reading more.
    #[test]
    fn a_step_reads_no_more_of_a_replaced_file_than_it_was_given_and_says() {
        use crate::source::window::counted;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        std::fs::write(&path, gjc_session(0, 12, 7_000)).unwrap();
        let whole = ConversationCursor::new().read(Agent::Gjc, &path).unwrap();
        assert_eq!(whole.events.len(), 12);
        // Each step ends inside a record, past what a witness sees.
        let budget = 20_000;
        let mut cursor = ConversationCursor::new();
        let (mut events, mut steps, mut inside) = (Vec::new(), 0, 0);
        counted::taken();
        loop {
            let step = cursor.read_with_budget(Agent::Gjc, &path, budget).unwrap();
            assert!(step.rescan_reason.is_none(), "step {steps}");
            assert_eq!(counted::taken(), cursor.read_bytes(), "step {steps}");
            assert!(cursor.read_bytes() <= budget, "step {steps}");
            inside += usize::from(cursor.framer.settled() != cursor.framer.offset());
            events.extend(step.events);
            steps += 1;
            if !cursor.has_more() {
                break;
            }
            // A step another process goes on from holds the same place.
            if steps == 3 {
                cursor = ConversationCursor::restore(cursor.checkpoint());
                assert!(!cursor.has_more());
            }
        }
        assert_eq!(events, whole.events);
        assert!(
            steps > 5 && inside > 3,
            "{steps} steps, {inside} inside a record"
        );
        // Nothing new still costs what tells the file and the place.
        let idle = cursor.read_with_budget(Agent::Gjc, &path, budget).unwrap();
        assert!(idle.events.is_empty() && idle.rescan_reason.is_none());
        assert_eq!(counted::taken(), cursor.read_bytes());
        assert!(cursor.read_bytes() > 0);
    }

    /// A file cut after a step looked at its length, shorter than the place
    /// or only than what stood before it, is read anew from its start like
    /// one found so, and what the step read of it is in its account.
    #[test]
    fn a_file_cut_under_a_step_is_read_anew_and_not_an_error() {
        use crate::source::window::{counted, meanwhile};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let text = gjc_session(0, 4, 7_000);
        let records: Vec<&str> = text.split_inclusive('\n').collect();
        // How many messages are left, and how much of the next: inside what
        // the place's witness sees, and before it.
        for (kept, part) in [(3, records[4].len() - 10), (1, 40), (0, 40)] {
            let shorter = format!(
                "{}{}",
                records[..=kept].concat(),
                &records[kept + 1][..part]
            );
            std::fs::write(&path, &text).unwrap();
            let mut cursor = ConversationCursor::new();
            assert_eq!(cursor.read(Agent::Gjc, &path).unwrap().events.len(), 4);
            let at = path.clone();
            meanwhile::before_the_next_read(move || std::fs::write(at, shorter).unwrap());
            counted::taken();
            let step = cursor.read(Agent::Gjc, &path).unwrap();
            assert_eq!(
                step.rescan_reason,
                Some(crate::RescanReason::Replaced),
                "{kept}"
            );
            assert_eq!(step.events.len(), kept, "{kept}");
            assert_eq!(counted::taken(), cursor.read_bytes(), "{kept}");
            let idle = cursor.read(Agent::Gjc, &path).unwrap();
            assert!(idle.events.is_empty() && idle.rescan_reason.is_none());
        }
    }

    /// An allowance another file left too small for this one's header, or for
    /// what holds its place, is refused within it, and the place stays.
    #[test]
    fn an_allowance_too_small_for_a_replaced_files_place_is_refused_within_it() {
        use crate::source::window::counted;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        std::fs::write(&path, gjc_session(40_000, 2, 7_000)).unwrap();
        let mut cursor = ConversationCursor::new();
        let refused = |cursor: &mut ConversationCursor, budget: u64| {
            let before = cursor.checkpoint();
            counted::taken();
            assert!(matches!(
                cursor.read_with_budget(Agent::Gjc, &path, budget),
                Err(SessionError::Capacity { resource: "session_place_bytes", limit }) if limit == budget
            ));
            assert_eq!(counted::taken(), cursor.read_bytes(), "{budget}");
            assert!(cursor.read_bytes() <= budget, "{budget}");
            assert_eq!(cursor.checkpoint(), before, "{budget}");
        };
        for budget in [0, 1, 8_192] {
            refused(&mut cursor, budget);
        }
        assert_eq!(cursor.read(Agent::Gjc, &path).unwrap().events.len(), 2);
        // The header fits, what stands before the place does not.
        for budget in [8_192, 42_000] {
            refused(&mut cursor, budget);
        }
        let idle = cursor.read(Agent::Gjc, &path).unwrap();
        assert!(idle.events.is_empty() && idle.rescan_reason.is_none());
    }

    #[test]
    fn a_refused_title_prefix_spends_the_poll_budget_without_advancing_the_checkpoint() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let header = serde_json::json!({"type":"session","version":3,"title":"현재 제목","titleSource":"user","pad":"x".repeat(400)});
        std::fs::write(&path, format!("{header}\n")).unwrap();
        let mut cursor = ConversationCursor::new();
        let before = cursor.checkpoint();
        assert!(matches!(
            cursor.read_with_budget(Agent::Omp, &path, 256),
            Err(SessionError::Capacity {
                resource: "title_read_bytes",
                limit: 256
            })
        ));
        assert_eq!(cursor.read_bytes(), 256);
        assert_eq!(cursor.checkpoint(), before);
        let current = cursor.read(Agent::Omp, &path).unwrap();
        assert_eq!(current.custom_title.as_deref(), Some("현재 제목"));
        assert!(current.events.is_empty());
        assert!(cursor.read_bytes() <= crate::SESSION_INCREMENT_READ_LIMIT_BYTES);
        assert_eq!(
            cursor.checkpoint().offset(),
            std::fs::metadata(path).unwrap().len()
        );
    }
}

// A bounded lexical/structural scan of an oversized provider envelope.
// Key order and tool-output contents cannot decide whether a record is text.
// The normal serde parser remains responsible for retained conversation JSON.
// Only discriminators and the bounded native ids a turn mark needs are kept,
// so a discarded record still answers or asks its call.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LargeRecord {
    frames: Vec<JsonFrame>,
    token: Option<JsonString>,
    root_kind: String,
    payload_kind: String,
    /// Native reset metadata only; replacement context bodies are discarded.
    #[serde(default)]
    context_aware: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timestamp: Option<String>,
    content_array: bool,
    conversation: bool,
    invalid: bool,
    /// Scanned by a build that keeps native ids. A checkpoint without it is
    /// reread from the record's start (`ConversationCursor::restore`).
    #[serde(default)]
    native_ids: bool,
    /// Claude native tool blocks, in record order, bounded like a parsed
    /// record's marks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tools: Vec<LargeTool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    tool_capacity: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    payload_question: bool,
    /// The payload's tool is `request_user_input_async`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    payload_async: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payload_call: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payload_turn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payload_mode: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    plan_item: bool,
    /// Open brackets past the 64 frames kept, matched by their closers.
    #[serde(default)]
    overflow: u32,
    /// Grok's oversized records are read without their bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grok: Option<Box<crate::grok::LargeLine>>,
    /// Scanned by a build that keeps what the wake reader needs (the two
    /// fields below). A checkpoint without it is reread from the record's
    /// start (`ConversationCursor::restore`).
    #[serde(default)]
    wake_aware: bool,
    /// The ids of the calls in the record to a tool that can start background
    /// work (`wake::starts_work`), bounded like a parsed record's marks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wake_calls: Vec<String>,
    /// The record holds a call or a result the wake reader cannot pair with
    /// its other half: a `TaskStop` (whose task is in a field the scan does
    /// not keep), a call or result with no id it can keep, or more calls than
    /// the bound.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    wake_lost: bool,
    /// Scanned by a build that keeps the top-level `step_index` below. A
    /// checkpoint without it is reread from the record's start
    /// (`ConversationCursor::restore`).
    #[serde(default)]
    step_aware: bool,
    /// The bytes of the top-level `step_index` value when it is not a
    /// string, cut one byte past the longest `u64`, so an agy record is
    /// certified as one of its steps by its index (`antigravity::step_index`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    step_index: String,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum LargeTool {
    /// An `AskUserQuestion` call, with the id its block named.
    Question(Option<String>),
    /// A tool result naming the call it answers.
    Result(String),
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
enum Scope {
    #[default]
    Root,
    Payload,
    Message,
    Content,
    Block,
    Other,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct JsonFrame {
    scope: Scope,
    object: bool,
    key: String,
    expecting_key: bool,
    block_kind: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    block_use: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    block_question: bool,
    /// The block's `name` is a tool that can start background work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    block_start: bool,
    /// The block's `name` is the tool that stops a task.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    block_stop: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    block_result: bool,
    /// A block's `id` or `tool_use_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    call: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    plan_item: bool,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct JsonString {
    key: bool,
    scope: Scope,
    field: String,
    value: String,
    escaped: bool,
}
pub(crate) type Discard = std::result::Result<Option<TurnMark>, SkipReason>;
/// The digits of `u64::MAX`; a longer top-level `step_index` is no step.
const U64_DIGITS: usize = 20;
/// The string values a turn mark needs from a discarded record.
fn native_id(scope: Scope, field: &str) -> bool {
    matches!(
        (scope, field),
        (Scope::Block, "id" | "tool_use_id")
            | (
                Scope::Payload,
                "call_id" | "turn_id" | "collaboration_mode_kind"
            )
    )
}
/// A kept id is cut one byte past the native limit, so an id too long for a
/// parsed record is too long here as well.
fn bounded(id: Option<String>) -> std::result::Result<Option<String>, SkipReason> {
    match id.filter(|id| !id.is_empty()) {
        Some(id) if id.len() > NATIVE_ID_LIMIT_BYTES => Err(SkipReason::UserTurnCapacity),
        id => Ok(id),
    }
}
impl LargeRecord {
    /// A scan that keeps what every reader of the format's record needs.
    fn of(over: &Over) -> Self {
        Self {
            native_ids: true,
            grok: matches!(over, Over::Reduced).then(Default::default),
            wake_aware: true,
            context_aware: true,
            step_aware: true,
            ..Self::default()
        }
    }

    fn value_scope(&self) -> Scope {
        match self.frames.last() {
            None => Scope::Root,
            Some(f) if !f.object && f.scope == Scope::Content => Scope::Block,
            Some(f) => match (f.scope, f.key.as_str()) {
                (Scope::Root, "payload") => Scope::Payload,
                (Scope::Root, "message") => Scope::Message,
                (Scope::Message, "content") => Scope::Content,
                _ => Scope::Other,
            },
        }
    }
    fn feed(&mut self, bytes: &[u8]) {
        if let Some(grok) = self.grok.as_mut() {
            // Grok's scan alone decides a Grok record; one it cannot follow
            // is unreadable.
            if !self.invalid && grok.feed(bytes).is_err() {
                self.invalid = true;
            }
            return;
        }
        for &byte in bytes {
            if let Some(token) = self.token.as_mut() {
                let id = !token.key && native_id(token.scope, &token.field);
                if token.escaped {
                    // Escaped discriminator spellings stay unknown, never
                    // incorrectly authorizing a discarded conversation.
                    if token.value.len() < 64 {
                        token.value.push('\\');
                    }
                    token.escaped = false;
                } else if byte == b'\\' {
                    self.invalid |= token.key
                        || id
                        || token.field == "type"
                        || (token.field == "name"
                            && matches!(token.scope, Scope::Payload | Scope::Block));
                    token.escaped = true;
                } else if byte == b'"' {
                    let token = self.token.take().unwrap();
                    if token.key {
                        // A repeated top-level kind or step index replaces
                        // the one before, as a parsed record keeps the last
                        // value of a field: a later value the scan does not
                        // keep (a `null`, a string index) leaves none.
                        if self.frames.len() == 1 {
                            match token.value.as_str() {
                                "type" => self.root_kind.clear(),
                                "step_index" => self.step_index.clear(),
                                _ => (),
                            }
                        }
                        if let Some(frame) = self.frames.last_mut() {
                            frame.key = token.value;
                            frame.expecting_key = false;
                        }
                    } else if id {
                        match token.scope {
                            Scope::Block => {
                                if let Some(frame) = self.frames.last_mut() {
                                    frame.call = Some(token.value);
                                }
                            }
                            _ => match token.field.as_str() {
                                "call_id" => self.payload_call = Some(token.value),
                                "turn_id" => self.payload_turn = Some(token.value),
                                _ => self.payload_mode = Some(token.value),
                            },
                        }
                    } else if token.scope == Scope::Root && token.field == "timestamp" {
                        self.timestamp = Some(token.value);
                    } else if token.field == "type" {
                        match token.scope {
                            Scope::Root => self.root_kind = token.value,
                            Scope::Payload => self.payload_kind = token.value,
                            Scope::Block => {
                                let tool = matches!(
                                    token.value.as_str(),
                                    "tool_result" | "tool_use" | "thinking" | "redacted_thinking"
                                );
                                self.conversation |= !tool;
                                if let Some(frame) = self.frames.last_mut() {
                                    frame.block_kind = tool;
                                    frame.block_use = token.value == "tool_use";
                                    frame.block_result = token.value == "tool_result";
                                }
                            }
                            _ => {
                                if self.frames.last().is_some_and(|frame| frame.plan_item) {
                                    self.plan_item = token.value == "Plan";
                                }
                            }
                        }
                    } else if token.field == "name" {
                        match token.scope {
                            Scope::Payload => {
                                self.payload_question = token.value == "request_user_input";
                                self.payload_async = token.value == "request_user_input_async"
                            }
                            Scope::Block => {
                                if let Some(frame) = self.frames.last_mut() {
                                    frame.block_question =
                                        token.value == crate::calls::CLAUDE_QUESTION_TOOL;
                                    frame.block_start = starts_work(&token.value);
                                    frame.block_stop = stops_work(&token.value);
                                }
                            }
                            _ => (),
                        }
                    }
                } else if id {
                    // Native ids are ASCII; any other byte is not certified.
                    self.invalid |= !byte.is_ascii();
                    if token.value.len() <= NATIVE_ID_LIMIT_BYTES {
                        token.value.push(byte as char);
                    }
                } else if token.value.len() < 64
                    && (token.key
                        || matches!(token.field.as_str(), "type" | "name")
                        || (token.scope == Scope::Root && token.field == "timestamp"))
                {
                    token.value.push(byte as char);
                }
                continue;
            }
            match byte {
                b'"' => {
                    let frame = self.frames.last();
                    let key = frame.is_some_and(|f| f.object && f.expecting_key);
                    let scope = frame.map(|f| f.scope).unwrap_or_default();
                    let field = frame.map(|f| f.key.clone()).unwrap_or_default();
                    if !key && self.value_scope() == Scope::Content {
                        self.conversation = true;
                    }
                    self.token = Some(JsonString {
                        key,
                        scope,
                        field,
                        value: String::new(),
                        escaped: false,
                    });
                }
                b'{' | b'[' => {
                    if self.frames.len() >= 64 {
                        self.overflow = self.overflow.saturating_add(1);
                        self.invalid = true;
                        continue;
                    }
                    let scope = self.value_scope();
                    let plan_item = self
                        .frames
                        .last()
                        .is_some_and(|frame| frame.scope == Scope::Payload && frame.key == "item");
                    let object = byte == b'{';
                    if scope == Scope::Content {
                        self.content_array = !object;
                        self.conversation |= object;
                    }
                    self.frames.push(JsonFrame {
                        scope,
                        object,
                        key: String::new(),
                        expecting_key: object,
                        block_kind: false,
                        block_use: false,
                        block_question: false,
                        block_start: false,
                        block_stop: false,
                        block_result: false,
                        call: None,
                        plan_item,
                    });
                }
                b'}' | b']' => {
                    if self.overflow > 0 {
                        self.overflow -= 1;
                    } else if let Some(frame) = self.frames.pop() {
                        self.invalid |= frame.object != (byte == b'}');
                        if frame.scope == Scope::Block {
                            self.conversation |= !frame.block_kind;
                            self.wake_block(&frame);
                            let tool = if frame.block_use && frame.block_question {
                                Some(LargeTool::Question(frame.call))
                            } else if frame.block_result {
                                frame.call.map(LargeTool::Result)
                            } else {
                                None
                            };
                            if let Some(tool) = tool {
                                if self.tools.len() == TOOL_MARK_LIMIT {
                                    self.tool_capacity = true;
                                } else {
                                    self.tools.push(tool);
                                }
                            }
                        }
                    } else {
                        self.invalid = true;
                    }
                }
                b',' => {
                    if let Some(frame) = self.frames.last_mut() {
                        frame.expecting_key = frame.object;
                        frame.key.clear();
                    }
                }
                byte if byte != b':'
                    && !byte.is_ascii_whitespace()
                    && self.step_index.len() <= U64_DIGITS
                    && self.in_step_index() =>
                {
                    self.step_index.push(byte as char);
                }
                _ => (),
            }
        }
    }

    /// Whether the scan is in the value of the top level's `step_index`.
    fn in_step_index(&self) -> bool {
        matches!(self.frames.as_slice(), [root] if root.object
            && !root.expecting_key
            && root.key == "step_index")
    }

    /// A native replacement boundary, without any replacement-context body.
    fn context_reset(&self, kind: &str) -> Option<crate::ConversationEvent> {
        if self.root_kind != kind || !self.certified() {
            return None;
        }
        let at =
            crate::timestamp_ms(Some(&serde_json::Value::String(self.timestamp.clone()?))).ok()?;
        Some(
            crate::ConversationEvent::new("system", crate::EventKind::Injected, at, "")
                .with_context_reset(true),
        )
    }

    /// Whether the scan certifies the record's structure.
    fn certified(&self) -> bool {
        self.native_ids && !self.invalid && self.frames.is_empty() && self.token.is_none()
    }

    /// What a closed block says about background work. A call is kept by the
    /// id its result names it by; one the wake reader cannot pair with its
    /// result is lost.
    fn wake_block(&mut self, frame: &JsonFrame) {
        let id = frame
            .call
            .as_ref()
            .filter(|id| !id.is_empty() && id.len() <= NATIVE_ID_LIMIT_BYTES);
        if frame.block_use && frame.block_start {
            match id {
                Some(id) if self.wake_calls.len() < TOOL_MARK_LIMIT => {
                    self.wake_calls.push(id.clone())
                }
                _ => self.wake_lost = true,
            }
        } else if (frame.block_use && frame.block_stop) || (frame.block_result && id.is_none()) {
            self.wake_lost = true;
        }
    }

    /// What a discarded record leaves of the background work its agent waits
    /// on (PRD agent-blocked-state B18), told by the record's structure and
    /// never by its words: nothing for a format that reports none or a kind of
    /// record the wake reader takes no mark from; that the record may have
    /// said something, so no device is proven until the process starts again,
    /// for the kinds that carry a task's words (a notification, a hook) and
    /// for a record this scan cannot follow; the calls it names to tools that
    /// can start work; and the answers it gives to the calls it names, which
    /// the tracker knows to be unreadable (a screenshot answers a call that
    /// started nothing, a command's output may have been the start of a
    /// task).
    fn wake_mark(scan: Option<&Self>, wake: fn(&Self) -> Option<TurnMark>) -> Option<TurnMark> {
        match scan.filter(|scan| scan.certified() && scan.wake_aware) {
            Some(scan) => wake(scan),
            None => Some(TurnMark::Wake(vec![WakeMark::Lost])),
        }
    }

    /// What a discarded Claude Code record leaves of it, by its kind and the
    /// calls it names.
    pub(crate) fn claude_wake_mark(&self) -> Option<TurnMark> {
        let lost = || Some(TurnMark::Wake(vec![WakeMark::Lost]));
        let marks: Vec<_> = match Record::of(&self.root_kind) {
            // A record with no kind is one whose kind is not known.
            None if self.root_kind.is_empty() => return lost(),
            None => return None,
            Some(Record::Attachment | Record::QueueOperation) => return lost(),
            _ if self.wake_lost || self.tool_capacity => return lost(),
            Some(Record::Assistant) => self
                .wake_calls
                .iter()
                .map(|call| WakeMark::Call { call: call.clone() })
                .collect(),
            Some(Record::User) => self
                .tools
                .iter()
                .filter_map(|tool| match tool {
                    LargeTool::Result(call) => Some(WakeMark::Answered {
                        call: call.clone(),
                        outcome: StopOutcome::Unreadable,
                    }),
                    LargeTool::Question(_) => None,
                })
                .collect(),
        };
        (!marks.is_empty()).then_some(TurnMark::Wake(marks))
    }

    /// What a discarded agy step leaves of the background work its agent
    /// waits on, by its kind and its index alone (`wake::antigravity`): the
    /// conversation's first step still begins the process that wrote it; a
    /// system message may have ended a task or said a restart ended them all,
    /// so no device is proven until the next process; a result step that may
    /// have started a task proves none, and any other step says nothing.
    pub(crate) fn agy_wake_mark(&self) -> Option<TurnMark> {
        if !self.step_aware {
            return Some(TurnMark::Wake(vec![WakeMark::Lost]));
        }
        match self.root_kind.as_str() {
            _ if self.step_index == "0" => Some(TurnMark::Wake(vec![WakeMark::Boot])),
            "SYSTEM_MESSAGE" | "" => Some(TurnMark::Wake(vec![WakeMark::Lost])),
            _ => None,
        }
    }

    /// A record whose structure no bounded scan certifies: what its turn
    /// waits for is not known until the next turn starts or a person writes.
    fn unreadable() -> (SkipReason, Discard) {
        (
            SkipReason::ConversationCapacity,
            Ok(Some(TurnMark::Unreadable)),
        )
    }

    /// The record's skip reason and the turn marks its parsed form would
    /// give. A record the scan certifies keeps its tool marks and loses its
    /// text (`conversation_capacity` when it had any). The marks only text
    /// gives (a person's message, an interruption) clear or end a wait and
    /// never start one, so losing them can hold a bell but never ring one
    /// into a menu. Any other record is unreadable rather than a read
    /// failure, so one record never stops every later read of the session.
    fn discard(self, marks: Marks) -> (SkipReason, Discard) {
        if !self.certified() {
            return Self::unreadable();
        }
        marks(self).unwrap_or_else(Self::unreadable)
    }

    /// An agy record too large to keep. Only a step counts, a record whose
    /// top level names its kind and an unsigned `step_index`, as the parsed
    /// form asks (`antigravity::step_index`); any other record is not agy's
    /// and says nothing of its turn. A model step may hold a question call
    /// the scan does not read, so it is unreadable; any other step comes
    /// after every question agy asked before it, which its question tool
    /// holds it on until answered, so it answers them
    /// ([`ToolTurnMark::WentOn`], `antigravity::turn`).
    pub(crate) fn antigravity(self) -> Option<(SkipReason, Discard)> {
        if self.root_kind.is_empty() || self.step_index.parse::<u64>().is_err() {
            return Some((SkipReason::MalformedRecord, Ok(None)));
        }
        match self.root_kind.as_str() {
            "PLANNER_RESPONSE" => None,
            _ => Some((
                SkipReason::ConversationCapacity,
                Ok(Some(TurnMark::Tools(vec![ToolTurnMark::WentOn]))),
            )),
        }
    }

    pub(crate) fn claude(self) -> Option<(SkipReason, Discard)> {
        let lost = match self.root_kind.as_str() {
            "user" | "assistant" => self.conversation || !self.content_array,
            "ai-title" => true,
            "" => return None,
            _ => return Some((SkipReason::NonConversationCapacity, Ok(None))),
        };
        let reason = if lost {
            SkipReason::ConversationCapacity
        } else {
            SkipReason::NonConversationCapacity
        };
        if self.tool_capacity {
            return Some((reason, Err(SkipReason::UserTurnCapacity)));
        }
        let mut marks = Vec::new();
        for tool in self.tools {
            let mark = match (self.root_kind.as_str(), tool) {
                ("assistant", LargeTool::Question(call)) => match bounded(call) {
                    Ok(Some(call)) => ToolTurnMark::Asked {
                        call,
                        content: None,
                    },
                    Ok(None) => return Some((reason, Err(SkipReason::UserTurnInvalid))),
                    Err(invalid) => return Some((reason, Err(invalid))),
                },
                ("user", LargeTool::Result(call)) => match bounded(Some(call)) {
                    Ok(Some(call)) => ToolTurnMark::Answered { call },
                    Ok(None) => continue,
                    Err(invalid) => return Some((reason, Err(invalid))),
                },
                _ => continue,
            };
            marks.push(mark);
        }
        Some((
            reason,
            Ok((!marks.is_empty()).then_some(TurnMark::Tools(marks))),
        ))
    }

    /// A Codex message carries no turn mark of its own: its turn's start
    /// record comes before it.
    pub(crate) fn codex(self) -> Option<(SkipReason, Discard)> {
        let turn = || bounded(self.payload_turn.clone());
        let mark = match (self.root_kind.as_str(), self.payload_kind.as_str()) {
            ("", _) | ("response_item", "") => return None,
            ("response_item", "message") => {
                return Some((SkipReason::ConversationCapacity, Ok(None)));
            }
            ("response_item", "function_call") if self.payload_question => {
                match bounded(self.payload_call.clone()) {
                    Ok(Some(call)) => Ok(Some(TurnMark::Tools(vec![ToolTurnMark::Asked {
                        call,
                        content: None,
                    }]))),
                    Ok(None) => Err(SkipReason::UserTurnInvalid),
                    Err(reason) => Err(reason),
                }
            }
            // How many questions a call this large asked is not known, so
            // which replies end the wait is not either.
            ("response_item", "function_call") if self.payload_async => {
                Ok(Some(TurnMark::Unreadable))
            }
            ("response_item", "function_call_output") => {
                bounded(self.payload_call.clone()).map(|call| {
                    call.map(|call| TurnMark::Tools(vec![ToolTurnMark::Answered { call }]))
                })
            }
            ("event_msg", "item_completed") if self.plan_item => {
                turn().map(|turn| Some(TurnMark::Plan { turn }))
            }
            ("event_msg", "task_started") => turn().map(|turn| {
                Some(TurnMark::Started {
                    turn,
                    mode: match self.payload_mode.as_deref() {
                        Some("plan") => TurnMode::Plan,
                        Some("default") => TurnMode::Other,
                        _ => TurnMode::Unknown,
                    },
                })
            }),
            ("event_msg", "task_complete") => turn().map(|turn| Some(TurnMark::Completed { turn })),
            ("event_msg", "turn_aborted") => turn().map(|turn| Some(TurnMark::Aborted { turn })),
            _ => Ok(None),
        };
        Some((SkipReason::NonConversationCapacity, mark))
    }
}
