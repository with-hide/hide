//! ■ before the agent did anything but think gives the operator's message
//! back to the box it came from (operator, 2026-12-22). The message is only
//! handed over by the answer to ■, which a window that lost its connection
//! never gets, so it stands in the conversation until two things are sure:
//! the window said its box holds the words (`stop_taken`), and the turn
//! ended with nothing more done ([`Turn::acts`]). Missing either, it stays there
//! with `중단됨` under it, as after any stop.

use serde_json::json;

use super::{DeskItem, DeskThreadStopped, Turn};
use crate::runtime::Runtime;

/// How much of a message taken back its agent is told, to know it by.
const TOOK_BACK_CHARS: usize = 200;
/// The messages it is told of at once; the oldest is left out.
const TOOK_BACK_MAX: usize = 8;

/// Messages handed to a box that their thread still holds, until its next
/// turn.
pub(super) struct GivenBack {
    /// The turn that had them.
    tag: u64,
    /// The messages it did nothing with, in the order it got them.
    messages: Vec<u64>,
    /// What it had done by then ([`Turn::acts`]); anything more keeps them.
    acts: usize,
    /// The message that began it is among them, so nothing of it stays.
    whole: bool,
    /// The window said its box holds it.
    taken: bool,
    /// The turn ended with nothing done.
    ended: Option<Ended>,
}

struct Ended {
    /// The reply that says `중단됨`, when one was left.
    reply: Option<u64>,
    /// The agent's session that holds the message, if its prompt went out.
    session: Option<String>,
}

impl Runtime {
    /// Hands `untouched`, the messages the turn ■ just stopped in `seat` did
    /// nothing with ([`Turn::untouched`]), back to the box: their words,
    /// chips and files in the order they were sent, the files held as a
    /// taken-back post's are. One that stays whatever the agent did is left
    /// out: no words of the operator's, one that picked bots with `@`
    /// (`ThreadLine::named`), one that answered a question card, which holds
    /// that answer, and a thread's first post with anything else in the
    /// thread, which it names. None when none is left.
    pub(super) fn desk_give_back(
        &mut self,
        seat: usize,
        thread: u64,
        untouched: Vec<u64>,
    ) -> Option<DeskThreadStopped> {
        let turn = self.desk.seats.get(seat)?.turn.as_ref()?;
        let (tag, acts, began) = (turn.tag, turn.acts(), turn.message);
        let named = &self.desk.threads.line(thread)?.named;
        let mut messages = untouched;
        messages.retain(|message| {
            !named.contains(message)
                && self.desk_operator_message(thread, *message).is_some()
                && !self.desk_answered_a_card(thread, *message)
        });
        let thread_leaves = match self.desk_leaves_with(thread, &messages, None) {
            Some(leaves) => leaves,
            None => {
                let head = self.desk.threads.body(thread)?.head.item;
                messages.retain(|message| *message != head);
                false
            }
        };
        let item = *messages.first()?;
        let mut back = self.desk_operator_message(thread, item)?;
        for message in &messages[1..] {
            let more = self.desk_operator_message(thread, *message)?;
            back.text = format!("{}\n{}", back.text, more.text);
            back.mentions.extend(more.mentions);
            back.kept.extend(more.kept);
        }
        self.desk.given_back.insert(
            thread,
            GivenBack {
                tag,
                acts,
                whole: began.is_some_and(|began| messages.contains(&began)),
                messages,
                taken: false,
                ended: None,
            },
        );
        self.desk_hold_files(back.kept.clone());
        Some(DeskThreadStopped {
            back: Some(back),
            item: Some(item),
            thread_leaves,
        })
    }

    fn desk_answered_a_card(&self, thread: u64, message: u64) -> bool {
        self.desk.threads.body(thread).is_some_and(|body| {
            body.conversation.items.iter().any(|item| {
                matches!(item, DeskItem::Ask { answer: Some(answer), .. } if answer.message == message)
            })
        })
    }

    /// Whether thread `thread` leaves with `messages`, holding nothing else
    /// but `reply`; none when its first post is among them and it holds more.
    fn desk_leaves_with(&self, thread: u64, messages: &[u64], reply: Option<u64>) -> Option<bool> {
        let line = self.desk.threads.line(thread)?;
        let body = self.desk.threads.body(thread)?;
        if line.is_conversation() || !messages.contains(&body.head.item) {
            return Some(false);
        }
        let alone = line.replies as usize <= messages.len() - 1 + usize::from(reply.is_some())
            && line.guest.is_none()
            && line.away.is_empty()
            && body.queued.is_empty()
            && body.conversation.items.iter().all(|item| {
                messages.contains(&item.id())
                    || Some(item.id()) == reply
                    || matches!(item, DeskItem::Notice { .. })
            });
        alone.then_some(true)
    }

    /// The window's box holds message `item` of thread `thread`, which ■
    /// gave it. Said twice, or for one that stays, it changes nothing.
    pub(super) fn desk_stop_taken(&mut self, thread: u64, item: u64) -> bool {
        let Some(given) = self
            .desk
            .given_back
            .get_mut(&thread)
            .filter(|given| given.messages.first() == Some(&item) && !given.taken)
        else {
            return false;
        };
        given.taken = true;
        if self.desk_given_back_settle() {
            self.save_desk();
            self.compose_desk();
        }
        true
    }

    /// Whether ■ handed a box the message that began `turn`.
    pub(super) fn desk_given_back(&self, turn: &Turn) -> bool {
        self.desk
            .given_back
            .get(&turn.thread)
            .is_some_and(|given| given.tag == turn.tag)
    }

