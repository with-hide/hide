//! Stopping a whole mission in one press and going on (hide-private
//! docs/missions-stop.md): who a stop holds, the interrupt
//! each agent of the mission gets, and how the mission goes on.
//!
//! The stop is the mission's own record (`mission_halt::Halt`). Everything
//! of Hide's that starts an agent asks one question here, whether the agent
//! is held ([`Runtime::halt_holds`]): the doorbell before a bell, a status
//! ring and an answer (`Hold::Halted`), the prompt and tool hooks' pulls,
//! the sleep pass, a letter's or a cell's wake, a Hide Bot thread's
//! dispatch and `hide pane send`. What it holds stays where it was, a
//! pending letter unspent, and is judged again once the mission goes on.
//! The missions' own judgments (health, warnings, stalls, the safety net)
//! leave a stopped mission as it is, as they leave one whose device does not
//! answer ([`Runtime::mission_unjudged`]), and count its waits again from
//! when it goes on.
//!
//! An agent is stopped by its own interrupt, the press ■ makes
//! (`input_queue::press_interrupt`), a Hide Bot thread by the stop of its box
//! (`desk_stop`); one that rests or asks needs none. Whether it stopped is
//! what Hide sees of its turn, never that a key was sent
//! (`mission_halt::step`), so one that did not stop is named with its reason.
//!
//! Going on with words, the words go first, through the delivery an answer
//! to a decision takes (`mission_events.rs`), and the Conductor alone is let
//! go; the rest go on once its turn ended normally with nothing asked
//! ([`Runtime::halt_plan`]), so the plan is changed before work goes on.

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;
use serde_json::json;

#[cfg(test)]
use schemars::JsonSchema;

use super::Runtime;
use super::missions::{AnswerHold, AnswerState};
use crate::coordination::AgentRecord;
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
use crate::labels::analysis::LabelEnd;
use crate::mission_halt::{
    Halt, HaltFailure, HaltStage, HaltedAgent, HaltedState, Next, QUEUED_WAIT_MS, Seen, Step,
};
use crate::missions::{Answer, AnswerFailure, Mission, MissionStatus, NodeStatus};
use crate::model::{InterfaceLanguage, SidebarAgentSnapshot, TurnEnd, TurnPhase, TurnWait};

/// A stopped mission as the screens and `hide mission show` draw it.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionHalt"))]
pub struct HaltView {
    /// Names the stop: what `mission_go_on` answers.
    pub key: u64,
    pub since_unix_ms: u64,
    pub stage: HaltStageView,
    /// Why the words of the last press did not reach the Conductor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<AnswerFailure>,
    /// The operator's words no turn took yet, which the box starts with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsent: Option<String>,
    /// The agents not at rest under the stop, each with why.
    pub moving: Vec<HaltMovingView>,
}

/// How far the mission is on its way to going on.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "at", rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionHaltStage"))]
pub enum HaltStageView {
    /// Everyone rests; the box asks what to change.
    Stopped,
    /// The words are on their way to the Conductor.
    Telling {
        words: String,
        /// Where their delivery stands; absent for a Hide Bot thread, whose
        /// next turn takes them.
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<AnswerState>,
        #[serde(skip_serializing_if = "Option::is_none")]
        hold: Option<AnswerHold>,
    },
    /// The Conductor changes the plan; the others go on when it is done.
    Planning { waits_on: HaltPlan },
}

/// What a mission going on with words waits on.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionHaltPlan"))]
pub enum HaltPlan {
    /// The Conductor's turn that changes the plan.
    Conductor,
    /// The operator's answer to what the Conductor asked instead.
    Question,
    /// That turn ended on an error of the Conductor's provider.
    Error,
    /// That turn ended at the Conductor's usage limit.
    Limit,
    /// That turn was interrupted.
    Interrupted,
    /// No Conductor holds the mission any more.
    Gone,
    /// The Conductor was asked to end the mission.
    End,
}

/// One agent of a stopped mission that is not at rest.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionHaltMoving"))]
pub struct HaltMovingView {
    pub agent_id: String,
    pub name: String,
    pub pane_id: String,
    /// The mission's Conductor, which the screens name so.
    pub conductor: bool,
    pub why: HaltMoving,
}

/// Why an agent of a stopped mission is not at rest.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionHaltMovingWhy"))]
pub enum HaltMoving {
    DeviceDisconnected,
    Unsupported,
    Unconfirmed,
    /// Its turn is over and work it left in the background still runs.
    Background,
    /// It works again: the operator typed to it, or it set itself going.
    Working,
}

impl From<HaltFailure> for HaltMoving {
    fn from(why: HaltFailure) -> Self {
        match why {
            HaltFailure::DeviceDisconnected => Self::DeviceDisconnected,
            HaltFailure::Unsupported => Self::Unsupported,
            HaltFailure::Unconfirmed => Self::Unconfirmed,
        }
    }
}

/// The line that hands the Conductor the operator's words as the mission
/// goes on, tagged as an answer to a decision is: what it is for, then the
/// words.
pub(super) fn words_line(words: &str, language: InterfaceLanguage) -> String {
    let tag = match language {
        InterfaceLanguage::Korean => "[미션 다시 시작 · 계획부터 고치면 나머지가 이어 가요]",
        InterfaceLanguage::Japanese => {
            "[ミッション再開 · まず計画を直すと、ほかのエージェントが続けます]"
        }
        InterfaceLanguage::SimplifiedChinese => "[任务继续 · 先改计划，其余代理随后继续]",
        InterfaceLanguage::English => {
            "[Mission goes on · change the plan first, then the others go on]"
        }
    };
    format!("{tag} {words}")
}

/// Every line the words may have been typed as, whatever the interface
/// language was then, for the Conductor's own record of them.
fn words_lines(words: &str) -> [String; 4] {
    [
        InterfaceLanguage::Korean,
        InterfaceLanguage::English,
        InterfaceLanguage::Japanese,
        InterfaceLanguage::SimplifiedChinese,
    ]
    .map(|language| words_line(words, language))
}

/// The question a Hide Bot thread's conversation draws over the words.
fn words_question(language: InterfaceLanguage) -> &'static str {
    match language {
        InterfaceLanguage::Korean => "무엇을 바꿀까요?",
        InterfaceLanguage::Japanese => "何を変えますか？",
        InterfaceLanguage::SimplifiedChinese => "要改什么？",
        InterfaceLanguage::English => "What should change?",
    }
}

