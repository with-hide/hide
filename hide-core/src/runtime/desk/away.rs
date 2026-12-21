//! The bots of the devices this one opens, and the threads here one takes
//! part in (PRD bot-other-device, ADR 0072): the calling core's half. The
//! hidden seat such a bot works in is on its own device
//! (`runtime/desk/asked.rs` there).
//!
//! What each device told of its bots is kept in `desk.json`, so the `@`
//! menu still lists them, dimmed, while the device is away and after a
//! restart. Who may be called now is one answer, [`Runtime::desk_away_reach`],
//! which the menu, a thread's rows, a person's `@` and a bot's call read.

use hide_peer_protocol::bots::{self, Bot, SeatState};
use hide_peer_protocol::core::CoreMessage;
use serde_json::json;

use crate::desk::thread_store::ThreadLine;
use crate::desk::thread_store::away::{AwayBot, AwaySaid, AwaySeat, away_id, away_parts, is_away};
use crate::model::{
    DeskAttachment, DeskBotLook, DeskBotUnreachable, DeskDeviceBot, DeskItem, DeskMention,
    DeskReconnecting, DeskReplyState, DeskThreadState,
};
use crate::peer_machines::{PeerMachine, PeerOpens};
use crate::runtime::Runtime;
use crate::runtime::peer_devices::MAX_TOLD;

/// The bots of other devices a thread remembers: the two that may take part
/// and the ones that left, the oldest of those going past it.
const AWAY_BOTS_KEPT: usize = 8;
/// The seats still to be told their thread is gone. Past it the oldest is
/// dropped and logged: its device then keeps a hidden seat that rests, which
/// its own cap lets go.
const SEATS_GONE_KEPT: usize = 256;
/// A message of a seat no thread here has: the device that sent it lets the
/// seat go.
pub(super) const SEAT_UNKNOWN: &str = "bot_seat_unknown";

/// A hidden seat on the device `key` whose thread here is gone, until that
/// device has heard it.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SeatGone {
    pub key: String,
    pub seat: String,
}

impl SeatGone {
    fn id(&self) -> String {
        format!("{}/gone", self.seat)
    }
}

/// The bots one device told, kept under its connection.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct PeerBots {
    pub key: String,
    pub bots: Vec<Bot>,
}

/// The face `look` names, when this build knows both words.
pub(super) fn look_of(look: Option<&bots::Look>) -> Option<DeskBotLook> {
    let look = look?;
    let word = |word: &str| serde_json::Value::String(word.to_owned());
    Some(DeskBotLook {
        animal: serde_json::from_value(word(&look.animal)).ok()?,
        color: serde_json::from_value(word(&look.color)).ok()?,
    })
}

