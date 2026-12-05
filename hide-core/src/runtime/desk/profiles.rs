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

impl Runtime {
    /// The profiles of `agent` this machine lists besides its built-in one,
    /// in the machine's order, each with why a bot cannot take it now; none
    /// on a machine whose node keeps no profiles.
    pub(super) fn desk_agent_profiles(&self, agent: AdapterId) -> Vec<DeskAgentProfileSnapshot> {
        let Some(profiles) = self.machine_profiles(self.node.as_str()) else {
            return Vec::new();
        };
        if profiles.state == crate::model::ProfilesState::Unsupported {
            return Vec::new();
        }
        profiles
            .profiles
            .iter()
            .filter(|profile| profile.kind == agent.catalog().id)
            .map(|profile| DeskAgentProfileSnapshot {
                id: profile.id.clone(),
                name: profile.name.clone(),
                refused: refusal(agent, profile),
            })
            .collect()
    }

    /// Why a bot's session of `agent` cannot open in the profile `id` now;
    /// none when it can. The built-in default always can, and so does none.
    pub(super) fn desk_profile_refusal(
        &self,
        agent: AdapterId,
        id: Option<&str>,
    ) -> Option<DeskProfileRefusal> {
        let id = id.filter(|id| !ProfileId((*id).to_owned()).is_default())?;
        let listed = self
            .machine_profiles(self.node.as_str())
            .filter(|profiles| profiles.state != crate::model::ProfilesState::Unsupported)
            .and_then(|profiles| {
                profiles
                    .profiles
                    .iter()
                    .find(|profile| profile.kind == agent.catalog().id && profile.id == id)
            });
        match listed {
            Some(profile) => refusal(agent, profile),
            None => Some(DeskProfileRefusal::Gone),
        }
    }

    /// The start a seat of `agent` makes for the profile `id`: the built-in
    /// default for none, else the profile by the name this machine lists it
    /// under, which a refusal names; one it no longer lists is named by its
    /// id, and its machine refuses it as gone (`launch::resolve`).
    pub(super) fn desk_launch_request(
        &self,
        agent: AdapterId,
        id: Option<&str>,
    ) -> crate::launch::Request {
        let kind = agent.as_str();
        let profile = id.map(|id| {
            let id = ProfileId(id.to_owned());
            crate::launch::listed(kind, &id, self.machine_profiles(self.node.as_str()))
                .unwrap_or_else(|| (id.clone(), id.0.clone()))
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
    if profile.program.is_some() && agent.program_slot().is_none() {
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
            kind: agent.catalog().id.into(),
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
            .iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("{agent:?} lists no {id}"))
            .refused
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
            // Codex's adapter runs Codex itself, so no program takes its
            // place; every other agent's bot process has a place for one.
            assert_eq!(
                refusal_of(&runtime, agent, "p-wrapped"),
                (agent == AdapterId::CODEX).then_some(DeskProfileRefusal::Program),
                "{agent:?}"
            );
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
                .carried
                .as_deref()
                .is_some_and(|carried| carried.contains("first")),
            "{:?}",
            second.carried
        );
        assert_eq!(runtime.desk.test_seat().profile.as_deref(), Some("p-work"));
        let page = super::super::tests::page(&runtime);
        assert_eq!(page.profile.as_deref(), Some("p-work"));
    }
}
