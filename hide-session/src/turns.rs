//! Whether an agent's last turn left it waiting for the operator, read from
//! the structured records of its session file (PRD codex-plan-approval-hold
//! D-01..D-04).
//!
//! The tracker knows no agent: an agent's line parser turns its own records
//! into [`TurnMark`]s (`native` owns Claude/Codex records), and the
//! tracker folds them into one derived fact, [`Waiting`], that the doorbell
//! and the sidebar read without looking at the agent's kind. The caller keeps
//! the tracker beside its read checkpoint and hands it back on the next read,
//! so an incremental read continues the turn it was in.

pub(crate) mod content;
pub(crate) mod native;
pub mod refusal;
pub(crate) mod wake;
pub use content::{CHOICE_LIMIT, UserTurnContent, UserTurnFact, UserTurnKind};
use refusal::Refusal;

use serde::{Deserialize, Serialize};

/// How the session's last turn ended, as its records say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnEnded {
    /// The agent finished the turn (Codex's `task_complete`, Claude Code's
    /// `turn_duration`).
    Completed,
    /// The operator interrupted it (Claude Code's `[Request interrupted`
    /// record, Codex's aborted turn).
    Interrupted,
    /// The turn has no agent record after its start, in a format that
    /// records the agent's every reply (Claude Code, Codex, Grok and
    /// Antigravity): it never ran.
    /// Claude Code 2.1.332 records nothing of a prompt interrupted before its
    /// first output, so its turn reads so only under an agent at rest;
    /// Codex 0.172.0 records the turn aborted with nothing of the agent's
    /// before it.
    Unanswered,
}

/// What the last turn leaves the operator to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waiting {
    /// The agent waits for nothing the operator must answer.
    Nothing,
    /// The agent proposed a plan and waits for the operator to approve it.
    PlanApproval,
    /// A native question tool is waiting for the operator's answer.
    Question,
}

/// The mode a turn's start record names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnMode {
    Plan,
    /// A mode the parser knows runs no plan.
    Other,
    /// No mode, or one the parser does not know: a plan this turn proposes
    /// is not known to wait or not.
    Unknown,
}

/// One structured record about a turn, as an agent's parser reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnMark {
    /// A turn started in `mode`.
    Started {
        turn: Option<String>,
        mode: TurnMode,
    },
    /// The turn proposed a plan.
    Plan { turn: Option<String> },
    /// The provider's structured plan item or explicitly tagged plan body.
    PlanContent {
        turn: Option<String>,
        content: UserTurnContent,
    },
    /// Native question calls and their correlated results in one record.
    Tools(Vec<ToolTurnMark>),
    /// The turn finished.
    Completed { turn: Option<String> },
    /// The provider refused the turn, which ended it.
    Refused {
        turn: Option<String>,
        refusal: Refusal,
    },
    /// The turn was interrupted.
    Aborted { turn: Option<String> },
    /// A person's message.
    Human,
    /// A person's message in a format whose native question calls are
    /// known but which supplies no separate task-start record (Grok, omp).
    HumanTurn,
    /// A person's message that starts a turn in a format that records each
    /// of the agent's replies ([`TurnMark::Reply`]; Claude Code).
    Prompt,
    /// The agent wrote a record of the turn.
    Reply,
    /// The conversation went on in another session of the agent, `session`,
    /// outside this one (Claude Code's `continued-in` record, written when
    /// `/bg` or `←` moves the conversation to its background sessions): no
    /// turn of this session runs after it until one of its own starts again,
    /// or a process takes this session up again ([`WakeMark::Boot`]).
    ContinuedElsewhere { session: String },
    /// A native interruption, without a turn identifier.
    Interrupted,
    /// A record too large to keep whose structure no bounded scan certifies
    /// (an unknown envelope, a record nested past the scan's depth): what the
    /// turn waits for is not known until the next turn starts or a person
    /// writes.
    Unreadable,
    /// Background work started or ended, or the process that ran it did.
    /// These follow their own offset (`wake_through`): a record that also
    /// carries a turn mark folds both.
    Wake(Vec<WakeMark>),
}

/// One record's word about work that outlives the turn that started it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WakeMark {
    /// A new process began, so nothing a process before it started is alive.
    Boot,
    Started {
        id: String,
        /// When the source says the task expires on its own.
        expires_at_unix_ms: Option<u64>,
        /// The task is a subagent the agent launched to run on its own.
        subagent: bool,
    },
    Ended {
        id: String,
    },
    /// A call to a tool that can start or stop background work, waiting for
    /// its result, which says whether it did.
    Call {
        call: String,
    },
    /// The result of the tool call `call`. What it says it started or stopped
    /// is a mark of its own; a record this reader could not keep (`read`
    /// false) may have said either of a device it cannot name.
    Answered {
        call: String,
        read: bool,
    },
    /// A record about devices this reader could not follow: none is proven
    /// until the next process starts.
    Lost,
}

/// Why no device is proven, until the next process starts. The two causes
/// call for different action by whoever reads the log: one raises
/// [`WAKE_DEVICE_LIMIT`], the other fixes a reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeLoss {
    /// More devices, or calls waiting for their result, were open at once than
    /// are tracked: the session is being read wrongly or abused.
    Capacity,
    /// A record that may have started or ended a device could not be
    /// followed (too large to keep, an id too long to keep, more marks than
    /// the bound, or a form this reader does not know).
    Lost,
}

/// A tracked device or pending call. More than this many at once is a
/// [`WakeLoss::Capacity`].
pub const WAKE_DEVICE_LIMIT: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct WakeDevice {
    #[serde(deserialize_with = "content::deserialize_id")]
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    subagent: bool,
}

/// A call whose result has not been read: one to a tool that can start or stop
/// background work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct WakeCall {
    #[serde(deserialize_with = "content::deserialize_id")]
    call: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolTurnMark {
    Asked {
        call: String,
        content: Option<UserTurnContent>,
    },
    /// A question whose tool returns at once while the agent goes on (Codex
    /// `request_user_input_async`): its tool result answers nothing, and each
    /// of its `questions` waits for its own [`ToolTurnMark::Replied`].
    AskedAsync {
        call: String,
        questions: u32,
        content: Option<UserTurnContent>,
    },
    Answered {
        call: String,
    },
    /// The agent wrote a later step of its session, in a format whose
    /// question call holds the agent until it is answered or skipped and
    /// whose results name no call (agy's `ask_question`): every question
    /// still open was answered, and so was any an earlier record the tracker
    /// could not read or keep may have held, so the turn is known again.
    /// Only a record the reader certified as one of the agent's steps gives
    /// it (`antigravity::step_index`), and what a person typed into Claude
    /// Code's running turn, which answers it as well and starts no turn. It
    /// says nothing of the agent having answered the prompt.
    WentOn,
    /// Where the model's own answer leaves the turn, in a format that
    /// records no end apart from it (Antigravity): how it ended, or `None`
    /// while the turn goes on, which takes back an end an earlier answer
    /// left, as when a background task wakes the agent again.
    Stands {
        ended: Option<TurnEnded>,
    },
    /// The operator's reply to question number `question` of an async call.
    Replied {
        call: String,
        question: u32,
    },
    /// A tool call `call`, known across the hook and the session file as
    /// `key` ([`crate::calls::key`]); its [`ToolTurnMark::Answered`] says it
    /// has a result, a refusal in the permission dialog included.
    Called {
        call: String,
        key: String,
    },
}

/// The tool calls a tracker remembers for [`TurnTracker::answered_calls`]:
/// the last ones made, since a wait is on a call made just before it.
pub const CALL_LIMIT: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SeenCall {
    call: String,
    key: String,
    answered: bool,
    /// Made in the turn the records read last, so a call an earlier turn
    /// left without a result (a session that died mid-call) holds no
    /// dialog of a later one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    this_turn: bool,
}

