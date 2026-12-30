//! The built-in agent definitions and the operator's own files (PRD
//! engine-bundle-3-core-owns D-16, D-17, B21, B23, B24).

use hide_agent_adapter::definition::{
    Catalog, Hooks, MAX_FILE_BYTES, MAX_USER_FILES, Source, UserFile, builtin, builtins,
};
use hide_agent_adapter::{ADAPTERS, AgentId, Copies};

#[test]
fn credential_paths_are_declared_for_every_agent_whose_login_is_read() {
    use hide_agent_adapter::AccountPath::{Login, Usage};
    let expected: &[(&str, _, &[&str])] = &[
        ("codex", Login, &["/OPENAI_API_KEY", "/tokens/access_token"]),
        (
            "claude-code",
            Usage,
            &["/claudeAiOauth/accessToken", "/claudeAiOauth/refreshToken"],
        ),
        (
            "pi",
            Login,
            &["/*/key", "/*/env", "/*/access", "/*/refresh"],
        ),
        (
            "grok",
            Login,
            &["/*/key", "/*/access_token", "/*/refresh_token"],
        ),
        (
            "antigravity",
            Login,
            &["/token/refresh_token", "/token/access_token"],
        ),
    ];
    for adapter in ADAPTERS {
        let actual = adapter.account_rule().and_then(|rule| rule.login.as_ref());
        match expected.iter().find(|(id, _, _)| *id == adapter.id) {
            Some((_, at, any)) => {
                let actual = actual.expect(adapter.id);
                assert_eq!(actual.at, *at);
                assert_eq!(actual.any, *any);
            }
            None => assert!(actual.is_none(), "{}", adapter.id),
        }
    }
}

#[test]
fn login_rules_reject_unbounded_paths_and_invalid_pointers() {
    let builtin = include_str!("../../agents/codex.toml");
    let account =
        &builtin[builtin.find("[account]").unwrap()..builtin.find("\n[screen]\n").unwrap()];
    let base = format!(
        "schema = 1\nid = \"credential-test\"\nname = \"C\"\nexecutables = [\"credential-test\"]\nhooks = \"none\"\n{account}"
    );
    let valid = Catalog::read(vec![text("credential-test.toml", &base)]);
    assert!(valid.rejected.is_empty(), "{:?}", valid.rejected);
    let original = "at = \"login\"\nany = [\"/OPENAI_API_KEY\", \"/tokens/access_token\"]";
    for bad in [
        "at = \"sessions\"\nany = [\"/token\"]".to_owned(),
        "at = \"login\"\nany = []".to_owned(),
        "at = \"login\"\nany = [\"token\"]".to_owned(),
        "at = \"login\"\nany = [\"/token/*/value\"]".to_owned(),
        "at = \"login\"\nany = [\"/bad~2escape\"]".to_owned(),
        format!("at = \"login\"\nany = [\"/{}\"]", "a".repeat(256)),
        format!("at = \"login\"\nany = [{}]", ["\"/token\""; 17].join(",")),
    ] {
        let written = base.replace(original, &bad);
        assert_ne!(written, base);
        assert!(
            Catalog::read(vec![text("credential-test.toml", &written)])
                .rejected
                .iter()
                .any(|row| row.reason.contains("account.login")),
            "{bad}"
        );
    }
}

#[test]
fn built_in_package_identities_match_their_install_routes() {
    use hide_agent_adapter::InstallMethod;
    for adapter in ADAPTERS {
        let installed: std::collections::BTreeSet<_> = adapter
            .updates
            .iter()
            .filter_map(|route| match route.method {
                InstallMethod::Npm(name) | InstallMethod::Bun(name) => Some(name),
                _ => None,
            })
            .collect();
        let declared: std::collections::BTreeSet<_> = builtin(adapter.id)
            .unwrap()
            .packages
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(declared, installed, "{}", adapter.id);
    }
}

#[test]
fn package_identities_are_full_names_and_a_bad_file_is_left_out_alone() {
    let file = |id: &str, package: &str| {
        format!(
            "schema = 1\nid = {id:?}\nname = {id:?}\nexecutables = [{id:?}]\nhooks = \"none\"\npackages = [{package:?}]\n"
        )
    };
    for bad in [
        "",
        "@scope",
        "@/name",
        "@scope/",
        "@scope/name/extra",
        "../name",
        "name@1",
        "Name",
        "name with space",
        "C:\\name",
    ] {
        let catalog = Catalog::read(vec![
            text("bad.toml", &file("bad", bad)),
            text("good.toml", &file("good", "@local/good")),
        ]);
        assert_eq!(catalog.rejected.len(), 1, "{bad:?}");
        assert_eq!(catalog.rejected[0].file, "bad.toml");
        assert!(catalog.rejected[0].reason.contains("package"));
        assert_eq!(
            catalog.definitions.last().unwrap().packages,
            ["@local/good"]
        );
    }
    let catalog = Catalog::read(vec![
        text("first.toml", &file("first", "@local/shared")),
        text("second.toml", &file("second", "@local/shared")),
        text("third.toml", &file("third", "@other/shared")),
    ]);
    assert_eq!(catalog.rejected.len(), 1);
    assert!(
        catalog.rejected[0]
            .reason
            .contains("package @local/shared is taken by first")
    );
    assert_eq!(catalog.definitions.last().unwrap().id, "third");
}

