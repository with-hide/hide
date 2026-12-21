//! A bot of this machine at work for a thread of another device (PRD
//! bot-other-device, ADR 0072): the working core's half. The thread, its
//! words and its count are the calling core's (`runtime/desk/away.rs` there);
//! here are the bots it may call, the hidden seat one works in and how each
//! message it was handed ended.
//!
//! The seat is a guest's seat of this machine in every way but whose thread
//! it is for: a line of its own on no list, in its bot's folder, with its
//! Memory and agent, under the same seat caps (ADR 0068, ADR 0071).

use hide_peer_protocol::bots::{self, Bot, SeatNow, SeatState};
use hide_peer_protocol::core::CoreMessage;
use serde_json::json;

use super::Order;
use crate::desk::thread_store::ThreadLine;
use crate::desk::thread_store::away::{AskedEnd, AskedSeat, ELSEWHERE};
use crate::latest_file::Written;
use crate::model::{DeskItem, DeskReplyState, DeskThreadOpener};
use crate::peer_machines::PeerMachine;
use crate::runtime::Runtime;
use crate::workspace_control::Caller;

/// The hidden seats kept for the threads of other devices, together. Past it
/// the one that rested longest goes; with every one at work a new one is
/// refused `desk_posts_full`.
pub(super) const ASKED_SEATS_MAX: usize = crate::desk::thread_store::MAX_THREADS;

/// Why another device refused something, as the code it named: a peer's own
/// words are neither shown, handed to an agent nor logged.
fn told_code(code: &str) -> &str {
    if bots::valid_code(code) {
        code
    } else {
        "invalid_response"
    }
}

/// A failure of this machine's own store, which says nothing of a message:
/// it is not answered, and comes again.
pub(crate) fn passes(code: &str) -> bool {
    matches!(
        code,
        "desk_thread_unavailable" | "desk_threads_unreadable" | "desk_thread_unsaved"
    )
}

/// What a hidden seat was last told to do, as the calling core was told it.
#[derive(Clone, Debug)]
pub(super) struct SeatTold {
    rev: u64,
    now: SeatNow,
    taken: bool,
}

/// What the devices that open this one are told of its bots, as last
/// composed: the bots, and each hidden seat's doing by its line.
#[derive(Default)]
pub(super) struct Asked {
    bots: Vec<Bot>,
    seats: std::collections::BTreeMap<u64, SeatTold>,
}

/// Whether hidden seat `asked` holds a reply its calling core does not have,
/// which is read from the seat's words.
pub(super) fn owes(asked: &AskedSeat) -> bool {
    asked
        .said
        .iter()
        .any(|said| matches!(said.end, Some(AskedEnd::Reply { .. })))
}

/// What the bot of a hidden seat asks of the calling core with `hide thread
/// call`: run off the core's lock.
pub struct AskedCall {
    link: std::sync::Arc<dyn crate::core_calls::CoreLink>,
    key: String,
    call: bots::Call,
}

/// A call that found no seat in time, as a guest's of this machine
/// (PRD bot-to-bot-talk 5).
const SEATS_FULL: &str = "seats_full";

/// How long the calling core has to count a call and keep it.
const CALL_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

impl AskedCall {
    pub fn run(self) -> Result<serde_json::Value, String> {
        let call = serde_json::to_value(&self.call).map_err(|_| "invalid_request".to_owned())?;
        self.link
            .bot_call(&self.key, call, CALL_WITHIN)
            .map_err(|code| match code.as_str() {
                // The call may have been counted: the same intent answers it.
                "delivery_timeout" => "machine_unavailable".to_owned(),
                code => told_code(code).to_owned(),
            })
    }
}

impl Runtime {
    /// Device `key`, when it may call the bots of this machine: it holds an
    /// active grant to open this one, connected with a build that talks with
    /// them.
    fn desk_calling_device(&self, key: &str) -> Result<&PeerMachine, String> {
        let machine = self.peer_keyed(key)?;
        crate::access::bots_admit(machine)?;
        if !machine.bot_talk {
            return Err("update_needed".into());
        }
        Ok(machine)
    }

    /// The bots of this machine as device `key` is told them, whole: none
    /// while Hide Bot is off, and no list at all for a device that may not
    /// open this one or cannot read it. Never a bot's instructions, Memory
    /// or project.
    pub(crate) fn desk_bots_told(&self, key: &str) -> Option<Vec<Bot>> {
        self.desk_calling_device(key).ok()?;
        if self.desk.worker.is_none()
            || !self.desk.stored.settings.enabled
            || self.desk.bots.unreadable.is_some()
        {
            return Some(Vec::new());
        }
        Some(self.desk_own_bots())
    }

