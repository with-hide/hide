//! A bot automation whose 언제 is a wait (`Schedule::Wait`, mission-169,
//! round-3 구조 결정 1): the automation holds one of Hide's own waits
//! (`runtime/waits.rs`), which judges it as it judges an agent's or a
//! waiting node's, and its end wakes the automation's thread through the
//! run path a time takes (`fire_bot`).
//!
//! Whether it holds one is state, not an event: on every drive pass the
//! wait is open exactly while the automation is on, has not ended, has no
//! run going, its thread does not ask the operator and Hide Bot is not
//! off, and a repeating one has rested since it last woke (a check command
//! `every` after it, a pull request's CI until a newer push). So a pause,
//! a removal, an end, a stop by thread deletion or a run going lets it go
//! (decision 24, engineering 14), and a restart, which runs every command
//! wait at once, wakes a repeating one at most once.

use serde_json::json;

use super::super::Runtime;
use super::super::desk::DeskPosts;
use crate::automations::{Due, Woke};
use crate::waits::{WaitOutcome, WaitTarget};

/// A wait an automation should hold now: its target, where it is held, and
/// the CI head it passes over.
struct Wanted {
    id: String,
    target: WaitTarget,
    place: Result<(Option<String>, Option<String>), &'static str>,
    passed_head: Option<String>,
}

impl Runtime {
    /// Automation `id`'s wait ended with `outcome` (`end_wait`), with the
    /// head a CI end was read on: its thread wakes on the automation clock's
    /// next pass (`wake_met_automations`), outside the book's save the end
    /// may come from. Memory only: a restart judges the wait again.
    pub(in crate::runtime) fn automation_wait_ended(
        &mut self,
        id: &str,
        outcome: WaitOutcome,
        head: Option<String>,
        now: u64,
    ) {
        crate::diagnostic!(json!({
            "component": "automations", "kind": "automation.wait_met",
            "automation": id, "outcome": outcome.key(), "at_unix_ms": now,
        }));
        self.automations.waits_met.push((
            id.to_owned(),
            Woke {
                at_unix_ms: now,
                outcome,
                head,
            },
        ));
    }

    /// Wakes the thread of each automation whose wait ended, as its time
    /// would (`fire_bot`: the same skips, the same run and report), with
    /// what the wait saw kept for the run's handover and the card. One that
    /// was turned off or ended meanwhile is left; a wake its time would skip
    /// (Hide Bot off, a run going, its thread asking) keeps what the last
    /// wake saw, so a repeating CI wait still waits for that push's end and
    /// a check command's rest counts from its last real wake. Whether the
    /// book moved.
    pub(super) fn wake_met_automations(&mut self, now: u64) -> bool {
        let met = std::mem::take(&mut self.automations.waits_met);
        let mut moved = false;
        for (id, woke) in met {
            let Some(index) = self.automations.book.position(&id) else {
                continue;
            };
            let automation = &mut self.automations.book.automations[index];
            if automation.schedule.wait().is_none()
                || !automation.on()
                || automation.bot_run.ended_at_unix_ms.is_some()
            {
                continue;
            }
            let due = woke.at_unix_ms;
            // The run's first lines read what the wait saw, so it is kept
            // before the run is made, and put back when none was.
            let before = automation.bot_run.woke.replace(woke);
            let made = automation.next_run_number;
            self.fire_bot(
                index,
                Due {
                    due_unix_ms: due,
                    missed: None,
                },
                now,
            );
            if let Some(automation) = self.automations.book.automations.get_mut(index)
                && automation.next_run_number == made
            {
                automation.bot_run.woke = before;
            }
            moved = true;
        }
        moved
    }

    /// Holds the wait of each automation that should wait now and lets go
    /// of every other automation's (see the module's note). A wait whose
    /// folder or project is gone stops its automation for a person
    /// (`folder_missing`), as a run that finds its folder gone does; any
    /// other refusal (`wait_full`, a mission the book no longer holds) is
    /// logged when it changes and asked again on the next pass. Whether the
    /// book moved.
    pub(super) fn sync_automation_waits(&mut self, now: u64) -> bool {
        let mut moved = self.end_woken_once(now);
        let wanted = self.wanted_automation_waits(now);
        let stale: Vec<String> = self
            .snapshot
            .ui_state
            .waits
            .open()
            .filter_map(|wait| {
                let automation = wait.automation()?;
                let same = wanted.iter().any(|want| {
                    want.id == automation
                        && want.target == wait.target
                        && want.passed_head == wait.passed_head
                        && want.place.as_ref() == Ok(&(wait.project.clone(), wait.folder.clone()))
                });
                (!same).then(|| automation.to_owned())
            })
            .collect();
        for automation in stale {
            self.let_go_automation_wait(&automation);
        }
        let mut refused = std::collections::HashMap::new();
        for want in wanted {
            if self
                .snapshot
                .ui_state
                .waits
                .of_automation(&want.id)
                .is_some()
            {
                continue;
            }
            let held = want.place.and_then(|place| {
                self.hold_automation_wait(&want.id, &want.target, place, want.passed_head, now)
            });
            let code = match held {
                Ok(_) => continue,
                Err(code) => code,
            };
            if matches!(code, "wait_project_unknown" | "wait_run_folder_unknown")
                && let Some(automation) = self
                    .automations
                    .book
                    .automations
                    .iter_mut()
                    .find(|automation| automation.id == want.id)
            {
                automation.stop_for_person(crate::automations::PauseReason::FolderMissing, now);
                moved = true;
            }
            if self.automations.wait_refused.get(&want.id) != Some(&code) {
                crate::diagnostic!(json!({
                    "component": "automations", "kind": "automation.wait_refused",
                    "automation": want.id, "code": code,
                }));
            }
            refused.insert(want.id, code);
        }
        self.automations.wait_refused = refused;
        moved
    }

