//! A bot's profile (mission-132; ADR 0019, A bot's seat): which of an
//! agent's profiles on this machine a bot's session may open in, and the
//! start a seat makes of the one a thread names.
//!
//! A bot runs on this machine (D-08), so its profiles are this machine's
//! list (`kit.profiles`), the same one the start panel's agent menu reads.
//! Whether a bot may take one is judged here once
//! ([`Runtime::desk_profile_refusal`]): the box lists it with the judgment,
//! a pick and a thread's switch are refused by it, and a turn whose thread
//! names a profile that turned unfit is refused by it before any process
//! opens. A profile is never replaced by another, the built-in default
//! included: what cannot open is refused with why.
//!
//! The seat then starts the way a pane's start does: the thread's profile
//! becomes a [`crate::launch::Request`], which the seat's runner hands to
//! [`crate::launch::resolve`] off the lock, the one reading of what the
//! machine answers for a profile now (`seat::SeatWorker::open`).

use hide_agent_adapter::ProfileId;
use hide_desk::AdapterId;
use hide_node_link::profiles::ProfileLogin;

use crate::model::{DeskAgentProfileSnapshot, DeskProfileRefusal, ProfileSnapshot};

use super::super::Runtime;
use super::super::agent_catalog::{default_efforts, read_for};

impl Runtime {
    /// The profiles of `agent` this machine lists besides its built-in one,
    /// in the machine's order, each with why a bot cannot take it now; none
    /// on a machine whose node keeps no profiles, and no list at all before
    /// the machine's first list is read, which is not a list of none.
    pub(super) fn desk_agent_profiles(
        &self,
        agent: AdapterId,
    ) -> Option<Vec<DeskAgentProfileSnapshot>> {
        let profiles = self.machine_profiles(self.node.as_str())?;
        if profiles.state == crate::model::ProfilesState::Unsupported {
            return Some(Vec::new());
        }
        let provider = self.catalog_provider(agent.definition_id());
        let listed = profiles
            .profiles
            .iter()
            .filter(|profile| profile.kind == agent.definition_id())
            .map(|profile| {
                let read = provider.and_then(|row| read_for(row, &profile.id, profile.version));
                DeskAgentProfileSnapshot {
                    model_list: None,
                    models: Vec::new(),
                    efforts: Vec::new(),
                    signed_in: profile.login == Some(ProfileLogin::SignedIn),
                    id: profile.id.clone(),
                    name: profile.name.clone(),
                    refused: refusal(agent, profile),
                    login_blocked: false,
                    cli_default_model: read.and_then(|read| read.cli_default_model.clone()),
                    default_efforts: read
                        .map(|read| default_efforts(&read.model_efforts))
                        .unwrap_or_default(),
                }
            })
            .collect();
        Some(listed)
    }

    pub(super) fn desk_profile_version(&self, agent: AdapterId, id: Option<&str>) -> Option<u64> {
        let id = id?;
        self.machine_profiles(self.node.as_str())?
            .profiles
            .iter()
            .find(|p| p.kind == agent.definition_id() && p.id == id)
            .map(|p| p.version)
    }

    /// Discard choices learned under a different program or account, even
    /// if the profile name and the rest of the agent bar stayed the same.
    pub(super) fn desk_drop_old_choices(&mut self) -> bool {
        let Some(profiles) = self
            .kit_states
            .get(self.node.as_str())
            .and_then(|kit| kit.profiles.as_ref())
            .filter(|p| p.state == crate::model::ProfilesState::Listed)
        else {
            return false;
        };
        let list = &mut self.desk.stored.profile_choices;
        let before = list.len();
        list.retain(|(agent, known)| {
            profiles.profiles.iter().any(|p| {
                p.kind == agent.definition_id()
                    && Some(p.id.as_str()) == known.profile.as_deref()
                    && Some(p.version) == known.profile_version
            })
        });
        before != list.len()
    }

