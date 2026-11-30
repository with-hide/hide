//! What Hide's hook reported about a pane's session.
//!
//! The hook helper reports to the core through hided's hook request, and the
//! core keeps what it said in [`facts`]; this module is the only place that
//! reads it (PRD D-08, D-33; PRD engine-bundle-1 D-7).
//!
//! Every value is optional. A count Hide cannot read is unknown, and unknown
//! is drawn as unknown; it is never a zero, because a zero is a claim that the
//! agent is working alone (PRD B32, engineering rule 4).

pub(crate) mod facts;

use hide_agent_adapter::HookDialect;
use hide_agent_hooks::runtime::AgentRuntime;

/// What the hook reported about the session running in one pane.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PaneHookTokens {
    /// The hook version this session reported with. Its presence is the proof
    /// that the session is instrumented at all, which is what separates "this
    /// agent is working alone" from "Hide cannot see this agent's children"
    /// (PRD B23, D-61).
    pub version: Option<u32>,
    pub working: Option<u32>,
    pub done: Option<u32>,
    /// No adapter reports a blocked subagent, so it stays unknown.
    pub blocked: Option<u32>,
    /// The running subagents the session names, oldest first, as its hook
    /// last listed them; part of `working`, which also counts the ones the
    /// agent names no id for.
    pub subagents: Vec<hide_node_link::panes::HookSubagent>,
}

/// A pane's tokens when its hook reported nothing.
pub static NO_TOKENS: PaneHookTokens = PaneHookTokens {
    version: None,
    working: None,
    done: None,
    blocked: None,
    subagents: Vec::new(),
};

impl PaneHookTokens {
    /// Whether this pane carries any of Hide's reports at all.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The runtime behind an agent kind the engine detected.
///
/// `None` is an agent Hide has no adapter for. It is the honest answer, and
/// it lands on the single fallback reason rather than being guessed into one
/// of the two Hide does know (PRD B32, D-64).
pub fn runtime_of(agent_kind: &str) -> Option<AgentRuntime> {
    AgentRuntime::from_id(agent_kind)
}

/// The kit adapter whose switch governs `runtime`'s hook.
pub fn adapter_id(runtime: AgentRuntime) -> &'static str {
    runtime.id()
}

/// A device's hook for `dialect`, in the terms the pane judgement reads,
/// from what the device's kit last reported (PRD device-parity D-21). On a
/// device where Hide has certainly installed nothing (`declined`: never
/// allowed, or a platform it has no helper for) the hook is not installed;
/// a hook the kit could not put in place, for whatever reason its
/// row gives, is not installed either. A device whose kit Hide has not read,
/// including one whose first read failed, answers nothing, so the cause
/// stays unknown rather than guessed.
pub fn device_hook_status(
    declined: bool,
    kit: &crate::model::KitSnapshot,
    dialect: HookDialect,
) -> Option<hide_agent_hooks::HookStatus> {
    if declined {
        return Some(hide_agent_hooks::HookStatus::NotInstalled);
    }
    kit_hook_status(kit, dialect)
}

/// The update a machine's kit says the copy of `agent_kind` needs before
/// Hide puts its pieces in, for an agent that is on: one switched off is the
/// operator's choice, and its panes say nothing about updating it.
pub fn kit_update(
    kit: &crate::model::KitSnapshot,
    agent_kind: &str,
) -> Option<hide_kit::AgentUpdate> {
    let id = hide_agent_adapter::adapter(agent_kind)?.id;
    kit.agents
        .iter()
        .find(|agent| agent.id == id && agent.enabled)?
        .update
        .clone()
}

