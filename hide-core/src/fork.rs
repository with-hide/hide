//! Forking an agent pane into a new execution of the parent conversation.
//!
//! A fork asks the engine to create a pane and start the new agent, then
//! registers both exact executions in Hide and publishes lineage. This
//! module decides which panes can be forked; running the calls is
//! [`worker`]'s job.

mod antigravity;
pub(crate) mod worker;

use hide_agent_adapter::AgentAdapter;

/// An agent Hide forks, by its adapter: one it starts, whose definition says
/// how it opens a conversation as a new one (`[launch] fork`). The fork takes
/// the confirmed native session id; a reported path must first be converted by
/// the shared native reader proof before a control is offered.
pub(crate) fn forkable(agent_kind: &str) -> Option<&'static AgentAdapter> {
    hide_agent_adapter::start_adapter(agent_kind)
}

/// The kind a fork of an agent of `agent_kind` starts and the engine knows it
/// by: a built-in agent's engine kind, a copy's own id; `None` for one Hide
/// does not fork.
pub(crate) fn fork_kind(agent_kind: &str) -> Option<String> {
    forkable(agent_kind).and_then(|_| hide_agent_adapter::start_kind(agent_kind))
}

/// Where the operator put the fork when they chose it (PRD
/// fork-operator-root D-02): `Fork agent` opens it in a new tab right of the
/// source's tab, `Fork agent to the side` splits right inside the source's
/// tab. Every forkable agent takes both.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForkPlacement {
    Tab,
    Side,
}

/// Everything the fork needs, gathered before the runtime mutex is released
/// so the worker thread carries no reference back into runtime state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForkRequest {
    pub(crate) connection_generation: u64,
    pub parent_pane_id: String,
    /// The kind the fork starts ([`fork_kind`]).
    pub agent: String,
    pub session_id: String,
    pub(crate) source_reference: Option<crate::sidebar::SessionAgentSessionPayload>,
    pub cwd: Option<String>,
    /// The agent name the engine will list the fork under, unique per fork and
    /// already inside the engine's name rule (`fork_name`).
    pub name: String,
    /// The label `Fork agent`'s tab is made with: its checkout's next
    /// automatic tab label, which the strip replaces with the agent's title.
    pub tab_label: Option<String>,
    pub placement: ForkPlacement,
    pub(crate) codex_daemon: crate::codex_launch::CodexDaemon,
    /// The model and effort the source was started with, which the fork
    /// starts with after its resume arguments.
    pub launch: hide_agent_adapter::LaunchChoice,
    /// The profile the source runs with, which the fork runs with: the
    /// conversation it forks is in that profile's account (D-27).
    pub(crate) profile: Option<crate::launch::LaunchProfile>,
    /// The machine's 권한 for the agent as the fork was asked for.
    pub(crate) permission: crate::agent_permission::AgentPermission,
}

/// The engine's own rule for an agent name, quoted from the error it answers with:
/// it must start with a lowercase letter and carry only lowercase letters,
/// digits, `-` or `_`, in 1 to 32 characters.
pub const AGENT_NAME_LIMIT: usize = 32;

