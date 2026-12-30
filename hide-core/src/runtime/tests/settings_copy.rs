//! Copying one machine's settings onto another (mission-121), between two
//! cores: a MacBook that opens a Mac mini, whose Settings a view of the Mac
//! mini shows in the MacBook's window. The Mac mini asks the MacBook's core
//! for its settings, previews each item against its own and writes the
//! chosen ones by their own Settings' methods.

use super::core_letters::{Pair, mac_key, mini_key};
use super::*;
use crate::model::{ProfileSnapshot, ProfilesSnapshot, ProfilesState};
use crate::runtime::look::LookScreen;
use crate::settings_copy::{CopyState, Item, Outcome, SettingsCopy};
use serde_json::json;
use std::sync::mpsc;

const WITHIN: Duration = Duration::from_secs(5);

fn event(kind: &str, payload: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"schema_version": SCHEMA_VERSION, "kind": kind, "payload": payload}))
        .unwrap()
}

/// The Mac mini runs its workers and says when one moved its state.
fn announced(pair: &Pair) -> mpsc::Receiver<()> {
    let (moved, announced) = mpsc::channel();
    let runtime = Arc::downgrade(&pair.mini.runtime);
    pair.mini.runtime.lock().unwrap().install_worker_context(
        runtime,
        ChangeNotifier::announcing(move || {
            let _ = moved.send(());
        }),
    );
    announced
}

/// The event as the view of the Mac mini the MacBook shows sends it.
fn from_view(pair: &Pair, kind: &str, payload: serde_json::Value) {
    pair.mini
        .runtime
        .lock()
        .unwrap()
        .dispatch_json_from(&event(kind, payload), LookScreen::View(mac_key()));
}

fn copy(pair: &Pair) -> Option<SettingsCopy> {
    let runtime = pair.mini.runtime.lock().unwrap();
    runtime
        .snapshot
        .status
        .settings_copy
        .get(&mac_key())
        .cloned()
}

fn row(copy: &SettingsCopy, item: Item) -> (bool, Option<Outcome>) {
    let row = copy.rows.iter().find(|row| row.item == item).unwrap();
    (row.same, row.outcome)
}

/// The copy once a worker left it as `done` says. A notice only says to look
/// again: one may be an earlier step's, and the worker may have settled before
/// anything waited.
fn settled(
    pair: &Pair,
    announced: &mpsc::Receiver<()>,
    done: impl Fn(&SettingsCopy) -> bool,
) -> SettingsCopy {
    loop {
        if let Some(copy) = copy(pair).filter(&done) {
            return copy;
        }
        announced.recv_timeout(WITHIN).expect("the worker settled");
    }
}

/// The view asks, and the worker settles the preview.
fn previewed(pair: &Pair, announced: &mpsc::Receiver<()>) -> SettingsCopy {
    let asked = {
        // Read under the event's own lock: the worker may settle right after.
        let mut mini = pair.mini.runtime.lock().unwrap();
        mini.dispatch_json_from(
            &event("settings_copy_ask", json!({})),
            LookScreen::View(mac_key()),
        );
        mini.snapshot.status.settings_copy[&mac_key()].state
    };
    assert_eq!(asked, CopyState::Asking);
    settled(pair, announced, |copy| copy.state != CopyState::Asking)
}

fn profile(name: &str, variables: &[&str]) -> ProfileSnapshot {
    ProfileSnapshot {
        id: format!("p-{name}"),
        kind: "claude-code".to_owned(),
        name: name.to_owned(),
        account: Some(format!("/Users/me/accounts/{name}")),
        program: None,
        env_keys: variables.iter().map(|name| (*name).to_owned()).collect(),
        empty_env_keys: Vec::new(),
        version: 1,
        install: None,
        folder: None,
        hook: None,
        skill: None,
        login: None,
        wrapper_folder: false,
        startable: true,
        account_key: None,
        program_words: false,
        shares: false,
        account_variables: vec![(
            "CLAUDE_CONFIG_DIR".to_owned(),
            "/Users/me/accounts/sk-a-value-never-sent".to_owned(),
        )],
    }
}