impl Runtime {
    /// The device `key` told its bots (`CoreMessage::Bots`), whole. The
    /// daemon hands on a list only from a device it opened a stream to, and
    /// that device tells it once and on a change, so it is held whatever this
    /// core knows of the device yet: the paired machines' list, which can say
    /// it is registered or opened after its bots came, decides only when they
    /// are named ([`Self::desk_peer_bots_settle`]). Whether anything moved.
    pub(in crate::runtime) fn desk_peer_bots_told(&mut self, key: &str, told: Vec<Bot>) -> bool {
        let peers = &self.snapshot.navigator.peers;
        let held = &mut self.desk.peer_told;
        if !held.contains_key(key) && held.len() >= MAX_TOLD {
            held.retain(|held, _| peers.iter().any(|machine| machine.key == *held));
        }
        let refused = if !bots::valid_bots(&told) {
            Some("out_of_bounds")
        } else {
            (!held.contains_key(key) && held.len() >= MAX_TOLD).then_some("too_many_devices")
        };
        if let Some(reason) = refused {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.peer_bots_refused",
                "peer": key.get(..16).unwrap_or(key),
                "reason": reason,
                "bots": told.len(),
            }));
            return false;
        }
        held.insert(key.to_owned(), told);
        let moved = self.desk_peer_bots_settle();
        if moved {
            self.desk_peer_bots_changed();
        }
        moved
    }

    /// Keeps what each device this one opens told last as its bots. Whether
    /// any list moved.
    fn desk_peer_bots_settle(&mut self) -> bool {
        let kept = &mut self.desk.stored.peer_bots;
        let mut moved = false;
        for machine in &self.snapshot.navigator.peers {
            let Some(told) = self
                .desk
                .peer_told
                .get(&machine.key)
                .filter(|_| machine.opens == Some(PeerOpens::Active))
            else {
                continue;
            };
            match kept.iter_mut().find(|of| of.key == machine.key) {
                Some(of) if of.bots == *told => continue,
                Some(of) => of.bots.clone_from(told),
                None => kept.push(PeerBots {
                    key: machine.key.clone(),
                    bots: told.clone(),
                }),
            }
            moved = true;
        }
        moved
    }

    /// The paired devices, their standing or what they told moved: the bots
    /// of one this machine is paired with no longer are let go, and every
    /// list that names a bot of another device is composed again.
    pub(in crate::runtime) fn desk_peers_moved(&mut self) {
        let peers = &self.snapshot.navigator.peers;
        let kept = &mut self.desk.stored.peer_bots;
        let before = kept.len();
        kept.retain(|of| peers.iter().any(|machine| machine.key == of.key));
        if kept.len() != before {
            self.save_desk();
        }
        if self.desk_peer_bots_settle() {
            self.desk_peer_bots_changed();
        } else if before > 0 || self.desk.threads.lines().any(|line| !line.away.is_empty()) {
            self.compose_desk();
        }
        // The stream to a device can open before this core is told the two
        // are connected: what waited for it, and this machine's bots, go now.
        if self
            .snapshot
            .navigator
            .peers
            .iter()
            .any(|machine| machine.connected && machine.bot_talk)
        {
            self.desk_peers_wake();
        }
    }

    fn desk_peer_bots_changed(&mut self) {
        // A running session is told the bots it can call as an edit of its
        // own bot reaches it (PRD bot-to-bot-talk 4).
        self.desk_preloads_refit();
        self.save_desk();
        self.compose_desk();
    }

    /// The bots device `machine` told, while its Hide talks with them: none
    /// of one that connected with a build from before them.
    fn desk_peer_bots(&self, machine: &PeerMachine) -> &[Bot] {
        if machine.connected && !machine.bot_talk {
            return &[];
        }
        self.desk
            .stored
            .peer_bots
            .iter()
            .find(|of| of.key == machine.key)
            .map_or(&[], |of| of.bots.as_slice())
    }

    /// The device bot `id` is on and the bot as it told it, when a message
    /// reaches it now, else why not: the one answer everything that calls or
    /// draws a bot of another device reads. `key` is the connection a thread
    /// keeps for it; without one the device id names it, which two devices
    /// may share (`device_ambiguous`, read as one that may not be opened).
    pub(super) fn desk_away_reach(
        &self,
        id: &str,
        key: Option<&str>,
    ) -> Result<(&PeerMachine, &Bot), DeskBotUnreachable> {
        let (device, bot) = away_parts(id).ok_or(DeskBotUnreachable::Gone)?;
        let machine = match key {
            Some(key) => self.peer_keyed(key),
            None => self.peer_on(device),
        }
        .ok()
        .filter(|machine| machine.opens == Some(PeerOpens::Active) && machine.device_id == device)
        .ok_or(DeskBotUnreachable::NotPermitted)?;
        if !machine.connected {
            return Err(DeskBotUnreachable::NotConnected);
        }
        if !machine.bot_talk {
            return Err(DeskBotUnreachable::UpdateNeeded);
        }
        let bot = self
            .desk_peer_bots(machine)
            .iter()
            .find(|told| told.id == bot)
            .ok_or(DeskBotUnreachable::Gone)?;
        Ok((machine, bot))
    }

    /// The bots of the devices this one opens, for the `@` menu
    /// (`DeskSnapshot::device_bots`): by device as they are listed, each
    /// device's in its own order.
    pub(super) fn desk_device_bots(&self) -> Vec<DeskDeviceBot> {
        self.snapshot
            .navigator
            .peers
            .iter()
            .filter(|machine| machine.opens == Some(PeerOpens::Active))
            .flat_map(|machine| {
                self.desk_peer_bots(machine)
                    .iter()
                    .map(move |bot| DeskDeviceBot {
                        id: away_id(&machine.device_id, &bot.id),
                        device_id: machine.device_id.clone(),
                        device: machine.name.clone(),
                        name: bot.name.clone(),
                        look: look_of(bot.look.as_ref()),
                        role: bot.role.clone(),
                        unreachable: (!machine.connected)
                            .then_some(DeskBotUnreachable::NotConnected),
                    })
            })
            .collect()
    }

    /// The bots of other devices thread `line` names, as its row carries
    /// them (`DeskThreadRow::device_bots`).
    pub(super) fn desk_thread_device_bots(&self, line: &ThreadLine) -> Vec<DeskDeviceBot> {
        line.away
            .iter()
            .filter_map(|bot| self.desk_line_device_bot(line, Some(&bot.id)))
            .collect()
    }

    /// The bot of another device `id` as thread `line` names it; none for one
    /// of this machine.
    pub(super) fn desk_line_device_bot(
        &self,
        line: &ThreadLine,
        id: Option<&str>,
    ) -> Option<DeskDeviceBot> {
        let bot = line.away.iter().find(|bot| Some(bot.id.as_str()) == id)?;
        let key = bot.seat.as_ref().map(|seat| seat.key.as_str());
        Some(bot.shown(self.desk_away_reach(&bot.id, key).err()))
    }

    /// The device thread `line` waits for to connect again
    /// (`DeskThreadRow::reconnecting`): one whose bot has a message of the
    /// thread to answer, or a card of it standing here.
    pub(super) fn desk_thread_reconnecting(&self, line: &ThreadLine) -> Option<DeskReconnecting> {
        line.away.iter().find_map(|bot| {
            let seat = bot.seat.as_ref()?;
            let waits = !seat.said.is_empty() || !seat.cards.is_empty();
            let away = waits
                && self.desk_away_reach(&bot.id, Some(&seat.key)).err()
                    == Some(DeskBotUnreachable::NotConnected);
            away.then(|| DeskReconnecting {
                device_id: away_parts(&bot.id)
                    .map(|(device, _)| device.to_owned())
                    .unwrap_or_default(),
                device: bot.device.clone(),
            })
        })
    }
}

