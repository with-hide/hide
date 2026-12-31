//! What one analysis is asked and when a pane owes one.
//!
//! The context carries the operator's requests only (PRD overview-request-view
//! D-09): the first three and last eight or, once a goal exists, the new ones
//! and the latest exchange; each section is masked and cut on its own so the
//! requests survive a long exchange, within 4000 characters. A turn
//! costs at most two requests, one at its start and one at its end, and one
//! more only when the end's timed out (D-33); a `goal_update: keep` answer
//! keeps the goal verbatim.

#[cfg(test)]
use schemars::JsonSchema;
use std::collections::VecDeque;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::LazyLock;
use std::time::Duration;

use hide_ai::AiError;
use hide_session::label_transcript::{LabelEvent, LabelEventKind};
use regex::Regex;

/// Upper bound on the analysis context. This also guards against one
/// enormous turn while the initial or rolling sections are being assembled.
pub(crate) const MAX_ANALYSIS_CONTEXT_CHARS: usize = 4_000;
/// The assigned work's evidence survives terse follow-ups, without growing
/// the request or persisting an unbounded conversation.
pub(crate) const MAX_GOAL_EVIDENCE_CHARS: usize = 800;
/// How much of a long turn's head the turn-end context keeps beside the
/// tail it always keeps (PRD hide-ai-suggestions D-56): the request and the
/// work that began it, so a turn longer than the bound is read at both ends
/// and the tail the end is judged from stays what it was.
pub(crate) const TURN_HEAD_CHARS: usize = 1_000;
/// The shortest goal that names a result rather than a word.
pub(crate) const MIN_GOAL_CHARS: usize = 8;

/// How long a goal and a `line` may be in the language they are written in
/// (PRD ai-output-language D-08): a character of Korean, Chinese or Japanese
/// says about what two of English do. Every surface draws a line in one
/// line; the prompt asks for these lengths and the parser cuts whatever
/// came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LabelLimits {
    pub(crate) goal: usize,
    pub(crate) line: usize,
}

impl LabelLimits {
    pub(crate) fn of(language: hide_ai::OutputLanguage) -> Self {
        use hide_ai::OutputLanguage::*;
        match language {
            English => Self { goal: 60, line: 80 },
            Korean | SimplifiedChinese | Japanese => Self { goal: 30, line: 40 },
        }
    }
}
/// The initial view includes a small head and a bounded tail of human turns.
pub(crate) const INITIAL_FIRST_USER_TURNS: usize = 3;
/// How many of the session's latest human turns feed the initial task
/// context; unbounded, a long session would grow every request.
pub(crate) const MAX_USER_REQUEST_TURNS: usize = 8;
/// The most events a pane keeps between reads besides the human turns the
/// context needs.
const MAX_RETAINED_EVENTS: usize = 512;
/// How long a pane waits before asking again after the provider layer said
/// no provider can answer now (not logged in, usage limit, none connected).
/// Without it the exhausted state was rediscovered on every event, which
/// once wrote 42828 identical lines in a day.
pub(crate) const PROVIDER_RECOVERY_INTERVAL: Duration = Duration::from_secs(600);

/// One provider verdict, already judged usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Analysis {
    /// What the session is to have made when it ends (D-38), absent until
    /// the operator has asked for work.
    pub(crate) goal: Option<String>,
    pub(crate) goal_update: GoalUpdate,
    /// The summaries of the requests the context listed as unsummarized,
    /// by their ids (PRD session-record-goal-flow D-06).
    pub(crate) requests: Vec<RequestLine>,
    /// This turn's work while it runs, its result once over, or what the
    /// operator is to answer or do when it ended on a question.
    pub(crate) line: String,
    pub(crate) end: LabelEnd,
    /// At a turn's end, its work as the judgment answered it; the worker
    /// checks its questions against the turn's answer before the ledger
    /// keeps it.
    pub(crate) work: Option<super::context_label::JudgedWork>,
    /// With a `replace`, the result of the flow it closes in one line
    /// (PRD session-record-fact-status D-02): the record shows it in place
    /// of that flow's last stopped turn.
    pub(crate) closed_result: Option<String>,
    /// At a turn's end, the points where the agent lost time although
    /// nothing stayed failed (PRD hide-ai-suggestions D-54, D-55); none at
    /// its start.
    pub(crate) improvements: Vec<Improvement>,
    /// The items of the answer's improvements that were not one or came
    /// past the bound, for the diagnostic log.
    pub(crate) improvements_dropped: usize,
}

/// A point a turn's end says a document, rule or setting would have spared
/// the agent, in the operator's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Improvement {
    pub(crate) kind: crate::suggestions::ledger::ImprovementKind,
    pub(crate) text: String,
}

/// One request's summary as a provider gave it, keyed by the id the
/// context gave the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequestLine {
    pub(crate) id: String,
    pub(crate) summary: String,
    /// The question the request answers, when it is a reply.
    pub(crate) answers: Option<String>,
}

/// A request owed a summary, as the context lists it: the id the answer
/// keys its summary by, its words and the end of the agent message before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwedLine {
    pub(crate) id: String,
    pub(crate) text: String,
    pub(crate) before: Option<String>,
}

/// A clearer name for the same assignment is distinct from a new assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum GoalUpdate {
    Keep,
    Refine,
    Replace,
}

/// How the turn stands by the agent's last word (D-08). Only a question, a
/// block, an unfinished turn and a wait on something other than a pull
/// request move a row's verb; the rest come from the engine and GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum LabelEnd {
    Working,
    /// The agent asks the operator something specific.
    Question,
    /// It stopped before the request was done and named the cause (a full
    /// disk, a login that lapsed, a failing tool). This is the label's word;
    /// the engine's `blocked` lifecycle is an approval prompt and is another thing.
    Blocked,
    /// The agent reported the request finished.
    Done,
    /// It waits on something other than a pull request: a build, another
    /// agent.
    Waiting,
    /// It stopped before the request was done, without asking.
    Unfinished,
    /// The agent's provider refused the turn: a usage limit or an API error
    /// (PRD session-record-goal-flow D-10). The record skips such a turn for
    /// its top state and shows its line as a badge; a row draws it as blocked.
    Limited,
}

/// Why one analysis produced no verdict.
#[derive(Debug)]
pub(crate) enum AnalysisFailure {
    /// The provider layer gave up after its own retries, or none answers.
    Provider(AiError),
    /// A well-formed answer whose content the feature refuses.
    Invalid(String),
    /// The analysis thread itself failed; a bug, reported rather than lost.
    Worker(String),
    /// The daemon is stopping and cancelled the request. Nothing is
    /// recorded, so the next process asks again.
    Stopped,
}