/// A provider can ask any number of questions in a turn, one after another,
/// but no unbounded call history is retained: at most this many calls are
/// kept, and an answered call leaves to make room for a new one. A ninth call
/// while eight still wait makes the turn unknown until a person writes or a
/// new turn starts.
pub const QUESTION_CALL_LIMIT: usize = 8;
pub const NATIVE_ID_LIMIT_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Plan,
    Other,
    /// The turn's start was not read (it began before where the read
    /// started), so its mode is not known.
    Unseen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum End {
    Completed,
    Aborted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Turn {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "content::deserialize_optional_id"
    )]
    id: Option<String>,
    mode: Mode,
    #[serde(default)]
    plan: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plan_content: Option<UserTurnContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end: Option<End>,
    /// Why the provider refused the turn, for one that ended so.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "refusal::deserialize_kept"
    )]
    refused: Option<Refusal>,
    /// A person wrote after the turn ended.
    #[serde(default)]
    answered: bool,
    /// The turn's prompt has no agent record after it yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unreplied: bool,
    /// The turn began with a prompt in a format that marks each of the
    /// agent's records ([`TurnMark::Prompt`]), so every call it made is
    /// known to the tracker.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    records_each: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct QuestionCall {
    #[serde(deserialize_with = "content::deserialize_id")]
    call: String,
    content: Option<UserTurnContent>,
    answered: bool,
    /// For an async call, the numbers of its questions still waiting for a
    /// reply; its tool result is not an answer. `None` for a call its own
    /// result answers.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_unreplied"
    )]
    unreplied: Option<Vec<u32>>,
}

/// How far a turn the agent began by itself has come in the records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OwnTurn {
    /// It called tools and said nothing yet.
    Begun,
    /// It said something, so what stands before its words was given.
    Said,
}

/// Tells the turns an agent began by itself (its background work woke it) from
/// a person's: the agent's records after a turn's recorded end, with no
/// message between. Fed one read's records in order; what it knows goes on in
/// the tracker between reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OwnTurns {
    /// The last turn is over, and no message began one since.
    over: bool,
    own: Option<OwnTurn>,
}

impl OwnTurns {
    /// Goes on from the tracker the last read left, none for a read that
    /// starts over.
    pub(crate) fn after(last: Option<&TurnTracker>) -> Self {
        if let Some(reading) = last.and_then(|last| last.reading) {
            return reading;
        }
        Self {
            // A turn of the agent's own takes back the end it began after
            // ([`ToolTurnMark::Stands`], a refusal it went on past).
            over: last.is_some_and(|last| {
                last.own_turn.is_some()
                    || last
                        .last
                        .as_ref()
                        .is_some_and(|turn| turn.end.is_some() && !turn.answered)
            }),
            own: last.and_then(|last| last.own_turn),
        }
    }

    /// A message came: the turn is its writer's.
    pub(crate) fn message(&mut self) {
        (self.over, self.own) = (false, None);
    }

    /// The agent said something: whether these are the first words of a turn
    /// it began by itself.
    pub(crate) fn words(&mut self) -> bool {
        self.over && self.own.replace(OwnTurn::Said) != Some(OwnTurn::Said)
    }

    /// A record's mark, after the words of the same record.
    pub(crate) fn mark(&mut self, mark: &TurnMark) {
        if mark.ends_turn() {
            (self.over, self.own) = (true, None);
        } else if self.over && mark.by_agent() {
            self.own.get_or_insert(OwnTurn::Begun);
        }
    }
}

// What a mark says of the turn it stands in, for everything that tells one
// turn from the next. Every mark is named, so a new one is answered for here
// before it compiles.
impl TurnMark {
    /// Whether the record ends the turn, whoever ended it.
    fn ends_turn(&self) -> bool {
        match self {
            Self::Completed { .. }
            | Self::Refused { .. }
            | Self::Aborted { .. }
            | Self::Interrupted => true,
            Self::Tools(marks) => marks.iter().any(ToolTurnMark::ends_turn),
            Self::Started { .. }
            | Self::Plan { .. }
            | Self::PlanContent { .. }
            | Self::Human
            | Self::HumanTurn
            | Self::Prompt
            | Self::Reply
            | Self::ContinuedElsewhere { .. }
            | Self::Unreadable
            | Self::Wake(_) => false,
        }
    }

    /// Whether the agent itself wrote the record, words or a call; a call's
    /// result is its program's.
    fn by_agent(&self) -> bool {
        match self {
            Self::Reply => true,
            Self::Tools(marks) => marks.iter().any(ToolTurnMark::by_agent),
            Self::Started { .. }
            | Self::Plan { .. }
            | Self::PlanContent { .. }
            | Self::Completed { .. }
            | Self::Refused { .. }
            | Self::Aborted { .. }
            | Self::Interrupted
            | Self::Human
            | Self::HumanTurn
            | Self::Prompt
            | Self::ContinuedElsewhere { .. }
            | Self::Unreadable
            | Self::Wake(_) => false,
        }
    }
}

impl ToolTurnMark {
    fn ends_turn(&self) -> bool {
        match self {
            Self::Stands { ended } => ended.is_some(),
            Self::Asked { .. }
            | Self::AskedAsync { .. }
            | Self::Answered { .. }
            | Self::WentOn
            | Self::Replied { .. }
            | Self::Called { .. } => false,
        }
    }

    fn by_agent(&self) -> bool {
        match self {
            Self::Asked { .. }
            | Self::AskedAsync { .. }
            | Self::Called { .. }
            | Self::Stands { .. } => true,
            Self::Answered { .. } | Self::WentOn | Self::Replied { .. } => false,
        }
    }
}

/// The last turn of a session as far as it has been read. Byte offsets
/// deduplicate reread records; native call IDs deduplicate only within the
/// current turn, whose bounded history resets on a new human/start record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnTracker {
    /// The offset of the first record not folded yet. A read that starts
    /// earlier (a reader resuming at its anchor) folds nothing twice.
    through: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<Turn>,
    /// A person wrote while no turn record had been read, so the records
    /// read are not the ones this tracker knows (a format it does not
    /// read): what the session waits for is not known.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unstructured: bool,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_calls"
    )]
    questions: Vec<QuestionCall>,
    /// More questions waited at once than the tracker keeps, since the last
    /// turn start or person's message: what the turn waits for is not known.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    question_capacity: bool,
    /// An unreadable record was folded since the last turn start, person's
    /// message or later step of a serial format ([`ToolTurnMark::WentOn`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unreadable: bool,
    /// A plan the session's current state says awaits approval, set anew
    /// on every read of a format that keeps that state outside its records
    /// (Grok's `plan_mode.json`); its content is `None` when withheld.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plan_hold: Option<PlanHold>,
    /// The offset of the first wake record not folded yet.
    #[serde(default, skip_serializing_if = "is_zero")]
    wake_through: u64,
    /// The read saw the record that begins the process now running, so the
    /// devices below are its own. A session read from a file with none proves
    /// no device.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    booted: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wake: Vec<WakeDevice>,
    /// Calls whose result has not been read: a device starts or ends when the
    /// result says so, not when it was asked for, and a result this reader
    /// could not keep loses the devices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wake_calls: Vec<WakeCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wake_loss: Option<WakeLoss>,
    /// The last [`CALL_LIMIT`] tool calls the records made, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    calls: Vec<SeenCall>,
    /// A new process started while devices were proven alive, so the work the
    /// agent was waiting for is gone. It holds until a turn or a device
    /// begins.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    wake_vanished: bool,
    /// The conversation went on in another session ([`TurnMark::ContinuedElsewhere`])
    /// and neither a turn of this one nor a process taking it up again
    /// ([`WakeMark::Boot`]) started since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    continued_elsewhere: bool,
    /// The turn the agent began by itself after the one above ended, while it
    /// runs ([`OwnTurns`]): the end above is not this one's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own_turn: Option<OwnTurn>,
    /// Where a read with more to come stopped. A reader that starts over reads
    /// records again that this tracker folded, so until it reached the end it
    /// says nothing of the turn above, which stands as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reading: Option<OwnTurns>,
    /// The session the conversation last went on in, read only while
    /// `continued_elsewhere` holds. A tracker saved before it was kept has
    /// the fact without the session until the record is read again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    continued_in: Option<String>,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PlanHold {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content: Option<UserTurnContent>,
}

