//! The operator's agent definition files as the core last read them (PRD
//! engine-bundle-3-core-owns D-17, B21, B24): the daemon hands the first
//! read in and the state exists from then.
//!
//! A read happens off the lock, on the caller's thread (`hided`'s start and
//! `hide agent catalog`) or on a worker when Settings › Agents opens
//! (`agent_definitions_read`), and only its result is swapped in here. There
//! is no watch: an edited file is read on the next ask. A file left out, and
//! a picture a file names that could not be used, is logged once per reason
//! and named in `status.agent_definitions` for its row in Settings.
//!
//! Settings › Agents' 직접 추가 (mission-164) lists from here each agent a
//! definition file adds beside the catalog's: every one of the operator's
//! files, and a file that ships with Hide once it names `[acp]`, its program
//! was found on this machine and the catalog has no row for it, so no row names
//! an agent nobody put here and none stands twice (Hermes). Each row says how its test went, the answer `hide agent
//! catalog` gives, recomposed as Hide Bot's reads move. 빼기 and 되돌리기
//! move a file aside and back on a worker, as a read runs, and each read
//! after them.

use super::desk::AcpTest;
use super::*;
use crate::model::{
    AddedAgentSnapshot, AddedTalkSnapshot, AgentDefinitionsSnapshot, CopiedDefinitionSnapshot,
    RejectedDefinitionSnapshot, TalkTest,
};
use crate::recover::lock;
use hide_agent_adapter::definition::{Catalog, Source};
use hide_desk::AdapterId;

pub(super) struct AgentDefinitions {
    home: PathBuf,
    pub(super) catalog: Catalog,
    unreadable: Option<String>,
    /// A worker's read is running; a request meanwhile joins it.
    reading: bool,
}

/// One change to the folder Settings › Agents asks for, made on a worker
/// before the read that follows it.
enum FolderChange {
    /// 빼기: the operator's file moved aside.
    Remove { file: String },
    /// 되돌리기: the file kept aside under this name moved back.
    Restore { file: String },
}

/// Moves and reads of the definition folder take turns, so a read never
/// runs between a move and the read after it and settles the folder as it
/// was before the move.
static FOLDER_TURN: Mutex<()> = Mutex::new(());

impl AgentDefinitions {
    /// Why the folder could not be listed, when it could not.
    pub(super) fn unreadable(&self) -> Option<&str> {
        self.unreadable.as_deref()
    }

    /// The operator's file `file`'s whole path on this machine.
    fn path_of(&self, file: &str) -> String {
        hide_kit::layout::agent_definitions(&self.home)
            .join(file)
            .display()
            .to_string()
    }
}