    fn desk_own_bots(&self) -> Vec<Bot> {
        let word =
            |value: serde_json::Result<serde_json::Value>| value.ok()?.as_str().map(str::to_owned);
        self.desk
            .bots
            .list
            .live()
            .take(bots::MAX_BOTS)
            .map(|bot| Bot {
                id: bot.id.clone(),
                name: bots::label(&bot.name, bots::MAX_NAME_CHARS),
                look: (!bot.is_default()).then(|| bot.face()).and_then(|face| {
                    Some(bots::Look {
                        animal: word(serde_json::to_value(face.animal))?,
                        color: word(serde_json::to_value(face.color))?,
                    })
                }),
                role: bot
                    .role()
                    .map(|role| bots::label(&role, bots::MAX_ROLE_CHARS)),
            })
            .collect()
    }

    /// The bots of this machine, or a hidden seat's doing, moved: the daemon
    /// is told, so each device that waits for either hears of it. Run at the
    /// end of each compose.
    pub(super) fn desk_asked_moved(&mut self) {
        let told = if self.desk.stored.settings.enabled {
            self.desk_own_bots()
        } else {
            Vec::new()
        };
        let mut moved = self.desk.asked.bots != told;
        self.desk.asked.bots = told;
        let mut now = Vec::new();
        for line in self.desk.threads.lines() {
            if let Some(asked) = &line.asked {
                now.push((line.number, self.desk_asked_now(line, asked)));
            }
        }
        self.desk
            .asked
            .seats
            .retain(|number, _| now.iter().any(|(line, _)| line == number));
        for (number, doing) in now {
            match self.desk.asked.seats.get_mut(&number) {
                Some(told) if told.now == doing => {}
                Some(told) => {
                    told.rev += 1;
                    told.now = doing;
                    told.taken = false;
                    moved = true;
                }
                // A seat at rest since before this start tells nothing new.
                None => {
                    let rests = doing.state == SeatState::Resting;
                    moved |= !rests;
                    self.desk.asked.seats.insert(
                        number,
                        SeatTold {
                            rev: crate::links::now_ms(),
                            now: doing,
                            taken: rests,
                        },
                    );
                }
            }
        }
        if moved {
            self.desk_peers_wake();
        }
    }

    /// What hidden seat `line` does now, as its calling core is told it.
    fn desk_asked_now(&self, line: &ThreadLine, asked: &AskedSeat) -> SeatNow {
        let works = asked.said.iter().any(|said| said.end.is_none());
        let writes = self
            .desk
            .seats
            .of(line.number)
            .and_then(|seat| self.desk.seats.get(seat))
            .is_some_and(|seat| seat.turn.is_some() && seat.host.open);
        let state = match (works, writes) {
            (false, _) => SeatState::Resting,
            (true, true) => SeatState::Thinking,
            (true, false) => SeatState::Waiting,
        };
        let label = |value: &Option<String>| {
            value
                .as_deref()
                .map(|value| bots::label(value, bots::MAX_NAME_CHARS))
        };
        SeatNow {
            state,
            agent: line.agent.map(|agent| agent.as_str().to_owned()),
            model: label(&line.model),
            effort: label(&line.effort),
            words: None,
            cards: Vec::new(),
            question: None,
        }
    }

    /// The thread line of the hidden seat device `key` names `seat`.
    pub(crate) fn desk_asked_thread(&self, key: &str, seat: &str) -> Option<u64> {
        self.desk.threads.lines().find_map(|line| {
            line.asked
                .as_ref()
                .is_some_and(|asked| asked.key == key && asked.seat == seat)
                .then_some(line.number)
        })
    }

