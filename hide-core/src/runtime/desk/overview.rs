//! A bot room's 개요 by project (operator 2026-12-04, drawing
//! `overview-by-project`; #3553 review round 3, 3): each bot's parts,
//! composed from every one of its threads' records rather than the rows a
//! window holds, so a quiet bot whose threads are older than the section's
//! newest still lists every project it worked in, with every thread counted.
//! A window draws them as they come (`desk_threads.bots[].parts`).

use std::collections::HashMap;

use super::threads::{GoneProjects, shown_title};
use crate::desk::thread_store::ThreadLine;
use crate::model::{
    DESK_BOT_PARTS, DESK_OUTSIDE_PLACES, DESK_PART_THREADS, DeskBotPart, DeskOutsidePlace,
    DeskPartThread, DeskThreadOpener, DeskThreadProject, DeskThreadSource,
};

/// One bot's threads as its parts gather them, its lines read oldest first.
#[derive(Default)]
pub(super) struct Parts<'a> {
    /// By project id.
    projects: HashMap<&'a str, Part<'a>>,
    /// The threads that worked in no project.
    none: Part<'a>,
}

/// What one part has gathered.
#[derive(Default)]
struct Part<'a> {
    /// The name the newest line records it under.
    recorded: &'a str,
    threads: u32,
    /// The newest lines by when each last moved, newest first, at most
    /// [`DESK_PART_THREADS`].
    recent: Vec<&'a ThreadLine>,
}

impl<'a> Part<'a> {
    fn add(&mut self, line: &'a ThreadLine) {
        self.threads = self.threads.saturating_add(1);
        let newer =
            |kept: &&ThreadLine| (kept.last_at_ms, kept.number) > (line.last_at_ms, line.number);
        let at = self.recent.partition_point(newer);
        if at < DESK_PART_THREADS {
            self.recent.insert(at, line);
            self.recent.truncate(DESK_PART_THREADS);
        }
    }

    fn into_part(self, project: Option<DeskThreadProject>, start: bool, ai: bool) -> DeskBotPart {
        DeskBotPart {
            project,
            start,
            threads: self.threads,
            recent: self
                .recent
                .into_iter()
                .map(|line| DeskPartThread {
                    number: line.number,
                    title: shown_title(line, ai),
                    replies: line.replies,
                    last_at_unix_ms: line.last_at_ms,
                })
                .collect(),
        }
    }
}

/// A project's part before the parts are ordered and cut.
struct Placed<'a> {
    project: DeskThreadProject,
    start: bool,
    /// The room is filtered to it.
    picked: bool,
    part: Part<'a>,
}

impl<'a> Parts<'a> {
    /// Counts line `line` in each project it records, or in none.
    pub(super) fn add(&mut self, line: &'a ThreadLine) {
        if line.projects.is_empty() {
            self.none.add(line);
        }
        for project in &line.projects {
            let part = self.projects.entry(project.id.as_str()).or_default();
            part.recorded = &project.label;
            part.add(line);
        }
    }

    /// The bot's parts in 개요's order, and how many projects were left out
    /// past [`DESK_BOT_PARTS`]: its start folder `start` (id and the name its
    /// settings keep) first, even with no thread; then the projects its
    /// threads worked in by how many, then by name, the project `picked` its
    /// room is filtered to among them even with none; then `프로젝트 없음`
    /// while a thread worked in none. Past the cap the projects with the
    /// fewest threads are left out, never the start folder or the picked one.
    pub(super) fn compose(
        mut self,
        start: Option<(&str, &str)>,
        picked: Option<&str>,
        gone: &GoneProjects,
        ai: bool,
    ) -> (Vec<DeskBotPart>, u32) {
        let mut placed: Vec<Placed> = Vec::new();
        let mut place = |id: &str, recorded: &str, start: bool, part: Part<'a>| {
            placed.push(Placed {
                project: gone.named(id, recorded),
                start,
                picked: picked == Some(id),
                part,
            });
        };
        if let Some((id, name)) = start {
            let part = self.projects.remove(id).unwrap_or_default();
            let recorded = if part.threads > 0 {
                part.recorded
            } else {
                name
            };
            place(id, recorded, true, part);
        }
        if let Some(id) = picked
            && !self.projects.contains_key(id)
            && start.is_none_or(|(start, _)| start != id)
        {
            place(id, id, false, Part::default());
        }
        for (id, part) in std::mem::take(&mut self.projects) {
            place(id, part.recorded, false, part);
        }
        placed.sort_by(|a, b| {
            b.start
                .cmp(&a.start)
                .then(b.part.threads.cmp(&a.part.threads))
                .then_with(|| {
                    a.project
                        .label
                        .to_lowercase()
                        .cmp(&b.project.label.to_lowercase())
                })
                .then_with(|| a.project.id.cmp(&b.project.id))
        });
        let mut parts = Vec::with_capacity(placed.len().min(DESK_BOT_PARTS) + 1);
        let mut more = 0u32;
        for one in placed {
            if parts.len() < DESK_BOT_PARTS || one.start || one.picked {
                parts.push(one.part.into_part(Some(one.project), one.start, ai));
            } else {
                more = more.saturating_add(1);
            }
        }
        if self.none.threads > 0 {
            parts.push(self.none.into_part(None, false, ai));
        }
        (parts, more)
    }
}

