//! Who a mission's safety net reaches first (mission-144; with-hide/
//! hide-private docs/missions.md, The safety net).
//!
//! The net stands as `mission_health::safety_net` says. With a Conductor
//! present, the registration that started that Conductor hears first
//! (`coordination::starter`): a pane agent or a Hide Bot thread it was
//! spawned under, or one that handed it off. Hide tells it with one letter
//! at the moment the net stands, and the operator's card stands only once
//! the net still stands 20 minutes (`SAFETY_NET_AFTER_MS`) after that
//! notice. A Conductor with no such seat, or one that cannot be addressed
//! (ended, Hide's or a tool's own identity, another machine's agent), and a
//! mission with no Conductor present reach the operator as before.
//!
//! The notice is the mission's own record (`Mission::net_parent`), kept for
//! the net's episode, which runs until no node is held, the mission closes
//! or the operator puts its row away: the parent is told
//! once per episode, across a restart too, and its letter's intent names
//! the notice's time, so a send repeated converges on the first letter
//! (engineering #11). Because the net itself needs 20 minutes from the
//! latest of its raise, the Conductor's arrival and its rest, a net that
//! stands again after the Conductor moved and rested, or after the
//! operator's hand-back, stands at least 20 minutes after the notice, so
//! the one rule above brings it to the operator then.
//!
//! The letter is a `report` from Hide's own `hide:safety-net` identity: it
//! rings an awake pane agent, wakes a Hide Bot thread at rest
//! (`desk/parent.rs`), and owes no answer, so it never raises the parent
//! itself the way an unanswered `request` would; a pane agent Hide put to
//! sleep reads it at its next wake, and the operator is asked 20 minutes
//! later either way.

#[cfg(test)]
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::json;

use super::Runtime;
use super::delivery::Target;
use crate::coordination::{AgentRecord, ParentSeat};
use crate::delivery::ledger::Ledger;
use crate::delivery::mailbox::Command;
use crate::mission_health::{HeldReason, SAFETY_NET_AFTER_MS, SafetyNet};
use crate::missions::{Mission, NetLetter, NetParent, OperatorAction};

/// The Hide role that tells a Conductor's parent of its mission's safety
/// net. Its words are letters, not status cells (`runtime::hide_notice`):
/// a Hide Bot thread reads only letters.
pub(crate) const SAFETY_NET_ROLE: &str = "safety-net";

/// Why a notice still owed 20 minutes after it was owed is settled as
/// refused: the operator was asked in its place.
const EXPIRED: &str = "expired";

/// How long one letter to a parent may take to be kept.
const SEND_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// The seat that hears first, as the notice names it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Seat {
    agent_id: String,
    name: String,
    thread: Option<u64>,
}

/// Who a standing safety net reaches now.
#[derive(Debug)]
pub(crate) enum NetReach<'a> {
    /// The parent hears first: Hide tells `seat` now, or, with none, told
    /// it less than `SAFETY_NET_AFTER_MS` ago and the operator waits.
    Parent { seat: Option<Seat> },
    /// The operator's card, with the parent told first in this episode.
    Operator {
        net: SafetyNet,
        told: Option<&'a NetParent>,
    },
}

/// The parent a card names as told first (`SafetyNetView::parent_told`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionNetParent"))]
pub struct ParentToldView {
    pub agent_id: String,
    /// The title the operator's screens give a pane agent when it was told
    /// (its row's label), else its registration name; for a thread, `#<n>`,
    /// which the screen words by `thread`.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<u64>,
    pub told_at_unix_ms: u64,
}

impl From<&NetParent> for ParentToldView {
    /// The parent as the card names it, told when its letter was kept.
    fn from(told: &NetParent) -> Self {
        Self {
            agent_id: told.agent_id.clone(),
            name: told.name.clone(),
            thread: told.thread,
            told_at_unix_ms: match told.letter {
                NetLetter::Sent { at_unix_ms, .. } => at_unix_ms,
                NetLetter::Owed | NetLetter::Refused { .. } => told.told_at_unix_ms,
            },
        }
    }
}