/// `mission`'s own agents by registration: its nodes' workers and checkers,
/// and its Conductor's.
fn own_agents(mission: &Mission) -> impl Iterator<Item = &str> {
    mission
        .conductor
        .agent_id
        .as_deref()
        .into_iter()
        .chain(mission.nodes.iter().flat_map(|node| {
            node.agent_id
                .as_deref()
                .into_iter()
                .chain(node.checker_agents())
        }))
}

/// The registrations by id, so a chain of parents costs its length.
type ById<'a> = HashMap<&'a str, &'a AgentRecord>;

fn by_id(ledger: &Ledger) -> ById<'_> {
    ledger
        .agents
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect()
}

/// `record` and every registration above it, nearest first; bounded by the
/// ledger, which a hand-edited loop cannot outrun.
fn above<'a>(
    ledger: &'a ById<'a>,
    record: &'a AgentRecord,
) -> impl Iterator<Item = &'a AgentRecord> {
    std::iter::successors(Some(record), |record| {
        ledger.get(record.parent.as_deref()?).copied()
    })
    .take(ledger.len())
}

/// Whether `record` is one of `mission`'s: its Conductor, a worker or
/// checker of its nodes, or an agent one of those started.
fn belongs(mission: &Mission, ledger: &ById<'_>, record: &AgentRecord) -> bool {
    above(ledger, record)
        .any(|one| conducts(mission, one) || own_agents(mission).any(|id| id == one.id))
}

/// Whether `record` is `mission`'s Conductor.
fn conducts(mission: &Mission, record: &AgentRecord) -> bool {
    mission.conductor.agent_id.as_deref() == Some(record.id.as_str())
        || mission.conductor.actor.same_identity(&record.actor)
}

/// A live agent of a stopped mission.
struct Member<'a> {
    /// Its registration, or its pane for a Conductor Hide holds none for yet
    /// (one registers at its first start).
    id: String,
    actor: &'a Actor,
    machine: &'a str,
    pane: String,
    record: Option<&'a AgentRecord>,
    conductor: bool,
}

/// Whether the agent of `row`, at rest, asked the operator something in a
/// turn since `since`. What else leads its row holds nobody: a question or a
/// decision an earlier turn left open, a node or a session under it that
/// waits, and what Hide itself asks about.
fn asked_since(row: &SidebarAgentSnapshot, since: u64) -> bool {
    use crate::model::AskSubject;
    row.request.as_ref().and_then(|request| request.end) == Some(LabelEnd::Question)
        || row
            .open_asks
            .iter()
            .flat_map(|open| &open.items)
            .any(|ask| ask.at_unix_ms >= since)
        || row
            .declared_human_turn
            .as_ref()
            .is_some_and(|turn| turn.since_unix_ms >= since)
        || matches!(row.demand.as_str(), "question" | "approval")
            && matches!(
                row.ask_subject,
                None | Some(
                    AskSubject::PlanReview { .. }
                        | AskSubject::ChildUnanswered { .. }
                        | AskSubject::Screen { .. }
                )
            )
}

/// Whether an agent whose turn is over still has work of its own running:
/// under a stop it is not at rest, in the box and on its node alike.
pub(super) fn own_work_left(waits_on: Option<TurnWait>) -> bool {
    matches!(waits_on, Some(TurnWait::Background | TurnWait::Subagents))
}

impl Runtime {
    /// The stopped mission that holds `actor`, with whether it conducts it.
    /// With no mission stopped it reads nothing more.
    fn halted_by(&self, actor: &Actor) -> Option<(&Mission, &Halt, bool)> {
        let mut halted = self
            .missions
            .book
            .missions
            .iter()
            .filter_map(|mission| Some((mission, mission.halt.as_ref()?)))
            .peekable();
        halted.peek()?;
        let halted: Vec<_> = halted.collect();
        if let Some((mission, halt)) = halted
            .iter()
            .find(|(mission, _)| mission.conductor.actor.same_identity(actor))
        {
            return Some((mission, halt, true));
        }
        let ledger = self.delivery_ledger.as_deref().ok()?;
        let record = ledger
            .agents
            .iter()
            .rev()
            .find(|record| !record.ended && record.actor.same_identity(actor))?;
        let ledger = &by_id(ledger);
        halted
            .into_iter()
            .find(|(mission, _)| belongs(mission, ledger, record))
            .map(|(mission, halt)| (mission, halt, conducts(mission, record)))
    }

    /// Whether a stopped mission holds `actor`: nothing of Hide's starts it.
    pub(crate) fn halt_holds(&self, actor: &Actor) -> bool {
        self.halted_by(actor)
            .is_some_and(|(_, halt, conductor)| halt.holds(conductor))
    }

    /// Whether a stopped mission holds a bell to `actor`: every agent it
    /// holds, and its Conductor until the operator's words went to it, which
    /// go before anything else.
    pub(super) fn halt_holds_bell(&self, actor: &Actor) -> bool {
        self.halted_by(actor)
            .is_some_and(|(_, halt, conductor)| halt.holds(conductor) || halt.telling().is_some())
    }

    /// The last look before a line of Hide's is typed to `actor`: a bell, a
    /// status ring, a brief typed again, an answer, or the operator's own
    /// line that waits for its rest. Every way a line is typed asks for the
    /// answer (`PromptBy::Letter`), so none can go past a stop.
    pub(crate) fn line_clear(
        &self,
        actor: &Actor,
    ) -> Result<crate::engine::Clear, crate::delivery::doorbell::Hold> {
        crate::engine::Clear::unless(self.halt_holds_bell(actor))
            .ok_or(crate::delivery::doorbell::Hold::Halted)
    }

    /// The last look before the brief of an agent `caller` starts for its
    /// mission, whose registration comes after it: a stop pressed since the
    /// start was let in holds it, as it holds the caller's other agents.
    /// `started` says the agent runs and its brief is to be typed; else the
    /// brief is an argument of the start itself.
    pub(crate) fn brief_clear(
        &self,
        caller: &Actor,
        started: bool,
    ) -> Result<crate::engine::Clear, String> {
        let halt = self.halted_by(caller).map(|(_, halt, _)| halt);
        crate::engine::Clear::unless(halt.is_some()).ok_or_else(|| {
            halt.map_or_else(String::new, |halt| {
                crate::mission_halt::brief_refusal(halt, started)
            })
        })
    }