/// A restored checkpoint is peer or store data: an async call holds at most
/// [`QUESTION_CALL_LIMIT`] waiting questions, as the parser admits no more,
/// and the sequence is refused before it is retained past that.
fn deserialize_unreplied<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<u32>>, D::Error> {
    struct Waiting;
    impl<'de> serde::de::Visitor<'de> for Waiting {
        type Value = Option<Vec<u32>>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(formatter, "at most {QUESTION_CALL_LIMIT} waiting questions")
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D: serde::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            deserializer.deserialize_seq(self)
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut sequence: A,
        ) -> Result<Self::Value, A::Error> {
            let mut waiting = Vec::new();
            while waiting.len() < QUESTION_CALL_LIMIT {
                let Some(question) = sequence.next_element()? else {
                    return Ok(Some(waiting));
                };
                waiting.push(question);
            }
            if sequence.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("user_turn_capacity"));
            }
            Ok(Some(waiting))
        }
    }
    deserializer.deserialize_option(Waiting)
}

fn deserialize_calls<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<QuestionCall>, D::Error> {
    struct Calls;
    impl<'de> serde::de::Visitor<'de> for Calls {
        type Value = Vec<QuestionCall>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(formatter, "at most {QUESTION_CALL_LIMIT} question calls")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut sequence: A,
        ) -> Result<Self::Value, A::Error> {
            let mut calls = Vec::new();
            while calls.len() < QUESTION_CALL_LIMIT {
                let Some(call) = sequence.next_element()? else {
                    return Ok(calls);
                };
                calls.push(call);
            }
            if sequence.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("user_turn_capacity"));
            }
            Ok(calls)
        }
    }
    deserializer.deserialize_seq(Calls)
}

impl TurnTracker {
    /// Keep the native wait while omitting content an older peer cannot read.
    pub fn clear_user_turn_content(&mut self) {
        if let Some(last) = &mut self.last {
            last.plan_content = None;
        }
        if let Some(hold) = &mut self.plan_hold {
            hold.content = None;
        }
        for question in &mut self.questions {
            question.content = None;
        }
    }

    /// Existing records establish the kind of wait, never invented text.
    pub fn user_turn(&self) -> Option<UserTurnFact> {
        match self.waiting()? {
            Waiting::Nothing => None,
            Waiting::PlanApproval => Some(UserTurnFact {
                kind: UserTurnKind::PlanApproval,
                content: match &self.plan_hold {
                    Some(hold) => hold.content.clone(),
                    None => self.last.as_ref()?.plan_content.clone(),
                },
            }),
            Waiting::Question => {
                let pending = || self.questions.iter().filter(|question| !question.answered);
                let content = pending()
                    .all(|question| question.content.is_some())
                    .then(|| {
                        UserTurnContent::combine(
                            pending().filter_map(|question| question.content.as_ref()),
                        )
                    });
                Some(UserTurnFact {
                    kind: UserTurnKind::Question,
                    content,
                })
            }
        }
    }

    /// Replace the plan wait read from the session's current state: the
    /// state is the whole answer, so a read that finds none clears it.
    pub fn set_plan_hold(&mut self, hold: Option<UserTurnContent>) {
        self.plan_hold = hold.map(|content| PlanHold {
            content: Some(content),
        });
    }

    /// When each device proven alive will expire on its own (`None` for one
    /// that does not); empty when none is proven. Counting the ones left at a
    /// time is the caller's, because the answer changes with the clock alone.
    pub fn wake_expiries(&self) -> Vec<Option<u64>> {
        self.proven()
            .map(|device| device.expires_at_unix_ms)
            .collect()
    }

    /// How many of the devices proven alive are subagents, which never
    /// expire on their own: the same read's answer, so a count of the others
    /// never mixes it with another source's.
    pub fn wake_subagents(&self) -> u32 {
        let subagents = self.proven().filter(|device| device.subagent).count();
        u32::try_from(subagents).unwrap_or(u32::MAX)
    }

    fn proven(&self) -> impl Iterator<Item = &WakeDevice> {
        let proven = self.booted && self.wake_loss.is_none();
        self.wake.iter().filter(move |_| proven)
    }

    /// Whether the conversation went on in another session of the agent and
    /// neither a turn of this one nor a process taking it up again started
    /// since: what this session's records and its hook last said is no longer
    /// what the pane shows.
    pub fn continued_elsewhere(&self) -> bool {
        self.continued_elsewhere
    }

    /// The session the conversation went on in, while it is there
    /// ([`Self::continued_elsewhere`]).
    pub fn continued_in(&self) -> Option<&str> {
        self.continued_in
            .as_deref()
            .filter(|_| self.continued_elsewhere)
    }

    /// How the last turn the records read ended, while no one has written
    /// since; `None` for a turn still running, one a person answered, or
    /// records that do not settle it.
    pub fn ended(&self) -> Option<TurnEnded> {
        if self.unreadable || self.own_turn.is_some() {
            return None;
        }
        let turn = self.last.as_ref().filter(|turn| !turn.answered)?;
        match turn.end {
            Some(End::Completed) => Some(TurnEnded::Completed),
            // Codex records a turn stopped before the agent did anything as
            // aborted with nothing of the agent's in it. Claude Code records
            // nothing of such a turn; its interruption right after a prompt
            // is one of a turn that thought and wrote nothing yet.
            Some(End::Aborted) if turn.unreplied && !turn.records_each => {
                Some(TurnEnded::Unanswered)
            }
            Some(End::Aborted) => Some(TurnEnded::Interrupted),
            None => turn.unreplied.then_some(TurnEnded::Unanswered),
        }
    }

    /// Why the provider refused the last turn, when that ended it
    /// ([`Self::ended`] says it completed: no one stopped it).
    pub fn refusal(&self) -> Option<&Refusal> {
        self.ended()
            .filter(|ended| *ended == TurnEnded::Completed)
            .and(self.last.as_ref()?.refused.as_ref())
    }

    /// Whether the last turn's end is still to be recorded, in a format that
    /// records every turn's end (Claude Code writes `turn_duration` for a
    /// finished turn and `[Request interrupted` for a stopped one): read
    /// under an agent at rest, the record of its end has not been written
    /// yet. `false` where the records cannot say.
    pub fn end_unrecorded(&self) -> bool {
        !self.unreadable
            && self.last.as_ref().is_some_and(|turn| {
                turn.records_each
                    && !turn.answered
                    && (turn.end.is_none() && !turn.unreplied || self.own_turn.is_some())
            })
    }

    /// A tracker whose last turn ended, for a read that starts where a turn
    /// the agent began by itself does ([`OwnTurns`]).
    pub(crate) fn at_an_end() -> Self {
        let mut tracker = Self::default();
        tracker.current(&None).end = Some(End::Completed);
        tracker
    }