/// The hidden seats of thread `line` made on other devices: one no message
/// was handed to was never made.
pub(super) fn seats_of(line: &ThreadLine) -> Vec<SeatGone> {
    line.away
        .iter()
        .filter_map(|bot| bot.seat.as_ref())
        .filter(|seat| seat.read > 0)
        .map(|seat| SeatGone {
            key: seat.key.clone(),
            seat: seat.seat.clone(),
        })
        .collect()
}

/// The code a call or a message to a bot of another device is refused with
/// when nothing reaches it, as `hide thread call` prints it and the box
/// words it.
pub(super) fn unreachable_code(why: DeskBotUnreachable) -> &'static str {
    match why {
        DeskBotUnreachable::NotConnected => "machine_unavailable",
        DeskBotUnreachable::NotPermitted => crate::access::MACHINE_NOT_PERMITTED,
        DeskBotUnreachable::UpdateNeeded => "update_needed",
        DeskBotUnreachable::Gone => "desk_bot_unknown",
    }
}

impl Runtime {
    /// The bot `id` names, when a message reaches it now: one of this
    /// machine, or one of a device this one opens. The one check a call and a
    /// person's `@` make before a bot joins a thread.
    pub(super) fn desk_callable(&self, id: &str) -> Result<String, &'static str> {
        if away_parts(id).is_none() {
            return Ok(self.desk.bots.live(Some(id))?.id.clone());
        }
        self.desk_away_reach(id, None)
            .map(|_| id.to_owned())
            .map_err(unreachable_code)
    }

    /// The name bot `id` goes by in thread `line`: its own list's, or, for a
    /// bot of another device, the one the thread keeps, else the one its
    /// device told last.
    pub(super) fn desk_talk_name(&self, line: Option<&ThreadLine>, id: &str) -> String {
        if let Some(name) = self.desk_bot_name(id) {
            return name;
        }
        line.and_then(|line| line.away.iter().find(|bot| bot.id == id))
            .map(|bot| bot.name.clone())
            .or_else(|| Some(self.desk_away_reach(id, None).ok()?.1.name.clone()))
            .unwrap_or_else(|| id.to_owned())
    }

    /// Bot `id` of another device takes part in thread `thread` from now: the
    /// thread keeps its name and face, and names the hidden seat it is to work
    /// in there. Nothing is made there until its first message.
    pub(super) fn desk_away_join(&mut self, thread: u64, id: &str) -> Result<(), &'static str> {
        let (machine, bot) = self.desk_away_reach(id, None).map_err(unreachable_code)?;
        // This core's own name for the seat: the thread and the moment the
        // bot joined, or the next one free where the clock went back or two
        // joined at once.
        let used = |name: &String| {
            let gone = self.desk.stored.seats_gone.iter().map(|gone| &gone.seat);
            let away = self.desk.threads.line(thread).into_iter();
            away.flat_map(|line| &line.away)
                .filter_map(|bot| Some(&bot.seat.as_ref()?.seat))
                .chain(gone)
                .any(|seat| seat == name)
        };
        let seat = (crate::links::now_ms()..)
            .map(|at| format!("{thread}.{at}"))
            .find(|name| !used(name))
            .ok_or("desk_thread_unavailable")?;
        let joined = AwayBot {
            id: id.to_owned(),
            device: machine.name.clone(),
            name: bot.name.clone(),
            look: look_of(bot.look.as_ref()),
            seat: Some(AwaySeat {
                key: machine.key.clone(),
                seat,
                read: 0,
                handed: 0,
                said: Vec::new(),
                state: None,
                agent: None,
                model: None,
                effort: None,
                cards: Vec::new(),
                stop: None,
            }),
        };
        let line = self
            .desk
            .threads
            .line_mut(thread)
            .ok_or("thread_not_found")?;
        match line.away.iter_mut().find(|bot| bot.id == id) {
            Some(known) => *known = joined,
            None => {
                if line.away.len() >= AWAY_BOTS_KEPT
                    && let Some(at) = line.away.iter().position(|bot| bot.seat.is_none())
                {
                    line.away.remove(at);
                }
                line.away.push(joined);
            }
        }
        self.desk.threads.line_changed(thread);
        Ok(())
    }

    /// Item `item` of thread `thread`, placed already, goes to bot `id` of
    /// another device: it waits on the thread's line until that device has it
    /// ([`Self::desk_away_outbox`]), however long the two are apart. Refused
    /// `desk_queued_full` past the messages one bot may have waiting.
    pub(super) fn desk_away_hand(
        &mut self,
        thread: u64,
        id: &str,
        item: u64,
    ) -> Result<(), &'static str> {
        let line = self
            .desk
            .threads
            .line_mut(thread)
            .ok_or("thread_not_found")?;
        line.away_room(id)?;
        let seat = line.away_seat_mut(id).ok_or("thread_not_found")?;
        // The held call of a used-up talk is handed twice, as the last turn
        // and as the call `3번 더` sends: each is a message of its own.
        seat.handed += 1;
        let said = format!("{}/{}", seat.seat, seat.handed);
        seat.said.push(AwaySaid {
            id: said.clone(),
            item,
            since: seat.read,
            taken: false,
            called: false,
        });
        seat.read = seat.read.max(item);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_said",
            "thread": thread,
            "bot": id,
            "message": said,
        }));
        self.desk.threads.line_changed(thread);
        self.desk_peers_wake();
        Ok(())
    }

    /// Whether a bot of another device leads thread `thread`: a message with
    /// no `@` goes to it, and no seat of this machine runs the thread.
    pub(super) fn desk_away_leads(&self, thread: u64) -> bool {
        self.desk
            .threads
            .line(thread)
            .and_then(|line| line.lead.as_deref())
            .is_some_and(is_away)
    }

    /// Who a person's message with no `@` in thread `line`, which a bot of
    /// another device leads, goes to: the bot whose question it answers (the
    /// card `ask` names, or the one that waits) and that bot, else its lead.
    /// Refused where that bot has no room for one more.
    pub(super) fn desk_away_led_to(
        line: &ThreadLine,
        ask: Option<u64>,
    ) -> Result<(String, bool), &'static str> {
        let lead = line.lead.clone().ok_or("thread_not_found")?;
        if let Some(card) = ask
            && line.ask.as_ref().map(|ask| ask.item) != Some(card)
        {
            return Err("desk_ask_not_waiting");
        }
        let answers = line
            .ask
            .as_ref()
            .filter(|waits| ask.is_some() || !line.folds(waits.item));
        let to = answers.and_then(|ask| ask.by.clone()).unwrap_or(lead);
        line.away_room(&to)?;
        Ok((to, answers.is_some()))
    }

    /// A person's message with no `@` in thread `thread`, which a bot of
    /// another device leads: the answer to a bot's question that waits there,
    /// which goes back to the bot that asked, else a word to its lead.
    pub(super) fn desk_away_led_reply(
        &mut self,
        thread: u64,
        text: &str,
        (mentions, files): (Vec<DeskMention>, Vec<DeskAttachment>),
        answering: super::Answering,
    ) -> Result<u64, &'static str> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let (to, answers) = Self::desk_away_led_to(line, answering.ask)?;
        if let Some(code) = Self::desk_message_refusal(text, &files, &mentions) {
            return Err(code);
        }
        let body = self
            .desk
            .threads
            .body_mut(thread)
            .ok_or("thread_not_found")?;
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::User {
            id,
            text: text.to_owned(),
            at_ms: crate::links::now_ms(),
            mentions,
            attachments: files,
            author: answering.author.clone(),
            intent: answering.intent,
            spoken: answering.spoken,
            call: None,
        });
        if answers {
            self.desk_answer_ask(
                thread,
                text,
                id,
                (answering.way, answering.ask.is_some()),
                answering.surface,
                answering.author,
            );
            self.desk.threads.changed(thread);
            self.desk_talk_answered(thread, &to, id)?;
        } else {
            self.desk.threads.changed(thread);
            self.desk_away_hand(thread, &to, id)?;
        }
        Ok(id)
    }

    /// Tells the daemon that something waits to go to another device's core.
    pub(super) fn desk_peers_wake(&self) {
        if let Some(link) = self.core_link() {
            link.outbox_moved();
        }
    }

    /// The messages of this core's threads waiting to go to the bots of
    /// device `key`: each said that device does not have yet, worded now from
    /// the thread, and each stop.
    pub(super) fn desk_away_outbox(&self, key: &str) -> Vec<CoreMessage> {
        let mut out = Vec::new();
        for line in self.desk.threads.lines() {
            for bot in &line.away {
                let Some(seat) = bot.seat.as_ref().filter(|seat| seat.key == key) else {
                    continue;
                };
                if let Some(id) = &seat.stop {
                    out.push(CoreMessage::BotStop {
                        id: id.clone(),
                        seat: seat.seat.clone(),
                        gone: false,
                    });
                    // What was written since goes once the stop is applied
                    // there, so it is never one of those it stops.
                    continue;
                }
                for said in seat.said.iter().filter(|said| !said.taken) {
                    // A thread whose words are away is read in first
                    // (`talk::owes`), and says it then.
                    if let Some(words) = self.talk_said(line, &bot.id, said) {
                        out.push(CoreMessage::BotSaid {
                            id: said.id.clone(),
                            seat: seat.seat.clone(),
                            said: words,
                        });
                    }
                }
            }
        }
        out.extend(
            self.desk
                .stored
                .seats_gone
                .iter()
                .filter(|gone| gone.key == key)
                .map(|gone| CoreMessage::BotStop {
                    id: gone.id(),
                    seat: gone.seat.clone(),
                    gone: true,
                }),
        );
        out
    }

    /// The thread and the bot whose hidden seat on device `key` is `seat`.
    pub(crate) fn desk_away_thread(&self, key: &str, seat: &str) -> Option<(u64, String)> {
        self.desk.threads.lines().find_map(|line| {
            let bot = line.away.iter().find(|bot| {
                bot.seat
                    .as_ref()
                    .is_some_and(|held| held.key == key && held.seat == seat)
            })?;
            Some((line.number, bot.id.clone()))
        })
    }

    /// Device `key` has message `id` of this core, or keeps nothing of it and
    /// says why. Whether one of the threads here waited for it, and moved.
    pub(super) fn desk_away_acked(&mut self, key: &str, id: &str, refused: Option<&str>) -> bool {
        let gone = self.desk.stored.seats_gone.len();
        self.desk
            .stored
            .seats_gone
            .retain(|seat| seat.key != key || seat.id() != id);
        if self.desk.stored.seats_gone.len() != gone {
            self.save_desk();
            return true;
        }
        let found = self.desk.threads.lines().find_map(|line| {
            line.away.iter().find_map(|bot| {
                let seat = bot.seat.as_ref().filter(|seat| seat.key == key)?;
                let said = seat.said.iter().find(|said| said.id == id).cloned();
                (said.is_some() || seat.stop.as_deref() == Some(id))
                    .then(|| (line.number, bot.id.clone(), said))
            })
        });
        let Some((thread, bot, said)) = found else {
            return false;
        };
        match (said, refused) {
            (Some(said), Some(code)) => {
                self.desk_away_refused(thread, &bot, &said, code);
            }
            (said, _) => {
                if let Some(seat) = self
                    .desk
                    .threads
                    .line_mut(thread)
                    .and_then(|line| line.away_seat_mut(&bot))
                {
                    match said {
                        Some(said) => {
                            for held in seat.said.iter_mut().filter(|held| held.id == said.id) {
                                held.taken = true;
                            }
                        }
                        None => seat.stop = None,
                    }
                }
                self.desk.threads.line_changed(thread);
            }
        }
        true
    }

    /// Message `said` never reached bot `bot`'s agent, and why: the thread
    /// says so, a call's count goes back, and the bot that made it is told
    /// (PRD bot-to-bot-talk 5, `seats_full`; PRD bot-other-device 5).
    fn desk_away_refused(&mut self, thread: u64, bot: &str, said: &AwaySaid, code: &str) {
        let Some(seat) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.away_seat_mut(bot))
        else {
            return;
        };
        seat.said.retain(|held| held.id != said.id);
        // What it was not handed is handed with its next message.
        seat.read = seat.read.min(said.since);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_refused",
            "thread": thread,
            "bot": bot,
            "message": said.id,
            "code": code,
        }));
        self.desk.threads.line_changed(thread);
        self.desk_talk_returned(thread, bot, said.item, code);
    }

    /// The turn that answered `said` ended with `reply` on device `key`: it
    /// joins the thread as that bot's, and ends the talk it was a turn of as a
    /// bot of this machine's does. The same reply again changes nothing.
    /// The message it answers, still open on that device's seat, is what lets
    /// it in, whatever this core was told of the device yet: refused, it
    /// would never come again and the thread would wait for good.
    pub(super) fn desk_away_replied(
        &mut self,
        key: &str,
        seat: &str,
        said: &str,
        reply: &bots::Reply,
    ) -> Result<(), String> {
        let agent = crate::desk::AdapterId::named(&reply.agent)
            .filter(|_| reply.valid())
            .ok_or("invalid_request")?;
        let (thread, bot) = self
            .desk_away_thread(key, seat)
            .ok_or(SEAT_UNKNOWN)
            .map_err(str::to_owned)?;
        let Some(said) = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.away_seat(&bot))
            .and_then(|held| held.said.iter().find(|one| one.id == said))
            .cloned()
        else {
            // Heard already, or stopped here since.
            return Ok(());
        };
        let body = self
            .desk
            .threads
            .body_mut(thread)
            .ok_or("desk_thread_unavailable")?;
        let done = reply.state == bots::ReplyState::Done;
        // Its words stand here, and a stop came before the index said so.
        let heard = body.heard.iter().find(|heard| heard.said == said.id);
        let mut placed = heard.and_then(|heard| heard.item);
        let heard = heard.is_some();
        if !heard && (!reply.text.trim().is_empty() || !done) {
            let id = body.conversation.next_id();
            body.conversation.push(DeskItem::Reply {
                id,
                agent,
                text: reply.text.clone(),
                at_ms: crate::links::now_ms(),
                state: if done {
                    DeskReplyState::Done
                } else {
                    DeskReplyState::Stopped
                },
                bot: Some(bot.clone()),
                mission_wake: false,
                thought_ms: None,
                end: (!done && reply.reason.is_none()).then(|| crate::model::DeskReplyEnd {
                    reason: crate::model::SessionEnd::Interrupted,
                    worked_ms: reply.worked_ms.unwrap_or_default(),
                }),
                lines: Vec::new(),
                lines_cut: 0,
                compactions: Vec::new(),
                steps: crate::model::OldSteps,
                mentions: Vec::new(),
                missions: Vec::new(),
                automations: Vec::new(),
                files: Vec::new(),
                automation_drafts: Vec::new(),
                automation_threads: Vec::new(),
                changed_automations: Vec::new(),
            });
            placed = Some(id);
        }
        if !heard {
            body.hear(&said.id, placed);
        }
        if !heard && let Some(reason) = &reply.reason {
            self.push_notice(
                thread,
                crate::model::DeskNotice::TurnFailed,
                Some(agent),
                Some(reason.clone()),
            );
        }
        if let Some(seat) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.away_seat_mut(&bot))
        {
            seat.said.retain(|one| one.id != said.id);
            // It read its own reply: the next message starts after it.
            seat.read = seat.read.max(placed.unwrap_or_default());
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_replied",
            "thread": thread,
            "bot": bot,
            "message": said.id,
            "done": done,
        }));
        self.desk.threads.changed(thread);
        self.desk_away_turn_ended(thread, &bot, &said, placed, done);
        self.desk_label_turn(thread, false);
        self.desk_changed();
        Ok(())
    }

    /// Device `key` told what its hidden seat does now.
    pub(super) fn desk_away_seat_told(
        &mut self,
        key: &str,
        seat: &str,
        now: &bots::SeatNow,
    ) -> Result<(), String> {
        if !now.valid() {
            return Err("invalid_request".into());
        }
        let (thread, bot) = self
            .desk_away_thread(key, seat)
            .ok_or(SEAT_UNKNOWN)
            .map_err(str::to_owned)?;
        if let Some(held) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.away_seat_mut(&bot))
        {
            held.state = Some(now.state);
            held.agent.clone_from(&now.agent);
            held.model.clone_from(&now.model);
            held.effort.clone_from(&now.effort);
        }
        self.desk.threads.line_changed(thread);
        self.compose_desk();
        Ok(())
    }

    /// ■ on thread `thread`, for the bots of other devices at work in it:
    /// each is told to stop, and its reply says so once it did. What had not
    /// gone yet goes no more. Whether one was at work.
    pub(super) fn desk_away_stop(&mut self, thread: u64) -> bool {
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return false;
        };
        let mut stopped = false;
        for bot in &mut line.away {
            let Some(seat) = bot.seat.as_mut().filter(|seat| !seat.said.is_empty()) else {
                continue;
            };
            stopped = true;
            // What never went is handed with its next message.
            for said in seat.said.iter().filter(|said| !said.taken) {
                seat.read = seat.read.min(said.since);
            }
            seat.said.retain(|said| said.taken);
            // Told even when nothing it took stands here: one sent whose
            // answer is still on its way is at work there.
            if seat.stop.is_none() {
                seat.stop = Some(format!("{}/stop/{}", seat.seat, crate::links::now_ms()));
            }
        }
        if stopped {
            self.desk.threads.line_changed(thread);
            self.desk_peers_wake();
        }
        stopped
    }

    /// Threads `numbers` leave: the hidden seats their bots work in on other
    /// devices go too.
    pub(super) fn desk_away_gone(&mut self, numbers: &[u64]) {
        let gone = numbers
            .iter()
            .filter_map(|number| self.desk.threads.line(*number))
            .flat_map(seats_of)
            .collect();
        self.desk_away_seats_gone(gone);
    }

    /// Seats `gone` work for no thread any more: each device is told once it
    /// is there to hear it.
    pub(super) fn desk_away_seats_gone(&mut self, gone: Vec<SeatGone>) {
        if gone.is_empty() {
            return;
        }
        let held = &mut self.desk.stored.seats_gone;
        held.extend(gone);
        let over = held.len().saturating_sub(SEATS_GONE_KEPT);
        if over > 0 {
            held.drain(..over);
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.away_gone_dropped",
                "dropped": over,
                "kept": SEATS_GONE_KEPT,
            }));
        }
        self.save_desk();
        self.desk_peers_wake();
    }

    /// What the bots of other devices do for thread `line`, as its facts read
    /// a seat of this machine's: each bot's state, and whether it works,
    /// waits, or has work at all.
    pub(super) fn desk_away_facts(&self, line: &ThreadLine, facts: &mut super::threads::Facts) {
        for bot in &line.away {
            let Some(seat) = &bot.seat else {
                continue;
            };
            let works = !seat.said.is_empty();
            let state = match seat.state {
                _ if !works => DeskThreadState::Done,
                Some(SeatState::Thinking | SeatState::Asking) => DeskThreadState::Thinking,
                Some(SeatState::Waiting | SeatState::Resting) | None => DeskThreadState::Waiting,
            };
            facts.turn |= state == DeskThreadState::Thinking;
            facts.guest_waits |= state == DeskThreadState::Waiting;
            facts.guest_work |= works || !seat.cards.is_empty();
            if line.lead.as_deref() == Some(bot.id.as_str()) {
                facts.bots.lead = Some(state);
            } else {
                facts.bots.guest = Some(state);
            }
        }
    }

    /// The agent, model and effort thread `line` runs on, when a bot of
    /// another device leads it: what its seat there told.
    pub(super) fn desk_away_runs(
        &self,
        line: &ThreadLine,
    ) -> Option<(
        Option<crate::desk::AdapterId>,
        Option<String>,
        Option<String>,
    )> {
        let seat = line.away_seat(line.lead.as_deref()?)?;
        Some((
            seat.agent
                .as_deref()
                .and_then(crate::desk::AdapterId::named),
            seat.model.clone(),
            seat.effort.clone(),
        ))
    }
}

#[cfg(test)]
mod tests;
