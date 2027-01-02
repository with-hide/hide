//! An explicit model menu request borrows an ACP open. A send or typing
//! already opening the same account wins. Otherwise a new post's preload
//! opens without a thread, and the usual fit closes it after the answer
//! unless its box started writing or sent a message in the meantime.

use super::{AdapterId, DeskAgentState, DeskHostState, OpenError, Runtime, profiles};
use crate::model::{DeskModelList as State, DeskProfileRefusal, DeskSelection};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::runtime) struct Request {
    agent: AdapterId,
    profile: Option<String>,
    bot: Option<String>,
}

type Account = (AdapterId, Option<String>);

#[derive(Default)]
pub(super) struct Reads {
    /// The chosen bot, until the adapter is in place and an open owns it.
    waiting: BTreeMap<Account, String>,
    /// The same tags that discard a late seat report. No second clock.
    opening: BTreeMap<u64, Account>,
    /// Last unsuccessful reads only, bounded like the saved choices.
    failed: Vec<(Account, State)>,
}

impl Reads {
    pub(super) fn state(&self, agent: AdapterId, profile: Option<&str>) -> State {
        let key = (agent, profile.map(str::to_owned));
        if self.waiting.contains_key(&key) || self.opening.values().any(|one| one == &key) {
            return State::Loading;
        }
        self.failed
            .iter()
            .find(|(of, _)| of == &key)
            .map_or(State::Idle, |(_, why)| *why)
    }

    pub(super) fn owns(&self, tag: Option<u64>) -> bool {
        tag.is_some_and(|tag| self.opening.contains_key(&tag))
    }

    pub(super) fn installing(&self, agent: AdapterId) -> bool {
        self.waiting.keys().any(|(id, _)| *id == agent)
    }

    fn fail(&mut self, key: Account, why: State) {
        self.failed.retain(|(of, _)| *of != key);
        self.failed.push((key, why));
        crate::desk::keep_newest_agents(&mut self.failed);
    }

    pub(super) fn unavailable(&mut self, tag: u64) {
        if let Some(key) = self.opening.remove(&tag) {
            self.fail(key, State::Unavailable);
        }
    }

    pub(super) fn ended(&mut self, tag: u64, error: Option<&OpenError>) {
        if let Some(key) = self.opening.remove(&tag) {
            self.fail(
                key,
                match error {
                    Some(OpenError::Login) => State::SignIn,
                    Some(OpenError::Refused(_)) => State::Unavailable,
                    _ => State::Failed,
                },
            );
        }
    }

    pub(super) fn accepts(&self, tag: u64, agent: AdapterId, profile: Option<&str>) -> bool {
        self.opening
            .get(&tag)
            .is_none_or(|(id, account)| *id == agent && account.as_deref() == profile)
    }

    pub(super) fn answered(&mut self, tag: u64, empty: bool) -> bool {
        let Some(key) = self.opening.remove(&tag) else {
            return false;
        };
        if empty {
            self.fail(key, State::Empty);
        }
        true
    }
}

impl Runtime {
    pub(super) fn desk_models(&mut self, request: Request) -> bool {
        let agent = request.agent;
        let profile = profiles::kept(request.profile);
        if !agent.listed()
            || profile
                .as_ref()
                .is_some_and(|id| id.len() > crate::model::DESK_BOT_VALUE_BYTES)
            || self.desk.model_reads.state(agent, profile.as_deref()) == State::Loading
            || self
                .known_choices(agent, profile.as_deref())
                .is_some_and(|known| !known.models.is_empty())
        {
            return false;
        }
        let Ok(bot) = self.desk.bots.live(request.bot.as_deref()) else {
            return false;
        };
        let bot = bot.id.clone();
        let key = (agent, profile);
        self.desk.model_reads.failed.retain(|(of, _)| *of != key);
        let why = match self.desk_profile_refusal(agent, key.1.as_deref()) {
            Some(DeskProfileRefusal::SignedOut) => Some(State::SignIn),
            Some(_) => Some(State::Unavailable),
            None if !Self::desk_takes_message(self.desk_agent_state(agent)) => {
                Some(State::Unavailable)
            }
            // An explicit read can use the last empty seat. It may never
            // displace a thread or grow past the bound on open boxes.
            None if self.desk.model_reads.waiting.len() + self.desk.model_reads.opening.len()
                >= crate::model::DESK_MAX_WRITING =>
            {
                Some(State::Unavailable)
            }
            None => None,
        };
        if let Some(why) = why {
            self.desk.model_reads.fail(key, why);
        } else {
            self.desk.model_reads.waiting.insert(key, bot);
            self.desk_fetch_for(agent, None);
        }
        true
    }