    /// Ends each wait automation whose one wake is spent: it woke its thread
    /// and does not wait again (a wait that wakes once, or a repeating CI
    /// wait whose pull request merged or closed), and no run of it goes any
    /// more, however that run ended (reported, failed, stopped, taken back
    /// at the seat cap), as a once automation's time, once taken, is done.
    /// Whether the book moved.
    fn end_woken_once(&mut self, now: u64) -> bool {
        let mut moved = false;
        for automation in &mut self.automations.book.automations {
            if automation.schedule.wait().is_some()
                && automation.on()
                && automation.bot_run.ended_at_unix_ms.is_none()
                && automation.bot_run.woke.is_some()
                && !automation.waits_again()
                && automation.active_run().is_none()
            {
                automation.end(now);
                crate::diagnostic!(json!({
                    "component": "automations", "kind": "automation.wait_spent",
                    "automation": automation.id, "at_unix_ms": now,
                }));
                moved = true;
            }
        }
        moved
    }

    /// The waits the automations should hold now, each with where it is
    /// held or why it cannot be. One whose wait ended and waits to wake its
    /// thread (`waits_met`) holds none, so the same end is not met twice.
    fn wanted_automation_waits(&self, now: u64) -> Vec<Wanted> {
        if self.desk_posts() == DeskPosts::Off {
            return Vec::new();
        }
        let mut wanted = Vec::new();
        for automation in &self.automations.book.automations {
            let (Some((target, repeat)), Some(bot)) =
                (automation.schedule.wait(), automation.bot())
            else {
                continue;
            };
            if !automation.on()
                || automation.bot_run.ended_at_unix_ms.is_some()
                || automation.active_run().is_some()
                || (automation.bot_run.woke.is_some() && !automation.waits_again())
                || self
                    .automations
                    .waits_met
                    .iter()
                    .any(|(id, _)| *id == automation.id)
                || automation
                    .bot_run
                    .thread
                    .is_some_and(|thread| self.desk_automation_asks(thread))
            {
                continue;
            }
            let woke = automation.bot_run.woke.as_ref();
            // A check command rests `every` after it woke the thread, so a
            // command still exiting 0 wakes it once a period.
            if let (true, WaitTarget::Run(ask), Some(woke)) = (repeat, target, woke)
                && now
                    < woke
                        .at_unix_ms
                        .saturating_add(u64::from(ask.every_secs) * 1000)
            {
                continue;
            }
            let passed_head = match target {
                WaitTarget::Ci(_) if repeat => woke.and_then(|woke| woke.head.clone()),
                _ => None,
            };
            wanted.push(Wanted {
                id: automation.id.clone(),
                target: target.clone(),
                place: self.automation_place(target, bot),
                passed_head,
            });
        }
        wanted
    }

    /// Where a bot automation's wait on `target` is held (round-3 decision
    /// 14): in the project it was registered with, while that is a
    /// registered project of this machine, and nowhere once it is gone, so
    /// the automation stops for a person rather than run elsewhere; with
    /// none, its bot's default project, else the folder its thread works in.
    pub(in crate::runtime) fn automation_place(
        &self,
        target: &WaitTarget,
        bot: &crate::automations::BotRun,
    ) -> Result<(Option<String>, Option<String>), &'static str> {
        let (root, thread_folder) = match &bot.project {
            Some(project) => (
                self.automation_workspace(project)
                    .map(|(_, mention)| mention.id),
                None,
            ),
            None => (
                self.desk_bot_project_path(&bot.id),
                self.desk_bot_work_path(&bot.id),
            ),
        };
        self.automation_wait_place(target, root.as_deref(), thread_folder)
    }

    /// Refuses a wait an automation of `bot` cannot hold now, as a make or
    /// an edit names it: none for an agent automation, and where it would
    /// be held as the drive pass would hold it. A full machine is refused
    /// (`wait_full`) unless `id` already holds one.
    pub(super) fn checked_automation_wait(
        &self,
        schedule: &crate::automations::Schedule,
        bot: Option<&crate::automations::BotRun>,
        id: Option<&str>,
    ) -> Result<(), &'static str> {
        let Some((target, _)) = schedule.wait() else {
            return Ok(());
        };
        let bot = bot.ok_or("automation_wait_bot_only")?;
        self.automation_place(target, bot)?;
        let holds = id.is_some_and(|id| self.snapshot.ui_state.waits.of_automation(id).is_some());
        if !holds && self.open_wait_count() >= crate::waits::MACHINE_WAIT_LIMIT {
            return Err("wait_full");
        }
        Ok(())
    }

    /// The ended waits not yet woken, for a test.
    #[cfg(test)]
    pub(in crate::runtime) fn automation_waits_met(&self) -> &[(String, Woke)] {
        &self.automations.waits_met
    }
}
