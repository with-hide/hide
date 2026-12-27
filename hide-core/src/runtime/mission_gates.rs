//! A node's human gate at run time (PRD mission-human-gate D-02, D-09-D-12,
//! D-21-D-24): when a gate is reached, the decision the core raises for
//! it, the one entry the operator's answer passes or reopens it through,
//! whether it came from the decision card, the phone or the Conductor's
//! pane, and the gate's state as the map reads it.
//!
//! A gate is a node's `human` line (`mission_criteria`), so the core's
//! refusal of a node's done while a line is unmet already holds the node
//! and every node behind it. Nothing here runs for a node without one: a
//! mission with no gate is read, raised and settled as before (D-24).
//!
//! Everything runs under the lock and reads only what the core holds: the
//! book, the lines' heads as `node_unmet` judges them and the Conductor's
//! presence. No process, file or network is touched; the save and the
//! letters go through the book's save thread and the mission wakes.

#[cfg(test)]
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use super::Runtime;
use crate::delivery::Actor;
use crate::mission_criteria::{CriterionKind, CriterionState, GATE_KEY, GateVia};
use crate::mission_events::{AnswerSource, EventKind, MissionEvent};
use crate::missions::{
    AttentionReason, GateWhen, Mission, MissionStatus, Node, NodePatch, NodeStatus, PendingWake,
    Question, WakeEvent, answer_text, asks_gate as asks, gate_asked, push_view_link,
};
use crate::model::InterfaceLanguage;

/// How long a reached gate waits before the map says it has waited long
/// (D-22): nothing passes or is sent on its own then.
pub(crate) const LONG_WAIT_MS: u64 = 24 * 60 * 60_000;

/// The operator's answer to a gate (D-11).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GateAnswer {
    /// `계속 진행`: the line passes.
    Pass,
    /// `고칠 점 있음` or a written answer: the words go to the node's worker
    /// as a defect and the gate stays open.
    Fix,
    /// `끝으로` on a raise (PRD mission-node-simple D-15): the operator goes
    /// past every line the node left open, its gate with them, so it
    /// passes whether or not it was reached yet.
    Past,
}

impl GateAnswer {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fix => "fix",
            Self::Past => "past",
        }
    }
}

/// Where a node's gate stands, derived from its line and the open decision
/// (D-09), never stored apart.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionGateState"))]
pub enum GateState {
    /// Its node's own lines are not all met yet and nothing was shown.
    Ahead,
    /// Reached: the node waits on the operator's answer.
    Open,
    /// The operator passed it.
    Passed,
}

/// A node's gate as the map, the phone and `hide mission show` read it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionGate"))]
pub struct GateView {
    pub state: GateState,
    /// What the operator looks at, as the plan names it.
    pub look: String,
    /// Whether it asks before the node starts or once its own lines are
    /// met (PRD node-presets D-06).
    pub when: GateWhen,
    /// The key of the mission's decision that asks it now; none while it
    /// waits for the decision to be free, or once it passed.
    pub ask: Option<u64>,
    /// When it was asked, while it is open and asked: the waiting time.
    pub since_unix_ms: Option<u64>,
    /// When it has waited long (`오래 기다림`, D-22): the shell compares it
    /// with its own clock, so no timer of the core's moves it.
    pub long_wait_at_unix_ms: Option<u64>,
    /// Where the operator's pass came from, and their words.
    pub via: Option<GateVia>,
    pub said: Option<String>,
    /// How many cells of the node's steps bar stand before its 👤 pin
    /// (`gate_pin`): decided here once, so the desktop's card and the
    /// phone's draw it at the same place; none while the bar has no cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin: Option<u32>,
}

/// Where a gate's 👤 pin stands on a node's steps bar, as the number of
/// cells before it. `bar` is the list the bar is drawn from, in its order,
/// each step whether it is dropped (a dropped step is no cell): the
/// worker's own plan once a step is left in it (`plans::bar_steps`), else
/// the Conductor's steps. With a step named, the pin stands right after it, after
/// the cells of the first `after` steps of that list, so after the last
/// cell when the worker's plan is shorter; with none, before the first cell
/// for a start gate and after the last for an end gate. None with no cell.
pub(crate) fn gate_pin(when: GateWhen, after: Option<u32>, bar: &[bool]) -> Option<u32> {
    let cells = |steps: &[bool]| {
        u32::try_from(steps.iter().filter(|dropped| !**dropped).count()).unwrap_or(u32::MAX)
    };
    (cells(bar) > 0).then(|| match (after, when) {
        (Some(after), _) => {
            let named = usize::try_from(after).map_or(bar.len(), |after| after.min(bar.len()));
            cells(&bar[..named])
        }
        (None, GateWhen::Start) => 0,
        (None, GateWhen::End) => cells(bar),
    })
}