    /// Keeps the turn the agent began by itself, as far as the read reached;
    /// one with `more` to come is only gone on from.
    /// Words a person typed into one make it theirs and begin no other
    /// ([`ToolTurnMark::WentOn`]): it runs on past the end before it.
    pub(crate) fn set_own_turn(&mut self, turns: OwnTurns, more: bool) {
        self.reading = more.then_some(turns);
        if more {
            return;
        }
        self.own_turn = turns.own;
        if !turns.over
            && let Some(turn) = self.last.as_mut().filter(|turn| !turn.answered)
        {
            (turn.end, turn.refused) = (None, None);
        }
    }

    /// Whether the records read hold something a dialog could ask the
    /// operator about: a native question or plan waiting, a call of this turn
    /// with no result yet, or records that do not settle what the turn waits
    /// for. A
    /// dialog drawn over none of these asks about a call the agent has not
    /// written yet: Claude Code 2.1.330 draws its question before it writes
    /// the call.
    ///
    /// Only a turn whose every call the records mark (`records_each`) can
    /// say it holds none; in any other the answer is that it may.
    pub fn holds_open_call(&self) -> bool {
        self.waiting() != Some(Waiting::Nothing)
            || !self.last.as_ref().is_some_and(|turn| turn.records_each)
            || self
                .calls
                .iter()
                .any(|call| call.this_turn && !call.answered)
    }

    /// A new turn begins: the calls remembered so far are an earlier turn's.
    fn end_turn_calls(&mut self) {
        for call in &mut self.calls {
            call.this_turn = false;
        }
    }

    /// The call keys ([`ToolTurnMark::Called`]) whose last remembered call
    /// has a result, and `name:` ([`crate::calls::key_by_name`]) for each
    /// tool whose last call has one, the rule
    /// [`crate::calls::answered_in_claude_file`] keeps: a second call with
    /// the same input waits on its own result, not the first one's.
    pub fn answered_calls(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut answered = Vec::new();
        for call in self.calls.iter().rev() {
            let name = call
                .key
                .split_once(':')
                .map_or(call.key.as_str(), |(name, _)| name);
            for key in [call.key.clone(), format!("{name}:")] {
                if seen.insert(key.clone()) && call.answered {
                    answered.push(key);
                }
            }
        }
        answered
    }

    /// The devices the agent waited for died with the process that ran them,
    /// and nothing has begun since.
    pub fn wake_vanished(&self) -> bool {
        self.wake_vanished
    }

    /// Why no device is proven until the next process starts, if none is
    /// for that reason: the first cause since the process started.
    pub fn wake_loss(&self) -> Option<WakeLoss> {
        self.wake_loss
    }

    fn lose_wake(&mut self, cause: WakeLoss) {
        self.wake_loss.get_or_insert(cause);
        self.wake.clear();
        self.wake_calls.clear();
    }

    /// What is tracked now: the devices and the calls waiting for a result
    /// share [`WAKE_DEVICE_LIMIT`].
    fn tracked(&self) -> usize {
        self.wake.len() + self.wake_calls.len()
    }

    /// A call to wait for the result of. Nothing is waited for before the
    /// process began or after devices were lost: there is none to lose.
    fn open_call(&mut self, call: &str) {
        if !self.booted
            || self.wake_loss.is_some()
            || self.wake_calls.iter().any(|open| open.call == call)
        {
            return;
        }
        if self.tracked() >= WAKE_DEVICE_LIMIT {
            self.lose_wake(WakeLoss::Capacity);
        } else {
            self.wake_calls.push(WakeCall {
                call: call.to_owned(),
            });
        }
    }

    fn fold_wake(&mut self, offset: u64, marks: &[WakeMark]) {
        if offset < self.wake_through {
            return;
        }
        self.wake_through = offset + 1;
        for mark in marks {
            match mark {
                WakeMark::Boot => {
                    self.booted = true;
                    // A process took this session up again, as `claude
                    // --resume` in the pane does after its background
                    // session was stopped: the conversation is this
                    // session's again. A background session writes its own
                    // file, never this one, so its start is not read here.
                    self.continued_elsewhere = false;
                    // Claude writes one record per start hook, so a start is several
                    // Boots in a row; the later ones find nothing left to lose.
                    self.wake_vanished |= !self.wake.is_empty();
                    self.wake.clear();
                    // A call of the process before is never answered for this one.
                    self.wake_calls.clear();
                    self.wake_loss = None;
                }
                WakeMark::Started {
                    id,
                    expires_at_unix_ms,
                    subagent,
                } => {
                    if !self.booted || self.wake_loss.is_some() {
                        continue;
                    }
                    self.wake_vanished = false;
                    if let Some(known) = self.wake.iter_mut().find(|device| device.id == *id) {
                        known.expires_at_unix_ms = *expires_at_unix_ms;
                    } else if self.tracked() >= WAKE_DEVICE_LIMIT {
                        self.lose_wake(WakeLoss::Capacity);
                    } else {
                        self.wake.push(WakeDevice {
                            id: id.clone(),
                            expires_at_unix_ms: *expires_at_unix_ms,
                            subagent: *subagent,
                        });
                    }
                }
                WakeMark::Ended { id } => self.wake.retain(|device| device.id != *id),
                WakeMark::Call { call } => self.open_call(call),
                WakeMark::Answered { call, read } => {
                    let Some(at) = self.wake_calls.iter().position(|open| open.call == *call)
                    else {
                        continue;
                    };
                    self.wake_calls.remove(at);
                    if !read {
                        self.lose_wake(WakeLoss::Lost);
                    }
                }
                WakeMark::Lost => self.lose_wake(WakeLoss::Lost),
            }
        }
    }

    /// Folds the mark of the record at `offset` its agent is still writing. The
    /// record is not settled: the same offset folds again once it is whole, so
    /// its answer clears the wait its question opened.
    pub fn fold_open(&mut self, offset: u64, mark: &TurnMark) {
        if offset >= self.through {
            self.fold(offset, mark);
            self.through = offset;
        }
    }