/// Where one bot's talk from outside came from (`외부 대화`, bot contract
/// B17), gathered from every one of its threads.
#[derive(Default)]
pub(super) struct Outside(Vec<DeskOutsidePlace>);

impl Outside {
    /// Counts line `line` in the place it came from, naming the place's
    /// newest talk by its title as the thread's row shows it (`ai`, Hide
    /// AI's titles on); one started in Hide, the bot's lasting conversation
    /// among them, has none.
    pub(super) fn add(&mut self, line: &ThreadLine, ai: bool) {
        let Some(place) = line
            .source
            .filter(|place| *place != DeskThreadSource::Conversation)
        else {
            return;
        };
        let (id, name) = match (&line.opener, place) {
            (DeskThreadOpener::Connection { id, name }, DeskThreadSource::Connection) => {
                (Some(id), Some(name))
            }
            (DeskThreadOpener::Operator { from }, DeskThreadSource::Program) => {
                (None, from.as_ref())
            }
            _ => (None, None),
        };
        // A connection is its id, whatever name it wrote under; a program
        // has no id but its name.
        let same = |held: &&mut DeskOutsidePlace| {
            held.place == place
                && held.id.as_ref() == id
                && (id.is_some() || held.name.as_ref() == name)
        };
        match self.0.iter_mut().find(same) {
            Some(held) => {
                held.threads = held.threads.saturating_add(1);
                if line.last_at_ms >= held.last_at_unix_ms {
                    held.last_at_unix_ms = line.last_at_ms;
                    held.name = name.cloned();
                    held.last_words = Some(super::threads::shown_title(line, ai));
                }
            }
            None => self.0.push(DeskOutsidePlace {
                place,
                id: id.cloned(),
                name: name.cloned(),
                threads: 1,
                last_at_unix_ms: line.last_at_ms,
                last_words: Some(super::threads::shown_title(line, ai)),
            }),
        }
    }

