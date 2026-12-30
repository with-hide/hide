//! The operator only receives delegated work that its parent cannot handle.
//! Doorbell and watch workers own the clocks; this reads their decisions.
#[cfg(test)]
use schemars::JsonSchema;
use std::collections::BTreeMap;

use serde::Serialize;

use crate::delivery::doorbell::Hold;
use crate::delivery::held::{HeldFor, held_for};
use crate::delivery::ledger::{Ledger, State};
use crate::model::SidebarAgentSnapshot;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    ParentBlocked,
    Draft,
    ChildBlocked,
    ObserverUnconfirmed,
    /// Hide typed the child's brief, or a letter's bell, and the child never
    /// recorded it, and its parent did not clear the screen that took it in
    /// time (`delivery::typed`).
    InputUnconfirmed,
    /// The child declared a step only a person can take (`hide agent
    /// ask-human`, PRD ask-human D-06): it skips the parent, which cannot
    /// sign in for it, whatever the child does meanwhile (D-07).
    HumanTurn,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AgentEscalation"))]
pub struct Escalation {
    pub cause: Cause,
    pub letter_id: Option<String>,
    pub since_unix_ms: Option<u64>,
}

/// How long a delegated child stays blocked before its lineage root is raised:
/// its parent is told at once (`runtime/blocked_children.rs`) and handles
/// what it can meanwhile. Two minutes would lose a prompt the native runtime
/// times out at two minutes (Claude Code's `rm` check, 2026-10-16).
pub(crate) const CHILD_BLOCKED_GRACE_MS: u64 = 60_000;

/// When a blocked child's grace ends: its block's start as the core first
/// read it (`SidebarAgentSnapshot::blocked_since_unix_ms`) plus the grace.
/// `None` for a row that is not blocked or carries no start. A child its
/// account's usage limit stopped is held the same.
pub(crate) fn grace_end(child: &SidebarAgentSnapshot) -> Option<u64> {
    child
        .blocked_since_unix_ms
        .filter(|_| child.blocked || super::stopped_at_limit(child))
        .map(|since| since.saturating_add(CHILD_BLOCKED_GRACE_MS))
}

/// What a row raises of its own whoever its parent is: a person's turn it
/// declared, and a block past its grace. A delegated child's rises to its
/// root (`of`); a mission worker standing as its own root, its Conductor
/// gone, raises them to its mission (`Runtime::mission_worker_panes`).
pub(crate) fn own(child: &SidebarAgentSnapshot, now: u64) -> Option<Escalation> {
    if let Some(declared) = &child.declared_human_turn {
        return Some(Escalation {
            cause: Cause::HumanTurn,
            letter_id: None,
            since_unix_ms: Some(declared.since_unix_ms),
        });
    }
    // The parent has the grace to answer it; meanwhile the other causes keep
    // their own clocks.
    grace_end(child)
        .is_some_and(|end| now >= end)
        .then_some(Escalation {
            cause: Cause::ChildBlocked,
            letter_id: None,
            since_unix_ms: child.blocked_since_unix_ms,
        })
}

pub(crate) fn of(
    child: &SidebarAgentSnapshot,
    ledger: Option<&Ledger>,
    holds: &BTreeMap<String, Hold>,
    now: u64,
) -> Option<Escalation> {
    let Some(parent) = child
        .lineage_parent_pane_id
        .as_deref()
        .filter(|_| child.delegated)
    else {
        // A row no parent answers for raises only an observer's warning
        // nobody read (operator decision 2026-12-03): to itself, since it
        // stands as its own root.
        return ledger
            .and_then(|ledger| unconfirmed_watch(child, ledger, None))
            .map(observer_unconfirmed);
    };
    if let Some(own) = own(child, now) {
        return Some(own);
    }
    if child.turn.phase == crate::model::TurnPhase::Working {
        return None;
    }
    // The core lays it only once the parent had its grace to clear it.
    if matches!(
        child.ask_subject,
        Some(crate::model::AskSubject::InputUnconfirmed { .. })
    ) {
        return Some(Escalation {
            cause: Cause::InputUnconfirmed,
            letter_id: None,
            since_unix_ms: child.laid_since_unix_ms,
        });
    }
    let ledger = ledger?;
    // Its observer, the parent, did not look at its warning within the hour.
    if let Some(watch) = unconfirmed_watch(child, ledger, Some(parent)) {
        return Some(observer_unconfirmed(watch));
    }
    for letter in &ledger.letters {
        if matches!(
            letter.state,
            State::Acknowledged | State::Cancelled | State::Expired
        ) || child
            .declared_parent_session
            .as_ref()
            .is_some_and(|session| letter.recipient.session.as_ref() != Some(session))
            || ledger.letters.iter().any(|answer| {
                answer.reply_to.as_deref() == Some(&letter.id)
                    && answer.sender.same_identity(&letter.recipient)
            })
        {
            continue;
        }
        let cause = {
            if letter.sender.pane_id != child.pane_id
                || letter.sender.session != child.lineage_session
                || letter.recipient.pane_id != parent
                || !matches!(letter.kind.as_str(), "request" | "block")
                || took_up_request_after(child, letter.created_at_unix_ms)
            {
                continue;
            }
            if letter.state != State::Pending {
                continue;
            }
            match holds.get(&letter.id).copied().and_then(held_for) {
                Some(HeldFor::Approval) => Cause::ParentBlocked,
                Some(HeldFor::Draft) => Cause::Draft,
                // The parent's pane is too narrow or covered to read its
                // input: the pane's own letters mark says so, and nothing
                // the child raises would widen it.
                Some(HeldFor::Unreadable) | None => continue,
            }
        };
        return Some(Escalation {
            cause,
            letter_id: Some(letter.id.clone()),
            since_unix_ms: Some(letter.created_at_unix_ms),
        });
    }
    None
}

/// The watch on `child` whose observer did not look at its first warning
/// of this quiet episode within the hour, so the operator's turn holds it
/// (`delivery::human::claim` marks it): one its parent started, for a
/// delegated child (`parent`), or any for a row no parent answers for.
fn unconfirmed_watch<'a>(
    child: &SidebarAgentSnapshot,
    ledger: &'a Ledger,
    parent: Option<&str>,
) -> Option<&'a crate::delivery::watch::Watch> {
    ledger.watches.iter().find(|watch| {
        watch.operator_notified
            && watch.target.pane_id == child.pane_id
            && watch.target.session == child.lineage_session
            && parent.is_none_or(|parent| {
                watch.parent.pane_id == parent
                    && child
                        .declared_parent_session
                        .as_ref()
                        .is_none_or(|session| watch.parent.session.as_ref() == Some(session))
            })
    })
}

fn observer_unconfirmed(watch: &crate::delivery::watch::Watch) -> Escalation {
    Escalation {
        cause: Cause::ObserverUnconfirmed,
        letter_id: None,
        since_unix_ms: watch.first_warning_at_unix_ms,
    }
}

/// Whether the child's session took up a request written after `at`: a new
/// turn means the child moved on without the answer, so its letter no longer
/// raises it, however the turn ends. The time is the session's own record,
/// which the label store keeps across restarts (and reads again for a
/// device), never this daemon's view of the pane: a wake of the agent's
/// runtime or a flap of its screen is no request.
pub(crate) fn took_up_request_after(child: &SidebarAgentSnapshot, at: u64) -> bool {
    child.row_facts.as_ref().is_some_and(|facts| {
        [&facts.operator_request, &facts.other_request]
            .into_iter()
            .flatten()
            .any(|request| request.at_unix_ms > at)
    })
}

impl RaisedAsk {
    /// Whether it is a person's turn a descendant declared.
    pub(crate) fn human_turn(&self) -> bool {
        matches!(
            self.subject,
            Some(crate::model::AskSubject::HumanTurn { .. })
        )
    }
}

/// What the operator does about one raised descendant, in the order a root
/// shows them: an approval first, then an answer, a confirmation, a draft.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "RaiseVerb"))]
pub enum Verb {
    Approval,
    Answer,
    Confirm,
    Draft,
}

impl Cause {
    /// `ParentBlocked` has no verb: the blocked parent's own approval stands
    /// for it (a raised child's `ChildBlocked`, or the root's own demand).
    pub(crate) fn verb(self) -> Option<Verb> {
        match self {
            Cause::ChildBlocked => Some(Verb::Approval),
            Cause::InputUnconfirmed | Cause::HumanTurn => Some(Verb::Answer),
            Cause::ObserverUnconfirmed => Some(Verb::Confirm),
            Cause::Draft => Some(Verb::Draft),
            Cause::ParentBlocked => None,
        }
    }
}

/// One raised descendant as its lineage root shows it (with-hide/hide-private
/// docs/task-identity.md, Delegated escalation): the verb, what to do, who asks, where Open goes and
/// since when. `what` is absent when no label line or letter says it; the
/// shell then words the verb's own fallback.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct RaisedAsk {
    pub verb: Verb,
    pub what: Option<String>,
    /// A question the core asks for the raised descendant (`AskSubject`),
    /// which the shell words in place of `what`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<crate::model::AskSubject>,
    /// The raised descendant itself, where a tree draws the ask.
    pub raised_pane_id: String,
    /// The raised descendant's title, even when a draft names its parent as the holder.
    pub origin_title: String,
    /// The agent the band names: the raised descendant, or for a draft the
    /// parent whose input holds it.
    pub pane_id: String,
    pub title: String,
    pub agent_kind: String,
    /// The pane Open goes to: the raised descendant, or the parent holding a draft.
    pub open_pane_id: String,
    /// The device that pane is on, read from its id by the one address owner
    /// (`crate::address`); absent for the core's own node. A device that is
    /// not connected publishes no rows to look the pane up in, so the ask
    /// names its device itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_device_id: Option<String>,
    pub since_unix_ms: Option<u64>,
    /// For an answer: the parent that has not received the letter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreceived_by: Option<String>,
    /// Titles from the root to the agent named, for the name's hover.
    pub path: Vec<String>,
    pub checkout: Option<String>,
}

