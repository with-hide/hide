//! Updating a paired machine's Hide while the two are connected
//! (with-hide/hide#3786; ADR 0041, The first exchange).
//!
//! Each machine tells a machine that may open it how its Hide takes an
//! update and whether it keeps itself matched (`HelloFrame::Updates`), and
//! follows that machine's ask of an update (`HelloFrame::Update`) on the
//! path an ask between two builds that cannot connect already takes: the
//! asking machine's row here reads `here_asked`, and this machine's own app
//! window, which follows that row (`web/src/updates.ts`, `useAskedUpdate`),
//! looks for the release, downloads it and restarts into it. The app is the
//! authority on its updates: its window reports them here
//! (`pairing_app_update`), and this machine answers the ask from what it
//! reports (`HelloFrame::UpdateAnswer`).
//!
//! The asking machine keeps what the other told and where its ask stands,
//! and its rows say both (`PeerMachine::hide`, `PeerMachine::update`).
//! Its ask ends in a named time, connected or not: an answer within
//! [`ANSWER_BOUND`], and a machine that said it restarts back on another
//! version within [`RESTART_BOUND`]; past either, its row says the update
//! could not be confirmed, which the operator may ask again, and an answer
//! that comes later is not taken.
//! Everything here is in memory but the matching, which is this machine's
//! own choice and is saved in its peers folder.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hide_core::peer_machines::{PeerHide, PeerTakes, PeerUpdate};
use hide_peer::protocol::PeerKey;
use hide_peer::protocol::hello::{Hello, Takes, not_started};
use hide_platform::fs::{Access, atomic};
use serde::Deserialize;

/// Where this machine's app stands on its own updates, as its window
/// reports it: the phase of `UpdateStatus` (`web/src/host.ts`), a failure
/// by its stage.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AppPhase {
    /// The app takes no update where it stands.
    Off,
    Idle,
    Checking,
    Downloading,
    /// Downloaded: the app restarts into it.
    Ready,
    CheckFailed,
    DownloadFailed,
    /// Ready, and its installer failed after a restart began: the update
    /// is still there to install.
    InstallFailed,
}

/// How long this machine waits for the answer to its ask: a look and a
/// download.
pub(crate) const ANSWER_BOUND: Duration = Duration::from_secs(30 * 60);

/// How long a machine that said it restarts into the update has to come
/// back on another version: its app quits, installs and opens again.
pub(crate) const RESTART_BOUND: Duration = Duration::from_secs(10 * 60);

/// What this machine's app said of its updates last.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AppReport {
    pub phase: AppPhase,
    /// Whether a ready update installs with no one at the app: a restart
    /// that asks for the system password (a Linux package) does not.
    pub unattended: bool,
}

/// What this machine answers a machine whose ask stands here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Answer {
    pub started: bool,
    pub reason: Option<&'static str>,
}

impl Answer {
    fn started() -> Self {
        Self {
            started: true,
            reason: None,
        }
    }

    fn not(reason: &'static str) -> Self {
        Self {
            started: false,
            reason: Some(reason),
        }
    }
}

/// One machine's ask of an update, standing here until this machine's app
/// answers it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Standing {
    /// The app began a look since the ask, so an idle app after it found
    /// nothing newer.
    looked: bool,
    /// The app said it restarts into the update, and the asker was told.
    started: bool,
}

pub(crate) struct PeerUpdates {
    /// This build is an official release.
    official: bool,
    /// What this machine's app said last, and the window connection that
    /// said it: the report lives as long as that window does.
    app: Option<(AppReport, u64)>,
    auto_match: bool,
    file: PathBuf,
    asked: HashMap<PeerKey, Standing>,
    /// What each connected machine told of its own updates.
    told: HashMap<PeerKey, (Takes, bool)>,
    /// The version each machine ran when it said it restarts into an
    /// update, until it connects again.
    restarting: HashMap<PeerKey, String>,
    /// When this machine's ask of each machine ends unanswered.
    due: HashMap<PeerKey, Instant>,
    /// The machines whose ask ended unanswered: an answer they send after
    /// it is not taken.
    expired: HashSet<PeerKey>,
}