fn text(name: &str, text: &str) -> UserFile {
    UserFile::Text {
        name: name.to_owned(),
        text: text.to_owned(),
    }
}

const RULES: &str = r#"
[screen]
version = "1"
min_engine_version = 1

[[screen.rules]]
id = "ready"
state = "idle"
contains = ["ready"]
"#;

#[test]
fn the_built_in_definitions_are_herdrs_twenty_two_omp_and_gajae_code() {
    let mut ids: Vec<&str> = builtins()
        .iter()
        .map(|definition| definition.id.as_str())
        .collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        [
            "amp",
            "antigravity",
            "claude-code",
            "cline",
            "codex",
            "copilot",
            "cursor",
            "devin",
            "droid",
            "gemini",
            "gjc",
            "grok",
            "hermes",
            "kilo",
            "kimi",
            "kiro",
            "letta",
            "maki",
            "muse",
            "omp",
            "opencode",
            "pi",
            "qodercli",
            "qwen",
        ]
    );
    for definition in builtins() {
        assert_eq!(definition.source, Source::Builtin);
        // omp's state comes from its extension; every other has rules.
        assert_eq!(
            definition.screen.is_none(),
            definition.id == "omp",
            "{}",
            definition.id
        );
    }
}

#[test]
fn each_agent_with_hides_features_takes_its_identity_from_its_definition() {
    let dialects = [
        (AgentId::ClaudeCode, Hooks::Claude),
        (AgentId::Codex, Hooks::Codex),
        (AgentId::Grok, Hooks::Grok),
        (AgentId::Pi, Hooks::Pi),
        (AgentId::Omp, Hooks::Omp),
        (AgentId::Antigravity, Hooks::Agy),
        (AgentId::Hermes, Hooks::Hermes),
        (AgentId::OpenCode, Hooks::OpenCode),
        (AgentId::Gjc, Hooks::Gjc),
        (AgentId::Cursor, Hooks::None),
    ];
    assert_eq!(
        dialects.len(),
        ADAPTERS.len() + 1,
        "every adapter and retired Cursor"
    );
    for (key, hooks) in dialects {
        let adapter = key.adapter();
        let definition =
            builtin(adapter.id).unwrap_or_else(|| panic!("{}: no definition", adapter.id));
        assert_eq!(definition.hooks, hooks, "{}", adapter.id);
        // The account read alone is the one the whole file holds.
        assert_eq!(
            adapter.account_rule(),
            definition.account.as_ref(),
            "{}",
            adapter.id
        );
        assert_eq!(definition.name, adapter.label);
        assert_eq!(definition.executables, adapter.executables);
        assert_eq!(definition.aliases, adapter.aliases);
        // The definition's `home` and its default account's own folder are
        // one folder; retired Cursor keeps no account (PRD agent-profiles D-25).
        if key == AgentId::Cursor {
            assert!(definition.account.is_none());
            continue;
        }
        // One that keeps its folder in another place on Windows (Hermes) says
        // so in its account alone (`windows_default`).
        assert_eq!(
            definition.home,
            definition.account.as_ref().and_then(|rule| {
                hide_agent_adapter::default_folder(
                    rule,
                    hide_agent_adapter::AccountPath::State,
                    hide_agent_adapter::Os::Unix,
                )
            }),
            "{}",
            adapter.id
        );
        if let Some(start) = adapter.start {
            let session = definition
                .resume_session
                .as_deref()
                .expect("a resumed agent's session words");
            assert_eq!(session, [start.resume_flag(), "{session}"]);
        }
    }
}

/// A person who kept OpenCode by a file of their own while Hide had no row for
/// it has a file for a built-in agent now: Hide's own is the agent, and theirs
/// is refused in words that say what it may still change.
#[test]
fn a_persons_own_opencode_file_gives_way_to_the_agent_hide_has() {
    let catalog = Catalog::read(vec![text(
        "opencode.toml",
        "schema = 1\nid = \"opencode\"\nname = \"My OpenCode\"\nexecutables = [\"opencode\"]\nhooks = \"none\"\n",
    )]);
    let own: Vec<_> = catalog
        .definitions
        .iter()
        .filter(|definition| definition.id == "opencode")
        .collect();
    let [own] = own.as_slice() else {
        panic!("one definition of it, not {}", own.len())
    };
    assert_eq!(
        (own.name.as_str(), &own.source),
        ("OpenCode", &Source::Builtin)
    );
    let [refused] = catalog.rejected.as_slice() else {
        panic!("{:?}", catalog.rejected)
    };
    assert!(
        refused.reason.contains("may change [screen] only"),
        "{refused:?}"
    );
}

