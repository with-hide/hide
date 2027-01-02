//! What the operator needs to do, derived from the five axes.
use super::axes::*;
use super::tally::RowMark;
use super::to_read::StopVerdict;

/// What one agent is doing as far as removing its checkout is concerned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AgentUse {
    /// Stopped: finished a turn or idle. Its pane may close.
    Quiet,
    Working,
    /// Waiting on the operator: a question, an approval or a blocked prompt.
    Waiting,
    Unknown,
}

impl AgentUse {
    pub(crate) fn of_row(agent: &SidebarAgentSnapshot) -> Self {
        Self::of(asked_in_terminal(agent), agent.blocked, &agent.activity)
    }

    /// From the status model's axes (`docs/status-model.md`): a demand or a
    /// blocked prompt is waiting whatever else is reported, and an activity
    /// other than `working` or `stopped` is not claimed to be idle.
    pub(crate) fn of(demand: &str, blocked: bool, activity: &str) -> Self {
        if demand != "none" || blocked {
            Self::Waiting
        } else {
            match activity {
                "working" => Self::Working,
                "stopped" => Self::Quiet,
                _ => Self::Unknown,
            }
        }
    }
}

/// What a tone says; a shell maps each to its own color.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "StatusToneKind"))]
pub enum ToneKind {
    Warning,
    Working,
    Success,
    News,
    #[default]
    Subtle,
}

/// Semantic tone; a shell chooses its existing color token and opacity.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "StatusTone"))]
pub struct Tone {
    pub kind: ToneKind,
    pub read: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct TabState {
    pub mark_tone: Tone,
}

/// Why a row's second line is on screen, and so how the shell words it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LineMode {
    /// An ask or a block's cause, until it is resolved.
    Request,
    /// Unread.
    News,
    /// An in-progress row's sentence, or, with no text, its proven cause the
    /// shell words.
    Waiting,
    /// The work left or the unproven wait of a read stop, at rest and subdued.
    Kept,
    /// Shown only on the selected or hovered row.
    Quiet,
    /// The awaited work died with its process.
    Vanished,
    /// The checks the row waited on passed.
    ChecksPassed,
    /// The checks the row waited on failed.
    ChecksFailed,
}

/// A row's second line. The shell words the modes with no text in the
/// operator's language.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AgentRowLine"))]
pub struct RowLine {
    pub text: String,
    pub mode: LineMode,
    pub tone: Tone,
    /// The pull request a `checks` wait or a checks end names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<u32>,
    /// A request the core asks for the agent, which the shell words in
    /// place of `text` (`AskSubject`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<crate::model::AskSubject>,
}

impl RowLine {
    fn new(text: &str, mode: LineMode, tone: Tone) -> Self {
        Self {
            text: text.to_owned(),
            mode,
            tone,
            pull_request: None,
            subject: None,
        }
    }
}

/// How a row stands in the tree a close would take with it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SubtreeState {
    Working,
    Unknown,
    Waiting,
    Unread,
    #[default]
    Quiet,
}

/// Which count of a scope a row is in.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Bucket {
    Turn,
    Working,
    Delegating,
    #[default]
    Resting,
}

/// The colour a search hit of the row takes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SearchTone {
    Attention,
    Working,
    Done,
    #[default]
    Muted,
}

/// How the map draws the line that leads to the row.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    Question,
    Working,
    #[default]
    Idle,
}

/// The decisions formerly repeated by each row, search, graph and board.
/// Surface differences are intentional: a waiting root has a working mark
/// but its chip still follows its own axes, and every demand remains visible.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AgentState"))]
pub struct RowState {
    pub session: super::sessions::Row,
    pub attention: bool,
    pub needs_you: bool,
    pub root: bool,
    pub title_emphasized: bool,
    pub selection_emphasizes_title: bool,
    pub asking: bool,
    pub working: bool,
    pub waits_on_children: bool,
    pub chip_tone: Tone,
    pub mark_tone: Tone,
    pub line: Option<RowLine>,
    pub branch_badge: Option<String>,
    pub bucket: Bucket,
    pub attention_rank: u8,
    pub search_tone: SearchTone,
    pub subtree: SubtreeState,
    pub link: LinkState,
    pub link_rank: u8,
    pub verb: RequestVerb,
    pub request_todo: bool,
    pub descendant_asking: u32,
    pub request_since: Option<u64>,
    /// What a Needs You row asks the operator (PRD B2): its own demand, else
    /// its lead raised descendant; absent outside Needs You.
    pub ask: Option<Ask>,
    /// Every ask a Needs You row stands for, each as a key that stays the
    /// same for as long as that ask stands, whatever the row's read or group
    /// does meanwhile (`ask_keys`): the row is announced only for an ask it
    /// has not stood with (`push::TurnRow::asks`). A Done row stands for the
    /// turn that finished, by its number, so each turn is announced once.
    /// Empty elsewhere.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ask_keys: Vec<String>,
    /// The names of the one ask a Needs You row's rest is, the rest first and
    /// then what Hide AI reads in the end it is of. An open to-do's agent
    /// stands for the first in `ask_keys` and any other for the rest of them,
    /// so a rest that rang under one rings under none of the others while a
    /// to-do comes to its agent or leaves it (`push::Rest`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rest_keys: Vec<String>,
    /// In Needs You and no news, so no notice follows it: a to-do its agent
    /// handed back (`handed_back`) that the operator has read, or whose agent
    /// finished no turn, as in a session they opened again or cleared.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    /// Where the row stands among its siblings in a tree (PRD B11): asking or
    /// raised (itself or below it), working, finished unread, then the rest.
    pub tree_rank: u8,
}

/// A Needs You row's second line: a verb and what to do, nothing else (PRD
/// D-37). `what` is absent when no label line or letter says it; the shell
/// then words the verb's own fallback. `more` counts the other asks under
/// the same root, which only its pane band names.
/// It also crosses the peer link inside `hide_peer_protocol::told`, as `WorkRow.ask`, so a change to its
/// shape is a peer wire change: an older build on the other machine reads it, and draws the row as from a
/// build that told none when it cannot (`withoutToldShapes`, `web/src/guestWork.ts`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AgentAsk"))]
pub struct Ask {
    pub verb: super::escalation::Verb,
    pub what: Option<String>,
    pub more: usize,
    /// A question the core asks for the agent, which the shell words in
    /// place of `what`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<crate::model::AskSubject>,
    /// Which ask this is (`RowState::ask_keys`), published there.
    #[serde(skip)]
    pub key: String,
}

/// The key of a person's turn: its declaration, whoever raised it.
pub(crate) fn human_key(id: &str) -> String {
    format!("human:{id}")
}

/// The key of a raised descendant's ask: the person's turn it declares, or
/// the descendant that asks, what it asks and since when.
fn raised_key(lead: &super::escalation::RaisedAsk) -> String {
    if let Some(crate::model::AskSubject::HumanTurn { id, .. }) = &lead.subject {
        return human_key(id);
    }
    let since = lead
        .since_unix_ms
        .map_or_else(|| "-".to_owned(), |since| since.to_string());
    format!("raised:{}:{:?}@{since}", lead.raised_pane_id, lead.verb)
}

/// The key of the row's own ask: a question the core laid on it by the id
/// it laid it under (a mission's decision, a plan to review, a question
/// still waiting), which the agent's turns in between do not move; the
/// question the turn ended on by the same id its record line is laid under,
/// so it is one ask before and after a turn goes by over it;
/// otherwise the agent's own demand by the state its turn stands in, which
/// the phone's reply is checked against (`with_ask` in hided).
fn own_key(agent: &SidebarAgentSnapshot, what: &str) -> String {
    if let Some(lead) = agent
        .laid_lead
        .as_ref()
        .or_else(|| agent.own_asks.first().filter(|_| what == "question"))
    {
        return format!("laid:{lead}");
    }
    dated_key(agent, what)
}

/// `what` the agent does by the state its turn stands in.
fn dated_key(agent: &SidebarAgentSnapshot, what: &str) -> String {
    use crate::labels::analysis::LabelEnd::{Blocked, Question};
    // Each ask of a turn stands in a state of its own, whatever the screen
    // does under it, and the label record keeps that through a restart. One
    // Hide AI read stands in the rest it was judged in, though the agent has
    // come to another since and said nothing. A row no core laid a turn on is
    // known by its demand alone.
    let judged = agent
        .row_facts
        .as_ref()
        .filter(|facts| !agent.blocked && matches!(facts.end, Some(Question | Blocked)))
        .and_then(|facts| facts.end_since);
    match judged
        .or_else(|| super::agent_turn::stands_since(agent))
        .or(agent.changed_at_unix_ms)
    {
        Some(at) => format!("own:{what}@{at}"),
        None => format!("own:{what}"),
    }
}

/// Whether a Needs You row is there for the to-do its agent rests on or handed
/// back, with nothing of its own asked.
pub(crate) fn handed_back(agent: &SidebarAgentSnapshot) -> bool {
    agent.todo.is_some()
        && agent.group == "needs_you"
        && demand_of(agent) == AgentDemand::None
        && agent.raised.is_empty()
        && agent.human_turn.is_none()
}

/// The rest the row's turn ended in, by the word the agent handed its to-do
/// back with in that turn or by the rest itself: what an open to-do's agent is
/// news by. None while it works with no such word or a prompt or a question on
/// its screen waits, and where nothing of its own holds the row.
fn rest_key(agent: &SidebarAgentSnapshot) -> Option<String> {
    let demand = demand_of(agent);
    let on_screen = agent.blocked
        || demand == AgentDemand::Approval
        || agent.user_turn.is_some() && agent.laid_lead.is_none();
    if on_screen || demand == AgentDemand::None && !handed_back(agent) {
        return None;
    }
    match agent.todo.as_ref().and_then(|todo| todo.said.as_ref()) {
        Some(said) => Some(format!("said:{}", said.at_unix_ms)),
        None => (!is_running(agent)).then(|| dated_key(agent, AgentDemand::None.name())),
    }
}

/// The names of the one ask a rest is: the rest first, then what Hide AI
/// reads in the end it is of (`RowState::rest_keys`).
fn rest_keys(agent: &SidebarAgentSnapshot) -> Vec<String> {
    let Some(rest) = rest_key(agent) else {
        return Vec::new();
    };
    let own = (agent.laid_lead.is_none()).then(|| own_key(agent, demand_of(agent).name()));
    let asked = agent.own_asks.iter().map(|id| format!("laid:{id}"));
    let read: std::collections::BTreeSet<String> = own.into_iter().chain(asked).collect();
    let read = read.into_iter().filter(|name| *name != rest);
    std::iter::once(rest.clone()).chain(read).collect()
}

/// The keys of every ask a Needs You row stands for: the one it leads with
/// (or, with none it words, such as an unread block, its own demand), every
/// question the core laid on it, every descendant's raise and the person's
/// turn declared on it, each counted behind the lead or leading. An open
/// to-do's agent stands for its rest in place of what is read in its end.
fn ask_keys(agent: &SidebarAgentSnapshot, ask: Option<&Ask>, rest_keys: &[String]) -> Vec<String> {
    let lead = ask.map_or_else(
        || own_key(agent, demand_of(agent).name()),
        |ask| ask.key.clone(),
    );
    let mut keys = std::collections::BTreeSet::from([lead]);
    keys.extend(
        agent
            .laid_asks
            .iter()
            .chain(&agent.own_asks)
            .map(|id| format!("laid:{id}")),
    );
    keys.extend(agent.raised.iter().map(raised_key));
    keys.extend(
        agent
            .declared_human_turn
            .iter()
            .map(|declared| human_key(&declared.id)),
    );
    if let Some(rest) = rest_keys.first().filter(|_| agent.todo.is_some()) {
        keys.retain(|key| !rest_keys.contains(key));
        keys.insert(rest.clone());
    }
    keys.into_iter().collect()
}