    /// Why a bot's session of `agent` cannot open in the profile `id` now;
    /// none when it can. The built-in default always can, and so does none.
    /// Before the machine's first list nothing is judged: the seat's start
    /// asks the machine itself (`launch::resolve`), which refuses a profile
    /// it does not have by name, so a list not read yet never reads as gone.
    pub(super) fn desk_profile_refusal(
        &self,
        agent: AdapterId,
        id: Option<&str>,
    ) -> Option<DeskProfileRefusal> {
        let id = id.filter(|id| !ProfileId((*id).to_owned()).is_default())?;
        let profiles = self.machine_profiles(self.node.as_str())?;
        let listed = Some(profiles)
            .filter(|profiles| profiles.state != crate::model::ProfilesState::Unsupported)
            .and_then(|profiles| {
                profiles
                    .profiles
                    .iter()
                    .find(|profile| profile.kind == agent.definition_id() && profile.id == id)
            });
        match listed {
            Some(profile) => refusal(agent, profile),
            None => Some(DeskProfileRefusal::Gone),
        }
    }

    /// The profile of `agent` that `given` names, by its id or by its name
    /// on this machine, as a pick keeps it (its id; none for the built-in
    /// one); a name this machine does not list stays as given, and a post
    /// in it is refused as gone by the one judgment.
    pub(in crate::runtime) fn desk_profile_named(
        &self,
        agent: AdapterId,
        given: Option<String>,
    ) -> Option<String> {
        let given = kept(given)?;
        let Some(profiles) = self.machine_profiles(self.node.as_str()) else {
            return Some(given);
        };
        let ours = || {
            profiles
                .profiles
                .iter()
                .filter(|profile| profile.kind == agent.definition_id())
        };
        if ours().any(|profile| profile.id == given) {
            return Some(given);
        }
        Some(
            ours()
                .find(|profile| profile.name == given)
                .map_or(given, |profile| profile.id.clone()),
        )
    }

    /// The name this machine lists `agent`'s profile `id` under, else its id.
    pub(super) fn desk_profile_name(&self, agent: AdapterId, id: &str) -> String {
        crate::launch::listed(
            agent.as_str(),
            &ProfileId(id.to_owned()),
            self.machine_profiles(self.node.as_str()),
        )
        .map_or_else(|| id.to_owned(), |(_, name)| name)
    }

    /// The start a seat of `agent` makes for the profile `id`: the built-in
    /// default for none, else the profile by the name this machine lists it
    /// under, which a refusal names; one it no longer lists is named by the
    /// name it was picked under (`known`), else its id, and its machine
    /// refuses it as gone (`launch::resolve`).
    pub(super) fn desk_launch_request(
        &self,
        agent: AdapterId,
        id: Option<&str>,
        known: Option<&str>,
    ) -> crate::launch::Request {
        let kind = agent.as_str();
        let profile = id.map(|id| {
            let id = ProfileId(id.to_owned());
            crate::launch::listed(kind, &id, self.machine_profiles(self.node.as_str()))
                .unwrap_or_else(|| {
                    let name = known.map_or_else(|| id.0.clone(), str::to_owned);
                    (id.clone(), name)
                })
        });
        crate::launch::Request::new(kind, profile)
    }
}

/// The profile id a pick names, as a selection keeps it: none for the
/// built-in default, by its id or by none.
pub(in crate::runtime) fn kept(id: Option<String>) -> Option<String> {
    id.filter(|id| !ProfileId(id.clone()).is_default())
}

/// Why a bot's session of `agent` cannot open in `profile`, a profile of
/// that agent this machine lists: one a start may not take now, one whose
/// account its node found signed out, and one whose own program the agent's
/// bot process has no place for.
fn refusal(agent: AdapterId, profile: &ProfileSnapshot) -> Option<DeskProfileRefusal> {
    if !profile.startable {
        return Some(DeskProfileRefusal::Removing);
    }
    if profile.login == Some(ProfileLogin::SignedOut) {
        return Some(DeskProfileRefusal::SignedOut);
    }
    // The same places `hide_desk::adapter::launch` puts a program in: a
    // vendor's adapter takes one file, which a program that starts with
    // words (npm's Windows launcher) cannot be.
    let fits = match agent.program_slot() {
        hide_desk::adapter::ProgramSlot::Process => true,
        hide_desk::adapter::ProgramSlot::Variable(_) => !profile.program_words,
    };
    if profile.program.is_some() && !fits {
        return Some(DeskProfileRefusal::Program);
    }
    None
}

#[cfg(test)]
pub(in crate::runtime::desk) mod tests {
    use hide_agent_adapter::ProfileId;
    use hide_desk::AdapterId;
    use hide_node_link::profiles::{ListedProfile, ProfileList, ProfileLogin};
    use serde_json::json;