impl PeerUpdates {
    /// This machine's, with the matching read from `peers_dir`: a file
    /// that is not there, or does not say `on`, is off.
    pub(crate) fn new(official: bool, peers_dir: &Path) -> Self {
        let file = peers_dir.join(AUTO_MATCH_FILE);
        let auto_match = std::fs::read_to_string(&file).is_ok_and(|text| text.trim() == "on");
        Self {
            official,
            app: None,
            auto_match,
            file,
            asked: HashMap::new(),
            told: HashMap::new(),
            restarting: HashMap::new(),
            due: HashMap::new(),
            expired: HashSet::new(),
        }
    }

    fn report(&self) -> Option<AppReport> {
        self.app.map(|(report, _)| report)
    }

    /// How this machine's Hide takes an update: a build that is not a
    /// release takes none; an official one updates from another machine
    /// only through an app that is open here and installs with no one at it.
    pub(crate) fn takes(&self) -> Takes {
        if !self.official {
            return Takes::Source;
        }
        match self.report() {
            Some(AppReport {
                phase,
                unattended: true,
            }) if phase != AppPhase::Off => Takes::Auto,
            _ => Takes::Manual,
        }
    }

    pub(crate) fn auto_match(&self) -> bool {
        self.auto_match
    }

    /// Turns the matching on or off and saves it. Answers whether it
    /// changed; a choice that cannot be saved is not taken.
    pub(crate) fn set_auto_match(&mut self, on: bool) -> io::Result<bool> {
        if on == self.auto_match {
            return Ok(false);
        }
        atomic::write_file(
            &self.file,
            if on { b"on\n" } else { b"off\n" },
            Access::Private,
        )?;
        self.auto_match = on;
        Ok(true)
    }

    /// `key`'s machine asks this one to update, or this machine asks itself
    /// for it because it keeps itself matched. The answer is due now when
    /// this machine's Hide takes no update from another machine, or its app
    /// already holds the update; otherwise the ask stands until the app
    /// says how its look ended ([`PeerUpdates::app_reported`]). An ask made
    /// while the app looks joins that look and takes its end; one made
    /// after an earlier ask's restart, which the app no longer holds ready,
    /// is a new attempt.
    pub(crate) fn asked(&mut self, key: PeerKey) -> Option<Answer> {
        if self.takes() != Takes::Auto {
            self.asked.remove(&key);
            return Some(Answer::not(not_started::MANUAL));
        }
        let phase = self.report().map(|app| app.phase);
        let ready = phase == Some(AppPhase::Ready);
        let looking = matches!(
            phase,
            Some(AppPhase::Checking | AppPhase::Downloading)
        );
        let standing = self.asked.entry(key).or_default();
        if standing.started && !ready {
            *standing = Standing::default();
        }
        standing.looked |= looking;
        if ready && !standing.started {
            standing.started = true;
            return Some(Answer::started());
        }
        None
    }

    /// Whether `key`'s machine's ask stands here: its row reads
    /// `here_asked`, which this machine's app follows.
    pub(crate) fn here_asked(&self, key: &PeerKey) -> bool {
        self.asked.contains_key(key)
    }

    /// This machine's app reported where its updates stand, through the
    /// window connection `window`. Answers each standing ask its report
    /// settles, and whether what this machine tells of its updates changed.
    /// A failed install answers only the asks it was started for: a later
    /// ask waits for the next restart it causes.
    pub(crate) fn app_reported(
        &mut self,
        report: AppReport,
        window: u64,
    ) -> (Vec<(PeerKey, Answer)>, bool) {
        let before = self.takes();
        self.app = Some((report, window));
        let changed = before != self.takes();
        let mut answers = Vec::new();
        let takes = self.takes();
        self.asked.retain(|key, standing| {
            let answer = match report.phase {
                _ if takes != Takes::Auto => Some(Answer::not(not_started::MANUAL)),
                AppPhase::Ready if !standing.started => {
                    standing.started = true;
                    answers.push((*key, Answer::started()));
                    return true;
                }
                AppPhase::Checking | AppPhase::Downloading => {
                    standing.looked = true;
                    None
                }
                AppPhase::Idle if standing.looked => Some(Answer::not(not_started::NONE_NEWER)),
                AppPhase::CheckFailed => Some(Answer::not(not_started::CHECK_FAILED)),
                AppPhase::DownloadFailed => Some(Answer::not(not_started::DOWNLOAD_FAILED)),
                AppPhase::InstallFailed if standing.started => {
                    Some(Answer::not(not_started::INSTALL_FAILED))
                }
                _ => None,
            };
            match answer {
                Some(answer) => {
                    answers.push((*key, answer));
                    false
                }
                None => true,
            }
        });
        (answers, changed)
    }

