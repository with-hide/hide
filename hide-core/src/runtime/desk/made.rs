//! What the sessions a Hide Bot thread started made (PRD Hide Bot 2 D-43,
//! B47; mission-135): the one decision the desktop's thread head and the
//! phone's both read, made where the threads' sessions are read
//! (`desk_thread_sessions_read`), so a View opened, a mission led or a pull
//! request made moves the thread's row and nothing else has to be asked.
//!
//! A thread keeps it whole in memory (`Threads::made`); its row carries the
//! first of each list ([`row_cut`]), and the phone's 볼 것 list of the thread
//! reads the whole of its Views (`Runtime::thread_looks`).

use std::collections::HashSet;

use crate::model::{
    DESK_THREAD_MADE_MISSIONS, DESK_THREAD_MADE_OUTPUTS, DESK_THREAD_MADE_PULLS, DeskGlanceFile,
    DeskJobOutput, DeskJobSnapshot, DeskOutputKind, DeskThreadMade, DeskThreadOutput,
    DeskThreadPull, LookViews, SidebarAgentSnapshot,
};

/// One thread's made as its sessions' cards and its bot's Views are added:
/// every mission each once; each View once by what it shows (`shown_key`),
/// not looked at while any of its Views is not; each pull request once, as
/// the first session whose list holds it.
#[derive(Default)]
pub(super) struct Gather {
    made: DeskThreadMade,
    pulled: HashSet<String>,
}

impl Gather {
    /// A session the thread started, by its card and the row it read.
    pub(super) fn card(&mut self, card: &DeskJobSnapshot, row: Option<&SidebarAgentSnapshot>) {
        if let Some(mission) = &card.mission
            && !self.made.missions.contains(&mission.id)
        {
            self.made.missions.push(mission.id.clone());
        }
        self.made.more |= card.outputs_more;
        for output in &card.outputs {
            self.output(output, card.project.workspace_id.as_deref());
        }
        let (Some(row), Some(pane)) = (row, card.pane_id.as_deref()) else {
            return;
        };
        for pull in row.pulls.iter().flat_map(|pulls| &pulls.pulls) {
            if self.pulled.insert(pull.url.clone()) {
                self.made.pulls.push(DeskThreadPull {
                    pull: pull.clone(),
                    pane: pane.to_owned(),
                });
            }
        }
    }

    /// A View the thread's bot opened in it.
    pub(super) fn file(&mut self, file: &DeskGlanceFile) {
        self.output(&file.output, None);
    }

    fn output(&mut self, output: &DeskJobOutput, project: Option<&str>) {
        let shown = shown_key(output);
        if let Some(listed) = self
            .made
            .outputs
            .iter_mut()
            .find(|listed| shown_key(&listed.output) == shown)
        {
            listed.output.seen &= output.seen;
            return;
        }
        self.made.outputs.push(DeskThreadOutput {
            output: output.clone(),
            project: project.map(str::to_owned),
        });
    }

    pub(super) fn done(self) -> DeskThreadMade {
        self.made
    }
}

/// What a View shows, whoever opened it: the file on its machine, the page,
/// or with neither the View itself. A session's View of a file and the bot's
/// View of it are two Views of one file, which a list names once (operator
/// 2026-12-03).
fn shown_key(output: &DeskJobOutput) -> String {
    let device = output.device_id.as_deref().unwrap_or("");
    match output.path.as_deref().or(output.url.as_deref()) {
        Some(shown) => format!("{device}:{shown}"),
        None => format!(
            "{device}:{}:{}",
            output.checkout.as_deref().unwrap_or(""),
            output.id
        ),
    }
}

/// The made a thread's row carries: the first of each list, a cut of the
/// Views said by `more` (drawn as the list's `older` line) and of the rest by
/// `cut`.
pub(super) fn row_cut(made: &DeskThreadMade) -> DeskThreadMade {
    let outputs = made.outputs.len() > DESK_THREAD_MADE_OUTPUTS;
    let cut = made.missions.len() > DESK_THREAD_MADE_MISSIONS
        || made.pulls.len() > DESK_THREAD_MADE_PULLS;
    DeskThreadMade {
        outputs: made
            .outputs
            .iter()
            .take(DESK_THREAD_MADE_OUTPUTS)
            .cloned()
            .collect(),
        more: made.more || outputs,
        missions: made
            .missions
            .iter()
            .take(DESK_THREAD_MADE_MISSIONS)
            .cloned()
            .collect(),
        pulls: made
            .pulls
            .iter()
            .take(DESK_THREAD_MADE_PULLS)
            .cloned()
            .collect(),
        cut: made.cut || cut,
    }
}

