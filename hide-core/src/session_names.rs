//! The name a person gives a session in Hide, and the one rule that says
//! which person-given name a session shows (docs/adr/0021-agent-labels.md,
//! A session's name).
//!
//! A session has one name. A person gives it in Hide (a row's, a pane's or
//! a tab's `Rename…`, or `hide session rename`) or inside the agent (Claude
//! Code's `/rename`, Grok's and omp's manual titles, read by each agent's
//! reader as the session's manual title). The later of the two wins, and
//! either beats the agent's automatic title and Hide AI's goal. Hide keeps
//! its name with the agent's manual title as it stood when the name was
//! given (`over`): while the agent's manual title is still that one, Hide's
//! name shows; once the agent reports another, the agent renamed it later
//! and its name shows. Re-reading the agent's old lines reports the title
//! the name was given over, so it never brings an older agent name back.
//!
//! The links ledger keeps the name with the session's other titles and its
//! writer drops it once the agent renamed later; the runtime keeps a copy
//! for the rows it draws ([`SessionNames`]); every reader asks [`shown`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::links::ledger::SessionIdentity;

/// The most characters a name takes, as a row shows a title.
pub const NAME_CHARS: usize = 80;

/// The most names the runtime holds for the rows it draws; the ledger keeps
/// every one its retention keeps.
pub(crate) const NAME_LIMIT: usize = 2_000;

/// A name a person gave a session in Hide.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HideName {
    pub name: String,
    /// The agent's own manual title when the name was given; none when it
    /// had none.
    pub over: Option<String>,
}

/// The person-given name the session shows: Hide's while `agent_manual` is
/// the title it was given over (or not known), else the agent's own manual
/// title. Every surface and every store read takes it from here.
pub(crate) fn shown<'a>(
    agent_manual: Option<&'a str>,
    hide: Option<&'a HideName>,
) -> Option<&'a str> {
    match hide {
        Some(hide) if !superseded(agent_manual, hide) => Some(hide.name.as_str()),
        _ => agent_manual,
    }
}

/// The agent's own manual title a Hide name is compared with: as the row's
/// last read that reached the end of the session's records left it (a read
/// that starts from the ledger's title, which moves only with such a read
/// while the session holds a Hide name), else, for a row no read describes,
/// its record's.
pub(crate) fn agent_manual<'a>(
    facts: Option<&'a crate::request_view::RowFacts>,
    record: Option<&'a crate::links::ledger::SessionMetadata>,
) -> Option<&'a str> {
    match facts {
        Some(facts) => facts.native_custom_title_settled.as_deref(),
        None => record.and_then(|record| record.manual_title.as_deref()),
    }
    .filter(|title| !title.trim().is_empty())
}

/// A name as the ledger keeps it, in its two columns.
pub(crate) fn of_columns(name: Option<String>, over: Option<String>) -> Option<HideName> {
    name.map(|name| HideName { name, over })
}

/// [`shown`] over the ledger's columns: the agent's manual title and the
/// Hide name with what it was given over.
pub(crate) fn shown_of_columns(
    manual: Option<String>,
    name: Option<String>,
    over: Option<String>,
) -> Option<String> {
    let hide = of_columns(name, over);
    shown(manual.as_deref(), hide.as_ref()).map(str::to_owned)
}

/// Whether the agent renamed the session after `hide` was given: its manual
/// title is known and is another one. An unknown manual title (nothing read
/// yet, a record reset) is no rename.
pub(crate) fn superseded(agent_manual: Option<&str>, hide: &HideName) -> bool {
    agent_manual.is_some_and(|manual| Some(manual) != hide.over.as_deref())
}

/// What a person typed as a session's name: trimmed, one line, at most
/// [`NAME_CHARS`] characters; an empty one clears the name.
pub(crate) fn typed(name: &str) -> Result<Option<String>, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    if name.chars().any(char::is_control) {
        return Err("session_name_invalid");
    }
    if name.chars().count() > NAME_CHARS {
        return Err("session_name_too_long");
    }
    Ok(Some(name.to_owned()))
}

