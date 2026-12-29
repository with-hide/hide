//! Which pane a hook's report speaks for, as its environment names it (PRD
//! engine-bundle-3-core-owns D-9): the rule the hook helper and its plugins
//! share, so each asks the core about the same pane.
//!
//! A pane names itself `HIDE_PANE_ID`, which its holder's node sets. The
//! name is only a claim: the daemon proves it against the pane's record and
//! the caller's process before it means anything (`hided::pane_auth`).
//!
//! A process that may run outside every pane although it inherited a pane's
//! name ([`detached`]) reports for none. A `hide` command keeps the name all
//! the same (`hided::env`): it asks as the pane, and the daemon's proof of
//! the caller's process decides whether it is the pane's or its folder's.

/// The variable a pane names itself by.
pub const HIDE_PANE_ID: &str = "HIDE_PANE_ID";

/// The variable Claude Code sets in each session its own supervisor runs
/// (its job folder, `~/.claude/jobs/<id>`): a background session, and, as
/// seen on 2.1.346, also a pane's own conversation once its client takes up
/// a spare process the supervisor keeps warm. On 2.1.333 the supervisor kept the
/// environment of whichever client started it, so the `HIDE_PANE_ID` such a
/// session carried named that client's pane, not a pane it runs in or one
/// that shows it: every background session, and every spare one, spoke for
/// that one pane (reproduced 2026-12-02).
pub const CLAUDE_JOB_DIR: &str = "CLAUDE_JOB_DIR";

/// The variable Claude Code names the session by in every command it runs.
pub const CLAUDE_CODE_SESSION_ID: &str = "CLAUDE_CODE_SESSION_ID";

/// The background session this process was run by, which its pane's name
/// does not say ([`detached`]): what a `hide` command names itself by beside
/// that pane, so the core credits the Views it opens to the agent whose
/// conversation the session is. A claim that decides nothing else
/// (`hide_core::workspace_control::Caller::Background`).
pub fn background_session() -> Option<String> {
    background_session_named_by(|key| std::env::var(key).ok())
}

/// The background session `get` names, by the same rule as
/// [`background_session`].
pub fn background_session_named_by(get: impl Fn(&str) -> Option<String>) -> Option<String> {
    if !detached(&get) {
        return None;
    }
    get(CLAUDE_CODE_SESSION_ID).filter(|session| !session.is_empty())
}

/// Whether `get` is the environment of a process whose hook reports speak
/// for no pane although it may carry a pane's name: a session Claude Code's
/// supervisor runs, and whatever it runs.
pub fn detached(mut get: impl FnMut(&str) -> Option<String>) -> bool {
    get(CLAUDE_JOB_DIR).is_some_and(|value| !value.is_empty())
}

/// The pane this process speaks for: the one its environment names, an empty
/// value naming none, or, for a process that names a conversation, the one
/// the daemon found ([`speak_for`]), whatever pane its environment carries.
pub fn from_env() -> Option<String> {
    if session().is_some() {
        return SPOKEN_FOR.get().cloned();
    }
    named()
}

/// The pane this process's environment names, by which the daemon hears from
/// inside a pane which conversation the pane shows: for a process that names
/// a conversation it is only that claim, and [`from_env`] says whom it speaks
/// for.
pub fn named() -> Option<String> {
    if NOBODYS.get().is_some() {
        return None;
    }
    named_by(|key| std::env::var(key).ok())
}

/// The variable gjc 0.24.1 sets in every shell it starts, and in no process
/// of its own.
const GJC_SHELL: &str = "GJCCODE";

static NOBODYS: std::sync::OnceLock<()> = std::sync::OnceLock::new();

/// Has an agent's call from a shell of gjc's speak for no pane and no seat:
/// the variables there are the outer conversation's, and an agent started in
/// it is neither. The guards, which ask for no pane, hold there; whether the
/// call stands outside is the answer, for the caller to say nothing else.
/// Said here and not in each agent's script, so a script an earlier Hide
/// installed is held to it too.
///
/// Not for an agent whose conversations share one background process: that
/// process keeps the shell it was first started from, whoever asks later.
/// A `hide` command asks nothing here, since gjc itself runs it there.
pub fn stands_outside_in_a_gjc_shell() -> bool {
    if std::env::var_os(GJC_SHELL).is_some() {
        let _ = NOBODYS.set(());
    }
    NOBODYS.get().is_some()
}

/// The pane `get` names, by the same rule as [`from_env`].
pub fn named_by(get: impl Fn(&str) -> Option<String>) -> Option<String> {
    if detached(&get) {
        return None;
    }
    get(HIDE_PANE_ID).filter(|value| !value.is_empty())
}

/// The variable a caller from an agent's shared background process names the
/// conversation it speaks for by (`hide_agent_adapter::definition::Shared`).
/// Such a process runs in no pane, so what it starts carries the environment
/// of whichever pane started it first, and a pane that names is not the
/// caller's. The daemon takes the word only from a caller the kernel shows
/// under that process, and finds the pane by itself
/// (`hide_host::shared_process`). From inside a pane, beside
/// [`HIDE_PANE_ID`], it says that the pane shows that conversation.
pub const HIDE_SESSION: &str = "HIDE_SESSION";

