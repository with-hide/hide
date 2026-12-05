//! Hide sends a mission worker a provider error stopped on its way again
//! (hide-private docs/missions.md, A stopped worker): an API error that ends
//! a worker's turn is often gone a minute later, and a worker left on it
//! waits for its Conductor, who may be resting too.
//!
//! A worker standing stopped on a turn its provider refused with an error
//! (`mission_health::error_stops`: never a usage limit, never a stop with no
//! cause) is given the heal's line to go on (`heal_letters::go_on_line`) as
//! a status cell, which the doorbell rings through the gate letters use:
//! `RESUME_AFTER_MS[0]` after the refusal, then `RESUME_AFTER_MS[1]` after
//! the refusal that follows, and nothing past the last, where the stop is
//! its Conductor's, warned as any stop is (`STOPPED_THAT_WARNS_MS`). A
//! refusal more than `RESUME_WINDOW_MS` after the window's first starts the
//! count again, so a worker that works a while between two refusals is
//! resumed again, and one its account refuses at once spends its resumes in
//! a few minutes.
//!
//! The cell stands while its worker stands stopped on the refusal it
//! answers and goes once the worker works, waits or ends, so a letter or a
//! word the worker took first leaves nothing behind. Memory only, at most
//! one entry per worker resumed within the window: a restart starts each
//! count again.

use std::collections::HashMap;

use serde_json::json;

use super::Runtime;
use crate::mission_health::{ErrorStop, RESUME_AFTER_MS, RESUME_WINDOW_MS};

/// The resumes of the workers a provider error stopped, by registration.
#[derive(Default)]
pub(super) struct WorkerResumes {
    by_worker: HashMap<String, Resume>,
}

/// One worker's resumes within its window.
struct Resume {
    mission: String,
    node: String,
    /// The window's first refusal.
    first_unix_ms: u64,
    /// The resumes sent in the window.
    sent: usize,
    /// The refusal answered last, with a resume or as spent.
    answered_unix_ms: Option<u64>,
    /// Whether the cell of the last resume stands.
    posted: bool,
}

impl Resume {
    fn new(mission: &str, stop: &ErrorStop) -> Self {
        Self {
            mission: mission.to_owned(),
            node: stop.node.clone(),
            first_unix_ms: stop.refused_unix_ms,
            sent: 0,
            answered_unix_ms: None,
            posted: false,
        }
    }
}

fn subject(worker: &str) -> String {
    format!("resume:{worker}")
}

impl Runtime {
    /// Brings the resumes to `stops`, every worker a provider error stopped
    /// now with its mission's id, at `now`. Run by the warning judgment
    /// (`warn_missions`), where a fact moved and in the minute decision.
    pub(super) fn resume_workers(&mut self, stops: Vec<(String, ErrorStop)>, now: u64) {
        let mut resumes = std::mem::take(&mut self.missions.resumes.by_worker);
        // A cell whose worker no longer stands stopped on the refusal it
        // answered goes; a count whose window passed goes with it.
        resumes.retain(|worker, resume| {
            let stop = stops.iter().find(|(_, stop)| stop.worker == *worker);
            if resume.posted
                && stop
                    .is_none_or(|(_, stop)| Some(stop.refused_unix_ms) != resume.answered_unix_ms)
            {
                self.retract_status(&subject(worker));
                resume.posted = false;
            }
            stop.is_some() || now <= resume.first_unix_ms.saturating_add(RESUME_WINDOW_MS)
        });
        let language = self.interface_language();
        for (mission, stop) in &stops {
            let resume = resumes
                .entry(stop.worker.clone())
                .or_insert_with(|| Resume::new(mission, stop));
            if resume.mission != *mission
                || resume.node != stop.node
                || stop.refused_unix_ms > resume.first_unix_ms.saturating_add(RESUME_WINDOW_MS)
            {
                *resume = Resume::new(mission, stop);
            }
            if resume.answered_unix_ms == Some(stop.refused_unix_ms) {
                continue;
            }
            let Some(after) = RESUME_AFTER_MS.get(resume.sent) else {
                resume.answered_unix_ms = Some(stop.refused_unix_ms);
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.worker_resume_spent",
                    "mission": mission, "node": stop.node, "agent_id": stop.worker,
                    "sent": resume.sent,
                }));
                continue;
            };
            if now < stop.refused_unix_ms.saturating_add(*after) {
                continue;
            }
            // The worker's row read it stopped in its pane, so it is
            // observed there; one that is not is its Conductor's stop.
            let Some(target) = self.observed_agent(&stop.worker) else {
                resume.answered_unix_ms = Some(stop.refused_unix_ms);
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.worker_resume_unaddressed",
                    "mission": mission, "node": stop.node, "agent_id": stop.worker,
                }));
                continue;
            };
            let line = super::heal_letters::go_on_line(language).to_owned();
            // Refused for room: the next judgment posts it again.
            if self
                .post_status(
                    &target.actor,
                    subject(&stop.worker),
                    line,
                    false,
                    stop.refused_unix_ms,
                )
                .is_err()
            {
                continue;
            }
            resume.sent += 1;
            resume.answered_unix_ms = Some(stop.refused_unix_ms);
            resume.posted = true;
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.worker_resumed",
                "mission": mission, "node": stop.node, "agent_id": stop.worker,
                "attempt": resume.sent,
            }));
        }
        self.missions.resumes.by_worker = resumes;
    }
}