    /// `turn` ended. Whether it leaves nothing in the conversation, its
    /// messages going with it ([`Self::desk_given_back_settle`]): words that
    /// crossed the stop answer what the person may send again, and are
    /// dropped. A call may have changed something, so its turn stays as any
    /// stopped one does.
    pub(super) fn desk_given_back_ended(&mut self, turn: &Turn, session: Option<&str>) -> bool {
        let thread = turn.thread;
        if !self.desk_given_back(turn) {
            return false;
        }
        let given = self.desk.given_back.get(&thread);
        let same = given.is_some_and(|given| given.acts == turn.acts());
        let leaves = given
            .and_then(|given| self.desk_leaves_with(thread, &given.messages, None))
            .is_some();
        if !same || !leaves {
            self.desk.given_back.remove(&thread);
            return false;
        }
        let Some(given) = self.desk.given_back.get_mut(&thread) else {
            return false;
        };
        given.ended = Some(Ended {
            reply: None,
            session: session.filter(|_| turn.prompted).map(str::to_owned),
        });
        given.taken && given.whole
    }

    /// Turn `tag` of `thread` left reply `reply`, which goes with its
    /// message if the box says it holds it after all.
    pub(super) fn desk_given_back_reply(&mut self, thread: u64, tag: u64, reply: u64) {
        if let Some(ended) = self
            .desk
            .given_back
            .get_mut(&thread)
            .filter(|given| given.tag == tag && given.whole)
            .and_then(|given| given.ended.as_mut())
        {
            ended.reply = Some(reply);
        }
    }

    /// Takes out every message a box holds whose turn ended with nothing
    /// done, its end line with it, and a thread that held nothing else. The
    /// one place a message given back leaves.
    pub(super) fn desk_given_back_settle(&mut self) -> bool {
        let sure: Vec<u64> = self
            .desk
            .given_back
            .iter()
            .filter(|(_, given)| given.taken && given.ended.is_some())
            .map(|(thread, _)| *thread)
            .collect();
        let settled = !sure.is_empty();
        for thread in sure {
            let Some(GivenBack {
                messages,
                ended: Some(Ended { reply, session }),
                ..
            }) = self.desk.given_back.remove(&thread)
            else {
                continue;
            };
            match self.desk_leaves_with(thread, &messages, reply) {
                None => {}
                Some(true) => self.desk_thread_leaves_with_its_post(thread),
                Some(false) => {
                    let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
                        continue;
                    };
                    let words: Vec<String> = body
                        .conversation
                        .items
                        .iter()
                        .filter(|item| messages.contains(&item.id()))
                        .filter_map(known_by)
                        .collect();
                    for message in &messages {
                        body.conversation.remove(*message);
                    }
                    if let Some(reply) = reply {
                        body.conversation.remove(reply);
                        // Nothing is left there to read.
                        line.last_reply = line.last_reply.filter(|last| *last != reply);
                        line.last_reply_to_read =
                            line.last_reply_to_read.filter(|last| *last != reply);
                    }
                    if let Some(session) = session {
                        let mut took = line
                            .took_back
                            .take()
                            .filter(|took| took.session == session)
                            .unwrap_or_default();
                        took.session = session;
                        took.words.extend(words);
                        let past = took.words.len().saturating_sub(TOOK_BACK_MAX);
                        took.words.drain(..past);
                        line.took_back = Some(took);
                    }
                    self.desk.threads.changed(thread);
                }
            }
        }
        settled
    }

    /// Thread `thread` leaves with its one post, which a box holds. A post
    /// written straight into a thread of its own stands in its bot's
    /// conversation too.
    fn desk_thread_leaves_with_its_post(&mut self, thread: u64) {
        let copy = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.origin.filter(|_| line.head_is_start));
        if let Err(code) = self.desk_thread_delete(thread, false) {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.given_back_kept",
                "thread": thread,
                "code": code,
            }));
            return;
        }
        if let Some(origin) = copy
            && let Some(room) = self.desk.threads.body_mut(origin.conversation)
        {
            room.conversation.remove(origin.item);
            self.desk.threads.changed(origin.conversation);
        }
    }

    /// `sent` with the word on what was taken back, which the agent's session
    /// remembers and would answer (measured with Claude Code, 2026-12-22).
    /// `session` is the one it goes to: only the one that holds those
    /// messages is told. It names each by its words: an agent that dropped a
    /// message it was given mid-turn takes "the last one" for the message
    /// that began the turn, and gives up its work (Claude Code, 2026-12-23).
    pub(super) fn desk_with_taken_back(
        &self,
        thread: u64,
        sent: String,
        session: Option<&str>,
    ) -> String {
        let holds = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.took_back.as_ref())
            .filter(|took| Some(took.session.as_str()) == session);
        let Some(took) = holds else {
            return sent;
        };
        let words: Vec<String> = took
            .words
            .iter()
            .map(|words| serde_json::Value::from(words.as_str()).to_string())
            .collect();
        format!(
            "(The person stopped you and took back only this, by how it begins: {}. Treat it as never sent: do not answer it or act on it. Everything they sent before it still stands. Their next message follows.)\n\n{sent}",
            words.join(", ")
        )
    }
}

/// The start of a message's words, or its files' names when it had none.
fn known_by(item: &DeskItem) -> Option<String> {
    let DeskItem::User {
        text, attachments, ..
    } = item
    else {
        return None;
    };
    let names: Vec<&str> = attachments.iter().map(|file| file.name.as_str()).collect();
    let words = if text.trim().is_empty() {
        names.join(", ")
    } else {
        text.clone()
    };
    Some(words.chars().take(TOOK_BACK_CHARS).collect())
}