#[test]
fn an_empty_folder_leaves_the_built_in_agents() {
    let catalog = Catalog::read(Vec::new());
    assert_eq!(catalog.definitions.len(), builtins().len());
    assert!(catalog.rejected.is_empty());
}

#[test]
fn a_file_based_on_pi_gets_pis_hooks_resume_and_rules_with_its_own_program_and_folder() {
    let catalog = Catalog::read(vec![text(
        "mypi.toml",
        "schema = 1\nid = \"mypi\"\nname = \"My Pi\"\nbased_on = \"pi\"\nexecutables = [\"mypi\"]\nhome = \"~/.mypi/agent\"\n",
    )]);
    assert!(catalog.rejected.is_empty(), "{:?}", catalog.rejected);
    let pi = builtin("pi").unwrap();
    let mine = catalog
        .definitions
        .iter()
        .find(|definition| definition.id == "mypi")
        .unwrap();
    assert_eq!(mine.hooks, Hooks::Pi);
    assert_eq!(mine.based_on.as_deref(), Some("pi"));
    assert_eq!(mine.source, Source::User("mypi.toml".into()));
    assert_eq!(mine.executables, ["mypi"]);
    assert_eq!(
        mine.home.as_deref(),
        Some(&[".mypi".to_owned(), "agent".to_owned()][..])
    );
    assert_eq!(mine.resume_session, pi.resume_session);
    let (mine_rules, pi_rules) = (mine.screen.as_ref().unwrap(), pi.screen.as_ref().unwrap());
    assert_eq!(mine_rules.source, Source::Builtin);
    assert_eq!(mine_rules.rules.version(), pi_rules.rules.version());
}

#[test]
fn a_file_with_a_built_in_id_replaces_only_its_screen_rules() {
    let catalog = Catalog::read(vec![text(
        "pi.toml",
        &format!("schema = 1\nid = \"pi\"\n{RULES}"),
    )]);
    assert!(catalog.rejected.is_empty(), "{:?}", catalog.rejected);
    let pi = catalog
        .definitions
        .iter()
        .find(|definition| definition.id == "pi")
        .unwrap();
    assert_eq!(pi.source, Source::Builtin);
    let screen = pi.screen.as_ref().unwrap();
    assert_eq!(screen.source, Source::User("pi.toml".into()));
    assert_eq!(screen.rules.version().as_str(), "1");
}

#[test]
fn a_starts_ready_rule_is_an_idle_rule_of_the_screen_rules_the_agent_ends_up_with() {
    let claude = builtin("claude-code").unwrap();
    assert_eq!(claude.start_ready.as_deref(), Some("live_prompt_box"));
    let prompt_box =
        "\n[[screen.rules]]\nid = \"live_prompt_box\"\nstate = \"idle\"\ncontains = [\"❯\"]\n";
    let busy = "\n[[screen.rules]]\nid = \"busy\"\nstate = \"working\"\ncontains = [\"busy\"]\n";
    let new_agent =
        "schema = 1\nid = \"mine\"\nname = \"Mine\"\nexecutables = [\"mine\"]\nhooks = \"none\"\n";
    let catalog = Catalog::read(vec![
        // Rules without the ready rule would hold every start to its deadline.
        text(
            "claude-code-a.toml",
            &format!("schema = 1\nid = \"claude-code\"\n{RULES}"),
        ),
        text(
            "claude-code-b.toml",
            &format!("schema = 1\nid = \"claude-code\"\n{RULES}{prompt_box}"),
        ),
        text(
            "copy.toml",
            "schema = 1\nid = \"copy\"\nname = \"Copy\"\nbased_on = \"claude-code\"\nexecutables = [\"copy\"]\n",
        ),
        text(
            "mine.toml",
            &format!("{new_agent}[start]\nready = \"ready\"\n{RULES}"),
        ),
        text(
            "busy.toml",
            &format!(
                "{}[start]\nready = \"busy\"\n{RULES}{busy}",
                new_agent.replace("mine", "busy")
            ),
        ),
    ]);
    let reasons: Vec<&str> = catalog
        .rejected
        .iter()
        .map(|rejected| rejected.reason.as_str())
        .collect();
    assert_eq!(
        reasons,
        [
            "claude-code-a.toml: start.ready names screen rule \"live_prompt_box\", which [screen] does not have",
            "busy.toml: start.ready names screen rule \"busy\", which is not an idle rule",
        ]
    );
    let find = |id: &str| {
        catalog
            .definitions
            .iter()
            .find(|definition| definition.id == id)
            .unwrap()
    };
    assert_eq!(
        find("claude-code").screen.as_ref().unwrap().source,
        Source::User("claude-code-b.toml".into())
    );
    assert_eq!(find("copy").start_ready.as_deref(), Some("live_prompt_box"));
    assert_eq!(find("mine").start_ready.as_deref(), Some("ready"));
}