    /// Run after dispatch granted seats to messages and typing, including
    /// the first dispatch after a shared install.
    pub(super) fn desk_open_models(&mut self) -> bool {
        if self.desk.model_reads.waiting.is_empty() {
            return false;
        }
        let mut changed = false;
        for (key, bot) in std::mem::take(&mut self.desk.model_reads.waiting) {
            let (agent, profile) = &key;
            let state = self.desk_agent_state(*agent);
            if state == DeskAgentState::Preparing {
                self.desk.model_reads.waiting.insert(key, bot);
                continue;
            }
            changed = true;
            if state != DeskAgentState::Ready
                || self
                    .desk_profile_refusal(*agent, profile.as_deref())
                    .is_some()
                || self.desk.bots.live(Some(&bot)).is_err()
            {
                self.desk.model_reads.fail(
                    key,
                    match state {
                        DeskAgentState::NodeMissing => State::NodeMissing,
                        DeskAgentState::InstallFailed => State::InstallFailed,
                        _ => State::Unavailable,
                    },
                );
                continue;
            }
            let opening = self.desk.seats.iter().find_map(|(_, held)| {
                // Replaying a room can report a lost turn without ever opening a session.
                if held.taking_over.is_some()
                    || held.profile != *profile
                    || held.host.state != Some(DeskHostState::Starting)
                {
                    return None;
                }
                if let Some(turn) = &held.turn {
                    return (turn.agent == *agent).then_some(held.opening.unwrap_or(turn.tag));
                }
                let preload = held.preload.as_ref()?;
                let id = match &preload.for_box {
                    super::preload::DeskBox::Thread(n) => self.desk.threads.line(*n)?.agent,
                    super::preload::DeskBox::Post(_) => preload.pick.as_ref()?.agent,
                };
                held.opening.filter(|_| id == Some(*agent))
            });
            let mut pick = self.desk_box_selection(&bot);
            if pick.agent != Some(*agent) || pick.profile != *profile {
                pick = DeskSelection {
                    agent: Some(*agent),
                    profile: profile.clone(),
                    ..Default::default()
                };
            }
            if let Some(tag) = opening.or_else(|| self.desk_model_preload(bot, pick)) {
                self.desk.model_reads.opening.insert(tag, key);
            } else {
                self.desk.model_reads.fail(key, State::Unavailable);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_accounts_drop_the_oldest_error_and_can_fail_again() {
        let mut reads = Reads::default();
        let agent = AdapterId::CLAUDE;
        let cap = crate::desk::MAX_AGENTS_KEPT;
        for n in 0..=cap {
            reads.fail((agent, Some(n.to_string())), State::Failed);
        }
        assert_eq!(reads.failed.len(), cap);
        assert_eq!(reads.state(agent, Some("0")), State::Idle);
        assert_eq!(reads.state(agent, Some(&cap.to_string())), State::Failed);
        reads.fail((agent, Some("0".into())), State::SignIn);
        assert_eq!(reads.state(agent, Some("0")), State::SignIn);
        assert_eq!(reads.state(agent, Some("1")), State::Idle);
    }
}
