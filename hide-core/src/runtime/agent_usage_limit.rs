//! Settings › Agents › 사용 한도 무시: the agents the operator keeps using in
//! missions past their weekly usage limit, such as one with extra usage
//! turned on, and the one event that changes it. `hide agent catalog` is its
//! only reader (`runtime::agent_catalog`); Hide AI's own limit
//! (`runtime::usage_limit`) never reads it.
//!
//! It is one choice for this core's own machine, whose accounts are the only
//! ones Hide reads a weekly figure of, and it covers every profile of the
//! agent.

use serde::Deserialize;

use super::Runtime;

/// `agent_usage_limit_set`: whether one agent's usage limit is ignored.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AgentUsageLimitSetPayload {
    agent: String,
    ignored: bool,
}

/// The built-in agent `agent` names by any of its spellings, when Hide reads
/// its weekly usage: the agents whose limit can be ignored, for the event and
/// for a stored choice alike.
pub(crate) fn weekly_usage_agent(agent: &str) -> Option<&'static hide_agent_adapter::AgentAdapter> {
    hide_agent_adapter::builtin_adapter(agent).filter(|row| row.usage.limits.weekly.is_some())
}

impl Runtime {
    /// Whether the operator ignores the usage limit of the built-in agent
    /// `id` on this core's machine.
    pub(super) fn usage_limit_ignored(&self, id: &str) -> bool {
        self.snapshot
            .ui_state
            .agent_usage_limit_ignored
            .contains(id)
    }

    /// Records the choice, saving only the agents whose limit is ignored;
    /// the same choice again changes nothing (engineering rule 11).
    pub(super) fn set_agent_usage_limit(&mut self, payload: AgentUsageLimitSetPayload) -> bool {
        let Some(row) = weekly_usage_agent(&payload.agent) else {
            self.set_error(
                "agent_usage_limit.unknown_agent",
                format!("Hide reads no weekly usage of {}", payload.agent),
                false,
            );
            return true;
        };
        let ignored = &mut self.snapshot.ui_state.agent_usage_limit_ignored;
        let changed = if payload.ignored {
            ignored.insert(row.id.to_owned())
        } else {
            ignored.remove(row.id)
        };
        if changed {
            self.persist_ui_state();
        }
        changed
    }
}