#[test]
fn every_later_file_for_the_same_built_in_names_the_one_whose_rules_were_taken() {
    let pi = format!("schema = 1\nid = \"pi\"\n{RULES}");
    let catalog = Catalog::read(
        ["pi-a.toml", "pi-b.toml", "pi-c.toml"]
            .into_iter()
            .map(|name| text(name, &pi))
            .collect(),
    );
    let reasons: Vec<&str> = catalog
        .rejected
        .iter()
        .map(|rejected| rejected.reason.as_str())
        .collect();
    assert_eq!(
        reasons,
        [
            "pi-b.toml: pi-a.toml already replaces the screen rules of pi",
            "pi-c.toml: pi-a.toml already replaces the screen rules of pi",
        ]
    );
}

#[test]
fn a_new_agent_names_its_program_and_reads_its_state_from_the_screen() {
    let catalog = Catalog::read(vec![text(
        "tool.toml",
        &format!(
            "schema = 1\nid = \"tool\"\nname = \"Tool\"\nexecutables = [\"tool\"]\nhooks = \"none\"\n\n[resume]\nlast = [\"--continue\"]\n{RULES}"
        ),
    )]);
    assert!(catalog.rejected.is_empty(), "{:?}", catalog.rejected);
    let tool = catalog.definitions.last().unwrap();
    assert_eq!((tool.id.as_str(), tool.hooks), ("tool", Hooks::None));
    assert_eq!(
        tool.resume_last.as_deref(),
        Some(&["--continue".to_owned()][..])
    );
}

/// An operator's file may name its agent's picture (`logo`), kept as
/// written for the folder's reader to read; a file for a built-in id
/// changes `[screen]` only, so it names none.
#[test]
fn an_operator_s_file_names_its_picture_as_written_and_a_screen_only_file_names_none() {
    let catalog = Catalog::read(vec![
        text(
            "claw.toml",
            "schema = 1\nid = \"claw\"\nname = \"Claw\"\nexecutables = [\"claw\"]\nhooks = \"none\"\nlogo = \"pictures/claw.png\"\n",
        ),
        text(
            "pi.toml",
            &format!("schema = 1\nid = \"pi\"\nlogo = \"pi.png\"\n{RULES}"),
        ),
    ]);
    let claw = catalog
        .definitions
        .iter()
        .find(|definition| definition.id == "claw")
        .unwrap();
    assert_eq!(claw.logo.as_deref(), Some("pictures/claw.png"));
    // The catalog alone reads no picture; the folder's reader does.
    assert!(catalog.logos.is_empty());
    assert_eq!(catalog.rejected.len(), 1);
    assert!(
        catalog.rejected[0]
            .reason
            .contains("may change [screen] only, not logo"),
        "{:?}",
        catalog.rejected
    );
    assert!(
        builtins()
            .iter()
            .all(|definition| definition.logo.is_none())
    );
}