pub(crate) fn valid_agent_name(name: &str) -> bool {
    (1..=AGENT_NAME_LIMIT).contains(&name.len())
        && name.starts_with(|character: char| character.is_ascii_lowercase())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

/// A name no other pane's fork can collide with, that engine will accept.
///
/// `agent.start` takes the name as required, and two forks of the same parent
/// are the expected case, so the parent's id alone is not enough to keep them
/// apart.
///
/// The engine rejects a name that carries a capital or runs past 32 characters, and
/// a pane id is not required to be lowercase or short: `w2X:p2F` is an
/// ordinary id, and it produced `fork-w2X-p2F-2-1788624371518`, which the engine
/// refused with `invalid_agent_name`. The case is folded rather than replaced
/// so the id stays readable in the engine's agent list, and a name that would run
/// long keeps a readable head and a digest of the whole name, which is what
/// keeps two forks of different panes apart after the truncation.
pub fn fork_name(parent_pane_id: &str, nonce: &str) -> String {
    bounded_name(format!(
        "{FORK_PREFIX}{}-{}",
        sanitize(parent_pane_id),
        sanitize(nonce)
    ))
}

/// The name a woken agent gets when it had none of its own: one per pane,
/// inside the engine's rule by the same folding and truncation a fork name uses.
pub fn wake_name(pane_id: &str) -> String {
    bounded_name(format!("wake-{}", sanitize(pane_id)))
}

/// The name of an agent a task starts in the pane it made (an issue's Start,
/// a pull request's 맡기기, New agent): the engine refuses a name another agent
/// already holds, so it is the pane's, like a wake's, and two tasks running
/// the same provider never collide.
pub fn task_agent_name(kind: &str, pane_id: &str) -> String {
    bounded_name(format!("hide-{}-{}", sanitize(kind), sanitize(pane_id)))
}

/// Every fork name's head, which `bounded_name` keeps.
const FORK_PREFIX: &str = "fork-";

/// Whether Hide made `name` up for the `kind` agent in `pane_id` rather than
/// someone giving it: that pane's task or wake name, or a fork's, which
/// spells its parent's pane and a sequence. Such a name only spells a pane
/// id, so ⌘K neither draws nor finds an agent by it.
pub(crate) fn hide_made_name(name: &str, kind: &str, pane_id: &str) -> bool {
    name == task_agent_name(kind, pane_id) || name == wake_name(pane_id) || is_fork_name(name)
}

/// Whether `name` has the shape `fork_name` gives it: the parent's pane, the
/// fork's sequence and its time in milliseconds, or that cut by
/// `bounded_name` to the limit with a digest at its end. The fork's parent is
/// not known from the child's row, so the shape is all there is to compare;
/// a name someone gave that merely starts with `fork-` keeps its name.
fn is_fork_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(FORK_PREFIX) else {
        return false;
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let mut parts = rest.rsplitn(3, '-');
    let whole = matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(millis), Some(sequence), Some(parent))
            if digits(millis) && digits(sequence) && !parent.is_empty()
    );
    let cut = name.len() == AGENT_NAME_LIMIT
        && name.rsplit_once('-').is_some_and(|(_, digest)| {
            digest.len() == DIGEST_CHARACTERS
                && digest
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        });
    whole || cut
}

fn bounded_name(full: String) -> String {
    if full.len() <= AGENT_NAME_LIMIT {
        return full;
    }
    let digest = digest_of(&full);
    let head = AGENT_NAME_LIMIT - digest.len() - 1;
    format!("{}-{}", &full[..head], digest)
}

/// How many hex characters `digest_of` writes.
const DIGEST_CHARACTERS: usize = 12;

/// Twelve hex characters of a hash of the whole name, so what truncation drops
/// still tells two names apart. `DefaultHasher::new` is seeded with fixed
/// keys, so the same name gives the same digest in every process.
fn digest_of(value: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    format!(
        "{:0width$x}",
        hasher.finish() & 0xffff_ffff_ffff,
        width = DIGEST_CHARACTERS
    )
}

fn sanitize(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = sanitized.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "pane".to_owned()
    } else {
        trimmed
    }
}

