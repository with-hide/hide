use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hide_agent_adapter::composer::Region;
use hide_agent_adapter::{ADAPTERS, AgentId, Feature, HookDialect, HookInstall, adapter};
use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}

#[test]
fn declarations_match_independent_support_samples() {
    let fixtures: Vec<Value> =
        serde_json::from_str(include_str!("../fixtures/support.json")).unwrap();
    assert_eq!(
        ADAPTERS.len(),
        fixtures.len(),
        "every declared agent needs a support fixture"
    );
    let mut names = BTreeSet::new();
    for row in ADAPTERS {
        let fixture = fixtures
            .iter()
            .find(|fixture| fixture["id"] == row.id)
            .unwrap_or_else(|| panic!("{}: missing support fixture", row.id));
        assert_eq!(
            row.key.adapter().id,
            row.id,
            "{}: AgentId points at another row",
            row.id
        );
        for name in std::iter::once(row.id).chain(row.aliases.iter().copied()) {
            assert!(
                names.insert(name.to_ascii_lowercase()),
                "{}: duplicate id/alias {name}",
                row.id
            );
            assert_eq!(
                adapter(&format!(" {} ", name.to_ascii_uppercase())).map(|found| found.id),
                Some(row.id),
                "a name finds its agent"
            );
        }
        if let HookInstall::Plugin(_) = row.hook {
            assert_eq!(
                row.guard.map(|dialect| dialect.adapter().id),
                Some(row.id),
                "{}: the script's helper reads its calls in the agent's own dialect, which `guard` names",
                row.id
            );
        }
        assert!(
            row.bell.is_none() || row.prompt_hook.is_some(),
            "{}: bell requires a verified prompt hook",
            row.id
        );
        assert!(
            row.bell.is_none()
                || row.prompt_hook.is_some_and(|hook| hook.context)
                || row.turn_end_letters.is_some(),
            "{}: a bell turn must receive letters even without a tool",
            row.id
        );
        assert!(
            row.subagent_counts
                .is_none_or(|dialect| HookDialect::ALL.contains(&dialect)),
            "{}: the core shows a count only from a dialect in `HookDialect::ALL`",
            row.id
        );
        if let Some(composer) = row.composer.supported()
            && let Some(bare) = composer.marker.iter().position(|glyph| glyph.is_empty())
        {
            assert!(
                bare + 1 == composer.marker.len()
                    && !matches!(composer.region, Region::Line | Region::ToBlank),
                "{}: an empty marker takes a composer with no glyph, so it comes after every glyph, and never where the marker finds the composer",
                row.id
            );
        }
        if let Some(bell) = row.bell {
            assert!(
                row.composer.is_some(),
                "{}: a bell types only into a prompt its composer reads empty",
                row.id
            );
            let prompt = row.composer.supported().map_or(&[][..], |c| c.marker);
            assert!(
                !bell.echoes_glyph
                    || !prompt.is_empty() && prompt.iter().all(|glyph| glyph.chars().count() == 1),
                "{}: an echo that repeats the composer's glyph needs single-character markers",
                row.id
            );
            assert!(
                bell.chrome
                    .iter()
                    .all(|c| !c.is_whitespace() && !prompt.iter().any(|g| g.starts_with(*c))),
                "{}: chrome names the agent's own output glyphs, never a space or a prompt glyph",
                row.id
            );
        }
        assert!(
            row.tool_letters.is_none() || !matches!(row.hook, HookInstall::None),
            "{}: tool letters need a hook to hand them over",
            row.id
        );
        for (kind, present) in [
            ("hook", !matches!(row.hook, HookInstall::None)),
            ("session", row.session.is_some()),
        ] {
            let sample = &fixture[kind];
            if present {
                let path = sample["sample"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{}: missing {kind} sample", row.id));
                assert!(
                    root().join(path).is_file(),
                    "{}: missing {kind} sample file {path}",
                    row.id
                );
            } else {
                assert!(
                    sample["absent"]
                        .as_str()
                        .is_some_and(|reason| !reason.is_empty()),
                    "{}: unsupported {kind} needs an explicit absence fixture",
                    row.id
                );
            }
        }
        let expected: Vec<Feature> = serde_json::from_value(fixture["features"].clone()).unwrap();
        let actual: Vec<_> = Feature::ALL
            .into_iter()
            .filter(|feature| row.supports(*feature))
            .collect();
        assert_eq!(
            actual, expected,
            "{}: established feature matrix changed",
            row.id
        );
    }
    assert!(adapter("future-agent").is_none());
}

fn absence(value: hide_agent_adapter::CapabilityAbsence) {
    assert!(!value.reason.trim().is_empty(), "missing absence reason");
    assert!(
        !value.would_change.trim().is_empty(),
        "missing closure condition"
    );
    evidence(value.evidence);
}

/// A repository file, and for a guide a heading of it, that holds the proof.
fn evidence(evidence: &str) {
    let (path, anchor) = evidence.split_once('#').unwrap_or((evidence, ""));
    assert!(!path.trim().is_empty(), "missing evidence");
    assert!(
        Path::new(path)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_))),
        "evidence must stay inside the repository: {path}"
    );
    assert!(root().join(path).is_file(), "missing evidence: {path}");
    if !anchor.is_empty() {
        let text = std::fs::read_to_string(root().join(path)).unwrap();
        let slugs: Vec<String> = text
            .lines()
            .filter_map(|line| line.strip_prefix('#'))
            .map(|heading| {
                heading
                    .trim_start_matches('#')
                    .trim()
                    .to_lowercase()
                    .chars()
                    .filter_map(|character| match character {
                        ' ' => Some('-'),
                        '-' | '_' => Some(character),
                        _ if character.is_alphanumeric() => Some(character),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        assert!(
            slugs.iter().any(|slug| slug == anchor),
            "{path} has no heading #{anchor}"
        );
    }
}

/// The kit refuses an agent's integration below this version, so a row
/// without one, or with one it cannot compare, would let a too-old CLI get
/// Hide's hook and fail without saying why.
#[test]
fn every_supported_agent_declares_a_comparable_minimum_version_with_its_proof() {
    for row in ADAPTERS {
        let minimum = row
            .minimum
            .unwrap_or_else(|| panic!("{} declares no minimum version", row.id));
        let parts: Vec<&str> = minimum.version.split('.').collect();
        assert!(
            parts.len() == 3
                && parts
                    .iter()
                    .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())),
            "{}: {:?} is not x.y.z",
            row.id,
            minimum.version
        );
        evidence(minimum.evidence);
    }
}

/// An operator whose copy is too old is shown how to update it: every
/// supported agent names at least one documented way of installing it, each
/// with a command, the vendor's `https` page it is from, and a place Hide
/// recognises; a retired agent, for which Hide installs nothing, names none.
#[test]
fn every_supported_agent_declares_how_each_documented_install_is_updated() {
    use hide_agent_adapter::InstallMethod;
    for row in ADAPTERS {
        assert!(
            !row.updates.is_empty(),
            "{} declares no update route",
            row.id
        );
        for route in row.updates {
            assert!(
                !route.command.trim().is_empty(),
                "{}: an empty command",
                row.id
            );
            assert!(
                route
                    .source
                    .split_whitespace()
                    .all(|page| page.starts_with("https://")),
                "{}: {:?} cites a page that is not https",
                row.id,
                route.source
            );
            let named = match route.method {
                InstallMethod::Npm(name)
                | InstallMethod::Bun(name)
                | InstallMethod::Homebrew(name)
                | InstallMethod::WinGet(name) => !name.is_empty(),
                InstallMethod::Installer(paths) => {
                    !paths.is_empty()
                        && paths.iter().all(|path| {
                            !path.is_empty() && !path.starts_with('/') && !path.contains('\\')
                        })
                }
            };
            assert!(named, "{}: {:?} names no place", row.id, route.method);
        }
    }
    assert!(
        hide_agent_adapter::AgentId::Cursor
            .adapter()
            .updates
            .is_empty()
    );
}

#[test]
fn absence_evidence_rejects_absolute_and_parent_paths_even_when_the_file_exists() {
    for evidence in [
        concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/agent-hooks.md"),
        "hide-agent-adapter/../docs/agent-hooks.md",
    ] {
        let value = hide_agent_adapter::CapabilityAbsence {
            reason: "The host discards this context.",
            evidence,
            would_change: "Implement a measured context route.",
        };
        assert!(
            root().join(evidence).is_file(),
            "negative fixture must exist"
        );
        assert!(
            std::panic::catch_unwind(|| absence(value)).is_err(),
            "invalid evidence path was accepted: {evidence}"
        );
    }
}

/// Expectations are the established host/session fixtures, independent of the
/// declaration. An installed hook does not imply its output reaches the model.
#[test]
fn context_and_title_support_require_matching_routes_or_documented_absences() {
    use hide_agent_adapter::ContextRoute;
    use hide_agent_adapter::usage::Support;

    let fixtures: Vec<Value> =
        serde_json::from_str(include_str!("../fixtures/support.json")).unwrap();
    for row in ADAPTERS
        .iter()
        .chain(std::iter::once(AgentId::Cursor.adapter()))
    {
        let fixture = fixtures.iter().find(|value| value["id"] == row.id);
        for (name, support) in [("guidance", row.guidance), ("memory", row.memory)] {
            let actual = match support {
                Support::Supported(route) => {
                    let (install, route_name, id) = match route {
                        ContextRoute::NativeHook(dialect) => (
                            HookInstall::Runtime(dialect),
                            "native",
                            dialect.adapter().id,
                        ),
                        ContextRoute::GuidanceHook(dialect) => {
                            assert!(dialect.prints_guidance(), "{} discards context", row.id);
                            (HookInstall::Guidance(dialect), "guidance", row.id)
                        }
                        ContextRoute::PluginPrompt(dialect) => {
                            (HookInstall::Plugin(dialect), "plugin", row.id)
                        }
                    };
                    assert_eq!(
                        row.hook, install,
                        "{} {name}: wrong installed route",
                        row.id
                    );
                    assert_eq!(row.id, id, "{} {name}: another agent's dialect", row.id);
                    if name == "memory" {
                        assert!(
                            row.session.is_some(),
                            "{}: Memory needs a session reader",
                            row.id
                        );
                        assert!(
                            row.prompt_hook.is_some_and(|hook| hook.context),
                            "{}: Memory needs a model-context prompt path",
                            row.id
                        );
                    }
                    format!("{route_name}:{id}")
                }
                Support::Unsupported(value) => {
                    absence(value);
                    "unsupported".to_owned()
                }
            };
            if let Some(fixture) = fixture {
                assert_eq!(fixture["context"][name], actual, "{} {name}", row.id);
            }
        }
        let title = match row.titles {
            Support::Supported(format) => {
                assert_eq!(
                    row.session,
                    Some(format),
                    "{}: title reader mismatch",
                    row.id
                );
                assert_eq!(
                    row.conversation,
                    Some(format),
                    "{}: conversation reader mismatch",
                    row.id
                );
                assert_eq!(format.adapter().id, row.id, "another agent's title reader");
                format.adapter().id
            }
            Support::Unsupported(value) => {
                absence(value);
                "unsupported"
            }
        };
        if let Some(fixture) = fixture {
            assert_eq!(fixture["context"]["titles"], title, "{} titles", row.id);
        }
    }
}

#[test]
fn generated_web_contract_and_logo_document_sources_are_current() {
    let expected =
        serde_json::to_value(hide_agent_adapter::web_contract().collect::<Vec<_>>()).unwrap();
    let path = root().join("contracts/agent-adapters.json");
    let actual: Value = serde_json::from_slice(
        &std::fs::read(&path).expect("missing web contract: run the export_web_contract example"),
    )
    .unwrap();
    assert_eq!(
        actual, expected,
        "web contract drift: regenerate contracts/agent-adapters.json with export_web_contract"
    );
    let logos: Value = serde_json::from_slice(
        &std::fs::read(root().join("web/src/assets/agents/manifest.json")).unwrap(),
    )
    .unwrap();
    for row in ADAPTERS {
        for (name, url) in [("Docs", row.doc_url), ("Install", row.install_url)] {
            assert!(
                url.starts_with("https://") && !url.chars().any(char::is_whitespace),
                "{}: missing {name} URL",
                row.id
            );
        }
        let found = ["logos", "existing"].into_iter().any(|group| {
            logos[group]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["id"] == row.logo_id)
        });
        assert!(
            found,
            "{}: missing logo manifest entry {}",
            row.id, row.logo_id
        );
    }
}