/// Whether `node` has an end gate the operator has not passed, on a node
/// that works in a mission that runs: whether it is reached yet or not.
fn end_gate_unpassed(mission: &Mission, node: Node<'_>) -> bool {
    matches!(
        mission.status,
        MissionStatus::Running | MissionStatus::MergeWait
    ) && node.status == NodeStatus::Working
        && crate::mission_criteria::gate(&node.criteria)
            .is_some_and(|line| line.when == GateWhen::End && line.state != CriterionState::Pass)
}

/// The two fixed choices of a gate's decision, in the interface language;
/// `직접 답하기` is the card's written answer, which every decision has.
fn gate_options(language: InterfaceLanguage) -> Vec<String> {
    let (pass, fix) = match language {
        InterfaceLanguage::Korean => ("계속 진행", "고칠 점 있음"),
        InterfaceLanguage::Japanese => ("このまま進める", "直す点がある"),
        InterfaceLanguage::SimplifiedChinese => ("继续进行", "有需要修改的地方"),
        InterfaceLanguage::English => ("Go on", "Something to fix"),
    };
    vec![pass.to_owned(), fix.to_owned()]
}

/// A gate's question (D-16, B16): what to look at, then a request to check
/// it and report back.
fn gate_question(look: &str, language: InterfaceLanguage) -> String {
    match language {
        InterfaceLanguage::Korean => format!("{look} 확인하고 알려 주세요"),
        InterfaceLanguage::Japanese => format!("{look}を確認して知らせてください"),
        InterfaceLanguage::SimplifiedChinese => format!("请查看{look}后告诉我"),
        InterfaceLanguage::English => format!("Check {look} and tell me"),
    }
}

impl Runtime {
    /// Whether `node`'s gate is reached now (D-10): an end gate once the
    /// node works and the Conductor showed what to look at, or once the
    /// lines of its own work are met (`own_lines_met`), before its CI and
    /// checkers (operator decision 2026-11-14); a start gate (PRD
    /// node-presets D-06) once the node could start, not started and every
    /// node it depends on done, with no fix the operator asked for still
    /// open, as an end gate waits for that fix.
    pub(super) fn gate_reached(&self, mission: &Mission, node: Node<'_>) -> bool {
        let Some(line) = crate::mission_criteria::gate(&node.criteria)
            .filter(|line| line.state != CriterionState::Pass)
        else {
            return false;
        };
        match line.when {
            GateWhen::End => {
                node.status == NodeStatus::Working
                    && (!line.shown.is_empty() || self.own_lines_met(mission, node))
            }
            GateWhen::Start => {
                crate::mission_health::could_start(mission, node, &self.lines_now(mission))
                    && open_fix(node).is_none()
            }
        }
    }

    /// Whether the lines `node`'s worker answers for
    /// (`CriterionKind::worker_answers`) are met, as the done refusal judges
    /// them; an operator who looks at the work then does not wait for its
    /// CI, review or verification, which run beside the look (operator
    /// decision 2026-11-14: a look after a review sent the review round
    /// again). A node with none of those lines, a waiting (external) node,
    /// waits for every line as before.
    fn own_lines_met(&self, mission: &Mission, node: Node<'_>) -> bool {
        let unmet = self.node_unmet(mission, node);
        if !node.criteria.iter().any(|line| line.kind.worker_answers()) {
            return unmet == [GATE_KEY];
        }
        // A key no line has is the CI of a pull request GitHub has not
        // reported yet (`node_unmet`), which is not the worker's either.
        unmet.iter().all(|key| {
            node.criteria
                .iter()
                .find(|line| line.key == *key)
                .is_none_or(|line| !line.kind.worker_answers())
        })
    }

    /// Whether `node`'s gate waits on the operator now: reached, or asked by
    /// the open decision, in a mission that runs, on a node at work for an
    /// end gate and on one not started for a start gate.
    pub(super) fn gate_open(&self, mission: &Mission, node: Node<'_>) -> bool {
        let Some(line) = crate::mission_criteria::gate(&node.criteria)
            .filter(|line| line.state != CriterionState::Pass)
        else {
            return false;
        };
        let place = match line.when {
            GateWhen::End => node.status == NodeStatus::Working,
            GateWhen::Start => !node.started(),
        };
        matches!(
            mission.status,
            MissionStatus::Running | MissionStatus::MergeWait
        ) && place
            && (asks(mission.question.as_ref(), node) || self.gate_reached(mission, node))
    }