    /// Device `key` hands a bot of this machine message `id` (`BotSaid`): it
    /// waits in its hidden seat's line, made by the first one, as a message to
    /// a guest does. The same message again changes nothing. The writes to
    /// wait for before it is answered, or the code it is refused with.
    /// `granted` is what this machine's own record says of the device's grant
    /// as the message comes ([`Self::desk_bot_message`]).
    pub(super) fn desk_asked_said(
        &mut self,
        key: &str,
        granted: bool,
        id: &str,
        seat: &str,
        said: &bots::Said,
    ) -> Result<Vec<Written>, String> {
        if !granted {
            return Err(crate::access::MACHINE_NOT_PERMITTED.into());
        }
        if !bots::valid_id(id) || !bots::valid_id(seat) || !said.valid() {
            return Err("invalid_request".into());
        }
        let known = self.desk_asked_thread(key, seat);
        if let Some(line) = known.and_then(|number| self.desk.threads.line(number))
            && line
                .asked
                .as_ref()
                .is_some_and(|asked| asked.taken(id).is_some())
        {
            // Kept before; the answer to it was lost, or its write failed.
            return Ok(known
                .and_then(|line| self.desk.threads.changed_written(line))
                .into_iter()
                .collect());
        }
        if self.desk.worker.is_none() || !self.desk.stored.settings.enabled {
            return Err("desk_off".into());
        }
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable".into());
        }
        let bot = self.desk.bots.live(Some(&said.bot))?.id.clone();
        // Its words stand in the seat's file, and a stop came before the
        // index said so: it is known again, and never placed twice.
        if let Some(line) = known
            && let Some(item) = self
                .desk
                .threads
                .body(line)
                .and_then(|body| body.sent_with(&writer_of(said), id))
            && let Some(asked) = self
                .desk
                .threads
                .line_mut(line)
                .and_then(|line| line.asked.as_mut())
        {
            if !asked.keep(id.to_owned(), item) {
                return Err("desk_queued_full".into());
            }
            self.desk_changed();
            return Ok(self
                .desk
                .threads
                .changed_written(line)
                .into_iter()
                .collect());
        }
        let line = match known {
            Some(line) => {
                let runs = self
                    .desk
                    .threads
                    .line(line)
                    .ok_or("desk_thread_unavailable")?;
                if self.desk.bots.owner(runs.seat_bot()) != bot {
                    return Err("invalid_request".into());
                }
                if self.desk.threads.body(line).is_none() {
                    return Err("desk_thread_unavailable".into());
                }
                line
            }
            None => self.desk_asked_open(key, seat, &bot, said.thread)?,
        };
        let sent = self.desk_asked_place(line, id, said);
        if let (Err(_), None) = (&sent, known) {
            // A seat made for a message it could not take holds nothing.
            let _ = self.desk_threads_leave(&[line], super::seats::Close::ThreadDeleted);
        }
        sent?;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.asked_said",
            "peer": key.get(..16).unwrap_or(key),
            "seat": seat,
            "seat_line": line,
            "bot": bot,
            "message": id,
        }));
        self.desk_changed();
        Ok(self
            .desk
            .threads
            .changed_written(line)
            .into_iter()
            .collect())
    }

    fn desk_asked_place(
        &mut self,
        line: u64,
        id: &str,
        said: &bots::Said,
    ) -> Result<(), &'static str> {
        // A turn that failed or whose process ended waits for no press here:
        // the calling side was told how it ended and writes again.
        if let Some(held) = self.desk.threads.line_mut(line) {
            held.stopped = held
                .stopped
                .filter(|stop| *stop == crate::desk::thread_store::ThreadStopped::SignIn);
            held.paused = false;
        }
        let item = self.desk_thread_reply(
            line,
            &said.text,
            Vec::new(),
            Vec::new(),
            None,
            super::Answering {
                ask: None,
                way: None,
                surface: None,
                author: writer_of(said),
                // Kept with its words, in one write.
                intent: Some(id.to_owned()),
                context: None,
                pick: None,
                spoken: false,
                call: said.call.map(|n| crate::model::DeskCall {
                    to: said.bot.clone(),
                    n,
                }),
                prompt: Some(format!("{}\n\n{NO_APPROVAL}", said.prompt)),
                placed: None,
            },
        )?;
        if self
            .desk
            .threads
            .line(line)
            .is_some_and(|line| line.stopped.is_some())
        {
            self.desk_asked_take_back(line, item);
            return Err("agent_not_ready");
        }
        let kept = self
            .desk
            .threads
            .line_mut(line)
            .and_then(|line| line.asked.as_mut())
            .is_some_and(|asked| asked.keep(id.to_owned(), item));
        if !kept {
            self.desk_asked_take_back(line, item);
            return Err("desk_queued_full");
        }
        Ok(())
    }

    /// Message `item` leaves hidden seat `line`'s waiting line: it never went
    /// to its agent.
    fn desk_asked_take_back(&mut self, line: u64, item: u64) {
        if let Some(body) = self.desk.threads.body_mut(line) {
            body.queued.retain(|message| message.id != item);
        }
        self.desk.threads.changed(line);
    }

    /// A hidden seat for thread `thread` of device `key`, run as bot `bot`.
    fn desk_asked_open(
        &mut self,
        key: &str,
        seat: &str,
        bot: &str,
        thread: u64,
    ) -> Result<u64, &'static str> {
        self.desk_asked_room()?;
        let selection = self.desk_post_selection(bot, None);
        let agent = selection.agent.ok_or("no_agent")?;
        let stopped = self.desk_message_agent(agent, selection.profile.as_deref(), true, false)?;
        if stopped.is_some() {
            return Err("agent_not_ready");
        }
        let at_ms = crate::links::now_ms();
        let profile_name = selection
            .profile
            .as_deref()
            .map(|id| self.desk_profile_name(agent, id));
        let named = (bot != crate::desk::bots::DEFAULT_BOT).then(|| bot.to_owned());
        let line = ThreadLine {
            bot: named.clone(),
            host: Some(ELSEWHERE),
            asked: Some(AskedSeat {
                key: key.to_owned(),
                seat: seat.to_owned(),
                thread,
                said: Vec::new(),
                stopped: None,
            }),
            model: selection.model,
            effort: selection.effort,
            profile: selection.profile,
            profile_name,
            ..ThreadLine::new(at_ms, Some(agent), "", &[])
        };
        let body = crate::desk::thread_store::ThreadBody {
            number: 0,
            bot: named,
            head: crate::desk::thread_store::ThreadHead {
                item: 0,
                text: String::new(),
                mentions: Vec::new(),
                attachments: Vec::new(),
                at_ms,
            },
            conversation: crate::desk::Conversation::default(),
            queued: Vec::new(),
            settled_ask: 0,
            heard: Vec::new(),
        };
        let number = self.desk.threads.create(line, body);
        self.desk_fetch_adapter(number, agent);
        Ok(number)
    }

    /// Room for one more hidden seat: past [`ASKED_SEATS_MAX`] the one that
    /// rested longest, whose every message its calling core has the end of,
    /// goes. Its thread's next message opens a new one.
    fn desk_asked_room(&mut self) -> Result<(), &'static str> {
        let held: Vec<&ThreadLine> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.asked.is_some())
            .collect();
        if held.len() < ASKED_SEATS_MAX {
            return Ok(());
        }
        let oldest = held
            .iter()
            .filter(|line| {
                line.asked.as_ref().is_some_and(|asked| {
                    asked
                        .said
                        .iter()
                        .all(|said| said.end == Some(AskedEnd::Told))
                })
            })
            .min_by_key(|line| line.last_at_ms)
            .map(|line| line.number)
            .ok_or("desk_posts_full")?;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.asked_seat_dropped",
            "seat_line": oldest,
            "kept": ASKED_SEATS_MAX,
        }));
        let _ = self.desk_threads_leave(&[oldest], super::seats::Close::ThreadDeleted);
        Ok(())
    }

    /// Stop `id` of device `key` for its hidden seat `seat`: the turn under
    /// way and what waits behind it; with `gone` the seat goes, its thread
    /// being gone there. A seat this machine does not have is stopped already,
    /// and a stop applied before stops nothing that came after it.
    pub(super) fn desk_asked_stop(
        &mut self,
        key: &str,
        id: &str,
        seat: &str,
        gone: bool,
    ) -> Result<Vec<Written>, String> {
        // Its own seats a device may stop however it stands now.
        let Some(line) = self.desk_asked_thread(key, seat) else {
            return Ok(Vec::new());
        };
        let applied = self
            .desk
            .threads
            .line(line)
            .and_then(|line| line.asked.as_ref())
            .is_some_and(|asked| asked.stopped.as_deref() == Some(id));
        if applied && !gone {
            return Ok(self.desk.threads.save_index_written().into_iter().collect());
        }
        let written = if gone {
            self.desk_threads_leave(&[line], super::seats::Close::ThreadDeleted)
                .unwrap_or_default()
        } else {
            // What has not started ends unanswered; the turn under way ends
            // as its agent stops.
            let waiting: Vec<u64> = match self.desk.threads.body_mut(line) {
                Some(body) => std::mem::take(&mut body.queued)
                    .into_iter()
                    .map(|message| message.id)
                    .collect(),
                None => return Err("desk_thread_unavailable".into()),
            };
            for item in waiting {
                self.desk_asked_ended(line, item, |id| AskedEnd::Reply {
                    id,
                    item: None,
                    reason: None,
                    cut: true,
                });
            }
            self.desk_stop(line);
            if let Some(held) = self.desk.threads.line_mut(line) {
                held.paused = false;
                if let Some(asked) = &mut held.asked {
                    asked.stopped = Some(id.to_owned());
                }
            }
            self.desk
                .threads
                .changed_written(line)
                .into_iter()
                .collect()
        };
        self.desk_changed();
        Ok(written)
    }

    /// The message hidden seat `line` holds as `item` ended as `end` says of
    /// the id its end is sent under.
    fn desk_asked_ended(&mut self, line: u64, item: u64, end: impl FnOnce(String) -> AskedEnd) {
        if let Some(said) = self
            .desk
            .threads
            .line_mut(line)
            .and_then(|line| line.asked.as_mut())
            .and_then(|asked| {
                asked
                    .said
                    .iter_mut()
                    .find(|said| said.item == item && said.end.is_none())
            })
        {
            said.end = Some(end(format!("{}/end", said.id)));
        }
        self.desk.threads.line_changed(line);
    }

    /// The turn that answered message `message` of hidden seat `line` ended
    /// with item `reply`; `done` when it finished.
    pub(super) fn desk_asked_turn_ended(
        &mut self,
        line: u64,
        message: Option<u64>,
        reply: Option<u64>,
        done: bool,
    ) {
        if self
            .desk
            .threads
            .line(line)
            .is_none_or(|line| line.asked.is_none())
        {
            return;
        }
        if let Some(message) = message {
            self.desk_asked_ended(line, message, |id| AskedEnd::Reply {
                id,
                item: reply,
                reason: None,
                cut: !done,
            });
        }
    }

    /// The turn of hidden seat `line` that ended last failed for `reason`.
    pub(super) fn desk_asked_failed(&mut self, line: u64, why: Option<&str>) {
        let Some(asked) = self
            .desk
            .threads
            .line_mut(line)
            .and_then(|line| line.asked.as_mut())
        else {
            return;
        };
        if let Some(AskedEnd::Reply { reason, .. }) = asked
            .said
            .iter_mut()
            .rev()
            .find_map(|said| said.end.as_mut())
        {
            *reason = Some(bots::words(
                why.unwrap_or("turn_failed"),
                bots::MAX_CARD_TEXT_BYTES,
            ));
        }
        self.desk.threads.line_changed(line);
    }

    /// Ends each message a hidden seat cannot take to its agent: one that
    /// waited for a seat longer than a call may (`SEAT_WAIT_MS`), and one
    /// whose agent refused its sign-in or cannot run, which only a person at
    /// this machine puts right. Whether any did.
    pub(super) fn desk_asked_settle(&mut self, now: u64) -> bool {
        let mut ends: Vec<(u64, &'static str)> = Vec::new();
        for line in self.desk.threads.lines() {
            if line.asked.is_none() || line.queued == 0 {
                continue;
            }
            if self.desk_thread_blocked(line).is_some() || line.held() {
                ends.push((line.number, "agent_not_ready"));
            } else if line.line_since_ms.is_some_and(|since| {
                now.saturating_sub(since) >= crate::runtime::automations::SEAT_WAIT_MS
            }) {
                ends.push((line.number, SEATS_FULL));
            }
        }
        let mut changed = false;
        for (line, code) in ends {
            // Its words are read in first (`parent::desk_load_owed_bodies`).
            let Some(body) = self.desk.threads.body_mut(line) else {
                continue;
            };
            // Only a bot's call goes back for want of a seat, as a guest's of
            // this machine does; a person's message waits its turn.
            let (over, stays): (Vec<_>, Vec<_>) = std::mem::take(&mut body.queued)
                .into_iter()
                .partition(|message| code != SEATS_FULL || message.call.is_some());
            body.queued = stays;
            if over.is_empty() {
                continue;
            }
            for item in over.into_iter().map(|message| message.id) {
                self.desk_asked_ended(line, item, |id| AskedEnd::Refused {
                    id,
                    reason: code.to_owned(),
                });
            }
            if code != SEATS_FULL
                && let Some(held) = self.desk.threads.line_mut(line)
            {
                held.stopped = None;
            }
            self.desk.threads.changed(line);
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.asked_refused",
                "seat_line": line,
                "code": code,
            }));
            changed = true;
        }
        changed
    }

    /// The agent of hidden seat `seat` asks for an approval. Until the card
    /// crosses to the thread it works for (PRD bot-other-device 5), it is
    /// refused at once with the agent's own refusing option, so no turn waits
    /// on a card no one can see; the bot is told so in every prompt
    /// ([`NO_APPROVAL`]) and says in its reply what it could not do.
    pub(super) fn desk_asked_refuses(
        &mut self,
        seat: usize,
        thread: u64,
        rpc_id: &serde_json::Value,
        options: &[hide_desk::permission::Choice],
    ) -> bool {
        if self
            .desk
            .threads
            .line(thread)
            .is_none_or(|line| line.asked.is_none())
        {
            return false;
        }
        let refusing = options
            .iter()
            .find(|option| option.kind == hide_desk::permission::ChoiceKind::RejectOnce)
            .map(|option| option.id.as_str());
        self.order(Order::Seat(
            seat,
            super::SeatOrder::Answer {
                rpc_id: rpc_id.clone(),
                outcome: super::outcome(refusing),
            },
        ));
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.asked_approval_refused",
            "seat_line": thread,
        }));
        true
    }

    /// `hide thread call` from the hidden seat `caller` runs in: the call as
    /// its calling core is asked it, that core owning the thread and its
    /// count. None for any other caller. `device` names the calling device or
    /// this one; a third is refused, since nothing is passed on through this
    /// machine.
    pub(crate) fn desk_asked_call(
        &self,
        device: &str,
        caller: &str,
        command: &crate::model::DeskThreadCommand,
    ) -> Option<Result<AskedCall, String>> {
        let Caller::Desk { grant } = Caller::parse(caller) else {
            return None;
        };
        let seat = self.desk.seats.granted(grant)?;
        let turn = self.desk.seats.get(seat)?.turn.as_ref()?;
        let line = self.desk.threads.line(turn.thread)?;
        let asked = line.asked.as_ref()?;
        let crate::model::DeskThreadCommand::Call {
            device: named,
            bot,
            body,
            intent,
            thread,
            expect,
        } = command
        else {
            return None;
        };
        Some((|| {
            self.desk_authority(device, grant)?;
            if !command.valid() {
                return Err("invalid_request".into());
            }
            if thread.is_some_and(|thread| thread != asked.thread) {
                return Err("thread_not_found".into());
            }
            let machine = self.desk_calling_device(&asked.key)?;
            let there = match named.as_deref() {
                Some(named) if named == machine.device_id => false,
                None => true,
                Some(named) if self.node == named => true,
                Some(_) => return Err("desk_call_third_device".into()),
            };
            let said = turn
                .message
                .and_then(|message| asked.said.iter().find(|said| said.item == message))
                .ok_or("desk_talk_none")?;
            if !machine.connected {
                return Err("machine_unavailable".into());
            }
            Ok(AskedCall {
                link: self.core_link().ok_or("machine_unavailable")?,
                key: asked.key.clone(),
                call: bots::Call {
                    seat: asked.seat.clone(),
                    said: said.id.clone(),
                    bot: bot.clone(),
                    there,
                    body: bots::words(body, bots::MAX_WORDS_BYTES),
                    intent: intent.clone(),
                    expect: expect
                        .as_deref()
                        .map(|expect| expect.chars().take(bots::MAX_ROLE_CHARS).collect()),
                },
            })
        })())
    }

    /// The ends of the messages device `key` handed the bots here, and what
    /// each of its hidden seats does now, that it does not have yet.
    pub(super) fn desk_asked_outbox(&self, key: &str) -> Vec<CoreMessage> {
        let mut out = Vec::new();
        for line in self.desk.threads.lines() {
            let Some(asked) = line.asked.as_ref().filter(|asked| asked.key == key) else {
                continue;
            };
            // A seat's doing before its ends: a reply is the last word of it.
            if let Some(told) = self
                .desk
                .asked
                .seats
                .get(&line.number)
                .filter(|told| !told.taken)
            {
                out.push(CoreMessage::BotSeat {
                    id: seat_told_id(&asked.seat, told.rev),
                    seat: asked.seat.clone(),
                    now: told.now.clone(),
                });
            }
            for said in &asked.said {
                match &said.end {
                    None | Some(AskedEnd::Told) => {}
                    Some(AskedEnd::Lost { id }) => out.push(CoreMessage::BotLost {
                        id: id.clone(),
                        seat: asked.seat.clone(),
                        said: said.id.clone(),
                    }),
                    Some(AskedEnd::Refused { reason, .. }) => out.push(CoreMessage::BotRefused {
                        id: said.id.clone(),
                        reason: reason.clone(),
                    }),
                    Some(AskedEnd::Reply {
                        id,
                        item,
                        reason,
                        cut,
                    }) => {
                        if let Some(reply) = self.desk_asked_reply(line, *item, reason, *cut) {
                            out.push(CoreMessage::BotReply {
                                id: id.clone(),
                                seat: asked.seat.clone(),
                                said: said.id.clone(),
                                reply,
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Item `item` of hidden seat `line` as a reply crosses; none while the
    /// seat's words are away, which a pass reads in first (`talk::owes`).
    fn desk_asked_reply(
        &self,
        line: &ThreadLine,
        item: Option<u64>,
        reason: &Option<String>,
        cut: bool,
    ) -> Option<bots::Reply> {
        let body = self.desk.threads.body(line.number)?;
        let found =
            item.and_then(|item| body.conversation.items.iter().find(|one| one.id() == item));
        let (agent, text, stopped, worked_ms) = match found {
            Some(DeskItem::Reply {
                agent,
                text,
                state,
                end,
                ..
            }) => (
                Some(*agent),
                text.as_str(),
                *state == DeskReplyState::Stopped,
                end.map(|end| end.worked_ms),
            ),
            _ => (line.agent, "", false, None),
        };
        Some(bots::Reply {
            agent: agent?.as_str().to_owned(),
            text: bots::words(text, bots::MAX_REPLY_BYTES),
            state: if cut || stopped {
                bots::ReplyState::Stopped
            } else {
                bots::ReplyState::Done
            },
            worked_ms,
            reason: reason.clone(),
        })
    }

    /// Device `key` has message `id` of this core's hidden seats; one it
    /// refused as of no seat it knows lets that seat go. Whether it was one.
    pub(super) fn desk_asked_acked(&mut self, key: &str, id: &str, refused: Option<&str>) -> bool {
        let found = self.desk.threads.lines().find_map(|line| {
            let asked = line.asked.as_ref().filter(|asked| asked.key == key)?;
            let seat = self
                .desk
                .asked
                .seats
                .get(&line.number)
                .is_some_and(|told| seat_told_id(&asked.seat, told.rev) == id);
            let said = asked.said.iter().position(|said| match &said.end {
                Some(AskedEnd::Reply { id: end, .. } | AskedEnd::Lost { id: end }) => end == id,
                // A refusal is sent under the message's own id.
                Some(AskedEnd::Refused { .. }) => said.id == id,
                None | Some(AskedEnd::Told) => false,
            });
            (seat || said.is_some()).then_some((line.number, said))
        });
        let Some((line, said)) = found else {
            return false;
        };
        if refused == Some(super::away::SEAT_UNKNOWN) {
            let _ = self.desk_threads_leave(&[line], super::seats::Close::ThreadDeleted);
            self.desk_changed();
            return true;
        }
        match said {
            Some(at) => {
                if let Some(said) = self
                    .desk
                    .threads
                    .line_mut(line)
                    .and_then(|line| line.asked.as_mut())
                    .and_then(|asked| asked.said.get_mut(at))
                {
                    said.end = Some(AskedEnd::Told);
                }
                self.desk.threads.line_changed(line);
                let _ = self.desk.threads.save_index_written();
            }
            None => {
                if let Some(told) = self.desk.asked.seats.get_mut(&line) {
                    told.taken = true;
                }
            }
        }
        true
    }

    /// One bot message of device `key`, taken in: the writes to wait for
    /// before it is answered, or the code it is refused with. None for one
    /// that takes no answer.
    ///
    /// The two daemons and their cores hear of a pairing at different
    /// moments, so nothing here is judged by the paired machines' list, which
    /// may say a device is registered, opened or connected after its first
    /// message came: a refusal is final, and one made too early loses the
    /// message. `granted`, whether the device holds an active grant to open
    /// this machine, is read by the daemon from the record itself; what a
    /// seat answers is taken by the seat.
    pub(crate) fn desk_bot_message(
        &mut self,
        key: &str,
        granted: bool,
        message: &CoreMessage,
    ) -> Option<Result<Vec<Written>, String>> {
        if message
            .bot_message_id()
            .is_some_and(|id| !bots::valid_id(id))
        {
            // Nothing of it is kept, answered or logged: its id is its
            // sender's own words.
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.bot_message_unnamed",
                "peer": key.get(..16).unwrap_or(key),
            }));
            return None;
        }
        Some(match message {
            CoreMessage::BotTaken { id } => {
                self.desk_bot_acked(key, id, None);
                return None;
            }
            CoreMessage::BotRefused { id, reason } => {
                self.desk_bot_acked(key, id, Some(told_code(reason)));
                // A message this side took and could not start is refused
                // later, under the same id, and wants its answer.
                Ok(self.desk.threads.save_index_written().into_iter().collect())
            }
            CoreMessage::Bots { bots } => {
                self.desk_peer_bots_told(key, bots.clone());
                return None;
            }
            CoreMessage::BotSaid { id, seat, said } => {
                self.desk_asked_said(key, granted, id, seat, said)
            }
            CoreMessage::BotStop { id, seat, gone } => self.desk_asked_stop(key, id, seat, *gone),
            CoreMessage::BotReply {
                seat, said, reply, ..
            } => self
                .desk_away_replied(key, seat, said, reply)
                .map(|()| self.desk.threads.save_index_written().into_iter().collect()),
            CoreMessage::BotSeat { seat, now, .. } => self
                .desk_away_seat_told(key, seat, now)
                .map(|()| Vec::new()),
            // Taken once the calling side can ask the person about it.
            CoreMessage::BotLost { .. } | CoreMessage::BotAnswer { .. } => {
                Err("update_needed".into())
            }
            _ => return None,
        })
    }

    fn desk_bot_acked(&mut self, key: &str, id: &str, refused: Option<&str>) {
        // A refusal is answered as every message is, and that answer has no
        // one waiting for it.
        if !self.desk_away_acked(key, id, refused)
            && !self.desk_asked_acked(key, id, refused)
            && refused.is_some()
        {
            // Answered before, or of a thread that left since.
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.bot_answer_unmatched",
                "peer": key.get(..16).unwrap_or(key),
                "message": id,
                "refused": refused,
            }));
        }
    }

    /// The thread whose words `message` needs in memory before it is taken.
    pub(crate) fn desk_bot_message_thread(&self, key: &str, message: &CoreMessage) -> Option<u64> {
        match message {
            CoreMessage::BotSaid { seat, .. } | CoreMessage::BotStop { seat, .. } => {
                self.desk_asked_thread(key, seat)
            }
            CoreMessage::BotReply { seat, .. } => {
                self.desk_away_thread(key, seat).map(|(thread, _)| thread)
            }
            CoreMessage::BotRefused { id, .. } => self.desk.threads.lines().find_map(|line| {
                line.away
                    .iter()
                    .filter_map(|bot| bot.seat.as_ref())
                    .any(|seat| seat.key == key && seat.said.iter().any(|said| said.id == *id))
                    .then_some(line.number)
            }),
            _ => None,
        }
    }

    /// Everything about bots that waits to go to device `key`: its list of
    /// this machine's bots, whole, and the messages not answered yet.
    pub(crate) fn desk_bot_outbox(&self, key: &str) -> crate::core_calls::BotOutbox {
        let messages = if self
            .peer_keyed(key)
            .is_ok_and(|machine| machine.connected && machine.bot_talk)
        {
            let mut messages = self.desk_away_outbox(key);
            messages.extend(self.desk_asked_outbox(key));
            messages
        } else {
            Vec::new()
        };
        crate::core_calls::BotOutbox {
            bots: self.desk_bots_told(key),
            messages,
        }
    }
}

/// What every prompt of a hidden seat ends with while an approval cannot
/// cross to the thread it works for.
const NO_APPROVAL: &str = "[You work here for a conversation on another of the operator's devices. A \
command that needs the operator's approval is refused at once here, and `hide thread ask` cannot \
reach them: say in your reply what you could not do and what you need.]";

/// Who wrote `said`, as a message of this machine names its writer.
fn writer_of(said: &bots::Said) -> DeskThreadOpener {
    match &said.from {
        Some(from) => DeskThreadOpener::Bot {
            id: from.id.clone(),
            name: from.name.clone(),
        },
        None => DeskThreadOpener::default(),
    }
}

fn seat_told_id(seat: &str, rev: u64) -> String {
    format!("{seat}/now/{rev}")
}
