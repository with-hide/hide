//! The format-neutral half of a thread read: each format's converter hands
//! the builder what one record says (a message part, a tool call, a result,
//! a plan) in plain values, and the builder alone shapes ACP updates, applies
//! the caps and marks what Hide or the harness wrapped around the operator's
//! words. A converter never builds an ACP value itself, so every format draws
//! the same thread for the same kind of record.

use std::collections::{BTreeMap, BTreeSet};

use hide_agent_adapter::HookDialect;
use hide_shell::Syntax;

use agent_client_protocol_schema::v1::{
    Content, ContentBlock, ContentChunk, Diff, ImageContent, Meta, Plan, PlanEntry,
    PlanEntryPriority, PlanEntryStatus, ResourceLink, SessionUpdate, TextContent, ToolCall,
    ToolCallContent, ToolCallLocation, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
    ToolKind,
};
use serde_json::{Value, json};

use super::{IMAGE_LIMIT_BYTES, TEXT_LIMIT_CHARS};

/// One piece of a message as a record holds it.
#[derive(Debug)]
pub(crate) enum Part<'a> {
    Text(&'a str),
    /// Base64 image data the record carries.
    Image {
        data: &'a str,
        mime: &'a str,
    },
    /// An image the record names by its path only (D-09), with its type
    /// when the record states it.
    ImagePath {
        path: String,
        mime: Option<String>,
    },
}

/// What a person's message is, beyond the operator's own words. Converters
/// pass what native metadata proves; the builder adds what the text shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Origin {
    #[default]
    Operator,
    /// Context the harness, a hook or Hide put in the conversation: never
    /// drawn, so `Thread::user` leaves it out.
    Injected,
    /// A Hide letter delivered as a prompt.
    Letter,
}

impl Origin {
    const fn as_str(self) -> Option<&'static str> {
        match self {
            Self::Operator => None,
            // `Thread::user` leaves an injected message out, so none is drawn
            // with a mark.
            Self::Injected => None,
            Self::Letter => Some("letter"),
        }
    }
}

/// How a turn was cut short, as the agent recorded it, in the core's words
/// for a delegated session's end (`hide_core::model::SessionEnd`): the
/// operator stopped it, the provider failed or refused it, or the account's
/// usage limit refused it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TurnCut {
    Interrupted,
    Error,
    Limit,
}

impl TurnCut {
    const fn word(self) -> &'static str {
        match self {
            Self::Interrupted => "interrupted",
            Self::Error => "error",
            Self::Limit => "limit",
        }
    }
}

/// A tool call as its record states it.
#[derive(Debug)]
pub(crate) struct Call {
    pub id: String,
    /// The tool's own name, as the agent calls it.
    pub name: String,
    pub title: String,
    pub kind: ToolKind,
    pub input: Option<Value>,
    /// Native paths the call works on, in the order the call names them.
    pub paths: Vec<String>,
    /// A file change the call's input already states in full.
    pub diffs: Vec<FileDiff>,
    /// Calls whose status the record states at once, such as a call that
    /// carries its own result.
    pub status: ToolCallStatus,
    /// The syntax of the shell that ran a command call, marked on it as
    /// `_meta.hide.shell` so whoever reads its title reads it as that shell
    /// did (`crate::call_shell`); `None` for any other call.
    pub shell: Option<Syntax>,
    /// What the call asks the operator, when it is the agent's own question
    /// (`_meta.hide.question`). A converter names it for a shape the input
    /// alone does not tell; otherwise the builder reads it from the input.
    pub question: Vec<Question>,
    /// The folder a command ran in, as its record says it: the folder its
    /// input names, else where the session or the turn ran; marked on the
    /// call as `_meta.hide.cwd`, under the machine's home as `~`, so a
    /// failed command shows where it ran (#3915). `None` for a call whose
    /// record says no folder, and for any call that runs no command.
    pub cwd: Option<String>,
}

/// One question an agent's own question call asks, as the thread carries
/// it on the call (`_meta.hide.question`): its words and its choices'
/// labels. `id` is what the agent named it by, kept only to match its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Question {
    pub text: String,
    pub choices: Vec<String>,
    pub id: Option<String>,
}

impl Question {
    fn of(question: &crate::turns::native::RecordQuestion<'_>) -> Self {
        Self {
            text: question.text.to_owned(),
            choices: question
                .choices
                .iter()
                .map(|(label, _)| (*label).to_owned())
                .collect(),
            id: question.id.map(str::to_owned),
        }
    }
}

/// How a question call's result names the question an answer is for:
/// by its words (Claude Code), by the id the agent gave it (Codex), by its
/// place among the call's questions, from 0 (Antigravity), or as
/// the one answer of a call that asked one question (Grok, whose result is
/// the picked words alone and which a page may read without the call).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AnswerKey {
    Text(String),
    Id(String),
    Index(usize),
    Only,
}

impl Call {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: ToolKind) -> Self {
        let name = name.into();
        Self {
            id: id.into(),
            title: name.clone(),
            name,
            kind,
            input: None,
            paths: Vec::new(),
            diffs: Vec::new(),
            status: ToolCallStatus::Pending,
            shell: None,
            question: Vec::new(),
            cwd: None,
        }
    }

    /// The folder the command ran in; an empty one says nothing.
    pub fn cwd(mut self, cwd: &str) -> Self {
        if !cwd.trim().is_empty() {
            self.cwd = Some(cwd.to_owned());
        }
        self
    }

    /// The questions the call asks, for a shape [`Thread::call`] does not
    /// read from the input itself.
    pub fn question(mut self, questions: Vec<Question>) -> Self {
        self.question = questions;
        self
    }

    /// A command call `dialect`'s tool ran, in that tool's shell.
    pub fn shell(mut self, dialect: HookDialect) -> Self {
        self.shell = Some(crate::call_shell::syntax(dialect, &self.name));
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// The call's input as its record states it, a shell command kept under
    /// `command` whichever word its agent used (`crate::calls::with_command`).
    pub fn input(mut self, input: &Value) -> Self {
        self.input = Some(crate::calls::with_command(input));
        self
    }

    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.paths.push(path.into());
        self
    }

    pub fn diff(mut self, diff: FileDiff) -> Self {
        self.diffs.push(diff);
        self
    }
}

/// A file before and after a change; `before` is `None` for a new file.
#[derive(Debug)]
pub(crate) struct FileDiff {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
}