    /// The last look before a `hide pane send` writes into `pane`: nothing
    /// an agent types starts an agent of a mission the operator stopped,
    /// though its send was let in before the stop.
    pub(crate) fn pane_send_clear(&self, pane: &str) -> Result<(), &'static str> {
        match self.delivery_observations.get(pane) {
            Some(observation) if self.halt_holds(&observation.actor) => Err("pane_mission_stopped"),
            _ => Ok(()),
        }
    }

    /// Whether a stopped mission holds Hide Bot thread `number`.
    pub(super) fn halt_holds_thread(&self, number: u64) -> bool {
        self.halt_holds(&Actor::desk_thread(number, self.node.as_str()))
    }

    /// The panes of the agents a stopped mission holds, none of which is put
    /// to sleep.
    pub(super) fn halted_panes(&self) -> std::collections::HashSet<String> {
        self.missions
            .book
            .missions
            .iter()
            .filter(|mission| mission.halt.is_some())
            .flat_map(|mission| self.halt_members(mission))
            .map(|member| member.pane)
            .collect()
    }

    /// Whether nothing of `mission` is judged now: its device does not
    /// answer, the operator stopped it, or its Conductor rests under the
    /// stop of another mission.
    pub(super) fn mission_unjudged(&self, mission: &Mission) -> bool {
        self.mission_stale(mission)
            || mission.halt.is_some()
            || self.halt_holds(&mission.conductor.actor)
    }

    /// The live agents of `mission`: its registrations ([`belongs`]) and
    /// its Conductor.
    fn halt_members<'a>(&'a self, mission: &'a Mission) -> Vec<Member<'a>> {
        let mut members: Vec<Member<'a>> = self
            .delivery_ledger
            .as_deref()
            .map(|ledger| {
                let by_id = by_id(ledger);
                ledger
                    .agents
                    .iter()
                    .filter(|record| !record.ended && belongs(mission, &by_id, record))
                    .map(|record| Member {
                        id: record.id.clone(),
                        actor: &record.actor,
                        machine: &record.machine,
                        pane: record.pane_on(self.node.as_str()),
                        record: Some(record),
                        conductor: conducts(mission, record),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let actor = &mission.conductor.actor;
        if !members.iter().any(|member| member.conductor) {
            members.push(Member {
                id: format!("pane:{}", actor.pane_id),
                actor,
                machine: &actor.device_id,
                pane: actor.pane_id.clone(),
                record: None,
                conductor: true,
            });
        }
        members
    }

    /// How many of `mission`'s agents beside its Conductor work under its
    /// stop: a turn of theirs runs, or work they left in the background; none
    /// for a mission not stopped.
    pub(super) fn halt_running(&self, mission: &Mission) -> Option<usize> {
        mission.halt.as_ref()?;
        Some(
            self.halt_members(mission)
                .iter()
                .filter(|member| !member.conductor)
                .filter(|member| {
                    matches!(
                        self.halt_seen(member),
                        Some(Seen::Working | Seen::Background)
                    )
                })
                .count(),
        )
    }

    /// What `member` does now, as a stop reads it; none for one no pane
    /// shows yet, which the next look meets.
    fn halt_seen(&self, member: &Member<'_>) -> Option<Seen> {
        let actor = member.actor;
        if let Some(thread) = actor.desk_thread_on(self.node.as_str()) {
            return Some(if self.desk_turn_runs(thread) {
                Seen::Working
            } else {
                Seen::Resting
            });
        }
        if actor.code_owned() {
            return Some(Seen::Resting);
        }
        if self.asleep_route(actor).is_some() || self.reopen_holds_actor(actor) {
            return Some(Seen::Resting);
        }
        if !self.device_answers(member.machine) {
            return Some(Seen::Away);
        }
        let observation = self
            .delivery_observations
            .get(&member.pane)
            .filter(|observation| observation.actor.same_identity(actor))?;
        let row = self
            .agent_row(&member.pane)
            .filter(|row| row.lineage_session == actor.session);
        let phase = observation
            .projected_turn()
            .copied()
            .or(observation.projected)
            .map(|projected| projected.phase);
        Some(match phase {
            Some(TurnPhase::Working) => Seen::Working,
            None | Some(TurnPhase::Unknown) => Seen::Unread,
            Some(TurnPhase::Asking) => Seen::Resting,
            Some(TurnPhase::Resting | TurnPhase::Waiting) => {
                if row.is_some_and(|row| own_work_left(row.turn.waits_on)) {
                    Seen::Background
                } else {
                    Seen::Resting
                }
            }
        })
    }

    /// The operator's `모두 멈추기` on mission `id`. A running mission stops:
    /// everyone of it is held from now and each turn under way is
    /// interrupted. Pressed on one already stopped, the agents that did not
    /// stop are tried again, and on one going on with words it stops again,
    /// words not yet handed over with it. Whether anything changed.
    pub(super) fn halt_mission(&mut self, id: &str, now: u64) -> Result<bool, String> {
        let mission = self.missions.book.get(id).ok_or("mission_unknown")?;
        if mission.status != MissionStatus::Running {
            return Err("mission_not_running".into());
        }
        // The agents one more press tries again: those that did not stop, and
        // those that work again since.
        let again: Vec<String> = mission
            .halt
            .as_ref()
            .filter(|halt| halt.stage == HaltStage::Stopped)
            .map(|halt| {
                self.halt_members(mission)
                    .into_iter()
                    .filter(
                        |member| match halt.agent(&member.id).map(|one| &one.state) {
                            Some(HaltedState::Failed { .. }) => true,
                            Some(HaltedState::Resting) => {
                                self.halt_seen(member) == Some(Seen::Working)
                            }
                            Some(HaltedState::Stopping { .. }) | None => false,
                        },
                    )
                    .map(|member| member.id)
                    .collect()
            })
            .unwrap_or_default();
        let mission = self.missions.book.get_mut(id).ok_or("mission_unknown")?;
        if let Some(halt) = mission
            .halt
            .as_mut()
            .filter(|halt| halt.stage == HaltStage::Stopped)
        {
            if again.is_empty() {
                return Ok(false);
            }
            for agent in halt
                .agents
                .iter_mut()
                .filter(|agent| again.contains(&agent.id))
            {
                agent.state = HaltedState::Stopping {
                    since_unix_ms: now,
                    presses: 0,
                };
            }
        } else {
            // What the last stop cut is still owed its line to go on: a stop
            // on the way to going on is the same rest going on.
            let former = mission.halt.take();
            let unsent = former.as_ref().and_then(Halt::untaken);
            if let Some(former) = &former {
                mission.waits_paused(former.since_unix_ms, now);
            }
            let agents = former
                .map(|halt| halt.agents)
                .unwrap_or_default()
                .into_iter()
                .filter(|agent| agent.cut || agent.line_paused)
                .map(|agent| HaltedAgent {
                    state: HaltedState::Stopping {
                        since_unix_ms: now,
                        presses: 0,
                    },
                    ..agent
                })
                .collect();
            mission.question_seq += 1;
            mission.halt = Some(Halt {
                key: mission.question_seq,
                since_unix_ms: now,
                stage: HaltStage::Stopped,
                failed: None,
                unsent,
                agents,
            });
            mission.updated_at_unix_ms = now;
            self.missions.answers_held.remove(id);
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.halted", "mission": id,
            }));
            // Every wait of the mission counts again from when it goes on.
            self.wait_moved(id, None);
        }
        self.save_missions();
        self.drive_mission_halts(now);
        self.compose_halted_threads(id);
        Ok(true)
    }

    /// `모두 멈추기` as one event: a refusal goes to the log, since the screen
    /// offers the press only where it applies.
    pub(super) fn mission_halt_event(&mut self, id: &str) -> bool {
        self.halt_mission(id, super::memory::now_ms())
            .unwrap_or_else(|code| {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.halt_refused",
                    "mission": id, "code": code,
                }));
                false
            })
    }

    /// The operator's `다시 시작` on the stop `key` of mission `id`: with
    /// `text` its words go to the Conductor, and without any everyone goes
    /// on where they were. A press for a stop that is gone, or whose words
    /// are already on their way, changes nothing, so two windows go on once;
    /// words whose delivery is unconfirmed go again on a second press, which
    /// only the operator makes.
    pub(super) fn go_on_mission(
        &mut self,
        id: &str,
        key: u64,
        text: &str,
        now: u64,
    ) -> Result<bool, String> {
        let words = crate::mission_halt::words(text)?;
        let mission = self.missions.book.get(id).ok_or("mission_unknown")?;
        let Some(halt) = mission.halt.as_ref().filter(|halt| halt.key == key) else {
            return Ok(false);
        };
        let typing = self.missions.answers_typing.contains(id);
        match &halt.stage {
            HaltStage::Stopped => {}
            HaltStage::Telling { words, .. } if words.unconfirmed && !typing => {
                let halt = self.missions.book.get_mut(id).and_then(|m| m.halt.as_mut());
                if let Some(HaltStage::Telling { words, .. }) = halt.map(|halt| &mut halt.stage) {
                    words.unconfirmed = false;
                }
                self.save_missions();
                return Ok(true);
            }
            HaltStage::Telling { .. } | HaltStage::Planning { .. } => return Ok(false),
        }
        let Some(words) = words else {
            self.end_halt(id, now, false);
            return Ok(true);
        };
        let conductor = &mission.conductor.actor;
        let refused = if !self.conductor_present(conductor) {
            Some(AnswerFailure::ConductorGone)
        } else if self.mission_stale(mission) {
            Some(AnswerFailure::DeviceDisconnected)
        } else if !self.conductor_takes_answers(conductor) {
            return Err("mission_answer_unsupported".into());
        } else {
            None
        };
        let thread = self.conductor_thread(conductor);
        let language = self.interface_language();
        let mission = self.missions.book.get_mut(id).ok_or("mission_unknown")?;
        let Some(halt) = mission.halt.as_mut() else {
            return Ok(false);
        };
        halt.failed = refused;
        halt.unsent = refused.map(|_| words.clone());
        if refused.is_none() {
            halt.stage = HaltStage::Telling {
                typed: false,
                words: Answer {
                    key,
                    text: words.clone(),
                    option: None,
                    at_unix_ms: now,
                    delivered: false,
                    unconfirmed: false,
                },
            };
        }
        mission.updated_at_unix_ms = now;
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.go_on",
            "mission": id, "words": true, "refused": refused,
        }));
        self.save_missions();
        if let (Some(number), None) = (thread, refused) {
            // The words are kept in the conversation they were said to.
            self.desk_note_mission_answer(super::mission_events::answer_to_draw(
                id,
                words_question(language),
                words,
                None,
                key,
                None,
                now,
            ));
            self.desk_halt_moved(number);
        }
        Ok(true)
    }

    /// `다시 시작` as one event: a refusal the operator can act on stands in
    /// the box as its reason, any other goes to the log.
    pub(super) fn mission_go_on_event(&mut self, id: &str, key: u64, text: &str) -> bool {
        self.go_on_mission(id, key, text, super::memory::now_ms())
            .unwrap_or_else(|code| {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.go_on_refused",
                    "mission": id, "key": key, "code": code,
                }));
                false
            })
    }

    /// The operator's words reached mission `id`'s Conductor: from here it
    /// changes the plan.
    pub(super) fn halt_words_taken(&mut self, id: &str, key: u64) -> bool {
        let Some(halt) = self
            .missions
            .book
            .get_mut(id)
            .and_then(|mission| mission.halt.as_mut())
            .filter(|halt| halt.key == key)
        else {
            return false;
        };
        let Some(since_unix_ms) = halt.telling().map(|words| words.at_unix_ms) else {
            return false;
        };
        halt.stage = HaltStage::Planning {
            since_unix_ms,
            queued: false,
        };
        self.missions.answers_held.remove(id);
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.words_taken", "mission": id,
        }));
        self.show_input_queue();
        self.save_missions();
        true
    }

    /// The Conductor `actor`'s own prompt hook ran for a prompt of `digest`:
    /// when that is the line with the operator's words, it has them. Whether
    /// a turn of their own takes them or the one that runs shows after
    /// (`HaltStage::Planning::queued`).
    pub(super) fn halt_words_prompted(&mut self, actor: &Actor, digest: &str) {
        let Some((id, key, at)) = self.missions.book.missions.iter().find_map(|mission| {
            let words = mission.halt.as_ref()?.telling()?;
            (mission.conductor.actor.same_identity(actor)
                && words_lines(&words.text)
                    .iter()
                    .any(|line| hide_agent_hooks::delivery::matches_prompt_digest(line, digest)))
            .then(|| (mission.id.clone(), words.key, words.at_unix_ms))
        }) else {
            return;
        };
        let runs = self.turn_runs(&actor.pane_id) && !self.turn_began_since(&actor.pane_id, at);
        if !self.halt_words_taken(&id, key) {
            return;
        }
        if runs {
            self.halt_words_queued(&id, true);
        }
        self.request_republish();
    }

    /// A tool of `actor`'s running turn ended: the agent takes with its
    /// result what was typed meanwhile, the operator's words among it.
    pub(super) fn halt_words_absorbed(&mut self, actor: &Actor) {
        let Some(id) = self.missions.book.missions.iter().find_map(|mission| {
            let queued = matches!(
                mission.halt.as_ref()?.stage,
                HaltStage::Planning { queued: true, .. }
            );
            (queued && mission.conductor.actor.same_identity(actor)).then(|| mission.id.clone())
        }) else {
            return;
        };
        self.halt_words_queued(&id, false);
    }

    fn halt_words_queued(&mut self, id: &str, now_queued: bool) {
        if let Some(HaltStage::Planning { queued, .. }) = self
            .missions
            .book
            .get_mut(id)
            .and_then(|mission| mission.halt.as_mut())
            .map(|halt| &mut halt.stage)
        {
            *queued = now_queued;
            self.save_missions();
        }
    }

    /// The engine typed the words into the Conductor's pane: the turn it
    /// begins from there takes them (`drive_mission_halt`).
    pub(super) fn halt_words_typed(&mut self, id: &str) {
        if let Some(HaltStage::Telling { words, typed }) = self
            .missions
            .book
            .get_mut(id)
            .and_then(|mission| mission.halt.as_mut())
            .map(|halt| &mut halt.stage)
        {
            words.unconfirmed = false;
            *typed = true;
            self.missions.answers_held.remove(id);
            self.save_missions();
        }
    }

    /// Follows the words of stopped mission `id` on their way to a pane's
    /// Conductor. They are taken once its own prompt hook
    /// (`halt_words_prompted`) or its record shows them, or, where the engine
    /// answered that it typed them, once a turn began since; a turn that
    /// began without either proof is another's. Typed and not taken in time,
    /// they are unconfirmed, for the operator to send again; the time counts
    /// from the end of a turn that ran when they were typed, since its agent
    /// takes them only then or in between. Whether anything moved.
    fn follow_halt_words(&mut self, id: &str, now: u64) -> bool {
        let Some((pane, words, typed)) =
            self.missions
                .book
                .get(id)
                .and_then(|mission| match &mission.halt.as_ref()?.stage {
                    HaltStage::Telling { words, typed } if *typed || words.unconfirmed => {
                        Some((&mission.conductor.actor.pane_id, words, *typed))
                    }
                    _ => None,
                })
        else {
            return false;
        };
        if self.missions.answers_typing.contains(id) {
            return false;
        }
        let (key, at) = (words.key, words.at_unix_ms);
        let recorded = words_lines(&words.text)
            .iter()
            .any(|line| self.line_recorded(pane, line, at));
        if recorded || typed && self.turn_began_since(pane, at) {
            return self.halt_words_taken(id, key);
        }
        let turn = self
            .delivery_observations
            .get(pane)
            .and_then(|observation| observation.projected);
        if !typed
            || turn.is_some_and(|turn| turn.phase == TurnPhase::Working)
            || now.saturating_sub(at.max(turn.and_then(|turn| turn.rested_at_unix_ms).unwrap_or(0)))
                < crate::delivery::typed::RECORD_WAIT_MS
        {
            return false;
        }
        if let Some(HaltStage::Telling { words, typed }) = self
            .missions
            .book
            .get_mut(id)
            .and_then(|mission| mission.halt.as_mut())
            .map(|halt| &mut halt.stage)
        {
            words.unconfirmed = true;
            *typed = false;
        }
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.words_unconfirmed",
            "mission": id, "code": "no_turn_took_them",
        }));
        self.save_missions();
        true
    }

    /// Whether a turn of the agent in `pane` runs now.
    pub(super) fn turn_runs(&self, pane: &str) -> bool {
        self.delivery_observations
            .get(pane)
            .and_then(|observation| observation.projected)
            .is_some_and(|turn| turn.phase == TurnPhase::Working)
    }

    /// Whether the agent in `pane` took input into a turn since `at`: one
    /// Hide saw begin, or the last request of its session's own record.
    fn turn_began_since(&self, pane: &str, at: u64) -> bool {
        self.delivery_observations
            .get(pane)
            .and_then(|observation| observation.projected)
            .and_then(|turn| turn.took_input_at_unix_ms)
            .into_iter()
            .chain(self.agent_row(pane).into_iter().flat_map(|row| {
                [row.turn.started_at_unix_ms, row.turn.rested_start_unix_ms]
                    .into_iter()
                    .flatten()
            }))
            .any(|began| began >= at)
    }

    /// Whether the turn of the agent in `pane` that ran at `at` ended since,
    /// having taken what was typed into it then: at once, or, with that
    /// `queued` for a turn of its own, once none began in time.
    fn turn_ended_after(&self, pane: &str, at: u64, queued: bool, now: u64) -> bool {
        let wait = if queued { QUEUED_WAIT_MS } else { 0 };
        self.delivery_observations
            .get(pane)
            .and_then(|observation| observation.projected)
            .and_then(|turn| turn.rested_at_unix_ms)
            .is_some_and(|rested| rested >= at && now.saturating_sub(rested) >= wait)
    }

    /// The words did not reach the Conductor for `why`, with nothing typed:
    /// the box asks again, with them in it.
    pub(super) fn halt_words_failed(&mut self, id: &str, why: AnswerFailure) {
        if let Some(halt) = self
            .missions
            .book
            .get_mut(id)
            .and_then(|mission| mission.halt.as_mut())
            .filter(|halt| halt.telling().is_some())
        {
            halt.unsent = halt.untaken();
            halt.stage = HaltStage::Stopped;
            halt.failed = Some(why);
            self.missions.answers_held.remove(id);
            self.save_missions();
        }
    }

    /// Lets the Conductor of stopped mission `id` go, asked to end it
    /// (`미션 종료`): it takes the ask as its next turn's input, and the rest
    /// keep resting until it closes the mission.
    pub(super) fn halt_for_end(&mut self, id: &str, now: u64) {
        let Some(mission) = self.missions.book.get_mut(id) else {
            return;
        };
        let Some(halt) = mission.halt.as_mut() else {
            return;
        };
        halt.unsent = halt.untaken();
        halt.stage = HaltStage::Planning {
            since_unix_ms: now,
            queued: false,
        };
        halt.failed = None;
        self.letter_wakes.touch();
        self.show_input_queue();
    }

    /// What the plan of mission `mission`, going on with words, waits on;
    /// none once the Conductor's turn that took them
    /// ended normally with nothing asked, when the rest go on.
    fn halt_plan(&self, mission: &Mission, halt: &Halt, now: u64) -> Option<HaltPlan> {
        let HaltStage::Planning {
            since_unix_ms: since,
            queued,
        } = halt.stage
        else {
            return None;
        };
        if mission.end_asked_at_unix_ms.is_some() {
            return Some(HaltPlan::End);
        }
        let actor = &mission.conductor.actor;
        if !self.conductor_present(actor) {
            return Some(HaltPlan::Gone);
        }
        // A question it asked on the mission since it was let go.
        let asked = mission.decision.is_some()
            && mission
                .question
                .as_ref()
                .is_some_and(|question| question.key > halt.key);
        if asked {
            return Some(HaltPlan::Question);
        }
        if let Some(thread) = self.conductor_thread(actor) {
            return self.desk_halt_plan(thread, since);
        }
        if !self.device_answers(&actor.device_id) {
            return Some(HaltPlan::Conductor);
        }
        let Some(row) = self.agent_row(&actor.pane_id) else {
            return Some(HaltPlan::Conductor);
        };
        let asks = row.blocked || asked_since(row, since);
        match row.turn.phase {
            TurnPhase::Asking => return Some(HaltPlan::Question),
            TurnPhase::Working | TurnPhase::Unknown => return Some(HaltPlan::Conductor),
            TurnPhase::Resting | TurnPhase::Waiting => {}
        }
        // The turn the words, or the answer to what it asked, began, or the
        // one they came into.
        if !self.turn_began_since(&actor.pane_id, since)
            && !self.turn_ended_after(&actor.pane_id, since, queued, now)
        {
            return Some(HaltPlan::Conductor);
        }
        if let Some(refused) = &row.refused {
            return Some(match refused.refusal.kind {
                hide_node_link::panes::RefusalKind::Limit => HaltPlan::Limit,
                hide_node_link::panes::RefusalKind::Error => HaltPlan::Error,
            });
        }
        if asks {
            return Some(HaltPlan::Question);
        }
        // Whether its last words ask the operator is still being read.
        if row.notification_pending {
            return Some(HaltPlan::Conductor);
        }
        if row.demand == "error" {
            return Some(HaltPlan::Error);
        }
        // A turn over but for work it left in the background ended as one
        // that rests: its next turn is its own.
        match row.turn.ended {
            Some(TurnEnd::Done) => None,
            None if row.turn.phase == TurnPhase::Waiting => None,
            // Cut, or at rest with nothing that shows the turn finished:
            // the Conductor's next turn that ends says it.
            Some(TurnEnd::Interrupted | TurnEnd::NeverRan) | None => Some(HaltPlan::Interrupted),
        }
    }

    /// Follows each stopped mission: interrupts the agents of it that work
    /// (`mission_halt::step`), one that joined since included, sees which
    /// came to rest, and lets the rest go on once the Conductor changed the
    /// plan. Run by the coordinator's tick; with no mission stopped it is one
    /// look over the book. Whether the book changed.
    pub(crate) fn drive_mission_halts(&mut self, now: u64) -> bool {
        let halted: Vec<String> = self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| mission.halt.is_some())
            .map(|mission| mission.id.clone())
            .collect();
        let mut changed = false;
        for id in halted {
            changed |= self.drive_mission_halt(&id, now);
        }
        changed
    }

    fn drive_mission_halt(&mut self, id: &str, now: u64) -> bool {
        if self.follow_halt_words(id, now) {
            return true;
        }
        let Some((mission, halt)) = self
            .missions
            .book
            .get(id)
            .and_then(|mission| Some((mission, mission.halt.as_ref()?)))
        else {
            return false;
        };
        if matches!(halt.stage, HaltStage::Planning { .. })
            && self.halt_plan(mission, halt, now).is_none()
        {
            self.end_halt(id, now, true);
            return true;
        }
        let mut steps = Vec::new();
        for member in self.halt_members(mission) {
            if !halt.holds(member.conductor) {
                continue;
            }
            let Some(seen) = self.halt_seen(&member) else {
                continue;
            };
            let state = halt.agent(&member.id).map(|agent| &agent.state);
            let step = crate::mission_halt::step(state, seen, now);
            if step != Step::Keep {
                steps.push((member.id, member.actor.clone(), step));
            }
        }
        if steps.is_empty() {
            return false;
        }
        for (agent, actor, step) in steps {
            match step {
                Step::Keep => {}
                Step::Now(next) => self.halt_agent_now(id, &agent, next, now),
                Step::Press(press) => self.halt_press(id, &agent, &actor, press, now),
            }
        }
        self.save_missions();
        true
    }

    /// Changes agent `agent` of stopped mission `id`, met by the stop now if
    /// it was not before.
    fn halt_agent(&mut self, id: &str, agent: &str, change: impl FnOnce(&mut HaltedAgent)) {
        let Some(halt) = self
            .missions
            .book
            .get_mut(id)
            .and_then(|mission| mission.halt.as_mut())
        else {
            return;
        };
        let at = halt
            .agents
            .iter()
            .position(|one| one.id == agent)
            .unwrap_or_else(|| {
                halt.agents.push(HaltedAgent {
                    id: agent.to_owned(),
                    state: HaltedState::Resting,
                    cut: false,
                    line_paused: false,
                });
                halt.agents.len() - 1
            });
        change(&mut halt.agents[at]);
    }

    fn halt_agent_now(&mut self, id: &str, agent: &str, next: Next, now: u64) {
        let state = match next {
            Next::Stopping => HaltedState::Stopping {
                since_unix_ms: now,
                presses: 0,
            },
            Next::Resting => HaltedState::Resting,
            Next::Failed(why) => {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.halt_agent_failed",
                    "mission": id, "agent_id": agent, "why": why,
                }));
                HaltedState::Failed { why }
            }
        };
        self.halt_agent(id, agent, |one| one.state = state);
    }

    /// Interrupts agent `agent` of stopped mission `id` for the `press`th
    /// time, by its own keys or, for a Hide Bot thread, its box's stop.
    fn halt_press(&mut self, id: &str, agent: &str, actor: &Actor, press: u8, now: u64) {
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.halt_agent",
            "mission": id, "agent_id": agent, "press": press,
        }));
        let stopping = HaltedState::Stopping {
            since_unix_ms: now,
            presses: press,
        };
        if let Some(thread) = actor.desk_thread_on(self.node.as_str()) {
            let line = self.desk_line_runs(thread);
            let stopped = self.desk_stop(thread, false).is_some();
            if stopped {
                self.save_desk();
                self.compose_desk();
            }
            self.halt_agent(id, agent, |one| {
                one.state = stopping;
                one.cut |= stopped;
                one.line_paused |= stopped && line;
            });
            return;
        }
        let pane = actor.pane_id.clone();
        let line = self.input_queue_runs(&pane);
        self.halt_agent(id, agent, |one| one.state = stopping);
        let key = self
            .missions
            .book
            .get(id)
            .and_then(|mission| Some(mission.halt.as_ref()?.key));
        let (mission, agent_id) = (id.to_owned(), agent.to_owned());
        let pressed = self.press_interrupt(&pane, None, move |runtime, pressed| {
            let stands = runtime
                .missions
                .book
                .get(&mission)
                .and_then(|mission| Some(mission.halt.as_ref()?.key))
                == key;
            if stands && pressed.is_ok() {
                runtime.halt_agent(&mission, &agent_id, |one| {
                    one.cut = true;
                    one.line_paused |= line;
                });
                runtime.save_missions();
            }
            stands
        });
        if let Err(reason) = pressed {
            let next = match reason {
                super::input_queue::INTERRUPT_ASKING
                | super::input_queue::INTERRUPT_NOT_WORKING => Next::Resting,
                super::input_queue::INTERRUPT_UNSUPPORTED => Next::Failed(HaltFailure::Unsupported),
                "device_unreachable" => Next::Failed(HaltFailure::DeviceDisconnected),
                _ => Next::Failed(HaltFailure::Unconfirmed),
            };
            self.halt_agent_now(id, agent, next, now);
        }
    }

    /// Mission `id` goes on: everyone is let go, each agent whose turn the
    /// stop cut is told to go on with its work, and what waited for them is
    /// judged from now. After a changed plan (`planned`) an agent only of
    /// dropped work is not told, and a Conductor whose plan holds work that
    /// could start is, since its start was refused until now.
    fn end_halt(&mut self, id: &str, now: u64, planned: bool) {
        let Some(mission) = self.missions.book.get(id) else {
            return;
        };
        let Some(halt) = mission.halt.as_ref() else {
            return;
        };
        let members = self.halt_members(mission);
        let kept: BTreeSet<&str> = mission
            .conductor
            .agent_id
            .as_deref()
            .into_iter()
            .chain(
                mission
                    .nodes
                    .iter()
                    .filter(|node| node.status != NodeStatus::Dropped)
                    .flat_map(|node| {
                        node.agent_id
                            .as_deref()
                            .into_iter()
                            .chain(node.checker_agents())
                    }),
            )
            .collect();
        let own: BTreeSet<&str> = own_agents(mission).collect();
        let ledger = self.delivery_ledger.as_deref().ok().map(by_id);
        let ledger = ledger.as_ref();
        let wanted = |record: &AgentRecord| {
            !planned
                || ledger.is_none_or(|ledger| {
                    above(ledger, record)
                        .find(|one| own.contains(one.id.as_str()) || conducts(mission, one))
                        .is_none_or(|one| kept.contains(one.id.as_str()) || conducts(mission, one))
                })
        };
        let lines = self.lines_now(mission);
        let startable = planned
            && mission
                .nodes()
                .any(|node| crate::mission_health::could_start(mission, node, &lines));
        let mut go_on = Vec::new();
        let mut resume = Vec::new();
        for member in &members {
            let known = halt.agent(&member.id);
            let cut = known.is_some_and(|agent| agent.cut)
                && if member.conductor {
                    !planned
                } else {
                    member.record.is_none_or(wanted)
                };
            let working = self.halt_seen(member) == Some(Seen::Working);
            if (cut || (member.conductor && startable)) && !working {
                go_on.push((
                    member.actor.clone(),
                    member.record.map(|record| record.id.clone()),
                ));
            }
            if known.is_some_and(|agent| agent.line_paused) {
                resume.push(member.actor.clone());
            }
        }
        let thread = self.conductor_thread(&mission.conductor.actor);
        let Some(mission) = self.missions.book.get_mut(id) else {
            return;
        };
        if let Some(halt) = mission.halt.take() {
            mission.waits_paused(halt.since_unix_ms, now);
        }
        mission.updated_at_unix_ms = now;
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.went_on",
            "mission": id, "planned": planned, "told": go_on.len(),
        }));
        self.wait_moved(id, None);
        self.note_conductor_arrived(id, now);
        self.save_missions();
        let line = super::heal_letters::go_on_line(self.interface_language());
        for (actor, registration) in go_on {
            // A kind no bell rings would read a cell only at its next
            // prompt, so the operator's waiting line types it at the agent's
            // rest, before what waits there and past a pause of theirs.
            let typed = actor.desk_thread_on(self.node.as_str()).is_none()
                && !crate::delivery::doorbell::bell_target(&actor.kind)
                && self.queue_go_on(&actor.pane_id, line.to_owned()).is_ok();
            if !typed {
                self.owe_go_on(&actor, registration.as_deref(), now);
            }
        }
        for actor in resume {
            match actor.desk_thread_on(self.node.as_str()) {
                Some(thread) => self.desk_line_resume(thread),
                None => {
                    self.input_queue_resume(&actor.pane_id);
                }
            }
        }
        // What waited for a sleeper wakes it as it would have.
        self.letter_wakes.touch();
        if let Some(number) = thread {
            self.desk_halt_moved(number);
        }
        self.compose_halted_threads(id);
        self.announce_missions();
    }

    /// The screens' state of the threads a stop or its end moved.
    fn compose_halted_threads(&mut self, id: &str) {
        if self
            .missions
            .book
            .get(id)
            .is_some_and(|mission| self.conductor_thread(&mission.conductor.actor).is_some())
        {
            self.compose_desk_threads();
        }
        self.show_input_queue();
        self.request_republish();
    }

    /// The stop of `mission` as the screens draw it.
    pub(super) fn halt_view(&self, mission: &Mission) -> Option<HaltView> {
        let halt = mission.halt.as_ref()?;
        let thread = self.conductor_thread(&mission.conductor.actor).is_some();
        let stage = match &halt.stage {
            HaltStage::Stopped => HaltStageView::Stopped,
            // The thread's turn that took the words stopped or failed, or
            // runs now: they are its own from here.
            HaltStage::Telling { words, .. }
                if self
                    .conductor_thread(&mission.conductor.actor)
                    .is_some_and(|number| self.desk_mission_input_handed(number, words.key)) =>
            {
                HaltStageView::Planning {
                    waits_on: self
                        .conductor_thread(&mission.conductor.actor)
                        .and_then(|number| self.desk_halt_plan(number, words.at_unix_ms))
                        .unwrap_or(HaltPlan::Interrupted),
                }
            }
            HaltStage::Telling { words, typed } => {
                let typing = *typed || self.missions.answers_typing.contains(&mission.id);
                let hold = self.missions.answers_held.get(&mission.id).map(|hold| {
                    if self.missions.answers_forced.get(&mission.id) == Some(&words.key) {
                        AnswerHold::Forced
                    } else {
                        *hold
                    }
                });
                HaltStageView::Telling {
                    words: words.text.clone(),
                    state: (!thread).then_some(if typing {
                        AnswerState::Sending
                    } else if words.unconfirmed {
                        AnswerState::Unconfirmed
                    } else if hold.is_some() {
                        AnswerState::Waiting
                    } else {
                        AnswerState::Sending
                    }),
                    hold: hold.filter(|_| !thread && !typing && !words.unconfirmed),
                }
            }
            HaltStage::Planning { .. } => HaltStageView::Planning {
                waits_on: self
                    .halt_plan(mission, halt, super::memory::now_ms())
                    .unwrap_or(HaltPlan::Conductor),
            },
        };
        let mut moving: Vec<HaltMovingView> = self
            .halt_members(mission)
            .into_iter()
            .filter(|member| halt.holds(member.conductor))
            .filter_map(|member| {
                let why = match (
                    halt.agent(&member.id).map(|agent| &agent.state),
                    self.halt_seen(&member)?,
                ) {
                    // Hide has just pressed its interrupt.
                    (None | Some(HaltedState::Stopping { .. }), Seen::Working | Seen::Unread) => {
                        return None;
                    }
                    (_, Seen::Resting) | (Some(HaltedState::Resting), Seen::Unread) => {
                        return None;
                    }
                    (_, Seen::Background) => HaltMoving::Background,
                    (_, Seen::Away) => HaltMoving::DeviceDisconnected,
                    (Some(HaltedState::Failed { why }), Seen::Working | Seen::Unread)
                        if *why != HaltFailure::DeviceDisconnected =>
                    {
                        (*why).into()
                    }
                    // Its device is back and its turn cannot be read.
                    (_, Seen::Unread) => HaltMoving::Unconfirmed,
                    (_, Seen::Working) => HaltMoving::Working,
                };
                Some(HaltMovingView {
                    name: mission
                        .nodes()
                        .find(|node| node.agent_id.as_deref() == Some(member.id.as_str()))
                        .map(|node| node.title().to_owned())
                        .or_else(|| {
                            self.agent_row(&member.pane)
                                .map(|row| row.identity_label.clone())
                                .filter(|label| !label.is_empty())
                        })
                        .or_else(|| member.record?.name.clone())
                        .unwrap_or_else(|| member.actor.name.clone()),
                    agent_id: member.id,
                    pane_id: member.pane,
                    conductor: member.conductor,
                    why,
                })
            })
            .collect();
        moving.sort_by(|a, b| (!a.conductor, &a.name).cmp(&(!b.conductor, &b.name)));
        Some(HaltView {
            key: halt.key,
            since_unix_ms: halt.since_unix_ms,
            stage,
            failed: halt.failed.filter(|why| match why {
                AnswerFailure::ConductorGone => !self.conductor_present(&mission.conductor.actor),
                AnswerFailure::DeviceDisconnected => self.mission_stale(mission),
                _ => true,
            }),
            unsent: halt.unsent.clone(),
            moving,
        })
    }

    /// Every stopped mission as it is drawn, by id, so a row that moved
    /// makes its view again (`rows_and_holds_digest`).
    pub(super) fn halt_views(&self) -> HashMap<&str, HaltView> {
        self.missions
            .book
            .missions
            .iter()
            .filter_map(|mission| Some((mission.id.as_str(), self.halt_view(mission)?)))
            .collect()
    }

    /// The registration `former` handed its place to `successor`: the stop
    /// knows the agent by the new one.
    pub(super) fn halt_follow_successor(&mut self, former: &str, successor: &str) -> bool {
        let mut moved = false;
        for halt in self
            .missions
            .book
            .missions
            .iter_mut()
            .filter_map(|mission| mission.halt.as_mut())
        {
            if halt.agent(successor).is_some() {
                continue;
            }
            for agent in halt.agents.iter_mut().filter(|agent| agent.id == former) {
                agent.id = successor.to_owned();
                moved = true;
            }
        }
        moved
    }
}

#[cfg(test)]
impl Runtime {
    /// A running mission `conductor` conducts, which the operator stopped.
    pub(crate) fn stopped_mission_for_test(&mut self, conductor: &Actor) {
        let mission = serde_json::from_value(json!({
            "id": "mission-9", "title": "Stopped", "project": "/project",
            "device_id": conductor.device_id,
            "conductor": {"actor": conductor, "agent_id": null},
            "status": "running", "scope": "pr", "cap": 4,
            "created_at_unix_ms": 1, "updated_at_unix_ms": 1, "started_at_unix_ms": 1,
            "nodes": [], "question_seq": 1,
            "halt": {"key": 1, "since_unix_ms": 1, "stage": {"at": "stopped"}}
        }))
        .unwrap();
        self.missions.book.missions.push(mission);
    }
}