    /// Folds the mark of the record at `offset`; a record before what was
    /// already folded is ignored.
    pub fn fold(&mut self, offset: u64, mark: &TurnMark) {
        if let TurnMark::Wake(marks) = mark {
            self.fold_wake(offset, marks);
            return;
        }
        if offset < self.through {
            // A restarted reader reads the last turn's records again: the
            // move they hold names its session to a tracker saved before the
            // session was kept.
            if let TurnMark::ContinuedElsewhere { session } = mark {
                self.continued_in = Some(session.clone());
            }
            return;
        }
        self.through = offset + 1;
        // A turn of this session's own after the move brings it back.
        if matches!(
            mark,
            TurnMark::Started { .. } | TurnMark::Human | TurnMark::HumanTurn | TurnMark::Prompt
        ) {
            self.continued_elsewhere = false;
            self.own_turn = None;
        }
        if mark.by_agent()
            && self
                .last
                .as_ref()
                .is_some_and(|turn| turn.end.is_some() && !turn.answered)
        {
            self.own_turn.get_or_insert(OwnTurn::Begun);
        }
        // The end of a turn the agent began by itself is that one's, whatever
        // ended the turn before it.
        let own_ends = mark.ends_turn() && self.own_turn.take().is_some();
        match mark {
            TurnMark::Started { turn, mode } => {
                self.wake_vanished = false;
                // A provider may repeat a native start at another byte
                // offset. It must not reopen an answered plan or question.
                if turn.is_some()
                    && self
                        .last
                        .as_ref()
                        .is_some_and(|last| last.id == *turn && last.mode != Mode::Unseen)
                {
                    return;
                }
                // An async question outlives the turn that asked it: only its
                // reply, a person's message or an abort ends it.
                self.questions
                    .retain(|question| question.unreplied.is_some() && !question.answered);
                self.question_capacity = false;
                self.unreadable = false;
                self.last = Some(Turn {
                    id: turn.clone(),
                    mode: match mode {
                        TurnMode::Plan => Mode::Plan,
                        TurnMode::Other => Mode::Other,
                        TurnMode::Unknown => Mode::Unseen,
                    },
                    plan: false,
                    plan_content: None,
                    end: None,
                    refused: None,
                    answered: false,
                    // A format with a start record (Codex) marks each of
                    // the agent's records after it (`TurnMark::Reply`).
                    unreplied: true,
                    records_each: false,
                });
                self.end_turn_calls();
            }
            TurnMark::Plan { turn } => {
                let current = self.current(turn);
                current.plan = true;
                current.unreplied = false;
            }
            TurnMark::PlanContent { turn, content } => {
                let current = self.current(turn);
                current.unreplied = false;
                current.plan = true;
                current.plan_content = Some(content.clone());
            }
            TurnMark::Tools(marks) => {
                // A step that is not the agent's own word (what a hook or
                // the program hands it) answers no prompt.
                if marks.iter().any(|mark| *mark != ToolTurnMark::WentOn) {
                    self.replied();
                }
                for mark in marks {
                    match mark {
                        ToolTurnMark::Asked { call, content } => {
                            if !self.ask(call, content, None) {
                                break;
                            }
                        }
                        ToolTurnMark::AskedAsync {
                            call,
                            questions,
                            content,
                        } => {
                            if !self.ask(call, content, Some((0..*questions).collect())) {
                                break;
                            }
                        }
                        ToolTurnMark::Called { call, key } => {
                            if !self.calls.iter().any(|seen| seen.call == *call) {
                                if self.calls.len() == CALL_LIMIT {
                                    self.calls.remove(0);
                                }
                                self.calls.push(SeenCall {
                                    call: call.clone(),
                                    key: key.clone(),
                                    answered: false,
                                    this_turn: true,
                                });
                            }
                        }
                        ToolTurnMark::Answered { call } => {
                            if let Some(seen) =
                                self.calls.iter_mut().find(|seen| seen.call == *call)
                            {
                                seen.answered = true;
                            }
                            if let Some(question) = self
                                .questions
                                .iter_mut()
                                .find(|known| known.call == *call && known.unreplied.is_none())
                            {
                                question.answered = true;
                                question.content = None;
                            }
                        }
                        ToolTurnMark::WentOn => {
                            self.unreadable = false;
                            self.question_capacity = false;
                            for question in self
                                .questions
                                .iter_mut()
                                .filter(|known| known.unreplied.is_none())
                            {
                                question.answered = true;
                                question.content = None;
                            }
                        }
                        ToolTurnMark::Stands { ended } => {
                            if let Some(turn) = &mut self.last {
                                turn.end = ended.map(|ended| match ended {
                                    TurnEnded::Completed => End::Completed,
                                    TurnEnded::Interrupted | TurnEnded::Unanswered => End::Aborted,
                                });
                            }
                        }
                        ToolTurnMark::Replied { call, question } => {
                            if let Some(known) = self
                                .questions
                                .iter_mut()
                                .find(|known| known.call == *call && known.unreplied.is_some())
                            {
                                let unreplied = known.unreplied.as_mut().expect("checked above");
                                unreplied.retain(|waiting| waiting != question);
                                if unreplied.is_empty() {
                                    known.answered = true;
                                    known.content = None;
                                }
                            }
                        }
                    }
                }
            }
            // An interrupted turn stays interrupted whichever record comes
            // last: Claude Code can write its turn's end after the
            // interruption of a tool call.
            TurnMark::Completed { turn } => self.complete(turn, None, own_ends),
            TurnMark::Refused { turn, refusal } => {
                self.complete(turn, Some(refusal.clone()), own_ends);
            }
            TurnMark::Aborted { turn } => {
                if self
                    .last
                    .as_ref()
                    .is_none_or(|last| turn.is_none() || last.id.is_none() || last.id == *turn)
                {
                    self.clear_questions();
                }
                self.current(turn).end = Some(End::Aborted);
            }
            TurnMark::Human => {
                self.wake_vanished = false;
                self.questions.clear();
                self.question_capacity = false;
                self.unreadable = false;
                match self.last.as_mut() {
                    Some(turn) if turn.end.is_some() => turn.answered = true,
                    Some(_) => {}
                    None => self.unstructured = true,
                }
            }
            TurnMark::HumanTurn | TurnMark::Prompt => {
                self.wake_vanished = false;
                self.questions.clear();
                self.question_capacity = false;
                self.unreadable = false;
                self.unstructured = false;
                self.last = Some(Turn {
                    id: None,
                    mode: Mode::Other,
                    plan: false,
                    plan_content: None,
                    end: None,
                    refused: None,
                    answered: false,
                    unreplied: *mark == TurnMark::Prompt,
                    records_each: *mark == TurnMark::Prompt,
                });
                self.end_turn_calls();
            }
            TurnMark::Reply => self.replied(),
            TurnMark::Interrupted => {
                self.clear_questions();
                if let Some(turn) = &mut self.last {
                    turn.end = Some(End::Aborted);
                }
            }
            TurnMark::Unreadable => {
                self.unreadable = true;
                // It may be the agent's word.
                if let Some(turn) = &mut self.last {
                    turn.unreplied = false;
                }
            }
            TurnMark::ContinuedElsewhere { session } => {
                self.continued_elsewhere = true;
                self.continued_in = Some(session.clone());
            }
            TurnMark::Wake(_) => unreachable!("wake marks are folded before the turn offset guard"),
        }
    }

    /// Opens a question call. The oldest answered call leaves to make room,
    /// so only calls that wait count against the bound; `false` when the
    /// bound is crossed anyway, which makes the turn unknown instead of
    /// dropping a waiting question.
    fn ask(
        &mut self,
        call: &str,
        content: &Option<UserTurnContent>,
        unreplied: Option<Vec<u32>>,
    ) -> bool {
        if self.questions.iter().any(|known| known.call == call) {
            return true;
        }
        if self.questions.len() == QUESTION_CALL_LIMIT
            && let Some(oldest) = self.questions.iter().position(|known| known.answered)
        {
            self.questions.remove(oldest);
        }
        if self.questions.len() == QUESTION_CALL_LIMIT || call.len() > NATIVE_ID_LIMIT_BYTES {
            self.question_capacity = true;
            self.questions.clear();
            return false;
        }
        self.questions.push(QuestionCall {
            call: call.to_owned(),
            content: content.clone(),
            answered: false,
            unreplied,
        });
        true
    }

    /// The agent wrote a record of the last turn, so a refusal before it did
    /// not end that turn: Claude Code goes on after some (14 of the 279
    /// refusals one Mac's sessions of 30 days hold, 2026-12-31).
    fn replied(&mut self) {
        if let Some(turn) = &mut self.last {
            turn.unreplied = false;
            if turn.refused.take().is_some() {
                turn.end = None;
            }
        }
    }

    /// The turn `turn` names ended with no one stopping it, refused by the
    /// provider when `refused` says so. The end Claude Code records after
    /// some refusals is that refused turn's, unless the agent began one by
    /// itself since (`own`).
    fn complete(&mut self, turn: &Option<String>, refused: Option<Refusal>, own: bool) {
        let current = self.current(turn);
        if current.end.is_none() || own {
            current.end = Some(End::Completed);
            current.answered = false;
        }
        if refused.is_some() || own {
            current.refused = refused;
        }
    }

    fn clear_questions(&mut self) {
        for question in &mut self.questions {
            question.answered = true;
            question.content = None;
        }
    }