#[test]
fn a_machine_hands_its_settings_only_to_a_machine_it_opens_and_never_a_variables_value() {
    let pair = Pair::start();
    // A folder under the MacBook's home crosses as `~/…`, so it names the
    // same place under the Mac mini's; one elsewhere crosses as it is.
    let home = std::env::temp_dir().join("me");
    let shared = std::env::temp_dir().join("shared").display().to_string();
    {
        let mut mac = pair.mac.runtime.lock().unwrap();
        mac.home_path = Some(home.clone());
        mac.home_real = None;
        let node = mac.node.to_string();
        let mut kit = mac.kit_state(&node);
        let mut work = profile("work", &["ANTHROPIC_API_KEY"]);
        work.account = Some(home.join("accounts").join("work").display().to_string());
        let mut elsewhere = profile("shared", &[]);
        elsewhere.account = Some(shared.clone());
        kit.profiles = Some(ProfilesSnapshot {
            state: ProfilesState::Listed,
            version: 1,
            profiles: vec![work, elsewhere],
            defaults: Default::default(),
            who: Default::default(),
        });
        mac.kit_states.insert(node, kit);
    }

    // The MacBook opens the Mac mini, so it answers the Mac mini.
    let answer = pair.mac.runtime.lock().unwrap().core_settings(&mini_key());
    let answer = answer.unwrap();
    let settings: crate::settings_copy::Settings = serde_json::from_value(answer.clone()).unwrap();
    let accounts: Vec<(String, Option<String>)> = settings
        .profiles
        .unwrap()
        .into_iter()
        .map(|profile| (profile.name, profile.account))
        .collect();
    assert_eq!(
        accounts,
        vec![
            ("work".to_owned(), Some("~/accounts/work".to_owned())),
            ("shared".to_owned(), Some(shared)),
        ]
    );
    let answer = serde_json::to_string(&answer).unwrap();
    assert!(answer.contains("\"ANTHROPIC_API_KEY\""));
    assert!(answer.contains("\"work\""));
    assert!(!answer.contains("sk-a-value-never-sent"));
    assert!(!answer.contains("CLAUDE_CONFIG_DIR"));

    // The Mac mini opens nothing, so it hands the MacBook nothing.
    assert_eq!(
        pair.mini.runtime.lock().unwrap().core_settings(&mac_key()),
        Err(crate::access::MACHINE_NOT_PERMITTED.to_owned())
    );
    // Nor does the MacBook once only the Mac mini opens it.
    pair.paired(false, true, true);
    assert_eq!(
        pair.mac.runtime.lock().unwrap().core_settings(&mini_key()),
        Err(crate::access::MACHINE_NOT_PERMITTED.to_owned())
    );
}

#[test]
fn a_view_previews_the_other_machines_settings_and_copies_only_the_chosen_items() {
    let pair = Pair::start();
    let announced = announced(&pair);
    {
        let mut mac = pair.mac.runtime.lock().unwrap();
        mac.snapshot.ui_state.conductor_settings.concurrency = 5;
        mac.snapshot.ui_state.agent_sleep_after_hours = Some(4);
    }
    let sleep = pair
        .mini
        .runtime
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .agent_sleep_after_hours;
    assert_ne!(sleep, Some(4));
    let offered = previewed(&pair, &announced);
    assert_eq!(offered.state, CopyState::Offered);
    assert_eq!(row(&offered, Item::Mission), (false, None));
    assert_eq!(row(&offered, Item::SleepAfter), (false, None));
    assert_eq!(row(&offered, Item::IssueLink), (true, None));

    from_view(&pair, "settings_copy_apply", json!({"items": ["mission"]}));
    let applied = copy(&pair).unwrap();
    assert_eq!(applied.state, CopyState::Applied);
    assert_eq!(row(&applied, Item::Mission), (true, Some(Outcome::Copied)));
    // An item not chosen is left as it was.
    assert_eq!(row(&applied, Item::SleepAfter), (false, None));
    let mini = pair.mini.runtime.lock().unwrap();
    assert_eq!(mini.snapshot.ui_state.conductor_settings.concurrency, 5);
    assert_eq!(mini.snapshot.ui_state.agent_sleep_after_hours, sleep);
}