/// What a call's result record says.
#[derive(Debug, Default)]
pub(crate) struct Outcome<'a> {
    pub failed: bool,
    /// The call is still running: an interim report, not its end.
    pub running: bool,
    pub output: Option<String>,
    pub images: Vec<Part<'a>>,
    pub diffs: Vec<FileDiff>,
    /// What the operator answered, when the call asked (`_meta.hide.answers`);
    /// a result of any other call carries none that is kept.
    pub answers: Vec<(AnswerKey, String)>,
    /// Background work the result says its call moved there, for a format
    /// whose result names no call: its start is sent once the result is
    /// paired with its call, naming that call, and takes the call's kind
    /// when the call runs a command and the record says no kind.
    pub background: Option<BackgroundStart>,
}

/// One plan step.
#[derive(Debug)]
pub(crate) struct Step {
    pub text: String,
    pub status: PlanEntryStatus,
}

/// What kind of background work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackgroundKind {
    /// A shell command run in the background, or moved there.
    Command,
    Subagent,
    /// A watch on a command's output that wakes the agent on what it reads.
    Monitor,
}

/// How background work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackgroundResult {
    /// It ended by itself and did not fail.
    Ended,
    Failed,
    /// It was stopped or killed before it ended by itself.
    Stopped,
}

/// Where an agent's background work ended, as its record states it: each
/// value only when the record carries it (`Thread::background_end`), the kind
/// included, which a screen otherwise takes from where it started.
#[derive(Debug)]
pub(crate) struct BackgroundEnd {
    /// The agent's own id of the task, unique in its session.
    pub task: String,
    pub kind: Option<BackgroundKind>,
    pub result: BackgroundResult,
    pub exit_code: Option<i64>,
    pub duration_ms: Option<u64>,
    /// What the agent called the work: its description, else its command.
    pub description: Option<String>,
    /// The call that started it.
    pub call: Option<String>,
    /// How many tools a subagent called.
    pub tool_uses: Option<u64>,
    /// What a subagent handed back.
    pub output: Option<String>,
}

impl BackgroundEnd {
    /// An end of `task`, of `kind` when its record says it.
    pub fn new(
        task: impl Into<String>,
        kind: impl Into<Option<BackgroundKind>>,
        result: BackgroundResult,
    ) -> Self {
        Self {
            task: task.into(),
            kind: kind.into(),
            result,
            exit_code: None,
            duration_ms: None,
            description: None,
            call: None,
            tool_uses: None,
            output: None,
        }
    }
}

/// Where an agent's background work started, as its record states it: each
/// value only when the record carries it (`Thread::background_started`).
#[derive(Debug)]
pub(crate) struct BackgroundStart {
    /// The agent's own id of the task, the one its end names.
    pub task: String,
    pub kind: Option<BackgroundKind>,
    /// What the agent called the work.
    pub description: Option<String>,
    /// The call that started it.
    pub call: Option<String>,
    /// When the record that says it started was written, for a start sent
    /// at a later record; else the record being read.
    pub at_ms: Option<u64>,
}

impl BackgroundStart {
    pub fn new(task: impl Into<String>) -> Self {
        Self {
            task: task.into(),
            kind: None,
            description: None,
            call: None,
            at_ms: None,
        }
    }
}

/// The updates of one page, in record order, and what the page passed over.
#[derive(Debug, Default)]
pub(crate) struct Thread {
    /// Whether the agent's definition file says its records state where its
    /// background work ended (`[session] background_ends`): only then does
    /// `background_end` draw its line.
    background_ends: bool,
    updates: Vec<SessionUpdate>,
    skipped: BTreeMap<&'static str, usize>,
    /// One turn's calls whose results name no call, and the results that
    /// arrived since, both in order: a format whose results follow its calls
    /// pairs them here when the turn ends (D-10).
    awaiting: Vec<String>,
    arrived: Vec<Outcome<'static>>,
    /// The calls this page has drawn, so a call a record states again
    /// refines the one drawn rather than drawing a second.
    called: BTreeSet<String>,
    /// The file changes of this page's calls, so a result that replaces a
    /// call's content with its text keeps the change in front of it.
    changes: BTreeMap<String, Vec<ToolCallContent>>,
    /// The questions this page's question calls asked, so their answers are
    /// laid out one per question, in the order they were asked.
    asked: BTreeMap<String, Vec<Question>>,
    /// The turns this page's records say ended, for a format whose record of
    /// a command is written when the command ends: one that ends after its
    /// turn did ran on in the background (Codex's).
    ended_turns: BTreeSet<String>,
    /// The model and the effort this page's records last named, and where
    /// the agent's replies fell against them (`choice.rs`).
    naming: super::choice::Naming,
    /// Whether a record that should hold conversation could not be read.
    unreadable: bool,
    /// When the record being read was written, in Unix milliseconds: a
    /// call carries it as when it started and a finished result as when it
    /// ended (`_meta.hide.at_ms`), so a screen tells how long a command ran.
    at_ms: Option<u64>,
    /// The home of the machine the records are read on, as a wire path: a
    /// command's folder under it is marked as `~/<names>` (`Thread::folder`).
    home: Option<String>,
}

impl Thread {
    /// The thread of an agent whose definition file says whether its records
    /// state where its background work ended.
    pub fn new(background_ends: bool) -> Self {
        Self {
            background_ends,
            ..Self::default()
        }
    }

    /// The thread read on a machine whose home is `home`, which a command's
    /// folder is spelled under.
    pub fn at_home(mut self, home: &std::path::Path) -> Self {
        self.home = Some(hide_platform::path::to_wire_lossy(home));
        self
    }

    /// A command's folder as its call marks it: under the home as `~` or
    /// `~/<names>`, any other folder whole, within the text cap.
    fn folder(&self, cwd: &str) -> String {
        let cwd = wire(cwd);
        let below = self
            .home
            .as_deref()
            .and_then(|home| hide_platform::path::wire_relative(home, &cwd).ok());
        match below {
            Some(below) if below.is_root() => "~".to_owned(),
            Some(below) => format!("~/{below}"),
            None => described(&cwd),
        }
    }

    pub fn into_parts(self) -> (Vec<SessionUpdate>, BTreeMap<&'static str, usize>) {
        (self.updates, self.skipped)
    }

    /// The model and the effort the page's records last named, and where
    /// its replies fell against them.
    pub fn naming(&self) -> (hide_agent_adapter::LaunchChoice, super::choice::Replies) {
        (self.naming.choice.clone(), self.naming.replies)
    }

    /// The model the record read now says the session runs with; a later
    /// record's replaces it. A value that is no name is counted and names
    /// nothing.
    pub fn named_model(&mut self, model: &str) {
        self.name(super::choice::Field::Model, model);
    }

    /// The effort the record read now says the session runs with.
    pub fn named_effort(&mut self, effort: &str) {
        self.name(super::choice::Field::Effort, effort);
    }

