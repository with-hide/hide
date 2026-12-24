//! `~/.hide/kit/installed.json`: which parts the kit has put on this machine.
//!
//! It is the only thing that tells "the operator took it away" from "never
//! installed" (D-26). A part enters it the first time the kit finds it in
//! place and leaves it only when the machine is removed from Hide.
//!
//! An account can hold more than one Hide installation (a desktop app and a
//! device helper another machine's Hide put there), each with its own kit:
//! what one installation put on the machine, its `hide` command and its hook
//! route are kept apart by installation ([`InstallRecord`]), so neither reads
//! the other's as its own (docs/agent-hooks.md, More than one Hide on an
//! account). The operator's agent choices and the retirements stay the
//! account's.
//!
//! What an installation put in an agent's account is kept by target
//! (docs/agent-hooks.md, Profile accounts): the pieces in each agent's
//! default account stay in `installed`, where every earlier build reads and
//! writes them, and the built-in default profile refers to them for good, so
//! no profile's going ever takes them out. Each other account a profile runs
//! in is a [`TargetRecord`] in `targets`, keyed by the agent and the account's
//! own folder as the file system names it, with the pieces put there and the
//! profiles that refer to it: two profiles of one folder share one target,
//! and its pieces come out only when the last of them goes. A record from
//! before profiles has no `targets` and reads as the default target alone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hide_agent_adapter::{AccountRef, ProfileId};
use serde::{Deserialize, Serialize};

use crate::ComponentId;

/// The key prefix of an added agent's choice in [`Record::agents`]: no
/// adapter id has a `:`, so the two never meet.
const ADDED_PREFIX: &str = "added:";

const FORMAT: u32 = 1;

/// What one installation's kit put on the machine.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
struct InstallRecord {
    #[serde(default)]
    installed: BTreeSet<String>,
    /// The last command destination this kit actually observed installed.
    /// This proves ownership even after an old package has been deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cli_destination: Option<PathBuf>,
    /// The daemon that owns this installation's hook route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    state_route: Option<PathBuf>,
    /// Each profile account this installation put pieces in, by its key
    /// (`crate::targets::key`). A build that does not know the field
    /// ignores it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    targets: BTreeMap<String, TargetRecord>,
}

/// One account a profile runs in that is not its agent's default account:
/// what the kit put there, and which profiles refer to it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct TargetRecord {
    /// The agent's adapter id.
    pub(crate) agent: String,
    /// The account as the file system names it (a folder with every link
    /// resolved, or omp's name), which reaches the folder the pieces went
    /// into once no profile names it, whatever a link it was spelled
    /// through leads to by then.
    pub(crate) account: AccountRef,
    /// The pieces put there, by the codes `installed` uses.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) pieces: BTreeSet<String>,
    /// The skills folder Hide's stubs went into, as the file system names
    /// it: another installation's target holding the same folder keeps the
    /// stubs when this one goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) skill_root: Option<PathBuf>,
    /// The profiles that run in it. A target with none is one whose pieces
    /// could not all be taken out yet.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) refs: BTreeSet<ProfileId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Record {
    format: u32,
    /// The desktop app's part, where every build before installations were
    /// kept apart read and wrote the account's: an installation with no
    /// entry in `installs` yet starts from it.
    #[serde(flatten)]
    app: InstallRecord,
    /// The operator's explicit choice per agent (issue #517), by adapter id:
    /// `true` switched on, `false` switched off. An agent with no entry has
    /// made no choice and is on only when its adapter says it is by default.
    /// An agent a definition file adds is kept under its own key,
    /// `added:<id>` ([`ADDED_PREFIX`]), only while switched off, and is on
    /// with no entry (mission-164): a retired adapter's id is free for an
    /// operator's file, and retiring it forgets the adapter's choice alone.
    /// A build that does not know the field ignores it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    agents: BTreeMap<String, bool>,
    /// The machine's first-run agent choice has not been answered: the hold
    /// wrote the record and no explicit agent choice has come since. Held
    /// here, with the choices it governs, so one file says both whether the
    /// operator was asked and what they answered. A record without the field
    /// is one that predates the choice, so it was never held.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    awaiting_choice: bool,
    /// Every other installation's part of the record, by its name
    /// (`hide_agent_hooks::route::install_of_root`); written, empty or not,
    /// by every build that keeps installations apart, so a record without it
    /// is an earlier build's, whose part was the account's. A build that does
    /// not know the field ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    installs: Option<BTreeMap<String, InstallRecord>>,
    /// Written by every build that tells an installation when it takes that
    /// installation's hook entries over ([`taking_over`]), so an entry that
    /// is missing beside another Hide's is the operator's removal. A record
    /// without it was last written by a build that took entries without a
    /// word, whose takeovers therefore read as taken and are put back
    /// (`crate::kept`, with-hide/hide#2741). A build that does not know the
    /// field ignores it, and drops it when it writes the record.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    takeovers_told: bool,
    /// The installation this record was loaded for. Never written.
    #[serde(skip)]
    install: String,
    /// There was no record file when this one was loaded: the machine has
    /// never had the kit applied. Never written.
    #[serde(skip)]
    fresh: bool,
}