/// The runtime's copy of the names, for the rows it draws: read from the
/// ledger once its worker opens it, changed at once by a rename, and laid on
/// each row's payload after the label overlay (`Runtime::lay_session_names`).
///
/// It holds the same names as the ledger, at most [`NAME_LIMIT`]: a rename
/// past the limit lets go of the oldest name no row draws, here and in the
/// ledger alike (`Runtime::rename_session` writes its clear), so the two never
/// differ and nothing has to be read back; with every held name drawn the
/// rename is refused. When retention removes a session
/// (`Runtime::ingest_link_pruned`), its name leaves with the session's other
/// titles and its row shows its automatic name again.
#[derive(Default)]
pub(crate) struct SessionNames {
    held: BTreeMap<SessionIdentity, Held>,
    /// The `at` the next rename takes; the saved names take the ones below
    /// zero, the least recently active session's lowest.
    next_at: i64,
    pub(crate) load: Load,
    /// After a failed read, the first session publish from this time on
    /// reads the saved names again (`Runtime::lay_session_names`).
    pub(crate) retry_at_ms: u64,
}

/// One held name and when it was given or read, so a full copy lets go of
/// its oldest. `name: None` is a name cleared before the saved names were
/// read, so the read cannot bring it back.
#[derive(Debug)]
struct Held {
    name: Option<HideName>,
    at: i64,
}

/// Whether the saved names have been read into the runtime.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Load {
    #[default]
    Idle,
    Loading,
    Ready,
}

/// How long a failed read of the saved names waits before the next publish
/// reads them again: a read refused at once (the link worker's calls full)
/// is not repeated on every publish.
pub(crate) const RESTORE_RETRY_MS: u64 = 30_000;

impl SessionNames {
    pub(crate) fn get(&self, session: &SessionIdentity) -> Option<&HideName> {
        self.held.get(session).and_then(|held| held.name.as_ref())
    }