/// `[acp] run` is the words that start an agent as an ACP agent on its
/// standard streams, in the operator's file and a built-in one alike,
/// checked as `[start]`'s words are. A copy keeps its base's way of being
/// spoken to and a file for a built-in id changes `[screen]` only, so
/// neither names one.
#[test]
fn a_file_names_how_its_agent_speaks_acp_and_an_unusable_run_is_left_out_alone() {
    let file = |id: &str, rest: &str| {
        text(
            &format!("{id}.toml"),
            &format!(
                "schema = 1\nid = \"{id}\"\nname = \"T\"\nexecutables = [\"{id}\"]\nhooks = \"none\"\n{rest}"
            ),
        )
    };
    let catalog = Catalog::read(vec![
        file(
            "echo",
            "[acp]\nrun = [\"echo-agent\", \"--acp\", \"stdio\"]\n",
        ),
        file("plain", ""),
    ]);
    assert!(catalog.rejected.is_empty(), "{:?}", catalog.rejected);
    let run = |id: &str| {
        catalog
            .definitions
            .iter()
            .find(|definition| definition.id == id)
            .unwrap()
            .acp_run
            .clone()
    };
    assert_eq!(
        run("echo").unwrap(),
        [
            "echo-agent".to_owned(),
            "--acp".to_owned(),
            "stdio".to_owned()
        ]
    );
    assert_eq!(run("plain"), None);
    // Hermes Agent's built-in file names its own.
    assert_eq!(
        builtin("hermes").unwrap().acp_run.as_deref(),
        Some(&["hermes".to_owned(), "acp".to_owned()][..])
    );

    let cases = [
        ("[acp]\nrun = []\n", "acp.run is empty"),
        (
            "[acp]\nrun = [\"/usr/bin/echo\"]\n",
            "not a plain command name",
        ),
        ("[acp]\nrun = [\"-x\"]\n", "not a plain command name"),
        ("[acp]\nrun = [\"echo\", \"it's\"]\n", "apostrophe"),
        ("[acp]\nrun = [\"echo\", \"{session}\"]\n", "cannot name"),
        (
            "[acp]\nrun = [\"echo\"]\nenv = [\"X\"]\n",
            "not a definition file",
        ),
        ("[acp]\n", "not a definition file"),
    ];
    for (rest, why) in cases {
        let catalog = Catalog::read(vec![file("bad", rest), file("good", "")]);
        assert_eq!(catalog.rejected.len(), 1, "{rest:?}");
        assert_eq!(catalog.rejected[0].file, "bad.toml");
        assert!(
            catalog.rejected[0].reason.contains(why),
            "{rest:?}: {}",
            catalog.rejected[0].reason
        );
        let ids: Vec<&str> = catalog
            .definitions
            .iter()
            .map(|definition| definition.id.as_str())
            .collect();
        assert!(ids.contains(&"good") && !ids.contains(&"bad"), "{rest:?}");
    }
    let copy = Catalog::read(vec![text(
        "mypi.toml",
        "schema = 1\nid = \"mypi\"\nname = \"My Pi\"\nbased_on = \"pi\"\nexecutables = [\"mypi\"]\nhome = \"~/.mypi/agent\"\n[acp]\nrun = [\"mypi\"]\n",
    )]);
    assert!(
        copy.rejected[0]
            .reason
            .contains("acp cannot be set with based_on pi"),
        "{:?}",
        copy.rejected
    );
    let screen_only = Catalog::read(vec![text(
        "pi.toml",
        &format!("schema = 1\nid = \"pi\"\n[acp]\nrun = [\"pi\"]\n{RULES}"),
    )]);
    assert!(
        screen_only.rejected[0]
            .reason
            .contains("may change [screen] only, not acp"),
        "{:?}",
        screen_only.rejected
    );
}

