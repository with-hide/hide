//! The letters a turn still gets after its prompt.
//!
//! An agent whose bell opens a turn and whose prompt hook asks for that
//! turn's letters (`bell` and `prompt_hook` in its adapter) can lose them
//! when the hook runs out of time, on a loaded machine: it has taken the bell
//! and its turn runs without the letter. So the hook keeps the prompt as owed
//! in the pane's record ([`Turn::prompted`]), and the turn's next hook, at a
//! tool call or the turn's end, names that prompt as it asks
//! ([`Turn::pull`]). Every agent's hooks ask at those points through here,
//! the ones that take due letters there while they work too (`tool_letters`,
//! `turn_end_letters`), so an agent gets the later hand-over by what its
//! adapter declares (`docs/delivery.md`, A letter its prompt hook could not
//! ask for).

use std::path::{Path, PathBuf};
use std::time::Instant;

use hide_agent_adapter::{AgentAdapter, HookDialect};

use crate::counters::{self, Reporter};
use crate::delivery::{self, Failure, Intake};
use crate::hook_request::PullPoint;

/// The running turn of one agent's session in the pane this hook runs in.
pub struct Turn {
    home: PathBuf,
    dialect: HookDialect,
    pane: String,
    session: String,
}

/// What a turn's hook asked for after its prompt.
pub struct Later {
    /// The letters in the answer the agent reads at that point.
    pub answer: String,
    intake: Intake,
    /// The owed prompt they were asked with, owed again when they do not
    /// reach the agent.
    prompt: Option<String>,
}

impl Turn {
    /// `None` outside a pane Hide manages.
    pub fn of(home: &Path, dialect: HookDialect, session: &str) -> Option<Self> {
        Some(Self {
            home: home.to_owned(),
            dialect,
            pane: crate::pane::from_env()?,
            session: session.to_owned(),
        })
    }

    fn agent(&self) -> &'static AgentAdapter {
        self.dialect.adapter()
    }

    fn who(&self) -> Reporter<'_> {
        Reporter {
            agent: Some(self.agent().id),
            session: Some(&self.session),
        }
    }

    /// Whether a prompt of this agent's can be a bell its hook has to ask for.
    fn owes(&self) -> bool {
        self.agent().bell && self.agent().prompt_hook.is_some()
    }

    /// Keeps the prompt that opened the turn as owed when its hook ended
    /// before it `asked` what the prompt brings; one that was asked for ends
    /// what an earlier one owed. A hook ended right after it printed the
    /// letters owes only their confirmation ([`crate::owed`]).
    pub fn prompted(&self, digest: Option<&str>, asked: bool) {
        if !self.owes() {
            return;
        }
        let owed =
            digest.filter(|_| !asked && !crate::owed::owes(&self.home, &self.pane, &self.session));
        if counters::owe_prompt(&self.home, &self.pane, self.who(), owed).is_err() {
            delivery::diagnose(&self.home, "prompt_owed_record");
        }
    }

    /// The letters this turn gets at `point`: what its owed prompt brings, and
    /// what is due for an agent that takes letters there while it works. A
    /// turn that owes nothing, nearly every one, of an agent that takes none
    /// there reads the pane's record and asks nothing.
    pub fn pull(&self, point: PullPoint, deadline: Instant) -> Option<Later> {
        let prompt = if self.owes() {
            counters::take_prompt_owed(&self.home, &self.pane, self.who()).unwrap_or_else(|_| {
                delivery::diagnose(&self.home, "prompt_owed_record");
                None
            })
        } else {
            None
        };
        let takes_due = match point {
            PullPoint::Tool => self.agent().tool_letters.is_some(),
            PullPoint::TurnEnd => self.agent().turn_end_letters.is_some(),
            PullPoint::Prompt => false,
        };
        if prompt.is_none() && !takes_due {
            return None;
        }
        match delivery::pull_at_gap(deadline, prompt.clone(), &self.session, point) {
            Ok(intake) => {
                let intake = intake?;
                Some(Later {
                    answer: self.answer(point, &intake.context)?,
                    intake,
                    prompt,
                })
            }
            Err(failure) => {
                self.missed(&failure, prompt.as_deref());
                None
            }
        }
    }

    /// `letters` as the agent takes them at `point`: beside the tool call, or
    /// as why it goes on where its turn would end.
    fn answer(&self, point: PullPoint, letters: &str) -> Option<String> {
        if letters.is_empty() {
            return None;
        }
        let goes_on = |decision: &str| {
            serde_json::json!({ "decision": decision, "reason": letters }).to_string()
        };
        match (point, self.dialect) {
            (PullPoint::TurnEnd, HookDialect::Antigravity) => Some(goes_on("continue")),
            (PullPoint::TurnEnd, _) => Some(goes_on("block")),
            (_, HookDialect::Antigravity) => crate::antigravity::inject(letters),
            (_, dialect) => Some(crate::basic::context_answer(dialect, letters)),
        }
    }

    /// Records a failed ask; one the core may still answer keeps its prompt
    /// owed for the turn's next hook.
    fn missed(&self, failure: &Failure, prompt: Option<&str>) {
        delivery::diagnose_failure(&self.home, failure);
        if failure.transient() && prompt.is_some() {
            self.prompted(prompt, false);
        }
    }

    /// Settles what [`Self::pull`] gave once the hook answered: confirmed when
    /// the answer was `printed`, and otherwise still owed to the turn.
    pub fn given(&self, later: &Later, printed: bool, deadline: Instant) {
        if !printed {
            delivery::diagnose(&self.home, "stdout");
            if later.prompt.is_some() {
                self.prompted(later.prompt.as_deref(), false);
            }
        } else if !later.intake.ids.is_empty() {
            let _ = delivery::confirm_or_owe(
                &self.home,
                &later.intake.ids,
                Some(&self.session),
                deadline,
            );
        }
    }
}