/// The verb of the row's own demand. A native unanswered question also holds
/// the pane blocked until a reply; only that proven native wait overrides
/// the approval of a blocked menu. An AI question the operator has read is
/// no longer a demand (docs/status-model.md, The Sessions tool); a native one
/// holds until it is answered.
pub(crate) fn demand_verb(agent: &SidebarAgentSnapshot) -> Option<super::escalation::Verb> {
    use super::escalation::Verb;
    let demand = demand_of(agent);
    let native_question = demand == AgentDemand::Question
        && agent
            .user_turn
            .as_ref()
            .is_some_and(|turn| turn.kind == hide_session::turns::UserTurnKind::Question);
    if (agent.blocked || demand == AgentDemand::Approval) && !native_question {
        Some(Verb::Approval)
    } else if (demand == AgentDemand::Error && agent.unread)
        || (demand == AgentDemand::Question && (native_question || agent.unread))
    {
        Some(Verb::Answer)
    } else {
        None
    }
}

/// When the row's own ask began: the core's question laid on it, else the
/// request the label read.
fn own_ask_since(agent: &SidebarAgentSnapshot) -> Option<u64> {
    agent.laid_since_unix_ms.or_else(|| {
        agent
            .request
            .as_ref()
            .map(|request| request.verb_since_unix_ms)
    })
}

/// Whether a root's lead raised descendant waited longer than the row's own
/// ask, so the row leads with it (needs-you-cleanup D-13). Without its own
/// ask the raise leads; an undated one never outranks a dated own ask.
pub(crate) fn raised_leads(agent: &SidebarAgentSnapshot) -> bool {
    let Some(lead) = agent.raised.first() else {
        return false;
    };
    if demand_verb(agent).is_none() {
        return true;
    }
    match (lead.since_unix_ms, own_ask_since(agent)) {
        (Some(raised), Some(own)) => raised < own,
        _ => false,
    }
}

/// The person's turn the row leads with: its own declaration, or the lead
/// raised one (raises sort a person's turn first), whichever was declared
/// first (PRD ask-human D-20).
fn human_lead(agent: &SidebarAgentSnapshot) -> Option<crate::model::HumanTurnLead> {
    use crate::model::{AskSubject, HumanTurnLead};
    let own = agent
        .declared_human_turn
        .as_ref()
        .map(|declared| HumanTurnLead {
            id: declared.id.clone(),
            kind: declared.kind,
            place: declared.place.clone(),
            pane_id: agent.pane_id.clone(),
            title: agent.identity_label.clone(),
            device_id: crate::address::pane_device(&agent.pane_id).map(str::to_owned),
            since_unix_ms: Some(declared.since_unix_ms),
            own: true,
        });
    let raised = agent.raised.first().and_then(|lead| match &lead.subject {
        Some(AskSubject::HumanTurn {
            id, kind, place, ..
        }) => Some(HumanTurnLead {
            id: id.clone(),
            kind: *kind,
            place: place.clone(),
            pane_id: lead.raised_pane_id.clone(),
            title: lead.origin_title.clone(),
            device_id: crate::address::pane_device(&lead.raised_pane_id).map(str::to_owned),
            since_unix_ms: lead.since_unix_ms,
            own: false,
        }),
        _ => None,
    });
    match (own, raised) {
        // Option orders None first, so an unknown time never wins.
        (Some(own), Some(raised))
            if matches!(
                (raised.since_unix_ms, own.since_unix_ms),
                (Some(raised), Some(own)) if raised < own
            ) =>
        {
            Some(raised)
        }
        (Some(own), _) => Some(own),
        (None, raised) => raised,
    }
}

fn ask_of(agent: &SidebarAgentSnapshot, needs_you: bool) -> Option<Ask> {
    if !needs_you {
        return None;
    }
    let own = demand_verb(agent);
    let declared = agent.declared_human_turn.as_ref();
    // Everything else that waits on the operator under this root is counted
    // behind the lead, `외 N건` (D-13), the row's own question included
    // while its person's turn leads (PRD ask-human D-21).
    let total = agent.raised.len()
        + usize::from(own.is_some())
        + agent.laid_more
        + agent.asks_behind as usize
        + usize::from(declared.is_some());
    if let Some(declared) =
        declared.filter(|_| agent.human_turn.as_ref().is_some_and(|lead| lead.own))
    {
        return Some(Ask {
            verb: super::escalation::Verb::Answer,
            what: first_line_cut(&declared.place),
            more: total - 1,
            subject: Some(declared.subject()),
            key: human_key(&declared.id),
        });
    }
    // A block is not asked of the operator in a verb: its row draws the
    // cause instead (agent-blocked-state B1).
    if agent.demand == "error" && agent.unread {
        return None;
    }
    // A person's turn leads whatever else waits (PRD ask-human D-21).
    let own_leads = match &agent.human_turn {
        Some(lead) => lead.own,
        None => !raised_leads(agent),
    };
    if let Some(verb) = own.filter(|_| own_leads) {
        return Some(Ask {
            verb,
            what: agent.detail.clone(),
            more: total - 1,
            subject: agent.ask_subject.clone(),
            key: own_key(agent, demand_of(agent).name()),
        });
    }
    agent.raised.first().map(|lead| Ask {
        verb: lead.verb,
        what: lead.what.clone(),
        more: total - 1,
        subject: lead.subject.clone(),
        key: raised_key(lead),
    })
}

pub(crate) fn row_state(agent: &SidebarAgentSnapshot) -> RowState {
    let demand = demand_of(agent).name();
    let activity = agent.activity.as_str();
    let group = agent.group.as_str();
    let asking = matches!(demand, "error" | "question" | "approval");
    let needs_you = group == "needs_you";
    let attention = needs_you || agent.unread;
    let ask = ask_of(agent, needs_you);
    let word = agent.todo.as_ref().is_some_and(|todo| todo.said.is_some());
    let news = agent.unread && (agent.completed || word && is_running(agent));
    // A to-do's agent is news by its word while it works and by its finished
    // turn.
    let quiet = handed_back(agent) && !news;
    let rest_keys = if needs_you {
        rest_keys(agent)
    } else {
        Vec::new()
    };
    let standing_asks = if quiet {
        Vec::new()
    } else if needs_you {
        ask_keys(agent, ask.as_ref(), &rest_keys)
    } else if group == "done" && agent.turn.number != 0 {
        // A finished turn is said once: the turn is its key, by its number.
        // A device of an older build numbers no turn; its row is announced
        // on its move, as that build announced it.
        vec![format!("done:{}", agent.turn.number)]
    } else {
        Vec::new()
    };
    // A raised root waits on its children too, but the raise is the news.
    let waiting = agent.wait.is_some() && agent.raised.is_empty();
    // The mark's colour is the mark's own; a chip, a search hit and a
    // request line take the same one. A delegated child's request draws no
    // mark of the operator's (B24), only the waiting ring, but its line keeps
    // the warning colour, dimmed like a read one.
    let chip_kind = match agent.mark {
        RowMark::Turn | RowMark::Look => ToneKind::Warning,
        RowMark::Waiting if asking => ToneKind::Warning,
        RowMark::Going | RowMark::Waiting => ToneKind::Working,
        RowMark::Done => ToneKind::Success,
        RowMark::Unread => ToneKind::News,
        RowMark::Quiet | RowMark::Unknown | RowMark::Asleep => ToneKind::Subtle,
    };
    let bright = needs_you || agent.escalation.is_some();
    let chip_tone = Tone {
        kind: chip_kind,
        read: asking && !bright && !agent.emphasized,
    };
    let mark_tone = Tone {
        kind: match agent.mark {
            RowMark::Quiet | RowMark::Unknown | RowMark::Asleep => ToneKind::Subtle,
            RowMark::Going | RowMark::Waiting => ToneKind::Working,
            _ => chip_kind,
        },
        read: agent.mark == RowMark::Turn && chip_tone.read,
    };
    let subtle = Tone {
        kind: ToneKind::Subtle,
        read: false,
    };
    let news = Tone {
        kind: ToneKind::News,
        read: false,
    };
    let mut line = agent
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| {
            if asking || word && handed_back(agent) {
                // What a to-do's agent asks to look at reads as its question.
                RowLine::new(text, LineMode::Request, chip_tone)
            } else if waiting {
                // What a waiting row waits for stays on its second line while
                // it waits, read or not (B12).
                RowLine::new(text, LineMode::Waiting, subtle)
            } else if agent.unread || handed_back(agent) {
                RowLine::new(text, LineMode::News, news)
            } else if stopped_unfinished(agent) {
                // Work left, or a wait nothing proves, stays said once read (B7).
                RowLine::new(text, LineMode::Kept, subtle)
            } else {
                RowLine::new(text, LineMode::Quiet, subtle)
            }
        });
    if let Some(subject) = agent.ask_subject.clone().filter(|_| asking) {
        // The core's own question: the shell words it (hide-plan B14).
        line = Some(RowLine {
            subject: Some(subject),
            ..RowLine::new("", LineMode::Request, chip_tone)
        });
    }
    // Whoever's question leads, the ask's own wording is the line too, so the
    // desktop's ask and the phone's line say the one selected value.
    if let Some(subject) = ask
        .as_ref()
        .and_then(|ask| ask.subject.clone())
        .filter(|subject| matches!(subject, crate::model::AskSubject::ChildUnanswered { .. }))
    {
        line = Some(RowLine {
            subject: Some(subject),
            ..RowLine::new("", LineMode::Request, chip_tone)
        });
    }
    if agent
        .limit_stop
        .as_ref()
        .is_some_and(|stop| stop.moving.is_some())
    {
        // No sentence: the shell says where its conversation moves to.
        line = Some(RowLine::new("", LineMode::Waiting, subtle));
    }
    if line.is_none() && waiting {
        // No sentence: the shell words the proven cause (B10).
        line = Some(RowLine::new("", LineMode::Waiting, subtle));
    }
    if line.is_none() && agent.asks_behind > 0 {
        // No sentence (Hide AI off, or its answer not in yet): the read
        // questions still waiting behind the news are the line, `외 N건`.
        line = Some(RowLine::new("", LineMode::News, news));
    }
    if let Some(line) = line.as_mut().filter(|line| line.mode == LineMode::Waiting) {
        line.pull_request = agent
            .checks_wait
            .filter(|_| agent.wait == Some(crate::model::AgentWait::Checks));
    }
    if super::axes::wake_vanished(agent) {
        // The sentence is the web's, in the operator's language: the core
        // says only that the work it waited for is gone.
        line = Some(RowLine::new("", LineMode::Vanished, subtle));
    }
    if let Some(ended) = agent
        .checks_ended
        .filter(|_| agent.unread && !asking && !waiting)
    {
        // The checks it waited on ended: that is the news (D-08, B13).
        line = Some(RowLine {
            pull_request: Some(ended.number),
            ..if ended.passed {
                RowLine::new("", LineMode::ChecksPassed, news)
            } else {
                RowLine::new(
                    "",
                    LineMode::ChecksFailed,
                    Tone {
                        kind: ToneKind::Warning,
                        read: false,
                    },
                )
            }
        });
    }
    let bucket = if needs_you || group == "done" {
        Bucket::Turn
    } else if waiting {
        Bucket::Delegating
    } else if group == "working" {
        Bucket::Working
    } else {
        Bucket::Resting
    };
    let counts = agent.descendant_counts;
    let waits_on_children =
        waiting || counts.working + counts.question + counts.approval + counts.error > 0;
    let working = group == "working" || waiting;
    let verb = agent
        .request
        .as_ref()
        .map(|request| request.verb)
        .unwrap_or(if group == "working" {
            RequestVerb::Working
        } else {
            RequestVerb::Idle
        });
    let request_todo = matches!(
        verb,
        RequestVerb::Answer
            | RequestVerb::Blocked
            | RequestVerb::Fix
            | RequestVerb::Review
            | RequestVerb::Stopped
            | RequestVerb::Result
    );
    RowState {
        session: super::sessions::row(agent),
        attention,
        needs_you,
        root: !agent.delegated,
        title_emphasized: !(agent.delegated && !attention) && (attention || agent.emphasized),
        selection_emphasizes_title: !agent.delegated || attention,
        asking,
        working,
        waits_on_children,
        chip_tone,
        mark_tone,
        line,
        branch_badge: agent
            .lineage_worktree_badge
            .as_deref()
            .filter(|_| agent.delegated)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        bucket,
        attention_rank: match group {
            "needs_you" if demand == "error" => 0,
            "needs_you" => 1,
            "done" => 2,
            "working" => 3,
            _ => 4,
        },
        search_tone: match chip_kind {
            ToneKind::Warning => SearchTone::Attention,
            ToneKind::Working => SearchTone::Working,
            ToneKind::Success => SearchTone::Done,
            ToneKind::News | ToneKind::Subtle => SearchTone::Muted,
        },
        subtree: if agent.requires_close_status_check {
            SubtreeState::Unknown
        } else if demand != "none" && !demand.is_empty() {
            SubtreeState::Waiting
        } else if activity == "working" {
            SubtreeState::Working
        } else if matches!(RowMark::awake(agent), RowMark::Done | RowMark::Unread) {
            SubtreeState::Unread
        } else {
            SubtreeState::Quiet
        },
        link: if asking {
            LinkState::Question
        } else if working {
            LinkState::Working
        } else {
            LinkState::Idle
        },
        link_rank: if asking {
            0
        } else if working {
            1
        } else {
            2
        },
        verb,
        request_todo,
        descendant_asking: agent.descendant_counts.question + agent.descendant_counts.approval,
        request_since: if needs_you
            && raised_leads(agent)
            && let Some(lead) = agent.raised.first()
        {
            lead.since_unix_ms
        } else if needs_you && agent.laid_since_unix_ms.is_some() {
            agent.laid_since_unix_ms
        } else if request_todo {
            agent
                .request
                .as_ref()
                .map(|request| request.verb_since_unix_ms)
        } else {
            agent.changed_at_unix_ms
        },
        ask,
        ask_keys: standing_asks,
        rest_keys,
        quiet,
        tree_rank: if asking
            || agent.escalation.is_some()
            || !agent.raised.is_empty()
            || agent
                .descendant_mark
                .is_some_and(|mark| mark.kind == super::escalation::MarkKind::Raised)
        {
            0
        } else if waiting && agent.sleep.is_some() {
            // A sleeping row keeps its wait, but the moon is not work in
            // progress: it stands behind a working sibling, not before it.
            if agent.unread { 3 } else { 4 }
        } else if waiting {
            1
        } else if activity == "working" {
            2
        } else if matches!(RowMark::awake(agent), RowMark::Done | RowMark::Unread) {
            3
        } else {
            4
        },
    }
}