    /// The window connection `window` closed. When it was the one whose
    /// report this machine holds, no app here updates from another machine
    /// any more: each ask its app had not begun is answered `manual`, and
    /// an ask it said it restarts for ends here unanswered, since a window
    /// that closes then is the app quitting to install, which the asker
    /// reads from the version this machine comes back with. Answers what
    /// it answers and whether what this machine tells changed; a window
    /// that was not the reporter changes nothing.
    pub(crate) fn window_closed(&mut self, window: u64) -> Option<(Vec<(PeerKey, Answer)>, bool)> {
        if self.app.is_none_or(|(_, reporter)| reporter != window) {
            return None;
        }
        let before = self.takes();
        self.app = None;
        let changed = before != self.takes();
        let mut answers = Vec::new();
        for (key, standing) in self.asked.drain() {
            if !standing.started {
                answers.push((key, Answer::not(not_started::MANUAL)));
            }
        }
        Some((answers, changed))
    }

    /// `key`'s machine told how its Hide takes an update.
    pub(crate) fn told(&mut self, key: PeerKey, takes: Takes, auto_match: bool) {
        self.told.insert(key, (takes, auto_match));
    }

    /// The connection to `key`'s machine ended: what it told goes with it.
    /// An ask of it keeps its time: a machine that never comes back ends it
    /// too.
    pub(crate) fn disconnected(&mut self, key: &PeerKey) {
        self.told.remove(key);
    }

    /// This machine asked `key`'s machine to update, at `now`, on a
    /// connection that lives.
    pub(crate) fn asking(&mut self, key: PeerKey, now: Instant) {
        self.expired.remove(&key);
        self.due.insert(key, now + ANSWER_BOUND);
    }

    /// When the next of this machine's asks ends unanswered.
    pub(crate) fn next_due(&self) -> Option<Instant> {
        self.due.values().min().copied()
    }

    /// The machines whose ask ended unanswered by `now`: each one's row
    /// says the update could not be confirmed. Said once.
    pub(crate) fn overdue(&mut self, now: Instant) -> Vec<PeerKey> {
        let over: Vec<PeerKey> = self
            .due
            .iter()
            .filter(|(_, due)| **due <= now)
            .map(|(key, _)| *key)
            .collect();
        for key in &over {
            self.due.remove(key);
            self.restarting.remove(key);
            self.expired.insert(*key);
        }
        over
    }

    /// Whether an answer `key`'s machine sends now comes after its ask
    /// ended unanswered, and is not taken. Said once: what it sends next
    /// is read.
    pub(crate) fn late(&mut self, key: &PeerKey) -> bool {
        self.expired.remove(key)
    }

    /// `key`'s machine answered this machine's ask, or told of an update
    /// it began to keep itself matched: the row's line, none when nothing
    /// is to be said (a Hide that takes no update from here says so in
    /// what it tells). `version` is the one its hello named, `now` when
    /// the answer came. An answer that the update did not start ends the
    /// ask: nothing is left for a later connection to read.
    pub(crate) fn answered(
        &mut self,
        key: PeerKey,
        started: bool,
        reason: Option<&str>,
        version: Option<&str>,
        now: Instant,
    ) -> Option<PeerUpdate> {
        if started {
            if let Some(version) = version {
                self.restarting.insert(key, version.to_owned());
            }
            self.due.insert(key, now + RESTART_BOUND);
            return Some(PeerUpdate::Updating);
        }
        self.restarting.remove(&key);
        self.due.remove(&key);
        match reason {
            Some(not_started::NONE_NEWER) => Some(PeerUpdate::UpdateNoneNewer),
            Some(not_started::CHECK_FAILED) => Some(PeerUpdate::UpdateCheckFailed),
            Some(not_started::DOWNLOAD_FAILED) => Some(PeerUpdate::UpdateDownloadFailed),
            Some(not_started::INSTALL_FAILED) => Some(PeerUpdate::UpdateInstallFailed),
            Some(not_started::MANUAL) => None,
            // A reason of a later build: the update did not happen.
            _ => Some(PeerUpdate::UpdateCheckFailed),
        }
    }