/// The hook `dialect` speaks through, as a machine's kit reported it: Claude
/// Code's and Codex's kit parts, or the hook piece on the agent's own row
/// (OpenCode's plugin, Pi's and omp's extension, Grok's, Cursor's and
/// agy's hook entries). This Mac's Claude Code and Codex hooks are read from their files
/// instead (`hide_agent_hooks::Diagnosis`); the others have no other reading.
pub fn kit_hook_status(
    kit: &crate::model::KitSnapshot,
    dialect: HookDialect,
) -> Option<hide_agent_hooks::HookStatus> {
    use hide_agent_hooks::HookStatus;
    use hide_kit::{ComponentId, ComponentState};
    let part = |id: ComponentId| {
        kit.components
            .iter()
            .find(|part| part.id == id)
            .map(|part| part.state)
    };
    let state = match dialect {
        HookDialect::ClaudeCode => part(ComponentId::ClaudeCodeHook)?,
        HookDialect::Codex => part(ComponentId::CodexHook)?,
        HookDialect::OpenCode
        | HookDialect::Pi
        | HookDialect::Omp
        | HookDialect::Grok
        | HookDialect::Cursor
        | HookDialect::Antigravity => {
            kit.agents
                .iter()
                .find(|agent| agent.id == dialect.adapter().id)?
                .hook
                .as_ref()?
                .state
        }
    };
    Some(match state {
        ComponentState::Installed => HookStatus::Installed {
            version: hide_agent_hooks::HOOK_ENTRY_VERSION,
        },
        ComponentState::Outdated => HookStatus::Outdated { version: 0 },
        ComponentState::Absent => HookStatus::RuntimeAbsent,
        // The agent's switch is off: the hook is absent on purpose, which is
        // not the same cause as one Hide never installed.
        ComponentState::Off => HookStatus::Off,
        ComponentState::NotInstalled | ComponentState::Removed | ComponentState::Failed => {
            HookStatus::NotInstalled
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_part_of_an_agent_that_is_off_reads_off_and_not_not_installed() {
        let kit = |state| crate::model::KitSnapshot {
            components: vec![crate::model::KitComponentSnapshot {
                id: hide_kit::ComponentId::ClaudeCodeHook,
                label: String::new(),
                state,
                why: None,
                location: None,
                repairs: crate::model::reinstall_repairs(state, None, true),
            }],
            ..Default::default()
        };
        assert_eq!(
            device_hook_status(
                false,
                &kit(hide_kit::ComponentState::Installed),
                HookDialect::ClaudeCode
            ),
            Some(hide_agent_hooks::HookStatus::Installed {
                version: hide_agent_hooks::HOOK_ENTRY_VERSION
            })
        );
        assert_eq!(
            device_hook_status(
                false,
                &kit(hide_kit::ComponentState::Off),
                HookDialect::ClaudeCode
            ),
            Some(hide_agent_hooks::HookStatus::Off)
        );
        assert_eq!(
            device_hook_status(
                false,
                &kit(hide_kit::ComponentState::NotInstalled),
                HookDialect::ClaudeCode
            ),
            Some(hide_agent_hooks::HookStatus::NotInstalled)
        );
    }

    #[test]
    fn opencode_grok_and_cursor_panes_are_judged_by_the_hook_piece_on_their_own_kit_row() {
        let piece = |state| crate::model::KitPieceSnapshot {
            state,
            why: None,
            location: None,
            repairs: crate::model::reinstall_repairs(state, None, true),
        };
        let kit = |id: &str, hook| crate::model::KitSnapshot {
            agents: vec![crate::model::KitAgentSnapshot {
                id: id.to_owned(),
                label: id.to_owned(),
                availability: hide_kit::Availability::Available,
                enabled: true,
                chosen: true,
                skill: piece(hide_kit::ComponentState::Installed),
                hook,
                partial: false,
                features: Vec::new(),
                sessions: None,
                update: None,
                doc_url: String::new(),
            }],
            ..Default::default()
        };
        use hide_agent_hooks::HookStatus;
        use hide_kit::ComponentState;
        for (dialect, id) in [
            (HookDialect::OpenCode, "opencode"),
            (HookDialect::Pi, "pi"),
            (HookDialect::Omp, "omp"),
            (HookDialect::Grok, "grok"),
            (HookDialect::Cursor, "cursor"),
        ] {
            for (state, status) in [
                (
                    ComponentState::Installed,
                    HookStatus::Installed {
                        version: hide_agent_hooks::HOOK_ENTRY_VERSION,
                    },
                ),
                // An edited entry, or another build's, still speaks.
                (
                    ComponentState::Outdated,
                    HookStatus::Outdated { version: 0 },
                ),
                (ComponentState::Off, HookStatus::Off),
                (ComponentState::Absent, HookStatus::RuntimeAbsent),
                (ComponentState::Removed, HookStatus::NotInstalled),
            ] {
                assert_eq!(
                    kit_hook_status(&kit(id, Some(piece(state))), dialect),
                    Some(status),
                    "{id}: {state:?}"
                );
            }
            // A kit not read yet, a row without the piece, or another
            // agent's row leaves it unknown.
            assert_eq!(kit_hook_status(&kit(id, None), dialect), None, "{id}");
            assert_eq!(
                kit_hook_status(&crate::model::KitSnapshot::default(), dialect),
                None,
                "{id}"
            );
            let other = if id == "grok" { "cursor" } else { "grok" };
            assert_eq!(
                kit_hook_status(&kit(other, Some(piece(ComponentState::Installed))), dialect),
                None,
                "{id}"
            );
            assert_eq!(
                device_hook_status(true, &kit(id, None), dialect),
                Some(HookStatus::NotInstalled),
                "{id}"
            );
        }
    }

    #[test]
    fn each_runtime_names_the_kit_adapter_whose_switch_governs_its_hook() {
        for runtime in AgentRuntime::ALL {
            let adapter = hide_kit::agents::adapter(adapter_id(runtime)).unwrap();
            assert_eq!(
                adapter.hook,
                hide_kit::HookSupport::Part(match runtime {
                    AgentRuntime::ClaudeCode => hide_kit::ComponentId::ClaudeCodeHook,
                    AgentRuntime::Codex => hide_kit::ComponentId::CodexHook,
                })
            );
        }
    }

    #[test]
    fn only_the_two_shipped_adapters_resolve_and_anything_else_says_so() {
        assert_eq!(runtime_of("claude"), Some(AgentRuntime::ClaudeCode));
        assert_eq!(runtime_of("Codex"), Some(AgentRuntime::Codex));
        assert_eq!(runtime_of("unknown"), None);
        assert_eq!(runtime_of(""), None);
    }
}