impl AnalysisFailure {
    /// A wait means the same context can succeed once the environment
    /// changes (a login, a usage window). `None` is a failure the input
    /// settles, and the turn is parked with it rather than asked again.
    pub(crate) fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::Provider(AiError::UsageLimited { retry_after }) => {
                Some(retry_after.unwrap_or(PROVIDER_RECOVERY_INTERVAL))
            }
            Self::Provider(
                AiError::NotAuthenticated
                | AiError::NoProvider(_)
                | AiError::ProviderUnavailable(_)
                | AiError::OverBudget { .. }
                // Hide AI turned off between the check and the request: the
                // turn waits for it to be turned on instead of being parked.
                | AiError::Disabled,
            ) => Some(PROVIDER_RECOVERY_INTERVAL),
            Self::Provider(_) | Self::Invalid(_) | Self::Worker(_) | Self::Stopped => None,
        }
    }

    /// A provider that ran out of time may answer the same context when
    /// asked again; a turn's end gets that one more request (D-33).
    pub(crate) fn timed_out(&self) -> bool {
        matches!(self, Self::Provider(AiError::Timeout))
    }

    /// A class for the diagnostic log: an error class or a reason code,
    /// never provider output.
    pub(crate) fn detail(&self) -> String {
        match self {
            Self::Provider(error) => error.to_string(),
            Self::Invalid(reason) | Self::Worker(reason) => reason.clone(),
            Self::Stopped => "stopped".to_owned(),
        }
    }
}

/// Cut a goal or a line to `max` characters without splitting a word, ending
/// in `…` when cut; a head shorter than half of `max` (a language written
/// with few spaces) is cut on a character instead.
pub(crate) fn truncate_phrase(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let budget: String = text.chars().take(max - 1).collect();
    let head = budget
        .rsplit_once(char::is_whitespace)
        .map(|(head, _)| head)
        .filter(|head| head.chars().count() * 2 >= max)
        .unwrap_or(&budget);
    format!("{}…", head.trim_end())
}

pub(crate) fn normalize_goal(raw: &str, max: usize) -> Option<String> {
    let candidate = raw
        .rsplit("</think>")
        .next()
        .unwrap_or(raw)
        .trim()
        .trim_matches(|character| matches!(character, '`' | '*' | '"' | '#'))
        .trim();
    if candidate.chars().count() < MIN_GOAL_CHARS || candidate.chars().any(char::is_control) {
        return None;
    }
    Some(truncate_phrase(candidate, max))
}

/// Normalize a one-line non-title field without silently accepting a
/// multiline answer. An empty `line` is valid when the boundary has nothing
/// more to say.
pub(crate) fn normalize_text_field(raw: &str, allow_empty: bool) -> Option<String> {
    let candidate = raw.trim();
    if (!allow_empty && candidate.is_empty()) || candidate.chars().any(char::is_control) {
        return None;
    }
    Some(candidate.to_owned())
}