    /// Refuses a plan that would take from the operator a gate that is
    /// theirs now (PRD bot-thread-conductor D-19, B21), whoever conducts:
    /// a gate that waits on their answer (`gate_open`) keeps its node, the
    /// node's kind and preset (the work the gate looks at), and asks where it
    /// did, before the node starts or at its end after the same step, so no
    /// work goes past it unanswered; a gate they passed keeps all that and
    /// its words, so their pass is never carried to other work or replaced
    /// by another gate. Rewording a waiting gate of the same work is no
    /// removal: it stays the node's gate and asks again in its new words. A
    /// gate still ahead, and every other change to the same node, are the
    /// plan's as before.
    pub(super) fn keep_operator_gates(
        &self,
        current: &Mission,
        next: &Mission,
    ) -> Result<(), String> {
        for node in current.nodes() {
            let Some(line) = crate::mission_criteria::gate(&node.criteria) else {
                continue;
            };
            let passed = line.state == CriterionState::Pass;
            if !self.gate_held(current, node) {
                continue;
            }
            let kept = next
                .node(&node.key)
                .filter(|after| {
                    after.plan.kind == node.plan.kind && after.plan.preset == node.plan.preset
                })
                .and_then(|after| crate::mission_criteria::gate(&after.state.criteria))
                .is_some_and(|after| {
                    after.when == line.when
                        && after.after == line.after
                        && (!passed || after.text == line.text)
                });
            if !kept {
                return Err(crate::coordination::refusal(
                    "mission_gate_operator_only",
                    &node.key,
                ));
            }
        }
        Ok(())
    }

    /// Whether `node`'s gate is the operator's now: it waits on their
    /// answer, or they passed it (PRD bot-thread-conductor D-19).
    pub(super) fn gate_held(&self, mission: &Mission, node: Node<'_>) -> bool {
        crate::mission_criteria::gate(&node.criteria)
            .is_some_and(|line| line.state == CriterionState::Pass)
            || self.gate_open(mission, node)
    }

    /// Whether each of `mission`'s nodes, in the record's order, waits on
    /// the operator's answer to its gate and owes nothing else: a start gate
    /// open, or an end gate open with every other line met. An end gate
    /// that asks while the node's checks, review or CI still run excuses no
    /// stall, stop or quiet of it or of the mission (`mission_health`,
    /// `stall_excused`).
    pub(super) fn operator_waits(&self, mission: &Mission) -> Vec<bool> {
        mission
            .nodes()
            .map(|node| self.waits_on_operator(mission, node))
            .collect()
    }

    /// One node's answer of `operator_waits`.
    pub(super) fn waits_on_operator(&self, mission: &Mission, node: Node<'_>) -> bool {
        self.gate_open(mission, node)
            && crate::mission_criteria::gate(&node.criteria).is_some_and(|line| {
                line.when == GateWhen::Start || self.node_unmet(mission, node) == [GATE_KEY]
            })
    }

    /// `node`'s gate as the map reads it, its pin on the steps bar drawn
    /// from the worker's `plan` or else the node's own steps; none for a
    /// node without one.
    pub(super) fn gate_view(
        &self,
        mission: &Mission,
        node: Node<'_>,
        plan: Option<&crate::plans::PlanView>,
    ) -> Option<GateView> {
        let line = crate::mission_criteria::gate(&node.criteria)?;
        let look = line.text.clone().unwrap_or_default();
        let dropped =
            |step: &crate::plans::StepView| step.status == crate::plans::StepStatus::Dropped;
        let bar: Vec<bool> =
            match plan.and_then(|plan| crate::plans::bar_steps(&plan.steps, dropped)) {
                Some(steps) => steps.into_iter().map(dropped).collect(),
                None => vec![false; node.plan.steps.len()],
            };
        let pin = gate_pin(line.when, line.after, &bar);
        if line.state == CriterionState::Pass {
            return Some(GateView {
                state: GateState::Passed,
                look,
                when: line.when,
                ask: None,
                since_unix_ms: None,
                long_wait_at_unix_ms: None,
                via: line.via,
                said: line.evidence.clone(),
                pin,
            });
        }
        let open = self.gate_open(mission, node);
        let asked = mission
            .question
            .as_ref()
            .filter(|_| open && asks(mission.question.as_ref(), node));
        // Asked or not, a gate no Conductor stands for is waited on from the
        // raise that makes it the mission's own item.
        let since = asked.map(|question| question.asked_at_unix_ms).or_else(|| {
            node.attention
                .as_ref()
                .filter(|attention| open && attention.reason == AttentionReason::HumanGate)
                .map(|attention| attention.since_unix_ms)
        });
        Some(GateView {
            state: if open {
                GateState::Open
            } else {
                GateState::Ahead
            },
            look,
            when: line.when,
            ask: asked.map(|question| question.key),
            since_unix_ms: since,
            long_wait_at_unix_ms: since.map(|since| since.saturating_add(LONG_WAIT_MS)),
            via: None,
            said: None,
            pin,
        })
    }