/// Runtime gates deliberately distinguish a running process from a root
/// waiting on work it delegated. Both prevent sleep and reopening.
pub(crate) fn is_running(agent: &SidebarAgentSnapshot) -> bool {
    agent.turn.phase == crate::model::TurnPhase::Working
}

/// A root shown Done for a finished turn not read yet still has children at
/// work (`children_moving`), which the shown group no longer says.
pub(crate) fn has_work_in_progress(agent: &SidebarAgentSnapshot) -> bool {
    is_running(agent)
        || agent.group == "working"
        || agent.children_moving
        || super::axes::subagents_running(agent)
        // What a refusal still to be read leads its row over (`settle_wait`).
        || (rests_refused(agent) && agent.own_wait == Some(crate::model::AgentWait::Background))
}

/// Whether the row's turn rests on nothing of its own: at rest, asking
/// nothing (`asks`), and nothing it started still runs (its settled wait,
/// `has_work_in_progress`). The one reading a mission's stopped worker
/// (`Runtime::worker_row_stopped`) and a delegated child's end
/// (`runtime::child_ends`) share.
pub(crate) fn rests_on_nothing(agent: &SidebarAgentSnapshot) -> bool {
    agent.turn.phase == crate::model::TurnPhase::Resting
        && !asks(agent)
        && !has_work_in_progress(agent)
}

/// Whether its account's used-up usage limit stopped the agent
/// (`agent_turn::limit_reached`) and nothing it started still runs: a block a
/// reset ends, or another account that takes the conversation over.
pub(crate) fn stopped_at_limit(agent: &SidebarAgentSnapshot) -> bool {
    agent.at_limit && !has_work_in_progress(agent)
}

/// Whether an agent its usage limit stopped may be ended to go on in another
/// account: no subagent runs inside its program, which would end with it. The
/// children it delegated run on in panes of their own.
pub(crate) fn limit_holds(agent: &SidebarAgentSnapshot) -> bool {
    agent.at_limit && agent.subagents == 0
}

/// Whether the row waits on someone: a question or approval of its own, a
/// block, a wait it declared, a person's turn or a sleep.
fn asks(agent: &SidebarAgentSnapshot) -> bool {
    matches!(agent.demand.as_str(), "question" | "approval")
        || agent.blocked
        || agent.wait.is_some()
        || agent.human_turn.is_some()
        || agent.declared_human_turn.is_some()
        || agent.sleep.is_some()
}

/// Whether a pane that goes with this row ends its program mid-turn
/// (`runtime::child_ends`): something of it still works, its own turn or
/// what it started, and it asks nothing ([`rests_on_nothing`]'s other
/// side).
pub(crate) fn exited_mid_turn(agent: &SidebarAgentSnapshot) -> bool {
    has_work_in_progress(agent) && !asks(agent)
}

/// How the row's last turn ended, once it rests on nothing
/// (`rests_on_nothing`): refused by its provider (its hook's word, or an
/// error the screen shows), stopped by a key or before it ran, or done.
/// None while anything of it goes on, and for a rest that shows no end, such
/// as a pane that never took a turn.
pub(crate) fn turn_end(agent: &SidebarAgentSnapshot) -> Option<crate::model::SessionEnd> {
    use crate::model::{SessionEnd, TurnEnd};
    if !rests_on_nothing(agent) {
        return None;
    }
    if stopped_at_limit(agent) {
        return Some(SessionEnd::Limit);
    }
    if let Some(refused) = &agent.refused {
        return Some(match refused.refusal.kind {
            hide_node_link::panes::RefusalKind::Limit => SessionEnd::Limit,
            hide_node_link::panes::RefusalKind::Error => SessionEnd::Error,
        });
    }
    if agent.demand == "error" {
        return Some(SessionEnd::Error);
    }
    match agent.turn.ended? {
        TurnEnd::Done => Some(SessionEnd::Done),
        TurnEnd::Interrupted | TurnEnd::NeverRan => Some(SessionEnd::Interrupted),
    }
}

/// Whether the agent stands on a turn its provider refused, a server that
/// failed or a login that is gone (`agent_turn::refused_line`), and on nothing
/// else. A used-up limit is not among them: what may end that agent is
/// [`limit_holds`]'s to say.
pub(crate) fn rests_refused(agent: &SidebarAgentSnapshot) -> bool {
    agent.demand == AgentDemand::Error.name()
        && !agent.blocked
        && !agent.at_limit
        && agent.refused.as_ref().is_some_and(|refused| {
            refused.refusal.kind == hide_node_link::panes::RefusalKind::Error
        })
}

/// What the agent's terminal itself asks of a person. A turn its provider
/// refused is a block the operator is told of, and its agent rests at an empty
/// prompt all the same: whatever acts on an agent at rest (its sleep, its
/// reopening, another account, an automation's next attempt, its pane's
/// close) takes it as one.
fn asked_in_terminal(agent: &SidebarAgentSnapshot) -> &str {
    if rests_refused(agent) {
        AgentDemand::None.name()
    } else {
        &agent.demand
    }
}

pub(crate) fn is_waiting_for_operator(agent: &SidebarAgentSnapshot) -> bool {
    asked_in_terminal(agent) != AgentDemand::None.name() || agent.blocked
}

/// Whether an Enter at the pane answers the permission the turn asks for: a
/// session plan approval or the agent's own question starts the person's
/// next request instead.
pub(crate) fn submit_answers_prompt(agent: &SidebarAgentSnapshot) -> bool {
    agent.turn.phase == crate::model::TurnPhase::Asking
        && agent.turn.asks == Some(crate::model::TurnAsk::Permission)
}

pub(crate) fn is_seen(agent: &SidebarAgentSnapshot) -> bool {
    agent.group == "seen"
}

pub(crate) fn rest_refusal(
    agent: &SidebarAgentSnapshot,
) -> Option<crate::model::AgentActionRefusal> {
    use crate::model::AgentActionRefusal;
    if has_work_in_progress(agent) {
        Some(AgentActionRefusal::Working)
    } else if is_waiting_for_operator(agent) {
        Some(AgentActionRefusal::WaitingForYou)
    } else if agent.activity != "stopped" {
        Some(AgentActionRefusal::UnknownActivity)
    } else {
        None
    }
}
use crate::model::{AgentStatusCode, PullRequestChecks, SidebarAgentSnapshot};
use crate::request_view::AgentPullRequestSnapshot;
#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The four groups the sidebar reads top to bottom.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgentGroup {
    NeedsYou,
    Done,
    Working,
    Seen,
}

impl AgentGroup {
    /// The word a row's `group` holds, the one this serializes as.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::NeedsYou => "needs_you",
            Self::Done => "done",
            Self::Working => "working",
            Self::Seen => "seen",
        }
    }

    /// Where the group sits in the sidebar, read top to bottom: what is
    /// waiting on the operator, what finished while they were away, what is
    /// still running, then everything already dealt with.
    pub(crate) fn rank(self) -> u8 {
        match self {
            Self::NeedsYou => 0,
            Self::Done => 1,
            Self::Working => 2,
            Self::Seen => 3,
        }
    }
}

/// The group a row belongs to, given who owns it.
///
/// `waiting` is the answer for a row that is quiet itself while something it
/// started is still going: a working descendant, a background job, a
/// request whose reply is still being made. Such a row has not finished, so
/// it sits in Working, and it reaches Done only once nothing is left to wait on
/// (sidebar-agent-status D-01). Its own unread demand or a blocked prompt
/// still wins, because the flag is only ever set on a row with no demand of
/// its own.
#[allow(clippy::too_many_arguments)] // one row's axes, each its own input to the group
pub fn agent_group_for(
    demand: AgentDemand,
    activity: AgentActivity,
    completed: bool,
    unread: bool,
    blocked: bool,
    ownership: Ownership,
    waiting: bool,
    look: bool,
) -> AgentGroup {
    if ownership == Ownership::Delegated {
        // The row keeps its own mark and status word; only its claim on the
        // operator's attention is withheld.
        return if activity == AgentActivity::Working || waiting {
            AgentGroup::Working
        } else {
            AgentGroup::Seen
        };
    }
    if ownership == Ownership::Bot {
        // A Hide Bot thread is its session's parent seat and answers it
        // itself (PRD Hide Bot 2 D-22, D-33), so the agent's own question,
        // approval or block calls no one here, nor does a View it opened,
        // and not even a person's turn calls from the row: the thread's own
        // line does (B17).
        return AgentGroup::Seen;
    }
    // Running work is never the operator's to read yet, whatever it opened:
    // a View to look at waits under the row's chip until the work stops.
    let running = activity == AgentActivity::Working || waiting;
    if let Ownership::HideAi {
        operator_turn,
        look_reads,
    } = ownership
    {
        // Its home shows the work's progress and result; the operator is
        // called out only for what the operator has to do: the agent's own
        // question or block, read like any row's, or the home's turn. For a
        // home that shows no result of its own, a View the agent opened is
        // the result, as any agent's is: in Working while the work runs and
        // to read once it stopped (operator decision 2026-12-03).
        return if operator_turn || blocked || (demand != AgentDemand::None && unread) {
            AgentGroup::NeedsYou
        } else if look_reads && look {
            if running {
                AgentGroup::Working
            } else {
                AgentGroup::Done
            }
        } else {
            AgentGroup::Seen
        };
    }
    // Only what the operator has to do is Needs You (operator decision
    // 2026-12-03): an unread question or approval, or a block. A View an
    // agent opened for them is something to read, not to do (`look` is
    // `axes::look_unread`): a stopped row with one stands with the finished
    // work to read, and a running one stays in Working with the View's chip,
    // until the operator reads the row (operator decision 2026-11-23).
    if blocked || (demand != AgentDemand::None && unread) {
        AgentGroup::NeedsYou
    } else if waiting {
        AgentGroup::Working
    } else if demand == AgentDemand::None
        && activity == AgentActivity::Stopped
        && completed
        && unread
    {
        AgentGroup::Done
    } else if activity == AgentActivity::Working {
        AgentGroup::Working
    } else if look {
        AgentGroup::Done
    } else {
        AgentGroup::Seen
    }
}