impl Record {
    /// The part of the record that is the loaded installation's.
    fn mine(&self) -> Option<&InstallRecord> {
        if is_app(&self.install) {
            return Some(&self.app);
        }
        self.installs.as_ref()?.get(&self.install)
    }

    fn mine_mut(&mut self) -> &mut InstallRecord {
        if is_app(&self.install) {
            return &mut self.app;
        }
        self.installs
            .get_or_insert_default()
            .entry(self.install.clone())
            .or_default()
    }

    pub(crate) fn state_route(&self) -> Option<&Path> {
        self.mine()?.state_route.as_deref()
    }

    pub(crate) fn remember_state_route(&mut self, route: PathBuf) -> bool {
        if self.state_route() == Some(route.as_path()) {
            return false;
        }
        self.mine_mut().state_route = Some(route);
        true
    }

    pub(crate) fn contains(&self, id: ComponentId) -> bool {
        self.contains_piece(id.code())
    }

    pub(crate) fn insert(&mut self, id: ComponentId) {
        self.mine_mut().installed.insert(id.code().to_owned());
    }

    /// Whether the kit has put the piece with this code on the machine
    /// (`hook:<agent>`, `skill:<folder>`); the same set that holds the parts.
    pub(crate) fn contains_piece(&self, code: &str) -> bool {
        self.mine()
            .is_some_and(|mine| mine.installed.contains(code))
    }

    pub(crate) fn insert_piece(&mut self, code: &str) -> bool {
        self.mine_mut().installed.insert(code.to_owned())
    }

    /// Forgets a piece, and with it the hook entries learned for it.
    pub(crate) fn forget_piece(&mut self, code: &str) -> bool {
        self.mine_mut().installed.remove(code)
    }

    /// Whether every build that wrote this record tells an installation of
    /// a takeover of its entries ([`Record::takeovers_told`]'s field).
    pub(crate) fn takeovers_told(&self) -> bool {
        self.takeovers_told
    }

    /// Whether the machine has never had the kit applied.
    pub(crate) fn is_fresh(&self) -> bool {
        self.fresh
    }

    /// Whether the machine still waits for the operator's first agent choice.
    pub(crate) fn awaiting_choice(&self) -> bool {
        self.awaiting_choice
    }

    /// Marks the first-run choice as asked and unanswered; true when it changed.
    pub(crate) fn await_choice(&mut self) -> bool {
        !std::mem::replace(&mut self.awaiting_choice, true)
    }

    /// Marks it answered; true when it changed.
    pub(crate) fn answer_choice(&mut self) -> bool {
        std::mem::replace(&mut self.awaiting_choice, false)
    }

    pub(crate) fn agent_choice(&self, id: &str) -> Option<bool> {
        self.agents.get(id).copied()
    }