/// The machine's kit agents: each id with whether it is installed and on.
fn kit_agents(runtime: &mut Runtime, agents: &[(&str, bool, bool)]) {
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    kit.agents = agents
        .iter()
        .map(|&(id, installed, enabled)| crate::model::KitAgentSnapshot {
            id: id.to_owned(),
            label: id.to_owned(),
            availability: match installed {
                true => hide_kit::Availability::Available,
                false => hide_kit::Availability::NotInstalled,
            },
            enabled,
            chosen: true,
            skill: crate::model::KitPieceSnapshot {
                state: hide_kit::ComponentState::Installed,
                why: None,
                location: None,
                settings: None,
                repairs: false,
            },
            hook: None,
            partial: false,
            features: Vec::new(),
            sessions: None,
            update: None,
            doc_url: String::new(),
        })
        .collect();
    runtime.set_kit_state(&node, kit);
}

fn listed(runtime: &mut Runtime, profiles: Vec<ProfileSnapshot>) {
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    kit.profiles = Some(ProfilesSnapshot {
        state: ProfilesState::Listed,
        version: 1,
        profiles,
        defaults: Default::default(),
        who: Default::default(),
    });
    runtime.kit_states.insert(node, kit);
}

/// Appearance, Models, Link the issue and the agents' switches are each
/// written by the method their own Settings control uses; a model's
/// profile crosses by its name and lands as this machine's profile of that
/// name, and an agent on there that is not installed here is named.
#[test]
fn appearance_models_issue_link_and_agents_are_written_by_their_own_settings() {
    let pair = Pair::start();
    let announced = announced(&pair);
    {
        let mut mac = pair.mac.runtime.lock().unwrap();
        let ui = &mut mac.snapshot.ui_state;
        ui.color_theme = crate::model::ColorTheme::Neutral;
        ui.theme = crate::model::ThemePreference::Light;
        ui.accent_hex = "#7dd3fc".to_owned();
        ui.font_size = 15.0;
        ui.terminal_font_size = 16.0;
        ui.terminal_font_family = "Menlo".to_owned();
        ui.rail_counts_shown = !ui.rail_counts_shown;
        ui.issue_settings.closes_instruction = !ui.issue_settings.closes_instruction;
        ui.conductor_settings.candidates = vec![crate::missions::Candidate {
            agent: "claude-code".to_owned(),
            profile: Some(hide_agent_adapter::ProfileId("p-work".to_owned())),
            model: None,
            effort: None,
            purpose: "review".to_owned(),
        }];
        listed(&mut mac, vec![profile("work", &[])]);
        kit_agents(
            &mut mac,
            &[
                ("codex", true, true),
                ("grok", true, false),
                // What a Mac on a build before 1.3.0 still lists.
                ("opencode", true, true),
                ("pi", true, true),
            ],
        );
    }
    let (closes_instruction, rail_counts) = {
        let mac = pair.mac.runtime.lock().unwrap();
        (
            mac.snapshot.ui_state.issue_settings.closes_instruction,
            mac.snapshot.ui_state.rail_counts_shown,
        )
    };
    {
        let mut mini = pair.mini.runtime.lock().unwrap();
        let mut work = profile("work", &[]);
        work.id = "mini-work".to_owned();
        listed(&mut mini, vec![work]);
        kit_agents(
            &mut mini,
            &[
                ("codex", true, false),
                ("grok", true, true),
                ("pi", false, false),
            ],
        );
    }

    let offered = previewed(&pair, &announced);
    for item in [
        Item::Appearance,
        Item::Models,
        Item::IssueLink,
        Item::Agents,
    ] {
        assert_eq!(row(&offered, item), (false, None), "{item:?}");
    }
    let agents = offered
        .rows
        .iter()
        .find(|row| row.item == Item::Agents)
        .unwrap();
    assert_eq!(agents.not_installed, ["pi"]);

    from_view(
        &pair,
        "settings_copy_apply",
        json!({"items": ["appearance", "models", "issue_link", "agents"]}),
    );
    let applied = copy(&pair).unwrap();
    for item in [
        Item::Appearance,
        Item::Models,
        Item::IssueLink,
        Item::Agents,
    ] {
        assert_eq!(row(&applied, item).1, Some(Outcome::Copied), "{item:?}");
    }
    let mini = pair.mini.runtime.lock().unwrap();
    let ui = &mini.snapshot.ui_state;
    assert_eq!(ui.color_theme, crate::model::ColorTheme::Neutral);
    assert_eq!(ui.theme, crate::model::ThemePreference::Light);
    assert_eq!(ui.accent_hex, "#7dd3fc");
    assert_eq!((ui.font_size, ui.terminal_font_size), (15.0, 16.0));
    assert_eq!(ui.terminal_font_family, "Menlo");
    assert_eq!(ui.rail_counts_shown, rail_counts);
    assert_eq!(ui.issue_settings.closes_instruction, closes_instruction);
    assert_eq!(
        ui.conductor_settings.candidates[0].profile,
        Some(hide_agent_adapter::ProfileId("mini-work".to_owned()))
    );
    // Codex is switched on and Grok off through the Mac mini's kit, which
    // finishes them; pi and OpenCode are not installed here, so nothing is
    // asked of either.
    let pending = mini.local_kit_pending.as_ref().unwrap();
    assert!(pending.agent_on.contains("codex"));
    assert!(pending.agent_off.contains("grok"));
    for agent in ["pi", "opencode"] {
        assert!(
            !pending.agent_on.contains(agent) && !pending.agent_off.contains(agent),
            "{agent}"
        );
    }
}

