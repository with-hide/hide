//! The agents Hide AI can name, and how each one's backend is built.
//!
//! Which agents are providers, in which order, under which persisted id, with
//! which name and reasoning efforts, is each agent's declaration
//! (`hide_agent_adapter::AgentAdapter::ai`, `label`, `efforts`); an agent
//! that is not a provider declares why. This file binds a declared provider
//! to what only Hide AI decides: the model it is asked for when nobody chose
//! one ([`BINDINGS`]) and its backend ([`build_backend`]).
//! Where its CLI is found is not kept here: that is `hide_platform::programs`,
//! the one search the install kit uses too. Settings, the router and the
//! core's Settings reader all iterate [`PROVIDERS`], in the declarations'
//! order (D-06, D-18): Claude Code, Codex, Grok, Pi, omp, Antigravity.
//!
//! The id is a string the declaration owns, not a closed enum, so a file
//! written by a newer Hide that names an agent this build does not know is
//! read, and the entry is ignored, instead of making the whole file
//! unreadable.

use std::fmt;
use std::sync::Arc;

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

use hide_agent_adapter::{ADAPTERS, AgentAdapter, usage::Support};

use crate::{AiBackend, AiLogSink, ItemRun};

/// Stable provider name; also the log field value and the settings key.
///
/// Only the registry makes one, so every value is a declared provider.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ProviderId(&'static str);

impl ProviderId {
    /// Claude Code. The persisted id predates the registry and stays
    /// `claude`, so a file an earlier Hide wrote reads unchanged.
    pub const CLAUDE: Self = Self("claude");
    pub const CODEX: Self = Self("codex");
    pub const GROK: Self = Self("grok");
    pub const PI: Self = Self("pi");
    pub const OMP: Self = Self("omp");
    pub const ANTIGRAVITY: Self = Self("antigravity");

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// The provider's name as a person reads it: its agent's declared label.
    /// The shell renders this rather than capitalising `as_str` itself.
    pub fn label(self) -> &'static str {
        self.adapter().label
    }

    /// The registered provider with this id, `None` for an id this build does
    /// not know.
    pub fn from_id(id: &str) -> Option<Self> {
        PROVIDERS.iter().copied().find(|provider| provider.0 == id)
    }

    /// The provider that runs the install kit's agent `agent` (its adapter
    /// id, [`ProviderId::agent`]), `None` for an agent Hide AI does not run.
    /// The ids differ where Hide AI's settings name an agent apart, as
    /// `claude` and `claude-code` do.
    pub fn for_agent(agent: &str) -> Option<Self> {
        PROVIDERS
            .iter()
            .copied()
            .find(|provider| provider.agent() == agent)
    }

    /// The agent's declaration this provider was made from.
    pub fn adapter(self) -> &'static AgentAdapter {
        ADAPTERS
            .iter()
            .find(|row| matches!(row.ai, Support::Supported(ai) if ai.id == self.0))
            .expect("every ProviderId is a declared provider")
    }

    /// The agent's id in the install kit's adapter table, which is how the
    /// shell joins "this agent is on and installed" to "Hide AI can use it".
    pub fn agent(self) -> &'static str {
        self.adapter().id
    }

    /// The model this provider is asked for when the operator chose none:
    /// the backend's own constant, or [`CLI_DEFAULT_MODEL`] for an agent whose
    /// default is its own CLI's (D-18).
    pub fn default_model(self) -> &'static str {
        self.binding().default_model
    }

    /// The model Memory's reading of every conversation is asked for while
    /// the operator picked none ([`crate::AiSettings::for_memory`]): the
    /// provider's small one where Hide knows its name, else its default.
    pub fn light_model(self) -> &'static str {
        let binding = self.binding();
        binding.light_model.unwrap_or(binding.default_model)
    }

    /// The reasoning efforts a request may pick for this agent: the menu its
    /// declaration offers every start (`hide_agent_adapter::Launch::efforts`);
    /// empty means the agent takes none and only its CLI default runs.
    pub fn efforts(self) -> &'static [&'static str] {
        self.adapter().efforts()
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for ProviderId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for ProviderId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        Self::from_id(&id).ok_or_else(|| de::Error::custom(format!("unknown provider {id}")))
    }
}