impl Runtime {
    /// Swap in a read of `home`'s definition folder, which turns the
    /// definitions on for the rest of this runtime. A folder that could not
    /// be listed leaves the built-in agents and its reason.
    pub(crate) fn settle_agent_definitions(
        &mut self,
        home: PathBuf,
        read: Result<Catalog, String>,
    ) -> bool {
        let (catalog, unreadable) = match read {
            Ok(catalog) => (catalog, None),
            Err(reason) => (Catalog::read(Vec::new()), Some(reason)),
        };
        let before = self.agent_definitions.as_ref();
        // The copies Hide starts here: a change of one puts its hook into its
        // folder, or takes it out, on the pass queued below. This machine's
        // node reads the folder itself in that pass.
        let started = |catalog: &Catalog| {
            catalog
                .definitions
                .iter()
                .filter_map(|definition| definition.profile(&home))
                .collect::<Vec<_>>()
        };
        let copies_moved = before.is_some_and(|state| started(&state.catalog) != started(&catalog));
        for rejected in &catalog.rejected {
            let known = before.is_some_and(|state| state.catalog.rejected.contains(rejected));
            if !known {
                crate::diagnostic!(serde_json::json!({
                    "component": "agent_definitions",
                    "kind": "agent_definitions.file_left_out",
                    "file": rejected.file,
                    "reason": rejected.reason,
                }));
            }
        }
        // A picture that could not be used leaves its agent in, drawn with
        // the neutral mark; why is the log's.
        for (id, picture) in &catalog.logos {
            let Err(reason) = picture else {
                continue;
            };
            let known = before.is_some_and(|state| state.catalog.logos.get(id) == Some(picture));
            if !known {
                crate::diagnostic!(serde_json::json!({
                    "component": "agent_definitions",
                    "kind": "agent_definitions.logo_left_out",
                    "agent": id,
                    "reason": reason,
                }));
            }
        }
        if let Some(reason) = &unreadable
            && before.is_none_or(|state| state.unreadable.as_ref() != Some(reason))
        {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_definitions",
                "kind": "agent_definitions.folder_unreadable",
                "reason": reason,
            }));
        }
        let state = AgentDefinitions {
            home,
            catalog,
            unreadable,
            reading: false,
        };
        let snapshot = Some(AgentDefinitionsSnapshot {
            rejected: state
                .catalog
                .rejected
                .iter()
                .map(|rejected| RejectedDefinitionSnapshot {
                    file: rejected.file.clone(),
                    path: state.path_of(&rejected.file),
                    reason: rejected.reason.clone(),
                })
                .collect(),
            unreadable: state.unreadable.clone(),
            copies: state
                .catalog
                .definitions
                .iter()
                .filter_map(|definition| {
                    Some(CopiedDefinitionSnapshot {
                        id: definition.id.clone(),
                        name: definition.name.clone(),
                        based_on: definition.based_on.clone()?,
                        start: definition.copy_start()?,
                    })
                })
                .collect(),
            // Composed with Hide Bot's state, after the agents the read adds
            // are handed to it (`settle_and_hand_off`).
            added: self
                .snapshot
                .status
                .agent_definitions
                .as_ref()
                .map(|shown| shown.added.clone())
                .unwrap_or_default(),
            logos: state
                .catalog
                .logos
                .iter()
                .filter_map(|(id, picture)| Some((id.clone(), picture.clone().ok()?)))
                .collect(),
            set_aside_total: state.catalog.set_aside_total,
            set_aside: state.catalog.set_aside.clone(),
        });
        self.agent_definitions = Some(state);
        if copies_moved {
            let node = self.node.to_string();
            self.queue_kit_scope(&node, hide_kit::Scope::automatic());
        }
        if self.snapshot.status.agent_definitions == snapshot {
            return false;
        }
        self.snapshot.status.agent_definitions = snapshot;
        true
    }

    /// Settings › Agents' 직접 추가 rows, composed again from the
    /// definitions and Hide Bot's state; whether they changed. Called after
    /// each read is handed to Hide Bot and whenever what a test answers can
    /// move (Hide Bot's bar, its command reads, this machine's kit).
    pub(in crate::runtime) fn compose_added_agents(&mut self) -> bool {
        let Some(state) = self.agent_definitions.as_ref() else {
            return false;
        };
        let added: Vec<AddedAgentSnapshot> = state
            .catalog
            .definitions
            .iter()
            .filter_map(|definition| {
                let agent =
                    AdapterId::named(&definition.id).filter(|agent| agent.added().is_some());
                let file = match &definition.source {
                    Source::User(file) => Some(file.clone()),
                    // A file that ships with Hide is listed once it names
                    // `[acp]` and its program was found here, unless the
                    // agent has a row of the catalog's.
                    Source::Builtin
                        if hide_agent_adapter::builtin_adapter(&definition.id).is_none()
                            && agent.is_some_and(|agent| self.desk_agent_found(agent)) =>
                    {
                        None
                    }
                    Source::Builtin => return None,
                };
                let talk = definition.acp_run.as_ref().map(|_| {
                    let (test, reason, cause) = match agent.map(|agent| self.acp_test(agent)) {
                        Some(AcpTest::Passed) => (TalkTest::Passed, None, None),
                        Some(AcpTest::Failed(why)) => (TalkTest::Failed, Some(why), None),
                        Some(AcpTest::Untested(why)) => (
                            TalkTest::Untested,
                            Some(why.program().unwrap_or_default().to_owned()),
                            Some(why.cause()),
                        ),
                        // A file just read is not Hide Bot's until the
                        // read is handed to it.
                        Some(AcpTest::Pending) | None => (TalkTest::Pending, None, None),
                    };
                    AddedTalkSnapshot {
                        test,
                        reason: reason.filter(|reason| !reason.is_empty()),
                        cause,
                    }
                });
                Some(AddedAgentSnapshot {
                    id: definition.id.clone(),
                    name: definition.name.clone(),
                    path: file.as_deref().map(|file| state.path_of(file)),
                    file,
                    on: talk.is_none() || self.added_agent_on(&definition.id),
                    talk,
                })
            })
            .collect();
        let Some(shown) = self.snapshot.status.agent_definitions.as_mut() else {
            return false;
        };
        if shown.added == added {
            return false;
        }
        shown.added = added;
        true
    }

    /// The engine of this machine's session and the definitions it starts,
    /// recognizes and reads agents by, handed to it off the lock after each
    /// settle; `None` while the definitions are off or no session runs.
    pub(crate) fn agent_definitions_for_engine(
        &self,
    ) -> Option<(Vec<crate::engine::SharedEngine>, std::sync::Arc<Catalog>)> {
        let state = self.agent_definitions.as_ref()?;
        // This machine's engine, and every device's on the core's own
        // engine, start and read agents by the same definitions.
        let engines = self.every_engine();
        (!engines.is_empty()).then(|| (engines, std::sync::Arc::new(state.catalog.clone())))
    }

    /// Settings › Agents opened: read the folder again on a worker. Nothing
    /// is read while the definitions are off, or while a read runs, which
    /// does the same. After the read, each added agent not tested yet is
    /// asked for (`ask_untested_added`).
    pub(super) fn request_agent_definitions(&mut self) -> bool {
        if self
            .agent_definitions
            .as_ref()
            .is_none_or(|state| state.reading)
        {
            return false;
        }
        self.read_definitions_after(None)
    }

    /// Asks the read of each agent a definition file adds that is not
    /// tested yet, as `hide agent catalog` asks, so its row in Settings ›
    /// Agents says how its test went. Called once a worker's read of the
    /// folder settled (Settings opened, 빼기, 되돌리기), so an agent that
    /// read just added or put back is among them; whether it asked any.
    pub(super) fn ask_untested_added(&mut self) -> bool {
        let untested: Vec<AdapterId> = AdapterId::all()
            .filter(|agent| agent.added().is_some() && self.acp_test(*agent) == AcpTest::Pending)
            .collect();
        let mut asked = false;
        for agent in untested {
            asked |= self.desk_read_asked(agent);
        }
        if asked {
            self.compose_added_agents();
        }
        asked
    }

    /// 빼기 on an operator's file in Settings › Agents: moved aside into
    /// `~/.hide/agents/removed/` and the folder read again, so its agent
    /// leaves every list; the group lists it kept aside with 되돌리기.
    pub(super) fn request_agent_definition_remove(&mut self, file: &str) -> bool {
        let Some(state) = self.agent_definitions.as_ref() else {
            return false;
        };
        let known = state
            .catalog
            .definitions
            .iter()
            .any(|definition| definition.source == Source::User(file.to_owned()))
            || state
                .catalog
                .rejected
                .iter()
                .any(|rejected| rejected.file == file);
        if !known {
            self.set_error(
                "agent_definitions.unknown_file",
                format!("{file} is not one of the agent folder's files"),
                false,
            );
            return true;
        }
        self.read_definitions_after(Some(FolderChange::Remove {
            file: file.to_owned(),
        }))
    }

    /// 되돌리기 after 빼기: the file kept aside under `file` goes back and
    /// the folder is read again.
    pub(super) fn request_agent_definition_restore(&mut self, file: &str) -> bool {
        if self.agent_definitions.is_none() {
            return false;
        }
        self.read_definitions_after(Some(FolderChange::Restore {
            file: file.to_owned(),
        }))
    }

    /// 다시 시험 on an added agent's row: its last failure is forgotten, its
    /// program looked for again and it is read once more, as `다시 시작`
    /// and the `/` menu ask. Refused while Hide Bot is off, since Hide starts
    /// an agent only while it is on.
    pub(super) fn request_added_agent_test(&mut self, kind: &str) -> bool {
        let Some(agent) = AdapterId::named(kind).filter(|agent| agent.added().is_some()) else {
            self.set_error(
                "agent_definitions.unknown_agent",
                format!("{kind} is not an agent a definition file adds"),
                false,
            );
            return true;
        };
        if !self.desk_agent_retest(agent) {
            self.set_error(
                "agent_definitions.bot_off",
                "Hide Bot is off, and Hide starts an agent only while it is on",
                false,
            );
            return true;
        }
        self.compose_added_agents();
        true
    }

    /// Reads the folder on a worker, after `change` when there is one; a
    /// change that fails says why and changes nothing.
    fn read_definitions_after(&mut self, change: Option<FolderChange>) -> bool {
        let Some(context) = self.worker_context.clone() else {
            return false;
        };
        let Some(state) = self.agent_definitions.as_mut() else {
            return false;
        };
        state.reading = true;
        let home = state.home.clone();
        let spawned = thread::Builder::new()
            .name("hide-core-agent-definitions".to_owned())
            .spawn(move || {
                let _turn = FOLDER_TURN
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let changed = change.map(|change| move_file(&home, change));
                let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    hide_kit::agent_definitions::read(&home)
                }))
                .unwrap_or_else(|_| {
                    Err("the definition folder's read ended unexpectedly".to_owned())
                });
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let mut moved = false;
                if let Some(changed) = changed {
                    let mut guard = lock(&runtime);
                    moved = guard.settle_folder_change(changed);
                }
                let settled = settle_and_hand_off(&runtime, home, read);
                let asked = lock(&runtime).ask_untested_added();
                if settled || moved || asked {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_definitions",
                "kind": "agent_definitions.read_not_started",
                "message": error.to_string(),
            }));
            if let Some(state) = self.agent_definitions.as_mut() {
                state.reading = false;
            }
        }
        false
    }

    /// A move that failed says why; one that took is in the read after it.
    fn settle_folder_change(&mut self, changed: Result<(), String>) -> bool {
        let Err(reason) = changed else {
            return false;
        };
        self.set_error("agent_definitions.move_failed", reason, false);
        true
    }
}