#[test]
fn each_unusable_file_is_left_out_alone_with_one_line_naming_it() {
    let ok =
        "schema = 1\nid = \"good\"\nname = \"Good\"\nexecutables = [\"good\"]\nhooks = \"none\"\n";
    let cases: Vec<(UserFile, &str)> = vec![
        (
            text("syntax.toml", "schema = 1\nid = "),
            "not a definition file",
        ),
        (
            text(
                "field.toml",
                "schema = 1\nid = \"field\"\nname = \"F\"\nexecutables = [\"f\"]\nhooks = \"none\"\n[resume]\nsesion = [\"x\"]\n",
            ),
            "not a definition file",
        ),
        (
            text("schema.toml", "schema = 2\nid = \"schema\"\n"),
            "schema 2",
        ),
        (
            text("id.toml", "schema = 1\nid = \"Bad Id\"\n"),
            "id \"Bad Id\"",
        ),
        (
            text(
                "builtin.toml",
                "schema = 1\nid = \"codex\"\nexecutables = [\"codex2\"]\n",
            ),
            "may change [screen] only, not executables",
        ),
        (
            text(
                "base.toml",
                "schema = 1\nid = \"base\"\nname = \"B\"\nbased_on = \"nothing\"\nexecutables = [\"b\"]\n",
            ),
            "based_on nothing is not a built-in agent",
        ),
        (
            text(
                "chain.toml",
                "schema = 1\nid = \"chain\"\nname = \"C\"\nbased_on = \"good\"\nexecutables = [\"c\"]\n",
            ),
            "based_on good is not a built-in agent",
        ),
        (
            text(
                "hooks.toml",
                "schema = 1\nid = \"hooks\"\nname = \"H\"\nexecutables = [\"h\"]\nhooks = \"claude\"\n",
            ),
            "hooks must be \"none\"",
        ),
        (
            text(
                "taken.toml",
                "schema = 1\nid = \"taken\"\nname = \"T\"\nexecutables = [\"pi\"]\nhooks = \"none\"\n",
            ),
            "program pi is taken by pi",
        ),
        (
            text(
                "again.toml",
                "schema = 1\nid = \"again\"\nname = \"A\"\nexecutables = [\"good\"]\nhooks = \"none\"\n",
            ),
            "program good is taken by good",
        ),
        (
            text(
                "path.toml",
                "schema = 1\nid = \"path\"\nname = \"P\"\nexecutables = [\"/usr/bin/p\"]\nhooks = \"none\"\n",
            ),
            "is not a file name",
        ),
        (
            text(
                "space.toml",
                "schema = 1\nid = \"space\"\nname = \"S\"\nexecutables = [\"space\", \"space cli\"]\nhooks = \"none\"\n",
            ),
            "program \"space cli\" is not a file name",
        ),
        (
            text(
                "resume.toml",
                "schema = 1\nid = \"resume\"\nname = \"R\"\nexecutables = [\"r\"]\nhooks = \"none\"\n[resume]\nsession = [\"--resume\"]\n",
            ),
            "names {session} 0 times",
        ),
        (
            text(
                "rules.toml",
                &format!(
                    "schema = 1\nid = \"rules\"\nname = \"R\"\nexecutables = [\"rr\"]\nhooks = \"none\"\n{}",
                    RULES.replace("contains = [\"ready\"]", "regex = [\"[\"]")
                ),
            ),
            "screen rules: rule ready",
        ),
        (
            UserFile::TooLarge {
                name: "large.toml".into(),
                bytes: MAX_FILE_BYTES + 1,
            },
            "more than the 262144",
        ),
        (
            UserFile::BeyondLimit {
                name: "zz.toml".into(),
            },
            "past the first 64 files",
        ),
    ];
    let mut files = vec![text("good.toml", ok)];
    let expected: Vec<(String, &str)> = cases
        .iter()
        .map(|(file, reason)| {
            let name = match file {
                UserFile::Text { name, .. }
                | UserFile::TooLarge { name, .. }
                | UserFile::BeyondLimit { name }
                | UserFile::Unreadable { name, .. } => name.clone(),
            };
            (name, *reason)
        })
        .collect();
    files.extend(cases.into_iter().map(|(file, _)| file));
    let catalog = Catalog::read(files);
    assert!(
        catalog
            .definitions
            .iter()
            .any(|definition| definition.id == "good"),
        "the good file stays"
    );
    assert_eq!(catalog.definitions.len(), builtins().len() + 1);
    assert_eq!(
        catalog.rejected.len(),
        expected.len(),
        "{:#?}",
        catalog.rejected
    );
    for (rejected, (name, reason)) in catalog.rejected.iter().zip(expected) {
        assert_eq!(rejected.file, name);
        assert!(
            rejected.reason.starts_with(&format!("{name}: ")),
            "{}",
            rejected.reason
        );
        assert!(
            rejected.reason.contains(reason),
            "{name}: {}",
            rejected.reason
        );
        assert!(
            !rejected.reason.contains('\n'),
            "one line: {}",
            rejected.reason
        );
    }
    assert_eq!(MAX_USER_FILES, 64);
}