    /// The hotkey first, then the place that moved last first, and how many
    /// were left out past [`DESK_OUTSIDE_PLACES`], the longest at rest first
    /// and never a connection that still `stands`, which a window lists
    /// whether it talked or not.
    pub(super) fn compose(mut self, stands: impl Fn(&str) -> bool) -> (Vec<DeskOutsidePlace>, u32) {
        self.0.sort_by_key(|held| {
            (
                held.place != DeskThreadSource::Hotkey,
                std::cmp::Reverse(held.last_at_unix_ms),
            )
        });
        let mut left = 0;
        let leaves = |held: &DeskOutsidePlace| !held.id.as_deref().is_some_and(&stands);
        while self.0.len() > DESK_OUTSIDE_PLACES
            && let Some(at) = self.0.iter().rposition(leaves)
        {
            self.0.remove(at);
            left += 1;
        }
        (self.0, left)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::tests::event;
    use super::super::thread_call::tests::{call, started};
    use crate::desk::AdapterId;
    use crate::desk::thread_store::{ThreadBody, ThreadLine, ThreadProject};
    use crate::model::{DESK_THREAD_ROWS, DeskBotThreads};
    use crate::runtime::Runtime;
    use crate::runtime::tests::{checkout, workspace};

    fn project(id: &str, label: &str) -> ThreadProject {
        ThreadProject {
            id: id.into(),
            label: label.into(),
        }
    }

    /// A thread of bot `bot` that last moved at `last_at_ms` and records
    /// `projects`, made as a post makes one.
    fn thread(
        runtime: &mut Runtime,
        bot: &str,
        last_at_ms: u64,
        projects: &[ThreadProject],
    ) -> u64 {
        let mut line = ThreadLine {
            bot: Some(bot.to_owned()),
            last_at_ms,
            projects: projects.to_vec(),
            ..ThreadLine::new(last_at_ms, Some(AdapterId::CLAUDE), "글", &[])
        };
        let body = ThreadBody::lost(&mut line);
        runtime.desk.threads.create(line, body)
    }

    fn of<'a>(runtime: &'a Runtime, bot: &str) -> &'a DeskBotThreads {
        let section = runtime.snapshot.desk_threads.as_deref().expect("threads");
        section
            .bots
            .iter()
            .find(|one| one.bot == bot)
            .expect("the bot")
    }

    /// Each part as (its name, start folder, gone, threads, the recent
    /// threads' numbers), `None` for `프로젝트 없음`.
    type Drawn = (Option<String>, bool, bool, u32, Vec<u64>);

    fn drawn(bot: &DeskBotThreads) -> Vec<Drawn> {
        bot.parts
            .iter()
            .map(|part| {
                (
                    part.project.as_ref().map(|project| project.label.clone()),
                    part.start,
                    part.project.as_ref().is_some_and(|project| project.gone),
                    part.threads,
                    part.recent.iter().map(|thread| thread.number).collect(),
                )
            })
            .collect()
    }

    fn catalog(runtime: &mut Runtime) {
        let at = |id: &str, label: &str| {
            let path = format!("/work/{label}");
            workspace(id, label, &path, vec![checkout(id, id, &path, None)])
        };
        runtime.snapshot.navigator.workspaces =
            vec![at("ws-creator", "creator"), at("ws-app", "hide-app")];
    }

    /// #3553 review round 3, 3: a quiet bot whose threads are all older than
    /// the section's newest rows, which another bot's threads fill, still
    /// lists every project its threads recorded in 개요, each with every
    /// thread counted and its newest threads by when they last moved; the
    /// start folder first, then by threads, then the threads in no project.
    #[test]
    fn a_quiet_bot_s_overview_lists_every_project_its_threads_recorded_past_the_section_s_rows() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        catalog(&mut runtime);
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Creator", "project": "ws-creator"}}),
        )
        .unwrap();
        call(&mut runtime, json!({"bot_create": {"name": "Busy"}})).unwrap();
        let creator = project("ws-creator", "creator");
        let app = project("ws-app", "hide-app");
        // Thread 1 moved last of the quiet bot's; 3, 6 and 9 also worked in
        // hide-app; 12 in no project.
        for number in 1..=11u64 {
            let last_at = if number == 1 { 1_000 } else { number * 10 };
            let mut went = vec![creator.clone()];
            if number % 3 == 0 {
                went.push(app.clone());
            }
            assert_eq!(thread(&mut runtime, "b1", last_at, &went), number);
        }
        thread(&mut runtime, "b1", 120, &[]);
        for at in 0..DESK_THREAD_ROWS as u64 {
            thread(&mut runtime, "b2", 2_000 + at, &[]);
        }
        runtime.compose_desk_threads();

        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        assert!(
            section.rows.iter().all(|row| row.bot == "b2"),
            "the busy bot's threads fill the section's rows"
        );
        let quiet = of(&runtime, "b1");
        assert_eq!(
            drawn(quiet),
            [
                (
                    Some("creator".into()),
                    true,
                    false,
                    11,
                    vec![1, 11, 10, 9, 8, 7, 6, 5, 4, 3]
                ),
                (Some("hide-app".into()), false, false, 3, vec![9, 6, 3]),
                (None, false, false, 1, vec![12]),
            ],
            "the start folder's ten newest of eleven, the rest counted"
        );
        assert_eq!(quiet.parts_more, 0);
        let first = &quiet.parts[0].recent[0];
        assert_eq!(
            (first.title.as_str(), first.replies, first.last_at_unix_ms),
            ("글", 0, 1_000)
        );
        // The busy bot's threads follow the quiet bot's twelve, none in a
        // project: every one counted, its ten newest listed.
        let last = 12 + DESK_THREAD_ROWS as u64;
        assert_eq!(
            drawn(of(&runtime, "b2")),
            [(
                None,
                false,
                false,
                DESK_THREAD_ROWS as u32,
                (last - 9..=last).rev().collect()
            )]
        );
    }

    /// Review round 1 of room-projects-core, O2: a bot whose threads
    /// worked in more projects than [`crate::model::DESK_BOT_PARTS`] keeps
    /// its start folder first and the project its room is filtered to,
    /// though each has the fewest threads and is last by name; the projects
    /// with the fewest threads after the cap's are left out, whatever their
    /// names, and counted in `parts_more`, and `프로젝트 없음` comes last.
    #[test]
    fn a_bot_past_the_parts_cap_keeps_its_start_folder_and_filtered_project_and_counts_the_rest() {
        use crate::model::DESK_BOT_PARTS;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let at = |id: &str, label: &str| {
            let path = format!("/work/{label}");
            workspace(id, label, &path, vec![checkout(id, id, &path, None)])
        };
        runtime.snapshot.navigator.workspaces =
            vec![at("ws-zstart", "zstart"), at("ws-zpicked", "zpicked")];
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Creator", "project": "ws-zstart"}}),
        )
        .unwrap();
        // Project q{n} has n + 1 threads, so the fewest threads are the
        // first names: thread j worked in every q{n} from j on.
        let count = DESK_BOT_PARTS + 2;
        let name = |n: usize| format!("q{n:02}");
        let mut last_at = 0;
        for j in 0..count {
            let went: Vec<ThreadProject> = (j..count)
                .map(|n| project(&format!("ws-q{n}"), &name(n)))
                .collect();
            last_at += 10;
            thread(&mut runtime, "b1", last_at, &went);
        }
        thread(
            &mut runtime,
            "b1",
            last_at + 10,
            &[project("ws-zstart", "zstart")],
        );
        thread(
            &mut runtime,
            "b1",
            last_at + 20,
            &[project("ws-zpicked", "zpicked")],
        );
        thread(&mut runtime, "b1", last_at + 30, &[]);
        event(
            &mut runtime,
            "desk_lane",
            json!({"bot_filter": {"bot": "b1", "filter": {"kind": "project", "id": "ws-zpicked"}}}),
        );

        let bot = of(&runtime, "b1");
        let parts: Vec<(Option<String>, bool, u32)> = bot
            .parts
            .iter()
            .map(|part| {
                (
                    part.project.as_ref().map(|project| project.label.clone()),
                    part.start,
                    part.threads,
                )
            })
            .collect();
        // After the start folder the cap holds 31 by threads: q33 down to
        // q03; q02, q01 and q00 are left out, the filtered one stands.
        let kept = DESK_BOT_PARTS - 1;
        let mut expected = vec![(Some("zstart".to_owned()), true, 1)];
        expected.extend(
            (count - kept..count)
                .rev()
                .map(|n| (Some(name(n)), false, n as u32 + 1)),
        );
        expected.push((Some("zpicked".to_owned()), false, 1));
        expected.push((None, false, 1));
        assert_eq!(parts, expected);
        assert_eq!(bot.parts_more, 3, "q02, q01 and q00 are counted");
    }

    /// #3553 review round 3, 3 and 4: whether a project is gone is the one
    /// judge's (`GoneProjects`) wherever it is drawn. Removed from Hide, a
    /// project reads gone, under the name it was recorded under, on a
    /// thread's row, on its 개요 part and as the bot's start folder in its
    /// settings, once the next publish carries the catalog's move; a
    /// device's project the catalog does not list, its device away, never
    /// does. The room's filter keeps its project's part with no thread.
    #[test]
    fn a_removed_project_reads_gone_wherever_it_is_drawn_and_a_device_s_never() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        catalog(&mut runtime);
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Creator", "project": "ws-creator"}}),
        )
        .unwrap();
        let device = project("remote:mini:project:p", "p");
        let number = thread(
            &mut runtime,
            "b1",
            10,
            &[
                project("ws-creator", "creator"),
                project("ws-app", "app-before"),
                device,
            ],
        );
        runtime.compose_desk_threads();
        runtime.snapshot_delta_payload(0);
        let named = |runtime: &Runtime| -> Vec<(String, bool)> {
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            let row = section
                .rows
                .iter()
                .find(|row| row.number == number)
                .unwrap();
            row.projects
                .iter()
                .map(|project| (project.label.clone(), project.gone))
                .collect()
        };
        assert_eq!(
            named(&runtime),
            [
                ("creator".into(), false),
                ("hide-app".into(), false),
                ("p".into(), false)
            ],
            "a listed project under the catalog's name"
        );

        runtime.snapshot.navigator.workspaces.clear();
        runtime.snapshot_delta_payload(0);
        assert_eq!(
            named(&runtime),
            [
                ("creator".into(), true),
                ("app-before".into(), true),
                ("p".into(), false)
            ]
        );
        assert_eq!(
            drawn(of(&runtime, "b1")),
            [
                (Some("creator".into()), true, true, 1, vec![number]),
                (Some("app-before".into()), false, true, 1, vec![number]),
                (Some("p".into()), false, false, 1, vec![number]),
            ]
        );
        let desk = runtime.snapshot.desk.as_deref().unwrap();
        let bot = desk.bots.iter().find(|bot| bot.id == "b1").unwrap();
        assert!(
            bot.project.as_ref().unwrap().gone,
            "its settings say it too"
        );

        // A room filtered to a project none of its threads worked in keeps
        // that project's part, so its head can lift the filter.
        catalog(&mut runtime);
        runtime.snapshot_delta_payload(0);
        call(&mut runtime, json!({"bot_create": {"name": "Other"}})).unwrap();
        event(
            &mut runtime,
            "desk_lane",
            json!({"bot_filter": {"bot": "b2", "filter": {"kind": "project", "id": "ws-app"}}}),
        );
        assert_eq!(
            drawn(of(&runtime, "b2")),
            [(Some("hide-app".into()), false, false, 0, vec![])]
        );
    }
}
