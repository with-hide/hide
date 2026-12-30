//! The agent kind, model and effort a start names, the words they become on the
//! agent's command line, and the choice every start surface preselects next
//! (PRD home-device-rail D-18, D-20).
//!
//! Every start (⌘N, New worktree, an issue's Start, 맡기기, the phone) goes
//! through here, so a pick on any of them is the next default on all of
//! them, and a model or an effort reaches the CLI the same way wherever it
//! was chosen.
//!
//! The model and effort a pane's agent was started with, and the profile it
//! runs with (PRD agent-profiles D-27), are kept here too
//! (`ui_state.pane_launches`), for the conversation it was started for, so
//! every restart Hide makes of it (a wake, a fork, a reopen, a resume) starts
//! it with the same choice and profile instead of the CLI's configured
//! default.

use super::*;
use crate::model::PaneConversation;
use hide_agent_adapter::{AccountKey, ProfileId};

/// The model and effort a start names, trimmed, an empty one meaning the
/// CLI's own default, with the words they become on the agent's command
/// line. They are checked by the adapter's one rule: a kind that starts no
/// agent (`terminal`) or whose CLI declares no model or effort takes none, a
/// model must be one `hide_agent_adapter::model_refusal` takes and an effort
/// one the agent lists. The CLI itself judges whether it knows the model and
/// the model takes the effort (D-18: a choice the CLI refuses fails on its
/// pane, never silently swapped). A refusal names what was refused,
/// `unknown_effort`, `unknown_model`, or what is wrong with the model's name,
/// `model_characters` or `model_too_long`, and why.
pub(crate) fn chosen_launch(
    agent_kind: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(hide_agent_adapter::LaunchChoice, Vec<String>), (&'static str, String)> {
    let named = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let choice = hide_agent_adapter::LaunchChoice {
        model: named(model),
        effort: named(effort),
    };
    let words = |choice: &hide_agent_adapter::LaunchChoice| match agent_kind {
        Some(kind) => choice_arguments(kind, choice),
        None if choice.is_default() => Ok(Vec::new()),
        None => Err("A terminal starts no agent, so it takes no model or effort".into()),
    };
    // Judged apart, so the refusal names the one that is wrong.
    let model_alone = hide_agent_adapter::LaunchChoice {
        effort: None,
        ..choice.clone()
    };
    words(&model_alone).map_err(|reason| {
        use hide_agent_adapter::ModelRefusal;
        let named = choice.model.as_deref();
        let code = match named.and_then(hide_agent_adapter::model_refusal) {
            Some(ModelRefusal::Characters) => "model_characters",
            Some(ModelRefusal::Length) => "model_too_long",
            None => "unknown_model",
        };
        (code, reason)
    })?;
    let words = words(&choice).map_err(|reason| ("unknown_effort", reason))?;
    Ok((choice, words))
}

/// The arguments a restart of a `kind` agent adds after its resume or fork
/// arguments: the machine's permission choice as it is now, then the model
/// and effort it was started with (none for the CLI's defaults). A saved
/// choice the agent does not take (a store edited by hand) is refused with
/// the reason rather than dropped, so the restart says so.
pub(crate) fn launch_arguments(
    kind: &str,
    choice: &hide_agent_adapter::LaunchChoice,
    permission: &crate::agent_permission::AgentPermission,
) -> Result<Vec<String>, String> {
    let mut args = crate::agent_permission::arguments(kind, permission);
    args.extend(choice_arguments(kind, choice)?);
    Ok(args)
}

/// The model and effort part of [`launch_arguments`], for a start that
/// reads the machine's permission choice later (`hide agent spawn`, whose
/// device is known only once its context is).
pub(crate) fn choice_arguments(
    kind: &str,
    choice: &hide_agent_adapter::LaunchChoice,
) -> Result<Vec<String>, String> {
    if choice.is_default() {
        return Ok(Vec::new());
    }
    hide_agent_adapter::start_adapter(kind)
        .and_then(|row| row.start)
        .ok_or_else(|| format!("{kind} takes no model or effort"))?
        .choice_arguments(choice)
}

/// The most launch records the core keeps. A record lives only while its pane
/// is in its machine's topology and the machine is registered, so the map
/// holds at most one per such pane. A start with a profile holds its slot
/// from its plan (`launch::holds`) and is refused when none is left; a start
/// on the built-in default past this many is recorded nowhere and logged
/// (`pane_launch.limit`): its restarts run on the CLI's defaults, and a child
/// it starts cannot know its account, so picks as a start with no parent
/// does.
pub(crate) const PANE_LAUNCH_LIMIT: usize = 1024;

/// Whether `launch` describes `agent`: the same kind, and the name Hide
/// started it under, or, for an agent that came back from an engine restart
/// without a name, the conversation that named agent last reported.
fn describes(launch: &crate::model::PaneLaunch, agent: &SidebarAgentSnapshot) -> bool {
    launch_describes(
        launch,
        &agent.agent_kind,
        agent.started_name.as_deref(),
        agent.session_id.as_deref(),
    )
}

/// Whether `launch` describes an agent of `kind` started under `name` (none
/// for one that came back without its name) whose conversation is
/// `session`: the one rule a pane's row and the own engine's resume of a
/// saved agent both read a launch record by (PRD engine-bundle-4-herdr-removal
/// D-24).
pub(crate) fn launch_describes(
    launch: &crate::model::PaneLaunch,
    kind: &str,
    name: Option<&str>,
    session: Option<&str>,
) -> bool {
    hide_agent_adapter::canonical_kind(kind) == launch.kind
        && match name {
            Some(name) => name == launch.name,
            None => launch.session.is_some() && launch.session.as_deref() == session,
        }
}

/// The account a pane's agent runs in and the profile it runs with: what a
/// read of its sessions, its label, a wake or reopen of it, and a child of
/// the same agent it starts all take (PRD agent-profiles D-03, D-32, D-35,
/// B19, B24).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct PaneRun {
    pub account: AccountKey,
    /// `None` for the built-in default.
    pub profile: Option<crate::launch::LaunchProfile>,
}