    /// `key`'s machine connected again, its hello naming `version`: an
    /// update it said it restarts into and that left it on the version it
    /// ran did not go in. Any ask of it ends: its row starts again.
    pub(crate) fn connected(&mut self, key: &PeerKey, version: &str) -> Option<PeerUpdate> {
        self.due.remove(key);
        self.expired.remove(key);
        (self.restarting.remove(key).as_deref() == Some(version))
            .then_some(PeerUpdate::UpdateNotInstalled)
    }

    /// What `key`'s machine's row says of its Hide, from the hello of the
    /// connection to it (`theirs`) and what it told; `ours` is this
    /// build's version. A machine that tells nothing is taken from its
    /// hello: a build that is not a release sends its contract's hash
    /// there, and an official one that tells nothing updates only by a
    /// person at it.
    pub(crate) fn hide_of(&self, key: &PeerKey, theirs: &Hello, ours: &str) -> PeerHide {
        let told = self.told.get(key).copied();
        let (takes, auto_match) = told.unwrap_or((
            if theirs.contract.is_some() {
                Takes::Source
            } else {
                Takes::Manual
            },
            false,
        ));
        PeerHide {
            version: theirs.build.clone(),
            older: crate::build_order::older_release(ours, &theirs.build),
            takes: match takes {
                Takes::Auto => PeerTakes::Auto,
                Takes::Manual => PeerTakes::Manual,
                Takes::Source => PeerTakes::Source,
            },
            auto_match,
            tells: told.is_some(),
        }
    }

    /// Whether this machine updates itself for a machine that opens it
    /// (`opens_here`) and runs `theirs`: it keeps itself matched, its Hide
    /// takes an update with no one at it, and `theirs` is a newer release
    /// than `ours`. An ask already standing is not made again.
    pub(crate) fn matches(
        &self,
        key: &PeerKey,
        opens_here: bool,
        theirs: &str,
        ours: &str,
    ) -> bool {
        self.auto_match
            && opens_here
            && self.takes() == Takes::Auto
            && !self.asked.contains_key(key)
            && crate::build_order::older_release(theirs, ours)
    }

    /// Keeps only what belongs to a machine among `paired`.
    pub(crate) fn keep(&mut self, paired: &HashSet<PeerKey>) {
        self.asked.retain(|key, _| paired.contains(key));
        self.told.retain(|key, _| paired.contains(key));
        self.restarting.retain(|key, _| paired.contains(key));
        self.due.retain(|key, _| paired.contains(key));
        self.expired.retain(|key| paired.contains(key));
    }
}

