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
//! Everything here is in memory but the matching, which is this machine's
//! own choice and is saved in its peers folder.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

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
}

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
    app: Option<AppReport>,
    auto_match: bool,
    file: PathBuf,
    asked: HashMap<PeerKey, Standing>,
    /// What each connected machine told of its own updates.
    told: HashMap<PeerKey, (Takes, bool)>,
    /// The version each machine ran when it said it restarts into an
    /// update, until it connects again.
    restarting: HashMap<PeerKey, String>,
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
        }
    }

    /// How this machine's Hide takes an update: a build that is not a
    /// release takes none; an official one updates from another machine
    /// only through an app that is open here and installs with no one at it.
    pub(crate) fn takes(&self) -> Takes {
        if !self.official {
            return Takes::Source;
        }
        match self.app {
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
    /// says how its look ended ([`PeerUpdates::app_reported`]).
    pub(crate) fn asked(&mut self, key: PeerKey) -> Option<Answer> {
        if self.takes() != Takes::Auto {
            self.asked.remove(&key);
            return Some(Answer::not(not_started::MANUAL));
        }
        let ready = self.app.is_some_and(|app| app.phase == AppPhase::Ready);
        let standing = self.asked.entry(key).or_default();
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

    /// This machine's app reported where its updates stand. Answers each
    /// standing ask its report settles, and whether what this machine
    /// tells of its updates changed.
    pub(crate) fn app_reported(&mut self, report: AppReport) -> (Vec<(PeerKey, Answer)>, bool) {
        let before = self.takes();
        self.app = Some(report);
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

    /// `key`'s machine told how its Hide takes an update.
    pub(crate) fn told(&mut self, key: PeerKey, takes: Takes, auto_match: bool) {
        self.told.insert(key, (takes, auto_match));
    }

    /// The connection to `key`'s machine ended: what it told goes with it.
    pub(crate) fn disconnected(&mut self, key: &PeerKey) {
        self.told.remove(key);
    }

    /// `key`'s machine answered this machine's ask, or told of an update
    /// it began to keep itself matched: the row's line, none when nothing
    /// is to be said (a Hide that takes no update from here says so in
    /// what it tells). `version` is the one its hello named.
    pub(crate) fn answered(
        &mut self,
        key: PeerKey,
        started: bool,
        reason: Option<&str>,
        version: Option<&str>,
    ) -> Option<PeerUpdate> {
        if started {
            if let Some(version) = version {
                self.restarting.insert(key, version.to_owned());
            }
            return Some(PeerUpdate::Updating);
        }
        match reason {
            Some(not_started::NONE_NEWER) => Some(PeerUpdate::UpdateNoneNewer),
            Some(not_started::CHECK_FAILED) => Some(PeerUpdate::UpdateCheckFailed),
            Some(not_started::DOWNLOAD_FAILED) => Some(PeerUpdate::UpdateDownloadFailed),
            Some(not_started::MANUAL) => None,
            // A reason of a later build: the update did not happen.
            _ => Some(PeerUpdate::UpdateCheckFailed),
        }
    }

    /// `key`'s machine connected again, its hello naming `version`: an
    /// update it said it restarts into and that left it on the version it
    /// ran did not go in.
    pub(crate) fn connected(&mut self, key: &PeerKey, version: &str) -> Option<PeerUpdate> {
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
        source.app_reported(report(AppPhase::Idle));
        assert_eq!(source.takes(), Takes::Source);
        let (mut official, _dir) = updates(true);
        assert_eq!(official.takes(), Takes::Manual, "no app has said anything");
        let (_, changed) = official.app_reported(report(AppPhase::Idle));
        assert!(changed);
        assert_eq!(official.takes(), Takes::Auto);
        official.app_reported(AppReport {
            phase: AppPhase::Idle,
            unattended: false,
        });
        assert_eq!(
            official.takes(),
            Takes::Manual,
            "a restart that asks a password"
        );
        official.app_reported(report(AppPhase::Off));
        assert_eq!(
            official.takes(),
            Takes::Manual,
            "an app that cannot replace itself"
        );
    }

    #[test]
    fn an_ask_is_answered_by_how_the_apps_look_ends() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Idle));
        let (a, b, c) = (key(1), key(2), key(3));
        assert_eq!(here.asked(a), None, "the ask stands until the app looks");
        assert!(here.here_asked(&a));
        // An idle report before the app's look began settles nothing.
        assert_eq!(here.app_reported(report(AppPhase::Idle)).0, vec![]);
        here.app_reported(report(AppPhase::Checking));
        here.app_reported(report(AppPhase::Downloading));
        assert_eq!(here.asked(b), None);
        let (answers, _) = here.app_reported(report(AppPhase::Ready));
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
        assert_eq!(here.app_reported(report(AppPhase::Ready)).0, vec![]);
    }

    #[test]
    fn a_look_that_finds_nothing_or_fails_answers_not_started_and_the_ask_ends() {
        let (mut here, _dir) = updates(true);
        here.app_reported(report(AppPhase::Idle));
        let a = key(1);
        here.asked(a);
        here.app_reported(report(AppPhase::Checking));
        let (answers, _) = here.app_reported(report(AppPhase::Idle));
        assert_eq!(answers, vec![(a, Answer::not(not_started::NONE_NEWER))]);
        assert!(!here.here_asked(&a));
        here.asked(a);
        let (answers, _) = here.app_reported(report(AppPhase::DownloadFailed));
        assert_eq!(
            answers,
            vec![(a, Answer::not(not_started::DOWNLOAD_FAILED))]
        );
        here.asked(a);
        let (answers, _) = here.app_reported(report(AppPhase::CheckFailed));
        assert_eq!(answers, vec![(a, Answer::not(not_started::CHECK_FAILED))]);
        // An app that stops taking updates answers what stood.
        here.app_reported(report(AppPhase::Idle));
        here.asked(a);
        let (answers, changed) = here.app_reported(report(AppPhase::Off));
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
            there.answered(a, true, None, Some("1.3.2")),
            Some(PeerUpdate::Updating)
        );
        assert_eq!(
            there.connected(&a, "1.3.2"),
            Some(PeerUpdate::UpdateNotInstalled)
        );
        there.answered(a, true, None, Some("1.3.2"));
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
            (not_started::MANUAL, None),
            ("a_later_reason", Some(PeerUpdate::UpdateCheckFailed)),
        ] {
            assert_eq!(
                there.answered(a, false, Some(reason), None),
                line,
                "{reason}"
            );
        }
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
        here.app_reported(report(AppPhase::Idle));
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