impl Runtime {
    /// The registration of `mission`'s Conductor in `ledger`: the one the
    /// mission names, else the newest of its identity.
    fn conductor_record<'a>(
        &self,
        mission: &Mission,
        ledger: &'a Ledger,
    ) -> Option<&'a AgentRecord> {
        let conductor = &mission.conductor;
        match &conductor.agent_id {
            Some(id) => ledger.agents.iter().find(|record| record.id == *id),
            None => ledger
                .agents
                .iter()
                .rev()
                .find(|record| record.actor.same_identity(&conductor.actor)),
        }
    }

    /// The seat that hears first for `mission`'s Conductor when a letter
    /// reaches it now (D1): a live Hide Bot thread this machine keeps, or a
    /// pane agent, awake or asleep, that is no code-owned identity. None
    /// for a Conductor the operator started, and for one whose starter
    /// cannot be addressed.
    fn net_seat(&self, mission: &Mission, ledger: &Ledger) -> Option<Seat> {
        let conductor = self.conductor_record(mission, ledger)?;
        let starter = crate::coordination::starter(ledger, conductor)?;
        let thread = match ParentSeat::of(starter) {
            ParentSeat::Thread(thread) => Some(thread),
            ParentSeat::Agent(record) if record.actor.code_owned() => return None,
            ParentSeat::Agent(_) => None,
        };
        self.delivery_target(&Target::Agent(Box::new(starter.clone())), true)?;
        Some(Seat {
            agent_id: starter.id.clone(),
            // What the operator's screens call it: a pane agent's row title
            // (`delivery_title`, the label the task list draws) while its
            // pane hosts it, else its registration's name; a thread by its
            // number. Kept with the notice, so every screen, the phone's
            // included, names it alike.
            name: match thread {
                Some(thread) => format!("#{thread}"),
                None => self.delivery_title(&starter.actor).unwrap_or_else(|| {
                    starter
                        .name
                        .clone()
                        .unwrap_or_else(|| starter.actor.name.clone())
                }),
            },
            thread,
        })
    }

    /// Who `mission`'s safety net reaches now (D1, D2); none while it does
    /// not stand. With no Conductor present it is the operator's at once;
    /// with one, its first seat's until 20 minutes after that seat was told,
    /// or at once when there is no seat, or the letter was refused.
    pub(crate) fn net_reach<'a>(
        &self,
        mission: &'a Mission,
        ledger: Option<&Ledger>,
        now: u64,
    ) -> Option<NetReach<'a>> {
        let net = self.mission_safety_net(mission, now)?;
        if !net.conductor_present {
            return Some(NetReach::Operator { net, told: None });
        }
        Some(match &mission.net_parent {
            // Told when its letter was kept: the operator's 20 minutes count
            // from then.
            Some(told) => match told.letter {
                NetLetter::Sent { at_unix_ms, .. }
                    if now.saturating_sub(at_unix_ms) >= SAFETY_NET_AFTER_MS =>
                {
                    NetReach::Operator {
                        net,
                        told: Some(told),
                    }
                }
                NetLetter::Sent { .. } => NetReach::Parent { seat: None },
                // Owed is never told: the card waits for the letter, and a
                // letter still owed 20 minutes after it was owed counts as
                // refused, so nothing strands when the send never runs.
                NetLetter::Owed
                    if now.saturating_sub(told.told_at_unix_ms) < SAFETY_NET_AFTER_MS =>
                {
                    NetReach::Parent { seat: None }
                }
                NetLetter::Owed | NetLetter::Refused { .. } => {
                    NetReach::Operator { net, told: None }
                }
            },
            None => match ledger.and_then(|ledger| self.net_seat(mission, ledger)) {
                Some(seat) => NetReach::Parent { seat: Some(seat) },
                None => NetReach::Operator { net, told: None },
            },
        })
    }

    /// The safety net as the operator's card reads it, and the parent told
    /// first; none while it does not stand or is its parent's still.
    pub(crate) fn operator_safety_net<'a>(
        &self,
        mission: &'a Mission,
        ledger: Option<&Ledger>,
        now: u64,
    ) -> Option<(SafetyNet, Option<&'a NetParent>)> {
        match self.net_reach(mission, ledger, now)? {
            NetReach::Operator { net, told } => Some((net, told)),
            NetReach::Parent { .. } => None,
        }
    }

    /// When the operator's card of a mission whose parent was told comes
    /// up, if it has not: 20 minutes after the notice.
    pub(super) fn net_parent_due(&self, mission: &Mission, now: u64) -> Option<u64> {
        let told = mission.net_parent.as_ref()?;
        let from = match told.letter {
            NetLetter::Sent { at_unix_ms, .. } => at_unix_ms,
            NetLetter::Owed => told.told_at_unix_ms,
            NetLetter::Refused { .. } => return None,
        };
        let due = from.saturating_add(SAFETY_NET_AFTER_MS);
        (due > now).then_some(due)
    }

    /// Tells each mission's first seat once its safety net stands (D2, D3),
    /// sends each notice still owed (after a restart), and ends the episode
    /// of each mission that holds no node any more. Run where a mission's
    /// facts are judged and when a mission view comes due. Whether the
    /// book changed.
    pub(crate) fn drive_safety_net_parents(&mut self, now: u64) -> bool {
        if self.missions.book.missions.is_empty() || self.missions.unreadable.is_some() {
            return false;
        }
        let ledger = self.delivery_state().ok();
        let mut ended = Vec::new();
        let mut due = Vec::new();
        for mission in &self.missions.book.missions {
            if self.mission_unjudged(mission) {
                continue;
            }
            let held = mission.status.asks()
                && !crate::mission_health::held_nodes(mission, &self.operator_waits(mission))
                    .is_empty();
            if !held {
                if mission.net_parent.is_some() {
                    ended.push(mission.id.clone());
                }
                continue;
            }
            if self.net_put_away(mission) {
                continue;
            }
            if let Some(NetReach::Parent { seat: Some(seat) }) =
                self.net_reach(mission, ledger.as_deref(), now)
            {
                // The notice's words are written once, as it is owed, and
                // sent as they are, so a resend converges on its letter.
                let conductor = ledger
                    .as_deref()
                    .and_then(|ledger| self.conductor_record(mission, ledger))
                    .map_or_else(
                        || mission.conductor.actor.name.clone(),
                        |record| record.id.clone(),
                    );
                let body = self.net_letter_body(mission, &conductor);
                due.push((mission.id.clone(), seat, body));
            }
        }
        let changed = !ended.is_empty() || !due.is_empty();
        for id in ended {
            if let Some(mission) = self.missions.book.get_mut(&id) {
                mission.net_parent = None;
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.net_episode_ended", "mission": id,
                }));
            }
        }
        for (id, seat, body) in due {
            if let Some(mission) = self.missions.book.get_mut(&id) {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.net_parent_owed",
                    "mission": id, "parent": seat.agent_id, "thread": seat.thread,
                }));
                mission.net_parent = Some(NetParent {
                    agent_id: seat.agent_id,
                    name: seat.name,
                    thread: seat.thread,
                    told_at_unix_ms: now,
                    body,
                    letter: NetLetter::Owed,
                });
                mission.updated_at_unix_ms = now;
            }
        }
        if changed {
            self.save_missions();
        }
        self.send_net_letters(ledger.as_deref());
        changed
    }

    /// Whether the operator put `mission`'s row away after every fact the
    /// net holds now (`Mission::put_away_unix_ms`): the put-away ended the
    /// episode, and only a held fact newer than it begins the next, so the
    /// parent is not told again of what the operator already put away.
    fn net_put_away(&self, mission: &Mission) -> bool {
        let Some(at) = mission.put_away_unix_ms else {
            return false;
        };
        crate::mission_health::held_nodes(mission, &self.operator_waits(mission))
            .into_iter()
            .filter_map(|node| {
                Some(crate::mission_health::held_of(mission, mission.node_at(node))?.1)
            })
            .max()
            .is_none_or(|newest| newest <= at)
    }

    /// Sends the oldest owed notice, off the lock, on one worker for the
    /// whole core at a time, within `SEND_WITHIN`, and settles it by what
    /// became of it the moment it returns (`settle_net_letter`); the worker
    /// then starts the next owed one, so one slow send never holds back the
    /// time another was told. One whose parent cannot be addressed now is
    /// refused at once. The worker holds only a weak runtime, so it ends
    /// with the core.
    fn send_net_letters(&mut self, ledger: Option<&Ledger>) {
        if self.missions.net_sending {
            return;
        }
        let mut owed: Vec<(String, NetParent)> = self
            .missions
            .book
            .missions
            .iter()
            .filter_map(|mission| {
                let told = mission.net_parent.as_ref()?;
                matches!(told.letter, NetLetter::Owed).then(|| (mission.id.clone(), told.clone()))
            })
            .collect();
        owed.sort_by_key(|(_, told)| told.told_at_unix_ms);
        let now = super::unix_milliseconds();
        for (id, told) in owed {
            let at = told.told_at_unix_ms;
            // Owed 20 minutes, it already counts as refused and the operator
            // was asked: it is settled so, never sent late.
            if now.saturating_sub(at) >= SAFETY_NET_AFTER_MS {
                self.settle_net_letter(&id, at, Err(EXPIRED.into()), now);
                continue;
            }
            let prepared = match self.net_letter(&id, &told, ledger) {
                Ok(prepared) => prepared,
                Err(code) => {
                    self.settle_net_letter(&id, at, Err(code), super::unix_milliseconds());
                    continue;
                }
            };
            let mission = id.clone();
            let started = self.spawn_issue_worker(
                "safety-net-letter",
                move || {
                    prepared.run(SEND_WITHIN).and_then(|letter| {
                        letter["id"]
                            .as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| "letter_unavailable".to_owned())
                    })
                },
                move |runtime, kept| {
                    runtime.missions.net_sending = false;
                    let now = super::unix_milliseconds();
                    let changed = runtime.settle_net_letter(&mission, at, kept, now);
                    let ledger = runtime.delivery_state().ok();
                    runtime.send_net_letters(ledger.as_deref());
                    changed
                },
            );
            match started {
                Ok(()) => self.missions.net_sending = true,
                // A core with no worker to send on keeps them owed.
                Err(reason) => crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.net_parent_unsent",
                    "mission": id, "reason": reason,
                })),
            }
            return;
        }
    }

    /// The letter that tells `told`'s parent of mission `id`'s net, ready to
    /// send as Hide's own, in the words and to the registration the notice
    /// was written for, so a resend after a restart is the same letter
    /// (`mailbox::retried_send`); refused when that registration cannot be
    /// addressed now, which asks the operator at once.
    fn net_letter(
        &self,
        id: &str,
        told: &NetParent,
        ledger: Option<&Ledger>,
    ) -> Result<crate::delivery::worker::Prepared, String> {
        let ledger = ledger.ok_or("ledger_unavailable")?;
        let parent = ledger
            .agents
            .iter()
            .find(|record| record.id == told.agent_id && !record.ended)
            .ok_or("target_unavailable")?;
        let target = self
            .delivery_target(&Target::Agent(Box::new(parent.clone())), true)
            .ok_or("target_unavailable")?;
        let (client, authority, actor) = self.hide_delivery(SAFETY_NET_ROLE)?;
        Ok(crate::delivery::worker::Prepared::new(
            client,
            authority,
            actor,
            Some(target),
            Command::Send {
                target: parent.id.clone(),
                intent: format!("safety-net:{id}:{}", told.told_at_unix_ms),
                body: told.body.clone(),
                kind: "report".into(),
                now: false,
                force: false,
            },
        ))
    }

    /// What the parent reads: what it is, the mission, the Conductor, each
    /// held node and why, and the two ways on (D3).
    fn net_letter_body(&self, mission: &Mission, conductor: &str) -> String {
        let operator_waits = self.operator_waits(mission);
        let held: Vec<String> = crate::mission_health::held_nodes(mission, &operator_waits)
            .into_iter()
            .filter_map(|at| {
                let node = mission.node_at(at);
                let (reason, _, _) = crate::mission_health::held_of(mission, node)?;
                Some(format!(
                    "- node {} \"{}\": {}",
                    node.key,
                    node.title(),
                    held_words(reason)
                ))
            })
            .collect();
        let minutes = SAFETY_NET_AFTER_MS / 60_000;
        format!(
            "The Conductor you started, {conductor}, has rested {minutes} minutes with work of mission {} \"{}\" it has not settled.\n\
             Held:\n{}\n\
             Two ways on:\n\
             - Wake it: `hide letter send {conductor} --kind request --intent <key> --body \"<what to do>\"`.\n\
             - Leave it: the operator is asked {minutes} minutes from now.",
            mission.id,
            mission.title(),
            held.join("\n"),
        )
    }

    /// The operator's `Conductor에게 다시 맡기기` on the safety net's card
    /// (mission-144 D4): every raise stays, since one cleared that the
    /// Conductor then ignored (a worker that ended) would reach no one
    /// again; the Conductor is told, in one news cell of its own episode
    /// so it rings even after the raises did, the held nodes and the parent
    /// told first; and the net's 20 minutes start again from now, as at the
    /// Conductor's arrival, so the card leaves at once and comes back to the
    /// operator if the Conductor rests 20 minutes with them still held. A
    /// card that has since moved (the net gone, or standing since another
    /// time) is refused, as is one with no Conductor present.
    pub(super) fn mission_hand_back(
        &mut self,
        payload: &super::mission_health::MissionAttentionPayload,
        now: u64,
    ) -> Result<bool, String> {
        let ledger = self.delivery_state().ok();
        let mission = self
            .missions
            .book
            .get(&payload.mission)
            .ok_or("mission_unknown")?;
        let (net, told) = self
            .operator_safety_net(mission, ledger.as_deref(), now)
            .ok_or("mission_attention_moved")?;
        if payload.since_unix_ms != Some(net.since_unix_ms) {
            return Err("mission_attention_moved".into());
        }
        if !net.conductor_present {
            return Err("mission_not_conducted".into());
        }
        let nodes: Vec<String> = net
            .nodes
            .iter()
            .map(|&at| mission.node_at(at).key.clone())
            .collect();
        let parent = told.map(|told| match told.thread {
            Some(thread) => format!("Hide Bot thread #{thread}"),
            None => told.name.clone(),
        });
        let first = nodes.first().cloned().ok_or("mission_attention_moved")?;
        let mut wake = super::missions::wake_about(
            first,
            None,
            crate::missions::WakeEvent::Resolved,
            None,
            Some(format!("hand-back:{now}")),
        );
        wake.action = Some(OperatorAction::HandBack);
        wake.handed_back = Some(crate::missions::HandedBack {
            nodes: nodes.clone(),
            parent,
        });
        let mission = self
            .missions
            .book
            .get_mut(&payload.mission)
            .ok_or("mission_unknown")?;
        if super::missions::record(mission, wake).is_none() {
            return Err("mission_wakes_full".into());
        }
        mission.updated_at_unix_ms = now;
        let events = nodes
            .iter()
            .map(|node| {
                let mut event = crate::mission_events::MissionEvent::new(
                    now,
                    crate::mission_events::EventKind::Resolved,
                )
                .node(node);
                event.action = Some(OperatorAction::HandBack);
                event
            })
            .collect();
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.handed_back",
            "mission": payload.mission, "nodes": nodes.len(),
        }));
        self.save_missions();
        self.record_mission_events(&payload.mission, events);
        self.note_conductor_arrived(&payload.mission, now);
        Ok(true)
    }

    /// What became of the notice of mission `id` owed at `at`: kept as a
    /// letter at `now`, which the operator's 20 minutes count from, or
    /// refused, when the operator is asked at once. A notice of
    /// another episode since is left as it is. Whether the book changed.
    pub(super) fn settle_net_letter(
        &mut self,
        id: &str,
        at: u64,
        kept: Result<String, String>,
        now: u64,
    ) -> bool {
        let Some(told) = self
            .missions
            .book
            .get_mut(id)
            .and_then(|mission| mission.net_parent.as_mut())
            .filter(|told| told.told_at_unix_ms == at && told.letter == NetLetter::Owed)
        else {
            return false;
        };
        // A letter kept once the notice had been owed 20 minutes comes after
        // the operator was asked in its place (`net_reach`): the notice
        // stays refused, so a late send never takes a standing card back.
        let kept = kept.and_then(|letter| {
            if now.saturating_sub(at) >= SAFETY_NET_AFTER_MS {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.net_parent_late",
                    "mission": id, "letter_id": letter,
                }));
                Err(EXPIRED.to_owned())
            } else {
                Ok(letter)
            }
        });
        match kept {
            Ok(letter) => {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.net_parent_told",
                    "mission": id, "parent": told.agent_id, "letter_id": letter,
                }));
                told.letter = NetLetter::Sent {
                    letter,
                    at_unix_ms: now,
                };
            }
            Err(reason) => {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.net_parent_refused",
                    "mission": id, "parent": told.agent_id, "code": reason,
                }));
                told.letter = NetLetter::Refused { reason };
            }
        }
        self.save_missions();
        true
    }
}

/// A held node's reason in the parent's letter.
fn held_words(reason: HeldReason) -> String {
    match reason {
        HeldReason::Raise(reason) => {
            format!("raised as {}", reason.as_str().replace('_', " "))
        }
        HeldReason::Cell(crate::mission_health::CellReason::WarningStopped) => {
            "its worker stopped and was warned".to_owned()
        }
        HeldReason::Cell(crate::mission_health::CellReason::WarningReviewFails) => {
            "stopped at its review round limit, waiting on the Conductor's choice".to_owned()
        }
    }
}

/// The choices on the row of a node the safety net holds for `reason`
/// (mission-144 D4): `resume` always, and `drop` on a cell and on a raise
/// whose own choices take it (`AttentionReason::choices`), so a refused
/// close, an unproven merge or an unplanned pull request offers `resume`
/// only.
pub(crate) fn held_choices(reason: HeldReason, conductor: bool) -> Vec<OperatorAction> {
    let drops = match reason {
        HeldReason::Raise(reason) => reason.choices(conductor).contains(&OperatorAction::Drop),
        HeldReason::Cell(_) => true,
    };
    std::iter::once(OperatorAction::Resume)
        .chain(drops.then_some(OperatorAction::Drop))
        .collect()
}
