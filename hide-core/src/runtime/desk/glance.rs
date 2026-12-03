//! 한눈에, the panel at Desk's right while no session is open beside it: the
//! sessions Desk started and the ones the operator opened beside Desk, and
//! the Views they and Desk's own agent opened.
//!
//! The sessions are Desk's store's (`crate::desk::Stored::glance`, the
//! newest [`crate::desk::MAX_GLANCE_SESSIONS`]): a session Desk starts is
//! kept when its pane first shows (`refresh_desk_jobs`), and one the
//! operator opens beside Desk when its thread opens (`open_session_thread`),
//! so every window reads the same list and a restart keeps it.
//!
//! The files are no list of their own: they are read, on every build of the
//! cards, from the Views themselves, a session's by its openers as its `뷰 N`
//! list reads them, and Desk's agent's by the opener its `hide file open`
//! stamps on the View it lands in ([`Runtime::desk_opener`], in
//! `desk_commit_open`); each View's own record says whether it was looked at.

use std::collections::{BTreeMap, HashMap};

use super::super::Runtime;
use super::jobs::{CardIndex, view_output};
use crate::model::{DeskGlanceFile, DeskGlanceSnapshot, DeskJobSnapshot};
use crate::view_feedback::{Opener, SessionScope};
use crate::workspace_control::DESK_CALLER;

/// The Views 한눈에 lists; past it the section counts the rest.
const MAX_GLANCE_FILES: usize = 32;

impl Runtime {
    /// The operator opened `pane`'s session beside Desk: it is one of
    /// 한눈에's, the newest, while its pane has a row, this machine's or a
    /// connected device's; a session read from its record alone (its pane
    /// gone) is never listed, so it takes no place. Whether the store
    /// changed, for a save.
    pub(in crate::runtime) fn desk_glance_opened(&mut self, pane: &str) -> bool {
        self.desk.worker.is_some()
            && self.agent_rows().any(|row| row.pane_id == pane)
            && self.keep_desk_glance(pane, crate::runtime::unix_milliseconds())
    }

    /// Keeps `pane` among 한눈에's sessions as of `at_ms`. A new one that a
    /// full list takes (newer than its oldest) first takes the place of the
    /// oldest kept session that has ended (its state ended, or the last
    /// published 한눈에 no longer shows it: its tab closed and no job of
    /// Desk's), so a session at work or asking the operator goes last
    /// (engineering principle 15); one older than all of a full list is not
    /// taken and moves nothing. A refresh asks this once per Desk session
    /// (`JobMark::glanced`), so one pushed out is not put back. Whether the
    /// store changed.
    pub(in crate::runtime) fn keep_desk_glance(&mut self, pane: &str, at_ms: u64) -> bool {
        use crate::model::{DeskJobActivity, DeskJobState};
        let stored = &mut self.desk.stored;
        let new = !stored.glance.iter().any(|kept| kept.pane_id == pane);
        let taken = stored.glance.len() < crate::desk::MAX_GLANCE_SESSIONS
            || stored
                .glance
                .first()
                .is_some_and(|oldest| oldest.at_ms < at_ms);
        let room = new && taken && {
            let section = self.snapshot.desk_jobs.as_ref();
            let going = |kept: &str| {
                section.is_some_and(|section| {
                    section.glance.sessions.iter().any(|listed| listed == kept)
                        && [&section.jobs, &section.workers, &section.named]
                            .into_iter()
                            .flatten()
                            .find(|card| card.pane_id.as_deref() == Some(kept))
                            .is_some_and(|card| {
                                matches!(card.state, DeskJobState::Queued | DeskJobState::Starting)
                                    || matches!(
                                        card.activity,
                                        Some(DeskJobActivity::Working | DeskJobActivity::Asking)
                                    )
                            })
                })
            };
            stored.glance_room(|kept| !going(kept))
        };
        stored.keep_glance(pane, at_ms) || room
    }

    /// The opener Hide Bot is recorded as on a View the seat of `thread`
    /// opened: the core's node and Hide Bot's own place, which no engine
    /// terminal is, named for that thread's agent.
    pub(in crate::runtime) fn desk_opener(&self, thread: Option<u64>) -> Opener {
        Opener {
            device_id: self.node.as_str().to_owned(),
            terminal_id: DESK_CALLER.to_owned(),
            session: None,
            resume: None,
            resume_path: None,
            // The agent of the thread that opens it, which may not be the
            // box's choice now (D-10, review round 2, O5).
            provider: thread
                .and_then(|thread| self.desk.threads.line(thread))
                .and_then(|line| line.agent)
                .or(self.desk.stored.selection.agent)
                .map_or("desk", hide_desk::AdapterId::as_str)
                .to_owned(),
            name: "Hide Bot".to_owned(),
            profile: None,
            thread,
        }
    }

    /// Whether `opener` is Desk's own agent ([`Self::desk_opener`]).
    pub(in crate::runtime) fn is_desk_opener(&self, opener: &Opener) -> bool {
        opener.device_id == self.node.as_str() && opener.terminal_id == DESK_CALLER
    }