    /// The record read now should name the model and names none: the
    /// model is unknown until a record names it again, and the page says so.
    pub fn model_unnamed(&mut self) {
        self.unnamed(super::choice::Field::Model);
    }

    /// The record read now should name the effort and names none.
    pub fn effort_unnamed(&mut self) {
        self.unnamed(super::choice::Field::Effort);
    }

    /// The record read now says the session runs the effort its agent
    /// chooses, which it does not name (Codex CLI 0.175.0's turn context
    /// with no effort set): unknown, and no fault of the records.
    pub fn effort_unknown(&mut self) {
        self.naming.lose(super::choice::Field::Effort);
    }

    fn unnamed(&mut self, field: super::choice::Field) {
        self.naming.lose(field);
        self.skip(super::choice::missing_reason(field));
    }

    fn name(&mut self, field: super::choice::Field, value: &str) {
        if !self.naming.name(field, value) {
            self.skip(super::choice::invalid_reason(field));
        }
    }

    /// The time of the record read next, `None` when it names none.
    pub fn at(&mut self, at_ms: Option<u64>) {
        self.at_ms = at_ms;
    }

    pub fn at_ms(&self) -> Option<u64> {
        self.at_ms
    }

    /// A turn the record says ended.
    pub fn turn_ended(&mut self, turn: &str) {
        self.ended_turns.insert(turn.to_owned());
    }

    /// Whether this page saw turn `turn` end.
    pub fn has_turn_ended(&self, turn: &str) -> bool {
        self.ended_turns.contains(turn)
    }

    /// Where background work started, for a format whose end names only its
    /// task: a `tool_call_update` of `bg:<task>`, the id its end takes, whose
    /// `_meta.hide.background_start` says its `kind`, `description` and
    /// `call` only when the record carries them, at the record being read.
    /// No screen draws it; a screen joins it to the end over every page it
    /// holds, so what an end takes from its start never depends on where a
    /// page begins. An agent whose definition file does not declare
    /// `background_ends` sends none.
    pub fn background_started(&mut self, start: BackgroundStart) {
        if !self.background_ends {
            return;
        }
        let description = start
            .description
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(described);
        let mut mark = serde_json::Map::new();
        let facts = [
            ("kind", start.kind.map(|kind| json!(kind_word(kind)))),
            ("description", description.map(|text| json!(text))),
            ("call", start.call.map(|call| json!(call))),
        ];
        for (key, value) in facts {
            if let Some(value) = value {
                mark.insert(key.to_owned(), value);
            }
        }
        let marks = start
            .at_ms
            .or(self.at_ms)
            .map(|at| ("at_ms", json!(at)))
            .into_iter()
            .chain([("background_start", Value::Object(mark))]);
        self.updates.push(SessionUpdate::ToolCallUpdate(
            ToolCallUpdate::new(format!("bg:{}", start.task), ToolCallUpdateFields::new())
                .meta(hide_meta(marks)),
        ));
    }

    /// Where the agent compacted its conversation: one `tool_call_update` of
    /// its own, `compaction:<at_ms>` (`compaction` for a record with no
    /// time), marked `_meta.hide.compaction` with when the record wrote it,
    /// at the record that says it compacted; the id stays the same however
    /// often the record is read, so one who keeps the mark keeps it once. It carries no
    /// summary and changes nothing before it. A screen draws it as a divider
    /// between messages; one that does not know the mark draws nothing for an
    /// update of a call it never saw. Only the converters of a format whose
    /// record marks its compaction send it.
    pub fn compacted(&mut self) {
        let id = match self.at_ms {
            Some(at) => format!("compaction:{at}"),
            None => "compaction".to_owned(),
        };
        let marks = self
            .at_ms
            .map(|at| ("at_ms", json!(at)))
            .into_iter()
            .chain([("compaction", json!(true))]);
        self.updates.push(SessionUpdate::ToolCallUpdate(
            ToolCallUpdate::new(id, ToolCallUpdateFields::new()).meta(hide_meta(marks)),
        ));
    }

    /// Where a turn was cut short (`cut`): one `tool_call_update` of its
    /// own, `turn_end:<record>` named by the record that says it (its id, its
    /// turn or its step), marked `_meta.hide.turn_end` with why, in the core's
    /// words (`interrupted`, `error`, `limit`), and `at_ms` with when the
    /// record says the turn ended, when it says. A screen draws it as the
    /// turn's end line; one that does not know the mark draws nothing for an
    /// update of a call it never saw. An agent that writes one stop twice
    /// (an older Codex's note beside its event) draws it once: a cut right
    /// after another of the same kind is the same one.
    pub fn turn_cut(&mut self, cut: TurnCut, record: &str) {
        let same_cut = matches!(
            self.updates.last(),
            Some(SessionUpdate::ToolCallUpdate(update))
                if update.tool_call_id.0.starts_with(TURN_END)
                    && update.meta.as_ref().is_some_and(|meta| meta["hide"]["turn_end"]["reason"] == cut.word())
        );
        if same_cut {
            self.skip("turn_end_repeat");
            return;
        }
        let marks = self
            .at_ms
            .map(|at| ("at_ms", json!(at)))
            .into_iter()
            .chain([("turn_end", json!({ "reason": cut.word() }))]);
        self.updates.push(SessionUpdate::ToolCallUpdate(
            ToolCallUpdate::new(format!("{TURN_END}{record}"), ToolCallUpdateFields::new())
                .meta(hide_meta(marks)),
        ));
    }

    /// How many questions call `id` asked, when this page saw it ask.
    pub fn questions_asked(&self, id: &str) -> Option<usize> {
        self.asked.get(id).map(Vec::len)
    }

    /// A call's marks: when it started, the shell a command ran in, and what
    /// a question call asks.
    fn call_meta(
        &self,
        shell: Option<Syntax>,
        question: &[Question],
        folder: Option<String>,
    ) -> Option<Meta> {
        let marks = self
            .at_ms
            .map(|at| ("at_ms", json!(at)))
            .into_iter()
            .chain(shell.map(|shell| ("shell", json!(crate::call_shell::name(shell)))))
            .chain((!question.is_empty()).then(|| ("question", question_mark(question))))
            .chain(folder.map(|folder| ("cwd", json!(folder))))
            .collect::<Vec<_>>();
        (!marks.is_empty()).then(|| hide_meta(marks))
    }

    pub fn skip(&mut self, reason: &'static str) {
        *self.skipped.entry(reason).or_default() += 1;
    }