/// The one rule a pane's account and profile follow, from the account its
/// hook reported at its session's start (`reported`: the account, and the
/// profile a start there takes again, the agent's default among several;
/// none for the default account) and the profile its launch record keeps
/// when that record describes the agent (`recorded`; `None` for a record
/// of the built-in default, or no such record):
///
/// - a reported account is the one the agent runs in, whatever started it:
///   with the recorded profile when that profile is in it, else with the
///   profile a start there takes (an alias the operator typed, a wrapper
///   that set another of the machine's accounts);
/// - with no report, the recorded profile and its account, the default
///   account for none.
pub(crate) fn pane_run(
    reported: Option<(&AccountKey, Option<&(ProfileId, String)>)>,
    recorded: Option<&crate::launch::LaunchProfile>,
) -> PaneRun {
    let recorded_account = crate::launch::LaunchProfile::account_of(recorded);
    match reported {
        Some((account, start)) if *account != recorded_account => PaneRun {
            account: account.clone(),
            profile: start.map(|(id, name)| crate::launch::LaunchProfile {
                id: id.clone(),
                name: name.clone(),
                account: account.clone(),
            }),
        },
        _ => PaneRun {
            account: recorded_account,
            profile: recorded.cloned(),
        },
    }
}

/// Follows each pane's launch record to the conversation its named agent
/// reports, and drops a record whose pane hosts another agent (another
/// kind, another name, or, unnamed, another conversation than the named one
/// had) or is gone from the authoritative topology this pass owns. A row of
/// no known kind (a restored server still detecting it) decides nothing.
/// Returns whether a record moved.
pub(crate) fn settle_pane_launches(
    launches: &mut BTreeMap<String, crate::model::PaneLaunch>,
    agents: &[SidebarAgentSnapshot],
    live_pane_ids: Option<&HashSet<String>>,
    scope: crate::agent_state::ReadRecordScope<'_>,
) -> bool {
    if launches.is_empty() {
        return false;
    }
    let count = launches.len();
    if let Some(live_pane_ids) = live_pane_ids {
        launches.retain(|pane_id, _| !scope.owns(pane_id) || live_pane_ids.contains(pane_id));
    }
    let mut changed = launches.len() != count;
    for agent in agents {
        let Some(launch) = launches.get_mut(&agent.pane_id) else {
            continue;
        };
        if hide_agent_adapter::adapter(&agent.agent_kind).is_none() {
            continue;
        }
        if describes(launch, agent) {
            changed |= observe_launch(launch, agent);
            continue;
        }
        let another = hide_agent_adapter::canonical_kind(&agent.agent_kind) != launch.kind
            || agent.started_name.is_some()
            || (launch.session.is_some() && agent.session_id.is_some());
        if another {
            launches.remove(&agent.pane_id);
            changed = true;
        }
    }
    changed
}

