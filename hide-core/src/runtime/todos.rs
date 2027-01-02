//! The operator's to-dos on the task board (`docs/ui-behavior/task-board.md`).
//!
//! A to-do is a Local issue (`local_issues.rs`): a project's stands among
//! that project's tasks and one of no project (`내 일`) in
//! `navigator.own_todos`. This module owns what the board adds to them: its
//! switch, which column each stands in as this machine's day turns, and the
//! place an event names a to-do of no project by, which is no project's id.

use serde::Deserialize;

use super::*;

/// The `workspace_id` an event names a to-do of no project with.
pub(super) const NO_PROJECT_ID: &str = "";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TaskBoardPayload {
    pub(super) on: bool,
}

/// This machine's last midnight while the board is `on`; none while it is
/// off, which leaves every to-do without a column.
pub(super) fn day_start(on: bool, now_unix_ms: u64) -> Option<u64> {
    on.then(|| day_start_in(&jiff::tz::TimeZone::system(), now_unix_ms))
}

fn day_start_in(zone: &jiff::tz::TimeZone, now_unix_ms: u64) -> u64 {
    i64::try_from(now_unix_ms)
        .ok()
        .and_then(|at| jiff::Timestamp::from_millisecond(at).ok())
        .and_then(|at| at.to_zoned(zone.clone()).start_of_day().ok())
        .and_then(|start| u64::try_from(start.timestamp().as_millisecond()).ok())
        // A time no calendar holds is no day's; nothing ended today then.
        .unwrap_or(now_unix_ms)
}

impl Runtime {
    /// Settings › Labs' switch for the task board.
    pub(super) fn set_task_board(&mut self, payload: TaskBoardPayload) -> bool {
        if self.snapshot.ui_state.task_board == payload.on {
            return false;
        }
        self.snapshot.ui_state.task_board = payload.on;
        self.persist_ui_state();
        self.roll_todo_day(unix_milliseconds());
        true
    }

    /// Stands the ended to-dos by the day `now` is in; true when it turned.
    /// Called by the board's switch and once a minute by the work clock.
    pub(super) fn roll_todo_day(&mut self, now_unix_ms: u64) -> bool {
        let day = day_start(self.snapshot.ui_state.task_board, now_unix_ms);
        if self.todo_day == day {
            return false;
        }
        self.todo_day = day;
        let nodes: Vec<String> = self
            .node_sessions()
            .map(|(node, _)| node.to_owned())
            .collect();
        self.refresh_issue_rows(None);
        for node in nodes {
            self.refresh_issue_rows(Some(&node));
        }
        true
    }

    /// The to-dos of no project, projected with the projects' tasks. A store
    /// that could not be read keeps the ones shown.
    pub(super) fn sync_own_todos(&mut self) -> bool {
        let Ok(store) = &self.local_issues else {
            return false;
        };
        let own = self.todo_day.map_or_else(Vec::new, |day| {
            crate::tasks::local_tasks(
                crate::local_issues::NO_PROJECT,
                crate::tasks::LocalRead::Ready(
                    store.project(None, crate::local_issues::NO_PROJECT),
                ),
                false,
                Some(day),
            )
            .tasks
        });
        if self.snapshot.navigator.own_todos == own {
            return false;
        }
        self.snapshot.navigator.own_todos = own;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::day_start_in;

    /// The day is this machine's: two hours after Seoul's midnight it is
    /// still the day before in UTC, and the day a clock change shortens
    /// begins at its own midnight.
    #[test]
    fn the_day_begins_at_this_machines_midnight() {
        let zone = |name: &str| jiff::tz::TimeZone::get(name).unwrap();
        let at = |text: &str| {
            u64::try_from(text.parse::<jiff::Timestamp>().unwrap().as_millisecond()).unwrap()
        };
        let now = at("2027-01-01T17:00:00Z");
        assert_eq!(
            day_start_in(&zone("Asia/Seoul"), now),
            at("2027-01-01T15:00:00Z")
        );
        assert_eq!(
            day_start_in(&jiff::tz::TimeZone::UTC, now),
            at("2027-01-01T00:00:00Z")
        );
        assert_eq!(
            day_start_in(&zone("America/New_York"), at("2027-03-14T20:00:00Z")),
            at("2027-03-14T05:00:00Z")
        );
    }
}