    /// A record that should hold conversation but whose shape the
    /// converter does not know: counted, and if nothing on the page could be
    /// read the page is refused rather than answered empty (B9).
    pub fn unreadable(&mut self, reason: &'static str) {
        self.unreadable = true;
        self.skip(reason);
    }

    /// Whether every conversation record of the page failed.
    pub fn nothing_readable(&self) -> bool {
        self.unreadable && self.updates.is_empty()
    }

    /// A person's message, without what the harness, a hook or Hide put in
    /// it (by the record's own mark or by the text's prefix, part by part,
    /// so a message that mixes both keeps the operator's words). Text wrapped
    /// as pasted content becomes its own block, so the operator's typed words
    /// stay apart from what they pasted.
    pub fn user<'a>(
        &mut self,
        message: Option<&str>,
        origin: Origin,
        parts: impl IntoIterator<Item = Part<'a>>,
    ) {
        for part in parts {
            match part {
                Part::Text(text) => {
                    let had_text = !text.trim().is_empty();
                    // A record's own mark is believed; without one, the text's
                    // injected blocks come off its front and what follows
                    // them is the operator's.
                    let text = if origin == Origin::Operator {
                        crate::strip_injected(text)
                    } else {
                        text
                    };
                    // A command record is the command as typed, one line.
                    let command;
                    let text = match crate::command_line(text) {
                        Some(line) => {
                            command = line;
                            command.as_str()
                        }
                        None => text,
                    };
                    // A record of an interrupted turn (Claude Code's
                    // `[Request interrupted`, an older Codex's
                    // `<turn_aborted>` note) is the turn's end, never a
                    // message; whatever the agent wrote about it stays out.
                    if origin == Origin::Operator && crate::is_interruption(text) {
                        let record = message.map_or_else(
                            || self.at_ms.map_or_else(String::new, |at| at.to_string()),
                            str::to_owned,
                        );
                        self.turn_cut(TurnCut::Interrupted, &record);
                        continue;
                    }
                    let origin = classify(origin, text);
                    if origin == Origin::Injected || (text.is_empty() && had_text) {
                        self.skip("injected");
                        continue;
                    }
                    // A letter names who wrote it and its kind, for the band
                    // that says whom it came from (`_meta.hide.from`,
                    // `_meta.hide.kind`): from its envelope, whose header
                    // line those marks then carry, so its words are what
                    // follow; or from the doorbell's line, whose first line
                    // of the letter is `_meta.hide.summary`.
                    let envelope = (origin == Origin::Letter)
                        .then(|| crate::envelope_header(text))
                        .flatten();
                    let bell = (origin == Origin::Letter && envelope.is_none())
                        .then(|| crate::bell_line(text))
                        .flatten();
                    let letter = match (&envelope, bell) {
                        (Some((from, kind)), _) => {
                            Some(vec![("from", json!(from)), ("kind", json!(kind))])
                        }
                        (None, Some(bell)) => Some(
                            [("from", json!(bell.sender))]
                                .into_iter()
                                .chain(bell.kind.map(|kind| ("kind", json!(kind))))
                                .chain(bell.summary.map(|summary| ("summary", json!(summary))))
                                // Hide's own ring for a delegated session's
                                // end is that end's line (`_meta.hide.notice`).
                                .chain(
                                    bell.summary
                                        .filter(|_| {
                                            bell.sender == crate::bell_line::BELL_HIDE_SENDER
                                        })
                                        .and_then(crate::bell_line::end_notice_of)
                                        .map(|end| {
                                            (
                                                "notice",
                                                json!({
                                                    "name": end.name,
                                                    "stopped": end.stopped,
                                                    "reason": end.reason,
                                                }),
                                            )
                                        }),
                                )
                                .collect(),
                        ),
                        (None, None) => None,
                    };
                    let text = match envelope {
                        Some(_) => crate::envelope_words(text).unwrap_or(text),
                        None => text,
                    };
                    for (piece, pasted) in crate::pasted::pasted_pieces(text) {
                        let block = text_block(piece, pasted.then_some(("pasted", json!(true))));
                        self.letter_chunk(message, origin, letter.clone(), block);
                    }
                }
                _ if origin == Origin::Injected => self.skip("injected"),
                part => {
                    if let Some(block) = media_block(part) {
                        self.chunk(SessionUpdate::UserMessageChunk, message, origin, block);
                    }
                }
            }
        }
    }

    pub fn agent<'a>(&mut self, message: Option<&str>, part: Part<'a>) {
        let block = match part {
            Part::Text(text) if text.trim().is_empty() => return,
            Part::Text(text) => Some(text_block(text, None)),
            part => media_block(part),
        };
        if let Some(block) = block {
            self.naming.replied();
            self.chunk(
                SessionUpdate::AgentMessageChunk,
                message,
                Origin::Operator,
                block,
            );
        }
    }

    /// Reasoning the record keeps in clear; an empty or redacted thought
    /// draws nothing.
    pub fn thought(&mut self, message: Option<&str>, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.naming.replied();
        let block = text_block(text, None);
        self.chunk(
            SessionUpdate::AgentThoughtChunk,
            message,
            Origin::Operator,
            block,
        );
    }

    pub fn call(&mut self, mut call: Call) {
        self.naming.replied();
        if call.question.is_empty()
            && let Some(asked) = call
                .input
                .as_ref()
                .and_then(crate::turns::native::record_questions)
        {
            call.question = asked.iter().map(Question::of).collect();
        }
        let question = std::mem::take(&mut call.question);
        if !question.is_empty() {
            self.asked.insert(call.id.clone(), question.clone());
        }
        let folder = call.cwd.take().map(|cwd| self.folder(&cwd));
        let locations = call
            .paths
            .iter()
            .map(|path| ToolCallLocation::new(wire(path)))
            .collect::<Vec<_>>();
        let content = call.diffs.into_iter().map(diff_content).collect::<Vec<_>>();
        if !content.is_empty() {
            self.changes.insert(call.id.clone(), content.clone());
        }
        if !self.called.insert(call.id.clone()) {
            let fields = ToolCallUpdateFields::new()
                .title(call.title)
                .kind(call.kind)
                .locations(locations)
                .raw_input(call.input);
            let fields = if content.is_empty() {
                fields
            } else {
                fields.content(content)
            };
            let marks = (!question.is_empty())
                .then(|| ("question", question_mark(&question)))
                .into_iter()
                .chain(folder.map(|folder| ("cwd", json!(folder))))
                .collect::<Vec<_>>();
            let meta = (!marks.is_empty()).then(|| hide_meta(marks));
            self.updates.push(SessionUpdate::ToolCallUpdate(
                ToolCallUpdate::new(call.id, fields).meta(meta),
            ));
            return;
        }
        self.updates.push(SessionUpdate::ToolCall(
            ToolCall::new(call.id, call.title)
                .name(call.name)
                .kind(call.kind)
                .status(call.status)
                .locations(locations)
                .content(content)
                .raw_input(call.input)
                .meta(self.call_meta(call.shell, &question, folder)),
        ));
    }

    /// A call whose result will follow it in order, with no id of its own.
    pub fn call_awaiting_result(&mut self, call: Call) {
        self.awaiting.push(call.id.clone());
        self.call(call);
    }

    /// A result that names no call; it is paired when the turn ends.
    pub fn result_in_order(&mut self, outcome: Outcome<'static>) {
        self.arrived.push(outcome);
    }

    /// Ends a turn of order-paired calls: as many results as calls pair in
    /// order; any other count pairs nothing, so no call shows another's
    /// result and each call stays without one (B8). Background work a result
    /// says started is marked all the same, by no call.
    pub fn end_turn(&mut self) {
        let awaiting = std::mem::take(&mut self.awaiting);
        let arrived = std::mem::take(&mut self.arrived);
        if awaiting.len() == arrived.len() {
            for (id, outcome) in awaiting.iter().zip(arrived) {
                self.result(id, outcome);
            }
        } else {
            self.skip("result_order_mismatch");
            for start in arrived.into_iter().filter_map(|result| result.background) {
                self.background_started(start);
            }
        }
    }

    pub fn result(&mut self, id: &str, mut outcome: Outcome<'_>) {
        let background = outcome.background.take();
        let mut content = outcome
            .diffs
            .into_iter()
            .map(diff_content)
            .collect::<Vec<_>>();
        let says_more = outcome
            .output
            .as_deref()
            .is_some_and(|output| !output.is_empty())
            || !outcome.images.is_empty();
        if content.is_empty()
            && says_more
            && let Some(changes) = self.changes.get(id)
        {
            content.extend(changes.iter().cloned());
        }
        if let Some(output) = outcome.output.filter(|output| !output.is_empty()) {
            content.push(ToolCallContent::Content(Content::new(text_block(
                &output, None,
            ))));
        }
        content.extend(
            outcome
                .images
                .into_iter()
                .filter_map(media_block)
                .map(|block| ToolCallContent::Content(Content::new(block))),
        );
        let status = if outcome.failed {
            ToolCallStatus::Failed
        } else if outcome.running {
            ToolCallStatus::InProgress
        } else {
            ToolCallStatus::Completed
        };
        // An update's content replaces the call's, so a result that says
        // nothing more keeps the diff or output the call already showed.
        let fields = ToolCallUpdateFields::new().status(status);
        let fields = if content.is_empty() {
            fields
        } else {
            fields.content(content)
        };
        // A result still running has not ended.
        let marks = (status != ToolCallStatus::InProgress)
            .then_some(self.at_ms)
            .flatten()
            .map(|at| ("at_ms", json!(at)))
            .into_iter()
            .chain(self.answer_mark(id, &outcome.answers))
            .collect::<Vec<_>>();
        let meta = (!marks.is_empty()).then(|| hide_meta(marks));
        self.updates.push(SessionUpdate::ToolCallUpdate(
            ToolCallUpdate::new(id.to_owned(), fields).meta(meta),
        ));
        if let Some(mut start) = background {
            let command = self.updates.iter().rev().any(|update| {
                matches!(update, SessionUpdate::ToolCall(call)
                    if call.tool_call_id.0.as_ref() == id && call.kind == ToolKind::Execute)
            });
            if start.kind.is_none() && command {
                start.kind = Some(BackgroundKind::Command);
            }
            start.call = Some(id.to_owned());
            self.background_started(start);
        }
    }

    /// What the operator answered a question call that came back before its
    /// answers did (Codex's `request_user_input_async`), from the later
    /// record that holds them; keyed as the record named them for a call an
    /// earlier page asked (`answer_mark`).
    pub fn answers(&mut self, id: &str, answers: &[(AnswerKey, String)]) {
        if let Some(mark) = self.answer_mark(id, answers) {
            self.updates.push(SessionUpdate::ToolCallUpdate(
                ToolCallUpdate::new(id.to_owned(), ToolCallUpdateFields::new())
                    .meta(hide_meta([mark])),
            ));
        }
    }

    /// `_meta.hide.answers` for call `id`: one answer per question it asked,
    /// in their order, `null` where none came; `None` when the call asked
    /// nothing or no answer names one of its questions. A call this page did
    /// not see ask, which an earlier page holds, gets its answers as the
    /// record named them instead (`_meta.hide.answered`: each `{id}`,
    /// `{text}` or `{index}` with its `answer`), for the screen to lay on the
    /// questions that page asked once the pages are joined.
    fn answer_mark(
        &self,
        id: &str,
        answers: &[(AnswerKey, String)],
    ) -> Option<(&'static str, Value)> {
        let Some(questions) = self.asked.get(id) else {
            // A call this page saw that asked nothing keeps no answer.
            return (!self.called.contains(id))
                .then(|| answered_mark(answers))
                .flatten();
        };
        let laid = questions
            .iter()
            .enumerate()
            .map(|(index, question)| {
                answers.iter().find_map(|(key, answer)| {
                    let names = match key {
                        AnswerKey::Text(text) => *text == question.text,
                        AnswerKey::Id(id) => question.id.as_ref() == Some(id),
                        AnswerKey::Index(at) => *at == index,
                        AnswerKey::Only => questions.len() == 1,
                    };
                    names.then(|| capped(answer).0)
                })
            })
            .collect::<Vec<_>>();
        laid.iter()
            .any(Option::is_some)
            .then(|| ("answers", json!(laid)))
    }

    /// Where the agent's background work ended: one tool call of its own,
    /// `bg:<task>`, at the record that says it ended, its facts in
    /// `_meta.hide.background_end` (`result`, and `kind`, `exit_code`,
    /// `duration_ms`, `description`, `call`, `tool_uses` only when the record
    /// carries them) and a subagent's answer as its content; what it leaves
    /// out a screen takes from where it started (`background_started`). Every
    /// screen draws it as its own line, never a call of the run beside it,
    /// and its title is empty, so nothing reads its words as a command. An
    /// agent whose definition file does not declare `background_ends` draws
    /// none.
    pub fn background_end(&mut self, end: BackgroundEnd) {
        if !self.background_ends {
            return;
        }
        let result = match end.result {
            BackgroundResult::Ended => "ended",
            BackgroundResult::Failed => "failed",
            BackgroundResult::Stopped => "stopped",
        };
        let description = end
            .description
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(described);
        let mut mark = serde_json::Map::new();
        mark.insert("result".to_owned(), json!(result));
        let facts = [
            ("kind", end.kind.map(|kind| json!(kind_word(kind)))),
            ("exit_code", end.exit_code.map(|code| json!(code))),
            ("duration_ms", end.duration_ms.map(|ms| json!(ms))),
            ("description", description.map(|text| json!(text))),
            ("call", end.call.map(|call| json!(call))),
            ("tool_uses", end.tool_uses.map(|count| json!(count))),
        ];
        for (key, value) in facts {
            if let Some(value) = value {
                mark.insert(key.to_owned(), value);
            }
        }
        let marks = self
            .at_ms
            .map(|at| ("at_ms", json!(at)))
            .into_iter()
            .chain([("background_end", Value::Object(mark))]);
        let content = end
            .output
            .filter(|output| !output.trim().is_empty())
            .map(|output| ToolCallContent::Content(Content::new(text_block(&output, None))))
            .into_iter()
            .collect::<Vec<_>>();
        self.updates.push(SessionUpdate::ToolCall(
            ToolCall::new(format!("bg:{}", end.task), "")
                .kind(match end.kind {
                    Some(BackgroundKind::Subagent) => ToolKind::Think,
                    Some(BackgroundKind::Command | BackgroundKind::Monitor) => ToolKind::Execute,
                    None => ToolKind::Other,
                })
                .status(if end.result == BackgroundResult::Failed {
                    ToolCallStatus::Failed
                } else {
                    ToolCallStatus::Completed
                })
                .content(content)
                .meta(hide_meta(marks)),
        ));
    }

    /// The agent's plan, which its model wrote, so a reply too.
    pub fn plan(&mut self, steps: impl IntoIterator<Item = Step>) {
        self.naming.replied();
        let entries = steps
            .into_iter()
            .map(|step| {
                let (text, truncated) = capped(&step.text);
                let entry = PlanEntry::new(text, PlanEntryPriority::Medium, step.status);
                if truncated {
                    entry.meta(hide_meta([("truncated", json!(true))]))
                } else {
                    entry
                }
            })
            .collect();
        self.updates.push(SessionUpdate::Plan(Plan::new(entries)));
    }

    /// A piece of a person's message; a letter's carries the marks its
    /// sender and kind were read into (`Thread::user`).
    fn letter_chunk(
        &mut self,
        message: Option<&str>,
        origin: Origin,
        letter: Option<Vec<(&'static str, Value)>>,
        block: ContentBlock,
    ) {
        let Some(letter) = letter else {
            return self.chunk(SessionUpdate::UserMessageChunk, message, origin, block);
        };
        let marks = [("origin", json!("letter"))]
            .into_iter()
            .chain(letter)
            .collect();
        let chunk = ContentChunk::new(block)
            .message_id(message.map(str::to_owned).map(Into::into))
            .meta(self.message_meta(marks));
        self.updates.push(SessionUpdate::UserMessageChunk(chunk));
    }

    fn chunk(
        &mut self,
        update: fn(ContentChunk) -> SessionUpdate,
        message: Option<&str>,
        origin: Origin,
        block: ContentBlock,
    ) {
        let marks = origin
            .as_str()
            .map(|origin| ("origin", json!(origin)))
            .into_iter()
            .collect();
        let chunk = ContentChunk::new(block)
            .message_id(message.map(str::to_owned).map(Into::into))
            .meta(self.message_meta(marks));
        self.updates.push(update(chunk));
    }

    /// A message's marks with when its record was written (`_meta.hide.at_ms`),
    /// so a screen finds the answer a question Hide found later was asked in.
    fn message_meta(&self, mut marks: Vec<(&'static str, Value)>) -> Option<Meta> {
        marks.extend(self.at_ms.map(|at| ("at_ms", json!(at))));
        (!marks.is_empty()).then(|| hide_meta(marks))
    }
}

/// The id prefix of a turn's cut (`Thread::turn_cut`).
const TURN_END: &str = "turn_end:";

/// What the text itself says the message is, unless metadata already said.
fn classify(origin: Origin, text: &str) -> Origin {
    if origin != Origin::Operator {
        origin
    } else if crate::is_letter(text) {
        Origin::Letter
    } else {
        Origin::Operator
    }
}

fn text_block(text: &str, mark: Option<(&'static str, Value)>) -> ContentBlock {
    let (text, truncated) = capped(text);
    let marks = mark
        .into_iter()
        .chain(truncated.then(|| ("truncated", json!(true))))
        .collect::<Vec<_>>();
    let block = TextContent::new(text);
    ContentBlock::Text(if marks.is_empty() {
        block
    } else {
        block.meta(hide_meta(marks))
    })
}

fn media_block(part: Part<'_>) -> Option<ContentBlock> {
    match part {
        Part::Text(text) => Some(text_block(text, None)),
        // A picture cut short is no picture: past the cap the block keeps
        // its type and size and says it was left out (B10).
        Part::Image { data, mime } if data.len() > IMAGE_LIMIT_BYTES => Some(ContentBlock::Image(
            ImageContent::new(String::new(), mime).meta(hide_meta([
                ("truncated", json!(true)),
                ("bytes", json!(data.len())),
            ])),
        )),
        Part::Image { data, mime } => Some(ContentBlock::Image(ImageContent::new(data, mime))),
        Part::ImagePath { path, mime } => {
            let path = wire(&path);
            let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
            let mime = mime.or_else(|| image_mime(&path));
            Some(ContentBlock::ResourceLink(
                ResourceLink::new(name, format!("file://{}", file_uri_path(&path))).mime_type(mime),
            ))
        }
    }
}

fn diff_content(diff: FileDiff) -> ToolCallContent {
    let (after, after_cut) = capped(&diff.after);
    let (before, before_cut) = match diff.before.as_deref().map(capped) {
        Some((before, cut)) => (Some(before), cut),
        None => (None, false),
    };
    let content = Diff::new(wire(&diff.path), after).old_text(before);
    ToolCallContent::Diff(if after_cut || before_cut {
        content.meta(hide_meta([("truncated", json!(true))]))
    } else {
        content
    })
}

/// Answers keyed as their record named them, for a question call an earlier
/// page asked (`Thread::answer_mark`), within the caps a question card keeps.
fn answered_mark(answers: &[(AnswerKey, String)]) -> Option<(&'static str, Value)> {
    let keyed = answers
        .iter()
        .take(crate::turns::CHOICE_LIMIT)
        .map(|(key, answer)| {
            let (name, key) = match key {
                AnswerKey::Text(text) => ("text", json!(capped(text).0)),
                AnswerKey::Id(id) => ("id", json!(id)),
                AnswerKey::Index(at) => ("index", json!(at)),
                AnswerKey::Only => ("only", json!(true)),
            };
            json!({ name: key, "answer": capped(answer).0 })
        })
        .collect::<Vec<_>>();
    (!keyed.is_empty()).then(|| ("answered", Value::Array(keyed)))
}

/// What a question call asks, as `_meta.hide.question` carries it: each
/// question's words, its choices' labels and the id its record gave it, if
/// any, so an answer a later page names by that id still finds it; within
/// the caps a question card keeps (`turns::CHOICE_LIMIT` questions and
/// choices each).
fn question_mark(questions: &[Question]) -> Value {
    let limit = crate::turns::CHOICE_LIMIT;
    Value::Array(
        questions
            .iter()
            .take(limit)
            .map(|question| {
                let mut mark = json!({
                    "text": capped(&question.text).0,
                    "choices": question
                        .choices
                        .iter()
                        .take(limit)
                        .map(|choice| capped(choice).0)
                        .collect::<Vec<_>>(),
                });
                if let Some(id) = &question.id {
                    mark["id"] = json!(id);
                }
                mark
            })
            .collect(),
    )
}

/// `text` within [`TEXT_LIMIT_CHARS`], and whether it was cut.
fn capped(text: &str) -> (String, bool) {
    match text.char_indices().nth(TEXT_LIMIT_CHARS) {
        Some((end, _)) => (text[..end].to_owned(), true),
        None => (text.to_owned(), false),
    }
}

/// A background task's kind as `_meta.hide.background_start` and
/// `background_end` say it.
fn kind_word(kind: BackgroundKind) -> &'static str {
    match kind {
        BackgroundKind::Command => "command",
        BackgroundKind::Subagent => "subagent",
        BackgroundKind::Monitor => "monitor",
    }
}

/// Text drawn on one line with no mark of its own (a background task's
/// description, a command's folder) within the thread's text cap, ending in
/// `…` when the cap cut it.
fn described(text: &str) -> String {
    let (mut text, truncated) = capped(text);
    if truncated {
        text.push('…');
    }
    text
}

fn hide_meta(marks: impl IntoIterator<Item = (&'static str, Value)>) -> Meta {
    let marks = marks
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect::<serde_json::Map<_, _>>();
    Meta::from_iter([("hide".to_owned(), Value::Object(marks))])
}

/// A record's path in the `/` form every system reads (B18). A relative
/// path, such as one a tool reports against its cwd, keeps its words.
fn wire(path: &str) -> String {
    let native = std::path::Path::new(path);
    if native.is_absolute() {
        hide_platform::path::to_wire_lossy(native)
    } else {
        path.replace('\\', "/")
    }
}

/// A wire path as a `file:` URI path: a drive path gains the leading `/`.
fn file_uri_path(path: &str) -> String {
    if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    }
}

fn image_mime(path: &str) -> Option<String> {
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    let mime = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    Some(mime.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_at_the_cap_is_whole_and_one_past_it_is_marked() {
        let at = "가".repeat(TEXT_LIMIT_CHARS);
        assert_eq!(capped(&at), (at.clone(), false));
        let past = format!("{at}나");
        assert_eq!(capped(&past), (at, true));
    }

    #[test]
    fn an_image_past_the_cap_keeps_its_type_and_drops_its_data() {
        let data = "A".repeat(IMAGE_LIMIT_BYTES + 1);
        let Some(ContentBlock::Image(image)) = media_block(Part::Image {
            data: &data,
            mime: "image/png",
        }) else {
            panic!("an image block");
        };
        assert!(image.data.is_empty());
        assert_eq!(image.mime_type, "image/png");
        assert_eq!(image.meta.unwrap()["hide"]["truncated"], json!(true));
    }

    fn values(thread: Thread) -> Vec<Value> {
        thread
            .into_parts()
            .0
            .iter()
            .map(|update| serde_json::to_value(update).unwrap())
            .collect()
    }

    /// A letter delivered in its envelope reads as its words, its header's
    /// sender and kind as marks; a doorbell's line keeps its text and marks
    /// the letter's kind and first line it names.
    #[test]
    fn a_letter_carries_its_sender_and_kind_and_an_envelope_its_words_alone() {
        let mut thread = Thread::default();
        thread.user(
            None,
            Origin::Operator,
            [Part::Text("Hide letter letter-1 from ci-lead (claude) [request]\nCI 다시 봐줘\n둘째 줄\nFull letter: hide letter show letter-1\n")],
        );
        thread.user(
            None,
            Origin::Operator,
            [Part::Text("🦉 m110 답장: 1) 지웠어요 · hide inbox")],
        );
        let updates = values(thread);
        assert_eq!(
            updates[0]["content"]["text"],
            json!("CI 다시 봐줘\n둘째 줄")
        );
        assert_eq!(updates[0]["_meta"]["hide"]["from"], json!("ci-lead"));
        assert_eq!(updates[0]["_meta"]["hide"]["kind"], json!("request"));
        assert_eq!(
            updates[1]["content"]["text"],
            json!("🦉 m110 답장: 1) 지웠어요 · hide inbox")
        );
        assert_eq!(updates[1]["_meta"]["hide"]["origin"], json!("letter"));
        assert_eq!(updates[1]["_meta"]["hide"]["kind"], json!("reply"));
        assert_eq!(updates[1]["_meta"]["hide"]["summary"], json!("1) 지웠어요"));
    }

    /// Hide's ring for a delegated session's end carries that end
    /// (`_meta.hide.notice`), which the conversation draws as the end's line;
    /// another sender's line of the same shape, and Hide's other rings, carry
    /// none.
    #[test]
    fn hides_ring_for_a_sessions_end_carries_the_end() {
        let mut thread = Thread::default();
        for line in [
            "🦉 Hide 진행: ✓ fix login",
            "🦉 Hide progress: ■ deploy (error) · and 1 more · hide inbox",
            "🦉 ci-lead 보고: ✓ fix login",
            "🦉 Hide 진행: Child worker stopped on an API error",
        ] {
            thread.user(None, Origin::Operator, [Part::Text(line)]);
        }
        let updates = values(thread);
        let notice = |at: usize| updates[at]["_meta"]["hide"]["notice"].clone();
        assert_eq!(
            notice(0),
            json!({"name": "fix login", "stopped": false, "reason": null})
        );
        assert_eq!(
            notice(1),
            json!({"name": "deploy", "stopped": true, "reason": "error"})
        );
        assert_eq!(notice(2), Value::Null);
        assert_eq!(notice(3), Value::Null);
    }

    /// An answer comes back by the question's words, its id or its place,
    /// and is laid out one per question in the order they were asked.
    #[test]
    fn a_question_calls_answers_are_laid_out_by_question_whatever_names_them() {
        let question = |text: &str, id: Option<&str>| Question {
            text: text.to_owned(),
            choices: vec!["a".to_owned()],
            id: id.map(str::to_owned),
        };
        for (key, laid) in [
            (AnswerKey::Text("two".to_owned()), json!([null, "x"])),
            (AnswerKey::Id("q1".to_owned()), json!(["x", null])),
            (AnswerKey::Index(1), json!([null, "x"])),
        ] {
            let mut thread = Thread::default();
            thread.call(
                Call::new("c", "ask", ToolKind::Other)
                    .question(vec![question("one", Some("q1")), question("two", None)]),
            );
            thread.result(
                "c",
                Outcome {
                    answers: vec![(key.clone(), "x".to_owned())],
                    ..Outcome::default()
                },
            );
            assert_eq!(
                values(thread)[1]["_meta"]["hide"]["answers"],
                laid,
                "{key:?}"
            );
        }
        // A call that asked nothing keeps no answer, whatever its result says.
        let mut thread = Thread::default();
        thread.call(Call::new("c", "run", ToolKind::Execute));
        thread.result(
            "c",
            Outcome {
                answers: vec![(AnswerKey::Index(0), "A1".to_owned())],
                ..Outcome::default()
            },
        );
        assert!(values(thread)[1]["_meta"].is_null());
    }

    /// A question call ends one page and its answers come on the next, which
    /// is read with a thread of its own: the call's questions carry the ids
    /// their record gave them, and the answers come keyed as the record named
    /// them (id, words or place), each async answer on its own update, so
    /// the screen can lay them on the questions once the pages are joined.
    #[test]
    fn answers_on_a_later_page_than_their_question_call_come_keyed_as_their_record_named_them() {
        let question = |text: &str, id: Option<&str>| Question {
            text: text.to_owned(),
            choices: vec!["a".to_owned()],
            id: id.map(str::to_owned),
        };
        let mut asking = Thread::default();
        asking.call(Call::new("c", "ask", ToolKind::Other).question(vec![
            question("같은 말", Some("q1")),
            question("같은 말", Some("q2")),
        ]));
        assert_eq!(
            values(asking)[0]["_meta"]["hide"]["question"],
            json!([{"text": "같은 말", "choices": ["a"], "id": "q1"}, {"text": "같은 말", "choices": ["a"], "id": "q2"}])
        );
        let mut answering = Thread::default();
        answering.result(
            "c",
            Outcome {
                answers: vec![
                    (AnswerKey::Id("q2".to_owned()), "둘째".to_owned()),
                    (AnswerKey::Text("같은 말".to_owned()), "말".to_owned()),
                    (AnswerKey::Index(0), "첫째".to_owned()),
                ],
                ..Outcome::default()
            },
        );
        answering.answers("c", &[(AnswerKey::Index(1), "나중".to_owned())]);
        let updates = values(answering);
        assert_eq!(
            updates[0]["_meta"]["hide"]["answered"],
            json!([{"id": "q2", "answer": "둘째"}, {"text": "같은 말", "answer": "말"}, {"index": 0, "answer": "첫째"}])
        );
        assert!(updates[0]["_meta"]["hide"]["answers"].is_null());
        assert_eq!(
            updates[1]["_meta"]["hide"]["answered"],
            json!([{"index": 1, "answer": "나중"}])
        );
    }

    fn result_ids(thread: Thread) -> (Vec<String>, BTreeMap<&'static str, usize>) {
        let (updates, skipped) = thread.into_parts();
        let ids = updates
            .iter()
            .filter_map(|update| match update {
                SessionUpdate::ToolCallUpdate(update) => Some(update.tool_call_id.0.to_string()),
                _ => None,
            })
            .collect();
        (ids, skipped)
    }

    #[test]
    fn a_turn_whose_results_match_its_calls_pairs_them_in_order() {
        let mut thread = Thread::default();
        thread.call_awaiting_result(Call::new("a", "run", ToolKind::Execute));
        thread.call_awaiting_result(Call::new("b", "read", ToolKind::Read));
        thread.result_in_order(Outcome::default());
        thread.result_in_order(Outcome::default());
        thread.end_turn();
        assert_eq!(result_ids(thread).0, ["a", "b"]);
    }

    #[test]
    fn a_turn_with_a_missing_or_extra_result_pairs_none() {
        for results in [1, 3] {
            let mut thread = Thread::default();
            thread.call_awaiting_result(Call::new("a", "run", ToolKind::Execute));
            thread.call_awaiting_result(Call::new("b", "read", ToolKind::Read));
            for _ in 0..results {
                thread.result_in_order(Outcome::default());
            }
            thread.end_turn();
            let (ids, skipped) = result_ids(thread);
            assert!(ids.is_empty(), "{results} results");
            assert_eq!(skipped.get("result_order_mismatch"), Some(&1));
        }
    }

    /// A page that ends between a call and its result, as one read while the
    /// turn runs does, still says the work that result started.
    #[test]
    fn a_result_no_call_pairs_with_still_marks_the_work_it_started() {
        let mut thread = Thread::new(true);
        thread.result_in_order(Outcome {
            background: Some(BackgroundStart::new("t1")),
            ..Outcome::default()
        });
        thread.end_turn();
        let updates = values(thread);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0]["toolCallId"], "bg:t1");
        assert!(updates[0]["_meta"]["hide"]["background_start"].is_object());
    }

    /// The line is drawn only for an agent whose definition file declares
    /// `background_ends`, and a value the record lacks stays out of it.
    #[test]
    fn a_background_end_is_drawn_only_when_declared_and_carries_what_the_record_says() {
        let end = || {
            let mut end =
                BackgroundEnd::new("t1", BackgroundKind::Command, BackgroundResult::Failed);
            end.exit_code = Some(2);
            end
        };
        let mut undeclared = Thread::default();
        undeclared.background_end(end());
        assert!(values(undeclared).is_empty());
        let mut declared = Thread::new(true);
        declared.at(Some(5));
        declared.background_end(end());
        let updates = values(declared);
        assert_eq!(updates[0]["toolCallId"], json!("bg:t1"));
        assert_eq!(updates[0]["status"], json!("failed"));
        assert_eq!(updates[0]["title"], json!(""));
        assert_eq!(
            updates[0]["_meta"]["hide"],
            json!({"at_ms": 5, "background_end": {"kind": "command", "result": "failed", "exit_code": 2}})
        );
    }
}