/// `[account]` is checked like every field (PRD agent-profiles D-12): each
/// place named, `false` for none, only skills shared, variables declared,
/// and a copy or a built-in's screen file never moves an account.
#[test]
fn an_account_rule_names_every_place_and_only_its_own_variables() {
    let head =
        "schema = 1\nid = \"acct\"\nname = \"A\"\nexecutables = [\"acct\"]\nhooks = \"none\"\n";
    let all = |state: &str, skills: &str| {
        format!(
            "[account]\nby = \"folder\"\n[account.vars]\nACCT_HOME = {{ default = \"~/.acct\", profile = \"{{account}}\" }}\n[account.paths]\nhooks = false\nhook_trust = false\nplugins = false\nskills = {skills}\nfolder_trust = false\nsessions = \"{{ACCT_HOME}}/sessions\"\nlogin = false\nstate = {state}\nusage = false\nmcp = false\n"
        )
    };
    let good = all("\"{ACCT_HOME}\"", "\"shared\"");
    let catalog = Catalog::read(vec![text("acct.toml", &format!("{head}{good}"))]);
    assert!(catalog.rejected.is_empty(), "{:?}", catalog.rejected);
    let cases: Vec<(String, &str)> = vec![
        (good.replace("usage = false\n", ""), "not a definition file"),
        (good.replace("mcp = false\n", ""), "not a definition file"),
        (
            good.replace("mcp = false\n", "mcp = \"~/.acct/mcp.json\"\n"),
            "mcp_format names the shape of .paths.mcp",
        ),
        (
            format!("{good}mcp_format = \"claude\"\n"),
            "mcp_format is for an agent whose .paths.mcp is a file",
        ),
        (
            good.replace(
                "mcp = false\n",
                "mcp = \"~/.acct/mcp.json\"\nmcp_format = \"vscode\"\n",
            ),
            "not a definition file",
        ),
        (format!("{good}unknown = false\n"), "not a definition file"),
        (
            all("\"shared\"", "false"),
            "account.paths.state cannot be shared",
        ),
        (
            all("true", "false"),
            "account.paths.state is a place, or false for none",
        ),
        (
            all("\"{OTHER_HOME}/x\"", "false"),
            "names {OTHER_HOME}, which .vars does not",
        ),
        (
            all("\"~/../x\"", "false"),
            "holds a folder name that is not plain",
        ),
        (all("\"/abs\"", "false"), "does not start at ~"),
        (
            all("\"{account}/x\"", "false"),
            "only a folder account's profile has",
        ),
        (
            good.replace("ACCT_HOME = ", "HIDE_HOME = ")
                .replace("{ACCT_HOME}", "{HIDE_HOME}"),
            "is not an agent's own variable name",
        ),
        (
            good.replace("by = \"folder\"", "by = \"none\""),
            "by = \"none\" says why in reason",
        ),
        (
            format!("{good}[account.forbid]\nvars = [\"ACCT_HOME\"]\n"),
            "is not a variable name apart from .vars",
        ),
    ];
    for (account, reason) in cases {
        let catalog = Catalog::read(vec![text("acct.toml", &format!("{head}{account}"))]);
        assert_eq!(catalog.rejected.len(), 1, "{account}");
        assert!(
            catalog.rejected[0].reason.contains(reason),
            "{} does not say {reason}",
            catalog.rejected[0].reason
        );
    }
    let copy = Catalog::read(vec![text(
        "mycodex.toml",
        &format!(
            "schema = 1\nid = \"mycodex\"\nname = \"M\"\nbased_on = \"codex\"\nexecutables = [\"mycodex\"]\n{good}"
        ),
    )]);
    assert!(
        copy.rejected[0]
            .reason
            .contains("account comes from based_on codex"),
        "{:?}",
        copy.rejected
    );
    let plain_copy = Catalog::read(vec![text(
        "mycodex.toml",
        "schema = 1\nid = \"mycodex\"\nname = \"M\"\nbased_on = \"codex\"\nexecutables = [\"mycodex\"]\n",
    )]);
    let mine = plain_copy
        .definitions
        .iter()
        .find(|definition| definition.id == "mycodex")
        .unwrap();
    assert_eq!(mine.account, builtin("codex").unwrap().account);
    let screen = Catalog::read(vec![text(
        "codex.toml",
        &format!("schema = 1\nid = \"codex\"\n{good}"),
    )]);
    assert!(
        screen.rejected[0].reason.contains("not account"),
        "{:?}",
        screen.rejected
    );
}

fn copy_of(base: &str, id: &str, rest: &str) -> UserFile {
    text(
        &format!("{id}.toml"),
        &format!(
            "schema = 1\nid = \"{id}\"\nname = \"{id}\"\nbased_on = \"{base}\"\nexecutables = [\"{id}\"]\n{rest}"
        ),
    )
}

/// A copy whose file names a folder of its own is started, whichever agent it
/// copies, as that agent in that folder; one that names none, or the copied
/// agent's, is only recognized, as is a copy of an agent no folder moves.
#[test]
fn a_copy_with_a_folder_of_its_own_runs_as_a_profile_of_whatever_agent_it_copies() {
    use hide_agent_adapter::{AccountRef, NodeEnv, ProfileId, definition::CopyStart};
    let home = std::path::Path::new(if cfg!(windows) { r"C:\me" } else { "/me" });
    for (base, variable, theirs) in [
        ("claude-code", "CLAUDE_CONFIG_DIR", "~/.claude"),
        ("codex", "CODEX_HOME", "~/.codex"),
        ("grok", "GROK_HOME", "~/.grok"),
        ("pi", "PI_CODING_AGENT_DIR", "~/.pi/agent"),
    ] {
        let read = Catalog::read(vec![
            copy_of(base, "mine", "home = \"~/.mine/agent/\"\n"),
            copy_of(base, "plain", ""),
            copy_of(base, "same", &format!("home = \"{theirs}\"\n")),
            copy_of(
                base,
                "cased",
                &format!("home = \"{}\"\n", theirs.to_ascii_uppercase()),
            ),
        ]);
        assert!(read.rejected.is_empty(), "{base}: {:?}", read.rejected);
        let find = |id: &str| read.definitions.iter().find(|one| one.id == id).unwrap();
        for id in ["plain", "same", "cased"] {
            assert_eq!(find(id).copy_start(), Some(CopyStart::NoFolder), "{base}");
            assert_eq!(find(id).profile(home), None, "{base}");
        }
        assert_eq!(find("mine").copy_start(), Some(CopyStart::Starts), "{base}");
        let profile = find("mine").profile(home).unwrap();
        let folder = home.join(".mine").join("agent").display().to_string();
        assert_eq!(profile.id.copy(), Some("mine"));
        assert_eq!(
            (
                profile.kind.as_str(),
                profile.program.as_deref(),
                &profile.account
            ),
            (
                base,
                Some("mine"),
                &Some(AccountRef::Folder(folder.clone()))
            )
        );
        let account = hide_agent_adapter::adapter(base)
            .unwrap()
            .resolve(&profile, &NodeEnv::new(Some(home.to_path_buf())))
            .unwrap();
        assert_eq!(account.env, [(variable.to_owned(), folder)], "{base}");
    }
    for base in ["omp", "antigravity", "gemini"] {
        let read = Catalog::read(vec![copy_of(base, "mine", "home = \"~/.mine\"\n")]);
        assert!(read.rejected.is_empty(), "{base}: {:?}", read.rejected);
        let mine = read.definitions.last().unwrap();
        assert_eq!(
            mine.copy_start(),
            Some(CopyStart::BaseUnsupported),
            "{base}"
        );
        assert_eq!(mine.profile(home), None, "{base}");
    }
    assert_eq!(ProfileId("p-0123456789abcdef".to_owned()).copy(), None);
}