    /// 한눈에's section from the cards one build made (`carded`: the jobs,
    /// the workers and the named), so a session is listed only with its card.
    pub(super) fn desk_glance(
        &self,
        carded: &[&[DeskJobSnapshot]],
        index: &CardIndex<'_>,
    ) -> DeskGlanceSnapshot {
        let has_card = |pane: &str| {
            carded
                .iter()
                .flat_map(|cards| cards.iter())
                .any(|card| card.pane_id.as_deref() == Some(pane))
        };
        let sessions: Vec<String> = self
            .desk
            .stored
            .glance
            .iter()
            .rev()
            .filter(|kept| has_card(&kept.pane_id))
            .map(|kept| kept.pane_id.clone())
            .collect();
        let scopes: Vec<(&str, SessionScope)> = sessions
            .iter()
            .filter_map(|pane| Some((pane.as_str(), self.session_scope_of_pane(pane)?)))
            .collect();
        let mut files: Vec<(u64, Option<u64>, DeskGlanceFile)> = Vec::new();
        for (key, display) in &index.displays {
            // The session that opened it last names its row; another of
            // 한눈에's that opened it before stands in when that one is not.
            let by_desk = display
                .opener
                .as_ref()
                .is_some_and(|opener| self.is_desk_opener(opener));
            let by_session = display
                .opener
                .iter()
                .chain(display.openers.iter().rev())
                .find_map(|opener| {
                    scopes
                        .iter()
                        .find(|(_, scope)| opener.of_session(scope))
                        .map(|(pane, _)| *pane)
                });
            let (pane_id, thread) = match (by_desk, by_session) {
                (true, _) => (
                    None,
                    display.opener.as_ref().and_then(|opener| opener.thread),
                ),
                (false, Some(pane)) => (Some(pane.to_owned()), None),
                (false, None) => continue,
            };
            let card = pane_id.as_deref().and_then(|pane| {
                carded
                    .iter()
                    .flat_map(|cards| cards.iter())
                    .find(|card| card.pane_id.as_deref() == Some(pane))
            });
            // The bot of the thread that opened it, or of the thread that
            // started the session that did (B51).
            let bot = match (thread, pane_id.is_some()) {
                (Some(thread), _) => self.desk_thread_bot(thread),
                (None, true) => card.and_then(|card| card.bot.clone()),
                // Desk's agent opened it before threads were recorded, when
                // Hide was the only bot.
                (None, false) => Some(crate::desk::bots::DEFAULT_BOT.to_owned()),
            };
            // The thread it is listed for: the one whose agent opened it, or
            // the one that started the session that did.
            let owner = thread.or_else(|| card.and_then(|card| card.thread));
            files.push((
                display.opened_stamp,
                owner,
                DeskGlanceFile {
                    output: view_output(key, display),
                    pane_id,
                    thread,
                    bot,
                    opened_at_unix_ms: display.agent_opened_unix_ms,
                },
            ));
        }
        // One file opened by two openers of one thread, as two Views (a
        // session's in its checkout and the bot's on Desk's desk), is one
        // row: its newest opener and time, not looked at while either is not,
        // and the thread whose agent opened it kept for its chips.
        let mut files = one_per_file(files);
        // Not looked at first, then the newest first.
        files.sort_by(|(at, file), (other_at, other)| {
            file.output
                .seen
                .cmp(&other.output.seen)
                .then(other_at.cmp(at))
        });
        // Each bot keeps its own newest, so one busy bot never pushes
        // another's out of its room; the Views no bot's work opened, which no
        // room lists, are kept as one more such group.
        let mut kept: HashMap<Option<String>, usize> = HashMap::new();
        let mut files_more = 0;
        let mut bot_files_more: BTreeMap<String, usize> = BTreeMap::new();
        files.retain(|(_, file)| {
            let count = kept.entry(file.bot.clone()).or_default();
            if *count < MAX_GLANCE_FILES {
                *count += 1;
                return true;
            }
            files_more += 1;
            if let Some(bot) = &file.bot {
                *bot_files_more.entry(bot.clone()).or_default() += 1;
            }
            false
        });
        DeskGlanceSnapshot {
            sessions,
            files: files.into_iter().map(|(_, file)| file).collect(),
            files_more,
            bot_files_more,
        }
    }
}

/// What a View in 개요 is: the file it shows on its device, the page it
/// shows, or, with neither, the View itself.
fn file_identity(file: &DeskGlanceFile) -> (Option<&str>, &str) {
    let output = &file.output;
    let shows = output
        .path
        .as_deref()
        .or(output.url.as_deref())
        .unwrap_or(&output.id);
    (output.device_id.as_deref(), shows)
}

/// Who a View in 개요 is listed for and what it shows: its bot, the thread
/// it belongs to, and the file or page on its device.
type FileKey = (Option<String>, Option<u64>, Option<String>, String);