static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)sk-[a-z0-9_-]{8,}|(?:api[_-]?key|token|password|secret)\s*[=:]\s*[^\s,;]+")
        .expect("valid secret expression")
});
static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b").expect("valid email expression")
});
static HOME_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    // Account names are private; the remaining folders and file name identify
    // a delegated task. Consume a quoted path through its matching quote so
    // another quote in the account or a home-looking tail cannot split it.
    // An unquoted Windows account with spaces must end
    // at a separator without trailing whitespace or invalid name characters,
    // so a bare home cannot consume prose through a later path's separator.
    // A path component cannot start another home prefix.
    let root = r"(?:(?:/Users|/home)/|(?i:[a-z]:[\\/]Users[\\/]))";
    let quoted = [
        ('"', "double_root"),
        ('\'', "single_root"),
        ('`', "backtick_root"),
    ]
    .map(|(quote, name)| format!(r"{quote}(?i:file:///?)?(?P<{name}>{root})[^{quote}\r\n]*{quote}"))
    .join("|");
    Regex::new(&format!(
        r#"(?x)
        (?P<quoted>{quoted})
        |
        (?P<boundary>(?:^|[^\w./\\~])(?i:file:///?)?)
        (?P<home>
            (?:/Users|/home)/[^/\\\s"]+/?
            |
            (?i:[a-z]:[\\/]Users[\\/])
            (?:
                [^\\/\s"<>:*?|](?:[^\\/\x00-\x1f"<>:*?|]*[^\\/\s"<>:*?|])?[\\/]
                |[^\\/\s"]+
            )
        )"#,
    ))
    .expect("valid home prefix expression")
});

fn conversation(events: &[LabelEvent]) -> Vec<&LabelEvent> {
    events
        .iter()
        .filter(|event| {
            matches!(
                event.kind,
                LabelEventKind::Human | LabelEventKind::Assistant
            )
        })
        .collect()
}

fn render(events: &[&LabelEvent]) -> String {
    events
        .iter()
        .map(|event| format!("{}: {}", event.kind.role(), event.text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The exchange a context ends with: its text, and the part of it from the
/// turn's own request on, whose head a long turn keeps (D-56).
struct Exchange {
    text: String,
    turn: String,
}

fn latest_exchange(events: &[LabelEvent]) -> Exchange {
    let conversation = conversation(events);
    if conversation.is_empty() {
        return Exchange {
            text: String::new(),
            turn: String::new(),
        };
    }
    let last = conversation
        .iter()
        .rposition(|event| event.kind == LabelEventKind::Human)
        .unwrap_or(0);
    let start = conversation[..last]
        .iter()
        .rposition(|event| event.kind == LabelEventKind::Human)
        .unwrap_or(last);
    Exchange {
        text: render(&conversation[start..]),
        turn: render(&conversation[last..]),
    }
}

/// The turn from its human message on, after the agent message that
/// message replied to (D-07): a short answer means nothing without it.
fn latest_turn_exchange(events: &[LabelEvent]) -> Exchange {
    let conversation = conversation(events);
    let Some(last) = conversation
        .iter()
        .rposition(|event| event.kind == LabelEventKind::Human)
    else {
        return Exchange {
            text: String::new(),
            turn: String::new(),
        };
    };
    let start = match last.checked_sub(1) {
        Some(before) if conversation[before].kind == LabelEventKind::Assistant => before,
        _ => last,
    };
    Exchange {
        text: render(&conversation[start..]),
        turn: render(&conversation[last..]),
    }
}

/// The longest end of the agent message before an owed request that the
/// context carries, in characters.
const BEFORE_CHARS: usize = 300;

/// The agent message right before the human message at `offset`, its last
/// [`BEFORE_CHARS`] characters, when the retained events still hold it.
pub(crate) fn message_before(events: &[LabelEvent], offset: u64) -> Option<String> {
    let at = events.iter().position(|event| event.offset == offset)?;
    events[..at]
        .iter()
        .rev()
        .find(|event| {
            matches!(
                event.kind,
                LabelEventKind::Human | LabelEventKind::Assistant
            )
        })
        .filter(|event| event.kind == LabelEventKind::Assistant && !event.text.trim().is_empty())
        .map(|event| tail(&event.text, BEFORE_CHARS))
}

/// The owed requests as one section's body, each with its id and the end of
/// the message before it, the room split evenly among them so the last is
/// never cut out (B34).
fn owed_section(owed: &[OwedLine], room: usize) -> String {
    if owed.is_empty() {
        return "<none/>".to_owned();
    }
    let each = room / owed.len();
    owed.iter()
        .map(|line| {
            let id = format!("[{}]", line.id);
            let before = line.before.as_deref().map(|before| {
                format!(
                    "\nbefore: assistant: {}",
                    tail(&mask(&strip_code_fences(before)), each * 2 / 5)
                )
            });
            let spent = chars(&id) + before.as_deref().map_or(0, chars) + 8;
            format!(
                "{id}{}\nuser: {}",
                before.unwrap_or_default(),
                head(
                    &mask(&strip_code_fences(&line.text)),
                    each.saturating_sub(spent)
                )
            )
        })
        .collect::<Vec<_>>()
        .join("\n---\n")
}

/// The operator's first three and last eight requests with an explicit
/// omission marker, joined, or `None` when there is none.
fn initial_operator_requests(
    events: &[LabelEvent],
    operator: &dyn Fn(&LabelEvent) -> bool,
) -> Option<String> {
    let requests = events
        .iter()
        .filter(|event| event.kind == LabelEventKind::Human && operator(event))
        .collect::<Vec<_>>();
    if requests.is_empty() {
        return None;
    }
    let recent_start = requests.len().saturating_sub(MAX_USER_REQUEST_TURNS);
    let first_count = requests.len().min(INITIAL_FIRST_USER_TURNS);
    let omitted = recent_start.saturating_sub(first_count);
    let mut lines = requests[..first_count]
        .iter()
        .map(|event| format!("user: {}", event.text))
        .collect::<Vec<_>>();
    lines.push(format!("<omitted-requests>{omitted}</omitted-requests>"));
    lines.extend(
        requests[recent_start..]
            .iter()
            .skip(first_count.saturating_sub(recent_start))
            .map(|event| format!("user: {}", event.text)),
    );
    Some(lines.join("\n---\n"))
}

/// The initial text handed to the provider: the first three and last eight
/// of the operator's requests (`operator` says which person's messages are)
/// with an explicit omission marker, and the latest exchange, of which a
/// long turn also keeps its first `turn_head` characters.
pub(crate) fn analysis_context(
    events: &[LabelEvent],
    operator: &dyn Fn(&LabelEvent) -> bool,
    owed: &[OwedLine],
    turn_head: usize,
) -> String {
    let Some(requests) = initial_operator_requests(events, operator) else {
        return String::new();
    };
    let half = MAX_REQUEST_SECTION_CHARS / 2;
    let initial = format!(
        "<initial-operator-requests>\n{}\n</initial-operator-requests>",
        head(&mask(&strip_code_fences(&requests)), half)
    );
    bounded_context(
        &format!("{initial}\n<unsummarized-requests>\n"),
        &owed_section(
            owed,
            MAX_REQUEST_SECTION_CHARS.saturating_sub(chars(&initial) + 60),
        ),
        "\n</unsummarized-requests>",
        &latest_exchange(events),
        turn_head,
    )
}

/// The rolling text for a goal that already exists: the requests still
/// owed a summary, and the latest exchange for the line and the end, of
/// which a long turn also keeps its first `turn_head` characters.
pub(crate) fn rolling_analysis_context(
    previous_goal: &str,
    goal_evidence: &str,
    owed: &[OwedLine],
    events: &[LabelEvent],
    turn_head: usize,
) -> String {
    let open = format!(
        "<previous-goal>{}</previous-goal>\n<goal-evidence>{}</goal-evidence>\n<unsummarized-requests>\n",
        // A goal stored by an earlier build is not bounded by this one's
        // limits; it may not crowd the new requests out.
        head(
            &mask(&strip_code_fences(previous_goal)),
            MAX_REQUEST_SECTION_CHARS / 4
        ),
        head(goal_evidence, MAX_GOAL_EVIDENCE_CHARS),
    );
    const CLOSE: &str = "\n</unsummarized-requests>";
    bounded_context(
        &open,
        &owed_section(
            owed,
            MAX_REQUEST_SECTION_CHARS.saturating_sub(chars(&open) + chars(CLOSE)),
        ),
        CLOSE,
        &latest_turn_exchange(events),
        turn_head,
    )
}

/// Attributed requests establish work; the first three replies can clarify a
/// path-only assignment without a later sub-task replacing its subject. Mask
/// before retaining either; device records never save this text to disk.
pub(crate) fn goal_evidence(
    events: &[LabelEvent],
    operator: &dyn Fn(&LabelEvent) -> bool,
) -> Option<String> {
    let requests = initial_operator_requests(events, operator)?;
    let first = events
        .iter()
        .position(|event| event.kind == LabelEventKind::Human && operator(event))?;
    let replies = events[first + 1..]
        .iter()
        .take_while(|event| event.kind != LabelEventKind::Human)
        .filter(|event| event.kind == LabelEventKind::Assistant && event.sender.is_none())
        .take(3)
        .map(|event| format!("assistant: {}", event.text))
        .collect::<Vec<_>>()
        .join("\n");
    if replies.is_empty() {
        return Some(head(
            &mask(&strip_code_fences(&requests)),
            MAX_GOAL_EVIDENCE_CHARS,
        ));
    }
    const OPEN: &str = "\n<assignment-replies>\n";
    const CLOSE: &str = "\n</assignment-replies>";
    let request_room = MAX_GOAL_EVIDENCE_CHARS / 2;
    Some(format!(
        "{}{}{}{}",
        head(&mask(&strip_code_fences(&requests)), request_room),
        OPEN,
        head(
            &mask(&strip_code_fences(&replies)),
            MAX_GOAL_EVIDENCE_CHARS - request_room - chars(OPEN) - chars(CLOSE)
        ),
        CLOSE,
    ))
}

/// The share of [`MAX_ANALYSIS_CONTEXT_CHARS`] the requests section may take,
/// tags included (PRD label-goal-command-context D-09).
const MAX_REQUEST_SECTION_CHARS: usize = MAX_ANALYSIS_CONTEXT_CHARS / 2;
/// Where a section was cut.
const CUT_MARK: char = '…';

/// The requests section, then the latest exchange, each masked on its own
/// and cut on its own (D-08): the requests keep their head within
/// [`MAX_REQUEST_SECTION_CHARS`], so the first request always stays, and the
/// exchange keeps its tail in whatever the whole bound leaves. Cutting the
/// joined text instead dropped the requests whenever the exchange was long,
/// as Codex's 6,400-character goal reminder made it. A turn the tail does not
/// hold from its request on also keeps its head ([`turn_head`]), on top of
/// the bound, so the tail is the same whether or not it is asked.
fn bounded_context(
    open: &str,
    requests: &str,
    close: &str,
    exchange: &Exchange,
    turn_head_room: usize,
) -> String {
    let requests = format!(
        "{open}{}{close}",
        head(
            &mask(&strip_code_fences(requests)),
            MAX_REQUEST_SECTION_CHARS.saturating_sub(chars(open) + chars(close)),
        )
    );
    const EXCHANGE_OPEN: &str = "\n<latest-exchange>\n";
    const EXCHANGE_CLOSE: &str = "\n</latest-exchange>";
    let room = MAX_ANALYSIS_CONTEXT_CHARS
        .saturating_sub(chars(&requests) + chars(EXCHANGE_OPEN) + chars(EXCHANGE_CLOSE));
    format!(
        "{requests}{EXCHANGE_OPEN}{}{}{EXCHANGE_CLOSE}",
        turn_head(&exchange.turn, room, turn_head_room),
        tail(&mask(&strip_code_fences(&exchange.text)), room)
    )
}

/// The head of a turn longer than the exchange's tail room, at most `room`
/// characters, and a line saying how many characters between it and the
/// tail were cut; empty when the tail holds the turn whole.
fn turn_head(turn: &str, tail_room: usize, room: usize) -> String {
    if room == 0 {
        return String::new();
    }
    let turn = mask(&strip_code_fences(turn));
    let left_out = chars(&turn).saturating_sub(tail_room);
    if left_out == 0 {
        return String::new();
    }
    let kept = turn.chars().take(room.min(left_out)).collect::<String>();
    let cut = left_out - chars(&kept);
    if cut == 0 {
        return format!("{kept}\n");
    }
    format!("{kept}\n[… {cut} characters cut …]\n")
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

/// The first `max` characters of `text`, the last of them [`CUT_MARK`] when
/// any were left out.
fn head(text: &str, max: usize) -> String {
    if chars(text) <= max {
        return text.to_owned();
    }
    if max == 0 {
        return String::new();
    }
    let mut kept = text.chars().take(max.saturating_sub(1)).collect::<String>();
    kept.push(CUT_MARK);
    kept
}

/// The last `max` characters of `text`, the first of them [`CUT_MARK`] when
/// any were left out.
fn tail(text: &str, max: usize) -> String {
    if chars(text) <= max {
        return text.to_owned();
    }
    if max <= 1 {
        return head(&CUT_MARK.to_string(), max);
    }
    let start = text
        .char_indices()
        .rev()
        .nth(max.saturating_sub(2))
        .map_or(0, |(index, _)| index);
    format!("{CUT_MARK}{}", &text[start..])
}

/// Which of a turn's two boundaries an analysis is answering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnalysisPhase {
    /// The user has just spoken; naming the task here is what lets a
    /// working pane say what it is working on.
    TurnStart,
    /// The agent has answered and stopped; whether it waits on the user can
    /// only be judged once its last word is in.
    TurnEnd,
}

impl AnalysisPhase {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::TurnStart => "start",
            Self::TurnEnd => "end",
        }
    }
}

fn hash_event(event: &LabelEvent) -> u64 {
    let mut hasher = DefaultHasher::new();
    event.at_unix_ms.hash(&mut hasher);
    event.text.hash(&mut hasher);
    hasher.finish()
}

/// Identity of the turn a transcript is in, taken from the user's own last
/// message, its time and its words: fixed for the whole turn and changing
/// exactly once, at the boundary, even when the new message repeats the last
/// one word for word. Hashing the growing context instead once spent a day's
/// request budget by midday. `None` means there is no turn to analyze yet.
pub(crate) fn turn_key(events: &[LabelEvent]) -> Option<u64> {
    events
        .iter()
        .rfind(|event| event.kind == LabelEventKind::Human)
        .map(hash_event)
}

/// This turn's events: those after the request of the last judged turn end
/// (`judged`, a [`turn_key`]), so a letter that lands while the agent works
/// does not hide the operator's request before it; from the last human event
/// when that request is unknown or no longer in the window.
pub(crate) fn this_turn(events: &[LabelEvent], judged: Option<u64>) -> &[LabelEvent] {
    let after_judged = judged.and_then(|key| {
        events
            .iter()
            .rposition(|event| event.kind == LabelEventKind::Human && hash_event(event) == key)
            .map(|index| index + 1)
    });
    let start = after_judged.or_else(|| {
        events
            .iter()
            .rposition(|event| event.kind == LabelEventKind::Human)
    });
    start.map_or(&[], |start| &events[start..])
}

/// The last human event that fed task analysis. Unlike the byte cursor it is
/// about the semantic input boundary, and survives a restart.
pub(crate) fn task_input_cursor(events: &[LabelEvent]) -> Option<u64> {
    events
        .iter()
        .rev()
        .find(|event| event.is_message())
        .map(hash_event)
}

pub(crate) fn new_human_turns(
    events: &[LabelEvent],
    previous_cursor: Option<u64>,
) -> Vec<LabelEvent> {
    let humans = events
        .iter()
        .filter(|event| event.is_message())
        .cloned()
        .collect::<Vec<_>>();
    let Some(previous_cursor) = previous_cursor else {
        return humans;
    };
    let Some(previous_index) = humans
        .iter()
        .rposition(|event| hash_event(event) == previous_cursor)
    else {
        // The bounded retention may have dropped the old boundary; the
        // retained human history is the available delta rather than a
        // silent claim that no new request arrived.
        return humans;
    };
    humans.into_iter().skip(previous_index + 1).collect()
}

/// The boundary this pane sits on, or `None` when the turn's two calls are
/// spent. Level-triggered: the condition holds until the call lands, so a
/// call deferred by a provider wait is made later instead of lost.
pub(crate) fn analysis_phase(
    newest_user_is_last: bool,
    working: bool,
    start_done: bool,
    end_done: bool,
) -> Option<AnalysisPhase> {
    if newest_user_is_last || working {
        return (!start_done).then_some(AnalysisPhase::TurnStart);
    }
    (!end_done).then_some(AnalysisPhase::TurnEnd)
}

/// The lines of an answer's end read for a question.
const ASKING_LINES: usize = 3;

/// Whether an answer's last lines can ask something: any of them holds a
/// question mark, half or full width, as each language this app writes its
/// questions with does. It only decides whether the answer is worth reading
/// (`LabelWorker::decide`), never that it asks.
pub(crate) fn may_ask(answer: &str) -> bool {
    answer
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(ASKING_LINES)
        .any(|line| line.contains(['?', '？']))
}

/// Whether the newest human, interruption or assistant event is the human.
pub(crate) fn newest_user_is_last(events: &[LabelEvent]) -> bool {
    events
        .iter()
        .rev()
        .find(|event| {
            matches!(
                event.kind,
                LabelEventKind::Human | LabelEventKind::Interrupted | LabelEventKind::Assistant
            )
        })
        .is_some_and(|event| event.kind == LabelEventKind::Human)
}

fn strip_code_fences(text: &str) -> String {
    let mut inside = false;
    text.lines()
        .filter(|line| {
            if line.trim_start().starts_with("```") {
                inside = !inside;
                return false;
            }
            !inside
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The ledger's side of an END request: the open missed lines, the
/// operator's open questions among them, which a turn may resolve; then the
/// questions of the sessions a Hide Bot thread started that its reply may
/// relay, each `(id, "<name>: <question>")` (PRD bot-thread-analysis D-12).
pub(crate) fn work_context(
    ledger: &crate::links::ledger::LedgerContext,
    relayed: &[(String, String)],
) -> String {
    let missed = serde_json::json!(
        ledger
            .open_missed
            .iter()
            .map(|missed| serde_json::json!({"id": missed.id, "kind": missed.kind, "text": missed.text}))
            .chain(
                relayed
                    .iter()
                    .map(|(id, text)| serde_json::json!({"id": id, "kind": "ask", "text": text}))
            )
            .collect::<Vec<_>>()
    )
    .to_string();
    redact(&format!("\n<open-missed>{missed}</open-missed>"))
}

/// The turn's own answer, its assistant messages after its newest request,
/// masked and without code as the context gives them: what a question's
/// quoted sentence is looked for in.
pub(crate) fn turn_answer(events: &[LabelEvent]) -> String {
    let start = events
        .iter()
        .rposition(|event| event.kind == LabelEventKind::Human)
        .map_or(0, |index| index + 1);
    mask(&strip_code_fences(
        &events[start..]
            .iter()
            .filter(|event| event.kind == LabelEventKind::Assistant)
            .map(|event| event.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    ))
}

/// Hide's count of the turn's tool calls as the turn-end context's one line
/// (PRD hide-ai-suggestions D-56); empty without one, as for an agent whose
/// records name no tool calls. It carries counts only: what was searched is
/// in the masked exchange, never in the count.
pub(crate) fn tool_use_context(summary: Option<&hide_session::tools::ToolSummary>) -> String {
    let Some(summary) = summary else {
        return String::new();
    };
    let searches = summary
        .repeated_searches
        .iter()
        .map(|times| format!("x{times}"))
        .collect::<Vec<_>>();
    format!(
        "\n<tool-use>calls: {}; files read: {}{}; same search repeated: {}; failed calls: {}</tool-use>",
        summary.calls,
        summary.files_read,
        if summary.files_more { "+" } else { "" },
        if searches.is_empty() {
            "none".to_owned()
        } else {
            searches.join(", ")
        },
        summary.failed,
    )
}

/// [`mask`], then its tail of the last [`MAX_ANALYSIS_CONTEXT_CHARS`] + 1
/// characters, for a caller that sends one text whole (a pull
/// request summary, the ledger's side of a request); the label context cuts
/// its sections itself (`bounded_context`).
pub(crate) fn redact(text: &str) -> String {
    let masked = mask(text);
    let start = masked
        .char_indices()
        .rev()
        .nth(MAX_ANALYSIS_CONTEXT_CHARS)
        .map_or(0, |(index, _)| index);
    masked[start..].to_owned()
}

/// `text` with secrets, email addresses and home accounts masked, trimmed.
pub(crate) fn mask(text: &str) -> String {
    let masked = SECRET.replace_all(text, "[redacted-secret]");
    let masked = EMAIL.replace_all(&masked, "[redacted-personal]");
    let masked = HOME_PREFIX.replace_all(&masked, |captures: &regex::Captures<'_>| {
        if let Some(quoted) = captures.name("quoted") {
            let root = ["double_root", "single_root", "backtick_root"]
                .into_iter()
                .find_map(|name| captures.name(name))
                .expect("quoted path has a home root");
            let path = quoted.as_str();
            let closing_quote = path.len() - 1;
            let account_and_tail = &path[root.end() - quoted.start()..closing_quote];
            if account_and_tail.is_empty() || account_and_tail.starts_with(['/', '\\']) {
                return path.to_owned();
            }
            let boundary = &path[..root.start() - quoted.start()];
            let ending = &path[closing_quote..];
            return match account_and_tail.find(['/', '\\']) {
                Some(separator) => {
                    format!("{boundary}~/{}{ending}", &account_and_tail[separator + 1..])
                }
                None => format!("{boundary}~{ending}"),
            };
        }
        let boundary = &captures["boundary"];
        let home = &captures["home"];
        if home.ends_with(['/', '\\']) {
            format!("{boundary}~/")
        } else {
            // A bare home may be followed by sentence punctuation rather
            // than a path tail. Keep that punctuation outside the account.
            let account_end = home.trim_end_matches(['.', ',', ';', ':', ')', '!', '?', ']', '}']);
            format!("{boundary}~{}", &home[account_end.len()..])
        }
    });
    masked.trim().to_owned()
}

pub(crate) fn context_fingerprint(context: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    context.hash(&mut hasher);
    hasher.finish()
}

/// Keeps what the context can still use: the first three human turns, the
/// last eight, and everything from where the second-last turn begins, capped
/// at `MAX_RETAINED_EVENTS` so a long streamed answer cannot grow a pane. A
/// turn the agent began by itself is a turn and no human one, so an agent
/// that wakes itself many times over pushes no request out.
pub(crate) fn retain_bounded(events: &mut VecDeque<LabelEvent>) {
    let positions = |of: fn(&LabelEvent) -> bool| {
        events
            .iter()
            .enumerate()
            .filter_map(|(index, event)| of(event).then_some(index))
            .collect::<Vec<_>>()
    };
    let human_positions = positions(LabelEvent::is_message);
    let turns = positions(|event| event.kind == LabelEventKind::Human);
    let second_last_turn = turns.iter().rev().nth(1).copied();
    let mut retained = VecDeque::new();
    for (index, event) in events.drain(..).enumerate() {
        let keep = if event.is_message() {
            // The first turns the initial context names, and the last ones.
            index
                <= human_positions
                    .get(INITIAL_FIRST_USER_TURNS.saturating_sub(1))
                    .copied()
                    .unwrap_or(usize::MAX)
                || human_positions
                    .iter()
                    .rev()
                    .take(MAX_USER_REQUEST_TURNS)
                    .any(|position| *position == index)
        } else {
            match turns.as_slice() {
                [] => false,
                [first] => index >= *first,
                _ => second_last_turn.is_some_and(|boundary| index >= boundary),
            }
        };
        if keep {
            retained.push_back(event);
        }
    }
    *events = retained;
    while events.len() > MAX_RETAINED_EVENTS {
        let Some(index) = events.iter().position(|event| !event.is_message()) else {
            break;
        };
        events.remove(index);
    }
}

#[cfg(test)]
pub(crate) fn human(text: &str, at: u64) -> LabelEvent {
    LabelEvent {
        kind: LabelEventKind::Human,
        at_unix_ms: at,
        text: text.to_owned(),
        offset: at,
        images: 0,
        sender: None,
    }
}

#[cfg(test)]
pub(crate) fn assistant(text: &str, at: u64) -> LabelEvent {
    LabelEvent {
        kind: LabelEventKind::Assistant,
        at_unix_ms: at,
        text: text.to_owned(),
        offset: at,
        images: 0,
        sender: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B14, B15: this turn runs from the message after the last judged turn
    /// end's request; without that request in view, from the last message.
    #[test]
    fn this_turn_starts_after_the_judged_request_or_at_the_last_message() {
        let events = [
            human("목업 그려줘", 1),
            assistant("그렸어요", 2),
            human("/goal 구현", 3),
            assistant("시작", 4),
            human("🦉 impl-a 진행", 5),
            assistant("끝", 6),
        ];
        let judged = turn_key(&events[..2]);
        let offsets =
            |slice: &[LabelEvent]| slice.iter().map(|event| event.offset).collect::<Vec<_>>();
        assert_eq!(offsets(this_turn(&events, judged)), [2, 3, 4, 5, 6]);
        assert_eq!(offsets(this_turn(&events, None)), [5, 6]);
        assert_eq!(offsets(this_turn(&events, Some(0))), [5, 6]);
        assert_eq!(offsets(this_turn(&events, turn_key(&events))), [6]);
    }

    /// The human events as the requests a label still owes a summary.
    fn owed(events: &[LabelEvent]) -> Vec<OwedLine> {
        events
            .iter()
            .filter(|event| event.kind == LabelEventKind::Human)
            .enumerate()
            .map(|(index, event)| OwedLine {
                id: format!("r{}", index + 1),
                text: event.text.clone(),
                before: None,
            })
            .collect()
    }

    #[test]
    fn goal_truncates_on_a_word_boundary_and_rejects_short_or_multiline_titles() {
        assert_eq!(
            truncate_phrase(
                "Refactor the authentication middleware to use JWT tokens",
                30
            ),
            "Refactor the authentication…"
        );
        assert_eq!(normalize_goal("짧음", 30), None);
        assert_eq!(normalize_goal("two\nlines here ok", 30), None);
        assert_eq!(
            normalize_goal("**라벨 생성기 옮기기**", 30).as_deref(),
            Some("라벨 생성기 옮기기")
        );
    }

    #[test]
    fn initial_context_spans_the_first_three_and_last_eight_operator_requests() {
        let events = (0..15)
            .map(|index| human(&format!("turn {index}"), index))
            .collect::<Vec<_>>();
        let context = analysis_context(&events, &|_| true, &[], 0);
        for kept in [0, 1, 2, 7, 14] {
            assert!(
                context.contains(&format!("user: turn {kept}\n"))
                    || context.contains(&format!("user: turn {kept}"))
            );
        }
        assert!(!context.contains("user: turn 5\n"));
        assert!(context.contains("<omitted-requests>4</omitted-requests>"));
    }

    #[test]
    fn another_agents_request_never_reaches_the_goal_evidence() {
        let events = vec![
            human("요청 보기 만들기", 1),
            assistant("착수", 2),
            human("테스트 결과 알려줘", 3),
            assistant("결과", 4),
        ];
        let context = analysis_context(&events, &|event| event.offset != 3, &[], 0);
        let (requests, exchange) = context
            .split_once("<latest-exchange>")
            .expect("the context has both sections");
        assert!(requests.contains("user: 요청 보기 만들기"));
        assert!(!requests.contains("테스트 결과"));
        // The exchange still carries it: the line and the end judge the turn.
        assert!(exchange.contains("테스트 결과 알려줘"));
    }

    #[test]
    fn rolling_context_carries_only_the_previous_goal_and_the_new_requests() {
        let events = vec![
            human("old request", 1),
            assistant("done", 2),
            human("new request", 3),
        ];
        let cursor = task_input_cursor(&events[..1]);
        let delta = new_human_turns(&events, cursor);
        let context = rolling_analysis_context("이전 작업 제목", "", &owed(&delta), &events, 0);
        assert!(context.contains("<previous-goal>이전 작업 제목</previous-goal>"));
        assert!(context.contains("user: new request"));
        assert!(!context.contains("user: old request"));
    }

    #[test]
    fn path_only_assignments_keep_the_agents_initial_scope_not_a_later_subtask() {
        let events = vec![
            human("Read worker.md and carry out the assigned work", 1),
            assistant("지시를 읽겠습니다", 2),
            assistant("사용량의 모델별 집계와 기간 필터를 맡았습니다", 3),
            human("이제 문서 한 줄만 수정해", 4),
            assistant("문서 한 줄을 수정했습니다", 5),
        ];
        let evidence = goal_evidence(&events, &|_| true).unwrap();
        assert!(
            evidence.contains("사용량의 모델별 집계와 기간 필터"),
            "{evidence}"
        );
        assert!(!evidence.contains("assistant: 문서 한 줄"), "{evidence}");
        assert!(evidence.chars().count() <= MAX_GOAL_EVIDENCE_CHARS);
    }

    #[test]
    fn assignment_evidence_survives_a_terse_follow_up_within_the_context_bound() {
        let events = vec![
            human("에이전트 그래프의 필터와 프로젝트 접기를 개선해줘", 1),
            assistant("시안을 만들겠습니다", 2),
            human("그 방향으로 진행해", 3),
            assistant(&"큰 출력 ".repeat(2_000), 4),
        ];
        let evidence = goal_evidence(&events[..1], &|_| true).unwrap();
        let context = rolling_analysis_context(
            "개선사항 구현 및 배포",
            &evidence,
            &owed(&events[2..3]),
            &events,
            0,
        );
        assert!(context.contains("에이전트 그래프의 필터와 프로젝트 접기를 개선해줘"));
        assert!(context.contains("그 방향으로 진행해"));
        assert_eq!(context.chars().count(), MAX_ANALYSIS_CONTEXT_CHARS);

        let evidence = goal_evidence(
            &[
                human(
                    "token=private-value /Users/example/project 그래프 필터 개선",
                    1,
                ),
                human(&"긴 요청 ".repeat(2_000), 2),
                human("다른 에이전트의 작업", 3),
            ],
            &|event| event.offset != 3,
        )
        .unwrap();
        assert!(evidence.chars().count() <= MAX_GOAL_EVIDENCE_CHARS);
        assert!(!evidence.contains("private-value"));
        assert!(!evidence.contains("/Users/example"));
        assert!(!evidence.contains("다른 에이전트의 작업"));
    }

    fn sections(context: &str) -> (&str, &str) {
        context
            .split_once("\n<latest-exchange>\n")
            .expect("the context has both sections")
    }

    #[test]
    fn a_long_exchange_never_pushes_the_operators_requests_out() {
        // Codex's goal reminder alone is about 6,400 characters.
        let reminder = format!("{}끝", "reminder ".repeat(800));
        let events = vec![
            human("첫 요청 문장", 1),
            assistant(&reminder, 2),
            human("두 번째 요청", 3),
            assistant(&reminder, 4),
        ];
        let initial = analysis_context(&events, &|_| true, &[], 0);
        let rolling =
            rolling_analysis_context("이전 작업 제목", "", &owed(&events[2..3]), &events, 0);
        for (context, kept) in [
            (&initial, "user: 첫 요청 문장"),
            (&rolling, "<previous-goal>이전 작업 제목</previous-goal>"),
        ] {
            assert_eq!(context.chars().count(), MAX_ANALYSIS_CONTEXT_CHARS);
            let (requests, exchange) = sections(context);
            assert!(requests.contains(kept), "{requests}");
            assert!(requests.contains("user: 두 번째 요청"), "{requests}");
            assert!(
                exchange.ends_with("끝\n</latest-exchange>"),
                "the exchange keeps its tail"
            );
        }
    }

    #[test]
    fn long_requests_keep_their_head_within_half_the_context() {
        let paste = format!("첫 요청 머리 {}", "붙여넣은 본문 ".repeat(600));
        let events = vec![
            human(&paste, 1),
            assistant("착수", 2),
            human("마지막 요청", 3),
            assistant("마지막 답", 4),
        ];
        for context in [
            analysis_context(&events, &|_| true, &[], 0),
            rolling_analysis_context("이전 작업 제목", "", &owed(&events), &events, 0),
        ] {
            let (requests, exchange) = sections(&context);
            assert!(requests.chars().count() <= MAX_REQUEST_SECTION_CHARS);
            assert!(requests.contains("user: 첫 요청 머리"), "{requests}");
            assert!(
                requests.contains("…\n"),
                "a long request is cut: {requests}"
            );
            assert!(exchange.contains("assistant: 마지막 답"));
        }
    }

    #[test]
    fn a_long_stored_goal_cannot_break_the_bound() {
        let goal = "이전 빌드가 남긴 긴 목표 ".repeat(400);
        let answer = "긴 답 ".repeat(2_000);
        let events = vec![human("새 요청", 1), assistant(&answer, 2)];
        let context = rolling_analysis_context(&goal, "", &owed(&events[..1]), &events, 0);
        assert!(context.chars().count() <= MAX_ANALYSIS_CONTEXT_CHARS);
        assert!(sections(&context).0.contains("user: 새 요청"));
    }

    #[test]
    fn short_requests_leave_the_rest_of_the_bound_to_the_exchange() {
        let answer = "긴 답 ".repeat(2_000);
        let events = vec![human("짧은 요청", 1), assistant(&answer, 2)];
        let context = analysis_context(&events, &|_| true, &[], 0);
        let (requests, exchange) = sections(&context);
        assert!(requests.chars().count() < 200);
        assert_eq!(context.chars().count(), MAX_ANALYSIS_CONTEXT_CHARS);
        assert!(exchange.chars().count() > MAX_ANALYSIS_CONTEXT_CHARS - 200);
    }

    #[test]
    fn turn_identity_holds_while_output_grows_and_moves_only_at_a_boundary() {
        let mut events = vec![human("first", 1), assistant("a", 2)];
        let key = turn_key(&events);
        events.push(assistant("b", 3));
        assert_eq!(turn_key(&events), key);
        events.push(human("second", 4));
        assert_ne!(turn_key(&events), key);
        let key = turn_key(&events);
        events.extend([assistant("c", 5), human("second", 6)]);
        assert_ne!(
            turn_key(&events),
            key,
            "the same words again begin a new turn"
        );
        assert_eq!(turn_key(&[assistant("only output", 1)]), None);
    }

    #[test]
    fn the_phase_stays_offered_until_its_call_actually_lands() {
        assert_eq!(
            analysis_phase(true, false, false, false),
            Some(AnalysisPhase::TurnStart)
        );
        assert_eq!(analysis_phase(false, true, true, false), None);
        assert_eq!(
            analysis_phase(false, false, true, false),
            Some(AnalysisPhase::TurnEnd)
        );
        assert_eq!(analysis_phase(false, false, true, true), None);
    }

    #[test]
    fn masking_removes_secrets_emails_and_home_accounts_and_keeps_prose() {
        let context = analysis_context(
            &[human(
                "token=abc123 메일 me@example.com 파일 /Users/example/project 그대로 두기",
                1,
            )],
            &|_| true,
            &[],
            0,
        );
        assert!(context.contains("[redacted-secret]"));
        assert!(context.contains("[redacted-personal]"));
        assert!(context.contains("~/project"));
        assert!(context.contains("그대로 두기"));
        assert!(!context.contains("abc123"));
        assert!(!context.contains("me@example.com"));
        assert!(!context.contains("/Users/example"));
    }

    #[test]
    fn home_accounts_are_hidden_and_path_tails_are_kept_on_every_system() {
        let spaced_windows_path = [
            "d:",
            "users",
            "Example Account",
            "worktrees/fix-search",
            "brief.md",
        ]
        .join("\\");
        let spaced_windows_home = ["d:", "users", "Example Account"].join("\\");
        let apostrophe_windows_home = ["C:", "Users", "Example'Account"].join("\\");
        let apostrophe_windows_path =
            [apostrophe_windows_home.as_str(), "rest", "brief.md"].join("\\");
        let mut failures = Vec::new();
        for (request, expected_request) in [
            (
                "/Users/example/worktrees/fix-search/agents/runs/fix-search/brief.md",
                "~/worktrees/fix-search/agents/runs/fix-search/brief.md",
            ),
            (
                "/home/example/worktrees/fix-search/agents/runs/fix-search/brief.md",
                "~/worktrees/fix-search/agents/runs/fix-search/brief.md",
            ),
            (
                r"C:\Users\example\worktrees\fix-search\agents\runs\fix-search\brief.md",
                r"~/worktrees\fix-search\agents\runs\fix-search\brief.md",
            ),
            (
                "C:/Users/example/worktrees/fix-search/agents/runs/fix-search/brief.md",
                "~/worktrees/fix-search/agents/runs/fix-search/brief.md",
            ),
            (
                spaced_windows_path.as_str(),
                r"~/worktrees/fix-search\brief.md",
            ),
            (spaced_windows_home.as_str(), "~"),
            (
                "/Users/example/한글 폴더/example/brief.md",
                "~/한글 폴더/example/brief.md",
            ),
            (apostrophe_windows_path.as_str(), r"~/rest\brief.md"),
            (apostrophe_windows_home.as_str(), "~"),
            (
                "/Users/example/notes /Users/alice/brief.md",
                "~/notes /Users/alice/brief.md",
            ),
        ]
        .map(|(path, expected)| {
            (
                format!("Read \"{path}\" and execute it."),
                format!("Read \"{expected}\" and execute it."),
            )
        })
        .into_iter()
        .chain(
            [
                ("cd /Users/example", "cd ~"),
                (concat!("홈은 /Users/example", "."), "홈은 ~."),
                (
                    "open file:///Users/example/x/brief.md",
                    "open file://~/x/brief.md",
                ),
                ("cwd=/home/alice", "cwd=~"),
                (r"cd C:\Users\example", "cd ~"),
                ("cwd=C:/Users/example", "cwd=~"),
                (concat!("홈은 /home/alice", "."), "홈은 ~."),
                (concat!(r"홈은 C:\Users\example", "."), "홈은 ~."),
                (
                    concat!(r"Compare C:\Users\example", ", /home/alice/report.md"),
                    "Compare ~, ~/report.md",
                ),
                (
                    concat!(r"Compare C:\Users\example", " and /tmp/report.md"),
                    "Compare ~ and /tmp/report.md",
                ),
                (
                    concat!(r"Compare C:\Users\example", r" and C:\Temp\report.md"),
                    r"Compare ~ and C:\Temp\report.md",
                ),
                (
                    "open file:///C:/Users/example/x/brief.md",
                    "open file:///~/x/brief.md",
                ),
                (
                    "Read '/home/alice/tasks/brief.md' and execute it.",
                    "Read '~/tasks/brief.md' and execute it.",
                ),
                (
                    "Read `C:/Users/example/tasks/brief.md` and execute it.",
                    "Read `~/tasks/brief.md` and execute it.",
                ),
            ]
            .map(|(request, expected)| (request.to_owned(), expected.to_owned())),
        )
        .chain([
            (
                format!("Read {spaced_windows_path} and execute it."),
                r"Read ~/worktrees/fix-search\brief.md and execute it.".to_owned(),
            ),
            (
                format!("Read {apostrophe_windows_path} and execute it."),
                r"Read ~/rest\brief.md and execute it.".to_owned(),
            ),
        ]) {
            let events = [human(&request, 1)];
            for context in [
                analysis_context(&events, &|_| true, &[], 0),
                rolling_analysis_context("기존 작업 결과물", "", &owed(&events), &events, 0),
            ] {
                if !context.contains(&expected_request) || context.contains(&request) {
                    failures.push(format!(
                        "{request} -> {context}; expected {expected_request}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn paths_outside_account_homes_are_kept_as_written() {
        let request = concat!(
            "/tmp/example/project/brief.md /var/folders/example/brief.md ",
            "/etc/example/config.conf agents/runs/fix-search/brief.md ",
            "repo/Users/example/brief.md /tmp/Users/example/brief.md ",
            "file:///tmp/Users/example/brief.md repo/file:///Users/example/brief.md ",
            r"C:\Temp\example\brief.md repo\Users\example\brief.md"
        );
        let events = [human(request, 1)];
        for context in [
            analysis_context(&events, &|_| true, &[], 0),
            rolling_analysis_context("기존 작업 결과물", "", &owed(&events), &events, 0),
        ] {
            assert!(context.contains(request), "{context}");
        }
    }

    #[test]
    fn retention_keeps_the_human_turns_the_context_needs() {
        let mut events = VecDeque::new();
        for index in 0..20 {
            events.push_back(human(&format!("h{index}"), index * 2));
            events.push_back(assistant(&format!("a{index}"), index * 2 + 1));
        }
        retain_bounded(&mut events);
        let humans = events
            .iter()
            .filter(|event| event.kind == LabelEventKind::Human)
            .map(|event| event.text.clone())
            .collect::<Vec<_>>();
        assert_eq!(humans.first().map(String::as_str), Some("h0"));
        assert_eq!(humans.last().map(String::as_str), Some("h19"));
        assert_eq!(humans.len(), 3 + 8);
        assert_eq!(events.back().map(|event| event.text.as_str()), Some("a19"));
    }

    #[test]
    fn a_request_refused_because_hide_ai_is_off_waits_instead_of_being_parked() {
        assert_eq!(
            AnalysisFailure::Provider(AiError::Disabled).retry_after(),
            Some(PROVIDER_RECOVERY_INTERVAL),
            "a turn is asked again once Hide AI is on; it is not given up on (B33)"
        );
    }

    #[test]
    fn a_long_turn_keeps_its_head_at_the_end_and_the_same_tail() {
        let events = vec![
            human("포트 규칙 정리해줘", 1),
            assistant("이전 답", 2),
            human("로그인 화면 e2e 고쳐 줘", 3),
            assistant(&"설정 파일을 하나씩 확인 ".repeat(800), 4),
            assistant("pnpm e2e login 통과", 5),
        ];
        let start = rolling_analysis_context("로그인 e2e", "", &[], &events, 0);
        let end = rolling_analysis_context("로그인 e2e", "", &[], &events, TURN_HEAD_CHARS);
        let (start_requests, start_exchange) = sections(&start);
        let (end_requests, end_exchange) = sections(&end);
        assert!(
            !start_exchange.contains("로그인 화면 e2e"),
            "the tail alone loses the request"
        );
        assert!(end_exchange.starts_with("user: 로그인 화면 e2e 고쳐 줘\nassistant: 설정 파일"));
        assert!(
            end_exchange.contains(" characters cut …]\n"),
            "{end_exchange}"
        );
        assert_eq!(end_requests, start_requests);
        assert!(
            end_exchange.ends_with(start_exchange),
            "the tail the end is judged from does not move"
        );
        assert!(end.chars().count() <= MAX_ANALYSIS_CONTEXT_CHARS + TURN_HEAD_CHARS + 40);

        let short = vec![human("README 오타 고쳐줘", 1), assistant("고쳤어요", 2)];
        assert_eq!(
            rolling_analysis_context("README", "", &[], &short, TURN_HEAD_CHARS),
            rolling_analysis_context("README", "", &[], &short, 0),
            "a turn the bound holds is read as before"
        );
    }
}