/// A key Hide does not know is named with its line and the ones that may
/// stand there, the operator's alone, so a person sees `home` among them.
#[test]
fn a_wrong_key_is_named_with_its_line_and_the_ones_to_write() {
    let read = Catalog::read(vec![copy_of("pi", "mine", "folder = \"~/.mine\"\n")]);
    let reason = &read.rejected[0].reason;
    assert!(
        reason.starts_with("mine.toml: not a definition file: line 6: unknown field `folder`"),
        "{reason}"
    );
    assert!(reason.contains("`home`"), "{reason}");
    assert!(!reason.contains("`sign_in`"), "{reason}");
}

/// Hide's hook goes into the folder a copy names, so each is one agent's: the
/// file that names a folder already taken is left out, and says whose it is.
#[test]
fn a_copys_folder_is_no_other_agents() {
    let read = Catalog::read(vec![
        copy_of("pi", "first", "home = \"~/.shared\"\n"),
        copy_of("pi", "second", "home = \"~/.Shared\"\n"),
        copy_of("pi", "third", "home = \"~/.claude\"\n"),
    ]);
    let reasons: Vec<&str> = read
        .rejected
        .iter()
        .map(|rejected| rejected.reason.as_str())
        .collect();
    assert_eq!(
        reasons,
        [
            "second.toml: home ~/.Shared is taken by first; each agent needs a folder of its own",
            "third.toml: home ~/.claude is Claude Code's own folder; name the folder third keeps its own files in, or remove home",
        ]
    );
}

/// What starts an agent finds a copy that keeps a folder of its own by every
/// spelling and starts it as its base is started, under its own id; one that
/// keeps none is started by nothing.
#[test]
fn a_started_copy_is_started_as_its_base_under_its_own_id() {
    use hide_agent_adapter::{ProfileId, start_adapter, start_kind, started_copy};
    let _own = hide_agent_adapter::own_copies();
    let read = Catalog::read(vec![
        copy_of(
            "claude-code",
            "mine",
            "aliases = [\"my\"]\nhome = \"~/.mine\"\n",
        ),
        copy_of("claude-code", "plain", ""),
    ]);
    assert!(read.rejected.is_empty(), "{:?}", read.rejected);
    assert_eq!(start_kind("mine"), None, "before a read");
    hide_agent_adapter::replace_copies(&read.definitions);
    for spelling in ["mine", "MY"] {
        assert_eq!(start_kind(spelling).as_deref(), Some("mine"));
        assert_eq!(start_adapter(spelling).unwrap().id, "claude-code");
        assert_eq!(
            started_copy(spelling),
            Some((
                "mine".to_owned(),
                (ProfileId::of_copy("mine"), "mine".to_owned())
            ))
        );
    }
    assert_eq!(start_kind("plain"), None);
    assert!(start_adapter("plain").is_none());
    assert_eq!(start_kind("claude-code").as_deref(), Some("claude"));
}

/// A copy speaks its base's runtime under its own name, by every spelling,
/// and only while the read of the definitions holds it.
#[test]
fn a_copy_resolves_to_its_base_only_while_a_read_holds_it() {
    let read = Catalog::read(vec![text(
        "kin.toml",
        "schema = 1\nid = \"kin\"\nname = \"Kin\"\nbased_on = \"omp\"\naliases = [\"ki\"]\nexecutables = [\"kin\"]\n",
    )]);
    assert!(read.rejected.is_empty(), "{:?}", read.rejected);
    let copies = Copies::of(&read.definitions);
    for spelling in ["kin", "KI"] {
        assert_eq!(copies.runtime(spelling), "omp");
        assert_eq!(copies.name(spelling), Some("Kin"));
    }
    assert_eq!(copies.runtime("codex"), "codex");
    assert_eq!(copies.name("omp"), None);
    let removed = Copies::of(&Catalog::read(Vec::new()).definitions);
    assert_eq!(removed.runtime("kin"), "kin");
}