    /// Records the operator's choice; true when it changed the record.
    pub(crate) fn set_agent_choice(&mut self, id: &str, on: bool) -> bool {
        self.agents.insert(id.to_owned(), on) != Some(on)
    }

    /// The agents definition files add that the operator switched off, by
    /// their ids (mission-164).
    pub(crate) fn added_off(&self) -> Vec<String> {
        self.agents
            .iter()
            .filter(|(_, on)| !**on)
            .filter_map(|(key, _)| key.strip_prefix(ADDED_PREFIX).map(str::to_owned))
            .collect()
    }

    /// Records an added agent `id` switched off, or forgets it switched on;
    /// true when the record changed.
    pub(crate) fn set_added_off(&mut self, id: &str, off: bool) -> bool {
        let key = format!("{ADDED_PREFIX}{id}");
        if off {
            self.agents.insert(key, false) != Some(false)
        } else {
            self.agents.remove(&key).is_some()
        }
    }

    /// Drops the choice recorded for an agent Hide no longer knows; true when
    /// there was one.
    pub(crate) fn forget_agent_choice(&mut self, id: &str) -> bool {
        self.agents.remove(id).is_some()
    }

    pub(crate) fn owns_cli(&self, destination: &Path) -> bool {
        let known = self.mine().and_then(|mine| mine.cli_destination.as_deref());
        known.is_some_and(|known| {
            known == destination
                || match (
                    hide_platform::path::to_wire(known),
                    hide_platform::path::to_wire(destination),
                ) {
                    (Ok(known), Ok(destination)) => known == destination,
                    _ => false,
                }
        })
    }

    /// Where this installation's `hide` command led when its kit last saw it.
    pub(crate) fn cli_destination(&self) -> Option<&Path> {
        self.mine()?.cli_destination.as_deref()
    }

    /// The profile accounts this installation put pieces in, by key.
    pub(crate) fn targets(&self) -> &BTreeMap<String, TargetRecord> {
        static NONE: BTreeMap<String, TargetRecord> = BTreeMap::new();
        self.mine().map_or(&NONE, |mine| &mine.targets)
    }

    /// The profile account `key`, made with `make` the first time.
    pub(crate) fn target_mut(
        &mut self,
        key: &str,
        make: impl FnOnce() -> TargetRecord,
    ) -> &mut TargetRecord {
        self.mine_mut()
            .targets
            .entry(key.to_owned())
            .or_insert_with(make)
    }

    /// Whether another installation on the account keeps Hide's skill stubs
    /// in a folder (`TargetRecord::skill_root`) that holds the real place
    /// `path`, so this one's going leaves it.
    /// Whether another installation of Hide on the account has put
    /// anything on it, so what the account shares (the store) is still in
    /// use when this one goes.
    pub(crate) fn others_installed(&self) -> bool {
        let app_is_other = !is_app(&self.install) && self.app != InstallRecord::default();
        app_is_other
            || self.installs.iter().flatten().any(|(install, part)| {
                *install != self.install && !is_app(install) && *part != InstallRecord::default()
            })
    }

    pub(crate) fn skill_kept_elsewhere(&self, path: &Path) -> bool {
        let others = std::iter::once((hide_agent_hooks::route::APP_INSTALL, &self.app))
            .chain(
                self.installs
                    .iter()
                    .flatten()
                    .map(|(install, part)| (install.as_str(), part)),
            )
            .filter(|(install, _)| {
                !(is_app(install) && is_app(&self.install)) && *install != self.install
            });
        others
            .flat_map(|(_, part)| part.targets.values())
            .any(|target| {
                target
                    .skill_root
                    .as_deref()
                    .is_some_and(|root| path.starts_with(root))
                    && target
                        .pieces
                        .iter()
                        .any(|piece| piece.starts_with("skill:"))
            })
    }