/// Labs is written only where Desk runs: a machine without Desk fails the
/// item alone. (Desk's worker is not started in a core test, since it would
/// look at the agents.)
#[test]
fn labs_fails_alone_on_a_machine_that_runs_no_desk() {
    let pair = Pair::start();
    let mut mini = pair.mini.runtime.lock().unwrap();
    mini.snapshot.status.settings_copy.insert(
        mac_key(),
        SettingsCopy {
            state: CopyState::Asking,
            from: None,
            rows: Vec::new(),
            follow_ups: Vec::new(),
            applying: None,
        },
    );
    mini.settle_settings_offer(
        &mac_key(),
        Ok(json!({"labs": {"desk": true}, "issue_link": {"closes_instruction": false}})),
    );
    drop(mini);
    from_view(
        &pair,
        "settings_copy_apply",
        json!({"items": ["labs", "issue_link"]}),
    );
    let applied = copy(&pair).unwrap();
    assert_eq!(row(&applied, Item::Labs).1, Some(Outcome::Failed));
    assert_eq!(row(&applied, Item::IssueLink).1, Some(Outcome::Copied));
}

#[test]
fn an_item_its_owner_refuses_fails_alone_and_the_others_are_copied() {
    let pair = Pair::start();
    let announced = announced(&pair);
    {
        let mut mac = pair.mac.runtime.lock().unwrap();
        mac.snapshot.ui_state.conductor_settings.concurrency = 5;
        // A sleep the Mac mini's Settings offer no choice of.
        mac.snapshot.ui_state.agent_sleep_after_hours = Some(7);
    }
    previewed(&pair, &announced);
    from_view(
        &pair,
        "settings_copy_apply",
        json!({"items": ["sleep_after", "mission"]}),
    );
    let applied = copy(&pair).unwrap();
    assert_eq!(
        row(&applied, Item::SleepAfter),
        (false, Some(Outcome::Failed))
    );
    assert_eq!(row(&applied, Item::Mission), (true, Some(Outcome::Copied)));
    // The refusal is the row's, and no screen's error.
    let mini = pair.mini.runtime.lock().unwrap();
    assert_eq!(mini.snapshot.status.last_error, None);
    drop(mini);

    // Choosing it again tries it again.
    pair.mac
        .runtime
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .agent_sleep_after_hours = Some(4);
    previewed(&pair, &announced);
    from_view(
        &pair,
        "settings_copy_apply",
        json!({"items": ["sleep_after"]}),
    );
    assert_eq!(
        row(&copy(&pair).unwrap(), Item::SleepAfter),
        (true, Some(Outcome::Copied))
    );
}

#[test]
fn no_copy_is_asked_of_an_older_build_from_a_window_of_this_machine_or_by_the_machine_opened() {
    let pair = Pair::start();
    // This machine's own window is no view of another machine.
    pair.mini
        .runtime
        .lock()
        .unwrap()
        .dispatch_json_from(&event("settings_copy_ask", json!({})), LookScreen::Own);
    assert_eq!(copy(&pair), None);

    // The MacBook does not copy from the machine it opens.
    pair.mac.runtime.lock().unwrap().dispatch_json_from(
        &event("settings_copy_ask", json!({})),
        LookScreen::View(mini_key()),
    );
    let mac = pair.mac.runtime.lock().unwrap();
    assert!(mac.snapshot.status.settings_copy.is_empty());
    drop(mac);

    // An older MacBook's hello named no copy.
    let older = event(
        "peer_machines",
        json!({"machines": [{
            "key": mac_key(), "device_id": "macbook", "name": "MacBook",
            "opens": null, "opened_by": "active", "connected": true, "path": "direct",
            "reason": null, "update": null,
        }]}),
    );
    pair.mini.runtime.lock().unwrap().dispatch_json(&older);
    from_view(&pair, "settings_copy_ask", json!({}));
    assert_eq!(copy(&pair), None);
}