    /// What the last turn leaves the operator to do; `None` when the records
    /// read do not settle it (a running turn whose mode was not plain, a
    /// finished plan whose turn's mode was not read or not known, a
    /// person's messages with no turn record at all, or an unreadable record
    /// since the turn started).
    pub fn waiting(&self) -> Option<Waiting> {
        if self.question_capacity || self.unreadable {
            return None;
        }
        if self.questions.iter().any(|question| !question.answered) {
            return Some(Waiting::Question);
        }
        if self.plan_hold.is_some() {
            return Some(Waiting::PlanApproval);
        }
        let Some(turn) = &self.last else {
            return (!self.unstructured).then_some(Waiting::Nothing);
        };
        // A turn that proposed no plan cannot end on the plan menu. One that
        // did waits when it ran in plan mode; in any other mode the records
        // are not the ones this rule was written for, so it is not known.
        match (turn.end, turn.mode) {
            (Some(_), _) if turn.answered => Some(Waiting::Nothing),
            (Some(End::Aborted), Mode::Plan | Mode::Other) => Some(Waiting::Nothing),
            (_, Mode::Other) | (Some(_), Mode::Unseen) if !turn.plan => Some(Waiting::Nothing),
            (Some(End::Completed), Mode::Plan) => Some(if turn.plan {
                Waiting::PlanApproval
            } else {
                Waiting::Nothing
            }),
            _ => None,
        }
    }