/// Incorporates a matching observation without inferring that an attempt ended.
pub(super) fn observe_launch(
    launch: &mut crate::model::PaneLaunch,
    agent: &SidebarAgentSnapshot,
) -> bool {
    if !describes(launch, agent) {
        return false;
    }
    let mut changed = std::mem::take(&mut launch.pending);
    if agent.session_id.is_some() && agent.session_id != launch.session {
        launch.session = agent.session_id.clone();
        changed = true;
    }
    changed
}

impl Runtime {
    /// Records the choice and profile Hide started a `kind` agent named
    /// `name` with in `pane_id` (the core's id for the pane), replacing what
    /// the pane held, the built-in default profile on the CLI's defaults
    /// included: a record with no profile is what tells a child its parent
    /// runs with the built-in default (D-32). `session` is the conversation
    /// a restart resumed there, which the record then already describes.
    pub(crate) fn record_pane_launch(
        &mut self,
        pane_id: &str,
        kind: &str,
        name: &str,
        choice: &hide_agent_adapter::LaunchChoice,
        profile: Option<&crate::launch::LaunchProfile>,
        session: Option<&str>,
    ) {
        if self.put_pane_launch(pane_id, kind, name, choice, profile, session) {
            self.persist_ui_state();
        }
    }

    /// `record_pane_launch` for a caller that saves the state itself;
    /// returns whether the record moved.
    pub(super) fn put_pane_launch(
        &mut self,
        pane_id: &str,
        kind: &str,
        name: &str,
        choice: &hide_agent_adapter::LaunchChoice,
        profile: Option<&crate::launch::LaunchProfile>,
        session: Option<&str>,
    ) -> bool {
        self.finish_profile_starts();
        let moved = self.write_pane_launch(pane_id, kind, name, choice, profile, session);
        if moved {
            self.missions.launches_edit = self.missions.launches_edit.wrapping_add(1);
        }
        moved
    }