#[test]
fn generated_journey_contract_is_current() {
    let expected =
        serde_json::to_value(hide_agent_adapter::journey_contract().collect::<Vec<_>>()).unwrap();
    let path = root().join("contracts/agent-journey.json");
    let actual: Value = serde_json::from_slice(
        &std::fs::read(&path)
            .expect("missing journey contract: run the export_journey_contract example"),
    )
    .unwrap();
    assert_eq!(
        actual, expected,
        "journey contract drift: regenerate contracts/agent-journey.json with export_journey_contract"
    );
}

#[test]
fn every_usage_cell_has_an_independent_declaration_and_unshipped_absences() {
    use hide_agent_adapter::usage::{
        AbsenceKind, LimitSource, SHIPPED_USAGE_LAYER, Support, UsageSource,
    };
    let fixtures: Vec<Value> =
        serde_json::from_str(include_str!("../fixtures/support.json")).unwrap();
    for row in ADAPTERS {
        let fixture = fixtures.iter().find(|value| value["id"] == row.id).unwrap();
        assert_eq!(
            fixture["usage"].as_object().unwrap().len(),
            row.usage.cells().len()
        );
        for (name, cell) in row.usage.cells() {
            let actual = match cell {
                Support::Supported(source) => match source {
                    UsageSource::Limit(LimitSource::ClaudeUsage) => "claude_usage".into(),
                    UsageSource::Limit(LimitSource::CodexUsage) => "codex_usage".into(),
                    UsageSource::Limit(LimitSource::AntigravityUsage) => "antigravity_usage".into(),
                    UsageSource::Tokens(source) => serde_json::to_value(source)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .into(),
                    UsageSource::Cost(source) => serde_json::to_value(source)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .into(),
                    UsageSource::Models(source) => serde_json::to_value(source)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .into(),
                    UsageSource::Attribution(source) => serde_json::to_value(source)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .into(),
                },
                Support::Unsupported(absence) => {
                    assert!(!absence.reason.trim().is_empty(), "{} {name}", row.id);
                    assert!(!absence.would_change.trim().is_empty(), "{} {name}", row.id);
                    match absence.kind {
                        AbsenceKind::NoSuchData => "no_such_data".into(),
                        AbsenceKind::Excluded => "excluded".into(),
                        AbsenceKind::NotBuilt { layer } => {
                            assert!(
                                layer > SHIPPED_USAGE_LAYER,
                                "{} {name}: layer {layer} already ships",
                                row.id
                            );
                            format!("not_built:{layer}")
                        }
                    }
                }
            };
            assert_eq!(fixture["usage"][name], actual, "{} {name}", row.id);
        }
    }
}