    /// Forgets the profile account `key`; true when it was recorded.
    pub(crate) fn forget_target(&mut self, key: &str) -> bool {
        self.mine_mut().targets.remove(key).is_some()
    }

    /// Forgets the piece `code` that the installation `install` put in an
    /// agent's account, its default account or the profile account `target`,
    /// because this installation's write takes that installation's entries
    /// over ([`hide_agent_hooks::Taken`]): they are then gone by Hide's hand,
    /// not the operator's, and that installation's next pass puts its own
    /// back rather than reading them as removed (D-26, with-hide/hide#3233).
    fn forget_taken(&mut self, install: &str, code: &str, target: Option<&str>) -> bool {
        let part = if is_app(install) {
            Some(&mut self.app)
        } else {
            self.installs
                .as_mut()
                .and_then(|installs| installs.get_mut(install))
        };
        let Some(part) = part else {
            return false;
        };
        match target {
            None => part.installed.remove(code),
            Some(key) => part
                .targets
                .get_mut(key)
                .is_some_and(|target| target.pieces.remove(code)),
        }
    }

    pub(crate) fn remember_cli(&mut self, destination: PathBuf) -> bool {
        let mine = self.mine_mut();
        if mine.cli_destination.as_ref() == Some(&destination) {
            return false;
        }
        mine.cli_destination = Some(destination);
        true
    }
}

/// What a write or a removal of the piece `code` in an agent's account (its
/// default account, or the profile account `target`) does before it takes
/// another installation's entries over: forgets the piece in each such
/// installation's part of `record` and saves the record, so a write that
/// never lands leaves only a record the owner's next pass mends.
pub(crate) fn taking_over<'r>(
    record: &'r mut Record,
    home: &'r Path,
    code: &'r str,
    target: Option<&'r str>,
) -> impl FnMut(&hide_agent_hooks::Taken) -> Result<(), String> + 'r {
    move |taken| {
        let mut changed = false;
        for install in taken {
            changed |= record.forget_taken(install, code, target);
        }
        if changed {
            save(home, record)?;
        }
        Ok(())
    }
}

/// [`taking_over`] for a removal from the default account with a record
/// that may not have been read: with none, a removal that would take
/// another installation's entries is refused, since nothing could tell
/// that installation they went.
pub(crate) fn taking_over_read<'r>(
    record: &'r mut Result<Record, crate::KitRefusal>,
    home: &'r Path,
    code: &'r str,
) -> impl FnMut(&hide_agent_hooks::Taken) -> Result<(), String> + 'r {
    move |taken| match record {
        Ok(record) => taking_over(record, home, code, None)(taken),
        Err(refusal) => Err(refusal.detail.clone()),
    }
}

/// Whether `install` is the desktop app's, whose part is the record's own
/// fields. A record loaded with no installation (a test's) is the app's.
fn is_app(install: &str) -> bool {
    install.is_empty() || install == hide_agent_hooks::route::APP_INSTALL
}

/// The folders under HOME that hold the kit's state and retirement receipt.
pub(crate) const STATE_PARTS: [&str; 2] = [crate::layout::HIDE_HOME, "kit"];

pub fn kit_state_dir(home: &Path) -> PathBuf {
    home.join(STATE_PARTS[0]).join(STATE_PARTS[1])
}

/// The kit's state folder, made private when it is missing, or why the kit
/// keeps nothing there (`crate::private_dirs`).
pub(crate) fn private_state_dir(home: &Path, create: bool) -> Result<PathBuf, crate::KitRefusal> {
    crate::private_dirs(home, &STATE_PARTS, create)
}

fn path(home: &Path) -> PathBuf {
    kit_state_dir(home).join("installed.json")
}