/// The pane the daemon answered that shows this process's conversation
/// ([`speak_for`]).
static SPOKEN_FOR: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Takes `pane`, which the daemon found to show this process's conversation,
/// as the pane it speaks for. Until then a process that names a conversation
/// speaks for none.
pub fn speak_for(pane: String) {
    let _ = SPOKEN_FOR.set(pane);
}

/// The conversation this process's environment names; an empty value names
/// none.
pub fn session() -> Option<String> {
    std::env::var(HIDE_SESSION)
        .ok()
        .filter(|value| !value.is_empty())
}

/// The variable a Hide Bot seat's process names its seat's reference by,
/// which the core hands it as it starts the process (`hide_desk::adapter`).
pub const HIDE_CAP_REF: &str = "HIDE_CAP_REF";

/// What a pane's own shell gives a `hide` command to say whose it is. A script
/// in an agent's shared process takes them out of what that process starts,
/// where they are the pane's that started it first (`crate::plugin`).
pub(crate) const GIVEN_NAMES: [&str; 5] = [
    HIDE_PANE_ID,
    HIDE_SESSION,
    crate::route::INSTALL_VARIABLE,
    HIDE_CAP_REF,
    crate::route::STATE_VARIABLE,
];

/// What a hook's own records and logs name a Hide Bot seat by, in the place
/// a pane's id goes.
pub const SEAT: &str = "hide-bot-seat";

/// Whether this process runs in a Hide Bot seat (ADR 0068): it names no
/// pane and carries the reference the core handed the seat's process. Only
/// a claim, as a pane's name is: the daemon proves it by the seat's process
/// before it answers as that seat.
pub fn in_seat() -> bool {
    NOBODYS.get().is_none() && seat_named_by(|key| std::env::var(key).ok())
}

/// Whether `get` names a Hide Bot seat, by the same rule as [`in_seat`].
pub fn seat_named_by(get: impl Fn(&str) -> Option<String>) -> bool {
    !detached(&get)
        && named_by(&get).is_none()
        && get(HIDE_CAP_REF).is_some_and(|value| !value.is_empty())
}

/// The name a hook's records and logs give the caller: the pane it runs in,
/// or [`SEAT`] in a Hide Bot seat; none outside both.
pub fn caller() -> Option<String> {
    from_env().or_else(|| in_seat().then(|| SEAT.to_owned()))
}

/// The reference a Hide Bot seat's process was handed, when this process
/// runs in one.
pub fn seat_reference() -> Option<std::path::PathBuf> {
    in_seat()
        .then(|| std::env::var_os(HIDE_CAP_REF))
        .flatten()
        .map(std::path::PathBuf::from)
}

/// What the record of the caller's sessions is kept under: the pane it runs
/// in, or in a Hide Bot seat that seat's process, by the reference it was
/// handed ([`seat_record`]), so no seat's sessions push another live seat's
/// out of a shared record (ADR 0068); none outside both.
pub fn record_key() -> Option<String> {
    from_env().or_else(|| seat_reference().map(|reference| seat_record(&reference)))
}

/// The record name of the seat whose reference is `reference`: [`SEAT`] and
/// the reference's own name, which the daemon removes with the seat's
/// capability (`counters::forget_ended_seats`).
pub fn seat_record(reference: &std::path::Path) -> String {
    let name = reference
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{SEAT}-{name}")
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
                (CLAUDE_JOB_DIR, "~/.claude/jobs/793ac980"),
            ])),
            None
        );
        // Its commands name the session that ran them; a pane's own agent
        // is named by its pane.
        let background = [
            (HIDE_PANE_ID, "w1:p2"),
            (CLAUDE_JOB_DIR, "~/.claude/jobs/793ac980"),
            (CLAUDE_CODE_SESSION_ID, "793ac980-1"),
        ];
        assert_eq!(
            background_session_named_by(env(&background)).as_deref(),
            Some("793ac980-1")
        );
        assert_eq!(
            background_session_named_by(env(&[
                (HIDE_PANE_ID, "w1:p2"),
                (CLAUDE_CODE_SESSION_ID, "793ac980-1"),
            ])),
            None
        );
        // A seat names no pane and carries its reference; a pane's
        // reference never makes it a seat.
        assert!(seat_named_by(env(&[(
            HIDE_CAP_REF,
            "/s/pane-capabilities/a.json"
        )])));
        assert!(!seat_named_by(env(&[
            (HIDE_PANE_ID, "w1:p2"),
            (HIDE_CAP_REF, "/s/pane-capabilities/a.json"),
        ])));
        assert!(!seat_named_by(env(&[(HIDE_CAP_REF, "")])));
        assert!(!seat_named_by(env(&[])));
        // An empty job folder is no background session.
        assert_eq!(
            named_by(env(&[(HIDE_PANE_ID, "w1:p2"), (CLAUDE_JOB_DIR, "")])).as_deref(),
            Some("w1:p2")
        );
    }
}
