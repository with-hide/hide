//! Which pane a process runs in, as its environment names it (PRD
//! engine-bundle-3-core-owns D-9): the one rule the `hide` CLI, the hook
//! helper and the daemon share, so each asks the core about the same pane.
//!
//! A pane names itself `HIDE_PANE_ID`, which its holder's node sets. The
//! name is only a claim: the daemon proves it against the pane's record and
//! the caller's process before it means anything (`hided::pane_auth`).
//!
//! A process that runs outside every pane although it inherited a pane's
//! name ([`detached`]) names none.

/// The variable a pane names itself by.
pub const HIDE_PANE_ID: &str = "HIDE_PANE_ID";

/// The variable Claude Code sets in each of its background sessions (its
/// job folder, `~/.claude/jobs/<id>`). Such a session runs under Claude
/// Code's own supervisor, which keeps the environment of whichever client
/// started it, so the `HIDE_PANE_ID` it carries names that client's pane, not
/// a pane it runs in or one that shows it: every background session, and
/// every spare one the supervisor keeps warm, spoke for that one pane
/// (Claude Code 2.1.333, reproduced 2026-12-02).
pub const CLAUDE_JOB_DIR: &str = "CLAUDE_JOB_DIR";

/// Whether `get` is the environment of a process that runs outside every
/// pane although it may carry a pane's name: a Claude Code background
/// session, and whatever it runs.
pub fn detached(mut get: impl FnMut(&str) -> Option<String>) -> bool {
    get(CLAUDE_JOB_DIR).is_some_and(|value| !value.is_empty())
}

/// The pane this process's environment names; an empty value names none.
pub fn from_env() -> Option<String> {
    named_by(|key| std::env::var(key).ok())
}

/// The pane `get` names, by the same rule as [`from_env`].
pub fn named_by(get: impl Fn(&str) -> Option<String>) -> Option<String> {
    if detached(&get) {
        return None;
    }
    get(HIDE_PANE_ID).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn a_claude_background_session_names_no_pane_whatever_it_inherited() {
        assert_eq!(
            named_by(env(&[(HIDE_PANE_ID, "w1:p2")])).as_deref(),
            Some("w1:p2")
        );
        assert_eq!(
            named_by(env(&[
                (HIDE_PANE_ID, "w1:p2"),
                (CLAUDE_JOB_DIR, "/Users/someone/.claude/jobs/793ac980"),
            ])),
            None
        );
        // An empty job folder is no background session.
        assert_eq!(
            named_by(env(&[(HIDE_PANE_ID, "w1:p2"), (CLAUDE_JOB_DIR, "")])).as_deref(),
            Some("w1:p2")
        );
    }
}