impl super::super::Runtime {
    /// The Views of what thread `thread`'s sessions made (`Threads::made`)
    /// that are open now, as the phone's 볼 것 list draws them
    /// (`phone_looks`); a pull request is not a View. `None` for a thread
    /// Hide Bot does not hold.
    pub fn thread_looks(&self, thread: u64) -> Option<LookViews> {
        let made = self.desk.threads.made(thread)?;
        let views: HashSet<(&str, &str, &str)> = made
            .outputs
            .iter()
            .filter(|view| view.output.kind != DeskOutputKind::Pr)
            .filter_map(|view| {
                Some((
                    view.output.device_id.as_deref()?,
                    view.output.checkout.as_deref()?,
                    view.output.id.as_str(),
                ))
            })
            .collect();
        Some(self.look_views(|key, display| {
            views.contains(&(key.0.as_str(), key.1.as_str(), display.id.as_str()))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DeskJobOutput, DeskOutputKind};

    fn view(id: &str, path: &str, seen: bool) -> DeskJobOutput {
        DeskJobOutput {
            id: id.into(),
            kind: DeskOutputKind::Doc,
            label: path.into(),
            thumb: None,
            seen,
            pr_state: None,
            device_id: Some("this".into()),
            checkout: Some("/work".into()),
            path: Some(path.into()),
            url: None,
        }
    }

    fn file(output: DeskJobOutput) -> DeskGlanceFile {
        DeskGlanceFile {
            output,
            pane_id: None,
            thread: Some(1),
            bot: None,
            opened_at_unix_ms: None,
        }
    }

    #[test]
    fn one_file_opened_twice_is_one_view_not_looked_at_while_either_is_not() {
        let mut gather = Gather::default();
        gather.file(&file(view("v1", "/work/a.md", true)));
        gather.file(&file(view("v2", "/work/a.md", false)));
        gather.file(&file(view("v3", "/work/b.md", true)));
        let made = gather.done();
        let listed: Vec<(&str, bool)> = made
            .outputs
            .iter()
            .map(|one| (one.output.id.as_str(), one.output.seen))
            .collect();
        assert_eq!(listed, [("v1", false), ("v3", true)]);
    }

    /// The cards of two sessions of one thread: a Conductor whose family's
    /// pull requests are two, and one of its workers, which holds one of
    /// them, sharing a View with it.
    #[test]
    fn each_mission_view_and_pull_request_of_a_threads_sessions_is_listed_once() {
        use crate::agent_state::work::family::{SessionPull, SessionPulls};
        use crate::model::{DeskJobMission, PrState};
        use crate::runtime::desk::jobs::tests::{card, desk, session_row};
        let root = tempfile::tempdir().unwrap();
        let runtime = desk(root.path(), &["a"]);
        let pull = |number: u32| SessionPull {
            url: format!("https://example.test/pr/{number}"),
            number,
            title: format!("PR {number}"),
            state: PrState::Pending,
            own: true,
            holders: Vec::new(),
            stale: false,
            last_read_at_unix_ms: None,
            reference: None,
        };
        let session = |pane: &str, pulls: Vec<SessionPull>, outputs: Vec<DeskJobOutput>| {
            let mut found = card(&runtime, "a");
            found.pane_id = Some(pane.into());
            found.project.workspace_id = Some(format!("w-{pane}"));
            found.outputs = outputs;
            found.mission = Some(DeskJobMission {
                id: "mission-126".into(),
                title: "release".into(),
                status: crate::missions::MissionStatus::Running,
                done: 1,
                total: 3,
                turn: None,
                delay: None,
                delay_until_unix_ms: None,
            });
            let mut row = session_row(pane, "s", false, true);
            row.pulls = Some(SessionPulls {
                pulls,
                omitted: 0,
                lineage_capped: false,
            });
            (found, row)
        };
        let shared = view("shared", "/work/shared.md", true);
        let (conductor, conductor_row) = session(
            "c1",
            vec![pull(3420), pull(3421)],
            vec![view("plan", "/work/plan.md", true), shared.clone()],
        );
        let (worker, worker_row) = session("p2", vec![pull(3421)], vec![shared]);
        let mut gather = Gather::default();
        gather.card(&conductor, Some(&conductor_row));
        gather.card(&worker, Some(&worker_row));
        let made = gather.done();
        assert_eq!(made.missions, ["mission-126"]);
        let views: Vec<(&str, Option<&str>)> = made
            .outputs
            .iter()
            .map(|one| (one.output.id.as_str(), one.project.as_deref()))
            .collect();
        assert_eq!(views, [("plan", Some("w-c1")), ("shared", Some("w-c1"))]);
        // Each opens as from the tab of the first session whose list holds it.
        let pulls: Vec<(u32, &str)> = made
            .pulls
            .iter()
            .map(|one| (one.pull.number, one.pane.as_str()))
            .collect();
        assert_eq!(pulls, [(3420, "c1"), (3421, "c1")]);
        assert!(Gather::default().done().is_empty());
    }

    #[test]
    fn a_row_carries_the_first_views_and_says_the_rest_were_left_out() {
        let mut gather = Gather::default();
        for at in 0..DESK_THREAD_MADE_OUTPUTS + 2 {
            gather.file(&file(view(
                &format!("v{at}"),
                &format!("/work/{at}.md"),
                true,
            )));
        }
        let whole = gather.done();
        let row = row_cut(&whole);
        assert_eq!(whole.outputs.len(), DESK_THREAD_MADE_OUTPUTS + 2);
        assert_eq!(row.outputs.len(), DESK_THREAD_MADE_OUTPUTS);
        assert_eq!(row.outputs[0].output.id, "v0");
        assert!(row.more);
        assert!(!row_cut(&DeskThreadMade::default()).more);
    }
}
