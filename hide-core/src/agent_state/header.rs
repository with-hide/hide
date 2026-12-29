//! Quiet pane identity, why a pane's terminal is not live, and what waits on
//! the operator in it, from existing core facts.
//! No clock, I/O, delivery authority or terminal geometry lives here.
use crate::model::{PaneSnapshot, SidebarAgentSnapshot, SleepState, TerminalPaneSnapshot};
#[cfg(test)]
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "PaneHeader"))]
pub struct Header {
    /// Why the terminal is not live, drawn in the pane's body.
    pub notice: Option<Notice>,
    /// What waits on the operator in this pane, drawn on its second row.
    pub band: Option<Band>,
    /// This pane agent's own current working sentence; never a descendant's line.
    pub progress: Option<String>,
    pub working: bool,
    /// The request the second row leads with (PRD pane-last-request B1):
    /// present only while the row shows this turn, an ask, a raised ask, the
    /// agent working, waiting on children, subagents or background tasks, or
    /// a finished turn the operator has not looked at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<TurnRequest>,
    /// The turn finished and the operator has not looked at the pane since
    /// (B10); `progress` is then the label's result sentence, if any.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub finished: bool,
    /// The agent waits on its children: how many descendants work. The row
    /// then says `자식 N개 기다림` after the request, the words its sidebar
    /// row says, and never a child's own line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_on_children: Option<u32>,
    /// The agent rests while subagents run inside its session: how many.
    /// The row says `서브에이전트 N개 기다림`, or with children too, `자식 1개 ·
    /// 서브에이전트 2개 기다림`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_on_subagents: Option<u32>,
    /// A turn that waits, or finished and not looked at, left background
    /// tasks running: how many, by the turn's work left
    /// (`agent_turn::settle`). The row adds `백그라운드 N개 기다림`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_on_background: Option<u32>,
}

/// The shown request in one line, the label's summary or its own first line,
/// and its images, which the shell counts.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "PaneTurnRequest"))]
pub struct TurnRequest {
    pub text: Option<String>,
    pub images: u32,
}

/// The row's request, when the row has one.
fn turn_request(agent: &SidebarAgentSnapshot) -> Option<TurnRequest> {
    let view = agent.request.as_ref()?;
    let shown = view.request.as_ref()?;
    let text = view.request_summary.clone();
    (text.is_some() || shown.images > 0).then_some(TurnRequest {
        text,
        images: shown.images,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "PaneNoticeTone"))]
pub enum NoticeTone {
    Error,
    Warning,
    Muted,
}

/// The terminal's own state while it is not live: the device is away, the
/// terminal could not be restored, the agent sleeps, the stream ended or has
/// not started.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "PaneNotice"))]
pub struct Notice {
    pub kind: String,
    pub tone: NoticeTone,
    pub reason: Option<String>,
    pub since_unix_ms: Option<u64>,
    pub exit_code: Option<i32>,
}

/// What the second row asks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "PaneBandKind"))]
pub enum BandKind {
    Approval,
    Answer,
    Blocked,
    Stopped,
    Raised,
}

/// The operator's turn: the pane's own approval, answer, block or stop, or a
/// raised descendant's ask. It stays until it is answered or put away;
/// reading the pane changes nothing of it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "PaneBand"))]
pub struct Band {
    pub kind: BandKind,
    pub reason: Option<String>,
    pub since_unix_ms: Option<u64>,
    /// The pane the band opens: the raised descendant, or for a draft the
    /// parent holding it.
    pub action: Option<Action>,
    pub more: usize,
    /// A raised descendant's band (PRD D-43): the lead ask, whose verb, what,
    /// who and path the band draws; `more` counts the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raised: Option<super::escalation::RaisedAsk>,
    /// An Answer the core asks for the agent, which the shell words in
    /// place of `reason` (`AskSubject`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<crate::model::AskSubject>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "PaneBandAction"))]
pub struct Action {
    pub pane_id: String,
    pub label: String,
}

/// Why a device's helper link is away, when that is why a pane of the device
/// is unavailable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LinkWait {
    /// The core tries the link again by itself.
    Returns,
    /// The operator has not allowed the helper, or withdrew the consent.
    NeedsConsent,
}