    /// The one entry the operator's answer to a gate goes through (D-11,
    /// D-12, D-21), whether it came from the decision card, the phone or
    /// the Conductor relaying their words from its pane: `Pass` passes the
    /// line with the words and where they came from; `Fix` leaves it open
    /// and sends the words to the node's worker as a defect, so the node
    /// works again and its gate is raised anew once its lines are met;
    /// `Past`, the operator's `끝으로` on a raise, passes it as `Pass` does
    /// whether or not it waits yet, and so does the Conductor relaying the
    /// operator's `Pass` from its pane before an end gate asks. The gate's
    /// decision and its raise go with any of them, and the Conductor is
    /// told. Any other answer to a gate not waiting on the operator, or an
    /// answer with no words, is refused with its reason and passes nothing.
    pub(super) fn settle_gate(
        &mut self,
        id: &str,
        key: &str,
        answer: GateAnswer,
        (via, option): (GateVia, Option<u8>),
        words: &str,
        now: u64,
    ) -> Result<bool, String> {
        let words = match answer_text(words) {
            Some(words) => words,
            None if words.trim().is_empty() => return Err("mission_gate_words_missing".into()),
            None => return Err("mission_answer_invalid".into()),
        };
        let mission = self.missions.book.get(id).ok_or("mission_unknown")?;
        match mission.status {
            MissionStatus::Cancelled => return Err("mission_cancelled".into()),
            MissionStatus::Done => return Err("mission_closed".into()),
            _ => {}
        }
        let at = mission
            .nodes()
            .position(|node| node.key == key)
            .ok_or("mission_node_unknown")?;
        let node = mission.node_at(at);
        let line = crate::mission_criteria::gate(&node.criteria)
            .ok_or_else(|| crate::coordination::refusal("mission_gate_none", key))?;
        // The same pass again changes nothing (engineering principle 11).
        if line.state == CriterionState::Pass {
            return match answer {
                GateAnswer::Pass | GateAnswer::Past => Ok(false),
                GateAnswer::Fix => Err(crate::coordination::refusal("mission_gate_not_open", key)),
            };
        }
        // The operator's OK the Conductor relays may come before an end gate
        // asks: they looked at the screens shown while the node still works,
        // and its other lines still hold the node until they are met. A fix
        // before that is the Conductor's letter to the worker, not a defect.
        // Once open, a gate of either kind takes the relayed answer as it
        // takes the card's (PRD node-presets B3); a start gate takes none
        // before, since its node has nothing to show yet.
        let answerable = match answer {
            GateAnswer::Past => true,
            GateAnswer::Pass if via == GateVia::Pane && end_gate_unpassed(mission, node) => true,
            GateAnswer::Pass | GateAnswer::Fix => self.gate_open(mission, node),
        };
        if !answerable {
            return Err(crate::coordination::refusal("mission_gate_not_open", key));
        }
        let asked = asks(mission.question.as_ref(), node)
            .then(|| mission.question.as_ref().map_or(0, |question| question.key));
        let before = node.state.clone();
        let mut next = node.state.clone();
        let mut events = Vec::new();
        let mut answered = MissionEvent::new(now, EventKind::Answered)
            .node(key)
            .line(Some(&words));
        answered.source = Some(match via {
            GateVia::Card | GateVia::Phone => AnswerSource::Banner,
            GateVia::Pane => AnswerSource::Conversation,
        });
        answered.criterion = Some(GATE_KEY.to_owned());
        events.push(answered);
        let defect = match answer {
            GateAnswer::Pass | GateAnswer::Past => {
                let line = next
                    .criteria
                    .iter_mut()
                    .find(|line| line.kind == CriterionKind::Human)
                    .ok_or("mission_gate_none")?;
                line.pass_gate(words.clone(), via, now);
                None
            }
            GateAnswer::Fix => {
                let defect = crate::mission_criteria::push_defect(
                    &mut next.criteria,
                    words.clone(),
                    None,
                    crate::mission_criteria::operator(now),
                )?;
                if let Some(line) = next.criteria.iter_mut().find(|line| line.key == defect) {
                    line.via = Some(via);
                }
                // The look the operator answered is spent: the gate asks
                // again on the next showing or once the fix is recorded.
                if let Some(line) = next
                    .criteria
                    .iter_mut()
                    .find(|line| line.kind == CriterionKind::Human)
                {
                    line.asked = None;
                    line.shown.clear();
                }
                // Before its start the node has no work to send back: the
                // words wait as a line, and the gate asks again once the
                // Conductor made the fix and recorded that line, holding no
                // decision meanwhile, as an end gate does (PRD node-presets
                // D-06).
                if line.when == GateWhen::Start {
                    Some(defect)
                } else {
                    next.reopened = next.reopened.saturating_add(1);
                    if next.status != NodeStatus::Working {
                        next = crate::missions::apply_patch(
                            Node::new(node.plan, &next),
                            &NodePatch {
                                status: Some(NodeStatus::Working),
                                ..NodePatch::default()
                            },
                            now,
                        )?;
                    }
                    let mut event = MissionEvent::new(now, EventKind::Reopened)
                        .node(key)
                        .line(Some(&words));
                    event.count = Some(u32::from(next.reopened));
                    events.push(event);
                    events.extend(
                        super::mission_events::node_events(&before, &next, now)
                            .into_iter()
                            .filter(|event| event.kind == EventKind::Node),
                    );
                    Some(defect)
                }
            }
        };
        // Its raise goes with the answer, and is raised again by the next
        // arrival rather than held back as one already handled; a raise of
        // another cause on the node is not the gate's to settle.
        if next
            .attention
            .as_ref()
            .is_some_and(|attention| attention.reason == AttentionReason::HumanGate)
        {
            super::mission_health::settle(id, &mut next, "operator");
        }
        let cause = crate::missions::cause_key(AttentionReason::HumanGate, None, None);
        next.handled.retain(|handled| *handled != cause);
        // A gate is already settled. Its card and status cell always go
        // through, even when every slot holds an unacknowledged answer.
        let notice = self
            .conductor_thread(&mission.conductor.actor)
            .filter(|_| answer != GateAnswer::Past)
            .and_then(|thread| Some((thread, asked?, mission.decision.clone()?)));
        let keep = notice
            .as_ref()
            .is_some_and(|(thread, _, _)| self.reserve_thread_answer(*thread));
        let target = self.missions.book.get_mut(id).ok_or("mission_unknown")?;
        if let Some(asked) = asked {
            if keep && let Some(question) = target.decision.take() {
                target.turn_answers.push(crate::missions::TurnAnswer {
                    question,
                    node: Some(key.to_owned()),
                    gate: true,
                    answer: crate::missions::Answer {
                        key: asked,
                        text: words.clone(),
                        option,
                        at_unix_ms: now,
                        delivered: false,
                        unconfirmed: false,
                    },
                });
            }
            super::mission_criteria::note_decided(target, asked, Some(key));
            target.decision = None;
            target.question = None;
            target.answer = None;
            target.answer_failed = None;
            self.missions.answers_held.remove(id);
        }
        let worker = next.agent_id.clone();
        target.nodes[at] = next;
        target.updated_at_unix_ms = now;
        let gate_wake = |to: Option<String>| PendingWake {
            seq: 0,
            node: key.to_owned(),
            pr: None,
            repo: None,
            event: match answer {
                GateAnswer::Pass | GateAnswer::Past => WakeEvent::GatePassed,
                GateAnswer::Fix => WakeEvent::GateFix,
            },
            head: None,
            to,
            reason: None,
            why: None,
            action: None,
            warning: None,
            ci: None,
            line: None,
            key: Some(format!(
                "gate:{key}:{}:{}:{now}",
                answer.as_str(),
                via.as_str()
            )),
            since_unix_ms: None,
            notified: false,
            opened_seq: None,
            round: None,
            owed: Vec::new(),
            handed_back: None,
        };
        let mut wakes = vec![gate_wake(None)];
        // The words reach the node's worker themselves, so a gate answered
        // with no Conductor there still sends the node back to its work.
        if answer == GateAnswer::Fix
            && let Some(worker) = worker
        {
            wakes.push(gate_wake(Some(worker)));
        }
        for mut wake in wakes {
            target.wake_seq += 1;
            wake.seq = target.wake_seq;
            super::missions::push_wake(target, wake);
        }
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.gate_settled",
            "mission": id, "node": key, "via": via.as_str(), "defect": defect,
            "answer": answer.as_str(),
        }));
        self.record_mission_events(id, events);
        if let Some((_, asked, question)) = notice {
            self.desk_note_mission_answer(super::mission_events::answer_to_draw(
                id,
                &question,
                words,
                option,
                asked,
                Some(key.to_owned()),
                now,
            ));
        }
        Ok(true)
    }

    /// `hide mission gate` (D-21, B8, B21): the Conductor relays the
    /// operator's answer given in its pane, with their words quoted. Only
    /// the Conductor relays, and never without the words: the gate is the
    /// operator's, and the record keeps what they said.
    pub(super) fn relay_gate(
        &mut self,
        actor: &Actor,
        named: Option<&str>,
        node: &str,
        (pass, said): (bool, String),
        now: u64,
    ) -> Result<(Value, bool), String> {
        let id = self.gate_mission(actor, named)?;
        // A Hide Bot thread relays no one's words: its box takes the
        // operator's and an outside connection's alike, so only the
        // operator's own answer on a screen passes or reopens its gate (PRD
        // bot-thread-conductor D-09, B19).
        if self.conductor_thread(actor).is_some() {
            return Err(crate::coordination::refusal(
                "mission_gate_operator_only",
                node,
            ));
        }
        let answer = if pass {
            GateAnswer::Pass
        } else {
            GateAnswer::Fix
        };
        let changed = self.settle_gate(&id, node, answer, (GateVia::Pane, None), &said, now)?;
        Ok((self.gate_answer(actor, &id), changed))
    }

    /// `hide mission gate <node> --show` (operator decision 2026-11-14): the
    /// Conductor shows the operator what the node's end gate looks at while
    /// the node still works, so the gate asks on the map now rather than
    /// only in the Conductor's pane. The Views it names are kept on the
    /// gate's line, never in the Conductor's own Views another question
    /// would take, and join the gate's question: at once when it asks
    /// already, else when it asks. Only the Conductor shows, and only an end
    /// gate not passed on a node at work in a mission that runs; a start
    /// gate asks by itself once its node could start, and a gate that passed
    /// is refused (`mission_gate_passed`), since its screens would reach no
    /// one.
    pub(super) fn show_gate(
        &mut self,
        actor: &Actor,
        named: Option<&str>,
        key: &str,
        show: &[String],
        now: u64,
    ) -> Result<(Value, bool), String> {
        let id = self.gate_mission(actor, named)?;
        // A path the CLI opened for this showing is already among the Views
        // the Conductor opened (`link_mission_view`), which its next question
        // takes: shown, it belongs to this gate alone, and refused, to no
        // question at all.
        let place = self.show_place(&id, actor);
        let mut forgot = false;
        if let Some(mission) = self.missions.book.get_mut(&id) {
            let before = mission.conductor_views.len();
            mission.conductor_views.retain(|known| {
                !(place.as_ref().is_some_and(|(device, checkout)| {
                    known.device_id == *device && known.checkout_path == *checkout
                }) && show.contains(&known.display_id))
            });
            forgot = mission.conductor_views.len() != before;
        }
        let shown = self.show_gate_views(actor, &id, key, show, now);
        if shown.is_err() && forgot {
            self.save_missions();
        }
        shown
    }

    fn show_gate_views(
        &mut self,
        actor: &Actor,
        id: &str,
        key: &str,
        show: &[String],
        now: u64,
    ) -> Result<(Value, bool), String> {
        let mission = self.missions.book.get(id).ok_or("mission_unknown")?;
        let node = mission.node(key).ok_or("mission_node_unknown")?;
        let line = crate::mission_criteria::gate(&node.criteria)
            .ok_or_else(|| crate::coordination::refusal("mission_gate_none", key))?;
        if line.state == CriterionState::Pass {
            return Err(crate::coordination::refusal("mission_gate_passed", key));
        }
        if !end_gate_unpassed(mission, node) {
            return Err(crate::coordination::refusal("mission_gate_not_open", key));
        }
        let asking = asks(mission.question.as_ref(), node);
        let links = self.question_view_links(id, actor, show, None, false)?;
        let target = self.missions.book.get_mut(id).ok_or("mission_unknown")?;
        if let Some(question) = target.question.as_mut().filter(|_| asking) {
            for link in &links {
                push_view_link(&mut question.views, link.clone());
            }
        }
        if let Some(line) = target
            .nodes
            .iter_mut()
            .find(|node| node.key == key)
            .and_then(|node| {
                node.criteria
                    .iter_mut()
                    .find(|line| line.kind == CriterionKind::Human)
            })
        {
            for link in links {
                push_view_link(&mut line.shown, link);
            }
        }
        target.updated_at_unix_ms = now;
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.gate_shown",
            "mission": id, "node": key, "views": show.len(), "asking": asking,
        }));
        self.save_missions();
        self.raise_gates(id, now);
        Ok((self.gate_answer(actor, id), true))
    }

    /// The mission a gate command of `actor`'s means: the one it names, else
    /// the open one it conducts; only its Conductor gives one.
    fn gate_mission(&self, actor: &Actor, named: Option<&str>) -> Result<String, String> {
        let id = match named {
            Some(id) => self
                .missions
                .book
                .get(id)
                .ok_or("mission_unknown")?
                .id
                .clone(),
            None => self
                .missions
                .book
                .conducted_open(actor)
                .ok_or("mission_none")?
                .id
                .clone(),
        };
        let mission = self.missions.book.get(&id).ok_or("mission_unknown")?;
        if !mission.conductor.actor.same_identity(actor) {
            return Err("mission_not_conductor".into());
        }
        Ok(id)
    }

    /// The mission as a gate command answers it, read as `actor` reads it.
    fn gate_answer(&self, actor: &Actor, id: &str) -> Value {
        let ledger = self.delivery_state().ok();
        let caller = super::mission_criteria::Caller::of(
            actor,
            ledger.as_deref(),
            &self.missions.book.missions,
        );
        json!({"mission": self.mission_view_for(id, &caller)})
    }

    /// Brings `id`'s gates to where its nodes stand (D-10, D-17, D-23),
    /// after each health evaluation: a decision asking a gate that no
    /// longer waits goes; a reached gate asks the operator through the
    /// mission's decision once that is free, its two fixed choices and the
    /// Views linked as a `decide` links them; and with no Conductor there a
    /// gate that waits is the mission's own raise to the operator, which a
    /// Conductor coming back takes off again, since the decision on its row
    /// says it. A mission without a gate is left as it is. Whether the book
    /// changed.
    pub(super) fn raise_gates(&mut self, id: &str, now: u64) -> bool {
        let Some(mission) = self.missions.book.get(id) else {
            return false;
        };
        let gated = mission
            .nodes()
            .any(|node| crate::mission_criteria::gate(&node.criteria).is_some());
        if !gated || self.mission_unjudged(mission) {
            return false;
        }
        let present = mission.status.open() && self.conductor_present(&mission.conductor.actor);
        let stale_ask = gate_asked(mission)
            .filter(|node| !self.gate_open(mission, *node))
            .map(|node| node.key.clone());
        let reached: Vec<String> = mission
            .nodes()
            .filter(|node| self.gate_reached(mission, *node))
            .map(|node| node.key.clone())
            .collect();
        let open: Vec<String> = mission
            .nodes()
            .filter(|node| self.gate_open(mission, *node))
            .map(|node| node.key.clone())
            .collect();
        let mut changed = false;
        let mut events = Vec::new();
        if let Some(key) = stale_ask {
            let target = self.missions.book.get_mut(id).expect("read above");
            target.decision = None;
            target.question = None;
            target.answer = None;
            target.answer_failed = None;
            if let Some(line) = target
                .nodes
                .iter_mut()
                .find(|node| node.key == key)
                .and_then(|node| {
                    node.criteria
                        .iter_mut()
                        .find(|line| line.kind == CriterionKind::Human)
                })
            {
                line.asked = None;
            }
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.gate_withdrawn",
                "mission": id, "node": key,
            }));
            changed = true;
        }
        let free = self
            .missions
            .book
            .get(id)
            .is_some_and(|mission| mission.decision.is_none() && mission.status.open());
        if free && let Some(key) = reached.first() {
            changed |= self.ask_gate(id, key, now, &mut events);
        }
        let target = self.missions.book.get_mut(id).expect("read above");
        let cause = crate::missions::cause_key(AttentionReason::HumanGate, None, None);
        for node in target.nodes.iter_mut() {
            let raised = node
                .attention
                .as_ref()
                .is_some_and(|attention| attention.reason == AttentionReason::HumanGate);
            if raised && (present || !open.contains(&node.key)) {
                super::mission_health::settle(id, node, "hide");
                node.handled.retain(|handled| *handled != cause);
                changed = true;
            }
        }
        if !present {
            for key in &open {
                let raised = super::mission_health::raise(
                    target,
                    key,
                    AttentionReason::HumanGate,
                    None,
                    now,
                );
                changed |= !raised.is_empty();
                events.extend(raised);
            }
        }
        if changed {
            target.updated_at_unix_ms = now;
            self.record_mission_events(id, events);
            self.save_missions();
        }
        changed
    }

    /// Asks the operator about node `key`'s gate as the mission's decision
    /// (D-04, D-16, B5, B16): `<what to look at> 확인하고 알려 주세요` with
    /// `계속 진행` and `고칠 점 있음`, in the interface language, linked to
    /// the Views the Conductor and the node's worker opened as a `decide`
    /// for that node links them.
    fn ask_gate(&mut self, id: &str, key: &str, now: u64, events: &mut Vec<MissionEvent>) -> bool {
        let language = self.interface_language();
        let Some(mission) = self.missions.book.get(id) else {
            return false;
        };
        let Some(look) = mission
            .node(key)
            .and_then(|node| crate::mission_criteria::gate(&node.state.criteria))
            .and_then(|line| line.text.clone())
        else {
            return false;
        };
        let conductor = mission.conductor.actor.clone();
        // What the Conductor showed for this gate leads, then what it and
        // the node's worker opened, as a decision about the node links them.
        let mut views: Vec<_> = mission
            .node(key)
            .and_then(|node| {
                crate::mission_criteria::gate(&node.criteria).map(|line| line.shown.clone())
            })
            .unwrap_or_default();
        let opened = match self.question_view_links(id, &conductor, &[], Some(key), true) {
            Ok(views) => views,
            Err(code) => {
                // A link that cannot be made never keeps the gate from
                // asking: the operator is asked with nothing linked.
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.gate_views_failed",
                    "mission": id, "node": key, "code": code,
                }));
                Vec::new()
            }
        };
        for link in opened {
            if views.len() >= crate::missions::VIEW_LINK_LIMIT {
                break;
            }
            if !views
                .iter()
                .any(|known: &crate::missions::ViewLink| known.same_view(&link))
            {
                views.push(link);
            }
        }
        let Some(target) = self.missions.book.get_mut(id) else {
            return false;
        };
        let line = gate_question(&look, language);
        let options = gate_options(language);
        target.question_seq += 1;
        let asked = target.question_seq;
        let mut event = MissionEvent::new(now, EventKind::Asked).line(Some(&line));
        event.node = Some(key.to_owned());
        event.options.clone_from(&options);
        events.push(event);
        target.decision = Some(line);
        target.answer = None;
        target.answer_failed = None;
        target.question = Some(Question {
            key: asked,
            why: None,
            options,
            recommend: None,
            node: Some(key.to_owned()),
            nodes: Vec::new(),
            asked_at_unix_ms: now,
            views,
            material_asked: false,
        });
        if let Some(line) = target
            .nodes
            .iter_mut()
            .find(|node| node.key == key)
            .and_then(|node| {
                node.criteria
                    .iter_mut()
                    .find(|line| line.kind == CriterionKind::Human)
            })
        {
            line.asked = Some(asked);
        }
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.gate_asked",
            "mission": id, "node": key, "question": asked,
        }));
        true
    }

    /// The operator's answer from the card or the phone to a gate's
    /// decision, which `answer_mission` hands here: the first choice
    /// passes, the second or a written answer sends its words back as a
    /// defect (D-11). Answered whether or not a Conductor is there, since
    /// the core settles it itself.
    pub(super) fn answer_gate(
        &mut self,
        id: &str,
        node: &str,
        (option, text): (Option<u8>, Option<String>),
        via: GateVia,
    ) -> Result<bool, String> {
        let now = super::memory::now_ms();
        let options = self
            .missions
            .book
            .get(id)
            .and_then(|mission| mission.question.as_ref())
            .map(|question| question.options.clone())
            .unwrap_or_default();
        let (answer, words) = match (option, text) {
            (Some(1), None) => (GateAnswer::Pass, options.first().cloned()),
            (Some(2), None) => (GateAnswer::Fix, options.get(1).cloned()),
            (None, Some(text)) => (GateAnswer::Fix, Some(text)),
            _ => return Err("mission_answer_invalid".into()),
        };
        let words = words.ok_or("mission_answer_invalid")?;
        self.settle_gate(id, node, answer, (via, option), &words, now)
    }
}