/// Makes one change to the folder, off the lock.
fn move_file(home: &std::path::Path, change: FolderChange) -> Result<(), String> {
    match change {
        FolderChange::Remove { file } => hide_kit::agent_definitions::remove(home, &file),
        FolderChange::Restore { file } => hide_kit::agent_definitions::restore(home, &file),
    }
}

/// Lays a read of the definition folder on the core and hands the settled
/// set to every engine off the runtime lock, as every engine call is made;
/// whether the snapshot changed. The one sequence a read takes, whether the
/// daemon handed it in (`Core::set_agent_definitions`) or a worker made it
/// (`read_definitions_after`). A poisoned lock settles nothing.
pub(crate) fn settle_and_hand_off(
    runtime: &Mutex<Runtime>,
    home: PathBuf,
    read: Result<Catalog, String>,
) -> bool {
    // The tables below are one per process, which a test shares with every
    // other test of its binary.
    #[cfg(test)]
    crate::test_tables::settling();
    let mut guard = lock(runtime);
    let changed = guard.settle_agent_definitions(home, read);
    // The whole table at once, from the read just settled: which kinds are
    // copies of a built-in agent here (`hide_agent_adapter::adapter`).
    let moved = if let Some(state) = guard.agent_definitions.as_ref() {
        hide_agent_adapter::replace_copies(&state.catalog.definitions);
        // And which name `[acp]`: the agents Hide Bot talks to beside the
        // catalog's (`hide_desk::AdapterId`).
        hide_desk::replace_added(&state.catalog.definitions)
    } else {
        hide_desk::AddedMoved::default()
    };
    // A sleeping copy is woken only while its file is here.
    let changed = guard.refresh_dormant_rows() || changed;
    let changed = guard.desk_agents_settled(&moved) || changed;
    let changed = guard.compose_added_agents() || changed;
    let handoff = guard.agent_definitions_for_engine();
    drop(guard);
    if let Some((engines, catalog)) = handoff {
        for engine in engines {
            engine.set_agent_definitions(Arc::clone(&catalog));
        }
    }
    changed
}