/// A pane of a device whose helper link is away: a notice that says the pane
/// is unavailable says what the link waits for, so the pane no longer reads
/// as a failure the operator could do something about, or as one nothing can
/// fix.
pub(crate) fn waiting_on_link(mut header: Header, wait: LinkWait) -> Header {
    if let Some(notice) = header
        .notice
        .as_mut()
        .filter(|notice| notice.kind == "unavailable")
    {
        match wait {
            LinkWait::Returns => {
                notice.kind = "reconnecting".to_owned();
                notice.tone = NoticeTone::Muted;
            }
            LinkWait::NeedsConsent => {
                notice.kind = "helper_not_allowed".to_owned();
                notice.tone = NoticeTone::Warning;
            }
        }
    }
    header
}

pub(crate) fn of(
    pane: &PaneSnapshot,
    agent: Option<&SidebarAgentSnapshot>,
    transport: Option<&TerminalPaneSnapshot>,
    offline: Option<&str>,
) -> Header {
    let notice = |kind: &str, tone, reason, since_unix_ms, exit_code| {
        Some(Notice {
            kind: kind.to_owned(),
            tone,
            reason,
            since_unix_ms,
            exit_code,
        })
    };
    let notice = if let Some(name) = offline {
        notice(
            "device_offline",
            NoticeTone::Muted,
            Some(name.to_owned()),
            None,
            None,
        )
    } else if pane.failed_terminal_id.is_some() {
        notice("restore_failed", NoticeTone::Error, None, None, None)
    } else if let Some(sleep) = &pane.sleep {
        notice(
            &crate::schema::word(sleep.state),
            if sleep.state == SleepState::Failed {
                NoticeTone::Error
            } else {
                NoticeTone::Muted
            },
            sleep.reason.clone(),
            Some(sleep.since_unix_ms),
            None,
        )
    } else if let Some(transport) = transport {
        if transport.closed || transport.transport_state == "ended" {
            let failed = transport.exit_code.is_some_and(|code| code != 0);
            notice(
                if failed { "exit" } else { "terminated" },
                if failed {
                    NoticeTone::Error
                } else {
                    NoticeTone::Muted
                },
                None,
                None,
                transport.exit_code,
            )
        } else {
            match transport.transport_state.as_str() {
                "released" => notice("disconnected", NoticeTone::Muted, None, None, None),
                "closing" => notice("closing", NoticeTone::Muted, None, None, None),
                "unavailable" => notice("unavailable", NoticeTone::Error, None, None, None),
                "starting" | "connecting" | "reconnecting" => {
                    notice("starting", NoticeTone::Muted, None, None, None)
                }
                _ => None,
            }
        }
    } else {
        None
    };
    // A terminal that is not live takes no answer, so nothing waits in it.
    if notice.is_some() {
        return Header {
            notice,
            ..Header::default()
        };
    }
    let Some(agent) = agent else {
        return Header::default();
    };
    // A person's turn leads whatever else the pane or its descendants ask,
    // and its own stands on a working or blocked pane too (PRD ask-human
    // D-07, D-21, B15).
    let human = agent.human_turn.as_ref();
    let own = if human.is_some_and(|lead| lead.own) {
        Some(BandKind::Answer)
    } else {
        own_ask(agent)
    };
    // The pane's own approval, answer or unread block comes before a raised
    // descendant's ask; a block the operator has read and a stop come after
    // it, so a child's new ask is not hidden behind one already seen.
    // A person's turn raised below leads a parent between as it leads the
    // root (PRD ask-human D-21).
    let leads = match human {
        Some(lead) => lead.own,
        None if !agent.human_below.is_empty() => false,
        None => {
            matches!(own, Some(BandKind::Approval | BandKind::Answer))
                || agent.state.verb == super::RequestVerb::Blocked
        }
    };
    // A parent between the root and a declaring descendant draws the
    // person's turns raised below it, as the root does (PRD ask-human B15).
    let raised = if agent.raised.is_empty() {
        &agent.human_below
    } else {
        &agent.raised
    };
    if !leads && let Some(lead) = raised.first() {
        return Header {
            request: turn_request(agent),
            band: Some(Band {
                kind: BandKind::Raised,
                reason: None,
                since_unix_ms: lead.since_unix_ms,
                action: Some(Action {
                    pane_id: lead.open_pane_id.clone(),
                    label: lead.title.clone(),
                }),
                more: raised.len() - 1,
                raised: Some(lead.clone()),
                subject: None,
            }),
            ..Header::default()
        };
    }
    let Some(kind) = own else {
        let working = agent.state.verb == super::RequestVerb::Working;
        // A finished turn shows until the operator looks at the pane; a
        // pull request's result is its mark's, not the row's (B10, B11).
        let finished =
            agent.state.verb == super::RequestVerb::Result && agent.completed && agent.unread;
        // What the turn waits on and how much of it is left, the turn's own
        // answer (`agent_state::agent_turn::settle`).
        let turn = &agent.turn;
        let waiting = turn.phase == crate::model::TurnPhase::Waiting;
        let waits_on = |kinds: &[crate::model::TurnWait]| {
            waiting && turn.waits_on.is_some_and(|wait| kinds.contains(&wait))
        };
        let waiting_on_children = waits_on(&[crate::model::TurnWait::Children])
            .then_some(turn.left.children)
            .filter(|working| *working > 0);
        let waiting_on_subagents = waits_on(&[
            crate::model::TurnWait::Children,
            crate::model::TurnWait::Subagents,
        ])
        .then_some(turn.left.subagents)
        .filter(|subagents| *subagents > 0);
        let waiting_on_background = (waiting || finished)
            .then_some(turn.left.background)
            .filter(|background| *background > 0);
        let sentence = |line: Option<&str>| {
            line.map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
        };
        return Header {
            progress: if working {
                sentence(agent.progress.as_deref())
            } else if finished {
                sentence(
                    agent
                        .request
                        .as_ref()
                        .and_then(|request| request.line.as_deref()),
                )
            } else {
                None
            },
            working,
            request: (working
                || finished
                || waiting_on_children.is_some()
                || waiting_on_subagents.is_some()
                || waiting_on_background.is_some())
            .then(|| turn_request(agent))
            .flatten(),
            finished,
            waiting_on_children,
            waiting_on_subagents,
            waiting_on_background,
            ..Header::default()
        };
    };
    Header {
        request: turn_request(agent),
        band: Some(Band {
            kind,
            // An Answer says what the row's ask says (`detail`), so a native
            // question reads as itself here too, not as the label's line
            // about the work around it. An Approval has no command the core
            // read, and that line is not one, so it carries no reason.
            reason: match kind {
                _ if human.is_some() => None,
                BandKind::Answer => agent.detail.clone(),
                BandKind::Approval => None,
                _ => agent
                    .request
                    .as_ref()
                    .and_then(|request| request.line.clone()),
            },
            since_unix_ms: human.map_or(agent.state.request_since, |lead| lead.since_unix_ms),
            action: None,
            more: if kind == BandKind::Stopped {
                0
            } else {
                agent.raised.len()
            },
            raised: None,
            subject: match human {
                Some(lead) if lead.own => agent
                    .declared_human_turn
                    .as_ref()
                    .map(crate::model::DeclaredHumanTurn::subject),
                // What stopped it on a screen only a person ends says the
                // band's reason, whatever it asks.
                _ => agent.ask_subject.clone().filter(|subject| {
                    kind == BandKind::Answer
                        || matches!(subject, crate::model::AskSubject::Screen { .. })
                }),
            },
        }),
        ..Header::default()
    }
}