#[test]
fn a_copy_is_forgotten_with_its_machines_connection() {
    let pair = Pair::start();
    let announced = announced(&pair);
    previewed(&pair, &announced);
    pair.paired(true, false, false);
    pair.mini.runtime.lock().unwrap().refresh_settings_copy();
    assert_eq!(copy(&pair), None);
}

/// What is left to do on the Mac mini after a copy, as the Mac mini reads
/// it: a copied agent signed out there, a copied profile's variable with no
/// value there, a code host its checkout reads as signed out.
#[test]
fn what_is_left_to_do_is_read_from_what_the_machine_copied_onto_already_knows() {
    let pair = Pair::start();
    let announced = announced(&pair);
    {
        let mut mac = pair.mac.runtime.lock().unwrap();
        let mut ai = hide_ai::AiSettings::default();
        ai.set_runs_on(hide_ai::Item::agent(hide_ai::ProviderId::CODEX));
        mac.ai_settings = Some(ai);
    }
    previewed(&pair, &announced);
    from_view(&pair, "settings_copy_apply", json!({"items": ["hide_ai"]}));
    let mut mini = pair.mini.runtime.lock().unwrap();
    assert_eq!(
        row(
            &mini.snapshot.status.settings_copy[&mac_key()],
            Item::HideAi
        ),
        (true, Some(Outcome::Copied))
    );
    mini.refresh_settings_copy();
    assert_eq!(
        mini.snapshot.status.settings_copy[&mac_key()].follow_ups,
        []
    );

    // Codex reads as signed out here; Claude's sign-in was not read.
    let provider = |agent: &str, state: &str| crate::model::BackgroundAiProviderSnapshot {
        agent: agent.to_owned(),
        state: state.to_owned(),
        ..Default::default()
    };
    mini.background_ai_providers = vec![
        provider("codex", "needs_login"),
        provider("claude-code", "unread"),
    ];
    // A checkout of the Mac mini reads GitHub as signed out.
    let node = mini.node.to_string();
    let workspace = &mut mini.snapshot.navigator.workspaces[0];
    workspace.device_id = node.clone();
    let github = &mut workspace.checkouts[0].github;
    github.failure_category = Some(hide_node_link::gh::GithubFailureCategory::NotLoggedIn);
    github.host = Some(crate::code_host::declaration(&crate::github::host::GITHUB));
    let sign_in = github.host.as_ref().unwrap().access.sign_in.clone();
    // The copy also wrote a profile whose variable has no value here.
    let mut kit = mini.kit_state(&node);
    let mut work = profile("work", &["ANTHROPIC_API_KEY", "PROXY"]);
    work.empty_env_keys = vec!["ANTHROPIC_API_KEY".to_owned()];
    kit.profiles = Some(ProfilesSnapshot {
        state: ProfilesState::Listed,
        version: 1,
        profiles: vec![work],
        defaults: Default::default(),
        who: Default::default(),
    });
    mini.kit_states.insert(node, kit);
    let copy = mini
        .snapshot
        .status
        .settings_copy
        .get_mut(&mac_key())
        .unwrap();
    copy.from.as_mut().unwrap().profiles = Some(vec![crate::settings_copy::Profile {
        agent: "claude-code".to_owned(),
        name: "work".to_owned(),
        account: None,
        program: None,
        variables: vec!["ANTHROPIC_API_KEY".to_owned(), "PROXY".to_owned()],
    }]);
    copy.rows.push(crate::settings_copy::CopyRow {
        item: Item::Profiles,
        same: true,
        outcome: Some(Outcome::Copied),
        not_installed: Vec::new(),
        not_copied: Vec::new(),
        failure: None,
    });

    mini.refresh_settings_copy();
    use crate::settings_copy::FollowUp;
    assert_eq!(
        mini.snapshot.status.settings_copy[&mac_key()].follow_ups,
        [
            FollowUp::AgentSignIn {
                agent: "codex".to_owned()
            },
            FollowUp::ProfileVariable {
                agent: "claude-code".to_owned(),
                profile: "work".to_owned(),
                variable: "ANTHROPIC_API_KEY".to_owned(),
            },
            FollowUp::CodeHostSignIn {
                host: "github".to_owned(),
                command: sign_in,
            },
        ]
    );
}