/// An intentionally closed execution has no live parent or unread demand.
/// Only an explicit sleep-id wake action can create its next execution.
pub(crate) fn dormant_group() -> AgentGroup {
    agent_group_for(
        AgentDemand::None,
        AgentActivity::Stopped,
        false,
        false,
        false,
        Ownership::Operator,
        false,
        false,
    )
}

/// The one short word a row shows. A reported completion the operator has not
/// read is `Done` when the label read the turn as finished and `Stopped` when
/// nothing judged it, so no word claims a finish nobody confirmed (D-03,
/// D-13); an ordinary stopped pane and a read completion are `Idle`. No view
/// ever shows an axis value, so nothing underscored can reach the screen. A
/// waiting row (`Waiting`) and one the label read as not finished
/// (`Unfinished`) are decided by the caller, which knows the rest of the row.
pub(crate) fn agent_status_code(
    demand: AgentDemand,
    activity: AgentActivity,
    start: AgentStart,
    completed: bool,
    unread: bool,
    finished: bool,
) -> AgentStatusCode {
    match demand {
        AgentDemand::Error => AgentStatusCode::Error,
        AgentDemand::Question => AgentStatusCode::Question,
        AgentDemand::Approval => AgentStatusCode::Approval,
        AgentDemand::None => match activity {
            AgentActivity::Working => AgentStatusCode::Working,
            AgentActivity::Stopped if start != AgentStart::Settled => AgentStatusCode::Starting,
            AgentActivity::Stopped if completed && unread && finished => AgentStatusCode::Done,
            AgentActivity::Stopped if completed && unread => AgentStatusCode::Stopped,
            AgentActivity::Stopped => AgentStatusCode::Idle,
            AgentActivity::Unknown if start != AgentStart::Settled => AgentStatusCode::Starting,
            AgentActivity::Unknown => AgentStatusCode::Unknown,
        },
    }
}

/// Closing this pane would interrupt running work or discard an unresolved
/// demand. Read state remains a presentation axis, so an unread completion or
/// an ordinary stopped pane cannot create a close prompt by itself. An agent
/// still starting with the operator's first prompt would drop that prompt.
pub(crate) fn agent_requires_close_confirmation(
    activity: AgentActivity,
    demand: AgentDemand,
    blocked: bool,
    start: AgentStart,
) -> bool {
    activity == AgentActivity::Working
        || demand != AgentDemand::None
        || blocked
        || start == AgentStart::Starting { first_prompt: true }
}

/// An activity-less pane cannot safely be described as idle in a destructive
/// confirmation. The caller must obtain a fresh status before it can close.
/// An agent still starting has reported nothing yet; what it may lose is
/// decided by its start alone (`agent_requires_close_confirmation`).
pub(crate) fn agent_requires_close_status_check(
    activity: AgentActivity,
    demand: AgentDemand,
    blocked: bool,
    start: AgentStart,
) -> bool {
    activity == AgentActivity::Unknown
        && demand == AgentDemand::None
        && !blocked
        && start == AgentStart::Settled
}

/// What a row's second line says, decided by the row's group (PRD D-06).
///
/// Rows that still concern the operator - the Needs You group and an unread
/// Done - keep their status word and add what the operator is being asked
/// for (`expected_reply`), or what happened (`progress`) when nothing is
/// asked. A working row shows only its progress: the mark already says it is
/// working. A row the operator has read, and a row whose activity is unknown,
/// say nothing more than their name, unless it still holds a request. With no sentence at all, a row that
/// would have shown one keeps the status word alone, so a pane with no label
/// plugin behind it still reads as it did before (PRD B6, B13).
///
/// A native question waiting now (`question`, see [`native_question_line`])
/// is what is being asked, in the agent's own words: it stands in for an
/// `expected_reply` the label has not made for this turn, and before a
/// `progress` that describes the work around the question rather than the
/// question itself. An `expected_reply` still wins, as the shorter "what to
/// do"; the worker clears it whenever the agent runs again, so one present
/// beside a waiting question was made for this turn.
///
/// A read stop the label found unfinished, or waiting on what nothing
/// proves (`kept`), keeps its progress in Seen: the work is still left (B7).
///
/// Returns whether the status word is drawn and the sentence beside it.
pub(crate) fn agent_second_line(
    group: AgentGroup,
    demand: AgentDemand,
    kept: bool,
    expected_reply: Option<&str>,
    question: Option<&str>,
    progress: Option<&str>,
) -> (bool, Option<String>) {
    let expected_reply = expected_reply.or(question);
    // An unresolved demand keeps its request whatever group the row sits in:
    // a read question in Seen and a delegated child's approval still say what
    // they are asking, so a view can keep that line until the request is
    // answered rather than until it is looked at (sidebar-agent-status B7).
    // Only a group that wanted a sentence falls back to the status word.
    let request = (demand != AgentDemand::None)
        .then(|| expected_reply.or(progress))
        .flatten();
    let sentence = match group {
        AgentGroup::NeedsYou | AgentGroup::Done => expected_reply.or(progress),
        AgentGroup::Working => request.or(progress),
        AgentGroup::Seen => {
            return (
                false,
                request.or(progress.filter(|_| kept)).map(str::to_owned),
            );
        }
    };
    // The word is the sentence's stand-in, never its prefix: the mark and the
    // group heading already say Question or Done, and the word beside a
    // sentence took the width the sentence needed (2026-09-18).
    match sentence {
        Some(sentence) => (false, Some(sentence.to_owned())),
        None => (true, None),
    }
}

/// The second line of a native question waiting now: the first line of
/// its text, one line and cut on a character boundary to the width of an
/// `expected_reply`, ending in `…` when cut. A plan waiting for approval has
/// none: its text is a document whose first line is whatever heading the
/// agent chose, not what is asked, so its row keeps the status word unless
/// the label says more. Content the read did not carry stays absent.
pub(crate) fn native_question_line(
    turn: Option<&hide_session::turns::UserTurnFact>,
) -> Option<String> {
    let turn = turn.filter(|turn| turn.kind == hide_session::turns::UserTurnKind::Question)?;
    first_line_cut(turn.content.as_ref()?.text())
}

