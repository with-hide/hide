//! What the sessions a Hide Bot thread started made (PRD Hide Bot 2 D-43,
//! B47; mission-135): the one decision the desktop's thread head and the
//! phone's both read, made where the threads' sessions are read
//! (`desk_thread_sessions_read`), so a View opened, a mission led or a pull
//! request made moves the thread's row and nothing else has to be asked.
//!
//! What is a View and what a pull request is decided here: `outputs` holds
//! Views only, and the pull requests are `pulls`, from the sessions' PR
//! lists, which a card's pull request outputs repeat. A thread keeps it whole
//! in memory (`Threads::made`), each list ordered so what the operator would
//! still act on comes first; its row carries the first of each list
//! ([`row_cut`]), and the phone's 볼 것 list of the thread reads all its
//! Views (`Runtime::thread_looks`): those the cards list, each its session's
//! newest 32, and those of the bot's that 개요 keeps.

use std::cmp::Reverse;
use std::collections::HashSet;

use crate::model::{
    DESK_THREAD_MADE_MISSIONS, DESK_THREAD_MADE_OUTPUTS, DESK_THREAD_MADE_PULLS, DeskGlanceFile,
    DeskJobOutput, DeskJobSnapshot, DeskOutputKind, DeskThreadMade, DeskThreadOutput,
    DeskThreadPull, LookViews, SidebarAgentSnapshot,
};

/// When a View was last opened, to order a thread's Views across checkouts:
/// an agent's open by the wall clock (every View a thread's sessions or its
/// bot opened is an agent's), then the layout's open stamp.
pub(super) type Opened = (u64, u64);

/// One thread's made as its sessions' cards and its bot's Views are added:
/// every mission each once; each View once by what it shows
/// ([`shown_key`]), not looked at while any of its Views is not and then
/// naming that one; each pull request once, as the first session whose list
/// holds it.
#[derive(Default)]
pub(super) struct Gather {
    outputs: Vec<(Opened, DeskThreadOutput)>,
    more: bool,
    /// Each mission with whether it is still open, in the order gathered.
    missions: Vec<(bool, String)>,
    pulls: Vec<DeskThreadPull>,
    pulled: HashSet<String>,
}

impl Gather {
    /// A session the thread started, by its card and the row it read;
    /// `opened` says when each of its Views was opened.
    pub(super) fn card(
        &mut self,
        card: &DeskJobSnapshot,
        row: Option<&SidebarAgentSnapshot>,
        opened: impl Fn(&DeskJobOutput) -> Opened,
    ) {
        if let Some(mission) = &card.mission {
            self.mission(&mission.id, mission.status.open());
        }
        self.more |= card.outputs_more;
        // A card's pull request outputs are its row's PR list, read below.
        for output in card
            .outputs
            .iter()
            .filter(|one| one.kind != DeskOutputKind::Pr)
        {
            self.output(output, card.project.workspace_id.as_deref(), opened(output));
        }
        let (Some(row), Some(pane)) = (row, card.pane_id.as_deref()) else {
            return;
        };
        for pull in row.pulls.iter().flat_map(|pulls| &pulls.pulls) {
            if self.pulled.insert(pull.url.clone()) {
                self.pulls.push(DeskThreadPull {
                    pull: pull.clone(),
                    pane: pane.to_owned(),
                });
            }
        }
    }

    /// A mission a session the thread started conducts, or that its line
    /// records (`ThreadLine::missions`), once.
    pub(super) fn mission(&mut self, id: &str, open: bool) {
        if !self.missions.iter().any(|(_, known)| known == id) {
            self.missions.push((open, id.to_owned()));
        }
    }

    /// A View the thread's bot opened in it.
    pub(super) fn file(&mut self, file: &DeskGlanceFile, opened: Opened) {
        self.output(&file.output, None, opened);
    }

    fn output(&mut self, output: &DeskJobOutput, project: Option<&str>, opened: Opened) {
        let shown = shown_key(output);
        let listed = DeskThreadOutput {
            output: output.clone(),
            project: project.map(str::to_owned),
        };
        match self
            .outputs
            .iter_mut()
            .find(|(_, one)| shown_key(&one.output) == shown)
        {
            // Another View of the same file or page: one row, naming the View
            // not looked at, so opening it from the row is what clears the
            // row, as a session's 볼 것 names the unseen one of two
            // (`Runtime::look_views`).
            Some((at, one)) => {
                *at = (*at).max(opened);
                if one.output.seen && !output.seen {
                    *one = listed;
                }
            }
            None => self.outputs.push((opened, listed)),
        }
    }