/// The record, an empty one when the machine has none, or why it could not
/// be read. An unreadable record is not treated as empty: that would read
/// every part the operator removed as never installed and put it back.
/// The machine's record, or why a pass must stop before changing anything:
/// without it the kit cannot tell which parts are Hide's, and one written by
/// a newer build is that build's to change.
/// It is read for the installation `install`, whose part of it a pass reads
/// and changes; one that has none yet starts from what a build before
/// installations were kept apart recorded for the account.
pub(crate) fn load(home: &Path, install: &str) -> Result<Record, crate::KitRefusal> {
    private_state_dir(home, false)?;
    let path = path(home);
    let unreadable = |detail: String| crate::KitRefusal::record(&path, detail);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Record {
                format: FORMAT,
                install: install.to_owned(),
                fresh: true,
                ..Record::default()
            });
        }
        Err(error) => {
            return Err(unreadable(format!(
                "{} could not be read: {error}",
                path.display()
            )));
        }
    };
    let mut record: Record = serde_json::from_slice(&bytes).map_err(|error| {
        unreadable(format!(
            "{} is not a record Hide can read: {error}",
            path.display()
        ))
    })?;
    if record.format != FORMAT {
        return Err(unreadable(format!(
            "{} has format {}, which this build does not read",
            path.display(),
            record.format
        )));
    }
    // An earlier build's record is the account's: another installation
    // starts from it, once, as the app keeps reading it as its own.
    if !is_app(install) && record.installs.is_none() {
        record.installs = Some(BTreeMap::from([(install.to_owned(), record.app.clone())]));
    }
    record.install = install.to_owned();
    Ok(record)
}

pub(crate) fn save(home: &Path, record: &Record) -> Result<(), String> {
    let record = Record {
        format: FORMAT,
        app: record.app.clone(),
        agents: record.agents.clone(),
        awaiting_choice: record.awaiting_choice,
        installs: Some(record.installs.clone().unwrap_or_default()),
        takeovers_told: true,
        install: String::new(),
        fresh: false,
    };
    let mut bytes = serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    private_state_dir(home, true)?;
    crate::write_atomically(&path(home), &bytes, hide_platform::fs::Access::Private)
}