/// Lifts every raised descendant to its lineage root (PRD D-10, D-27): the
/// root's asks, lead first, and each row's descendant mark. Rows are the
/// session rows in projection order; `letters` reads a letter's first line.
/// A row in `mission_workers` (a mission node's worker pane) is never lifted:
/// what it asks is its mission's, on the mission's one 내 차례 row
/// (`runtime::mission_asks`), and its Conductor's row does not say it again.
pub(crate) fn lift(
    rows: &mut [SidebarAgentSnapshot],
    mission_workers: &std::collections::HashSet<String>,
    letter_line: impl Fn(&str) -> Option<String>,
) {
    use std::collections::HashMap;
    let index: HashMap<String, usize> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| (row.pane_id.clone(), i))
        .rev()
        .collect();
    let parent_of = |i: usize| -> Option<usize> {
        rows[i]
            .lineage_parent_pane_id
            .as_deref()
            .and_then(|parent| index.get(parent).copied())
            .filter(|&p| p != i)
    };
    // Ancestors nearest first, bounded by the row count against a cycle.
    let ancestors = |i: usize| -> Vec<usize> {
        let mut chain = Vec::new();
        let mut at = i;
        while let Some(parent) = parent_of(at) {
            if chain.contains(&parent) || chain.len() > rows.len() {
                break;
            }
            chain.push(parent);
            at = parent;
        }
        chain
    };
    let mut asks: HashMap<usize, Vec<RaisedAsk>> = HashMap::new();
    let mut human_below: HashMap<usize, Vec<RaisedAsk>> = HashMap::new();
    let mut raised_below: HashMap<usize, usize> = HashMap::new();
    let mut working_below: HashMap<usize, usize> = HashMap::new();
    // The most recently changed unfinished descendant under each ancestor.
    let mut latest_working: HashMap<usize, usize> = HashMap::new();
    for i in 0..rows.len() {
        let chain = ancestors(i);
        if super::agent_turn::unfinished(&rows[i]) {
            for &a in &chain {
                *working_below.entry(a).or_default() += 1;
                let latest = latest_working.entry(a).or_insert(i);
                if rows[i].changed_at_unix_ms > rows[*latest].changed_at_unix_ms {
                    *latest = i;
                }
            }
        }
        let Some(escalation) = rows[i].escalation.as_ref() else {
            continue;
        };
        if mission_workers.contains(&rows[i].pane_id) {
            continue;
        }
        let Some(verb) = escalation.cause.verb() else {
            continue;
        };
        // A child blocked on a native question asks for an answer, as its own
        // row does (`turn::demand_verb`), not for an approval.
        let verb = match escalation.cause {
            // A used-up limit has nothing to approve, seen or not.
            Cause::ChildBlocked if super::stopped_at_limit(&rows[i]) => Verb::Answer,
            Cause::ChildBlocked => super::turn::demand_verb(&rows[i]).unwrap_or(verb),
            _ => verb,
        };
        // A delegated row raises to its lineage root; a row no parent
        // answers for (`of`: an observer's warning nobody read) stands as
        // its own root and raises to itself.
        let chain = if rows[i].delegated { chain } else { Vec::new() };
        let root = chain.last().copied().unwrap_or(i);
        for &a in &chain {
            *raised_below.entry(a).or_default() += 1;
        }
        let row = &rows[i];
        let parent = chain.first().map(|&p| &rows[p]);
        let named = if verb == Verb::Draft {
            parent.unwrap_or(row)
        } else {
            row
        };
        let label_line = |row: &SidebarAgentSnapshot| {
            row.request
                .as_ref()
                .and_then(|request| request.line.clone())
                .or_else(|| row.progress.clone())
        };
        // A child stopped on a screen only a person ends rises said by what
        // stopped it, whatever verb it rises with, never by the label's line
        // about the turn before.
        let screen = row.ask_subject.clone().filter(|subject| {
            escalation.cause == Cause::ChildBlocked
                && matches!(subject, crate::model::AskSubject::Screen { .. })
        });
        let what = match verb {
            _ if screen.is_some() => None,
            Verb::Approval | Verb::Confirm => label_line(row),
            // A question the core asks for the child is said by its
            // subject, never by the label's line about the work around it.
            Verb::Answer if escalation.cause == Cause::HumanTurn => None,
            Verb::Answer
                if matches!(
                    escalation.cause,
                    Cause::ChildBlocked | Cause::InputUnconfirmed
                ) && row.ask_subject.is_some() =>
            {
                None
            }
            Verb::Answer if escalation.cause == Cause::ChildBlocked => {
                row.detail.clone().or_else(|| label_line(row))
            }
            Verb::Answer => escalation.letter_id.as_deref().and_then(&letter_line),
            Verb::Draft => None,
        };
        let named_at = index[&named.pane_id];
        let path = ancestors(named_at)
            .iter()
            .rev()
            .map(|&a| rows[a].identity_label.clone())
            .chain(std::iter::once(named.identity_label.clone()))
            .collect();
        let ask = RaisedAsk {
            verb,
            what,
            subject: match escalation.cause {
                _ if screen.is_some() => screen,
                Cause::HumanTurn => row
                    .declared_human_turn
                    .as_ref()
                    .map(crate::model::DeclaredHumanTurn::subject),
                Cause::ChildBlocked | Cause::InputUnconfirmed if verb == Verb::Answer => {
                    row.ask_subject.clone()
                }
                _ => None,
            },
            raised_pane_id: row.pane_id.clone(),
            origin_title: row.identity_label.clone(),
            pane_id: named.pane_id.clone(),
            title: named.identity_label.clone(),
            agent_kind: named.agent_kind.clone(),
            open_pane_id: named.pane_id.clone(),
            open_device_id: crate::address::pane_device(&named.pane_id).map(str::to_owned),
            since_unix_ms: escalation.since_unix_ms,
            // Only a letter can wait unreceived; a child's own native
            // question was never sent to its parent.
            unreceived_by: (verb == Verb::Answer
                && !matches!(
                    escalation.cause,
                    Cause::ChildBlocked | Cause::InputUnconfirmed | Cause::HumanTurn
                ))
            .then(|| parent.map(|p| p.identity_label.clone()))
            .flatten(),
            path,
            checkout: named.checkout_label.clone(),
        };
        if ask.human_turn() {
            for &middle in &chain[..chain.len() - 1] {
                human_below.entry(middle).or_default().push(ask.clone());
            }
        }
        asks.entry(root).or_default().push(ask);
    }
    let working_lines: HashMap<usize, Option<String>> = latest_working
        .into_iter()
        .map(|(a, i)| {
            let row = &rows[i];
            (
                a,
                row.request
                    .as_ref()
                    .and_then(|request| request.line.clone())
                    .or_else(|| row.progress.clone()),
            )
        })
        .collect();
    for (i, row) in rows.iter_mut().enumerate() {
        row.descendant_line = working_lines.get(&i).cloned().flatten();
        let mut raised = asks.remove(&i).unwrap_or_default();
        // A person's turn leads, oldest first, then the rest by verb (PRD
        // ask-human D-20, D-21).
        raised.sort_by_key(|ask| (!ask.human_turn(), ask.verb, ask.since_unix_ms));
        row.raised = raised;
        let mut below = human_below.remove(&i).unwrap_or_default();
        below.sort_by_key(|ask| ask.since_unix_ms);
        row.human_below = below;
        row.descendant_mark = match (raised_below.get(&i), working_below.get(&i)) {
            (Some(&count), _) => Some(DescendantMark {
                kind: MarkKind::Raised,
                count,
            }),
            (None, Some(&count)) => Some(DescendantMark {
                kind: MarkKind::Working,
                count,
            }),
            (None, None) => None,
        };
    }
}

/// Whether a delegated child waits on its parent's answer: its turn is asking
/// the operator's kind of question, which is the core's one answer
/// (`TurnProjection::operator_wait`, carried on the row as `turn.asks`): a
/// native question or plan approval, or a turn the session read holds as
/// waiting, which the doorbell, the screen axes and the tool-letter handover
/// read too. Whether keys can be typed (a permission prompt) is a separate
/// guard of the delivery, not part of waiting. A question the core laid on
/// the row (a plan review, a mission's ask, input Hide typed and it did not
/// confirm) is the operator's or Hide's, not its parent's.
fn waits_on_parent(child: &SidebarAgentSnapshot) -> bool {
    use crate::model::{TurnAsk, TurnPhase};
    child.ask_subject.is_none()
        && child.turn.phase != TurnPhase::Working
        && child.turn.asks == Some(TurnAsk::Question)
}

/// Whether a letter of `parent` reached `child` after `since`, by the
/// delivery ledger's own receipt: taken in, not merely sent or acknowledged.
fn answered(ledger: &Ledger, parent: &str, child: &SidebarAgentSnapshot, since: u64) -> bool {
    ledger.letters.iter().any(|letter| {
        // The ledger names a pane as the rows do, another device's scoped to
        // it (`Runtime::observe_delivery`), as `of` compares them too.
        letter.sender.pane_id == parent
            && letter.recipient.pane_id == child.pane_id
            && letter.recipient.session == child.lineage_session
            && letter.created_at_unix_ms >= since
            && letter.intake_confirmed()
    })
}