    use super::super::tests::{event, items, opened, runtime, say, sent};
    use crate::model::{DeskItem, DeskProfileRefusal};
    use crate::runtime::Runtime;

    /// A profile of `agent` this machine lists, by `id` and `name`.
    pub(in crate::runtime::desk) fn profile(
        agent: AdapterId,
        id: &str,
        name: &str,
    ) -> ListedProfile {
        ListedProfile {
            id: ProfileId(id.into()),
            kind: agent.definition_id().into(),
            name: name.into(),
            account: None,
            program: None,
            env_keys: Vec::new(),
            empty_env_keys: Vec::new(),
            env: None,
            version: 1,
            removing: false,
            place: None,
            login: Some(ProfileLogin::SignedIn),
            account_variables: Vec::new(),
            account_key: None,
            program_words: false,
            shares: false,
        }
    }

    /// This machine's profiles are `profiles`, as its node lists them.
    pub(in crate::runtime::desk) fn listed(runtime: &mut Runtime, profiles: Vec<ListedProfile>) {
        let node = runtime.node.as_str().to_owned();
        let mut kit = runtime.kit_state(&node);
        kit.profiles = Some(crate::model::ProfilesSnapshot::from_list(&ProfileList {
            version: 1,
            profiles,
            ..Default::default()
        }));
        runtime.set_kit_state(&node, kit);
    }