/// The pane's own turn, from its request verb (docs/status-model.md, Quiet
/// pane headers). A question the operator has read still waits for a reply,
/// as its row's mark does, so reading the pane does not take the band away;
/// a block the operator has read stays a block, read, as its row's `!` does,
/// and only work left is a stop.
fn own_ask(agent: &SidebarAgentSnapshot) -> Option<BandKind> {
    use super::RequestVerb;
    use super::escalation::Verb;
    // A move to another account that did not happen is said until the next
    // prompt, also over an agent that opened again at rest; what the agent
    // asks now, and its work, come first.
    let not_moved = || {
        (agent.turn.phase == crate::model::TurnPhase::Resting
            && agent
                .limit_stop
                .as_ref()
                .is_some_and(|stop| stop.failed.is_some()))
        .then_some(BandKind::Blocked)
    };
    match agent.state.verb {
        RequestVerb::Answer => Some(match super::turn::demand_verb(agent) {
            Some(Verb::Approval) => BandKind::Approval,
            _ => BandKind::Answer,
        }),
        RequestVerb::Blocked => Some(BandKind::Blocked),
        RequestVerb::Stopped if agent.demand == "error" => Some(BandKind::Blocked),
        RequestVerb::Stopped => not_moved().or(Some(BandKind::Stopped)),
        RequestVerb::Working => None,
        _ if agent.demand == "question" => Some(BandKind::Answer),
        _ => not_moved(),
    }
}