/// Words the ask of a parent that rests while a delegated child waits on its
/// answer: who did not do what, never the parent's remaining work. A child
/// waits when it stopped on a question (`waits_on_parent`) and no letter of
/// the parent reached it since it asked, by the delivery ledger's own
/// reading of intake; the oldest such child is named, wherever it runs. It
/// lays `AskSubject::ChildUnanswered` on this machine's parent only where
/// that parent's own question is the ask its row leads with (no person's
/// turn, no raised ask that leads it, no question of the core's laid), so the
/// row's ask, its line, its notice and the phone say the one selected value.
/// A parent in Needs You only for its child's raised question or block says
/// that ask, the child's own words, and needs no wording of its own.
pub(crate) fn lay_unanswered(rows: &mut [SidebarAgentSnapshot], ledger: Option<&Ledger>) {
    use crate::model::{AskSubject, TurnPhase};
    // The rows keep what a pass lays, so it is laid again each time; letters
    // are this machine's, so only its own rows are parents here.
    let here = |row: &SidebarAgentSnapshot| !crate::address::is_device_scoped(&row.pane_id);
    for row in rows.iter_mut().filter(|row| here(row)) {
        if matches!(row.ask_subject, Some(AskSubject::ChildUnanswered { .. })) {
            row.ask_subject = None;
        }
    }
    let Some(ledger) = ledger else {
        return;
    };
    // Every child waiting on a parent, oldest question first.
    let mut waiting: BTreeMap<String, Vec<(u64, String, String)>> = BTreeMap::new();
    for child in rows
        .iter()
        .filter(|row| row.delegated && waits_on_parent(row))
    {
        let (Some(parent), Some(since)) = (
            child.lineage_parent_pane_id.as_deref(),
            child
                .request
                .as_ref()
                .map(|request| request.verb_since_unix_ms),
        ) else {
            continue;
        };
        if !answered(ledger, parent, child, since) {
            waiting.entry(parent.to_owned()).or_default().push((
                since,
                child.pane_id.clone(),
                child.identity_label.clone(),
            ));
        }
    }
    for row in rows.iter_mut().filter(|row| here(row)) {
        let Some(mut children) = waiting.remove(&row.pane_id) else {
            continue;
        };
        if !matches!(row.turn.phase, TurnPhase::Resting | TurnPhase::Asking)
            || row.declared_human_turn.is_some()
            || row.raised.iter().any(RaisedAsk::human_turn)
        {
            continue;
        }
        children.sort();
        let leading_raise = !row.raised.is_empty()
            && (super::turn::demand_verb(row).is_none() || super::turn::raised_leads(row));
        if leading_raise {
            // The child's own question raised to the parent leads: that ask
            // names the child, and pressing it opens the child, where the
            // operator answers it. Another raised ask that leads is left as
            // it is, and so is the parent's own question of the core's.
            let lead = &mut row.raised[0];
            if let Some((_, _, child)) = children
                .into_iter()
                .find(|(_, pane, _)| *pane == lead.raised_pane_id)
                .filter(|_| lead.subject.is_none() && lead.verb == Verb::Answer)
            {
                lead.subject = Some(AskSubject::ChildUnanswered {
                    child,
                    answer_here: true,
                });
                lead.what = None;
            }
        } else if row.ask_subject.is_none() && super::turn::demand_verb(row) == Some(Verb::Answer) {
            let (_, _, child) = children.swap_remove(0);
            row.ask_subject = Some(AskSubject::ChildUnanswered {
                child,
                answer_here: false,
            });
        }
    }
}

/// The one mark a folded parent wears for its descendants (PRD D-40): the
/// raised ones if any, else the working ones, else none.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DescendantMark {
    pub kind: MarkKind,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "DescendantMarkKind"))]
pub enum MarkKind {
    Raised,
    Working,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::{Actor, mailbox};
    use crate::sidebar::{SessionSnapshotPayload, project_agents};
    use serde_json::json;

    /// A time past every fixture's grace: a fixture child's block, when it
    /// has one, started at 0, as the projection lays it
    /// (`runtime/blocked_children.rs`).
    const LATER: u64 = CHILD_BLOCKED_GRACE_MS;