/// The model value that sends no `--model` at all, so the CLI answers with
/// its own default (D-18, B36).
pub const CLI_DEFAULT_MODEL: &str = "";

const fn provider_count() -> usize {
    let mut count = 0;
    let mut index = 0;
    while index < ADAPTERS.len() {
        if matches!(ADAPTERS[index].ai, Support::Supported(_)) {
            count += 1;
        }
        index += 1;
    }
    count
}

const fn providers() -> [ProviderId; provider_count()] {
    let mut result = [ProviderId(""); provider_count()];
    let mut source = 0;
    let mut destination = 0;
    while source < ADAPTERS.len() {
        if let Support::Supported(ai) = ADAPTERS[source].ai {
            result[destination] = ProviderId(ai.id);
            destination += 1;
        }
        source += 1;
    }
    result
}

const DECLARED: [ProviderId; provider_count()] = providers();

/// Every provider a choice can name, in the fixed order they are offered:
/// each agent that declares a Hide AI provider, in the declarations' order.
///
/// The Settings picker, the first-run default and the Add menu all use this
/// order; the router's own order is the operator's choice followed by the
/// fallback list, never this one.
pub const PROVIDERS: &[ProviderId] = &DECLARED;

/// The backend that runs a declared provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Backend {
    Claude,
    Codex,
    Grok,
    Pi,
    Omp,
    Antigravity,
}

/// What only Hide AI decides for one declared provider: the model it is
/// asked for when nobody chose one, the lighter one Memory is asked for then,
/// and its backend. A provider declared
/// without its row fails `every_declared_provider_is_bound_and_nothing_else_is`.
struct Binding {
    provider: ProviderId,
    default_model: &'static str,
    light_model: Option<&'static str>,
    backend: Backend,
}

const BINDINGS: &[Binding] = &[
    Binding {
        provider: ProviderId::CLAUDE,
        default_model: crate::claude::DEFAULT_MODEL,
        light_model: Some(crate::claude::LIGHT_MODEL),
        backend: Backend::Claude,
    },
    Binding {
        provider: ProviderId::CODEX,
        default_model: crate::codex::DEFAULT_MODEL,
        light_model: None,
        backend: Backend::Codex,
    },
    Binding {
        provider: ProviderId::GROK,
        default_model: CLI_DEFAULT_MODEL,
        light_model: None,
        backend: Backend::Grok,
    },
    Binding {
        provider: ProviderId::PI,
        default_model: CLI_DEFAULT_MODEL,
        light_model: None,
        backend: Backend::Pi,
    },
    Binding {
        provider: ProviderId::OMP,
        default_model: crate::omp::DEFAULT_MODEL,
        light_model: None,
        backend: Backend::Omp,
    },
    Binding {
        provider: ProviderId::ANTIGRAVITY,
        default_model: CLI_DEFAULT_MODEL,
        light_model: None,
        backend: Backend::Antigravity,
    },
];

impl ProviderId {
    fn binding(self) -> &'static Binding {
        BINDINGS
            .iter()
            .find(|binding| binding.provider == self)
            .expect("every declared provider has a binding")
    }
}