    /// Whether no name is held, so a publish has none to lay.
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// What naming `session` asks of a full copy: nothing (`Ok(None)`), the
    /// oldest held name no row in `drawn` draws, to let go of first
    /// (`Ok(Some)`), or a refusal when every held name is drawn.
    pub(crate) fn room(
        &self,
        session: &SessionIdentity,
        drawn: impl Fn(&SessionIdentity) -> bool,
    ) -> Result<Option<SessionIdentity>, &'static str> {
        if self.held.contains_key(session) || self.held.len() < NAME_LIMIT {
            return Ok(None);
        }
        self.held
            .iter()
            .filter(|(held, _)| !drawn(held))
            .min_by_key(|(_, held)| held.at)
            .map(|(held, _)| Some(held.clone()))
            .ok_or("session_names_full")
    }

    /// Sets or clears `session`'s name, after [`Self::room`] let go of
    /// `spare`; whether it moved.
    pub(crate) fn set(
        &mut self,
        session: SessionIdentity,
        name: Option<HideName>,
        spare: Option<&SessionIdentity>,
    ) -> bool {
        if let Some(spare) = spare {
            self.held.remove(spare);
        }
        if self.held.get(&session).map(|held| &held.name) == Some(&name) {
            return false;
        }
        if name.is_none() && self.load == Load::Ready {
            return self.held.remove(&session).is_some_and(|held| held.name.is_some());
        }
        let at = self.next_at;
        self.next_at += 1;
        self.held.insert(session, Held { name, at });
        true
    }

    /// Takes the saved names, the most recently active session's first,
    /// under every rename made while they were read.
    pub(crate) fn restore(&mut self, saved: Vec<(SessionIdentity, HideName)>) {
        for (at, (session, name)) in (1..).zip(saved.into_iter().take(NAME_LIMIT)) {
            if self.held.len() >= NAME_LIMIT {
                break;
            }
            self.held.entry(session).or_insert(Held {
                name: Some(name),
                at: -at,
            });
        }
        self.held.retain(|_, held| held.name.is_some());
        self.load = Load::Ready;
    }

    /// Forgets the names of sessions retention removed; the machines whose
    /// rows drew one, to draw them again.
    pub(crate) fn drop_pruned(&mut self, sessions: &[SessionIdentity]) -> Vec<String> {
        let mut machines: Vec<String> = sessions
            .iter()
            .filter(|session| self.held.remove(session).is_some_and(|held| held.name.is_some()))
            .map(|session| session.device_id.clone())
            .collect();
        machines.sort();
        machines.dedup();
        machines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str, over: Option<&str>) -> HideName {
        HideName {
            name: name.to_owned(),
            over: over.map(str::to_owned),
        }
    }

    #[test]
    fn hides_name_shows_until_the_agent_renames_later() {
        let hide = named("결제 버그 고치기", Some("old"));
        // The agent's title is still the one it was renamed over.
        assert_eq!(shown(Some("old"), Some(&hide)), Some("결제 버그 고치기"));
        // Not read yet: no rename of the agent's.
        assert_eq!(shown(None, Some(&hide)), Some("결제 버그 고치기"));
        // The agent renamed it after Hide did.
        assert_eq!(shown(Some("결제 리팩터"), Some(&hide)), Some("결제 리팩터"));
        // A session the agent never renamed, renamed in Hide.
        let first = named("첫 이름", None);
        assert_eq!(shown(None, Some(&first)), Some("첫 이름"));
        assert_eq!(shown(Some("later"), Some(&first)), Some("later"));
        // No Hide name: the agent's own manual title, as before.
        assert_eq!(shown(Some("manual"), None), Some("manual"));
        assert_eq!(shown(None, None), None);
    }

    #[test]
    fn a_typed_name_is_one_trimmed_line_and_an_empty_one_clears() {
        assert_eq!(typed("  이름  "), Ok(Some("이름".to_owned())));
        assert_eq!(typed(" \t "), Ok(None));
        assert_eq!(typed("a\nb"), Err("session_name_invalid"));
        assert_eq!(
            typed(&"가".repeat(NAME_CHARS)).map(|n| n.is_some()),
            Ok(true)
        );
        assert_eq!(
            typed(&"가".repeat(NAME_CHARS + 1)),
            Err("session_name_too_long")
        );
    }

    fn session(id: &str) -> SessionIdentity {
        SessionIdentity {
            device_id: "local".into(),
            agent: "claude".into(),
            session_id: id.into(),
        }
    }

    #[test]
    fn a_rename_made_while_the_saved_names_are_read_wins_over_them() {
        let mut names = SessionNames::default();
        assert!(names.set(session("a"), Some(named("new", None)), None));
        assert!(names.set(session("b"), None, None));
        names.restore(vec![
            (session("a"), named("saved", None)),
            (session("b"), named("cleared since", None)),
            (session("c"), named("kept", None)),
        ]);
        assert_eq!(
            names.get(&session("a")).map(|n| n.name.as_str()),
            Some("new")
        );
        assert_eq!(names.get(&session("b")), None);
        assert_eq!(
            names.get(&session("c")).map(|n| n.name.as_str()),
            Some("kept")
        );
        // Once read, a clear forgets the name.
        assert!(names.set(session("c"), None, None));
        assert!(!names.set(session("c"), None, None));
    }

    /// Full, a rename lets go of the oldest name no row draws (the saved
    /// names, the least recently active session's first, are older than any
    /// given since), and with every held name drawn it is refused.
    #[test]
    fn a_full_copy_lets_go_of_its_oldest_name_no_row_draws() {
        let mut names = SessionNames::default();
        names.restore(vec![
            (session("newest saved"), named("이름", None)),
            (session("oldest saved"), named("이름", None)),
        ]);
        for n in 0..NAME_LIMIT - 2 {
            let given = session(&n.to_string());
            assert_eq!(names.room(&given, |_| true), Ok(None));
            assert!(names.set(given, Some(named("이름", None)), None));
        }
        let new = session("new");
        let all_but = |id: &'static str| move |held: &SessionIdentity| held.session_id != id;
        assert_eq!(
            names.room(&new, |_| false),
            Ok(Some(session("oldest saved")))
        );
        assert_eq!(names.room(&new, all_but("7")), Ok(Some(session("7"))));
        assert_eq!(names.room(&new, |_| true), Err("session_names_full"));
        // A held session is renamed in place.
        assert_eq!(names.room(&session("7"), |_| true), Ok(None));
        let spare = names.room(&new, |_| false).unwrap();
        assert!(names.set(new.clone(), Some(named("새 이름", None)), spare.as_ref()));
        assert_eq!(names.get(&session("oldest saved")), None);
        assert_eq!(names.get(&new).map(|n| n.name.as_str()), Some("새 이름"));
        assert_eq!(names.held.len(), NAME_LIMIT);
        // The next one to go is the oldest left.
        assert_eq!(
            names.room(&session("newer"), |_| false),
            Ok(Some(session("newest saved")))
        );
    }

    #[test]
    fn a_pruned_session_lets_go_of_its_name_and_names_its_machine() {
        let mut names = SessionNames::default();
        names.restore(vec![(session("a"), named("이름", None))]);
        assert_eq!(names.drop_pruned(&[session("a"), session("b")]), ["local"]);
        assert_eq!(names.get(&session("a")), None);
        assert!(names.drop_pruned(&[session("a")]).is_empty());
    }
}