/// `files`, each with the thread it belongs to, with each file once for each
/// bot and thread: the newest opening of it, unseen while any of its Views
/// is. A file is never merged into another bot's row or the operator's own
/// session's, so it stays in its room, nor into another thread's, so each
/// thread's replies chip line keeps it; a session's opening joins its
/// thread's and keeps the thread whose agent opened it.
fn one_per_file(files: Vec<(u64, Option<u64>, DeskGlanceFile)>) -> Vec<(u64, DeskGlanceFile)> {
    let mut kept: Vec<(u64, DeskGlanceFile)> = Vec::with_capacity(files.len());
    let mut at: HashMap<FileKey, usize> = HashMap::new();
    for (stamp, owner, file) in files {
        let (device, shows) = file_identity(&file);
        let key = (
            file.bot.clone(),
            owner,
            device.map(str::to_owned),
            shows.to_owned(),
        );
        match at.get(&key) {
            Some(&index) => {
                let (kept_stamp, kept_file) = &mut kept[index];
                let seen = kept_file.output.seen && file.output.seen;
                let thread = kept_file.thread.or(file.thread);
                if stamp > *kept_stamp {
                    *kept_stamp = stamp;
                    *kept_file = file;
                }
                kept_file.output.seen = seen;
                kept_file.thread = thread;
            }
            None => {
                at.insert(key, kept.len());
                kept.push((stamp, file));
            }
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::one_per_file;
    use crate::model::{DeskGlanceFile, DeskJobOutput, DeskOutputKind};

    fn view(
        id: &str,
        checkout: &str,
        path: &str,
        seen: bool,
        pane: Option<&str>,
    ) -> DeskGlanceFile {
        DeskGlanceFile {
            output: DeskJobOutput {
                id: id.into(),
                kind: DeskOutputKind::Doc,
                label: "report.md".into(),
                thumb: None,
                seen,
                pr_state: None,
                device_id: Some("this".into()),
                checkout: Some(checkout.into()),
                path: Some(path.into()),
                url: None,
            },
            pane_id: pane.map(str::to_owned),
            thread: None,
            bot: Some("hide".into()),
            opened_at_unix_ms: None,
        }
    }

    // Operator 2026-12-03: a session's View of report.md in its checkout and
    // the bot's View of it on Desk's desk were two rows.
    #[test]
    fn one_file_two_openers_is_one_row_with_its_newest_opener_unseen_while_either_is() {
        let path = "/work/shop-app/agents/runs/issue/report.md";
        let rows = one_per_file(vec![
            (
                3,
                Some(1),
                view("v1", "/work/shop-app", path, false, Some("w1:p2")),
            ),
            (7, Some(1), view("v2", "desk", path, true, None)),
            (
                5,
                Some(1),
                view(
                    "v3",
                    "/work/shop-app",
                    "/work/shop-app/notes.md",
                    true,
                    Some("w1:p2"),
                ),
            ),
        ]);
        assert_eq!(rows.len(), 2, "report.md once, notes.md once");
        let (stamp, report) = &rows[0];
        assert_eq!(*stamp, 7, "the newest opening names the row");
        assert_eq!(report.output.id, "v2");
        assert_eq!(report.pane_id, None);
        assert!(
            !report.output.seen,
            "not looked at while the session's View is not"
        );
    }

    /// Review round 2: a file opened in one bot's thread and later by
    /// another bot or by the operator's own session stays in the first bot's
    /// room, and the bot's openings in two threads stay apart, so each
    /// thread's replies chip line keeps it; a later opening by a session of
    /// that thread joins its row and keeps the thread whose agent opened it.
    #[test]
    fn a_file_stays_in_its_bot_s_room_and_in_each_thread_that_opened_it() {
        let path = "/work/shop-app/report.md";
        // The bot's own opening is its thread's; a session's is no thread's
        // and belongs to the thread that started it.
        let opened = |stamp: u64, id: &str, bot: Option<&str>, owner: Option<u64>, own: bool| {
            let mut file = view(id, "desk", path, true, None);
            file.bot = bot.map(str::to_owned);
            file.thread = owner.filter(|_| own);
            (stamp, owner, file)
        };
        let rows = one_per_file(vec![
            opened(1, "a1", Some("a"), Some(1), true),
            opened(2, "b1", Some("b"), Some(4), true),
            opened(3, "own", None, None, false),
            opened(4, "a2", Some("a"), Some(2), true),
            opened(5, "a-session", Some("a"), Some(1), false),
        ]);
        let listed: Vec<(&str, Option<&str>, Option<u64>)> = rows
            .iter()
            .map(|(_, file)| (file.output.id.as_str(), file.bot.as_deref(), file.thread))
            .collect();
        assert_eq!(
            listed,
            vec![
                ("a-session", Some("a"), Some(1)),
                ("b1", Some("b"), Some(4)),
                ("own", None, None),
                ("a2", Some("a"), Some(2)),
            ]
        );
    }
}