/// Forgets the installation `install`'s part of the record, and the record
/// with it when no other installation on the account keeps a part. A record
/// that cannot be read stays as it is: it may hold another installation's
/// part and the account's choices, which removing it would lose.
pub(crate) fn forget(home: &Path, install: &str) -> Result<(), String> {
    private_state_dir(home, false)?;
    let path = path(home);
    let mut record = load(home, install).map_err(|refusal| refusal.detail)?;
    if record.fresh {
        return Ok(());
    }
    let others = record.installs.get_or_insert_default();
    if is_app(install) {
        record.app = InstallRecord::default();
    } else {
        others.remove(install);
    }
    if !record.installs.as_ref().is_none_or(BTreeMap::is_empty)
        || record.app != InstallRecord::default()
    {
        return save(home, &record);
    }
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{} could not be removed: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An earlier build's plain choice for an id an operator's file now adds
    /// (a retired adapter's) is never read as that agent switched off.
    #[test]
    fn a_plain_choice_is_no_added_agent_s_switch() {
        let mut record: Record =
            serde_json::from_str(r#"{"format":1,"installed":[],"agents":{"opencode":false}}"#)
                .expect("loads");
        assert!(record.added_off().is_empty());
        assert!(record.set_added_off("opencode", true));
        assert_eq!(record.added_off(), ["opencode"]);
        assert_eq!(
            record.agent_choice("opencode"),
            Some(false),
            "the plain choice stays its own"
        );
        assert!(record.set_added_off("opencode", false));
        assert!(record.added_off().is_empty());
    }

    /// A record an earlier build wrote while it ran Herdr's integration: the
    /// `herdr_hooks` field and the `herdr:<agent>` piece. The record must
    /// still load and keep the pieces it names; an older build's fields that
    /// this one no longer writes are ignored, not refused.
    #[test]
    fn a_record_with_an_earlier_builds_herdr_hooks_still_loads() {
        let earlier = r#"{"format":1,"installed":["hook:codex","herdr:codex"],
            "agents":{"codex":true},
            "herdr_hooks":{"codex":[{"event":"SessionStart","matcher":null,
                "handler_type":"command","command":"bash '/acct/.codex/herdr-agent-state.sh' session"}]}}"#;
        let record: Record = serde_json::from_str(earlier).expect("an earlier record loads");
        assert_eq!(record.agent_choice("codex"), Some(true));
        assert!(record.contains_piece("hook:codex"));
        assert!(record.contains_piece("herdr:codex"));
        let saved = serde_json::to_string(&Record {
            format: FORMAT,
            ..record
        })
        .expect("saves");
        assert!(
            !saved.contains("herdr_hooks"),
            "the field is no longer written"
        );
    }

    /// The `herdr:<agent>` piece is only a name now; forgetting it leaves the
    /// operator's other pieces alone.
    #[test]
    fn forgetting_an_earlier_herdr_piece_keeps_the_others() {
        let mut record: Record =
            serde_json::from_str(r#"{"format":1,"installed":["hook:codex","herdr:codex"]}"#)
                .expect("loads");
        assert!(record.forget_piece("herdr:codex"));
        assert!(record.contains_piece("hook:codex"));
        assert!(!record.contains_piece("herdr:codex"));
    }

    /// The app and a device helper on one account each keep what they put
    /// there, starting from what a build before them recorded, and one going
    /// leaves the other's.
    #[test]
    fn each_installation_keeps_its_own_part_of_the_record() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let device = "root:/helper";
        private_state_dir(home, true).unwrap();
        std::fs::write(
            path(home),
            r#"{"format":1,"installed":["cli"],"state_route":"/earlier"}"#,
        )
        .unwrap();

        // Both start from what the earlier build recorded for the account.
        let mut helper = load(home, device).unwrap();
        assert!(helper.contains(ComponentId::Cli));
        assert_eq!(helper.state_route(), Some(Path::new("/earlier")));
        assert!(helper.remember_state_route(PathBuf::from("/device")));
        save(home, &helper).unwrap();

        let mut app = load(home, APP).unwrap();
        assert!(app.contains(ComponentId::Cli));
        assert_eq!(app.state_route(), Some(Path::new("/earlier")));
        app.insert(ComponentId::CodexHook);
        assert!(app.remember_state_route(PathBuf::from("/app")));
        save(home, &app).unwrap();
        assert!(!load(home, device).unwrap().contains(ComponentId::CodexHook));

        // An installation that comes later starts with nothing of theirs.
        let later = load(home, "root:/later").unwrap();
        assert!(!later.contains(ComponentId::Cli));
        assert_eq!(later.state_route(), None);

        assert_eq!(
            load(home, APP).unwrap().state_route(),
            Some(Path::new("/app"))
        );
        assert_eq!(
            load(home, device).unwrap().state_route(),
            Some(Path::new("/device"))
        );
        forget(home, device).unwrap();
        assert_eq!(
            load(home, APP).unwrap().state_route(),
            Some(Path::new("/app"))
        );
        forget(home, APP).unwrap();
        assert!(!path(home).exists());
    }

    /// A record this build cannot read, one a newer build wrote or one that
    /// is damaged, may hold another installation's part and the account's
    /// choices: forgetting one installation refuses and leaves its bytes.
    #[test]
    fn an_unreadable_record_is_kept_when_an_installation_is_forgotten() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        private_state_dir(home, true).unwrap();
        for bytes in [
            r#"{"format":99,"installed":["cli"],"installs":{"root:/helper":{"installed":["cli"]}}}"#,
            r#"{"format":1,"installed":["cli"],"installs":{"root:/helper":"#,
        ] {
            std::fs::write(path(home), bytes).unwrap();
            for install in [APP, "root:/helper"] {
                assert!(forget(home, install).is_err(), "{install}: {bytes}");
                assert_eq!(std::fs::read_to_string(path(home)).unwrap(), bytes);
            }
        }
    }

    const APP: &str = hide_agent_hooks::route::APP_INSTALL;
}