/// Every agent Hide AI can find signed out says how it signs in, so a
/// follow-up never names an agent without the line that signs it in.
#[test]
fn every_agent_hide_ai_reads_the_sign_in_of_names_its_sign_in_line() {
    for provider in hide_ai::PROVIDERS {
        let definition = hide_agent_adapter::definition::builtin(provider.agent()).unwrap();
        assert!(
            definition.sign_in.is_some(),
            "{} names no [sign_in]",
            provider.agent()
        );
    }
}

/// One item of a machine's store as its report lists it.
fn stored(
    kind: hide_kit::store::ItemKind,
    name: &str,
    source: hide_kit::store::Source,
    digest: &str,
    empty_keys: &[&str],
) -> hide_kit::store::ItemReport {
    hide_kit::store::ItemReport {
        id: format!(
            "{}:{name}",
            serde_json::to_value(kind).unwrap().as_str().unwrap()
        ),
        kind,
        name: name.to_owned(),
        owner: None,
        source,
        version: hide_kit::store::Version::Copy,
        update: None,
        on: true,
        off_for: Default::default(),
        folder_missing: false,
        description: None,
        files: Vec::new(),
        server: None,
        empty_keys: empty_keys.iter().map(|key| (*key).to_owned()).collect(),
        digest: digest.to_owned(),
        cells: Vec::new(),
    }
}

/// The machine's store holds `items`, as its last report said.
fn store_holds(runtime: &mut Runtime, items: Vec<hide_kit::store::ItemReport>) {
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    kit.store = Some(hide_kit::store::StoreReport {
        items,
        ..Default::default()
    });
    runtime.kit_states.insert(node, kit);
}

fn archify() -> hide_kit::store::Source {
    hide_kit::store::Source::Git {
        url: "https://github.com/owner/skills".to_owned(),
        path: "skills/archify".to_owned(),
        reference: None,
        commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        tag: None,
    }
}

/// The MacBook's store: a skill from a repository, one from a folder, and
/// an MCP server.
fn mac_store() -> Vec<hide_kit::store::ItemReport> {
    use hide_kit::store::{ItemKind, Source};
    vec![
        stored(ItemKind::Skill, "archify", archify(), "d-archify", &[]),
        stored(
            ItemKind::Skill,
            "writer",
            Source::Folder {
                path: "/Users/me/skills/writer".to_owned(),
            },
            "d-writer",
            &[],
        ),
        stored(ItemKind::Mcp, "github", Source::Pasted, "d-github", &[]),
    ]
}

/// The store is one row, which reads as the same once the Mac mini has
/// every item as a copy leaves it: a folder skill as a copy of that folder,
/// an MCP server by its spec whatever its own key holds.
#[test]
fn a_store_is_one_row_that_reads_the_same_once_the_server_has_each_item_as_a_copy_leaves_it() {
    use hide_kit::store::{ItemKind, Source};
    let pair = Pair::start();
    let announced = announced(&pair);
    store_holds(&mut pair.mac.runtime.lock().unwrap(), mac_store());
    store_holds(&mut pair.mini.runtime.lock().unwrap(), Vec::new());
    let offered = previewed(&pair, &announced);
    assert_eq!(row(&offered, Item::Skills), (false, None));
    let listed: Vec<&str> = offered
        .from
        .as_ref()
        .unwrap()
        .skills
        .as_ref()
        .unwrap()
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(listed, ["archify", "writer", "github"]);

    store_holds(
        &mut pair.mini.runtime.lock().unwrap(),
        vec![
            stored(ItemKind::Skill, "archify", archify(), "d-archify", &[]),
            stored(
                ItemKind::Skill,
                "writer",
                Source::Copy {
                    from: "/Users/me/skills/writer".to_owned(),
                },
                "d-writer",
                &[],
            ),
            stored(ItemKind::Mcp, "github", Source::Pasted, "d-github", &[]),
        ],
    );
    let offered = previewed(&pair, &announced);
    assert_eq!(row(&offered, Item::Skills), (true, None));
}