/// The file in the peers folder that says whether this machine keeps
/// itself matched: `on` or `off`.
const AUTO_MATCH_FILE: &str = "auto-match";

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> PeerKey {
        PeerKey::from_bytes([byte; 32])
    }

    fn updates(official: bool) -> (PeerUpdates, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (PeerUpdates::new(official, dir.path()), dir)
    }

    /// The window connection whose report each test holds.
    const WINDOW: u64 = 7;

    fn report(phase: AppPhase) -> AppReport {
        AppReport {
            phase,
            unattended: true,
        }
    }

    #[test]
    fn only_an_official_build_whose_open_app_installs_unattended_takes_an_update_from_another_machine()
     {
        let (mut source, _dir) = updates(false);
        source.app_reported(report(AppPhase::Idle), WINDOW);
        assert_eq!(source.takes(), Takes::Source);
        let (mut official, _dir) = updates(true);
        assert_eq!(official.takes(), Takes::Manual, "no app has said anything");
        let (_, changed) = official.app_reported(report(AppPhase::Idle), WINDOW);
        assert!(changed);
        assert_eq!(official.takes(), Takes::Auto);
        official.app_reported(
            AppReport {
                phase: AppPhase::Idle,
                unattended: false,
            },
            WINDOW,
        );
        assert_eq!(
            official.takes(),
            Takes::Manual,
            "a restart that asks a password"
        );
        official.app_reported(report(AppPhase::Off), WINDOW);
        assert_eq!(
            official.takes(),
            Takes::Manual,
            "an app that cannot replace itself"
        );
    }

    #[test]
    fn an_ask_is_answered_by_how_the_apps_look_ends() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Idle), WINDOW);
        let (a, b, c) = (key(1), key(2), key(3));
        assert_eq!(here.asked(a), None, "the ask stands until the app looks");
        assert!(here.here_asked(&a));
        // An idle report before the app's look began settles nothing.
        assert_eq!(here.app_reported(report(AppPhase::Idle), WINDOW).0, vec![]);
        here.app_reported(report(AppPhase::Checking), WINDOW);
        here.app_reported(report(AppPhase::Downloading), WINDOW);
        assert_eq!(here.asked(b), None);
        let (answers, _) = here.app_reported(report(AppPhase::Ready), WINDOW);
        let answered: HashSet<PeerKey> = answers.iter().map(|(key, _)| *key).collect();
        assert_eq!(answered, HashSet::from([a, b]));
        assert!(
            answers
                .iter()
                .all(|(_, answer)| *answer == Answer::started())
        );
        // The asks stand while the app restarts into the update, and a
        // later ask is answered at once.
        assert!(here.here_asked(&a));
        assert_eq!(here.asked(c), Some(Answer::started()));
        assert_eq!(here.app_reported(report(AppPhase::Ready), WINDOW).0, vec![]);
    }

    #[test]
    fn a_look_that_finds_nothing_or_fails_answers_not_started_and_the_ask_ends() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Idle), WINDOW);
        let a = key(1);
        here.asked(a);
        here.app_reported(report(AppPhase::Checking), WINDOW);
        let (answers, _) = here.app_reported(report(AppPhase::Idle), WINDOW);
        assert_eq!(answers, vec![(a, Answer::not(not_started::NONE_NEWER))]);
        assert!(!here.here_asked(&a));
        here.asked(a);
        let (answers, _) = here.app_reported(report(AppPhase::DownloadFailed), WINDOW);
        assert_eq!(
            answers,
            vec![(a, Answer::not(not_started::DOWNLOAD_FAILED))]
        );
        here.asked(a);
        let (answers, _) = here.app_reported(report(AppPhase::CheckFailed), WINDOW);
        assert_eq!(answers, vec![(a, Answer::not(not_started::CHECK_FAILED))]);
        // An app that stops taking updates answers what stood.
        here.app_reported(report(AppPhase::Idle), WINDOW);
        here.asked(a);
        let (answers, changed) = here.app_reported(report(AppPhase::Off), WINDOW);
        assert!(changed);
        assert_eq!(answers, vec![(a, Answer::not(not_started::MANUAL))]);
    }

    #[test]
    fn a_hide_that_takes_no_update_from_another_machine_answers_at_once() {
        let (mut source, _dir) = updates(false);
        assert_eq!(source.asked(key(1)), Some(Answer::not(not_started::MANUAL)));
        assert!(!source.here_asked(&key(1)));
        let (mut closed, _dir) = updates(true);
        assert_eq!(
            closed.asked(key(1)),
            Some(Answer::not(not_started::MANUAL)),
            "no app is open to update"
        );
    }

    #[test]
    fn the_asking_side_reads_the_answer_and_a_restart_that_came_back_on_the_same_version() {
        let (mut there, _dir) = updates(true);
        let a = key(1);
        assert_eq!(
            there.answered(a, true, None, Some("1.3.2"), Instant::now()),
            Some(PeerUpdate::Updating)
        );
        assert_eq!(
            there.connected(&a, "1.3.2"),
            Some(PeerUpdate::UpdateNotInstalled)
        );
        there.answered(a, true, None, Some("1.3.2"), Instant::now());
        assert_eq!(there.connected(&a, "1.4.1"), None);
        assert_eq!(there.connected(&a, "1.3.2"), None, "said once");
        for (reason, line) in [
            (not_started::NONE_NEWER, Some(PeerUpdate::UpdateNoneNewer)),
            (
                not_started::CHECK_FAILED,
                Some(PeerUpdate::UpdateCheckFailed),
            ),
            (
                not_started::DOWNLOAD_FAILED,
                Some(PeerUpdate::UpdateDownloadFailed),
            ),
            (
                not_started::INSTALL_FAILED,
                Some(PeerUpdate::UpdateInstallFailed),
            ),
            (not_started::MANUAL, None),
            ("a_later_reason", Some(PeerUpdate::UpdateCheckFailed)),
        ] {
            assert_eq!(
                there.answered(a, false, Some(reason), None, Instant::now()),
                line,
                "{reason}"
            );
        }
    }

    #[test]
    fn an_ask_made_while_the_app_looks_takes_that_looks_end() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Checking), WINDOW);
        let a = key(1);
        assert_eq!(here.asked(a), None);
        let (answers, _) = here.app_reported(report(AppPhase::Idle), WINDOW);
        assert_eq!(answers, vec![(a, Answer::not(not_started::NONE_NEWER))]);
        here.app_reported(report(AppPhase::Downloading), WINDOW);
        here.asked(a);
        let (answers, _) = here.app_reported(report(AppPhase::Idle), WINDOW);
        assert_eq!(answers, vec![(a, Answer::not(not_started::NONE_NEWER))]);
    }

    #[test]
    fn a_failed_install_answers_the_asks_it_was_started_for_and_a_new_ask_restarts_it() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Ready), WINDOW);
        let a = key(1);
        assert_eq!(here.asked(a), Some(Answer::started()));
        let (answers, changed) = here.app_reported(report(AppPhase::InstallFailed), WINDOW);
        assert!(!changed, "it still takes an update");
        assert_eq!(
            answers,
            vec![(a, Answer::not(not_started::INSTALL_FAILED))]
        );
        assert!(!here.here_asked(&a), "the ask ended");
        // Asked again: the failure is the last attempt's, not this one's.
        assert_eq!(here.asked(a), None);
        assert_eq!(
            here.app_reported(report(AppPhase::InstallFailed), WINDOW).0,
            vec![]
        );
        assert!(here.here_asked(&a));
        // The app's restart for it clears the failure and reads ready.
        let (answers, _) = here.app_reported(report(AppPhase::Ready), WINDOW);
        assert_eq!(answers, vec![(a, Answer::started())]);
        let (answers, _) = here.app_reported(report(AppPhase::InstallFailed), WINDOW);
        assert_eq!(
            answers,
            vec![(a, Answer::not(not_started::INSTALL_FAILED))]
        );
    }

    #[test]
    fn an_ask_after_a_restart_the_app_no_longer_holds_is_a_new_attempt() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Ready), WINDOW);
        let a = key(1);
        assert_eq!(here.asked(a), Some(Answer::started()));
        assert_eq!(here.asked(a), None, "the restart under way is not said again");
        here.app_reported(report(AppPhase::Idle), WINDOW);
        assert_eq!(here.asked(a), None);
        here.app_reported(report(AppPhase::Checking), WINDOW);
        let (answers, _) = here.app_reported(report(AppPhase::Idle), WINDOW);
        assert_eq!(answers, vec![(a, Answer::not(not_started::NONE_NEWER))]);
    }

    #[test]
    fn the_report_lives_as_long_as_the_window_that_made_it() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Idle), 1);
        // A later window reports: the earlier one closing changes nothing.
        here.app_reported(report(AppPhase::Checking), 2);
        let (a, b) = (key(1), key(2));
        here.asked(a);
        assert_eq!(here.window_closed(1), None);
        assert_eq!(here.takes(), Takes::Auto);
        here.app_reported(report(AppPhase::Ready), 2);
        assert_eq!(here.asked(b), Some(Answer::started()));
        let c = key(3);
        here.app_reported(report(AppPhase::Downloading), 2);
        here.asked(c);
        let (answers, changed) = here.window_closed(2).expect("the reporter");
        assert!(changed);
        assert_eq!(here.takes(), Takes::Manual);
        assert_eq!(answers, vec![(c, Answer::not(not_started::MANUAL))]);
        assert!(
            ![a, b, c].iter().any(|key| here.here_asked(key)),
            "a started ask ends here too; its asker reads the version this machine comes back with"
        );
        assert_eq!(here.window_closed(2), None, "said once");
    }

    #[test]
    fn an_ask_ends_in_a_named_time_connected_or_not_and_a_later_answer_is_not_taken() {
        let (mut there, _dir) = updates(true);
        let (a, b, c) = (key(1), key(2), key(3));
        let start = Instant::now();
        assert_eq!(there.next_due(), None);
        there.asking(a, start);
        there.asking(b, start);
        assert_eq!(there.next_due(), Some(start + ANSWER_BOUND));
        assert_eq!(
            there.overdue(start + ANSWER_BOUND - Duration::from_secs(1)),
            vec![]
        );
        // Answered started: the restart has its own, shorter, time, which
        // runs on while the machine is away and never comes back.
        let answered = start + Duration::from_secs(60);
        there.answered(a, true, None, Some("1.3.2"), answered);
        there.disconnected(&a);
        assert_eq!(there.next_due(), Some(answered + RESTART_BOUND));
        assert_eq!(there.overdue(answered + RESTART_BOUND), vec![a]);
        assert_eq!(
            there.connected(&a, "1.3.2"),
            None,
            "an ask that ended is not read again"
        );
        // A machine away past its answer's time ends the same way, and its
        // answer after that is not taken, once.
        there.disconnected(&b);
        assert_eq!(there.overdue(start + ANSWER_BOUND), vec![b]);
        assert!(there.late(&b));
        assert!(!there.late(&b), "what it sends next is read");
        // Back just before its time: its version settles it.
        there.asking(c, start);
        there.answered(c, true, None, Some("1.3.2"), start);
        there.disconnected(&c);
        assert_eq!(
            there.connected(&c, "1.3.2"),
            Some(PeerUpdate::UpdateNotInstalled)
        );
        assert_eq!(there.overdue(start + RESTART_BOUND), vec![]);
        assert!(!there.late(&c));
        // An answer that the update did not start ends the clock and the restart.
        there.asking(a, start);
        there.answered(a, true, None, Some("1.3.2"), start);
        there.answered(a, false, Some(not_started::MANUAL), None, start);
        assert_eq!(there.next_due(), None);
        assert_eq!(there.connected(&a, "1.3.2"), None);
    }

    #[test]
    fn a_machine_is_read_from_what_it_told_else_from_its_hello() {
        let (mut there, _dir) = updates(true);
        let a = key(1);
        let release = Hello::ours("1.3.2", "device", true);
        let source = Hello::ours("1.3.2-main.abc", "device", false);
        let read = there.hide_of(&a, &release, "1.4.1");
        assert_eq!(
            read,
            PeerHide {
                version: "1.3.2".to_owned(),
                older: true,
                takes: PeerTakes::Manual,
                auto_match: false,
                tells: false,
            }
        );
        assert_eq!(there.hide_of(&a, &source, "1.4.1").takes, PeerTakes::Source);
        assert!(!there.hide_of(&a, &release, "1.3.2").older);
        there.told(a, Takes::Auto, true);
        let read = there.hide_of(&a, &release, "1.4.1");
        assert_eq!(
            (read.takes, read.auto_match, read.tells),
            (PeerTakes::Auto, true, true)
        );
        there.disconnected(&a);
        assert_eq!(
            there.hide_of(&a, &release, "1.4.1").takes,
            PeerTakes::Manual
        );
    }

    #[test]
    fn matching_is_saved_and_asks_only_for_a_newer_machine_that_opens_this_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut here = PeerUpdates::new(true, dir.path());
        here.app_reported(report(AppPhase::Idle), WINDOW);
        let a = key(1);
        assert!(!here.matches(&a, true, "1.4.1", "1.3.2"), "off at first");
        assert!(here.set_auto_match(true).unwrap());
        assert!(!here.set_auto_match(true).unwrap(), "no change");
        assert!(PeerUpdates::new(true, dir.path()).auto_match(), "saved");
        assert!(here.matches(&a, true, "1.4.1", "1.3.2"));
        assert!(
            !here.matches(&a, false, "1.4.1", "1.3.2"),
            "a machine it opens"
        );
        assert!(
            !here.matches(&a, true, "1.3.2", "1.3.2"),
            "the same release"
        );
        assert!(!here.matches(&a, true, "1.3.1", "1.3.2"), "an older one");
        here.asked(a);
        assert!(!here.matches(&a, true, "1.4.1", "1.3.2"), "asked already");
        here.set_auto_match(false).unwrap();
        assert!(!PeerUpdates::new(true, dir.path()).auto_match());
    }
}