    fn refusal_of(runtime: &Runtime, agent: AdapterId, id: &str) -> Option<DeskProfileRefusal> {
        let desk = runtime.snapshot.desk.as_ref().expect("Desk's section");
        desk.agents
            .iter()
            .find(|row| row.id == agent)
            .expect("the agent's row")
            .profiles
            .as_ref()
            .expect("the machine's list was read")
            .iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("{agent:?} lists no {id}"))
            .refused
    }

    /// A box on another profile marks what that profile's own account runs
    /// by default. No screen asks for it: the core reads the list of a
    /// profile it has not read, and again once the profile was edited.
    #[test]
    fn a_profile_s_own_default_is_read_unasked_and_again_after_an_edit() {
        use crate::model::{BackgroundAiModelEfforts, BackgroundAiProfileModels};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let agents: Vec<_> = hide_ai::PROVIDERS
            .iter()
            .map(|provider| (provider.agent(), "ready", true))
            .collect();
        runtime.ingest_background_ai(super::super::tests::read(&agents));
        assert!(!runtime.ai_request().observing, "every list was read");

        let work = profile(AdapterId::CLAUDE, "p-work", "work");
        listed(&mut runtime, vec![work.clone()]);
        assert!(runtime.ai_request().observing, "a new profile's was not");
        let mut said = super::super::tests::read(&agents);
        said.providers
            .iter_mut()
            .find(|row| row.agent == "claude-code")
            .unwrap()
            .profile_models = vec![BackgroundAiProfileModels {
            profile: "p-work".into(),
            version: 1,
            models: vec!["opus".into(), "sonnet".into()],
            cli_default_model: Some("sonnet".into()),
            model_efforts: [(
                "sonnet".to_owned(),
                BackgroundAiModelEfforts {
                    default: Some("high".into()),
                    takes: None,
                },
            )]
            .into(),
            ..Default::default()
        }];
        runtime.ingest_background_ai(said);
        assert!(!runtime.ai_request().observing, "read once");
        let default_of = |runtime: &Runtime| {
            let desk = runtime.snapshot.desk.as_ref().unwrap();
            let claude = desk.agents.iter().find(|row| row.id == AdapterId::CLAUDE);
            let work = &claude.unwrap().profiles.as_ref().unwrap()[0];
            (
                work.cli_default_model.clone(),
                work.default_efforts.get("sonnet").cloned(),
            )
        };
        assert_eq!(
            default_of(&runtime),
            (Some("sonnet".to_owned()), Some("high".to_owned()))
        );

        listed(&mut runtime, vec![ListedProfile { version: 2, ..work }]);
        assert!(
            runtime.ai_request().observing,
            "an edited one is read again"
        );
        assert_eq!(
            default_of(&runtime),
            (None, None),
            "what it said before the edit is not its default"
        );
    }

    /// with-hide/hide#3823, review round 1 (1): what the session a thread
    /// dropped for another profile ran with is no one's: a read of the old
    /// process that lands after the switch, or after switching back, leaves
    /// the bar at the default.
    #[test]
    fn a_profile_switch_leaves_the_dropped_session_s_model_to_no_one() {
        use super::super::seat::SeatReport;
        use super::super::tests::session_choice;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude"})
        ));
        assert!(say(&mut runtime, json!({"text": "first"})));
        sent(&received);
        let grant = opened(&mut runtime, AdapterId::CLAUDE);
        let told = |runtime: &mut Runtime| {
            runtime.test_seat_report(SeatReport::Choice {
                grant,
                thread: 1,
                choice: session_choice(
                    json!({"model": "claude-opus-5-5"}),
                    json!({"model": {"after": true}}),
                ),
            })
        };
        assert!(told(&mut runtime));
        assert!(runtime.desk.threads.choice(1).is_some());
        for profile in ["p-work", "default"] {
            assert!(event(
                &mut runtime,
                "desk_select",
                json!({"thread": 1, "profile": profile})
            ));
            assert_eq!(runtime.desk.threads.choice(1), None, "{profile}");
            assert!(!told(&mut runtime), "{profile}");
            assert_eq!(
                super::super::tests::page(&runtime).choice,
                crate::model::ThreadChoice::default(),
                "{profile}"
            );
        }
    }

    /// c2: for every agent with profiles, the box lists each with the one
    /// judgment, a profile a bot cannot take is refused with its reason on a
    /// pick and on a post, and nothing falls back to the built-in default.
    #[test]
    fn every_agent_s_profiles_are_listed_with_why_a_bot_cannot_take_them_and_refused_by_it() {
        for agent in AdapterId::all() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = runtime(root.path());
            let out = ListedProfile {
                login: Some(ProfileLogin::SignedOut),
                ..profile(agent, "p-out", "out")
            };
            let wrapped = ListedProfile {
                program: Some("/opt/wrap/agent".into()),
                ..profile(agent, "p-wrapped", "wrapped")
            };
            let going = ListedProfile {
                removing: true,
                ..profile(agent, "p-going", "going")
            };
            listed(
                &mut runtime,
                vec![profile(agent, "p-work", "work"), out, wrapped, going],
            );

            assert_eq!(refusal_of(&runtime, agent, "p-work"), None, "{agent:?}");
            assert_eq!(
                refusal_of(&runtime, agent, "p-out"),
                Some(DeskProfileRefusal::SignedOut)
            );
            assert_eq!(
                refusal_of(&runtime, agent, "p-going"),
                Some(DeskProfileRefusal::Removing)
            );
            // Every agent's bot process has a place for a profile's program.
            assert_eq!(refusal_of(&runtime, agent, "p-wrapped"), None, "{agent:?}");
            assert_eq!(
                runtime.desk_profile_refusal(agent, Some("p-elsewhere")),
                Some(DeskProfileRefusal::Gone)
            );
            assert_eq!(runtime.desk_profile_refusal(agent, Some("default")), None);
            assert_eq!(runtime.desk_profile_refusal(agent, None), None);

            // A refused pick leaves the box as it was, never on the default.
            assert!(event(
                &mut runtime,
                "desk_select",
                json!({"agent": agent.as_str(), "profile": "p-work"})
            ));
            assert_eq!(
                runtime.desk_selection("hide").profile.as_deref(),
                Some("p-work")
            );
            for refused in ["p-out", "p-going", "p-elsewhere"] {
                assert!(!event(
                    &mut runtime,
                    "desk_select",
                    json!({"profile": refused})
                ));
                assert_eq!(
                    runtime.desk_selection("hide").profile.as_deref(),
                    Some("p-work"),
                    "{agent:?} {refused}"
                );
            }

            // The post takes the box's profile, and its seat opens in it.
            assert!(say(&mut runtime, json!({"text": "hello"})));
            let line = runtime.desk.threads.line(1).expect("thread 1");
            assert_eq!(line.profile.as_deref(), Some("p-work"));
            let send = sent(&received);
            assert_eq!(send.profile.target.profile, ProfileId("p-work".into()));
            assert_eq!(send.profile.target.kind, agent.as_str());
            assert_eq!(
                send.profile.profile().map(|(_, name)| name).as_deref(),
                Some("work")
            );

            // A profile that turned unfit since refuses the next post by
            // name rather than opening it in another account.
            listed(
                &mut runtime,
                vec![ListedProfile {
                    login: Some(ProfileLogin::SignedOut),
                    ..profile(agent, "p-work", "work")
                }],
            );
            let post = serde_json::from_value(json!({"send": {"text": "another"}})).unwrap();
            let refused = runtime
                .desk_thread_call(post, crate::product_analytics::ActiveSurface::Desktop)
                .err();
            assert!(
                refused
                    .as_deref()
                    .is_some_and(|code| code.contains("profile_signed_out")),
                "{agent:?} {refused:?}"
            );
        }
    }

    /// c1: a bot's own profile is remembered as its model is, and its box
    /// goes back to it after a post; another agent's pick leaves no profile
    /// of the first behind.
    #[test]
    fn a_bot_remembers_its_profile_as_its_model_and_a_new_agent_drops_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = runtime(root.path());
        listed(
            &mut runtime,
            vec![
                profile(AdapterId::CLAUDE, "p-work", "work"),
                profile(AdapterId::CODEX, "p-codex", "codex-work"),
            ],
        );
        let edit = |runtime: &mut Runtime, payload: serde_json::Value| {
            runtime.desk_bot_edit(serde_json::from_value(payload).unwrap())
        };
        assert!(
            edit(
                &mut runtime,
                json!({"id": "hide", "agent": "claude", "profile": "p-work", "model": "opus"})
            )
            .is_ok()
        );
        let own = runtime.desk_bot_own("hide");
        assert_eq!(own.profile.as_deref(), Some("p-work"));
        assert_eq!(
            runtime.desk_selection("hide"),
            &own,
            "the box takes it (D-10)"
        );
        let bot = &runtime.snapshot.desk.as_ref().unwrap().bots[0];
        assert_eq!(bot.profile.as_deref(), Some("p-work"));

        // The box picks another agent: its profile is that agent's, or none.
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "codex"})
        ));
        assert_eq!(runtime.desk_selection("hide").profile, None);
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "codex", "profile": "p-codex"})
        ));
        assert_eq!(
            runtime.desk_selection("hide").profile.as_deref(),
            Some("p-codex")
        );
        // The built-in one by its id is no profile.
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"profile": "default"})
        ));
        assert_eq!(runtime.desk_selection("hide").profile, None);

        // A profile a bot cannot take is refused on the bot's settings too.
        listed(
            &mut runtime,
            vec![ListedProfile {
                login: Some(ProfileLogin::SignedOut),
                ..profile(AdapterId::CLAUDE, "p-out", "out")
            }],
        );
        assert_eq!(
            edit(&mut runtime, json!({"id": "hide", "profile": "p-out"})).err(),
            Some("profile_signed_out")
        );
        assert_eq!(
            runtime.desk_bot_own("hide").profile.as_deref(),
            Some("p-work")
        );
    }

    /// c1: a thread switched to another profile mid-conversation keeps it
    /// for its next turn, which opens a new session carrying the
    /// conversation, as a session that could not be loaded again does; the
    /// conversation says so. A profile a bot cannot take is refused.
    #[test]
    fn a_thread_switched_to_another_profile_carries_its_conversation_into_a_new_session() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        listed(
            &mut runtime,
            vec![
                profile(AdapterId::CLAUDE, "p-work", "work"),
                ListedProfile {
                    login: Some(ProfileLogin::SignedOut),
                    ..profile(AdapterId::CLAUDE, "p-out", "out")
                },
            ],
        );
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude"})
        ));
        assert!(say(&mut runtime, json!({"text": "first"})));
        let first = sent(&received);
        assert!(first.profile.target.profile.is_default());
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(super::super::seat::SeatReport::TurnEnded {
            tag: first.tag,
            outcome: super::super::seat::TurnOutcome::Done,
        });
        assert!(runtime.desk.threads.line(1).unwrap().session.is_some());

        assert!(!event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "profile": "p-out"})
        ));
        assert_eq!(runtime.desk.threads.line(1).unwrap().profile, None);

        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "profile": "p-work"})
        ));
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(line.profile.as_deref(), Some("p-work"));
        assert_eq!(line.session, None);
        assert!(matches!(
            items(&runtime).last(),
            Some(DeskItem::Profile { name: Some(name), .. }) if name == "work"
        ));
        // The same pick again changes nothing.
        assert!(!event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "profile": "p-work"})
        ));

        // The next turn opens in the new profile, carrying what was said,
        // though the seat still holds the process of the old one.
        assert!(say(&mut runtime, json!({"text": "second"})));
        let second = sent(&received);
        assert_eq!(second.profile.target.profile, ProfileId("p-work".into()));
        assert_eq!(second.resume, None);
        assert!(
            second
                .fresh_words(&runtime)
                .as_deref()
                .is_some_and(|carried| carried.contains("first")),
            "{:?}",
            second.fresh_words(&runtime)
        );
        assert_eq!(runtime.desk.test_seat().profile.as_deref(), Some("p-work"));
        let page = super::super::tests::page(&runtime);
        assert_eq!(page.profile.as_deref(), Some("p-work"));
    }

    use super::super::seat::{SeatReport, TurnOutcome};
    use super::super::tests::{send, sent as sent_order};
    use crate::model::{DeskNotice, DeskThreadBlocked};
    use hide_desk::session::OpenError;

    fn post(runtime: &mut Runtime, text: &str) -> bool {
        send(runtime, None, json!({"text": text}))
    }

    /// Review round 1, S1: each profile is its own account. A sign-in
    /// refused in a profile holds that profile's threads alone, names the
    /// profile, leaves the built-in account's word and threads as they are,
    /// and a restart in it frees it.
    #[test]
    fn a_sign_in_refused_in_one_profile_holds_only_that_profile_s_threads() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "profile": "p-work"})
        ));
        assert!(post(&mut runtime, "in work"));
        let work = sent_order(&received);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: OpenError::Login,
            turn: work.tag,
        });
        let blocked = |runtime: &Runtime, thread: u64| {
            runtime.desk_thread_blocked(runtime.desk.threads.line(thread).unwrap())
        };
        assert_eq!(blocked(&runtime, 1), Some(DeskThreadBlocked::SignedOut));
        assert!(items(&runtime).iter().any(|item| matches!(
            item,
            DeskItem::Notice { notice: DeskNotice::ProfileLoginNeeded, detail: Some(name), .. } if name == "work"
        )));
        let signed_in = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk
                .as_ref()
                .unwrap()
                .agents
                .iter()
                .find(|agent| agent.id == AdapterId::CLAUDE)
                .and_then(|agent| agent.signed_in)
        };
        assert_ne!(
            signed_in(&runtime),
            Some(false),
            "the built-in account reads as it did"
        );
        // The bar says it of the refused profile, which its list reads signed in.
        let bar_profile = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk
                .as_ref()
                .unwrap()
                .agents
                .iter()
                .find(|agent| agent.id == AdapterId::CLAUDE)
                .and_then(|agent| agent.profiles.as_ref())
                .and_then(|profiles| profiles.iter().find(|one| one.id == "p-work"))
                .map(|one| (one.refused, one.login_blocked))
        };
        assert_eq!(bar_profile(&runtime), Some((None, true)));

        // A thread in the built-in account is not held by the profile's sign-in.
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "profile": "default"})
        ));
        assert!(post(&mut runtime, "built in"));
        assert_eq!(runtime.desk.threads.line(2).unwrap().profile, None);
        assert_eq!(blocked(&runtime, 2), None);

        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        assert_eq!(blocked(&runtime, 1), None);
        assert_eq!(bar_profile(&runtime), Some((None, false)));
    }

    /// A reply can wait for its account. A signed-out profile still
    /// starts no process and never falls back to the default one.
    #[test]
    fn a_reply_in_a_thread_whose_profile_signed_out_waits_for_that_profile() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "profile": "p-work"})
        ));
        assert!(say(&mut runtime, json!({"text": "first"})));
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        listed(
            &mut runtime,
            vec![ListedProfile {
                login: Some(ProfileLogin::SignedOut),
                ..profile(AdapterId::CLAUDE, "p-work", "work")
            }],
        );
        let call =
            serde_json::from_value(json!({"send": {"text": "second", "thread": 1}})).unwrap();
        runtime
            .desk_thread_call(call, crate::product_analytics::ActiveSurface::Desktop)
            .unwrap();
        assert_eq!(runtime.desk.threads.line(1).unwrap().queued, 1);
        assert!(received.try_iter().all(|order| !matches!(
            order,
            super::super::worker::Order::Seat(_, super::super::seat::SeatOrder::Send(_))
        )));
        listed(
            &mut runtime,
            vec![ListedProfile {
                login: Some(ProfileLogin::Unknown),
                ..profile(AdapterId::CLAUDE, "p-work", "work")
            }],
        );
        assert_eq!(runtime.desk.threads.line(1).unwrap().queued, 1);
        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        assert_eq!(sent(&received).text, "second");
        assert_eq!(
            runtime.desk.threads.line(1).unwrap().profile.as_deref(),
            Some("p-work")
        );
    }

    /// Review round 1, O3: before the machine's first list nothing is
    /// judged: the box names no list, a pick and a post go, and the seat's
    /// start asks the machine for the profile by its id.
    #[test]
    fn a_profile_list_not_read_yet_is_not_read_as_gone() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "profile": "p-work"})
        ));
        let row = runtime
            .snapshot
            .desk
            .as_ref()
            .unwrap()
            .agents
            .iter()
            .find(|agent| agent.id == AdapterId::CLAUDE)
            .unwrap()
            .profiles
            .clone();
        assert_eq!(row, None);
        assert!(post(&mut runtime, "hi"));
        assert_eq!(
            sent(&received).profile.target.profile,
            ProfileId("p-work".into())
        );
    }

    /// Review round 1, verify: a program that starts with words on its
    /// machine (npm's Windows launcher) cannot be the one file a vendor's
    /// adapter takes, so the box refuses it there; an agent whose process
    /// the program replaces takes it.
    #[test]
    fn a_program_that_starts_with_words_is_refused_where_the_agent_takes_one_file() {
        use hide_desk::adapter::ProgramSlot;
        for agent in AdapterId::all() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, _received) = runtime(root.path());
            listed(
                &mut runtime,
                vec![
                    ListedProfile {
                        program: Some("C:/npm/agent.cmd".into()),
                        program_words: true,
                        shares: false,
                        ..profile(agent, "p-npm", "npm")
                    },
                    ListedProfile {
                        program: Some("C:/bin/agent.exe".into()),
                        ..profile(agent, "p-exe", "exe")
                    },
                ],
            );
            let (worded, plain) = match agent.program_slot() {
                ProgramSlot::Variable(_) => (Some(DeskProfileRefusal::Program), None),
                ProgramSlot::Process => (None, None),
            };
            assert_eq!(refusal_of(&runtime, agent, "p-npm"), worded, "{agent:?}");
            assert_eq!(refusal_of(&runtime, agent, "p-exe"), plain, "{agent:?}");
        }
    }

    /// Review round 1, M1: a thread switched to another profile while its
    /// session was opening keeps nothing of the session the old one opened.
    #[test]
    fn a_session_opened_in_the_old_profile_after_a_switch_is_not_kept() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude"})
        ));
        assert!(say(&mut runtime, json!({"text": "first"})));
        let _first = sent(&received);
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "profile": "p-work"})
        ));
        opened(&mut runtime, AdapterId::CLAUDE);
        assert_eq!(runtime.desk.threads.line(1).unwrap().session, None);
    }

    /// Review round 1, O7: an automation's pick names a profile by its id
    /// (the form) or by its name (the command line); either is kept as the
    /// id, the built-in one as none, and a name not listed as given.
    #[test]
    fn a_pick_names_a_profile_by_id_or_by_name() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = runtime(root.path());
        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        let named =
            |given: &str| runtime.desk_profile_named(AdapterId::CLAUDE, Some(given.to_owned()));
        assert_eq!(named("work").as_deref(), Some("p-work"));
        assert_eq!(named("p-work").as_deref(), Some("p-work"));
        assert_eq!(named("default"), None);
        assert_eq!(named("other").as_deref(), Some("other"));
    }

    /// Review round 1, M2: a thread names a profile removed since by the
    /// name it was picked under, never by its id.
    #[test]
    fn a_removed_profile_is_named_by_the_name_it_was_picked_under() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "profile": "p-work"})
        ));
        assert!(say(&mut runtime, json!({"text": "first"})));
        let _first = sent(&received);
        listed(&mut runtime, Vec::new());
        let line = runtime.desk.threads.line(1).unwrap();
        let request = runtime.desk_launch_request(
            AdapterId::CLAUDE,
            line.profile.as_deref(),
            line.profile_name.as_deref(),
        );
        assert_eq!(
            request.profile().map(|(_, name)| name).as_deref(),
            Some("work")
        );
    }
}