    /// The turn a mark names: the last one when the ids agree or the mark
    /// names none, otherwise a turn whose start was not read. That turn keeps
    /// a plan the last one left unanswered, so a record naming another turn
    /// never clears a wait it did not start a turn after.
    fn current(&mut self, id: &Option<String>) -> &mut Turn {
        let same = match (&self.last, id) {
            (Some(turn), Some(id)) => turn.id.as_ref().is_none_or(|known| known == id),
            (Some(_), None) => true,
            (None, _) => false,
        };
        if !same {
            let pending = self
                .last
                .as_ref()
                .is_some_and(|turn| turn.plan && !turn.answered);
            self.last = Some(Turn {
                id: id.clone(),
                mode: Mode::Unseen,
                plan: pending,
                plan_content: None,
                end: None,
                refused: None,
                answered: false,
                unreplied: false,
                records_each: false,
            });
        }
        self.last.as_mut().expect("a turn was just made")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> Option<String> {
        Some(value.to_owned())
    }

    fn folded(marks: &[TurnMark]) -> TurnTracker {
        let mut tracker = TurnTracker::default();
        for (offset, mark) in marks.iter().enumerate() {
            tracker.fold(offset as u64 * 10, mark);
        }
        tracker
    }

    /// A checkpoint saved before turns knew their calls reads as one that
    /// may hold a call (no `records_each`), and a call it kept is an earlier
    /// turn's (no `this_turn`).
    #[test]
    fn a_checkpoint_saved_before_turn_calls_were_kept_reads_as_unknown() {
        let saved = |records_each: bool| {
            let mut last = serde_json::json!({"mode": "other", "plan": false, "answered": false});
            if records_each {
                last["records_each"] = true.into();
            }
            serde_json::from_value::<TurnTracker>(serde_json::json!({
                "through": 10,
                "last": last,
                "calls": [{"call": "toolu_1", "key": "Bash:00aa", "answered": false}],
            }))
            .unwrap()
        };
        assert!(saved(false).holds_open_call());
        assert!(!saved(true).holds_open_call());
    }

    /// A command run twice is two calls with one key: the second one's
    /// dialog stays open while only the first has a result.
    #[test]
    fn a_key_is_answered_only_when_its_last_call_has_a_result() {
        let called = |call: &str| {
            TurnMark::Tools(vec![ToolTurnMark::Called {
                call: call.to_owned(),
                key: "Bash:00aa".to_owned(),
            }])
        };
        let answered = |call: &str| {
            TurnMark::Tools(vec![ToolTurnMark::Answered {
                call: call.to_owned(),
            }])
        };
        let first = [called("toolu_1"), answered("toolu_1"), called("toolu_2")];
        assert!(folded(&first).answered_calls().is_empty());

        let mut both = first.to_vec();
        both.push(answered("toolu_2"));
        let mut keys = folded(&both).answered_calls();
        keys.sort();
        assert_eq!(keys, ["Bash:", "Bash:00aa"]);
    }

    /// Claude Code can write a turn's end after the interruption of a tool
    /// call. Within one turn the interruption stands whichever is written
    /// last; the next turn, named or started by a prompt, ends on its own.
    #[test]
    fn an_interrupted_turn_stays_interrupted_whichever_end_is_written_last() {
        let started = |turn: &str| TurnMark::Started {
            turn: id(turn),
            mode: TurnMode::Other,
        };
        let named = |turn: &str| {
            (
                TurnMark::Completed { turn: id(turn) },
                TurnMark::Aborted { turn: id(turn) },
            )
        };
        let unnamed = (TurnMark::Completed { turn: None }, TurnMark::Interrupted);
        let (named_end, named_abort) = named("t1");
        let (next_end, _) = named("t2");
        let cases = [
            (
                vec![started("t1"), TurnMark::Reply],
                named_end,
                named_abort,
                vec![started("t2"), TurnMark::Reply],
                next_end,
            ),
            (
                vec![TurnMark::Prompt, TurnMark::Reply],
                unnamed.0.clone(),
                unnamed.1.clone(),
                vec![TurnMark::Prompt, TurnMark::Reply],
                unnamed.0.clone(),
            ),
        ];
        for (start, end, abort, next, next_end) in cases {
            for order in [[abort.clone(), end.clone()], [end.clone(), abort.clone()]] {
                let turn = [start.clone(), order.to_vec()].concat();
                assert_eq!(
                    folded(&turn).ended(),
                    Some(TurnEnded::Interrupted),
                    "{turn:?}"
                );
                let then = [turn, next.clone(), vec![next_end.clone()]].concat();
                assert_eq!(
                    folded(&then).ended(),
                    Some(TurnEnded::Completed),
                    "{then:?}"
                );
            }
        }
    }

    /// Claude Code moving the conversation to its background sessions (`/bg`
    /// or `←`) writes `continued-in` in the pane's session: the session went
    /// on elsewhere until a turn of its own starts here again, or a process
    /// takes it up again (`claude --resume` writes its `SessionStart` hook's
    /// record in this file, Claude Code 2.1.348, 2026-12-16), while a start
    /// before the move does not bring it back.
    #[test]
    fn a_session_continued_elsewhere_holds_until_a_turn_of_its_own_starts() {
        let record = serde_json::json!({"type": "continued-in", "sessionId": "c1",
            "continuedInSessionId": "b2"});
        let moved_to_b2 = TurnMark::ContinuedElsewhere {
            session: "b2".to_owned(),
        };
        assert_eq!(
            crate::turns::native::claude(&record).unwrap(),
            Some(moved_to_b2.clone())
        );
        let unnamed = serde_json::json!({"type": "continued-in", "continuedInSessionId": ""});
        assert_eq!(crate::turns::native::claude(&unnamed).unwrap(), None);
        let moved = vec![
            TurnMark::Prompt,
            TurnMark::Reply,
            TurnMark::Completed { turn: None },
            moved_to_b2,
        ];
        assert!(folded(&moved).continued_elsewhere());
        assert_eq!(folded(&moved).continued_in(), Some("b2"));
        assert!(!folded(&moved[..3]).continued_elsewhere());
        let back = [moved.clone(), vec![TurnMark::Prompt]].concat();
        assert!(!folded(&back).continued_elsewhere());
        assert_eq!(folded(&back).continued_in(), None);
        let boot = TurnMark::Wake(vec![WakeMark::Boot]);
        let resumed = [moved.clone(), vec![boot.clone()]].concat();
        assert!(!folded(&resumed).continued_elsewhere());
        let started_before = [vec![boot], moved.clone()].concat();
        assert!(folded(&started_before).continued_elsewhere());
        // A tracker saved before the session was kept learns it as a
        // restarted reader reads the last turn's records again.
        let mut saved = serde_json::to_value(folded(&moved)).unwrap();
        saved.as_object_mut().unwrap().remove("continued_in");
        let mut saved: TurnTracker = serde_json::from_value(saved).unwrap();
        assert!(saved.continued_elsewhere());
        assert_eq!(saved.continued_in(), None);
        for (offset, mark) in moved.iter().enumerate() {
            saved.fold(offset as u64 * 10, mark);
        }
        assert_eq!(saved, folded(&moved));
    }

    #[test]
    fn a_finished_plan_turn_waits_until_a_person_writes_or_a_turn_starts() {
        let plan = [
            TurnMark::Started {
                turn: id("t1"),
                mode: TurnMode::Plan,
            },
            TurnMark::Human,
            TurnMark::Plan { turn: id("t1") },
            TurnMark::Completed { turn: id("t1") },
        ];
        assert_eq!(folded(&plan).waiting(), Some(Waiting::PlanApproval));

        let mut answered = plan.to_vec();
        answered.push(TurnMark::Human);
        assert_eq!(folded(&answered).waiting(), Some(Waiting::Nothing));

        let mut next = plan.to_vec();
        next.push(TurnMark::Started {
            turn: id("t2"),
            mode: TurnMode::Other,
        });
        assert_eq!(folded(&next).waiting(), Some(Waiting::Nothing));
    }

    #[test]
    fn an_unreadable_record_is_unknown_until_a_turn_starts_or_a_person_writes() {
        let done = [
            TurnMark::Started {
                turn: id("t1"),
                mode: TurnMode::Other,
            },
            TurnMark::Completed { turn: id("t1") },
            TurnMark::Unreadable,
        ];
        assert_eq!(folded(&done).waiting(), None);
        for settles in [
            TurnMark::Started {
                turn: id("t2"),
                mode: TurnMode::Other,
            },
            TurnMark::Human,
            TurnMark::HumanTurn,
        ] {
            let mut next = done.to_vec();
            next.push(settles.clone());
            assert_eq!(
                folded(&next).waiting(),
                Some(Waiting::Nothing),
                "{settles:?}"
            );
        }
    }

    /// A question kept in the record its agent is still writing waits through
    /// every read of that record, and the same offset, whole, clears it.
    #[test]
    fn a_question_in_an_open_record_is_cleared_by_the_same_record_once_it_is_whole() {
        let asked = TurnMark::Tools(vec![ToolTurnMark::Asked {
            call: "call-1".into(),
            content: None,
        }]);
        let mut tracker = TurnTracker::default();
        tracker.fold(0, &TurnMark::HumanTurn);
        tracker.fold_open(1, &asked);
        tracker.fold_open(1, &asked);
        assert_eq!(tracker.waiting(), Some(Waiting::Question));
        let answered = TurnMark::Tools(vec![ToolTurnMark::Answered {
            call: "call-1".into(),
        }]);
        tracker.fold(1, &answered);
        assert_eq!(tracker.waiting(), Some(Waiting::Nothing));
        tracker.fold_open(1, &asked);
        assert_eq!(tracker.waiting(), Some(Waiting::Nothing));
    }

    #[test]
    fn a_plan_whose_turn_start_was_not_read_is_unknown() {
        let mut tracker = TurnTracker::default();
        tracker.fold(0, &TurnMark::Plan { turn: id("t1") });
        tracker.fold(10, &TurnMark::Completed { turn: id("t1") });
        assert_eq!(tracker.waiting(), None);
    }

    #[test]
    fn a_mark_already_folded_is_not_folded_again() {
        let mut tracker = folded(&[
            TurnMark::Started {
                turn: id("t1"),
                mode: TurnMode::Plan,
            },
            TurnMark::Plan { turn: id("t1") },
            TurnMark::Completed { turn: id("t1") },
        ]);
        // A reader resuming at an earlier anchor sees the person's message
        // that opened the turn again; it does not answer the plan.
        tracker.fold(5, &TurnMark::Human);
        assert_eq!(tracker.waiting(), Some(Waiting::PlanApproval));
    }

    #[test]
    fn records_the_tracker_does_not_know_never_read_as_nothing_waiting() {
        // A start whose mode is missing or unknown, then a proposed plan.
        let unknown_mode = folded(&[
            TurnMark::Started {
                turn: id("t1"),
                mode: TurnMode::Unknown,
            },
            TurnMark::Plan { turn: id("t1") },
            TurnMark::Completed { turn: id("t1") },
        ]);
        assert_eq!(unknown_mode.waiting(), None);
        // A plan proposed in a turn whose mode says it runs none.
        let plan_in_other = folded(&[
            TurnMark::Started {
                turn: id("t1"),
                mode: TurnMode::Other,
            },
            TurnMark::Plan { turn: id("t1") },
        ]);
        assert_eq!(plan_in_other.waiting(), None);
        let mut ended = plan_in_other.clone();
        ended.fold(100, &TurnMark::Completed { turn: id("t1") });
        assert_eq!(ended.waiting(), None);
        // A person's messages with no turn record read at all.
        assert_eq!(folded(&[TurnMark::Human]).waiting(), None);
        assert_eq!(folded(&[]).waiting(), Some(Waiting::Nothing));
        // A record naming another turn, with no start read, after a wait.
        for stray in [
            TurnMark::Completed { turn: id("t2") },
            TurnMark::Aborted { turn: id("t2") },
        ] {
            let mut tracker = folded(&[
                TurnMark::Started {
                    turn: id("t1"),
                    mode: TurnMode::Plan,
                },
                TurnMark::Plan { turn: id("t1") },
                TurnMark::Completed { turn: id("t1") },
            ]);
            tracker.fold(100, &stray);
            assert_eq!(tracker.waiting(), None, "{stray:?}");
        }
    }
    fn wake(marks: &[WakeMark]) -> TurnTracker {
        let mut tracker = TurnTracker::default();
        tracker.fold(0, &TurnMark::Wake(marks.to_vec()));
        tracker
    }

    fn started(id: &str) -> WakeMark {
        WakeMark::Started {
            id: id.into(),
            expires_at_unix_ms: None,
            subagent: false,
        }
    }

    fn answered(call: &str, read: bool) -> WakeMark {
        WakeMark::Answered {
            call: call.into(),
            read,
        }
    }

    #[test]
    fn the_read_that_proves_the_tasks_alive_says_which_are_subagents() {
        let subagent = WakeMark::Started {
            id: "a1".into(),
            expires_at_unix_ms: None,
            subagent: true,
        };
        let tracker = wake(&[WakeMark::Boot, started("bg1"), subagent.clone()]);
        assert_eq!(
            (tracker.wake_expiries().len(), tracker.wake_subagents()),
            (2, 1)
        );
        let ended = wake(&[
            WakeMark::Boot,
            started("bg1"),
            subagent,
            WakeMark::Ended { id: "a1".into() },
        ]);
        assert_eq!(
            (ended.wake_expiries().len(), ended.wake_subagents()),
            (1, 0)
        );
        // A tracker that saved its devices before subagents were told apart
        // reads each of them as a task of its own.
        let saved: WakeDevice = serde_json::from_str(r#"{"id":"bg1"}"#).unwrap();
        assert!(!saved.subagent);
    }

    #[test]
    fn a_result_nobody_can_read_loses_the_devices_only_of_a_call_that_can_move_work() {
        let call = |call: &str| WakeMark::Call { call: call.into() };
        let lost = |marks: &[WakeMark]| {
            let mut all = vec![WakeMark::Boot, started("bg1")];
            all.extend_from_slice(marks);
            wake(&all).wake_loss()
        };
        let unreadable = |call: &str| answered(call, false);
        assert_eq!(lost(&[call("c1"), unreadable("c1")]), Some(WakeLoss::Lost));
        // A result of a call this reader never marked answers nothing it
        // tracks, and a readable result of one that did loses nothing.
        assert_eq!(lost(&[unreadable("c2")]), None);
        assert_eq!(lost(&[call("c1"), answered("c1", true)]), None);
        // Answered once: the same call is not open for a second result.
        assert_eq!(
            lost(&[call("c1"), unreadable("c1"), unreadable("c1")]),
            Some(WakeLoss::Lost)
        );
        // A call before the process began, or after devices were lost, is not
        // waited for: there is none to lose.
        let mut early = vec![call("c0")];
        early.extend([WakeMark::Boot, unreadable("c0")]);
        assert_eq!(wake(&early).wake_loss(), None);
    }

    #[test]
    fn open_calls_are_kept_across_a_save_and_bounded() {
        let mut tracker = wake(&[
            WakeMark::Boot,
            started("bg1"),
            WakeMark::Call { call: "c1".into() },
        ]);
        let saved = serde_json::to_string(&tracker).unwrap();
        let mut restored: TurnTracker = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored, tracker);
        restored.fold(10, &TurnMark::Wake(vec![answered("c1", false)]));
        assert_eq!(restored.wake_loss(), Some(WakeLoss::Lost));

        let calls: Vec<_> = (0..=WAKE_DEVICE_LIMIT)
            .map(|index| WakeMark::Call {
                call: format!("c{index}"),
            })
            .collect();
        tracker.fold(10, &TurnMark::Wake(calls));
        assert_eq!(tracker.wake_loss(), Some(WakeLoss::Capacity));
    }

    /// Devices and the calls waiting for a result share one limit, so what is
    /// kept stays under it whichever of the two fills it.
    #[test]
    fn devices_and_open_calls_share_one_limit() {
        let calls = |count: usize| {
            (0..count).map(|index| WakeMark::Call {
                call: format!("c{index}"),
            })
        };
        let devices = |count: usize| (0..count).map(|index| started(&format!("bg{index}")));
        let loss = |marks: Vec<WakeMark>| {
            let mut all = vec![WakeMark::Boot];
            all.extend(marks);
            wake(&all).wake_loss()
        };
        let half = WAKE_DEVICE_LIMIT / 2;
        // Exactly the limit between them is kept, one more is not, in either order.
        assert_eq!(
            loss(
                calls(half)
                    .chain(devices(WAKE_DEVICE_LIMIT - half))
                    .collect()
            ),
            None
        );
        assert_eq!(
            loss(
                devices(WAKE_DEVICE_LIMIT - half)
                    .chain(calls(half))
                    .collect()
            ),
            None
        );
        assert_eq!(
            loss(calls(20).chain(devices(13)).collect()),
            Some(WakeLoss::Capacity)
        );
        assert_eq!(
            loss(devices(13).chain(calls(20)).collect()),
            Some(WakeLoss::Capacity)
        );
        // A result frees its call's place before the start it carries takes one.
        let mut all: Vec<_> = devices(WAKE_DEVICE_LIMIT - 1).collect();
        all.push(WakeMark::Call { call: "c".into() });
        all.push(answered("c", true));
        all.push(started("last"));
        assert_eq!(loss(all), None);
    }

    /// agy's records of a turn that ended and one its own task woke it for:
    /// how the session's last turn stands after each read, and whether a line
    /// was laid before words of that read, as `label_transcript::read` lays
    /// it.
    #[test]
    fn a_turn_agy_woke_for_is_its_own_however_its_records_are_read() {
        let step = |status: &str, kind: &str, source: &str, calls: &[&str]| {
            let calls: Vec<_> = calls
                .iter()
                .map(|name| serde_json::json!({"name": name}))
                .collect();
            serde_json::json!({"step_index": 1, "source": source, "type": kind,
                "status": status, "content": "words", "tool_calls": calls})
        };
        let prompt = step("DONE", "USER_INPUT", "USER_EXPLICIT", &[]);
        let answer = step("DONE", "PLANNER_RESPONSE", "MODEL", &[]);
        let calls = step("DONE", "PLANNER_RESPONSE", "MODEL", &["run_command"]);
        let woke = step("DONE", "SYSTEM_MESSAGE", "SYSTEM", &[]);
        let cut = step("CANCELED", "GENERIC", "MODEL", &[]);
        let read = |tracker: &mut TurnTracker, records: &[&serde_json::Value]| {
            let mut own = OwnTurns::after(Some(tracker));
            let mut line = false;
            for record in records {
                if **record == prompt {
                    own.message();
                } else if **record == answer {
                    line |= own.words();
                }
                let mark = crate::antigravity::turn(record).unwrap().unwrap();
                own.mark(&mark);
                let at = tracker.through;
                tracker.fold(at, &mark);
            }
            tracker.set_own_turn(own, false);
            (tracker.ended(), line)
        };
        let ended = Some(TurnEnded::Completed);
        let stopped = Some(TurnEnded::Interrupted);
        let unanswered = Some(TurnEnded::Unanswered);
        for (reads, expected) in [
            (
                // It called a tool and said nothing in the read between.
                vec![vec![&prompt, &answer], vec![&woke, &calls], vec![&answer]],
                vec![(ended, false), (None, false), (ended, true)],
            ),
            (
                vec![vec![&prompt, &answer, &woke, &calls, &answer]],
                vec![(ended, true)],
            ),
            (
                vec![vec![&prompt, &answer], vec![&woke, &calls], vec![&cut]],
                vec![(ended, false), (None, false), (stopped, false)],
            ),
            (
                vec![vec![&prompt, &answer], vec![&woke, &answer], vec![&prompt]],
                vec![(ended, false), (ended, true), (unanswered, false)],
            ),
        ] {
            let mut tracker = TurnTracker::default();
            let seen: Vec<_> = reads
                .iter()
                .map(|records| read(&mut tracker, records))
                .collect();
            assert_eq!(seen, expected);
        }
    }

    /// A refusal ends a turn, so what the agent does after it with no message
    /// between is a turn of its own, and ends as that one does.
    #[test]
    fn a_turn_woken_after_a_refusal_is_its_own() {
        let refusal = |line: &str| Refusal::claude("server_error", line);
        let refused = |line: &str| TurnMark::Refused {
            turn: None,
            refusal: refusal(line),
        };
        let mut own = OwnTurns::after(None);
        own.message();
        own.mark(&TurnMark::Prompt);
        own.mark(&refused("API Error: 500"));
        assert!(own.words(), "its first words after the refusal");

        let ended = TurnMark::Completed { turn: None };
        for (end, expected) in [
            (&ended, None),
            (&refused("API Error: 529"), Some("API Error: 529")),
        ] {
            let mut tracker = TurnTracker::default();
            for mark in [
                &TurnMark::Prompt,
                &refused("API Error: 500"),
                &TurnMark::Reply,
                end,
            ] {
                tracker.fold(tracker.through, mark);
            }
            assert_eq!(tracker.ended(), Some(TurnEnded::Completed));
            let line = tracker.refusal().map(|refusal| refusal.line.as_str());
            assert_eq!(line, expected);
        }
    }
}
