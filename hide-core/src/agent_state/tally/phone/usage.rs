//! What a phone sees of the agents' usage (mission-177): the windows the
//! operator pinned on the desktop, and the limits of every agent this
//! machine reads and of each of its profiles there. The values are the
//! desktop's own (`usage::model`, `usage::prefs`), so one set of rules draws
//! both (`web/src/usage.ts`). It carries no token count, no cost, no account
//! id and no folder: a profile goes by the name the operator gave it, and the
//! built-in account by whose sign-in it is.

use serde::Serialize;

use crate::model::{BUILT_IN_PROFILE, RestSections};
use crate::usage::model::{AgentUsage, Cell, LimitReading, ProfileUsage, UsageSnapshot};
use crate::usage::prefs::UsagePreferences;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PhoneUsage {
    /// The desktop's pins and the agents it hides (`ui_state.usage`).
    pub preferences: UsagePreferences,
    /// Every agent whose limits this machine can read; none until the core
    /// was read.
    pub agents: Vec<PhoneAgentUsage>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneAgentUsage {
    /// The agent's engine kind, as a pin names it.
    pub agent: String,
    /// The limits of its built-in account.
    pub limits: Cell<LimitReading>,
    /// Whose sign-in that account is, which names it beside the profiles.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<PhoneProfileUsage>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneProfileUsage {
    /// The profile's name.
    pub label: String,
    /// It runs in the account of a row before it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// Absent for a profile in the agent's default account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limits: Option<Cell<LimitReading>>,
}

impl PhoneUsage {
    /// The projection of `usage` beside the pins and the profile names of
    /// `rest`, on the core's own machine `node`, whose limits these are.
    pub fn project(usage: &UsageSnapshot, rest: &RestSections, node: &str) -> Self {
        let listed = rest
            .navigator
            .devices
            .iter()
            .find(|device| device.id == node)
            .and_then(|device| device.kit.profiles.as_ref());
        let named = listed
            .map(|list| list.profiles.as_slice())
            .unwrap_or_default();
        let who = |row: &AgentUsage| {
            let who = listed?.sign_in(&row.agent, BUILT_IN_PROFILE)?;
            (!row.profiles.is_empty()).then(|| who.name.clone())
        };
        let label = |row: &ProfileUsage| {
            // A row whose profile left the list since is gone with it.
            let profile = named.iter().find(|profile| profile.id == row.id)?;
            Some(PhoneProfileUsage {
                label: profile.name.clone(),
                shared: row.shared,
                limits: row.limits.clone(),
            })
        };
        let agents = usage.nodes.first().map_or(&[][..], |own| &own.agents);
        Self {
            preferences: rest.ui_state.usage.clone(),
            agents: agents
                .iter()
                .filter(|row| row.limits != Cell::Unsupported)
                .map(|row| PhoneAgentUsage {
                    agent: row.agent.clone(),
                    limits: row.limits.clone(),
                    who: who(row),
                    profiles: row.profiles.iter().filter_map(label).collect(),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CoreOptions, ProfilesSnapshot, Snapshot};
    use crate::usage::model::{Freshness, Scope, WindowKind, WindowOutcome, WindowReading};
    use serde_json::json;

    fn reading(used: f64) -> Cell<LimitReading> {
        Cell::Reading {
            value: LimitReading {
                windows: vec![WindowReading {
                    kind: WindowKind::Weekly,
                    scope: Scope::All,
                    outcome: WindowOutcome::Open {
                        used_percent: used,
                        resets_at_s: 2_000,
                    },
                }],
            },
            freshness: Freshness::Stale,
            observed_at_ms: 1_000,
        }
    }

    /// The phone is told the pins, each agent's and profile's windows with
    /// when they were read and reset, each profile by its name and the built-in
    /// account by whose sign-in it is; no token, cost, account folder or
    /// profile id goes with them.
    #[test]
    fn the_phone_reads_the_pins_and_each_accounts_windows_alone() {
        let options: CoreOptions = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let mut snapshot = Snapshot::initial(&options);
        let own = snapshot
            .navigator
            .devices
            .iter_mut()
            .find(|device| device.id == "test-node")
            .expect("the core's own machine");
        own.kit.profiles = Some(ProfilesSnapshot::from_list(
            &serde_json::from_value(json!({
                "version": 1,
                "profiles": [{
                    "id": "p-secret-id", "kind": "claude", "name": "회사",
                    "account": {"folder": "/accounts/.claude-work"}, "version": 1,
                }],
                "who": {"claude-code": {"default": {"name": "me@example.invalid"}}},
            }))
            .unwrap(),
        ));
        let rows = &mut snapshot.usage.nodes[0].agents;
        let claude = rows.iter_mut().find(|row| row.agent == "claude").unwrap();
        claude.limits = reading(52.0);
        claude.profiles = vec![
            ProfileUsage {
                id: "p-secret-id".into(),
                shared: false,
                limits: Some(reading(81.0)),
            },
            ProfileUsage {
                id: "p-removed".into(),
                shared: false,
                limits: Some(reading(3.0)),
            },
        ];
        let rest = RestSections::capture(&snapshot, None, 1);
        let sent =
            serde_json::to_value(PhoneUsage::project(&snapshot.usage, &rest, "test-node")).unwrap();
        assert_eq!(
            sent["preferences"],
            serde_json::to_value(&snapshot.ui_state.usage).unwrap()
        );
        let claude = sent["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["agent"] == "claude")
            .unwrap();
        let window = |used: f64| {
            json!({
                "state": "reading", "freshness": "stale", "observed_at_ms": 1_000,
                "value": {"windows": [{
                    "kind": "weekly", "scope": {"kind": "all"},
                    "outcome": {"state": "open", "used_percent": used, "resets_at_s": 2_000},
                }]},
            })
        };
        assert_eq!(
            claude,
            &json!({
                "agent": "claude", "limits": window(52.0), "who": "me@example.invalid",
                "profiles": [{"label": "회사", "limits": window(81.0)}],
            })
        );
        // An agent Hide cannot read the limits of is not listed.
        assert!(
            sent["agents"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| row["limits"]["state"] != "unsupported"),
            "{sent}"
        );
        let text = sent.to_string();
        for private in ["p-secret-id", ".claude-work", "consumption", "usd"] {
            assert!(!text.contains(private), "{private} reached the phone");
        }
    }
}