/// The first defect line of `node` not yet met (neither passed nor skipped,
/// as the done refusal judges it), by its key: before a start gate's node
/// starts, the fix the Conductor owes before the gate asks again (PRD
/// node-presets D-06, D-14).
pub(super) fn open_fix(node: Node<'_>) -> Option<&str> {
    node.state
        .criteria
        .iter()
        .find(|line| {
            line.kind == CriterionKind::Defect
                && !matches!(line.state, CriterionState::Pass | CriterionState::Skipped)
        })
        .map(|line| line.key.as_str())
}

/// Whether `node` waits, before its start, on a fix the Conductor owes: its
/// start gate is not passed and a defect line is open.
pub(super) fn start_fix_owed(node: Node<'_>) -> Option<&str> {
    node.waits_to_start()
        .then(|| open_fix(node))
        .flatten()
        .filter(|_| !node.at_work())
}

/// The newest defect the operator's answer to `node`'s gate wrote, with its
/// key: what a gate's fix letter quotes.
pub(super) fn operator_defect(node: Node<'_>) -> Option<(&str, &str)> {
    node.state
        .criteria
        .iter()
        .filter(|line| {
            line.kind == CriterionKind::Defect && line.found_by.is_none() && line.via.is_some()
        })
        .max_by_key(|line| line.by.as_ref().map_or(0, |by| by.at_unix_ms))
        .map(|line| (line.key.as_str(), line.text.as_deref().unwrap_or_default()))
}