#[test]
fn usage_coverage_is_generated_from_the_complete_registry() {
    let docs = std::fs::read_to_string(root().join("docs/ai-providers/usage.md")).unwrap();
    let table = docs
        .split("<!-- usage-coverage:start -->\n")
        .nth(1)
        .unwrap()
        .split("<!-- usage-coverage:end -->")
        .next()
        .unwrap();
    assert_eq!(table, hide_agent_adapter::usage::coverage_markdown());
    let expected: Vec<_> = ADAPTERS
        .iter()
        .map(|row| {
            serde_json::json!({
                "agent": row.id,
                "cells": row.usage.cells().into_iter().collect::<std::collections::BTreeMap<_, _>>()
            })
        })
        .collect();
    let actual: Value = serde_json::from_slice(
        &std::fs::read(root().join("contracts/usage-coverage.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        actual,
        serde_json::json!(expected),
        "run export_usage_coverage"
    );
    // Multiple windows from one source never schedule multiple requests.
    for row in ADAPTERS {
        let sources: Vec<_> = row.usage.limit_sources().collect();
        assert_eq!(
            sources.len(),
            usize::from(matches!(row.id, "claude-code" | "codex" | "antigravity"))
        );
    }
}

/// How Hide starts `id`, one of the agents it starts.
fn launch(id: AgentId) -> hide_agent_adapter::Launch {
    id.adapter().start.unwrap()
}

/// The wire and store name `SessionFormat::name` gives, which statistics and
/// the Memory hook read, is the one it serializes as.
#[test]
fn every_session_format_is_named_as_it_serializes() {
    use hide_agent_adapter::SessionFormat;
    assert!(SessionFormat::supported().all(|format| SessionFormat::ALL.contains(&format)));
    for format in SessionFormat::ALL {
        assert_eq!(serde_json::json!(format), format.name());
    }
}

#[test]
fn every_start_dialect_takes_only_the_model_and_effort_it_declares_and_refuses_unsafe_values() {
    for row in ADAPTERS.iter().filter(|row| row.start.is_some()) {
        let options = row.start.unwrap();
        assert_eq!(options.arguments(None, None).unwrap(), Vec::<String>::new());
        assert!(options.arguments(Some("model; rm -rf /"), None).is_err());
        assert!(
            options.arguments(Some("--yolo"), None).is_err(),
            "a model never reads as an option"
        );
        assert!(options.arguments(None, Some("unlisted")).is_err());
        // An agent that declares no model or effort refuses one rather than
        // starting without it.
        assert_eq!(
            options.arguments(Some("some-model"), None).is_ok(),
            !options.model.is_empty(),
            "{}",
            row.id
        );
        assert_eq!(
            options.arguments(None, Some("high")).is_ok(),
            options.efforts.contains(&"high"),
            "{}",
            row.id
        );
    }
    for id in [AgentId::ClaudeCode, AgentId::Codex] {
        assert!(!launch(id).model.is_empty(), "{id:?}");
        assert!(!launch(id).efforts.is_empty(), "{id:?}");
    }
    assert_eq!(
        launch(AgentId::ClaudeCode)
            .arguments(Some("claude-opus-5-5"), Some("max"))
            .unwrap(),
        ["--model", "claude-opus-5-5", "--effort", "max"]
    );
    assert_eq!(
        launch(AgentId::Codex)
            .arguments(Some("gpt-5.5"), Some("high"))
            .unwrap(),
        ["--model", "gpt-5.5", "-c", "model_reasoning_effort=high"]
    );
    // agy 1.4.0 takes a model by `--model`; its effort is not declared yet.
    assert_eq!(
        launch(AgentId::Antigravity)
            .arguments(Some("gemini-3.8-flash-high"), None)
            .unwrap(),
        ["--model", "gemini-3.8-flash-high"]
    );
}

/// A launch choice reaches an agent only as its declared options take it,
/// wherever it was asked for: `--model` for each agent whose CLI lists it
/// (each help read 2026-10-18), the effort in the
/// form the dialect declares, and a refusal for anything else.
#[test]
fn a_launch_choice_reaches_each_agent_only_as_its_declared_options_take_it() {
    use hide_agent_adapter::LaunchChoice;
    let choice = |model: Option<&str>, effort: Option<&str>| LaunchChoice {
        model: model.map(str::to_owned),
        effort: effort.map(str::to_owned),
    };
    // Hermes spells it `-m`, which 0.23.4 takes too (its help, 2026-12-27).
    let model_option = |id| match id {
        "claude-code" | "codex" | "grok" | "pi" | "omp" | "antigravity" | "gjc" => Some("--model"),
        "hermes" => Some("-m"),
        _ => None,
    };
    // OpenCode 2 has no option for either, and Hide's plugin in it chooses
    // both from variables of that one start.
    let by_variables =
        |id| (id == "opencode").then_some(["HIDE_OPENCODE_MODEL", "HIDE_OPENCODE_EFFORT"]);
    for row in ADAPTERS.iter().filter(|row| row.start.is_some()) {
        let dialect = row.start.unwrap();
        assert_eq!(
            dialect.choice_arguments(&LaunchChoice::default()).unwrap(),
            Vec::<String>::new()
        );
        // A glob in a model id stays one literal argument (the engine quotes
        // it), as does the date Vertex puts behind an at sign.
        for name in ["opus[1m]", "claude-sonnet-4@20250514"] {
            let model = dialect.choice_arguments(&choice(Some(name), None));
            if by_variables(row.id).is_some() {
                assert_eq!(model.unwrap(), Vec::<String>::new(), "{}", row.id);
            } else if let Some(option) = model_option(row.id) {
                assert_eq!(model.unwrap(), [option, name], "{}", row.id);
            } else {
                assert!(model.is_err(), "{} takes no model", row.id);
            }
        }
        for unsafe_model in ["model; rm -rf /", "--yolo", "", "two words"] {
            assert!(
                dialect
                    .choice_arguments(&choice(Some(unsafe_model), None))
                    .is_err(),
                "{}: {unsafe_model}",
                row.id
            );
        }
        assert_eq!(
            dialect
                .choice_arguments(&choice(None, Some("high")))
                .is_ok(),
            dialect.efforts.contains(&"high"),
            "{}",
            row.id
        );
        assert!(
            dialect
                .choice_arguments(&choice(None, Some("unlisted")))
                .is_err()
        );
        let both = choice(Some("router/m-1"), Some("high"));
        let handed = by_variables(row.id).map_or_else(Vec::new, |[model, effort]| {
            vec![
                (model.to_owned(), "router/m-1".to_owned()),
                (effort.to_owned(), "high".to_owned()),
            ]
        });
        let new = dialect.prompt_arguments("go on");
        assert_eq!(
            dialect.start_variables(&both, None, &new),
            handed,
            "{}",
            row.id
        );
        // A conversation opened again keeps its own.
        let again = dialect.resume_arguments("s-1");
        assert_eq!(
            dialect.start_variables(&both, None, &again),
            [],
            "{}",
            row.id
        );
        // So does its copy, which the plugin makes from the conversation the
        // start names, and any other agent's by the start's own words.
        let copied =
            by_variables(row.id).map(|_| ("HIDE_OPENCODE_FORK".to_owned(), "s-1".to_owned()));
        assert_eq!(
            dialect.fork_arguments("s-1").is_empty() && dialect.fork_commands("s-1").is_empty(),
            copied.is_some(),
            "{}",
            row.id
        );
        let forked = dialect.start_variables(&both, Some("s-1"), &[]);
        assert_eq!(forked, copied.into_iter().collect::<Vec<_>>(), "{}", row.id);
    }
    assert_eq!(
        launch(AgentId::ClaudeCode)
            .choice_arguments(&choice(Some("sonnet"), Some("high")))
            .unwrap(),
        ["--model", "sonnet", "--effort", "high"]
    );
    assert_eq!(
        launch(AgentId::Codex)
            .choice_arguments(&choice(Some("gpt-6-luna"), Some("low")))
            .unwrap(),
        ["--model", "gpt-6-luna", "-c", "model_reasoning_effort=low"]
    );
}

/// Each started agent's full-access option, as its CLI's `--help` named it on
/// 2026-11-01 (Claude Code 2.1.316, Codex 0.166.0, Grok 1.0.70, omp 18.7.0,
/// agy 1.4.12); Pi 1.0.4 and gjc 0.24.1 ask no permission question.
/// Claude Code also takes the setting that skips the warning it stops a
/// bypass start at (seen on 2.1.316 in an empty HOME, 2026-11-01). The
/// `agent CLIs` lane finds each option's name again in the pinned CLI's help.
/// Codex takes the two overrides its bypass flag sets, which it accepts
/// repeated where it refuses that flag twice (measured on 0.166.0 in an empty
/// HOME, 2026-11-01), so an operator's alias that adds the option again does
/// not stop the start.
#[test]
fn every_started_agent_declares_how_it_starts_without_permission_questions() {
    use hide_agent_adapter::FullAccess;
    let expected: &[(&str, FullAccess)] = &[
        (
            "claude-code",
            FullAccess::Options(&[
                &["--dangerously-skip-permissions"],
                &[
                    "--settings",
                    r#"{"skipDangerousModePermissionPrompt":true}"#,
                ],
            ]),
        ),
        (
            "codex",
            FullAccess::Options(&[&[
                "-c",
                "approval_policy=never",
                "-c",
                "sandbox_mode=danger-full-access",
            ]]),
        ),
        ("grok", FullAccess::Options(&[&["--always-approve"]])),
        ("pi", FullAccess::NotAsked),
        ("omp", FullAccess::Options(&[&["--auto-approve"]])),
        (
            "antigravity",
            FullAccess::Options(&[&["--dangerously-skip-permissions"]]),
        ),
        ("hermes", FullAccess::Options(&[&["--yolo"]])),
        ("opencode", FullAccess::Options(&[&["--auto"]])),
        ("gjc", FullAccess::NotAsked),
    ];
    let started: Vec<_> = ADAPTERS
        .iter()
        .filter_map(|row| Some((row.id, row.start?.full_access)))
        .collect();
    assert_eq!(started, expected);
    for (id, access) in started {
        assert!(
            access.names().iter().all(|name| name.starts_with('-')),
            "{id}: each full-access option starts with its name"
        );
    }
}

// B31 removes new support while the typed historical descriptor stays available.
#[test]
fn cursor_is_retired_from_active_support_and_launches() {
    use hide_agent_adapter::{SessionFormat, start_kind};
    assert!(adapter("cursor").is_none());
    assert!(start_kind("cursor").is_none());
    assert!(ADAPTERS.iter().all(|row| row.id != "cursor"));
    assert_eq!(SessionFormat::Cursor.adapter().id, "cursor");
    assert_eq!(AgentId::Antigravity.adapter().id, "antigravity");
}

/// Every agent declares its input ladder (`docs/delivery.md`, The input
/// ladder): the rungs Hide tries in order, ending with the typing every
/// agent takes, with an agent's own API only on that agent and a launch
/// prompt only for an agent Hide starts.
#[test]
fn every_agent_declares_an_input_ladder_that_ends_typed() {
    use hide_agent_adapter::{AgentApi, InputRung};
    for row in ADAPTERS.iter().chain(std::iter::once(
        hide_agent_adapter::AgentId::Cursor.adapter(),
    )) {
        assert_eq!(
            row.input.last(),
            Some(&InputRung::Typed),
            "{}: a ladder ends with Typed",
            row.id
        );
        assert_eq!(
            row.input
                .iter()
                .filter(|rung| **rung == InputRung::Typed)
                .count(),
            1,
            "{}: Typed is the last rung only",
            row.id
        );
        let mut seen = BTreeSet::new();
        for rung in row.input {
            assert!(
                seen.insert(format!("{rung:?}")),
                "{}: {rung:?} declared twice",
                row.id
            );
            let InputRung::AgentApi(api) = rung else {
                continue;
            };
            if *api == AgentApi::LaunchPrompt {
                assert!(
                    row.start.is_some(),
                    "{}: a launch prompt needs a start",
                    row.id
                );
                assert_eq!(
                    row.input.first(),
                    Some(rung),
                    "{}: the launch prompt is the first rung",
                    row.id
                );
            }
        }
    }
}

/// A start's first prompt is one word that no CLI reads as an option, in
/// the form each CLI's help names: after `--`, or after agy's `-i`. Native
/// arguments that hold either form already give the start its prompt, so a
/// brief never adds a second.
#[test]
fn a_start_prompt_that_starts_with_a_dash_stays_one_word() {
    let expected: &[(AgentId, &[&str])] = &[
        (AgentId::ClaudeCode, &["--", "-x @y"]),
        (AgentId::Codex, &["--", "-x @y"]),
        (AgentId::Grok, &["--", "-x @y"]),
        (AgentId::Pi, &["--", "-x @y"]),
        (AgentId::Omp, &["--", "-x @y"]),
        (AgentId::Antigravity, &["-i", "-x @y"]),
        (AgentId::Hermes, &["--query=-x @y"]),
        (AgentId::OpenCode, &["--prompt=-x @y"]),
    ];
    for (id, words) in expected {
        let dialect = launch(*id);
        let arguments = dialect.prompt_arguments("-x @y");
        assert_eq!(arguments, *words, "{id:?}");
        assert!(dialect.carries_prompt(&arguments), "{id:?}");
        let other: Vec<String> = ["--model", "m", "--prompts", "-x"]
            .map(str::to_owned)
            .into();
        assert!(!dialect.carries_prompt(&other), "{id:?}");
    }
    // agy's prompt option under its long name gives a prompt too.
    for given in [
        &["--prompt-interactive", "x"][..],
        &["--prompt-interactive=x"],
        &["-i", "x"],
    ] {
        let given: Vec<String> = given.iter().map(|word| (*word).to_owned()).collect();
        assert!(
            launch(AgentId::Antigravity).carries_prompt(&given),
            "{given:?}"
        );
    }
    assert!(!launch(AgentId::Antigravity).carries_prompt(&["--model".to_owned(), "x".to_owned()]));
    for given in [
        &["-q", "x"][..],
        &["--query", "x"],
        &["--query=x"],
        &["--query-file", "x"],
    ] {
        let given: Vec<String> = given.iter().map(|word| (*word).to_owned()).collect();
        assert!(launch(AgentId::Hermes).carries_prompt(&given), "{given:?}");
    }
    assert!(!launch(AgentId::Hermes).carries_prompt(&["-Q".to_owned(), "--resume=x".to_owned()]));
}

/// The scenes (`docs/VERIFICATION.md#agent-scenes`): every registered agent
/// declares each of the fourteen. A row that names fewer does not compile, so
/// this test is the second line: it fails an agent whose declaration says
/// nothing, however the row was written.
#[test]
fn every_agent_declares_every_scene_with_a_door_or_an_absence_that_says_why() {
    use hide_agent_adapter::scene::{Door, Scene};
    use hide_agent_adapter::usage::Support;
    for row in ADAPTERS {
        let cells = row.scenes.cells();
        let names: Vec<Scene> = cells.iter().map(|(scene, _)| *scene).collect();
        assert_eq!(
            names,
            Scene::ALL,
            "{}: names the scenes it declares in the order of Scene::ALL",
            row.id
        );
        for (scene, capability) in cells {
            match capability {
                Support::Supported(case) => {
                    // A door the journey cannot open names what it needs.
                    match case.door {
                        Door::Cell { cell } => assert!(
                            matches!(cell, "letter" | "letter_busy"),
                            "{} {}: `{cell}` is no cell that proves a scene",
                            row.id,
                            scene.name()
                        ),
                        Door::Keys { open, close, .. } => {
                            assert!(
                                !open.is_empty(),
                                "{} {}: keys that open nothing",
                                row.id,
                                scene.name()
                            );
                            assert!(
                                !close.is_empty(),
                                "{} {}: a scene opened by keys must close without choosing",
                                row.id,
                                scene.name()
                            );
                        }
                        Door::Start { .. } | Door::Turn { .. } => {}
                    }
                }
                Support::Unsupported(absent) => {
                    // The reason, the guide that holds the proof and what
                    // would change it, as every other capability's absence.
                    absence(*absent);
                }
            }
        }
    }
}

/// `rest` and `working` are the journey's `letter` and `letter_busy` cells,
/// so each agent proves them through those, and an agent that rings has a
/// `rest` to ring into.
#[test]
fn rest_and_working_are_proven_by_the_letter_cells_and_a_bell_has_a_rest() {
    use hide_agent_adapter::scene::Door;
    use hide_agent_adapter::usage::Support;
    for row in ADAPTERS {
        let Support::Supported(rest) = row.scenes.rest else {
            panic!(
                "{}: an agent with no `rest` has nothing to ring into",
                row.id
            );
        };
        assert!(
            matches!(rest.door, Door::Cell { cell: "letter" }),
            "{}: `rest` is the `letter` cell",
            row.id
        );
        if let Support::Supported(working) = row.scenes.working {
            assert!(
                matches!(
                    working.door,
                    Door::Cell {
                        cell: "letter_busy"
                    }
                ),
                "{}: `working` is the `letter_busy` cell",
                row.id
            );
        }
    }
}

/// A finding a survey wrote names the version and date it was seen on and a
/// procedure that exists, and is never newer than today; an `Unknown` one says
/// why and what closes it.
#[test]
fn a_finding_names_its_version_date_and_procedure_and_an_unknown_one_says_what_closes_it() {
    use hide_agent_adapter::scene::Finding;
    use hide_agent_adapter::usage::Support;
    let today = today();
    for row in ADAPTERS {
        for (scene, capability) in row.scenes.cells() {
            let Support::Supported(case) = capability else {
                continue;
            };
            let at = format!("{} {}", row.id, scene.name());
            match case.finding {
                Finding::Safe(seen) | Finding::Unsafe { seen, .. } => {
                    assert!(
                        !seen.why.trim().is_empty(),
                        "{at}: a finding says what the line did"
                    );
                    evidence(seen.procedure);
                    assert!(
                        seen.on.len() == 10
                            && seen.on.bytes().enumerate().all(|(index, byte)| {
                                if matches!(index, 4 | 7) {
                                    byte == b'-'
                                } else {
                                    byte.is_ascii_digit()
                                }
                            }),
                        "{at}: {:?} is not YYYY-MM-DD",
                        seen.on
                    );
                    assert!(
                        seen.on <= today.as_str(),
                        "{at}: seen on {}, after today",
                        seen.on
                    );
                    let minimum = row.minimum.expect("a supported agent declares one").version;
                    assert!(
                        version_parts(seen.version) >= version_parts(minimum),
                        "{at}: seen on {}, below the declared minimum {minimum}",
                        seen.version
                    );
                    if let Finding::Unsafe { closes_with, .. } = case.finding {
                        assert!(
                            !closes_with.trim().is_empty(),
                            "{at}: unsafe, closes with nothing"
                        );
                    }
                }
                Finding::Unknown { why, closes_with } => {
                    assert!(!why.trim().is_empty(), "{at}: unknown, with no reason");
                    assert!(
                        !closes_with.trim().is_empty(),
                        "{at}: unknown, closes with nothing"
                    );
                }
            }
        }
    }
}

/// A `Safe` scene was seen on the version the pin names, so moving a pin
/// sends the agent back to its survey rather than keeping a bell on a screen
/// nobody has seen on the new build.
#[test]
fn a_safe_finding_was_seen_on_the_pinned_version() {
    use hide_agent_adapter::scene::Finding;
    use hide_agent_adapter::usage::Support;
    let pins: Value = serde_json::from_slice(
        &std::fs::read(root().join("contracts/agent-clis.json")).expect("pins"),
    )
    .unwrap();
    for row in ADAPTERS {
        for (scene, capability) in row.scenes.cells() {
            if let Support::Supported(case) = capability
                && let Finding::Safe(seen) = case.finding
            {
                let pinned = pins["clis"][row.engine_kind]["version"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{}: no pin", row.id));
                assert_eq!(
                    seen.version,
                    pinned,
                    "{} {}: seen on {}, pinned {pinned}; survey it again on the pin",
                    row.id,
                    scene.name(),
                    seen.version
                );
            }
        }
    }
}

/// What a scene's door needs of the agent: keys need a composer to read and
/// clear, a start needs a `start` Hide can make, a turn needs the agent to run.
#[test]
fn a_door_fits_the_agent_it_opens_a_scene_on() {
    use hide_agent_adapter::scene::{Door, Key};
    use hide_agent_adapter::usage::Support;
    for row in ADAPTERS {
        for (scene, capability) in row.scenes.cells() {
            let Support::Supported(case) = capability else {
                continue;
            };
            let at = format!("{} {}", row.id, scene.name());
            match case.door {
                Door::Cell { .. } => {}
                Door::Keys { open, close, .. } => {
                    assert!(
                        row.composer.is_some(),
                        "{at}: keys need a composer declaration to read the draft they leave"
                    );
                    assert!(
                        row.start.is_some(),
                        "{at}: the journey cannot start an agent Hide does not start"
                    );
                    assert!(
                        open.iter().chain(close).all(|key| match key {
                            Key::Text { text } => !text.is_empty(),
                            _ => true,
                        }),
                        "{at}: a text key with no text"
                    );
                }
                Door::Start { .. } | Door::Turn { .. } => assert!(
                    row.start.is_some(),
                    "{at}: the journey cannot start an agent Hide does not start"
                ),
            }
            assert!(
                !case.release_check || matches!(case.door, Door::Keys { .. }),
                "{at}: only a scene opened by keys has a release to check"
            );
        }
    }
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .split('.')
        .map(|part| part.parse().expect("a version of numbers"))
        .collect()
}

/// Today, `YYYY-MM-DD`, from the system clock.
fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        / 86_400;
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