/// The first line of `text`, one line and cut on a character boundary to
/// the width of an `expected_reply`, ending in `…` when cut.
pub(crate) fn first_line_cut(text: &str) -> Option<String> {
    use crate::sidebar::MAX_EXPECTED_REPLY_CHARS;
    let line = text
        .lines()
        .find_map(|line| crate::display_text::one_line(line, MAX_EXPECTED_REPLY_CHARS + 1))?;
    if line.chars().count() <= MAX_EXPECTED_REPLY_CHARS {
        return Some(line);
    }
    let mut cut: String = line.chars().take(MAX_EXPECTED_REPLY_CHARS - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('\u{2026}');
    Some(cut)
}

/// The one ordering every agent surface reads: the two sidebar views and the
/// agent switcher's candidate list.
///
/// Group order first, then most recent activity descending, then the order
/// the engine sent the rows in. The sort is stable, so that third key costs
/// nothing, and re-running it on an already ordered list is the identity
/// (engineering rule 11).
///
/// It runs after the read axis, never inside `project_agents`: a row's group
/// depends on whether the operator has read it, and a projection that has not
/// met the read record ledger treats every completion as unread. Ordinary idle
/// rows still stay Seen. The order Hide shows is Hide's own.
pub(crate) fn sort_agents(agents: &mut [SidebarAgentSnapshot]) {
    agents.sort_by(|left, right| {
        group_of(left)
            .rank()
            .cmp(&group_of(right).rank())
            .then_with(|| recent_first(&left.last_activity, &right.last_activity))
    });
}

/// Most recent activity first, by the rows' ordering keys
/// (`SidebarAgentSnapshot::last_activity`): thirteen digits of epoch
/// milliseconds sort above the engine's zero-padded sequence, so a row with a
/// time always stands above one with only a sequence. Every surface that
/// orders rows by recency, a phone's mixed devices included, compares with
/// this.
pub(crate) fn recent_first(left: &str, right: &str) -> std::cmp::Ordering {
    right.cmp(left)
}

pub fn group_of(agent: &SidebarAgentSnapshot) -> AgentGroup {
    let (demand, activity, unread) = axes_of(agent);
    agent_group_for(
        demand,
        activity,
        agent.completed,
        unread,
        agent.blocked,
        ownership_of(agent),
        agent.wait.is_some(),
        super::axes::look_unread(agent),
    )
}

/// Fills in every value the shell draws from the lifecycle axes.
///
/// Called again whenever the read axis moves, so the derived values can never
/// describe a different read state than the row they sit on.
pub(crate) fn derive_from_axes(agent: &mut SidebarAgentSnapshot) {
    super::axes::settle_wait(agent);
    // The turn's second step reads the wait just settled.
    super::agent_turn::settle(agent);
    agent.human_turn = human_lead(agent);
    // A person's turn holds the operator's row in Needs You until it is
    // settled, read or not, working or not (PRD ask-human D-07, B11); a
    // delegated child's rises to its root instead.
    // A Hide Bot thread's session's goes to the thread's own line (PRD
    // Hide Bot 2 B17).
    let human = agent.human_turn.is_some()
        && !matches!(ownership_of(agent), Ownership::Delegated | Ownership::Bot);
    let (demand, activity, unread) = axes_of(agent);
    // A question laid on the row leads it and counts what it laid behind
    // it; an unread row led by anything else counts the open questions the
    // operator already read behind its own news or ask.
    let stepped_back = super::axes::laid_ask_steps_back(agent);
    agent.asks_behind = if unread && (agent.laid_asks.is_empty() || stepped_back) {
        u32::try_from(agent.asks_read).unwrap_or(u32::MAX)
    } else {
        0
    };
    let waiting = agent.wait.is_some();
    let group = agent_group_for(
        demand,
        activity,
        agent.completed,
        unread,
        agent.blocked,
        ownership_of(agent),
        waiting,
        super::axes::look_unread(agent),
    );
    let raised = raise_calls(agent);
    // The operator's own to-do is handed back by its agent's rest or word, and
    // stays theirs until they answer, whether or not they read it.
    let handed_back = agent.todo.as_ref().is_some_and(|todo| {
        todo.said.is_some()
            || activity == AgentActivity::Stopped
                && matches!(group, AgentGroup::Done | AgentGroup::Seen)
    });
    let group = if raised || human || handed_back {
        AgentGroup::NeedsYou
    } else {
        group
    };
    agent.group = group.name().to_owned();
    agent.unlisted = !super::axes::listed_for_operator(agent);
    agent.look = look_of(agent, |agent| {
        // Where the row would stand with nothing to look at, which tells the
        // notifications a View to look at from the row's own ask.
        if raised || human || handed_back {
            return AgentGroup::NeedsYou;
        }
        agent_group_for(
            demand,
            activity,
            agent.completed,
            unread,
            agent.blocked,
            ownership_of(agent),
            waiting,
            false,
        )
    });
    agent.mark = RowMark::of(agent);
    // A row the operator still has to deal with is drawn bright; everything
    // already read or merely running is subdued.
    agent.emphasized = matches!(group, AgentGroup::NeedsYou | AgentGroup::Done);
    // A to-do handed back is not done: it asks to be looked at, or its agent
    // stopped.
    let holds = handed_back && !raised && !human && demand == AgentDemand::None;
    agent.status_code = if holds {
        let said = agent.todo.as_ref().is_some_and(|todo| todo.said.is_some());
        if said {
            AgentStatusCode::Question
        } else {
            AgentStatusCode::Stopped
        }
    } else if waiting && agent.raised.is_empty() {
        AgentStatusCode::Waiting
    } else {
        match stop_verdict(agent) {
            // The work it waited for died with its process: the row keeps
            // today's word for that, Stopped (status-marks B6).
            Some(StopVerdict::Unfinished) if super::axes::wake_vanished(agent) => {
                AgentStatusCode::Stopped
            }
            Some(StopVerdict::Unfinished) => AgentStatusCode::Unfinished,
            verdict => agent_status_code(
                demand,
                activity,
                agent.start,
                agent.completed,
                unread,
                verdict == Some(StopVerdict::Finished),
            ),
        }
    };
    let question = native_question_line(agent.user_turn.as_ref());
    // A question the core asks for the agent is said by its subject, never
    // by the label's sentence about the work around it; the agent's own
    // person's turn says where, ahead of its other asks (PRD ask-human D-21).
    let declared = agent
        .declared_human_turn
        .as_ref()
        .filter(|_| agent.human_turn.as_ref().is_some_and(|lead| lead.own));
    let said = agent
        .todo
        .as_ref()
        .and_then(|todo| todo.said.as_ref())
        .map(|said| said.text.as_str())
        .filter(|_| demand == AgentDemand::None);
    let (status_word_visible, detail) = if let Some(declared) = declared {
        (true, first_line_cut(&declared.place))
    } else if let Some(said) = said {
        // What a to-do's agent asks the operator to look at, in its words.
        (false, first_line_cut(said))
    } else if let Some(subject) = agent.ask_subject.as_ref().filter(|_| !stepped_back) {
        // A mission decision's line is also its sentence, which a surface
        // that does not know the subject draws instead (D-12).
        let line = match subject {
            crate::model::AskSubject::MissionDecision { line, .. } => first_line_cut(line),
            crate::model::AskSubject::MissionAttention { node, .. } => first_line_cut(node),
            crate::model::AskSubject::HumanTurn { place, .. } => first_line_cut(place),
            crate::model::AskSubject::OpenAsk { line, .. } => first_line_cut(line),
            crate::model::AskSubject::PlanReview { .. }
            | crate::model::AskSubject::InputUnconfirmed { .. }
            | crate::model::AskSubject::ChildUnanswered { .. }
            | crate::model::AskSubject::Screen { .. } => None,
        };
        (true, line)
    } else {
        agent_second_line(
            group,
            demand,
            stopped_unfinished(agent),
            agent.expected_reply.as_deref(),
            question.as_deref(),
            agent.progress.as_deref(),
        )
    };
    // A to-do's agent that rests with no summary of its turn says its own
    // last words.
    let detail = detail.or_else(|| {
        let last = agent.row_facts.as_ref()?.replies.last()?;
        first_line_cut(&last.head).filter(|_| handed_back)
    });
    agent.status_word_visible = status_word_visible;
    agent.detail = detail;
    // A finished turn's leftover tasks are said on its line (status-marks D-19).
    agent.background_left = if finished_verdict(agent) {
        super::axes::background_left(agent)
    } else {
        0
    };
    // So are the children still working under a finished turn not read yet.
    agent.children_left = if finished_verdict(agent) && agent.children_moving {
        agent.descendant_counts.working
    } else {
        0
    };
    // And the subagents its session still runs under it.
    agent.subagents_left = if finished_verdict(agent) && super::axes::subagents_running(agent) {
        agent.subagents
    } else {
        0
    };
    agent.wait_count = match agent.wait {
        Some(crate::model::AgentWait::Children) => agent.descendant_counts.working,
        Some(crate::model::AgentWait::Subagents) => agent.subagents,
        Some(crate::model::AgentWait::Background) => super::axes::background_left(agent),
        Some(crate::model::AgentWait::Reply) => agent.replies_in_progress,
        Some(crate::model::AgentWait::Checks) | None => 0,
    };
    agent.wait_subagents = super::axes::subagents_waited_on(agent);
    let closes_on = if rests_refused(agent) {
        AgentDemand::None
    } else {
        demand
    };
    agent.requires_close_confirmation =
        agent_requires_close_confirmation(activity, closes_on, agent.blocked, agent.start);
    agent.requires_close_status_check =
        agent_requires_close_status_check(activity, demand, agent.blocked, agent.start);
    // A sleeping agent keeps its group, order and read axis; only its mark
    // and word say that its process is gone until it is opened (PRD B10).
    if let Some(sleep) = &agent.sleep {
        agent.status_code = crate::agent_sleep::status_code(sleep);
    }
    agent.state = row_state(agent);
}

/// Whether the descendants raised to this root call the operator.
fn raise_calls(agent: &SidebarAgentSnapshot) -> bool {
    match ownership_of(agent) {
        // What rises to a Hide Bot thread's session is the thread's to
        // answer, a person's turn through the thread's own line (PRD Hide
        // Bot 2 B17, B19).
        Ownership::Bot => false,
        _ => !agent.raised.is_empty(),
    }
}

/// What an operator's own row says about the Views it opened that they have
/// not seen (PRD unseen-agent-views D-05, D-14). A delegated row's go up as its ancestors' signals instead (D-10),
/// and a home's row has none (D-18).
fn look_of(
    agent: &SidebarAgentSnapshot,
    otherwise: impl FnOnce(&SidebarAgentSnapshot) -> AgentGroup,
) -> Option<crate::model::LookSnapshot> {
    if ownership_of(agent) != Ownership::Operator {
        return None;
    }
    let newest = agent.unseen_views.first()?;
    Some(crate::model::LookSnapshot {
        group: otherwise(agent).name().to_owned(),
        count: u32::try_from(agent.unseen_views.len()).unwrap_or(u32::MAX),
        view_id: newest.view_id.clone(),
        label: newest.label.clone(),
        workspace_id: newest.workspace_id.clone(),
        checkout_id: newest.checkout_id.clone(),
    })
}

/// Re-derives every drawn value of a row whose sleep mark was just set.
pub fn rederive(agent: &mut SidebarAgentSnapshot) {
    derive_from_axes(agent);
}

/// What a row asks of the operator now, in the order the view draws its
/// groups (D-06).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RequestVerb {
    /// A question or an approval waits on the operator.
    Answer,
    /// The agent stopped and named what stopped it; clearing it is the
    /// operator's. It follows `Answer` (D-07).
    Blocked,
    /// A pull request's checks failed.
    Fix,
    /// A pull request is ready to review or merge.
    Review,
    /// The agent stopped before its work was done and nothing is left to
    /// wake it: an AI `unfinished`, a `waiting` the session cannot prove, or
    /// a block the operator has already read.
    Stopped,
    /// A finished turn, or a pull request settled since the last request,
    /// the operator has not looked at.
    Result,
    Working,
    /// Its pull request's checks, its descendants, or something it named.
    Waiting,
    #[default]
    Idle,
}

pub(crate) fn verb_of(
    row: &SidebarAgentSnapshot,
    pull_requests: &[AgentPullRequestSnapshot],
    result_opened: Option<u64>,
) -> RequestVerb {
    if row.blocked || (row.demand == "question" && row.unread) {
        return RequestVerb::Answer;
    }
    let failed = demand_of(row) == AgentDemand::Error;
    if failed && row.unread {
        return RequestVerb::Blocked;
    }
    if row.turn.phase == crate::model::TurnPhase::Working {
        return RequestVerb::Working;
    }
    let duty = || {
        pull_requests
            .iter()
            .filter(|pull_request| pull_request.live && pull_request.duty)
    };
    let open = |checks: &[PullRequestChecks]| {
        duty().any(|pull_request| {
            !pull_request.badge.is_settled() && checks.contains(&pull_request.checks)
        })
    };
    if open(&[PullRequestChecks::Failed]) {
        return RequestVerb::Fix;
    }
    if open(&[
        PullRequestChecks::Passing,
        PullRequestChecks::None,
        PullRequestChecks::Unknown,
    ]) {
        return RequestVerb::Review;
    }
    // Only the label analysis reads a turn as not finished (D-33); a row
    // without one never stops here. A block the operator has read stops here
    // too, keeping its cause.
    if stopped_unfinished(row) || failed {
        return RequestVerb::Stopped;
    }
    if open(&[PullRequestChecks::Pending]) {
        return RequestVerb::Waiting;
    }
    // A settled pull request is a result until the operator opens it.
    let unseen = |pull_request: &AgentPullRequestSnapshot| match result_opened {
        None => true,
        Some(opened) => pull_request
            .settled_at_unix_ms
            .is_some_and(|settled| settled > opened),
    };
    if (row.completed && row.unread)
        || duty().any(|pull_request| pull_request.badge.is_settled() && unseen(pull_request))
    {
        return RequestVerb::Result;
    }
    if row.wait.is_some() {
        return RequestVerb::Waiting;
    }
    RequestVerb::Idle
}

#[cfg(test)]
mod row_tests {
    use super::*;
    use crate::sidebar::{SessionSnapshotPayload, project_agents};
    use serde_json::json;