    /// The thread's made, each list with what the operator would still act
    /// on first: the Views not looked at, then the newest; the open
    /// missions, then the newest; the pull requests worst state first, then
    /// the newest, as a session's PR list orders them.
    pub(super) fn done(mut self) -> DeskThreadMade {
        self.outputs
            .sort_by_key(|(at, one)| (one.output.seen, Reverse(*at)));
        let mut missions: Vec<_> = self.missions.into_iter().enumerate().collect();
        missions.sort_by_key(|(at, (open, _))| (!*open, Reverse(*at)));
        self.pulls
            .sort_by_key(|one| (one.pull.state, Reverse(one.pull.number)));
        DeskThreadMade {
            outputs: self.outputs.into_iter().map(|(_, one)| one).collect(),
            more: self.more,
            missions: missions.into_iter().map(|(_, (_, id))| id).collect(),
            pulls: self.pulls,
            cut: false,
        }
    }
}

/// What a View shows, whoever opened it: the file on its machine, the page,
/// or with neither the View itself. A session's View of a file and the bot's
/// View of it are two Views of one file, which a list names once (operator
/// 2026-12-03): a thread's made and 개요's files both read it.
pub(super) fn shown_key(output: &DeskJobOutput) -> String {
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

/// The made a thread's row carries: the first of each list as
/// [`Gather::done`] orders it, so a View not looked at, an open mission and
/// an open pull request are kept over what is finished and old; Views left
/// out are said by `more` (drawn as the list's `older` line), missions and
/// pull requests by `cut`.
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
    /// (`phone_looks`): each file or page once, as the View its row names.
    /// `None` for a thread Hide Bot does not hold.
    pub fn thread_looks(&self, thread: u64) -> Option<LookViews> {
        let made = self.desk.threads.made(thread)?;
        let views: HashSet<(&str, &str, &str)> = made
            .outputs
            .iter()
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
    use crate::agent_state::work::family::{SessionPull, SessionPulls};
    use crate::model::{DeskJobMission, DeskOutputKind, PrState};
    use crate::runtime::desk::jobs::tests::{card, desk, session_row};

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

    fn pull(number: u32, state: PrState) -> SessionPull {
        SessionPull {
            url: format!("https://example.test/pr/{number}"),
            number,
            title: format!("PR {number}"),
            state,
            own: true,
            holders: Vec::new(),
            stale: false,
            last_read_at_unix_ms: None,
            reference: None,
        }
    }

    /// A pull request as a card lists it among its outputs (`jobs.rs`).
    fn pull_output(pull: &SessionPull) -> DeskJobOutput {
        DeskJobOutput {
            id: pull.url.clone(),
            kind: DeskOutputKind::Pr,
            label: format!("#{} {}", pull.number, pull.title),
            thumb: None,
            seen: true,
            pr_state: Some(pull.state),
            device_id: None,
            checkout: None,
            path: None,
            url: Some(pull.url.clone()),
        }
    }

    fn mission(id: &str, status: crate::missions::MissionStatus) -> DeskJobMission {
        DeskJobMission {
            id: id.into(),
            title: id.into(),
            status,
            done: 1,
            total: 3,
            turn: None,
            delay: None,
            delay_until_unix_ms: None,
        }
    }

    /// The open time of View `v<n>` (or the bot's `b<n>`) is `n`.
    fn at(output: &DeskJobOutput) -> Opened {
        (output.id[1..].parse().unwrap_or(0), 0)
    }

    fn ids(made: &DeskThreadMade) -> Vec<&str> {
        made.outputs
            .iter()
            .map(|one| one.output.id.as_str())
            .collect()
    }

    #[test]
    fn one_file_opened_twice_is_one_view_named_by_the_one_not_looked_at() {
        let mut gather = Gather::default();
        gather.file(&file(view("v1", "/work/a.md", true)), (1, 0));
        gather.file(&file(view("v2", "/work/a.md", false)), (2, 0));
        gather.file(&file(view("v3", "/work/b.md", true)), (3, 0));
        let made = gather.done();
        let listed: Vec<(&str, bool)> = made
            .outputs
            .iter()
            .map(|one| (one.output.id.as_str(), one.output.seen))
            .collect();
        // The row opens, and the phone's 볼 것 lists, the View not looked at.
        assert_eq!(listed, [("v2", false), ("v3", true)]);
    }

    /// The cards of two sessions of one thread: a Conductor whose family's
    /// pull requests are two, and one of its workers, which holds one of
    /// them, sharing a View with it.
    #[test]
    fn each_mission_view_and_pull_request_of_a_threads_sessions_is_listed_once() {
        let root = tempfile::tempdir().unwrap();
        let runtime = desk(root.path(), &["a"]);
        let session = |pane: &str, pulls: Vec<SessionPull>, outputs: Vec<DeskJobOutput>| {
            let mut found = card(&runtime, "a");
            found.pane_id = Some(pane.into());
            found.project.workspace_id = Some(format!("w-{pane}"));
            found.outputs = outputs;
            found.mission = Some(mission(
                "mission-126",
                crate::missions::MissionStatus::Running,
            ));
            let mut row = session_row(pane, "s", false, true);
            row.pulls = Some(SessionPulls {
                pulls,
                omitted: 0,
                lineage_capped: false,
            });
            (found, row)
        };
        let shared = view("v1", "/work/shared.md", true);
        let (conductor, conductor_row) = session(
            "c1",
            vec![pull(3421, PrState::Pending), pull(3420, PrState::Pending)],
            vec![view("v2", "/work/plan.md", true), shared.clone()],
        );
        let (worker, worker_row) = session("p2", vec![pull(3421, PrState::Pending)], vec![shared]);
        let mut gather = Gather::default();
        gather.card(&conductor, Some(&conductor_row), at);
        gather.card(&worker, Some(&worker_row), at);
        let made = gather.done();
        assert_eq!(made.missions, ["mission-126"]);
        let views: Vec<(&str, Option<&str>)> = made
            .outputs
            .iter()
            .map(|one| (one.output.id.as_str(), one.project.as_deref()))
            .collect();
        assert_eq!(views, [("v2", Some("w-c1")), ("v1", Some("w-c1"))]);
        // Each opens as from the tab of the first session whose list holds it.
        let pulls: Vec<(u32, &str)> = made
            .pulls
            .iter()
            .map(|one| (one.pull.number, one.pane.as_str()))
            .collect();
        assert_eq!(pulls, [(3421, "c1"), (3420, "c1")]);
        assert!(Gather::default().done().is_empty());
    }

    /// Review round 1, S2: a mission's Conductor holding many pull requests,
    /// which its card also lists among its outputs, and a file the bot then
    /// opened that the operator has not looked at.
    #[test]
    fn a_views_cap_counts_views_only_and_keeps_the_one_not_looked_at_and_the_newest() {
        let root = tempfile::tempdir().unwrap();
        let runtime = desk(root.path(), &["a"]);
        let pulls: Vec<SessionPull> = (1..=8).map(|n| pull(3400 + n, PrState::Merged)).collect();
        let mut conductor = card(&runtime, "a");
        conductor.pane_id = Some("c1".into());
        conductor.outputs = (1..=14)
            .map(|n| view(&format!("v{n}"), &format!("/work/{n}.md"), true))
            .chain(pulls.iter().map(pull_output))
            .collect();
        let mut row = session_row("c1", "s", false, true);
        row.pulls = Some(SessionPulls {
            pulls,
            omitted: 0,
            lineage_capped: false,
        });
        let mut gather = Gather::default();
        gather.card(&conductor, Some(&row), at);
        gather.file(&file(view("b0", "/work/bot.md", false)), (0, 0));
        let whole = gather.done();
        assert!(
            whole
                .outputs
                .iter()
                .all(|one| one.output.kind != DeskOutputKind::Pr)
        );
        assert_eq!(whole.outputs.len(), 15);
        assert_eq!(whole.pulls.len(), 8);
        let row = row_cut(&whole);
        assert_eq!(
            ids(&row),
            [
                "b0", "v14", "v13", "v12", "v11", "v10", "v9", "v8", "v7", "v6", "v5", "v4"
            ]
        );
        assert!(row.more);
        assert!(!row.cut);
        assert!(!row_cut(&DeskThreadMade::default()).more);
    }

    #[test]
    fn a_rows_pull_requests_and_missions_past_their_caps_drop_the_finished_and_oldest_and_say_so() {
        let root = tempfile::tempdir().unwrap();
        let runtime = desk(root.path(), &["a"]);
        use crate::missions::MissionStatus::{Done, Running};
        let mut gather = Gather::default();
        // Each session leads a mission and holds one pull request; the
        // oldest, #1, is still open and its mission still running.
        for n in 1..=(DESK_THREAD_MADE_PULLS as u32 + 2) {
            let mut one = card(&runtime, "a");
            one.pane_id = Some(format!("p{n}"));
            let open = n == 1;
            one.mission = Some(mission(&format!("m{n}"), if open { Running } else { Done }));
            let mut row = session_row(&format!("p{n}"), "s", false, true);
            row.pulls = Some(SessionPulls {
                pulls: vec![pull(
                    n,
                    if open {
                        PrState::Pending
                    } else {
                        PrState::Merged
                    },
                )],
                omitted: 0,
                lineage_capped: false,
            });
            gather.card(&one, Some(&row), at);
        }
        let row = row_cut(&gather.done());
        let numbers: Vec<u32> = row.pulls.iter().map(|one| one.pull.number).collect();
        assert_eq!(numbers[0], 1);
        assert_eq!(numbers[1..], (4..=14).rev().collect::<Vec<_>>());
        assert_eq!(row.missions.len(), DESK_THREAD_MADE_MISSIONS);
        assert_eq!(row.missions[0], "m1");
        assert_eq!(row.missions[1], "m14");
        assert!(row.cut);
    }
}