/// Whether the provider and confirmed native identity permit a fork.
/// A native path must pass the shared reader's proof before becoming this id.
pub fn is_forkable(agent_kind: Option<&str>, session_id: Option<&str>) -> bool {
    let Some(agent_kind) = agent_kind else {
        return false;
    };
    forkable(agent_kind).is_some()
        && session_id.is_some_and(|session_id| !session_id.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row the engine lists running `kind` with `session`.
    fn listed(kind: &str, session: Option<&str>) -> crate::model::SidebarAgentSnapshot {
        let agent = serde_json::json!({
            "id": "w1:p2", "pane_id": "w1:p2", "agent": kind, "agent_status": "idle", "state_change_seq": 1,
        });
        let mut row = crate::sidebar::project_agents(
            crate::sidebar::owned_label_fixture(serde_json::json!({"agents": [agent]})).unwrap(),
        )
        .agents
        .remove(0);
        row.session_id = session.map(str::to_owned);
        row
    }

    #[test]
    fn a_forkable_agent_with_a_session_offers_fork_and_one_without_says_why() {
        let fork = |kind, session| crate::runtime::pane_fork_snapshot(Some(&listed(kind, session)));
        let ready = fork("claude", Some("s-1"));
        assert!(ready.available && ready.reason.is_none());
        let waiting = fork("claude", None);
        assert!(!waiting.available);
        assert!(waiting.reason.is_some());
        // An agent that has no fork command, and a pane with no agent, offer
        // nothing and owe no reason.
        let never = fork("cursor", Some("s-1"));
        assert!(!never.available && never.reason.is_none());
        assert_eq!(
            crate::runtime::pane_fork_snapshot(None),
            crate::model::PaneForkSnapshot::default()
        );
    }

    /// A copy's row keeps the copy's kind and reads as its base: its session
    /// is read by the base's reader, it is named by its own definition, and
    /// nothing that would start its base's program in its place is offered
    /// (#3616).
    #[test]
    fn a_copy_reads_as_its_base_under_its_own_name_and_offers_no_fork_or_sleep() {
        crate::test_tables::install();
        let row = listed("myclaude", Some("s-1"));
        assert_eq!(row.agent_kind, "myclaude");
        assert_eq!(row.identity_label, "My Claude");
        assert_eq!(crate::sidebar::provider_name(Some("myclaude")), "My Claude");
        assert_eq!(
            hide_session::Agent::from_kind("myclaude"),
            hide_session::Agent::from_kind("claude")
        );
        assert_eq!(
            crate::agent_hooks::runtime_of("myclaude"),
            crate::agent_hooks::runtime_of("claude")
        );
        assert_eq!(hide_agent_adapter::start_kind("myclaude"), None);
        let fork = crate::runtime::pane_fork_snapshot(Some(&row));
        assert!(!fork.available && fork.reason.is_none());
        assert_eq!(
            crate::agent_sleep::sleep_refusal(&row, crate::agent_sleep::SleepMachine::Core),
            Some(crate::model::AgentActionRefusal::Unsupported)
        );
    }

    #[test]
    fn only_agents_with_a_known_fork_command_are_forkable() {
        assert!(is_forkable(Some("claude"), Some("session")));
        assert!(is_forkable(Some("Codex"), Some("session")));
        for row in hide_agent_adapter::ADAPTERS {
            assert!(is_forkable(Some(row.engine_kind), Some("session")));
        }
        assert!(!is_forkable(Some("gemini"), Some("session")));
        assert!(!is_forkable(None, Some("session")));
    }

    /// A fork of a copy Hide starts opens the copy again, never the agent it
    /// copies: the request's kind is what its pane's row is checked against
    /// and what the engine is asked to start (found on omo, 2026-12-26).
    #[test]
    fn a_fork_of_a_copy_starts_the_copy_and_one_of_a_built_in_agent_its_engine_kind() {
        use hide_agent_adapter::definition::{Catalog, UserFile};
        let _tables = crate::test_tables::own();
        let read = Catalog::read(vec![UserFile::Text {
            name: "mine.toml".to_owned(),
            text: "schema = 1\nid = \"mine\"\nname = \"Mine\"\nbased_on = \"antigravity\"\nexecutables = [\"mine\"]\n".to_owned(),
        }, UserFile::Text {
            name: "own.toml".to_owned(),
            text: "schema = 1\nid = \"own\"\nname = \"Own\"\nbased_on = \"claude-code\"\nexecutables = [\"own\"]\nhome = \"~/.own\"\n".to_owned(),
        }]);
        hide_agent_adapter::replace_copies(&read.definitions);
        assert_eq!(fork_kind("own").as_deref(), Some("own"));
        assert_eq!(fork_kind("claude-code").as_deref(), Some("claude"));
        assert_eq!(fork_kind("mine"), None, "a copy with no folder of its own");
        assert_eq!(fork_kind("gemini"), None);
    }

    #[test]
    fn an_agent_without_a_recorded_session_is_not_forkable() {
        assert!(!is_forkable(Some("claude"), None));
        assert!(!is_forkable(Some("claude"), Some("  ")));
    }

    #[test]
    fn two_forks_of_one_parent_do_not_share_a_name() {
        assert_ne!(fork_name("w1:p2", "abc"), fork_name("w1:p2", "def"));
        assert_eq!(fork_name("w1:p2", "abc"), "fork-w1-p2-abc");
    }

    /// ⌘K draws and finds an agent by a name someone gave it, never by one
    /// Hide made up from a pane id.
    #[test]
    fn only_the_names_hide_made_from_a_pane_read_as_hide_made() {
        let long_parent = "workspace-with-a-very-long-name:pane-42";
        for made in [
            task_agent_name("claude", "w4:p1"),
            wake_name("w4:p1"),
            fork_name("w2X:p2F", "2-1788624371518"),
            fork_name(long_parent, "17-1788624371518"),
        ] {
            assert!(hide_made_name(&made, "claude", "w4:p1"), "{made:?}");
        }
        for given in [
            "observer-instant-pane-topology",
            "fork-reviewer",
            "fork-w1-p2-review",
            "hide-claude-w8-p1",
            "hide-codex-w4-p1",
        ] {
            assert!(!hide_made_name(given, "claude", "w4:p1"), "{given:?}");
        }
    }

    #[test]
    fn two_tasks_running_one_provider_get_names_the_engine_accepts_and_keeps_apart() {
        let first = task_agent_name("claude", "w4:p1");
        let second = task_agent_name("claude", "w8P:p1");
        assert_eq!(first, "hide-claude-w4-p1");
        assert_ne!(first, second);
        assert!(engine_accepts(&first) && engine_accepts(&second));
    }

    /// The engine's own rule, from the error it answers an unacceptable name with:
    /// `agent name must start with a lowercase letter and contain only
    /// lowercase letters, digits, '-' or '_' (1-32 characters)`.
    fn engine_accepts(name: &str) -> bool {
        let length = name.chars().count();
        (1..=32).contains(&length)
            && name.starts_with(|character: char| character.is_ascii_lowercase())
            && name.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '-'
                    || character == '_'
            })
    }

    /// R12. A pane id is not required to be lowercase. `w2X:p2F` is an
    /// ordinary one, and the name it used to produce was refused by the engine with
    /// `invalid_agent_name`, so the fork made no pane and the operator saw
    /// only the failure. Every fork in the run that shipped this happened to
    /// be from a lowercase pane id, which is why none of them hit it.
    #[test]
    fn a_pane_id_with_capitals_still_makes_a_name_the_engine_accepts() {
        // Both were refused in the field: a capital in the pane part, and a
        // capital in the workspace part.
        for (pane_id, nonce, expected) in [
            ("w2X:p2F", "2-1788624371518", "fork-w2x-p2f-2-1788624371518"),
            ("w4G:pQ", "1-1788624890761", "fork-w4g-pq-1-1788624890761"),
        ] {
            let name = fork_name(pane_id, nonce);
            assert_eq!(name, expected);
            assert!(engine_accepts(&name), "The engine would refuse {name:?}");
        }
    }

    /// Nothing may be added to the name afterwards: a long pane id and a long
    /// nonce have to come back inside the rule on their own, and still tell
    /// two forks apart.
    #[test]
    fn a_long_name_is_cut_to_the_engine_s_limit_and_still_separates_two_forks() {
        let long_pane = "workspace-with-a-very-long-name:pane-42";
        let first = fork_name(long_pane, "17-1788624371518");
        let second = fork_name(long_pane, "18-1788624371518");
        let other_pane = fork_name(
            "workspace-with-a-very-long-name:pane-43",
            "17-1788624371518",
        );

        for name in [&first, &second, &other_pane] {
            assert!(engine_accepts(name), "The engine would refuse {name:?}");
        }
        assert_ne!(first, second, "two forks of one parent share a name");
        assert_ne!(first, other_pane, "forks of two parents share a name");
        assert_eq!(
            fork_name(long_pane, "17-1788624371518"),
            first,
            "the name is not stable"
        );
    }
}