/// A MacBook whose settings list no store (a build before it, or a store
/// not read yet) is offered no row, and the Mac mini never asks it for one.
#[test]
fn an_answer_without_a_store_offers_no_row_and_the_store_is_never_asked() {
    let pair = Pair::start();
    let announced = announced(&pair);
    let offered = previewed(&pair, &announced);
    assert!(offered.rows.iter().all(|row| row.item != Item::Skills));
    from_view(&pair, "settings_copy_apply", json!({"items": ["skills"]}));
    assert_eq!(copy(&pair).unwrap().state, CopyState::Offered);
    assert_eq!(pair.store_asks(), 0);

    // A later item an earlier reader does not know is left out alone.
    let mut answer: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/settings-copy/answer.json"
    ))
    .unwrap();
    answer["a_later_item"] = json!({"anything": [1, 2]});
    let (settings, left_out) = crate::settings_copy::Settings::read(answer).unwrap();
    assert!(left_out.is_empty());
    assert!(settings.skills.is_some());
}

/// The MacBook hands its store only to a machine it opens.
#[test]
fn a_machine_hands_its_store_only_to_a_machine_it_opens() {
    let pair = Pair::start();
    assert!(
        pair.mac
            .runtime
            .lock()
            .unwrap()
            .ask_store_export(&mini_key())
            .is_ok()
    );
    assert_eq!(
        pair.mini
            .runtime
            .lock()
            .unwrap()
            .ask_store_export(&mac_key())
            .err(),
        Some(crate::access::MACHINE_NOT_PERMITTED.to_owned())
    );
    pair.paired(false, true, true);
    assert_eq!(
        pair.mac
            .runtime
            .lock()
            .unwrap()
            .ask_store_export(&mini_key())
            .err(),
        Some(crate::access::MACHINE_NOT_PERMITTED.to_owned())
    );
}