    fn write_pane_launch(
        &mut self,
        pane_id: &str,
        kind: &str,
        name: &str,
        choice: &hide_agent_adapter::LaunchChoice,
        profile: Option<&crate::launch::LaunchProfile>,
        session: Option<&str>,
    ) -> bool {
        // A start with a profile took its slot when it was planned; one on
        // the built-in default takes only a slot no such start holds.
        let held = if profile.is_some() {
            0
        } else {
            self.profile_holds.unrecorded()
        };
        let order = self.profile_holds.record_order();
        let launches = &mut self.snapshot.ui_state.pane_launches;
        if let Some(order) = order
            .filter(|_| launches.contains_key(pane_id) || launches.len() + held < PANE_LAUNCH_LIMIT)
        {
            let launch = crate::model::PaneLaunch {
                pending: false,
                start: order,
                // A copy's profile says which agent runs, whatever name the
                // session it resumed was listed under.
                kind: profile
                    .and_then(|profile| profile.id.copy())
                    .unwrap_or_else(|| hide_agent_adapter::canonical_kind(kind))
                    .to_owned(),
                name: name.to_owned(),
                choice: choice.clone(),
                session: session.map(str::to_owned),
                profile: profile.cloned(),
            };
            launches.insert(pane_id.to_owned(), launch.clone()) != Some(launch)
        } else {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_choice", "kind": "pane_launch.limit",
                "pane_id": pane_id, "limit": PANE_LAUNCH_LIMIT,
            }));
            false
        }
    }

    /// The agent profiles of the machine `device` as its node last listed
    /// them; `None` until they were read.
    pub(crate) fn machine_profiles(&self, device: &str) -> Option<&crate::model::ProfilesSnapshot> {
        self.kit_states.get(device)?.profiles.as_ref()
    }

    /// The profile a new start of `kind` on `device` with no parent runs
    /// with (D-32): the one the start panel's `▾` chose (`chosen`, by id),
    /// else the default of the project at `root` that Project settings
    /// choose, else the agent's default there; `None` for the built-in
    /// default and for a start of no agent. A chosen profile the machine
    /// does not list is refused (B16); one nobody chose gives way to the next
    /// account while its own is all but used up (`start_with_room`).
    pub(crate) fn new_start_profile(
        &self,
        device: &str,
        kind: Option<&str>,
        root: Option<&str>,
        chosen: Option<&str>,
    ) -> Result<Option<(hide_agent_adapter::ProfileId, String)>, String> {
        let Some(kind) = kind else {
            return Ok(None);
        };
        let profiles = self.machine_profiles(device);
        let chosen = chosen
            .map(|id| crate::launch::chosen_id(kind, id, profiles))
            .transpose()?;
        let project = root.and_then(|root| self.project_agent_profile(device, root, kind));
        let named = chosen.is_some();
        let start = crate::launch::pick(
            kind,
            chosen,
            &crate::launch::Parent::None,
            project.as_ref(),
            profiles,
        );
        let start = if named {
            start
        } else {
            self.start_with_room(device, start)
        };
        Ok(start.profile())
    }

    /// What a `hide agent spawn` of `kind` from `actor` starts (D-32): the
    /// profile it names by name (`profile`, refused when the child's machine
    /// lists none of that name), else its caller's when the caller is the
    /// same agent on the same machine, else the project's at `repo`, else
    /// the agent's default on the child's machine. The one answer the spawn
    /// starts with and a mission's or plan's admission judges (PRD
    /// agent-profiles-phase2 D-05, D-08), so the two can never differ. One the
    /// spawn did not name gives way to the next account while its own is all
    /// but used up (`start_with_room`).
    pub(crate) fn spawn_request(
        &self,
        actor: &crate::delivery::Actor,
        machine: Option<&str>,
        kind: &str,
        profile: Option<&str>,
        repo: &str,
    ) -> Result<crate::launch::Request, String> {
        let child_machine = machine.unwrap_or(&actor.device_id);
        let profiles = self.machine_profiles(child_machine);
        let parent = if machine.is_none() {
            self.caller_launch_profile(actor, kind)
        } else {
            crate::launch::Parent::None
        };
        let chosen = profile
            .map(|name| crate::launch::chosen(kind, name, profiles))
            .transpose()?;
        let named = chosen.is_some();
        let start = crate::launch::pick(
            kind,
            chosen,
            &parent,
            self.project_agent_profile(child_machine, repo, kind)
                .as_ref(),
            profiles,
        );
        Ok(if named {
            start
        } else {
            self.start_with_room(child_machine, start)
        })
    }

    /// The profile Project settings choose for `kind` in the project that
    /// holds `path` on `device` (D-31): its root, or one of its worktrees.
    pub(crate) fn project_agent_profile(
        &self,
        device: &str,
        path: &str,
        kind: &str,
    ) -> Option<hide_agent_adapter::ProfileId> {
        let agent = hide_agent_adapter::builtin_adapter(kind)?.id;
        let root = self
            .catalog_project_of(device, path)
            .map_or(path, |project| project.root_path.as_str());
        crate::project_settings::agent_profile(
            &self.snapshot.ui_state.project_settings,
            device,
            root,
            agent,
        )
        .map(|id| hide_agent_adapter::ProfileId(id.to_owned()))
    }

    /// The profile a resume of a `kind` session on `device` runs with when
    /// the session's start recorded none (a session line or record): the
    /// built-in default for a session in the agent's default account, as for
    /// every session recorded before profiles; else the profile of that agent
    /// there whose account is `account`, the agent's default among several
    /// first, then the list's order (PRD agent-profiles B19). An account no
    /// profile names now (its profile was removed) starts nothing, so a
    /// session is never resumed in an account other than its own.
    pub(crate) fn session_profile(
        &self,
        device: &str,
        kind: &str,
        account: &hide_agent_adapter::AccountKey,
    ) -> Result<Option<(hide_agent_adapter::ProfileId, String)>, &'static str> {
        if account.is_default() {
            return Ok(None);
        }
        self.machine_profiles(device)
            .ok_or(crate::launch::PROFILE_GONE)?
            .in_account(kind, account)
            .first()
            .map(|profile| Some((ProfileId(profile.id.clone()), profile.name.clone())))
            .ok_or(crate::launch::PROFILE_GONE)
    }

    /// The profile `agent` runs with, when its pane's record describes it;
    /// otherwise the built-in default (`None`).
    ///
    /// An agent whose hook reported another account than its record names,
    /// or that Hide did not start, runs with the profile of the account it
    /// reported (D-03, D-35): that is the account a wake or a reopen starts
    /// it in again, with the agent's default profile there among several.
    pub(crate) fn launch_profile_of(
        &self,
        agent: &SidebarAgentSnapshot,
    ) -> Option<crate::launch::LaunchProfile> {
        let recorded = self
            .snapshot
            .ui_state
            .pane_launches
            .get(&agent.pane_id)
            .filter(|launch| describes(launch, agent));
        self.run_in(&agent.pane_id, &agent.agent_kind, recorded)
            .profile
    }

    /// The account the `kind` agent started under `name` (none for one that
    /// came back without it) whose conversation is `session` reads its
    /// sessions in, in the pane the core calls `pane_id` ([`pane_run`]): the
    /// one its hook reported, else its profile's when the pane's record
    /// describes it, else the default account (PRD agent-profiles B19).
    /// Every read of one agent's session names it, and the node reads in
    /// that account alone.
    pub(crate) fn pane_account(
        &self,
        pane_id: &str,
        kind: &str,
        name: Option<&str>,
        session: Option<&str>,
    ) -> hide_agent_adapter::AccountKey {
        let recorded = self
            .snapshot
            .ui_state
            .pane_launches
            .get(pane_id)
            .filter(|launch| launch_describes(launch, kind, name, session));
        self.run_in(pane_id, kind, recorded).account
    }

    /// Where the conversation of the agent in this machine's pane `pane_id`
    /// is read, as its row names it: what the phone's conversation of that
    /// pane opens; `None` while no row shows an agent there.
    pub(crate) fn phone_pane_conversation(&self, pane_id: &str) -> Option<PaneConversation> {
        let row = self.agent_rows().find(|row| row.pane_id == pane_id)?;
        let account = self.pane_account(
            pane_id,
            &row.agent_kind,
            row.started_name.as_deref(),
            row.session_id.as_deref(),
        );
        let continued_in = row
            .session_id
            .as_deref()
            .and_then(|session| {
                self.agents_in_background
                    .went_on_in(self.node.as_str(), pane_id, session)
            })
            .map(str::to_owned);
        Some(PaneConversation {
            account,
            continued_in,
        })
    }

    /// [`pane_run`] for the `kind` agent in `pane_id`, whose launch record
    /// describing it is `recorded`.
    pub(super) fn run_in(
        &self,
        pane_id: &str,
        kind: &str,
        recorded: Option<&crate::model::PaneLaunch>,
    ) -> PaneRun {
        pane_run(
            self.reported_account(pane_id, kind)
                .map(|reported| (&reported.key, reported.start.as_ref())),
            recorded.and_then(|launch| launch.profile.as_ref()),
        )
    }

    /// What the label reads of the panes on `device` (`None` for this
    /// machine) need to name each one's account, by that machine's own pane
    /// ids: the launch records whose agent runs in an account other than
    /// the default, and the account each pane's hook reported (B24, B25),
    /// with the edits they were taken at; `None` while neither moved since
    /// `edit`. The reads of one machine's coordinator name their accounts by
    /// them, and take them again only when one moved.
    pub(crate) fn account_launches(
        &self,
        device: Option<&str>,
        edit: Option<(u64, u64)>,
    ) -> Option<((u64, u64), AccountReads)> {
        let current = (self.missions.launches_edit, self.reported_edit);
        if edit == Some(current) {
            return None;
        }
        let own = |pane: &str| -> Option<String> {
            match device {
                Some(device) => crate::address::pane_of(pane, device).map(str::to_owned),
                None if crate::address::is_device_scoped(pane) => None,
                None => Some(pane.to_owned()),
            }
        };
        let launches = self
            .snapshot
            .ui_state
            .pane_launches
            .iter()
            .filter(|(_, launch)| {
                launch
                    .profile
                    .as_ref()
                    .is_some_and(|profile| !profile.account.is_default())
            })
            .filter_map(|(pane, launch)| Some((own(pane)?, launch.clone())))
            .collect();
        let reported = self
            .reported_accounts
            .iter()
            .filter_map(|(pane, account)| {
                Some((own(pane)?, (account.kind.clone(), account.key.clone())))
            })
            .collect();
        Some((current, AccountReads { launches, reported }))
    }

    /// What the agent `actor` hands a child of `kind` it starts on its own
    /// machine (D-32): the profile it runs with ([`pane_run`]), the built-in
    /// default included, when it is an agent of `kind` whose hook reported
    /// its account (an alias the operator typed, D-03) or whose pane's
    /// record describes it; nothing for another agent; and, for one of
    /// `kind` with neither (started by hand where no hook reports, recorded
    /// before this rule, or past the record limit), that its account is
    /// unknown, which picks as no parent does.
    pub(crate) fn caller_launch_profile(
        &self,
        actor: &crate::delivery::Actor,
        kind: &str,
    ) -> crate::launch::Parent {
        if hide_agent_adapter::canonical_kind(&actor.kind)
            != hide_agent_adapter::canonical_kind(kind)
        {
            return crate::launch::Parent::None;
        }
        let record = self.snapshot.ui_state.pane_launches.get(&actor.pane_id);
        let described = record.filter(|launch| {
            launch_describes(
                launch,
                &actor.kind,
                Some(&actor.name),
                actor.session.as_deref(),
            ) || launch_describes(launch, &actor.kind, None, actor.session.as_deref())
        });
        if described.is_none() && self.reported_account(&actor.pane_id, &actor.kind).is_none() {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_choice",
                "kind": "agent_profile.parent_unknown",
                "pane_id": actor.pane_id,
                "agent": hide_agent_adapter::canonical_kind(kind),
                "cause": if record.is_some() { "record_mismatch" } else { "no_record" },
            }));
            return crate::launch::Parent::Unknown;
        }
        crate::launch::Parent::recorded(self.run_in(&actor.pane_id, &actor.kind, described).profile)
    }

    /// The choice `agent` was started with, when its pane's record describes
    /// it; otherwise the CLI's defaults.
    pub(crate) fn launch_choice_of(
        &self,
        agent: &SidebarAgentSnapshot,
    ) -> hide_agent_adapter::LaunchChoice {
        self.snapshot
            .ui_state
            .pane_launches
            .get(&agent.pane_id)
            .filter(|launch| describes(launch, agent))
            .map(|launch| launch.choice.clone())
            .unwrap_or_default()
    }

    /// Puts `choice` on the launch record of `agent`'s pane when that record
    /// describes it, as a session input's change of model or effort is
    /// kept, so every restart Hide makes of it starts it with that choice;
    /// whether a record described it.
    pub(crate) fn keep_launch_choice(
        &mut self,
        agent: &SidebarAgentSnapshot,
        choice: &hide_agent_adapter::LaunchChoice,
    ) -> bool {
        let Some(launch) = self
            .snapshot
            .ui_state
            .pane_launches
            .get_mut(&agent.pane_id)
            .filter(|launch| describes(launch, agent))
        else {
            return false;
        };
        if launch.choice != *choice {
            launch.choice = choice.clone();
            self.missions.launches_edit = self.missions.launches_edit.wrapping_add(1);
            self.persist_ui_state();
        }
        true
    }

    /// Forgets the launch records of a device's panes once the device is
    /// removed: no pass of its own will settle them again.
    pub(super) fn forget_device_launches(&mut self, device: &str) {
        let launches = &mut self.snapshot.ui_state.pane_launches;
        let count = launches.len();
        launches.retain(|pane_id, _| !crate::address::is_pane_of(pane_id, device));
        if launches.len() != count {
            self.missions.launches_edit = self.missions.launches_edit.wrapping_add(1);
            self.persist_ui_state();
        }
    }

    /// Settles the launch records against one pass's agent rows, saves
    /// them when one moved, and lays each row's profile from them
    /// ([`Self::lay_profiles`]).
    pub(super) fn apply_pane_launches(
        &mut self,
        agents: &mut [SidebarAgentSnapshot],
        scope: crate::agent_state::ReadRecordScope<'_>,
        live_pane_ids: Option<&HashSet<String>>,
    ) {
        self.finish_profile_starts();
        if settle_pane_launches(
            &mut self.snapshot.ui_state.pane_launches,
            agents,
            live_pane_ids,
            scope,
        ) {
            self.missions.launches_edit = self.missions.launches_edit.wrapping_add(1);
            self.persist_ui_state();
        }
        // A mission worker's launch is proven once its record names the
        // worker's conversation (a settle, a wake or a resume writes it) and
        // the worker is bound to its node.
        self.record_node_launches();
        self.lay_profiles(agents);
    }

    /// The profile each of `records`' live agents runs with, by registration
    /// id, the built-in one left out: what `hide agent list` and `hide agent
    /// show` say beside the agent, by the name `--profile` takes. A row says it
    /// beside the operator's default instead (`shown_account`).
    pub(crate) fn registration_profiles<'a>(
        &self,
        records: impl IntoIterator<Item = &'a crate::coordination::AgentRecord>,
    ) -> BTreeMap<String, String> {
        let rows: HashMap<&str, (&SidebarAgentSnapshot, String)> = self
            .agent_rows()
            .filter_map(|row| Some((row.pane_id.as_str(), (row, self.own_profile_of(row)?.name))))
            .collect();
        if rows.is_empty() {
            return BTreeMap::new();
        }
        records
            .into_iter()
            .filter(|record| !record.ended)
            .filter_map(|record| {
                let (row, profile) = rows.get(record.actor.pane_id.as_str())?;
                (hide_agent_adapter::canonical_kind(&row.agent_kind)
                    == hide_agent_adapter::canonical_kind(&record.actor.kind))
                .then(|| {
                    (
                        record.id.clone(),
                        crate::launch::shown(&row.agent_kind, profile),
                    )
                })
            })
            .collect()
    }

    /// Names on each row the account its agent runs in, when that is not the
    /// one the operator's starts take there (PRD agent-profiles B17); the
    /// row's title stays as it is. A few map lookups a row.
    pub(crate) fn lay_profiles(&self, agents: &mut [SidebarAgentSnapshot]) {
        for agent in agents {
            self.lay_limit_stop(agent);
            self.lay_profile(agent);
        }
    }

    /// [`Runtime::lay_profiles`] of one row. An agent in an account several
    /// profiles share, as its hook reported it, is named by its agent alone
    /// (B24).
    pub(super) fn lay_profile(&self, agent: &mut SidebarAgentSnapshot) {
        let shared = self
            .reported_account(&agent.pane_id, &agent.agent_kind)
            .is_some_and(|reported| !reported.key.is_default() && reported.named.is_none());
        agent.profile = (!shared)
            .then(|| {
                let machine =
                    crate::address::pane_device(&agent.pane_id).unwrap_or(self.node.as_str());
                let profile = self.own_profile_of(agent);
                self.shown_account(
                    machine,
                    &agent.agent_kind,
                    profile
                        .as_ref()
                        .map(|profile| (profile.id.0.as_str(), profile.name.as_str())),
                )
            })
            .flatten();
    }

    /// The profile `agent` runs with, none for the built-in one and for a
    /// copy's own, which is the copy the row is named by.
    fn own_profile_of(&self, agent: &SidebarAgentSnapshot) -> Option<crate::launch::LaunchProfile> {
        self.launch_profile_of(agent)
            .filter(|profile| profile.id.copy().is_none())
    }

    /// Whose sign-in the built-in account of the agent `kind` on `machine` is,
    /// where that machine can say.
    pub(crate) fn built_in_who(&self, machine: &str, kind: &str) -> Option<String> {
        self.machine_profiles(machine)?
            .sign_in(kind, crate::model::BUILT_IN_PROFILE)
            .map(|who| who.name.clone())
    }

    /// What the operator tells the account of `kind`'s `profile` (its id and
    /// name, none for the built-in one) on `machine` from the one their starts
    /// take there: nothing for that one, else the profile's name, or whose
    /// sign-in the built-in one's is. That one's own name stands for a sign-in
    /// the machine cannot say.
    pub(crate) fn shown_account(
        &self,
        machine: &str,
        kind: &str,
        profile: Option<(&str, &str)>,
    ) -> Option<String> {
        use crate::model::BUILT_IN_PROFILE;
        // A copy runs in its own one account.
        hide_agent_adapter::builtin_adapter(kind)?;
        let listed = self.machine_profiles(machine);
        let (id, name) = profile.unwrap_or((BUILT_IN_PROFILE, BUILT_IN_PROFILE));
        if id == listed.map_or(BUILT_IN_PROFILE, |listed| listed.default_of(kind)) {
            return None;
        }
        let who = (id == BUILT_IN_PROFILE)
            .then(|| self.built_in_who(machine, kind))
            .flatten();
        Some(who.unwrap_or_else(|| name.to_owned()))
    }

    /// Remembers the kind, model and effort a start named, so every start
    /// surface preselects them next (D-18, D-20). `terminal` is never
    /// remembered, and a start with no model or no effort chose the CLI's
    /// default, which is remembered too.
    pub(super) fn remember_agent_choice(
        &mut self,
        agent_kind: Option<&str>,
        launch: &hide_agent_adapter::LaunchChoice,
    ) {
        let Some(kind) = agent_kind.and_then(hide_agent_adapter::start_kind) else {
            return;
        };
        let choice = &mut self.snapshot.ui_state.agent_start;
        let before = choice.clone();
        choice.kind = Some(kind.clone());
        for (kept, named) in [
            (&mut choice.models, &launch.model),
            (&mut choice.efforts, &launch.effort),
        ] {
            match named {
                Some(named) => kept.insert(kind.clone(), named.clone()),
                None => kept.remove(&kind),
            };
        }
        if *choice != before {
            self.persist_ui_state();
        }
    }
}

/// What one machine's label reads name each pane's account by
/// (`Runtime::account_launches`, `LabelWorker::account_of`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AccountReads {
    /// The launch records whose agent runs in an account other than the
    /// default.
    pub launches: BTreeMap<String, crate::model::PaneLaunch>,
    /// The account each pane's hook reported, with the agent's adapter id:
    /// the one it runs in, whatever started it.
    pub reported: BTreeMap<String, (String, AccountKey)>,
}