    fn row() -> SidebarAgentSnapshot {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"pane_id": "root", "agent": "claude", "agent_status": "idle", "state_change_seq": 1}]
        })).unwrap();
        project_agents(payload).agents.remove(0)
    }

    /// Operator decision 2026-12-03: Needs You holds only what the operator
    /// has to do, so a View an agent opened for them is something to read.
    /// While the agent works it stays in Working with its own mark (the
    /// View's chip under it); stopped, it is in Done with the `look` mark,
    /// counted with the rows to read and never as the turn; an unread
    /// question on the same row, or a to-do its agent handed back, is still
    /// the operator's turn.
    #[test]
    fn a_view_to_look_at_is_to_read_once_the_agent_stops_and_never_the_turn() {
        let of = |activity: &str, demand: &str, todo: Option<crate::model::TodoHold>| {
            let mut agent = row();
            agent.set_activity(activity);
            agent.demand = demand.into();
            agent.todo = todo;
            agent.unread = true;
            agent.unseen_views = vec![crate::model::UnseenViewFact {
                device_id: crate::node::TEST_NODE.into(),
                path: "/fixture/work".into(),
                view_id: "v1".into(),
                label: "report.html".into(),
                workspace_id: None,
                checkout_id: None,
                opened_unix_ms: 1,
                ancestors_read: false,
            }];
            crate::agent_state::rederive(&mut agent);
            let mut counts = crate::model::MarkCountsSnapshot::default();
            agent.mark.count_into(&mut counts);
            (
                agent.group,
                agent.mark,
                counts.turn,
                counts.unread,
                agent.look.is_some(),
            )
        };
        let derived = |activity: &str, demand: &str| of(activity, demand, None);
        use crate::agent_state::RowMark;
        assert_eq!(
            derived("working", "none"),
            ("working".into(), RowMark::Going, 0, 0, true)
        );
        assert_eq!(
            derived("stopped", "none"),
            ("done".into(), RowMark::Look, 0, 1, true)
        );
        assert_eq!(
            derived("stopped", "question"),
            ("needs_you".into(), RowMark::Turn, 1, 0, true)
        );
        assert_eq!(
            of(
                "stopped",
                "none",
                Some(crate::model::TodoHold { said: None })
            ),
            ("needs_you".into(), RowMark::Turn, 1, 0, true)
        );
    }

    /// One rest of a to-do's agent is one ask, by the word it handed the to-do
    /// back with or by the rest, whatever Hide AI then reads in its end, and
    /// the rest keeps its name once the to-do leaves the agent. A prompt on
    /// the screen is an ask of its own.
    #[test]
    fn a_to_dos_agent_that_rests_is_one_ask_whatever_is_read_in_its_end() {
        let keys = |said: Option<u64>, question: bool, blocked: bool, held: bool| {
            let mut agent = row();
            agent.set_activity("stopped");
            agent.turn.since_unix_ms = 9;
            (agent.unread, agent.completed, agent.blocked) = (true, true, blocked);
            agent.todo = held.then(|| crate::model::TodoHold {
                said: said.map(|at_unix_ms| crate::local_issues::Said {
                    text: "All three fit".into(),
                    at_unix_ms,
                }),
            });
            if question {
                agent.demand = "question".into();
                agent.own_asks.insert("missed-1-0".into());
                agent.row_facts = Some(crate::request_view::RowFacts {
                    end: Some(crate::labels::analysis::LabelEnd::Question),
                    end_since: Some(9),
                    ..Default::default()
                });
            }
            derive_from_axes(&mut agent);
            assert_eq!(agent.group, "needs_you");
            (agent.state.ask_keys, agent.state.rest_keys)
        };
        let of = |keys: &[&str]| keys.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>();
        let (rest, question) = (of(&["own:none@9"]), of(&["laid:missed-1-0"]));
        let names = of(&["own:none@9", "laid:missed-1-0"]);
        assert_eq!(keys(None, false, false, true), (rest.clone(), rest.clone()));
        assert_eq!(keys(None, true, false, true), (rest, names.clone()));
        assert_eq!(keys(Some(5), false, false, true).0, of(&["said:5"]));
        assert_eq!(keys(Some(5), true, false, true).0, of(&["said:5"]));
        assert_eq!(
            keys(None, true, false, false),
            (question.clone(), names),
            "an agent of no to-do rings for its question"
        );
        assert_eq!(keys(None, true, true, true), (question, of(&[])));
    }

    /// PRD automations B15: a View an automation run's agent opened is the
    /// run's result, in Working while the run works and to read once it
    /// stopped, as any agent's View is, since the automation's home shows no
    /// result of its own; it is never the operator's turn (operator decision
    /// 2026-12-03). Another Hide AI home's row stays Seen for it.
    #[test]
    fn a_view_an_automation_run_opened_is_to_read_and_another_homes_is_not() {
        let group = |look_reads, activity| {
            agent_group_for(
                AgentDemand::None,
                activity,
                true,
                false,
                false,
                Ownership::HideAi {
                    operator_turn: false,
                    look_reads,
                },
                false,
                true,
            )
        };
        assert_eq!(group(true, AgentActivity::Stopped), AgentGroup::Done);
        assert_eq!(group(true, AgentActivity::Working), AgentGroup::Working);
        assert_eq!(group(false, AgentActivity::Stopped), AgentGroup::Seen);
        assert!(
            crate::coordination::TaskKind::Automation
                .home()
                .is_some_and(|home| home.reads_on_look())
        );
        assert!(
            !crate::coordination::TaskKind::MemoryPromote
                .home()
                .is_some_and(|home| home.reads_on_look())
        );
    }

    /// mission-104 O-4: a once automation's run calls the operator by its
    /// end, on the automation's own line, so a View its agent opened does
    /// not bring its row to Needs You too; its own question still does.
    #[test]
    fn a_once_automation_runs_view_does_not_call_while_its_question_does() {
        let mut agent = row();
        agent.hide_ai = Some(crate::model::HideAiSnapshot {
            task: None,
            home: Some(crate::coordination::TaskHome::Automations),
            workspace_id: None,
            turn: None,
            once: false,
        });
        assert_eq!(
            super::super::axes::ownership_of(&agent),
            Ownership::HideAi {
                operator_turn: false,
                look_reads: true
            }
        );
        agent.hide_ai.as_mut().unwrap().once = true;
        let ownership = super::super::axes::ownership_of(&agent);
        assert_eq!(
            ownership,
            Ownership::HideAi {
                operator_turn: false,
                look_reads: false
            }
        );
        let group = |demand| {
            agent_group_for(
                demand,
                AgentActivity::Stopped,
                true,
                true,
                false,
                ownership,
                false,
                true,
            )
        };
        assert_eq!(group(AgentDemand::None), AgentGroup::Seen);
        assert_eq!(group(AgentDemand::Question), AgentGroup::NeedsYou);
    }

    // A root whose own AI question was read, with a raised descendant, asks
    // the descendant's ask, not its read question; a native question holds
    // until answered.
    #[test]
    fn a_read_ai_question_is_no_demand_while_a_native_one_still_is() {
        use super::super::escalation::Verb;
        let mut agent = row();
        agent.demand = "question".into();
        agent.unread = true;
        assert_eq!(demand_verb(&agent), Some(Verb::Answer));
        agent.unread = false;
        assert_eq!(demand_verb(&agent), None);
        agent.user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
        assert_eq!(demand_verb(&agent), Some(Verb::Answer));
    }

    fn raised(pane: &str, since: Option<u64>) -> super::super::escalation::RaisedAsk {
        super::super::escalation::RaisedAsk {
            verb: super::super::escalation::Verb::Approval,
            what: Some(format!("{pane} asks")),
            subject: None,
            raised_pane_id: pane.into(),
            origin_title: pane.into(),
            pane_id: pane.into(),
            title: pane.into(),
            agent_kind: "codex".into(),
            open_pane_id: pane.into(),
            open_device_id: None,
            since_unix_ms: since,
            unreceived_by: None,
            path: Vec::new(),
            checkout: None,
        }
    }

    // needs-you-cleanup D-13, B9: of everything waiting on the operator under
    // one root, the one asked first leads the row and the rest are `외 N건`:
    // raised descendants, the row's own ask, and the core's questions laid
    // behind it.
    #[test]
    fn the_oldest_ask_under_a_root_leads_and_the_rest_are_counted_behind_it() {
        use super::super::escalation::Verb;
        let decision = crate::model::AskSubject::MissionDecision {
            line: "Skip the check line?".into(),
            views: 0,
        };
        let mut agent = row();
        agent.group = "needs_you".into();
        agent.demand = "question".into();
        agent.unread = true;
        agent.user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
        // A mission decision laid at 200, a plan review behind it.
        agent.ask_subject = Some(decision.clone());
        agent.laid_since_unix_ms = Some(200);
        agent.laid_more = 1;
        agent.raised = vec![raised("child", Some(300)), raised("grandchild", Some(400))];
        let lead = |agent: &SidebarAgentSnapshot| {
            let state = row_state(agent);
            let ask = state.ask.unwrap();
            (ask.verb, ask.subject, ask.more, state.request_since)
        };
        // Own decision asked first: it leads, the two raises and the plan
        // review behind it.
        assert_eq!(
            lead(&agent),
            (Verb::Answer, Some(decision.clone()), 3, Some(200))
        );
        // A child that asked earlier leads instead, the count unchanged.
        agent.raised[0].since_unix_ms = Some(100);
        assert_eq!(lead(&agent), (Verb::Approval, None, 3, Some(100)));
        // An undated raise never outranks a dated own ask.
        agent.raised[0].since_unix_ms = None;
        assert_eq!(lead(&agent), (Verb::Answer, Some(decision), 3, Some(200)));
        // With no ask of its own the first raise leads, the other counted.
        agent.user_turn = None;
        agent.ask_subject = None;
        agent.laid_since_unix_ms = None;
        agent.laid_more = 0;
        agent.demand = "none".into();
        let state = row_state(&agent);
        assert_eq!(
            state.ask.map(|ask| (ask.what, ask.more)),
            Some((Some("child asks".to_owned()), 1))
        );
    }

    // agent-blocked-state B1 with agent-hierarchy-screens B14: a block in
    // Needs You is asked in no verb; its row and Sessions line carry the cause.
    #[test]
    fn a_block_in_needs_you_has_no_ask_and_its_cause_is_the_line() {
        let mut agent = row();
        agent.demand = "error".into();
        agent.group = "needs_you".into();
        agent.unread = true;
        agent.detail = Some("디스크가 가득 차 멈췄어요".into());
        let state = row_state(&agent);
        assert_eq!(state.ask, None);
        assert_eq!(
            state.line.map(|line| (line.text, line.mode)),
            Some(("디스크가 가득 차 멈췄어요".to_owned(), LineMode::Request))
        );
        assert_eq!(
            super::super::sessions::row(&agent).line.as_deref(),
            Some("디스크가 가득 차 멈췄어요")
        );
    }

    #[test]
    fn read_question_keeps_its_request_line_and_hue_without_operator_attention() {
        let mut agent = row();
        agent.demand = "question".into();
        agent.set_activity("stopped");
        agent.group = "seen".into();
        agent.emphasized = false;
        agent.unread = false;
        agent.detail = Some("  진행할까요?  ".into());
        agent.mark = RowMark::Turn;
        let state = row_state(&agent);
        assert!(!state.attention);
        assert_eq!(state.bucket, Bucket::Resting);
        assert_eq!(state.subtree, SubtreeState::Waiting);
        assert_eq!(state.search_tone, SearchTone::Attention);
        assert_eq!(
            state.line,
            Some(RowLine {
                text: "진행할까요?".into(),
                mode: LineMode::Request,
                tone: Tone {
                    kind: ToneKind::Warning,
                    read: true
                },
                pull_request: None,
                subject: None,
            })
        );
        assert_eq!(
            state.mark_tone,
            Tone {
                kind: ToneKind::Warning,
                read: true
            }
        );
        // A delegated child's question is its parent's to answer: no mark of
        // the operator's but the waiting ring, while its request keeps the
        // warning hue, dimmed (B24).
        agent.delegated = true;
        agent.lineage_depth = 1;
        agent.lineage_worktree_badge = Some("  feature  ".into());
        derive_from_axes(&mut agent);
        assert_eq!(agent.mark, RowMark::Waiting);
        let child = row_state(&agent);
        assert!(!child.root);
        assert!(!child.selection_emphasizes_title);
        assert_eq!(child.branch_badge.as_deref(), Some("feature"));
        assert_eq!(child.mark_tone.kind, ToneKind::Working);
        assert_eq!(child.chip_tone, state.chip_tone);
    }

    /// One meaning across surfaces (D-12): a waiting root is in progress on
    /// its mark, its chip and its search hit alike.
    #[test]
    fn a_waiting_root_is_in_progress_on_every_surface() {
        let mut agent = row();
        agent.group = "working".into();
        agent.set_activity("stopped");
        agent.emphasized = false;
        agent.unread = false;
        agent.wait = Some(crate::model::AgentWait::Children);
        agent.mark = RowMark::of(&agent);
        assert_eq!(agent.mark, RowMark::Waiting);
        let state = row_state(&agent);
        assert_eq!(state.mark_tone.kind, ToneKind::Working);
        assert_eq!(state.chip_tone.kind, ToneKind::Working);
        assert_eq!(state.search_tone, SearchTone::Working);
        assert_eq!(state.bucket, Bucket::Delegating);
        assert_eq!(state.link, LinkState::Working);
        assert!(state.working);
        assert!(!state.title_emphasized);
        assert!(state.selection_emphasizes_title);
    }

    /// B8: a block the operator has read leaves Needs You and keeps its turn
    /// mark and cause dimmed; it still counts as the operator's turn.
    #[test]
    fn a_read_block_keeps_its_mark_and_cause_dimmed_in_seen() {
        let mut agent = row();
        agent.demand = "error".into();
        agent.set_activity("stopped");
        agent.progress = Some("디스크 여유가 없어 검증을 못 함".into());
        agent.unread = true;
        derive_from_axes(&mut agent);
        assert_eq!(agent.group, "needs_you");
        assert_eq!(agent.mark, RowMark::Turn);
        assert!(!agent.state.mark_tone.read);
        assert_eq!(agent.state.attention_rank, 0);
        assert!(!agent.state.chip_tone.read);

        agent.unread = false;
        derive_from_axes(&mut agent);
        assert_eq!(agent.group, "seen");
        assert_eq!(agent.mark, RowMark::Turn);
        assert!(agent.state.mark_tone.read);
        assert_eq!(agent.status_code, AgentStatusCode::Error);
        assert_eq!(
            agent.detail.as_deref(),
            Some("디스크 여유가 없어 검증을 못 함")
        );
        assert_eq!(
            agent.state.chip_tone,
            Tone {
                kind: ToneKind::Warning,
                read: true
            }
        );
        let mut counts = crate::model::MarkCountsSnapshot::default();
        RowMark::of(&agent).count_into(&mut counts);
        assert_eq!((counts.turn, counts.unread), (1, 0));
    }

    /// D-10, B15: the operator's turn outranks progress, progress outranks a
    /// stop to read, and a stop's dot is green only on a finished verdict.
    #[test]
    fn precedence_is_the_turn_then_progress_then_a_stop_to_read() {
        use crate::labels::analysis::LabelEnd;
        let mut agent = row();
        agent.set_activity("stopped");
        agent.completed = true;
        agent.unread = true;
        agent.row_facts = Some(crate::request_view::RowFacts {
            end: Some(LabelEnd::Unfinished),
            ..Default::default()
        });
        derive_from_axes(&mut agent);
        assert_eq!(
            (agent.group.as_str(), agent.mark),
            ("done", RowMark::Unread)
        );
        assert_eq!(agent.status_code, AgentStatusCode::Unfinished);

        agent.wait = Some(crate::model::AgentWait::Children);
        derive_from_axes(&mut agent);
        assert_eq!(
            (agent.group.as_str(), agent.mark),
            ("working", RowMark::Waiting)
        );
        assert_eq!(agent.status_code, AgentStatusCode::Waiting);

        agent.demand = "error".into();
        agent.wait = None;
        derive_from_axes(&mut agent);
        assert_eq!(
            (agent.group.as_str(), agent.mark),
            ("needs_you", RowMark::Turn)
        );
    }

    /// An ask Hide AI read is one ask on whatever rest the agent stands, by the
    /// rest it was judged in. One the agent's own screen shows, and one no
    /// judgment dates, is named by where its turn stands.
    #[test]
    fn an_ask_hide_ai_read_is_named_by_the_rest_it_was_judged_in() {
        use crate::labels::analysis::LabelEnd;
        for (end, end_since, blocked, at) in [
            (LabelEnd::Question, Some(5), false, 5),
            (LabelEnd::Blocked, Some(5), false, 5),
            (LabelEnd::Blocked, None, false, 9),
            (LabelEnd::Done, Some(5), false, 9),
            (LabelEnd::Question, Some(5), true, 9),
        ] {
            let mut agent = row();
            agent.turn.since_unix_ms = 9;
            agent.blocked = blocked;
            agent.row_facts = Some(crate::request_view::RowFacts {
                end: Some(end),
                end_since,
                ..Default::default()
            });
            assert_eq!(own_key(&agent, "x"), format!("own:x@{at}"), "{end:?}");
        }
    }

    /// D-03, D-13, B4, B18: the dot to read is green only when the label read
    /// the turn as finished; work left, a wait nothing proves and a stop no
    /// label judged are plain, and none of them says Done.
    #[test]
    fn a_dot_to_read_is_green_only_on_a_finished_verdict() {
        use crate::labels::analysis::LabelEnd;
        let mut agent = row();
        agent.set_activity("stopped");
        agent.completed = true;
        agent.unread = true;
        let cases = [
            (Some(LabelEnd::Done), RowMark::Done, AgentStatusCode::Done),
            (
                Some(LabelEnd::Unfinished),
                RowMark::Unread,
                AgentStatusCode::Unfinished,
            ),
            // A wait nothing proves reads as work left (status-marks D-17).
            (
                Some(LabelEnd::Waiting),
                RowMark::Unread,
                AgentStatusCode::Unfinished,
            ),
            (None, RowMark::Unread, AgentStatusCode::Stopped),
        ];
        for (end, mark, code) in cases {
            agent.row_facts = end.map(|end| crate::request_view::RowFacts {
                end: Some(end),
                ..Default::default()
            });
            derive_from_axes(&mut agent);
            assert_eq!(
                (agent.group.as_str(), agent.mark, agent.status_code),
                ("done", mark, code),
                "{end:?}"
            );
        }
        // Read, the dot goes; work left keeps its word and its line (B7).
        agent.unread = false;
        agent.progress = Some("테스트 2개 남음".into());
        agent.row_facts = Some(crate::request_view::RowFacts {
            end: Some(LabelEnd::Unfinished),
            ..Default::default()
        });
        derive_from_axes(&mut agent);
        assert_eq!(
            (agent.mark, agent.status_code),
            (RowMark::Quiet, AgentStatusCode::Unfinished)
        );
        assert_eq!(
            agent.state.line.as_ref().map(|line| line.mode),
            Some(LineMode::Kept)
        );
    }

    /// status-marks D-16, B27, B28: a turn the label read as finished is to
    /// read as done, the tasks it left counted on its line; any other verdict,
    /// or none, keeps the row in progress on them.
    #[test]
    fn a_finished_turn_is_not_hidden_by_the_background_tasks_it_left() {
        use crate::labels::analysis::LabelEnd;
        let facts = |end| {
            Some(crate::request_view::RowFacts {
                end,
                record: crate::agent_state::agent_turn::Record::default().wake(2, 0, false),
                ..Default::default()
            })
        };
        let mut rows = vec![row()];
        rows[0].set_activity("stopped");
        rows[0].completed = true;
        rows[0].unread = true;
        rows[0].row_facts = facts(Some(LabelEnd::Done));
        crate::agent_state::apply_lineage(&mut rows, &[], &[]);
        let agent = &rows[0];
        assert_eq!(
            (
                agent.group.as_str(),
                agent.mark,
                agent.status_code,
                agent.wait,
                agent.background_left
            ),
            ("done", RowMark::Done, AgentStatusCode::Done, None, 2)
        );

        for end in [Some(LabelEnd::Waiting), Some(LabelEnd::Unfinished), None] {
            rows[0].row_facts = facts(end);
            crate::agent_state::apply_lineage(&mut rows, &[], &[]);
            let agent = &rows[0];
            assert_eq!(
                (
                    agent.group.as_str(),
                    agent.mark,
                    agent.status_code,
                    agent.wait,
                    agent.background_left
                ),
                (
                    "working",
                    RowMark::Waiting,
                    AgentStatusCode::Waiting,
                    Some(crate::model::AgentWait::Background),
                    0
                ),
                "{end:?}"
            );
            let line = agent.state.line.as_ref().expect("a waiting line");
            assert_eq!(line.mode, LineMode::Waiting, "{end:?}");
        }
    }

    /// Operator decision 2026-11-14: a resting agent whose subagents still
    /// run waits on them in Working, its wait counting them; a finished turn
    /// the operator has not read yet is not hidden by them and counts them
    /// left, and once read it waits on them again. A Claude Code subagent at
    /// rest is also one of its background tasks, and is counted once.
    #[test]
    fn a_resting_row_waits_on_its_subagents_until_they_end() {
        use crate::labels::analysis::LabelEnd;
        use crate::model::AgentWait;
        let mut rows = vec![row()];
        rows[0].set_activity("stopped");
        rows[0].completed = true;
        rows[0].subagents = 2;
        rows[0].row_facts = Some(crate::request_view::RowFacts {
            end: Some(LabelEnd::Done),
            record: crate::agent_state::agent_turn::Record::default().wake(2, 2, false),
            ..Default::default()
        });
        crate::agent_state::apply_lineage(&mut rows, &[], &[]);
        let said = |agent: &SidebarAgentSnapshot| {
            (
                agent.group.clone(),
                agent.mark,
                agent.wait,
                agent.wait_count,
                agent.subagents_left,
                agent.background_left,
            )
        };
        assert_eq!(
            said(&rows[0]),
            (
                "working".to_owned(),
                RowMark::Waiting,
                Some(AgentWait::Subagents),
                2,
                0,
                0
            )
        );
        // Resting or resolving it would end the subagents with its process.
        assert_eq!(
            rest_refusal(&rows[0]),
            Some(crate::model::AgentActionRefusal::Working)
        );
        assert!(crate::agent_state::sessions::resolve_refusal(&rows[0]).is_some());

        // The finished turn, not read yet, is to read; its line counts them.
        rows[0].own_unread = true;
        rows[0].answer_unread = true;
        rows[0].unread = true;
        derive_from_axes(&mut rows[0]);
        assert_eq!(
            said(&rows[0]),
            ("done".to_owned(), RowMark::Done, None, 0, 2, 0)
        );

        // Read, it waits on them again.
        rows[0].own_unread = false;
        rows[0].answer_unread = false;
        rows[0].unread = false;
        derive_from_axes(&mut rows[0]);
        assert_eq!(rows[0].wait, Some(AgentWait::Subagents));

        // The last one ending ends the wait; a task that is no subagent is
        // still waited on as background work.
        rows[0].subagents = 0;
        let facts = rows[0].row_facts.as_mut().unwrap();
        facts.end = Some(LabelEnd::Waiting);
        facts.record = crate::agent_state::agent_turn::Record::default().wake(1, 0, false);
        crate::agent_state::apply_lineage(&mut rows, &[], &[]);
        assert_eq!(
            (rows[0].wait, rows[0].wait_count),
            (Some(AgentWait::Background), 1)
        );
    }

    /// Mission-115 stop-restore: a turn launches a subagent while a shell it
    /// left in the background still runs. The hook counts the subagent at
    /// once; the session read that proves it comes a moment later. Until it
    /// does, the shell is still one background task, never none.
    #[test]
    fn a_subagent_the_hook_counts_before_the_read_never_hides_a_running_shell() {
        let mut rows = vec![row()];
        rows[0].set_activity("stopped");
        rows[0].subagents = 1;
        rows[0].row_facts = Some(crate::request_view::RowFacts {
            record: crate::agent_state::agent_turn::Record::default().wake(1, 0, false),
            ..Default::default()
        });
        crate::agent_state::apply_lineage(&mut rows, &[], &[]);
        assert_eq!(rows[0].turn.left.background, 1);
        // The read lands: the shell and the subagent, one of each.
        let facts = rows[0].row_facts.as_mut().unwrap();
        facts.record = crate::agent_state::agent_turn::Record::default().wake(2, 1, false);
        crate::agent_state::apply_lineage(&mut rows, &[], &[]);
        assert_eq!(
            (rows[0].turn.left.background, rows[0].turn.left.subagents),
            (1, 1)
        );
    }

    /// A delegated child resting on its subagents is work moving on below
    /// its root, which waits on it with both counts on its line.
    #[test]
    fn a_child_resting_on_its_subagents_keeps_its_root_waiting() {
        use crate::model::AgentWait;
        let mut root = row();
        root.pane_id = "root".into();
        root.set_activity("stopped");
        root.subagents = 1;
        root.lineage_session = Some("root-session".into());
        let mut child = row();
        child.pane_id = "child".into();
        child.set_activity("stopped");
        child.subagents = 3;
        child.spawned_from_pane_id = Some("root".into());
        child.declared_parent_session = Some("root-session".into());
        let mut rows = vec![root, child];
        crate::agent_state::apply_lineage(&mut rows, &[], &[]);
        assert_eq!(
            (rows[0].wait, rows[0].wait_count, rows[0].wait_subagents),
            (Some(AgentWait::Children), 1, 1)
        );
        assert_eq!(
            (rows[1].group.as_str(), rows[1].wait),
            ("working", Some(AgentWait::Subagents))
        );
    }

    /// A tree lists a child that waits on a reply or background work before
    /// one that is working, and both before a finished unread one.
    #[test]
    fn a_waiting_child_ranks_before_a_working_one() {
        let mut waiting = row();
        waiting.set_activity("stopped");
        waiting.completed = true;
        waiting.wait = Some(crate::model::AgentWait::Background);
        derive_from_axes(&mut waiting);
        let mut working = row();
        working.set_activity("working");
        derive_from_axes(&mut working);
        assert!(waiting.state.tree_rank < working.state.tree_rank);
        assert_eq!((waiting.state.tree_rank, working.state.tree_rank), (1, 2));
    }

    fn sleeping_row(wait: crate::model::AgentWait) -> SidebarAgentSnapshot {
        let mut sleeping = row();
        sleeping.set_activity("stopped");
        sleeping.completed = true;
        sleeping.wait = Some(wait);
        sleeping.sleep = Some(crate::model::AgentSleepSnapshot {
            state: crate::model::SleepState::Sleeping,
            reason: None,
            since_unix_ms: 1,
            progress: None,
            cause: None,
            wait: None,
        });
        sleeping
    }

    /// A sleeping child keeps its wait, but the moon is not work in progress:
    /// whatever it waits on, it stands behind a working sibling, so a parent's
    /// children chip leads with the working mark (unread: behind the working
    /// one and before the resting).
    #[test]
    fn a_sleeping_child_waiting_on_work_ranks_behind_a_working_one() {
        use crate::model::AgentWait;
        let mut working = row();
        working.set_activity("working");
        derive_from_axes(&mut working);
        for wait in [AgentWait::Checks, AgentWait::Background, AgentWait::Reply] {
            let mut read = sleeping_row(wait);
            read.unread = false;
            derive_from_axes(&mut read);
            assert_eq!(read.mark, RowMark::Asleep);
            assert!(read.wait.is_some(), "its wait itself is unchanged");
            assert_eq!(
                (read.state.tree_rank, working.state.tree_rank),
                (4, 2),
                "a read sleeper waiting on {wait:?}"
            );
            let mut unread = sleeping_row(wait);
            unread.unread = true;
            derive_from_axes(&mut unread);
            assert_eq!(
                (unread.state.tree_rank, working.state.tree_rank),
                (3, 2),
                "an unread sleeper waiting on {wait:?}"
            );
        }
    }

    /// The operator has to act on a sleeping child that asks or is raised, so
    /// it keeps the first rank, ahead of a working sibling.
    #[test]
    fn a_sleeping_child_that_asks_or_is_raised_ranks_first() {
        let mut working = row();
        working.set_activity("working");
        derive_from_axes(&mut working);

        let mut asking = sleeping_row(crate::model::AgentWait::Checks);
        asking.demand = "question".into();
        derive_from_axes(&mut asking);

        let mut raised_row = sleeping_row(crate::model::AgentWait::Checks);
        raised_row.raised = vec![raised("grandchild", Some(10))];
        derive_from_axes(&mut raised_row);

        let mut under = sleeping_row(crate::model::AgentWait::Checks);
        under.descendant_mark = Some(super::super::escalation::DescendantMark {
            kind: super::super::escalation::MarkKind::Raised,
            count: 1,
        });
        derive_from_axes(&mut under);

        for (name, agent) in [
            ("asking", &asking),
            ("raised", &raised_row),
            ("raised below", &under),
        ] {
            assert_eq!(agent.state.tree_rank, 0, "a sleeping child that is {name}");
            assert!(agent.state.tree_rank < working.state.tree_rank);
        }
    }

    /// status-marks D-25, B36: a row that waits on proven work draws the
    /// dashed ring and the agent working again draws the solid one; both
    /// count as one in-progress mark.
    #[test]
    fn a_waiting_row_draws_the_dashed_ring_and_counts_as_in_progress() {
        let mut agent = row();
        agent.set_activity("stopped");
        agent.completed = true;
        agent.wait = Some(crate::model::AgentWait::Background);
        derive_from_axes(&mut agent);
        assert_eq!(agent.mark, RowMark::Waiting);
        assert_eq!(serde_json::to_value(agent.mark).unwrap(), "waiting");
        let mut counts = crate::model::MarkCountsSnapshot::default();
        agent.mark.count_into(&mut counts);
        assert_eq!(counts.going, 1);
        assert_eq!(row_state(&agent).mark_tone.kind, ToneKind::Working);

        agent.set_activity("working");
        agent.completed = false;
        derive_from_axes(&mut agent);
        assert_eq!(agent.mark, RowMark::Going);
    }

    /// The phone draws a sleeping pane as the desktop does and refuses its
    /// input, so the core's own sleep state, its failure reason included,
    /// reaches the projection whole; an awake row carries none.
    #[test]
    fn the_phone_projection_carries_the_sleep_the_core_published() {
        let mut agent = row();
        let rest = json!({"navigator": {"agents": [&agent], "workspaces": []}});
        let phone = super::super::phone::project(&rest, "local");
        assert_eq!(phone.agents().next().expect("the awake row").sleep, None);

        agent.sleep = Some(crate::model::AgentSleepSnapshot {
            state: crate::model::SleepState::Failed,
            reason: Some("The conversation file is gone".into()),
            since_unix_ms: 7,
            progress: Some("파서를 나눴어요".into()),
            cause: None,
            wait: None,
        });
        derive_from_axes(&mut agent);
        let rest = json!({"navigator": {"agents": [&agent], "workspaces": []}});
        let phone = super::super::phone::project(&rest, "local");
        let sleep = phone
            .agents()
            .next()
            .and_then(|listed| listed.sleep.clone())
            .expect("the failed wake on the phone");
        assert_eq!(
            (
                sleep.state.as_str(),
                sleep.reason.as_deref(),
                sleep.since_unix_ms,
                sleep.progress.as_deref(),
            ),
            (
                "failed",
                Some("The conversation file is gone"),
                7,
                Some("파서를 나눴어요"),
            )
        );
    }

    /// status-marks D-21, B31: a sleeping agent keeps a moon and is counted on
    /// no badge, whatever its turn was.
    #[test]
    fn a_sleeping_row_draws_asleep_and_counts_on_no_badge() {
        let mut agent = row();
        agent.set_activity("stopped");
        agent.completed = true;
        agent.unread = true;
        agent.sleep = Some(crate::model::AgentSleepSnapshot {
            state: crate::model::SleepState::Sleeping,
            reason: None,
            since_unix_ms: 1,
            progress: None,
            cause: None,
            wait: None,
        });
        agent.progress = Some("파서를 나눴어요".into());
        derive_from_axes(&mut agent);
        assert_eq!(agent.mark, RowMark::Asleep);
        let mut counts = crate::model::MarkCountsSnapshot::default();
        agent.mark.count_into(&mut counts);
        assert_eq!(counts, crate::model::MarkCountsSnapshot::default());
        // It keeps its place in a tree and its class in a close list.
        assert_eq!(
            (agent.state.tree_rank, agent.state.subtree),
            (3, SubtreeState::Unread)
        );
        // The phone draws no line under it, as the sidebar does not.
        let rest = json!({"navigator": {"agents": [&agent], "workspaces": []}});
        let phone = super::super::phone::project(&rest, "local");
        let listed = phone
            .agents()
            .next()
            .expect("the sleeping row on the phone");
        assert_eq!(listed.line, None);

        // The operator's turn outranks the moon (D-10), and the phone draws
        // its ask as it would on any other row.
        agent.demand = "question".into();
        derive_from_axes(&mut agent);
        assert_eq!(agent.mark, RowMark::Turn);
        let rest = json!({"navigator": {"agents": [&agent], "workspaces": []}});
        let phone = super::super::phone::project(&rest, "local");
        let line = phone
            .agents()
            .next()
            .and_then(|listed| listed.line.clone())
            .expect("the ask's line on the phone");
        assert_eq!((line.mode.as_str(), line.tone), ("request", "warning"));
    }

    /// sidebar-quiet-mark-indent D-04, B5: an agent whose activity Hide cannot
    /// read draws the unknown mark, not the resting one, and counts on no
    /// badge; one that also asks the operator draws their turn.
    #[test]
    fn an_unreadable_activity_draws_unknown_and_a_resting_agent_quiet() {
        let mut agent = row();
        agent.set_activity("stopped");
        agent.unread = false;
        derive_from_axes(&mut agent);
        assert_eq!(
            (agent.mark, agent.status_code),
            (RowMark::Quiet, AgentStatusCode::Idle)
        );

        agent.set_activity("unknown");
        derive_from_axes(&mut agent);
        assert_eq!(
            (agent.mark, agent.status_code),
            (RowMark::Unknown, AgentStatusCode::Unknown)
        );
        let mut counts = crate::model::MarkCountsSnapshot::default();
        agent.mark.count_into(&mut counts);
        assert_eq!(counts, crate::model::MarkCountsSnapshot::default());

        agent.demand = "question".into();
        agent.unread = true;
        derive_from_axes(&mut agent);
        assert_eq!(agent.mark, RowMark::Turn);
    }

    /// status-marks B16, B31: a waking, a failed and an unknown row keep a
    /// line on the phone that says their state, as the sidebar's does.
    #[test]
    fn a_waking_failed_or_unknown_row_keeps_a_state_line_on_the_phone() {
        for code in [
            AgentStatusCode::Waking,
            AgentStatusCode::SleepFailed,
            AgentStatusCode::Unknown,
        ] {
            let mut agent = row();
            agent.progress = Some("파서를 나눴어요".into());
            derive_from_axes(&mut agent);
            agent.status_code = code;
            let rest = json!({"navigator": {"agents": [&agent], "workspaces": []}});
            let phone = super::super::phone::project(&rest, "local");
            let line = phone
                .agents()
                .next()
                .and_then(|listed| listed.line.clone())
                .unwrap_or_else(|| panic!("{code:?} keeps a line"));
            assert_eq!(
                (line.mode.as_str(), line.text.as_str(), line.tone),
                ("kept", "", "subtle"),
                "{code:?}"
            );
        }
    }

    /// D-07, D-08: a quiet row waiting on its pull request's checks is in
    /// progress and names it; the end of those checks is the news its line says.
    #[test]
    fn a_checks_wait_is_in_progress_and_its_end_is_news() {
        let mut agent = row();
        agent.set_activity("stopped");
        agent.completed = true;
        agent.unread = true;
        agent.checks_wait = Some(12);
        agent.wait = Some(crate::model::AgentWait::Checks);
        derive_from_axes(&mut agent);
        assert_eq!(
            (agent.group.as_str(), agent.mark),
            ("working", RowMark::Waiting)
        );
        let line = agent.state.line.clone().expect("a cause line");
        assert_eq!(
            (line.mode, line.text.as_str(), line.pull_request),
            (LineMode::Waiting, "", Some(12))
        );

        agent.wait = None;
        agent.checks_wait = None;
        agent.checks_ended = Some(crate::model::ChecksEnded {
            number: 12,
            passed: false,
        });
        derive_from_axes(&mut agent);
        assert_eq!(agent.group, "done");
        let line = agent.state.line.clone().expect("the checks' end");
        assert_eq!(
            (line.mode, line.pull_request, line.tone.kind),
            (LineMode::ChecksFailed, Some(12), ToneKind::Warning)
        );
    }
}