/// Builds the backend for one registered provider, configured with the model
/// the operator chose for it, running as the agent item `run` describes (its
/// account's and profile's variables and its wrapper; the default is the
/// built-in default profile). This is the only place a backend is chosen, by
/// the provider's binding.
pub fn build_backend(
    provider: ProviderId,
    model: &str,
    run: ItemRun,
    sink: Arc<dyn AiLogSink>,
) -> Arc<dyn AiBackend> {
    let backend = provider.binding().backend;
    let text = |model: &str| crate::TextCliConfig {
        run: run.clone(),
        ..crate::TextCliConfig::new(model)
    };
    match backend {
        Backend::Claude => Arc::new(crate::ClaudeCliBackend::new(crate::ClaudeConfig {
            model: model.to_owned(),
            run,
            ..crate::ClaudeConfig::default()
        })),
        Backend::Codex => Arc::new(crate::CodexAppServerBackend::new(
            crate::CodexConfig {
                model: model.to_owned(),
                run,
                ..crate::CodexConfig::default()
            },
            sink,
        )),
        Backend::Grok => Arc::new(crate::GrokCliBackend::new(text(model))),
        Backend::Pi => Arc::new(crate::PiCliBackend::new(text(model))),
        Backend::Omp => Arc::new(crate::OmpSdkBackend::new(crate::OmpConfig {
            cli: text(model),
            ..crate::OmpConfig::new(model)
        })),
        Backend::Antigravity => Arc::new(crate::AntigravityCliBackend::new(text(model))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persisted_ids_of_the_first_two_providers_are_the_ones_files_already_carry() {
        assert_eq!(ProviderId::CLAUDE.as_str(), "claude");
        assert_eq!(ProviderId::CODEX.as_str(), "codex");
        assert_eq!(ProviderId::from_id("claude"), Some(ProviderId::CLAUDE));
        assert_eq!(ProviderId::from_id("codex"), Some(ProviderId::CODEX));
    }

    #[test]
    fn the_fixed_order_is_the_order_the_pickers_offer() {
        let labels: Vec<_> = PROVIDERS.iter().map(|provider| provider.label()).collect();
        assert_eq!(
            labels,
            ["Claude Code", "Codex", "Grok", "Pi", "omp", "Antigravity"]
        );
    }

    #[test]
    fn an_unknown_id_is_not_a_provider() {
        for retired in ["gemini-cli", "gemini", "cursor", "opencode"] {
            assert_eq!(ProviderId::from_id(retired), None);
            assert_eq!(ProviderId::for_agent(retired), None);
            assert!(serde_json::from_value::<ProviderId>(serde_json::json!(retired)).is_err());
        }
        assert_eq!(ProviderId::from_id("some-future-agent"), None);
        assert!(serde_json::from_str::<ProviderId>("\"some-future-agent\"").is_err());
        assert_eq!(
            serde_json::to_string(&ProviderId::GROK).unwrap(),
            "\"grok\""
        );
    }

    #[test]
    fn every_declared_provider_is_bound_and_nothing_else_is() {
        let mut bound: Vec<_> = BINDINGS.iter().map(|binding| binding.provider).collect();
        let mut declared = PROVIDERS.to_vec();
        bound.sort();
        declared.sort();
        assert_eq!(
            bound, declared,
            "each agent declaring a Hide AI provider needs its row in BINDINGS"
        );
        for provider in PROVIDERS {
            let Support::Supported(ai) = provider.adapter().ai else {
                panic!("{provider} is listed without a declared provider");
            };
            assert_eq!(ai.id, provider.as_str());
            assert_eq!(ProviderId::for_agent(provider.agent()), Some(*provider));
        }
    }

    #[test]
    fn a_request_picks_from_the_efforts_every_start_of_the_agent_offers() {
        for provider in PROVIDERS {
            let adapter = provider.adapter();
            assert_eq!(
                provider.efforts(),
                adapter.start.map_or(&[][..], |start| start.efforts)
            );
        }
        assert_eq!(
            ProviderId::CODEX.efforts(),
            [
                "minimal",
                "low",
                "medium",
                "high",
                "xhigh",
                "max",
                "ultra",
                "persistent"
            ]
        );
        assert_eq!(
            ProviderId::CLAUDE.efforts(),
            ["low", "medium", "high", "xhigh", "max"]
        );
    }
}