/// The chosen store crosses whole and is taken in by the Mac mini's own
/// kit worker as one pass; what did not arrive fails alone with the store's
/// own reason, an MCP server's empty key is left to type there, and no
/// file's bytes reach the snapshot.
#[test]
fn a_chosen_store_arrives_in_one_pass_and_what_did_not_arrive_fails_alone_with_its_reason() {
    use hide_kit::store::{
        Carried, CarriedFile, CarriedItem, ChangeOutcome, ItemKind, LeftOut, Source, StoreChange,
        StoreExport, StoreRefusal, StoreRefusalCause, StoreReport,
    };
    const BYTES: &str = "U0tJTEwgYnl0ZXM=";
    let pair = Pair::start();
    let announced = announced(&pair);
    store_holds(&mut pair.mac.runtime.lock().unwrap(), mac_store());
    store_holds(&mut pair.mini.runtime.lock().unwrap(), Vec::new());
    previewed(&pair, &announced);
    let carried = |name: &str, kind, source, content| CarriedItem {
        kind,
        name: name.to_owned(),
        source,
        on: true,
        off_for: Default::default(),
        latest: None,
        content,
    };
    let items = vec![
        carried("archify", ItemKind::Skill, archify(), Carried::Repository),
        carried(
            "writer",
            ItemKind::Skill,
            Source::Folder {
                path: "/Users/me/skills/writer".to_owned(),
            },
            Carried::Skill {
                files: vec![CarriedFile {
                    path: "SKILL.md".to_owned(),
                    executable: false,
                    data: BYTES.to_owned(),
                }],
            },
        ),
    ];
    pair.mac_store_reads(StoreExport {
        items: items.clone(),
        left_out: vec![LeftOut {
            kind: ItemKind::Skill,
            name: "large".to_owned(),
            refusal: StoreRefusal {
                cause: StoreRefusalCause::TooLarge,
                reason: "large does not fit".to_owned(),
            },
        }],
        refused: None,
    });

    from_view(&pair, "settings_copy_apply", json!({"items": ["skills"]}));
    // The store came once its pass is queued.
    let waiting = settled(&pair, &announced, |copy| {
        copy.applying
            .as_ref()
            .is_some_and(|applying| applying.store_request.is_some())
    });
    assert_eq!(pair.store_asks(), 1);
    assert_eq!(waiting.state, CopyState::Applying);
    assert_eq!(row(&waiting, Item::Skills), (false, None));

    let mut mini = pair.mini.runtime.lock().unwrap();
    let wire = String::from_utf8(
        crate::runtime::serialize_snapshot_delta(&mini.snapshot_delta_payload(u64::MAX)).unwrap(),
    )
    .unwrap();
    assert!(!wire.contains(BYTES), "{wire}");
    let received: Vec<StoreChange> = items
        .into_iter()
        .map(|item| StoreChange::Receive {
            item: Box::new(item),
        })
        .collect();
    assert_eq!(
        mini.take_local_store_job(),
        Some(super::super::kit_store::StoreJob::Pass(received.clone()))
    );

    // The pass: the repository could not be read there, the folder skill
    // landed, and the server's store lists the MCP server's key as empty.
    let node = mini.node.to_string();
    let mut report = StoreReport {
        items: vec![stored(
            ItemKind::Mcp,
            "github",
            Source::Pasted,
            "d-github",
            &["GITHUB_TOKEN"],
        )],
        ..Default::default()
    };
    report.outcomes = received
        .iter()
        .map(|change| ChangeOutcome {
            refused: matches!(change, StoreChange::Receive { item } if item.name == "archify")
                .then(|| StoreRefusal {
                    cause: StoreRefusalCause::NoAccess,
                    reason: "Repository not found".to_owned(),
                }),
            change: change.redacted(),
            made: None,
        })
        .collect();
    mini.ingest_store_answer(&node, Ok(Some(report)));
    // What is left to do is read again before each publish.
    mini.refresh_settings_copy();
    let settings_copy = mini.snapshot.status.settings_copy[&mac_key()].clone();
    drop(mini);
    assert_eq!(settings_copy.state, CopyState::Applied);
    let skills = settings_copy
        .rows
        .iter()
        .find(|row| row.item == Item::Skills)
        .unwrap();
    assert_eq!(skills.outcome, Some(Outcome::Failed));
    let not_copied: Vec<(&str, StoreRefusalCause)> = skills
        .not_copied
        .iter()
        .map(|item| (item.name.as_str(), item.cause))
        .collect();
    assert_eq!(
        not_copied,
        [
            ("large", StoreRefusalCause::TooLarge),
            ("archify", StoreRefusalCause::NoAccess),
        ]
    );
    assert!(
        settings_copy
            .follow_ups
            .contains(&crate::settings_copy::FollowUp::McpKey {
                server: "github".to_owned(),
                key: "GITHUB_TOKEN".to_owned(),
            }),
        "{:?}",
        settings_copy.follow_ups
    );
}

/// A store that did not come, because the connection ended or the wait ran
/// out, fails its row with that reason and ends the copy, never a row that
/// waits for good.
#[test]
fn a_store_that_did_not_come_fails_its_row_as_a_connection_that_ended() {
    let pair = Pair::start();
    let announced = announced(&pair);
    store_holds(&mut pair.mac.runtime.lock().unwrap(), mac_store());
    previewed(&pair, &announced);
    for code in ["machine_unavailable", "delivery_timeout"] {
        let mut mini = pair.mini.runtime.lock().unwrap();
        let copy = mini
            .snapshot
            .status
            .settings_copy
            .get_mut(&mac_key())
            .unwrap();
        copy.state = CopyState::Applying;
        copy.applying = Some(crate::settings_copy::Applying {
            chosen: vec![Item::Skills],
            ..Default::default()
        });
        assert!(mini.finish_settings_copy(
            &mac_key(),
            &[Item::Skills],
            Vec::new(),
            Some(Err(code.to_owned()))
        ));
        let copy = &mini.snapshot.status.settings_copy[&mac_key()];
        assert_eq!(copy.state, CopyState::Applied);
        let skills = copy
            .rows
            .iter()
            .find(|row| row.item == Item::Skills)
            .unwrap();
        assert_eq!(skills.outcome, Some(Outcome::Failed));
        assert_eq!(
            skills.failure,
            Some(crate::settings_copy::RowFailure::ConnectionEnded),
            "{code}"
        );
    }
}
