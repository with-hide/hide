//! ■ before the agent did anything but think gives the operator's message
//! back to the box it came from (operator, 2026-12-22). The message is only
//! handed over by the answer to ■, which a window that lost its connection
//! never gets, so it stands in the conversation until two things are sure:
//! the window said its box holds the words (`stop_taken`), and the turn
//! ended with nothing done ([`Turn::acted`]). Missing either, it stays there
//! with `중단됨` under it, as after any stop.

use serde_json::json;

use super::{DeskItem, DeskThreadStopped, Turn};
use crate::runtime::Runtime;

/// What an agent whose session holds a message taken back is told before
/// the next one.
const TAKEN_BACK_NOTE: &str = "(The person stopped you and took back the message they had just sent, before this one. Treat it as never sent: do not answer it or act on it.)";

/// A message handed to a box that its thread still holds, until the thread's
/// next turn.
pub(super) struct GivenBack {
    /// The turn it began.
    tag: u64,
    /// The message that began it, then those it was given while it ran.
    messages: Vec<u64>,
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
    /// Hands message `message`, which began the turn ■ just stopped in
    /// `seat`, back to the box: its words, chips and files, the files held
    /// as a taken-back post's are, and after them those of the messages the
    /// turn was given while it ran (`desk/deliver.rs`). None for one that stays whatever the
    /// agent did: no words of the operator's, one that answered a question
    /// card, which holds that answer, and a thread's first post with
    /// anything after it, which names the thread.
    pub(super) fn desk_give_back(
        &mut self,
        seat: usize,
        thread: u64,
        message: u64,
    ) -> Option<DeskThreadStopped> {
        let turn = self.desk.seats.get(seat)?.turn.as_ref()?;
        let messages: Vec<u64> = std::iter::once(message)
            .chain(turn.delivered.iter().map(|(id, _)| *id))
            .collect();
        let mut back = self.desk_operator_message(thread, message)?;
        for delivered in &messages[1..] {
            let more = self.desk_operator_message(thread, *delivered)?;
            back.text = format!("{}\n{}", back.text, more.text);
            back.mentions.extend(more.mentions);
            back.kept.extend(more.kept);
        }
        let thread_leaves = self.desk_leaves_with(thread, &messages, None)?;
        let tag = self.desk_turn_tag(seat)?;
        self.desk.given_back.insert(
            thread,
            GivenBack {
                tag,
                messages,
                taken: false,
                ended: None,
            },
        );
        self.desk_hold_files(back.kept.clone());
        Some(DeskThreadStopped {
            back: Some(back),
            item: Some(message),
            thread_leaves,
        })
    }

    /// Whether thread `thread` leaves with `messages`, holding nothing else
    /// but `reply`; none when they cannot leave it.
    fn desk_leaves_with(&self, thread: u64, messages: &[u64], reply: Option<u64>) -> Option<bool> {
        let line = self.desk.threads.line(thread)?;
        let body = self.desk.threads.body(thread)?;
        let items = &body.conversation.items;
        let answers_a_card = items.iter().any(|item| {
            matches!(item, DeskItem::Ask { answer: Some(answer), .. } if messages.contains(&answer.message))
        });
        if answers_a_card {
            return None;
        }
        if line.is_conversation() || !messages.contains(&body.head.item) {
            return Some(false);
        }
        let alone = line.replies as usize <= messages.len() - 1 + usize::from(reply.is_some())
            && line.guest.is_none()
            && line.away.is_empty()
            && body.queued.is_empty()
            && items.iter().all(|item| {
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

    /// Whether that box said it holds it, and the turn did nothing.
    pub(super) fn desk_given_back_taken(&self, turn: &Turn) -> bool {
        self.desk
            .given_back
            .get(&turn.thread)
            .is_some_and(|given| given.tag == turn.tag && given.taken && !turn.acted())
    }

    /// `turn` ended. Whether it leaves nothing in the conversation, its
    /// message going with it ([`Self::desk_given_back_settle`]): words that
    /// crossed the stop answer what the person may send again, and are
    /// dropped. A call may have changed something, so its turn stays as any
    /// stopped one does.
    pub(super) fn desk_given_back_ended(&mut self, turn: &Turn, session: Option<&str>) -> bool {
        let thread = turn.thread;
        if !self.desk_given_back(turn) {
            return false;
        }
        let leaves = self
            .desk
            .given_back
            .get(&thread)
            .and_then(|given| self.desk_leaves_with(thread, &given.messages, None))
            .is_some();
        if turn.acted() || !leaves {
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
        given.taken
    }

    /// Turn `tag` of `thread` left reply `reply`, which goes with its
    /// message if the box says it holds it after all.
    pub(super) fn desk_given_back_reply(&mut self, thread: u64, tag: u64, reply: u64) {
        if let Some(ended) = self
            .desk
            .given_back
            .get_mut(&thread)
            .filter(|given| given.tag == tag)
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
                    line.taken_back = session.or(line.taken_back.take());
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

    /// `sent` with the word that the message before it was taken back, which
    /// the agent's session remembers and would answer (measured with Claude
    /// Code, 2026-12-22). `session` is the one it goes to: only the one that
    /// holds that message is told.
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
            .and_then(|line| line.taken_back.as_deref());
        if holds.is_some() && holds == session {
            format!("{TAKEN_BACK_NOTE}\n\n{sent}")
        } else {
            sent
        }
    }
}