    fn child() -> SidebarAgentSnapshot {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"pane_id":"child", "agent":"codex", "agent_status":"done", "state_change_seq":1}
        ]}))
        .unwrap();
        let mut row = project_agents(payload).agents.remove(0);
        row.delegated = true;
        row.lineage_parent_pane_id = Some("parent".into());
        row.lineage_session = Some("child-session".into());
        row.declared_parent_session = Some("parent-session".into());
        row.blocked_since_unix_ms = Some(0);
        row
    }

    /// A delegated child of `kind` that engine reports as `status` and whose
    /// session says it waits for the operator.
    fn waiting_child(kind: &str, status: &str) -> SidebarAgentSnapshot {
        let mut payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"pane_id":"child", "agent":kind, "agent_status":status, "state_change_seq":1}
        ]}))
        .unwrap();
        payload.agents[0].facts = Some(crate::request_view::RowFacts {
            record: crate::agent_state::agent_turn::Record::default().awaiting_operator(true),
            ..Default::default()
        });
        let mut row = project_agents(payload).agents.remove(0);
        row.delegated = true;
        row.lineage_parent_pane_id = Some("parent".into());
        row.blocked_since_unix_ms = Some(0);
        row
    }

    /// A delegated child whose brief or letter Hide typed and never saw it
    /// record, laid on its row once its parent had the grace to clear the
    /// screen, rises to its root as an answer the operator owes, worded by
    /// its subject; an ordinary child does not (`delivery::typed`).
    #[test]
    fn a_delegated_child_that_never_took_its_input_rises_as_an_answer() {
        let mut row = child();
        assert_eq!(of(&row, None, &BTreeMap::new(), LATER), None);
        row.ask_subject = Some(crate::model::AskSubject::InputUnconfirmed {
            input: crate::delivery::typed::InputKind::Brief,
            spent: false,
            held: false,
        });
        row.laid_since_unix_ms = Some(42);
        let raised = of(&row, None, &BTreeMap::new(), LATER).expect("it rises");
        assert_eq!(raised.cause, Cause::InputUnconfirmed);
        assert_eq!(raised.since_unix_ms, Some(42));
        assert_eq!(Cause::InputUnconfirmed.verb(), Some(Verb::Answer));
        row.set_activity("working");
        row.turn.phase = crate::model::TurnPhase::Working;
        assert_eq!(
            of(&row, None, &BTreeMap::new(), LATER),
            None,
            "a working child took it"
        );
    }

    /// docs/status-model.md, The mark, and docs/delivery.md, A blocked child:
    /// the parent has the grace to answer a blocked child before its root is
    /// raised, counted from the block's start the projection laid, and the
    /// raise says that start; a child the projection laid no start on is not
    /// raised.
    #[test]
    fn a_blocked_child_rises_only_once_its_grace_from_the_blocks_start_ends() {
        let mut row = child();
        row.set_activity("stopped");
        row.blocked = true;
        row.changed_at_unix_ms = Some(1);
        row.blocked_since_unix_ms = Some(500_000);
        let end = 500_000 + CHILD_BLOCKED_GRACE_MS;
        assert_eq!(grace_end(&row), Some(end));
        assert_eq!(of(&row, None, &BTreeMap::new(), end - 1), None);
        let raised = of(&row, None, &BTreeMap::new(), end).expect("the grace ended");
        assert_eq!(
            (raised.cause, raised.since_unix_ms),
            (Cause::ChildBlocked, Some(500_000))
        );
        row.blocked_since_unix_ms = None;
        assert_eq!(grace_end(&row), None);
        assert_eq!(of(&row, None, &BTreeMap::new(), u64::MAX), None);
        row.blocked = false;
        row.blocked_since_unix_ms = Some(500_000);
        assert_eq!(grace_end(&row), None, "only a blocked row has a grace");
        // One its account's usage limit stopped is held the same: only an
        // account the operator has can take it on.
        row.at_limit = true;
        assert_eq!(grace_end(&row), Some(end));
    }

    /// During a blocked child's grace the other causes keep their own clocks:
    /// a request the child sent its parent held on the parent's approval
    /// rises at once, and a person's turn the child declared rises before
    /// every other cause.
    #[test]
    fn within_its_grace_a_blocked_child_still_rises_for_another_cause() {
        let mut row = child();
        row.set_activity("stopped");
        row.blocked = true;
        row.blocked_since_unix_ms = Some(1_000);
        let mut ledger = Ledger::default();
        mailbox::send(
            &mut ledger,
            &actor("child"),
            &actor("parent"),
            "help",
            "Which branch?",
            "request",
            None,
            1_000,
        )
        .unwrap();
        let holds = BTreeMap::from([(ledger.letters[0].id.clone(), Hold::Blocked)]);
        let raised = of(&row, Some(&ledger), &holds, 1_001).expect("parent blocked");
        assert_eq!(raised.cause, Cause::ParentBlocked);
        declare(&mut row, human_turn("agent-3.1"), 1_000);
        let raised = of(&row, Some(&ledger), &holds, 1_001).expect("person's turn");
        assert_eq!(raised.cause, Cause::HumanTurn);
    }

    /// The engine keeps Grok `working` while it waits for a plan approval or an
    /// answer, and what Grok waits for is read from its current state, so a
    /// delegated Grok child rises as blocked all the same.
    #[test]
    fn a_delegated_grok_child_waiting_for_the_operator_rises_while_the_engine_reports_working() {
        for status in ["working", "idle"] {
            let row = waiting_child("grok", status);
            assert!(row.blocked, "{status}");
            let escalation = of(&row, None, &BTreeMap::new(), LATER).expect("raised");
            assert_eq!(escalation.cause, Cause::ChildBlocked);
        }
    }

    /// Codex's plan menu is read from how the last turn ended, which says
    /// nothing once the engine reports the next turn running: that child is not
    /// held, and the same read holds it once it stops.
    #[test]
    fn a_codex_plan_menu_read_from_history_does_not_hold_a_working_child() {
        let working = waiting_child("codex", "working");
        assert!(!working.blocked);
        assert!(of(&working, None, &BTreeMap::new(), LATER).is_none());
        let stopped = waiting_child("codex", "idle");
        assert!(stopped.blocked);
        assert_eq!(
            of(&stopped, None, &BTreeMap::new(), LATER).map(|raised| raised.cause),
            Some(Cause::ChildBlocked)
        );
    }

    /// A root, its child and a grandchild the given cause raised, as `lift` reads them.
    /// mission-115 turn-readers, row 4b: a parent counts the descendants
    /// whose turn has not finished, the ones that work and the ones that
    /// wait on work they started, as every count of them does; a resting
    /// one is not counted.
    #[test]
    fn a_parent_counts_its_descendants_that_work_or_wait_on_their_own_work() {
        use crate::model::TurnPhase;
        let mut root = child();
        root.pane_id = "root".into();
        root.delegated = false;
        root.lineage_parent_pane_id = None;
        let below = |pane: &str, activity: &str, phase: TurnPhase| {
            let mut row = child();
            row.pane_id = pane.into();
            row.lineage_parent_pane_id = Some("root".into());
            row.set_activity(activity);
            row.turn.phase = phase;
            row
        };
        let mut rows = vec![
            root,
            below("working", "working", TurnPhase::Working),
            below("waiting", "stopped", TurnPhase::Waiting),
            below("resting", "stopped", TurnPhase::Resting),
        ];
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        assert_eq!(
            rows[0].descendant_mark,
            Some(DescendantMark {
                kind: MarkKind::Working,
                count: 2,
            })
        );
    }

    /// The request a row that stopped on a question carries, from `since`.
    fn answer_request(since: u64) -> crate::request_view::AgentRequestSnapshot {
        crate::request_view::AgentRequestSnapshot {
            verb: crate::agent_state::RequestVerb::Answer,
            verb_since_unix_ms: since,
            line: None,
            end: None,
            request: None,
            request_summary: None,
            recent_turns: Vec::new(),
            later_by: None,
            pull_requests: Vec::new(),
            answer: None,
            letters: None,
        }
    }

    /// A delegated child of `parent` that stopped on a question at `since`.
    fn asking_child(pane: &str, since: u64) -> SidebarAgentSnapshot {
        let mut row = child();
        row.pane_id = pane.into();
        row.identity_label = pane.into();
        row.lineage_session = Some(format!("{pane}-session"));
        row.demand = "question".into();
        // Asking the operator's kind of question: what the core's one answer
        // (`TurnProjection::operator_wait`) leaves on the row.
        row.turn.phase = crate::model::TurnPhase::Asking;
        row.turn.asks = Some(crate::model::TurnAsk::Question);
        row.request = Some(answer_request(since));
        row
    }

    /// A root that stopped on a question of its own, which the operator reads.
    fn resting_parent() -> SidebarAgentSnapshot {
        let mut row = child();
        row.pane_id = "parent".into();
        row.identity_label = "Conductor".into();
        row.delegated = false;
        row.lineage_parent_pane_id = None;
        row.demand = "question".into();
        row.unread = true;
        row.turn.phase = crate::model::TurnPhase::Resting;
        row.group = "needs_you".into();
        row.detail = Some("verification round 2 and the merge are left".into());
        row
    }

    fn unanswered_of(parent: &SidebarAgentSnapshot) -> Option<String> {
        match &parent.ask_subject {
            Some(crate::model::AskSubject::ChildUnanswered { child, .. }) => Some(child.clone()),
            _ => None,
        }
    }

    /// A parent that rests on a question of its own while a child it
    /// delegated waits on its answer says so: the ask is who did not do what,
    /// worded from the one subject, and never the parent's remaining work. A
    /// letter of the parent the child took since it asked answers it; one
    /// still held does not.
    #[test]
    fn a_parent_resting_while_its_child_waits_on_it_asks_with_the_child_unanswered() {
        let mut rows = vec![resting_parent(), asking_child("Verifier", 100)];
        let mut ledger = Ledger::default();
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]).as_deref(), Some("Verifier"));
        // The projection derives the row's values after the pass lays it.
        crate::agent_state::derive_from_axes(&mut rows[0]);
        let ask = rows[0].state.ask.clone().expect("it asks");
        assert_eq!(ask.verb, Verb::Answer);
        assert_eq!(
            ask.subject,
            Some(crate::model::AskSubject::ChildUnanswered {
                child: "Verifier".into(),
                answer_here: false,
            })
        );
        assert_eq!(ask.what, None, "not the parent's remaining work");
        // A letter nobody typed (held) answers nothing.
        mailbox::send(
            &mut ledger,
            &actor("parent"),
            &actor("Verifier"),
            "round-2",
            "Run round two",
            "progress",
            None,
            200,
        )
        .unwrap();
        let mut rows = vec![resting_parent(), asking_child("Verifier", 100)];
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]).as_deref(), Some("Verifier"));
        // The child took it in, after it asked: answered.
        ledger.letters[0].state = State::Delivered;
        ledger.letters[0].hook_confirmed = Some(true);
        let mut rows = vec![resting_parent(), asking_child("Verifier", 100)];
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]), None);
        // One it took before it asked is not an answer to it.
        let mut rows = vec![resting_parent(), asking_child("Verifier", 300)];
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]).as_deref(), Some("Verifier"));
    }

    /// The wording only replaces a rest on a question: a parent that works, a
    /// child that does not wait on an answer, a question of the core on the
    /// row already, and a person's turn all keep their own ask.
    #[test]
    fn the_child_unanswered_wording_replaces_no_other_ask() {
        let ledger = Ledger::default();
        let lay = |mut rows: Vec<SidebarAgentSnapshot>| {
            lay_unanswered(&mut rows, Some(&ledger));
            unanswered_of(&rows[0])
        };
        let mut working = resting_parent();
        working.turn.phase = crate::model::TurnPhase::Working;
        assert_eq!(lay(vec![working, asking_child("Verifier", 1)]), None);
        // A child that rests with no question is waiting on nothing.
        let mut done = asking_child("Verifier", 1);
        done.demand = "none".into();
        done.turn.phase = crate::model::TurnPhase::Resting;
        done.turn.asks = None;
        assert_eq!(lay(vec![resting_parent(), done]), None);
        // A child held by a permission prompt asks for an approval, not an answer.
        let mut permission = asking_child("Verifier", 1);
        permission.blocked = true;
        permission.turn.asks = Some(crate::model::TurnAsk::Permission);
        assert_eq!(lay(vec![resting_parent(), permission]), None);
        // A native question, held or not, and a plan approval its own words
        // asked are the same answer of the core (`operator_wait`): each waits
        // on the parent, whatever the session's kind of turn.
        for kind in [
            hide_session::turns::UserTurnKind::Question,
            hide_session::turns::UserTurnKind::PlanApproval,
        ] {
            let mut native = asking_child("Verifier", 1);
            native.blocked = true;
            native.user_turn = Some(hide_session::turns::UserTurnFact {
                kind,
                content: None,
            });
            assert_eq!(
                lay(vec![resting_parent(), native]).as_deref(),
                Some("Verifier"),
                "{kind:?}"
            );
        }
        // A working child has not stopped.
        let mut busy = asking_child("Verifier", 1);
        busy.turn.phase = crate::model::TurnPhase::Working;
        busy.turn.asks = None;
        assert_eq!(lay(vec![resting_parent(), busy]), None);
        // A question the core laid on the child is the operator's or Hide's, not its parent's.
        for subject in [
            crate::model::AskSubject::PlanReview { steps: 2 },
            crate::model::AskSubject::InputUnconfirmed {
                input: crate::delivery::typed::InputKind::Brief,
                spent: false,
                held: false,
            },
        ] {
            let mut laid = asking_child("Verifier", 1);
            laid.ask_subject = Some(subject);
            assert_eq!(lay(vec![resting_parent(), laid]), None);
        }
        let mut decided = resting_parent();
        decided.ask_subject = Some(crate::model::AskSubject::PlanReview { steps: 2 });
        assert_eq!(lay(vec![decided, asking_child("Verifier", 1)]), None);
        let mut approving = resting_parent();
        approving.demand = "approval".into();
        assert_eq!(lay(vec![approving, asking_child("Verifier", 1)]), None);
        let mut person = resting_parent();
        declare(&mut person, human_turn("agent-3.1"), 5);
        assert_eq!(lay(vec![person, asking_child("Verifier", 1)]), None);
        // An undelegated row's question is its own, not a child's.
        let mut root = asking_child("Verifier", 1);
        root.delegated = false;
        assert_eq!(lay(vec![resting_parent(), root]), None);
    }

    /// With several children waiting, the one that asked first is named; and
    /// what an earlier pass laid is taken away when the child no longer
    /// waits, since the rows keep it.
    #[test]
    fn the_oldest_waiting_child_is_named_and_a_stale_wording_goes() {
        let ledger = Ledger::default();
        let mut rows = vec![
            resting_parent(),
            asking_child("Second", 200),
            asking_child("First", 100),
        ];
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]).as_deref(), Some("First"));
        for row in &mut rows[1..] {
            row.turn.phase = crate::model::TurnPhase::Resting;
            row.turn.asks = None;
        }
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]), None);
        // A parent of another machine is that machine's own to word.
        let mut remote = vec![resting_parent(), asking_child("Verifier", 1)];
        let device = "remote:other-device:pane";
        remote[0].pane_id = format!("{device}:h1:p1");
        remote[1].pane_id = format!("{device}:h1:p2");
        remote[1].lineage_parent_pane_id = Some(format!("{device}:h1:p1"));
        lay_unanswered(&mut remote, Some(&ledger));
        assert_eq!(unanswered_of(&remote[0]), None);
    }

    /// A child on another machine waits on a parent of this one as any child
    /// does, and a letter of the parent it took, named by its machine's own
    /// pane id in the ledger, answers it.
    #[test]
    fn a_child_on_another_machine_waits_on_its_parent_here() {
        let mut ledger = Ledger::default();
        // The pane id the runtime gives a remote actor and its row alike
        // (`Runtime::observe_delivery`, `pane_for_caller`).
        let pane = crate::address::pane_for_caller(
            crate::address::Reader::On("this-node"),
            "other-device",
            "h1:p2",
        );
        assert!(crate::address::is_device_scoped(&pane));
        let remote_child = |since: u64| {
            let mut row = asking_child("Verifier", since);
            row.pane_id = pane.clone();
            row
        };
        let recipient = Actor {
            pane_id: pane.clone(),
            name: "Verifier".into(),
            kind: "codex".into(),
            device_id: "other-device".into(),
            session: Some("Verifier-session".into()),
        };
        let mut rows = vec![resting_parent(), remote_child(100)];
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]).as_deref(), Some("Verifier"));
        mailbox::send(
            &mut ledger,
            &actor("parent"),
            &recipient,
            "round-2",
            "Run round two",
            "request",
            None,
            200,
        )
        .unwrap();
        // Held, it answers nothing; taken in, the wording goes.
        let mut rows = vec![resting_parent(), remote_child(100)];
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]).as_deref(), Some("Verifier"));
        ledger.letters[0].state = State::Delivered;
        ledger.letters[0].hook_confirmed = Some(true);
        let mut rows = vec![resting_parent(), remote_child(100)];
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]), None);
    }

    /// A letter answers only once the ledger's own reading says it reached
    /// the child: one acknowledged before its intake was confirmed has not.
    #[test]
    fn a_letter_the_child_has_not_taken_in_answers_nothing() {
        let mut ledger = Ledger::default();
        mailbox::send(
            &mut ledger,
            &actor("parent"),
            &actor("Verifier"),
            "round-2",
            "Run round two",
            "request",
            None,
            200,
        )
        .unwrap();
        let unanswered = |ledger: &Ledger| {
            let mut rows = vec![resting_parent(), asking_child("Verifier", 100)];
            lay_unanswered(&mut rows, Some(ledger));
            unanswered_of(&rows[0])
        };
        ledger.letters[0].state = State::Acknowledged;
        ledger.letters[0].hook_confirmed = Some(false);
        assert_eq!(unanswered(&ledger).as_deref(), Some("Verifier"));
        // A legacy acknowledgement with no receipt is not proof either.
        ledger.letters[0].hook_confirmed = None;
        assert_eq!(unanswered(&ledger).as_deref(), Some("Verifier"));
        // Nor is a handed letter that ended without one.
        ledger.letters[0].state = State::Delivered;
        ledger.letters[0].handed = true;
        assert_eq!(unanswered(&ledger).as_deref(), Some("Verifier"));
        ledger.letters[0].handed = false;
        ledger.letters[0].hook_confirmed = Some(true);
        assert_eq!(unanswered(&ledger), None);
    }

    /// A parent in Needs You only for its child's native question raised to
    /// it says whose question it did not answer, and the press opens the
    /// child: the raised ask carries the wording, the row's line is the same
    /// value, and another raised ask that leads keeps its own words.
    #[test]
    fn a_parent_resting_on_its_childs_raised_question_names_the_child_and_opens_it() {
        let ledger = Ledger::default();
        let rows = || {
            let mut rows = vec![child(), asking_child("Verifier", 100)];
            rows[0].pane_id = "root".into();
            rows[0].delegated = false;
            rows[0].lineage_parent_pane_id = None;
            rows[1].lineage_parent_pane_id = Some("root".into());
            rows[1].blocked = true;
            rows[1].turn.phase = crate::model::TurnPhase::Asking;
            rows[1].user_turn = Some(hide_session::turns::UserTurnFact {
                kind: hide_session::turns::UserTurnKind::Question,
                content: None,
            });
            rows[1].escalation = Some(Escalation {
                cause: Cause::ChildBlocked,
                letter_id: None,
                since_unix_ms: Some(100),
            });
            rows
        };
        let here = crate::model::AskSubject::ChildUnanswered {
            child: "Verifier".into(),
            answer_here: true,
        };
        let mut rows = rows();
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        lay_unanswered(&mut rows, Some(&ledger));
        super::super::turn::derive_from_axes(&mut rows[0]);
        assert_eq!(rows[0].raised[0].subject, Some(here.clone()));
        assert_eq!(rows[0].raised[0].what, None);
        assert_eq!(rows[0].raised[0].open_pane_id, "Verifier");
        let state = &rows[0].state;
        assert_eq!(
            state.ask.as_ref().and_then(|ask| ask.subject.clone()),
            Some(here.clone())
        );
        assert_eq!(
            state.line.as_ref().and_then(|line| line.subject.clone()),
            Some(here)
        );
        // An older raised ask of another child leads and is left as it is.
        let mut rows = rows_with_older_raise(rows);
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(rows[0].raised[0].raised_pane_id, "Older");
        assert_eq!(rows[0].raised[0].subject, None);
    }

    /// A native question the child asked, held at its pane, raised to `root`.
    fn raised_native_child(pane: &str, since: u64) -> SidebarAgentSnapshot {
        let mut row = asking_child(pane, since);
        row.lineage_parent_pane_id = Some("root".into());
        row.blocked = true;
        row.turn.phase = crate::model::TurnPhase::Asking;
        row.user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
        row.escalation = Some(Escalation {
            cause: Cause::ChildBlocked,
            letter_id: None,
            since_unix_ms: Some(since),
        });
        row
    }

    /// A parent holding a question of the core's own, with its child's
    /// question raised earlier, leads with the child's ask: the ask, the line
    /// and the notice carry that one wording, not the parent's laid question.
    #[test]
    fn a_raised_child_ask_leads_the_notice_over_a_laid_question_behind_it() {
        let ledger = Ledger::default();
        let mut parent = child();
        parent.pane_id = "root".into();
        parent.delegated = false;
        parent.lineage_parent_pane_id = None;
        parent.demand = "question".into();
        parent.unread = true;
        parent.ask_subject = Some(crate::model::AskSubject::PlanReview { steps: 3 });
        parent.laid_since_unix_ms = Some(200);
        let mut rows = vec![parent, raised_native_child("Verifier", 100)];
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        lay_unanswered(&mut rows, Some(&ledger));
        super::super::turn::derive_from_axes(&mut rows[0]);
        let here = crate::model::AskSubject::ChildUnanswered {
            child: "Verifier".into(),
            answer_here: true,
        };
        assert_eq!(
            rows[0]
                .state
                .ask
                .as_ref()
                .and_then(|ask| ask.subject.clone()),
            Some(here.clone())
        );
        assert_eq!(
            rows[0]
                .state
                .line
                .as_ref()
                .and_then(|line| line.subject.clone()),
            Some(here.clone())
        );
        let projection = crate::agent_state::phone::project(
            &json!({"navigator": {"agents": rows}}),
            crate::labels::store::LOCAL_TARGET,
        );
        let list = crate::agent_state::push::TurnList::of(
            &projection,
            &Default::default(),
            &Default::default(),
        );
        let notices: Vec<_> = list
            .rows()
            .filter(|row| row.key().pane_id == "root")
            .map(|row| row.notice.subject.clone())
            .collect();
        assert_eq!(notices, [Some(here)]);
    }

    /// With several children waiting, the raised lead's own child is the one
    /// worded, whichever asked first.
    #[test]
    fn the_raised_lead_is_worded_even_when_another_waiting_child_asked_first() {
        let ledger = Ledger::default();
        let mut parent = child();
        parent.pane_id = "root".into();
        parent.delegated = false;
        parent.lineage_parent_pane_id = None;
        let mut older = asking_child("Older", 50);
        older.lineage_parent_pane_id = Some("root".into());
        let mut rows = vec![parent, older, raised_native_child("Raised", 100)];
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        assert_eq!(rows[0].raised[0].raised_pane_id, "Raised");
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(
            rows[0].raised[0].subject,
            Some(crate::model::AskSubject::ChildUnanswered {
                child: "Raised".into(),
                answer_here: true,
            })
        );
    }

    /// `rows` plus a second child of the root whose block was raised earlier.
    fn rows_with_older_raise(mut rows: Vec<SidebarAgentSnapshot>) -> Vec<SidebarAgentSnapshot> {
        let mut older = asking_child("Older", 50);
        older.lineage_parent_pane_id = Some("root".into());
        older.blocked = true;
        older.escalation = Some(Escalation {
            cause: Cause::ChildBlocked,
            letter_id: None,
            since_unix_ms: Some(50),
        });
        rows.push(older);
        rows
    }

    /// The wording is the ask the row leads with, so the ask and the line
    /// every surface draws carry the one value: laid when the parent's own
    /// question leads, left out when a raised ask or a person's turn does.
    #[test]
    fn the_wording_is_laid_only_where_the_parents_own_question_leads() {
        let ledger = Ledger::default();
        let subject = |row: &SidebarAgentSnapshot| {
            (
                row.state.ask.as_ref().and_then(|ask| ask.subject.clone()),
                row.state
                    .line
                    .as_ref()
                    .and_then(|line| line.subject.clone()),
            )
        };
        let unanswered = crate::model::AskSubject::ChildUnanswered {
            child: "Verifier".into(),
            answer_here: false,
        };
        // Own question leading, with a raised ask behind it.
        let mut rows = raised_lineage(Cause::ChildBlocked);
        rows.truncate(1);
        rows.push(asking_child("Verifier", 100));
        rows[1].lineage_parent_pane_id = Some("root".into());
        rows[0].demand = "question".into();
        rows[0].unread = true;
        rows[0].request = Some(answer_request(50));
        rows[0].group = "needs_you".into();
        lay_unanswered(&mut rows, Some(&ledger));
        super::super::turn::derive_from_axes(&mut rows[0]);
        assert_eq!(
            subject(&rows[0]),
            (Some(unanswered.clone()), Some(unanswered.clone()))
        );
        // A raised ask that waited longer leads, and the parent's wording stays out of both.
        let mut rows = raised_lineage(Cause::ChildBlocked);
        rows[0].demand = "question".into();
        rows[0].unread = true;
        rows[0].request = Some(answer_request(500));
        rows[0].group = "needs_you".into();
        rows.push(asking_child("Verifier", 100));
        rows[3].lineage_parent_pane_id = Some("root".into());
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        assert!(!rows[0].raised.is_empty());
        lay_unanswered(&mut rows, Some(&ledger));
        assert_eq!(unanswered_of(&rows[0]), None);
        super::super::turn::derive_from_axes(&mut rows[0]);
        let (ask, line) = subject(&rows[0]);
        assert_ne!(ask, Some(unanswered.clone()));
        assert_ne!(line, Some(unanswered));
    }

    fn raised_lineage(cause: Cause) -> Vec<SidebarAgentSnapshot> {
        let mut root = child();
        root.pane_id = "root".into();
        root.identity_label = "Root".into();
        root.delegated = false;
        root.lineage_parent_pane_id = None;
        let mut middle = child();
        middle.pane_id = "middle".into();
        middle.identity_label = "Middle".into();
        middle.lineage_parent_pane_id = Some("root".into());
        let mut raised = child();
        raised.pane_id = "raised".into();
        raised.identity_label = "Raised".into();
        raised.lineage_parent_pane_id = Some("middle".into());
        raised.escalation = Some(Escalation {
            cause,
            letter_id: None,
            since_unix_ms: Some(10),
        });
        vec![root, middle, raised]
    }

    /// Mission-126 A1: a mission node's worker raised past its Conductor is
    /// its mission's ask, never lifted onto the root or marked below it, while
    /// another descendant's raise still reaches the root.
    #[test]
    fn a_mission_workers_raise_is_never_lifted_onto_its_root() {
        let workers: std::collections::HashSet<String> = ["raised".to_owned()].into();
        let mut rows = raised_lineage(Cause::HumanTurn);
        declare(&mut rows[2], human_turn("agent-3.1"), 10);
        lift(&mut rows, &workers, |_| None);
        assert!(rows[0].raised.is_empty());
        assert!(rows[0].human_below.is_empty() && rows[1].human_below.is_empty());
        assert!(
            rows[0]
                .descendant_mark
                .is_none_or(|mark| mark.kind != MarkKind::Raised)
        );

        let mut rows = raised_lineage(Cause::HumanTurn);
        declare(&mut rows[2], human_turn("agent-3.1"), 10);
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        assert_eq!(
            rows[0].raised.len(),
            1,
            "outside a mission it reaches the root"
        );
    }

    /// Lays `subject`, a person's turn, on `row` as the core does: in its
    /// own field, the row's own ask left as it is.
    fn declare(row: &mut SidebarAgentSnapshot, subject: crate::model::AskSubject, since: u64) {
        let crate::model::AskSubject::HumanTurn {
            id,
            kind,
            place,
            device,
        } = subject
        else {
            panic!("a person's turn");
        };
        row.declared_human_turn = Some(crate::model::DeclaredHumanTurn {
            id,
            kind,
            place,
            device,
            since_unix_ms: since,
        });
    }

    fn human_turn(id: &str) -> crate::model::AskSubject {
        crate::model::AskSubject::HumanTurn {
            id: id.into(),
            kind: crate::coordination::human_turn::HumanKind::Auth,
            place: "github.com/login".into(),
            device: Some("mini".into()),
        }
    }

    /// PRD ask-human D-06, D-07: a child's person's turn skips its parent and
    /// rises to the operator while the child works or is blocked, which no
    /// other cause does.
    #[test]
    fn a_childs_persons_turn_rises_while_it_works_or_is_blocked() {
        let mut row = child();
        declare(&mut row, human_turn("agent-3.1"), 42);
        for (activity, blocked) in [("working", false), ("stopped", true), ("stopped", false)] {
            row.set_activity(activity);
            row.blocked = blocked;
            let raised = of(&row, None, &BTreeMap::new(), LATER).expect("it rises");
            assert_eq!(
                (raised.cause, raised.since_unix_ms),
                (Cause::HumanTurn, Some(42)),
                "{activity} {blocked}"
            );
        }
        assert_eq!(Cause::HumanTurn.verb(), Some(Verb::Answer));
    }

    /// PRD ask-human D-17, D-20, D-21, B8, B14, B16, B17: the root leads
    /// with the oldest person's turn ahead of an older approval, counts the
    /// rest behind it once, wears the key and Done for the declaring child,
    /// and the parent between them wears only the descendant mark on its
    /// row, while its pane's head says the person's turns below it (B15).
    #[test]
    fn a_persons_turn_leads_the_roots_asks_and_skips_the_parent_between() {
        let mut rows = raised_lineage(Cause::ChildBlocked);
        rows[2].blocked = true;
        rows[2].escalation.as_mut().unwrap().since_unix_ms = Some(5);
        let mut declared = rows[2].clone();
        declared.pane_id = "declared".into();
        declared.identity_label = "Login check".into();
        declared.blocked = false;
        declared.set_activity("working");
        declare(&mut declared, human_turn("agent-4.10"), 10);
        declared.escalation = of(&declared, None, &BTreeMap::new(), LATER);
        let mut later = declared.clone();
        later.pane_id = "later".into();
        declare(&mut later, human_turn("agent-5.20"), 20);
        later.escalation = of(&later, None, &BTreeMap::new(), LATER);
        rows.extend([declared, later]);
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        let causes: Vec<_> = rows[0]
            .raised
            .iter()
            .map(|ask| (ask.raised_pane_id.as_str(), ask.human_turn()))
            .collect();
        assert_eq!(
            causes,
            [("declared", true), ("later", true), ("raised", false)]
        );
        for row in &mut rows {
            super::super::turn::derive_from_axes(row);
        }
        let root = &rows[0];
        assert_eq!(root.group, "needs_you");
        assert_eq!(root.mark, super::super::tally::RowMark::Turn);
        let lead = root.human_turn.as_ref().expect("the root leads with it");
        assert_eq!(
            (lead.id.as_str(), lead.pane_id.as_str(), lead.own),
            ("agent-4.10", "declared", false)
        );
        let ask = root.state.ask.clone().unwrap();
        assert_eq!((ask.subject, ask.more), (Some(human_turn("agent-4.10")), 2));
        // The parent between holds no key and stays its own group; the
        // declaring child holds its own.
        let middle = &rows[1];
        assert_eq!(middle.human_turn, None);
        assert_ne!(middle.group, "needs_you");
        assert_eq!(
            middle.descendant_mark.map(|mark| (mark.kind, mark.count)),
            Some((MarkKind::Raised, 3))
        );
        let below: Vec<_> = middle
            .human_below
            .iter()
            .map(|ask| ask.raised_pane_id.as_str())
            .collect();
        assert_eq!(below, ["declared", "later"], "only the person's turns");
        let band = super::super::header::of(
            &crate::runtime::tests::pane("middle", "/work"),
            Some(middle),
            None,
            None,
        )
        .band
        .expect("the middle pane's head says it");
        let raised = band.raised.expect("as the root's does");
        assert_eq!(
            (band.kind, band.more, raised.subject),
            (
                crate::agent_state::header::BandKind::Raised,
                1,
                Some(human_turn("agent-4.10"))
            )
        );
        assert!(
            rows[0].human_below.is_empty(),
            "the root draws its own asks"
        );
        let declared = &rows[3];
        assert!(declared.human_turn.as_ref().is_some_and(|lead| lead.own));
        assert_ne!(declared.group, "needs_you", "counted once, on its root");
        assert_eq!(declared.mark, super::super::tally::RowMark::Turn);
    }

    /// PRD ask-human B17: each person's turn raised to a root is announced
    /// once, in its own words, not the lead's, also when the root already
    /// stands in Needs You and when two arrive at once.
    #[test]
    fn a_second_persons_turn_on_a_waiting_root_rings_its_line_once_more() {
        let second = crate::model::AskSubject::HumanTurn {
            id: "agent-5.20".into(),
            kind: crate::coordination::human_turn::HumanKind::Permission,
            place: "System Settings".into(),
            device: None,
        };
        let projected = |declared: &[(&str, crate::model::AskSubject, u64)]| {
            let mut root = child();
            root.pane_id = "root".into();
            root.delegated = false;
            root.lineage_parent_pane_id = None;
            let mut rows = vec![root];
            for (pane, subject, at) in declared {
                let mut row = child();
                row.pane_id = (*pane).into();
                row.lineage_parent_pane_id = Some("root".into());
                row.set_activity("working");
                declare(&mut row, subject.clone(), *at);
                row.escalation = of(&row, None, &BTreeMap::new(), LATER);
                rows.push(row);
            }
            lift(&mut rows, &std::collections::HashSet::new(), |_| None);
            for row in &mut rows {
                super::super::turn::derive_from_axes(row);
            }
            crate::agent_state::phone::project(
                &json!({"navigator": {"agents": rows}}),
                crate::labels::store::LOCAL_TARGET,
            )
        };
        let mut notices = crate::agent_state::push::Rings::default();
        notices.observe(&projected(&[]));
        let (first, _) = notices.observe(&projected(&[("first", human_turn("agent-4.10"), 10)]));
        assert_eq!(
            first
                .iter()
                .map(|notice| notice.subject.clone())
                .collect::<Vec<_>>(),
            [Some(human_turn("agent-4.10"))]
        );
        let third = crate::model::AskSubject::HumanTurn {
            id: "agent-6.30".into(),
            kind: crate::coordination::human_turn::HumanKind::Auth,
            place: "vpn.example".into(),
            device: None,
        };
        let both = [
            ("first", human_turn("agent-4.10"), 10),
            ("second", second.clone(), 20),
            ("third", third.clone(), 30),
        ];
        // The root is one line of 내 차례: new persons' turns on it are new
        // asks, so it rings once more, in the words of a turn that is new,
        // not the one it leads with and already rang for.
        let (again, _) = notices.observe(&projected(&both));
        assert_eq!(
            again
                .iter()
                .map(|notice| notice.subject.clone())
                .collect::<Vec<_>>(),
            [Some(second)]
        );
        let _ = third;
        let (same, _) = notices.observe(&projected(&both));
        assert!(same.is_empty(), "announced once");
    }

    // agent-hierarchy-screens B3: a descendant blocked on a native question
    // asks the operator to answer it, in its own words.
    #[test]
    fn a_descendant_blocked_on_a_native_question_is_lifted_as_an_answer() {
        let mut rows = raised_lineage(Cause::ChildBlocked);
        rows[2].blocked = true;
        rows[2].demand = "question".into();
        rows[2].detail = Some("Keep the old stdin path?".into());
        rows[2].user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        let ask = &rows[0].raised[0];
        assert_eq!(ask.verb, Verb::Answer);
        assert_eq!(ask.what.as_deref(), Some("Keep the old stdin path?"));
        assert_eq!(ask.path, ["Root", "Middle", "Raised"]);
        assert_eq!(ask.unreceived_by, None);
    }

    // hide-plan B14: a raised question the core asks for the descendant
    // reaches its root as its subject, never as the label's line about the
    // work around it.
    #[test]
    fn a_raised_question_the_core_asks_for_a_descendant_keeps_its_subject() {
        let mut rows = raised_lineage(Cause::ChildBlocked);
        rows[2].blocked = true;
        rows[2].demand = "question".into();
        rows[2].progress = Some("Writing the core events".into());
        rows[2].user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
        let subject = crate::model::AskSubject::PlanReview { steps: 4 };
        rows[2].ask_subject = Some(subject.clone());
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        let ask = &rows[0].raised[0];
        assert_eq!(
            (ask.verb, ask.what.as_deref(), ask.subject.clone()),
            (Verb::Answer, None, Some(subject.clone()))
        );
        rows[0].group = "needs_you".into();
        let state = super::super::turn::row_state(&rows[0]);
        assert_eq!(state.ask.and_then(|ask| ask.subject), Some(subject));
    }

    // B1 with agent-blocked-state B2: once its own block is read, a root that
    // waits on its children asks the raised approval, in the warning colour.
    #[test]
    fn a_read_block_on_a_waiting_root_gives_way_to_the_raised_ask() {
        let mut rows = raised_lineage(Cause::ChildBlocked);
        rows[2].blocked = true;
        rows[0].demand = "error".into();
        rows[0].unread = false;
        rows[0].group = "needs_you".into();
        rows[0].wait = Some(crate::model::AgentWait::Children);
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        assert_eq!(super::super::turn::demand_verb(&rows[0]), None);
        rows[0].mark = super::super::tally::RowMark::of(&rows[0]);
        assert_eq!(rows[0].mark, super::super::tally::RowMark::Turn);
        let state = super::super::turn::row_state(&rows[0]);
        assert_eq!(state.ask.map(|ask| ask.verb), Some(Verb::Approval));
        assert_eq!(
            state.mark_tone.kind,
            crate::agent_state::turn::ToneKind::Warning
        );
    }

    // B3, B6: a blocked menu stays an approval; a draft names and opens the
    // parent holding it, while the tree still draws it on the raised row.
    #[test]
    fn a_blocked_menu_is_an_approval_and_a_draft_opens_the_parent_holding_it() {
        let mut rows = raised_lineage(Cause::ChildBlocked);
        rows[2].blocked = true;
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        assert_eq!(rows[0].raised[0].verb, Verb::Approval);

        let mut rows = raised_lineage(Cause::Draft);
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        let ask = &rows[0].raised[0];
        assert_eq!(ask.verb, Verb::Draft);
        assert_eq!(
            (
                ask.raised_pane_id.as_str(),
                ask.pane_id.as_str(),
                ask.open_pane_id.as_str()
            ),
            ("raised", "middle", "middle")
        );
        assert_eq!(ask.path, ["Root", "Middle"]);
        assert_eq!(ask.origin_title, "Raised");
    }

    fn actor(pane: &str) -> Actor {
        Actor {
            pane_id: pane.into(),
            name: pane.into(),
            kind: "codex".into(),
            device_id: "local".into(),
            session: Some(format!("{pane}-session")),
        }
    }

    #[test]
    fn session_escalation_clears_on_ack_reply_cancel_or_successful_bell() {
        let child = child();
        for hold in [Hold::Blocked, Hold::AwaitingOperator, Hold::Draft] {
            let mut ledger = Ledger::default();
            mailbox::send(
                &mut ledger,
                &actor("child"),
                &actor("parent"),
                "request",
                "question",
                "request",
                None,
                100,
            )
            .unwrap();
            let id = ledger.letters[0].id.clone();
            let holds = BTreeMap::from([(id.clone(), hold)]);
            assert!(of(&child, Some(&ledger), &holds, LATER).is_some());
            assert!(
                of(&child, Some(&ledger), &BTreeMap::new(), LATER).is_none(),
                "a successful bell clears the hold"
            );
            for state in [State::Acknowledged, State::Cancelled, State::Expired] {
                ledger.letters[0].state = state;
                assert!(of(&child, Some(&ledger), &holds, LATER).is_none());
            }
            ledger.letters[0].state = State::Pending;
            mailbox::send(
                &mut ledger,
                &actor("parent"),
                &actor("child"),
                "reply",
                "answer",
                "reply",
                Some(id),
                200,
            )
            .unwrap();
            assert!(
                of(&child, Some(&ledger), &holds, LATER).is_none(),
                "a causal parent answer clears the request"
            );
        }
    }

    // with-hide/hide-private docs/task-identity.md, Delegated escalation: a child that took up a new turn
    // after its letter moved on without the answer, so stopping again does
    // not bring the letter's raise back. The 2026-10-09 case: a block letter
    // went undelivered, the child carried on and merged its PR, and stayed
    // in Needs You after it stopped.
    #[test]
    fn session_letter_raise_ends_for_good_once_the_child_takes_up_a_later_request() {
        use crate::labels::facts::{Request, Requester};
        use crate::request_view::RowFacts;
        let request = |at, requester| Request {
            text: "next".into(),
            offset: None,
            cut: false,
            images: 0,
            at_unix_ms: at,
            requester,
            first: false,
        };
        let cases = [
            (State::Pending, Some(Hold::Blocked), Cause::ParentBlocked),
            (State::Pending, Some(Hold::Draft), Cause::Draft),
        ];
        for (state, hold, cause) in cases {
            for requester in [Requester::Agent, Requester::Operator] {
                let mut child = child();
                let mut ledger = Ledger::default();
                mailbox::send(
                    &mut ledger,
                    &actor("child"),
                    &actor("parent"),
                    "block",
                    "question",
                    "block",
                    None,
                    100,
                )
                .unwrap();
                ledger.letters[0].state = state;
                let holds = hold
                    .map(|hold| BTreeMap::from([(ledger.letters[0].id.clone(), hold)]))
                    .unwrap_or_default();
                let facts = |at| RowFacts {
                    other_request: (requester == Requester::Agent)
                        .then(|| request(at, requester.clone())),
                    operator_request: (requester == Requester::Operator)
                        .then(|| request(at, requester.clone())),
                    ..RowFacts::default()
                };
                child.row_facts = Some(facts(90));
                assert_eq!(
                    of(&child, Some(&ledger), &holds, LATER).map(|raised| raised.cause),
                    Some(cause),
                    "the turn that wrote the letter is still the one waiting"
                );
                // Review of #3298, O6: a turn that began after the letter
                // with no request (a wake of the runtime, a flap of the
                // screen) is not the child moving on.
                child.last_prompt_at_unix_ms = Some(200);
                assert_eq!(
                    of(&child, Some(&ledger), &holds, LATER).map(|raised| raised.cause),
                    Some(cause),
                    "a turn no request began does not take the letter's ask away"
                );
                child.row_facts = Some(facts(100));
                assert_eq!(
                    of(&child, Some(&ledger), &holds, LATER).map(|raised| raised.cause),
                    Some(cause),
                    "a request no later than the letter is not a new turn"
                );
                child.row_facts = Some(facts(101));
                child.set_activity("working");
                child.turn.phase = crate::model::TurnPhase::Working;
                assert!(of(&child, Some(&ledger), &holds, LATER).is_none());
                child.set_activity("stopped");
                child.turn.phase = crate::model::TurnPhase::Resting;
                assert!(
                    of(&child, Some(&ledger), &holds, LATER).is_none(),
                    "{cause:?} does not come back when the child stops again"
                );
                child.blocked = true;
                assert_eq!(
                    of(&child, Some(&ledger), &holds, LATER).map(|raised| raised.cause),
                    Some(Cause::ChildBlocked),
                    "the child's own menu still raises it"
                );
            }
        }
    }

    #[test]
    fn session_watch_escalates_only_the_unseen_human_notified_current_episode() {
        let child = child();
        let mut ledger = Ledger::default();
        crate::delivery::watch::start(&mut ledger, &actor("parent"), &actor("child"), 100).unwrap();
        ledger.watches[0].warning_count = 1;
        ledger.watches[0].first_warning_at_unix_ms = Some(200);
        assert!(of(&child, Some(&ledger), &BTreeMap::new(), LATER).is_none());
        ledger.watches[0].operator_notified = true;
        let raised = of(&child, Some(&ledger), &BTreeMap::new(), LATER).unwrap();
        assert_eq!(raised.cause, Cause::ObserverUnconfirmed);
        assert_eq!(raised.since_unix_ms, Some(200));
        ledger.watches[0].operator_notified = false;
        assert!(
            of(&child, Some(&ledger), &BTreeMap::new(), LATER).is_none(),
            "new activity ends the episode"
        );
        ledger.watches[0].operator_notified = true;
        ledger.watches.clear();
        assert!(
            of(&child, Some(&ledger), &BTreeMap::new(), LATER).is_none(),
            "cancelling the watch clears the raise"
        );
    }

    /// Operator decision 2026-12-03 (mission-126): an observer's warning
    /// nobody read within the hour is the operator's turn whether or not the
    /// watched row is a delegated child: a root, or a row started beside its
    /// caller, raises it to itself and stands in Needs You, the one line its
    /// notice reads.
    #[test]
    fn an_unread_observer_warning_raises_a_row_no_parent_answers_for_to_itself() {
        for lineage_parent in [None, Some("caller")] {
            let mut watched = child();
            watched.delegated = false;
            watched.lineage_parent_pane_id = lineage_parent.map(str::to_owned);
            let mut ledger = Ledger::default();
            crate::delivery::watch::start(&mut ledger, &actor("observer"), &actor("child"), 100)
                .unwrap();
            ledger.watches[0].first_warning_at_unix_ms = Some(200);
            assert!(of(&watched, Some(&ledger), &BTreeMap::new(), LATER).is_none());
            ledger.watches[0].operator_notified = true;
            watched.escalation = of(&watched, Some(&ledger), &BTreeMap::new(), LATER);
            assert_eq!(
                watched.escalation.as_ref().map(|raised| raised.cause),
                Some(Cause::ObserverUnconfirmed),
                "{lineage_parent:?}"
            );
            let mut caller = child();
            caller.pane_id = "caller".into();
            caller.delegated = false;
            caller.lineage_parent_pane_id = None;
            let mut rows = vec![caller, watched];
            lift(&mut rows, &std::collections::HashSet::new(), |_| None);
            assert!(rows[0].raised.is_empty(), "{lineage_parent:?}");
            assert_eq!(
                rows[1]
                    .raised
                    .iter()
                    .map(|ask| (ask.verb, ask.raised_pane_id.as_str()))
                    .collect::<Vec<_>>(),
                [(Verb::Confirm, "child")],
                "{lineage_parent:?}"
            );
            if lineage_parent.is_some() {
                continue;
            }
            // A root is its own line of 내 차례, the one its notice reads.
            for row in &mut rows {
                super::super::turn::derive_from_axes(row);
            }
            let projection = crate::agent_state::phone::project(
                &json!({"navigator": {"agents": rows}}),
                crate::labels::store::LOCAL_TARGET,
            );
            let list = crate::agent_state::push::TurnList::of(
                &projection,
                &Default::default(),
                &Default::default(),
            );
            assert_eq!(
                list.rows()
                    .map(|row| row.key().pane_id.clone())
                    .collect::<Vec<_>>(),
                ["child"]
            );
        }
    }

    /// The same warning on a delegated child stands on its lineage root's
    /// row, as a confirmation that names the child, and never on the
    /// child's own row, which only reads Working or Seen: one line of 내 차례
    /// for one warning (docs/status-model/ownership.md, Where a raise
    /// stands).
    #[test]
    fn an_unread_observer_warning_on_a_delegated_row_stands_on_its_lineage_root() {
        let mut watched = child();
        let mut ledger = Ledger::default();
        crate::delivery::watch::start(&mut ledger, &actor("parent"), &actor("child"), 100).unwrap();
        ledger.watches[0].first_warning_at_unix_ms = Some(200);
        ledger.watches[0].operator_notified = true;
        watched.escalation = of(&watched, Some(&ledger), &BTreeMap::new(), LATER);
        assert_eq!(
            watched.escalation.as_ref().map(|raised| raised.cause),
            Some(Cause::ObserverUnconfirmed)
        );
        let mut parent = child();
        parent.pane_id = "parent".into();
        parent.delegated = false;
        parent.lineage_parent_pane_id = None;
        let mut rows = vec![parent, watched];
        lift(&mut rows, &std::collections::HashSet::new(), |_| None);
        assert!(rows[1].raised.is_empty());
        assert_eq!(
            rows[0]
                .raised
                .iter()
                .map(|ask| (ask.verb, ask.raised_pane_id.as_str()))
                .collect::<Vec<_>>(),
            [(Verb::Confirm, "child")]
        );
        for row in &mut rows {
            super::super::turn::derive_from_axes(row);
        }
        assert_eq!(
            rows.iter()
                .map(|row| row.group.as_str())
                .collect::<Vec<_>>(),
            ["needs_you", "seen"]
        );
    }

    #[test]
    fn session_child_escalates_only_for_a_parent_hold_the_operator_lifts() {
        let mut child = child();
        let actor = |pane: &str| Actor {
            pane_id: pane.into(),
            name: pane.into(),
            kind: "codex".into(),
            device_id: "local".into(),
            session: Some(format!("{pane}-session")),
        };
        let mut ledger = Ledger::default();
        mailbox::send(
            &mut ledger,
            &actor("child"),
            &actor("parent"),
            "request",
            "question",
            "request",
            None,
            100,
        )
        .unwrap();
        let id = ledger.letters[0].id.clone();
        assert!(of(&child, Some(&ledger), &BTreeMap::new(), LATER).is_none());
        for (hold, cause) in [
            (Hold::Blocked, Cause::ParentBlocked),
            (Hold::AwaitingOperator, Cause::ParentBlocked),
            (Hold::Draft, Cause::Draft),
        ] {
            let holds = BTreeMap::from([(id.clone(), hold)]);
            assert_eq!(
                of(&child, Some(&ledger), &holds, LATER).unwrap().cause,
                cause
            );
        }
        // Bells not taken, an unreachable parent pane or another session
        // there are Hide's to settle, never the operator's (B14).
        for hold in [Hold::Exhausted, Hold::Absent, Hold::Session] {
            let holds = BTreeMap::from([(id.clone(), hold)]);
            assert!(
                of(&child, Some(&ledger), &holds, LATER).is_none(),
                "{hold:?}"
            );
        }
        // A letter that ended with no recipient raises nothing (B7).
        ledger.letters[0].state = State::NoRecipient;
        ledger.letters[0].waiting_answer = false;
        assert!(of(&child, Some(&ledger), &BTreeMap::new(), LATER).is_none());
        ledger.letters[0].state = State::Pending;
        ledger.letters[0].waiting_answer = true;
        let holds = BTreeMap::from([(id.clone(), Hold::Draft)]);
        child.set_activity("working");
        child.turn.phase = crate::model::TurnPhase::Working;
        assert!(of(&child, Some(&ledger), &holds, LATER).is_none());
        child.set_activity("stopped");
        child.turn.phase = crate::model::TurnPhase::Resting;
        ledger.letters[0].recipient.session = Some("replacement-parent".into());
        assert!(of(&child, Some(&ledger), &BTreeMap::new(), LATER).is_none());
        child.blocked = true;
        assert_eq!(
            of(&child, None, &BTreeMap::new(), LATER).unwrap().cause,
            Cause::ChildBlocked
        );
    }

    #[test]
    fn a_reply_is_awaited_until_answered_overdue_or_from_another_session() {
        let mut ledger = Ledger::default();
        mailbox::send(
            &mut ledger,
            &actor("child"),
            &actor("parent"),
            "request",
            "question",
            "request",
            None,
            100,
        )
        .unwrap();
        let id = ledger.letters[0].id.clone();
        let session = Some("child-session");
        let awaited = |ledger: &Ledger, pane: &str, session: Option<&str>, now: u64| {
            ledger
                .awaited_answers(pane, session, now)
                .map(|letter| (letter.recipient.pane_id.clone(), letter.created_at_unix_ms))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            awaited(&ledger, "child", session, 200),
            vec![("parent".to_owned(), 100)],
            "the wait names who will answer"
        );
        assert!(awaited(&ledger, "child", Some("older"), 200).is_empty());
        assert!(awaited(&ledger, "child", None, 200).is_empty());
        assert!(awaited(&ledger, "parent", Some("parent-session"), 200).is_empty());
        let late = 100 + crate::delivery::ANSWER_WAIT_MS;
        assert!(awaited(&ledger, "child", session, late - 1).len() == 1);
        assert!(awaited(&ledger, "child", session, late).is_empty());
        mailbox::apply(
            &mut ledger,
            &actor("parent"),
            None,
            &crate::delivery::Command::Reply {
                id,
                intent: "answer".into(),
                body: "reply".into(),
                now: false,
            },
            300,
        )
        .unwrap();
        assert!(awaited(&ledger, "child", session, 400).is_empty());
    }
}
