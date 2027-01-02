//! The bots of the devices this one opens, and the threads here one takes
//! part in (PRD bot-other-device, ADR 0072): the calling core's half. The
//! hidden seat such a bot works in is on its own device
//! (`runtime/desk/asked.rs` there).
//!
//! What each device told of its bots is kept in `desk.json`, so the `@`
//! menu still lists them, dimmed, while the device is away and after a
//! restart. Who may be called now is one answer, [`Runtime::desk_away_reach`],
//! which the menu, a thread's rows, a person's `@` and a bot's call read.

use hide_peer_protocol::bots::{self, Bot};
use hide_peer_protocol::core::CoreMessage;
use serde_json::json;

use hide_desk::permission::ChoiceKind;

use crate::desk::thread_store::away::{
    AwayBot, AwayCard, AwaySaid, AwaySeat, away_id, away_parts, is_away,
};
use crate::desk::thread_store::{ThreadAsk, ThreadLine};
use crate::model::{
    DeskApprovalState, DeskAttachment, DeskBotLook, DeskBotUnreachable, DeskCardKind,
    DeskDeviceBot, DeskItem, DeskLostWork, DeskMention, DeskOption, DeskReconnecting,
    DeskReplyState, DeskThreadState,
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
/// What a seat asks while a stop is on its way to it.
pub(super) const STOPPING: &str = "desk_bot_stopping";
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
            // A running session is told the bots it can call as an edit of
            // its own bot reaches it (PRD bot-to-bot-talk 4).
            self.desk_preloads_refit();
            // A bot deleted there leaves the threads it took part in here.
            self.desk_away_over();
            self.desk_changed();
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

    /// The paired devices, their standing or what they told moved: what is
    /// left of one this machine is paired with no longer goes (its bots, the
    /// hidden seats on either side and what waited for them), work a grant no
    /// longer covers stops, and every list that names a bot of another device
    /// is composed again. `before` is what stood until now, none at a start.
    pub(in crate::runtime) fn desk_peers_moved(&mut self, before: Option<&[PeerMachine]>) {
        let peers = &self.snapshot.navigator.peers;
        let stored = &mut self.desk.stored;
        let kept = (stored.peer_bots.len(), stored.seats_gone.len());
        let paired = |key: &str| peers.iter().any(|machine| machine.key == key);
        stored.peer_bots.retain(|of| paired(&of.key));
        stored.seats_gone.retain(|gone| paired(&gone.key));
        if (stored.peer_bots.len(), stored.seats_gone.len()) != kept {
            self.save_desk();
        }
        let told = self.desk_peer_bots_settle();
        if told {
            self.desk_preloads_refit();
        }
        let over = self.desk_asked_peers_moved(before) | self.desk_away_over();
        if over || told {
            self.desk_changed();
        } else if kept.0 > 0 || self.desk.threads.lines().any(|line| !line.away.is_empty()) {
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
    /// thread to answer, a card of it standing here, or a turn under way.
    pub(super) fn desk_thread_reconnecting(&self, line: &ThreadLine) -> Option<DeskReconnecting> {
        line.away.iter().find_map(|bot| {
            let seat = bot.seat.as_ref()?;
            let waits = seat.works() || seat.runs() || seat.behind() || !seat.cards.is_empty();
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
                told: None,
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
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        self.desk_away_takes(line, id)?;
        let since = line.away_seat(id).ok_or("thread_not_found")?.read;
        self.desk_away_send(
            thread,
            id,
            AwaySaid {
                id: String::new(),
                item,
                since,
                taken: false,
                called: false,
                lost: None,
            },
        )
    }

    /// Message `said` of thread `thread` goes to bot `id` under an id of its
    /// own: the held call of a used-up talk is handed twice, as the last turn
    /// and as the call `3번 더` sends, and one whose work went goes again.
    fn desk_away_send(
        &mut self,
        thread: u64,
        id: &str,
        said: AwaySaid,
    ) -> Result<(), &'static str> {
        let operator_said = self.desk.threads.body(thread).and_then(|body| {
            body.conversation.items.iter().find_map(|one| match one {
                DeskItem::User {
                    id, text, author, ..
                } if *id == said.item && author.is_operator() => Some(text.clone()),
                _ => None,
            })
        });
        let line = self
            .desk
            .threads
            .line_mut(thread)
            .ok_or("thread_not_found")?;
        // As a turn of a bot of this machine that starts: what Hide AI read
        // as a question in the thread's replies is over once the operator's
        // own words come.
        if line.lead.as_deref() == Some(id) {
            line.turn_begins(operator_said.as_deref());
        }
        let seat = line.away_seat_mut(id).ok_or("thread_not_found")?;
        let again = said.lost.is_some();
        let name = seat.hand(said);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_said",
            "thread": thread,
            "bot": id,
            "message": name,
            "again": again,
        }));
        self.desk.threads.line_changed(thread);
        self.desk_peers_wake();
        Ok(())
    }

    /// Whether a message to bot `id` of thread `line` is taken now, asked
    /// before anything is placed, so a refused one stands nowhere: one of
    /// another device waits while that device is away, and is refused once
    /// this machine may not open it, or past the messages that may wait.
    pub(super) fn desk_away_takes(&self, line: &ThreadLine, id: &str) -> Result<(), &'static str> {
        if let Some(seat) = line.away_seat(id)
            && let Ok(machine) = self.peer_keyed(&seat.key)
            && !matches!(
                machine.opens,
                Some(PeerOpens::Active | PeerOpens::Confirming)
            )
        {
            return Err(crate::access::MACHINE_NOT_PERMITTED);
        }
        line.away_room(id)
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
        &self,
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
        self.desk_away_takes(line, &to)?;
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
        let (to, answers) = self.desk_away_led_to(line, answering.ask)?;
        let asked = line.ask.as_ref().map(|ask| ask.item).filter(|_| answers);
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
        if let Some(card) = asked {
            self.desk_answer_ask(
                thread,
                text,
                id,
                (card, answering.way, answering.ask.is_some()),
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
    /// the thread, each answer to a card or a question, and each stop.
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
                for (id, answer) in seat.cards.iter().filter_map(|card| card.answer.as_ref()) {
                    out.push(CoreMessage::BotAnswer {
                        id: id.clone(),
                        seat: seat.seat.clone(),
                        answer: answer.clone(),
                    });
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
                let card = seat
                    .cards
                    .iter()
                    .find(|card| card.answer.as_ref().is_some_and(|(answer, _)| answer == id));
                seat.sent(id).then(|| {
                    (
                        line.number,
                        bot.id.clone(),
                        said,
                        card.map(|card| card.item),
                    )
                })
            })
        });
        let Some((thread, bot, said, card)) = found else {
            return false;
        };
        if let Some(item) = card {
            self.desk_away_answer_acked(thread, &bot, item, refused);
            return true;
        }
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
                            // One heard lost before its device's answer to
                            // it came (sent again after a stop there) is
                            // taken already, and what was lost of it stays
                            // to be asked about.
                            for held in seat
                                .said
                                .iter_mut()
                                .filter(|held| held.id == said.id && !held.taken)
                            {
                                held.taken = true;
                                held.lost = None;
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
    ///
    /// A reply that ends no message (`id` is not that message's end) is what
    /// the seat's agent wrote by itself after its turn: it joins the thread
    /// as well, once, and ends no talk, as a guest's of this machine does.
    pub(super) fn desk_away_replied(
        &mut self,
        key: &str,
        id: &str,
        (seat, said): (&str, &str),
        reply: &bots::Reply,
    ) -> Result<(), String> {
        let agent = crate::desk::AdapterId::named(&reply.agent)
            .filter(|_| reply.valid())
            .ok_or("invalid_request")?;
        let (thread, bot) = self
            .desk_away_thread(key, seat)
            .ok_or(SEAT_UNKNOWN)
            .map_err(str::to_owned)?;
        let ends = id == bots::end_id(said);
        let said = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.away_seat(&bot))
            .and_then(|held| held.said.iter().find(|one| one.id == said))
            .filter(|_| ends)
            .cloned();
        if said.is_none() && ends {
            // Heard already, or stopped here while its device was away.
            return Ok(());
        }
        let name = said.as_ref().map_or(id, |said| said.id.as_str());
        let body = self
            .desk
            .threads
            .body_mut(thread)
            .ok_or("desk_thread_unavailable")?;
        let done = reply.state == bots::ReplyState::Done;
        // Its words stand here, and a stop came before the index said so.
        let heard = body.heard.iter().find(|heard| heard.said == name);
        let mut placed = heard.and_then(|heard| heard.item);
        let heard = heard.is_some();
        let mut carded = false;
        if !heard && (!reply.text.trim().is_empty() || !done) {
            let id = body.conversation.next_id();
            carded = body.conversation.carded();
            let (state, cut) = if done {
                (DeskReplyState::Done, None)
            } else {
                // A turn that failed says why in a line of its own.
                let worked = reply.worked_ms.unwrap_or_default();
                (
                    DeskReplyState::Stopped,
                    reply.reason.is_none().then_some(worked),
                )
            };
            // What its agent wrote by itself after its turn answers no one.
            let wake = said
                .as_ref()
                .is_none_or(|said| !body.operator_said(said.item));
            body.conversation
                .push(reply_of(id, &bot, agent, &reply.text, (state, cut), wake));
            placed = Some(id);
        } else if !heard {
            body.conversation.spend_no_result();
        }
        if !heard {
            body.hear(name, placed);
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
            seat.said.retain(|one| one.id != name);
            // It read its own reply: the next message starts after it.
            seat.read = seat.read.max(placed.unwrap_or_default());
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_replied",
            "thread": thread,
            "bot": bot,
            "message": name,
            "done": done,
        }));
        self.desk.threads.changed(thread);
        if let Some(said) = &said {
            self.desk_away_turn_ended(thread, &bot, said, placed, done);
        }
        if let Some(reply) = placed.filter(|_| carded) {
            self.desk_label_carded(thread, reply, true, crate::links::now_ms());
        }
        self.desk_label_turn(thread, false);
        self.desk_changed();
        Ok(())
    }

    /// Device `key` told what its hidden seat does now (`BotSeat` `id`): the
    /// cards and the question that are new stand in the thread, and one that
    /// is gone is over here too. A doing read after a later one of the same
    /// start changes nothing ([`AwaySeat::told`]).
    pub(super) fn desk_away_seat_told(
        &mut self,
        key: &str,
        id: &str,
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
        let order = bots::seat_now_order(seat, id);
        let asks = !now.cards.is_empty() || now.question.is_some();
        let words = self.desk.threads.body(thread).is_some();
        let held = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.away_seat_mut(&bot))
            .ok_or(SEAT_UNKNOWN)?;
        if let (Some((start, n)), Some((told, last))) = (order, held.told)
            && start == told
            && n <= last
        {
            return Ok(());
        }
        if asks && held.stop.is_some() {
            // The stop on its way there closes most of it: what still stands
            // once it is applied comes again.
            return Err(STOPPING.into());
        }
        let cards = asks || !held.cards.is_empty();
        if cards && !words {
            return Err("desk_thread_unavailable".into());
        }
        held.told = order;
        let was = (
            held.state,
            held.agent.clone(),
            held.model.clone(),
            held.effort.clone(),
        );
        held.state = Some(now.state);
        held.agent.clone_from(&now.agent);
        held.model.clone_from(&now.model);
        held.effort.clone_from(&now.effort);
        let same = was
            == (
                held.state,
                held.agent.clone(),
                held.model.clone(),
                held.effort.clone(),
            );
        if cards {
            self.desk_away_cards_over(thread, &bot, now);
            self.desk_away_cards_new(thread, &bot, now);
            self.desk.threads.changed(thread);
        } else if same {
            return Ok(());
        }
        self.desk.threads.line_changed(thread);
        self.desk_changed();
        Ok(())
    }

    /// Each card and question of bot `bot` in thread `thread` that `now` no
    /// longer names is over: settled there, or gone with its turn. One whose
    /// answer is on its way waits for what becomes of that.
    fn desk_away_cards_over(&mut self, thread: u64, bot: &str, now: &bots::SeatNow) {
        let Some(seat) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.away_seat_mut(bot))
        else {
            return;
        };
        let stands = |card: &AwayCard| {
            card.answer.is_some()
                || now.cards.iter().any(|one| one.id == card.id)
                || now.question.as_ref().is_some_and(|one| one.id == card.id)
        };
        let (kept, over) = std::mem::take(&mut seat.cards)
            .into_iter()
            .partition(stands);
        seat.cards = kept;
        for card in over {
            self.desk_away_card_closed(thread, card.item);
        }
    }

    /// Card or question `item` of thread `thread` is over with no answer.
    fn desk_away_card_closed(&mut self, thread: u64, item: u64) {
        if self.desk_away_card_waits(thread, item) {
            self.set_approval(thread, item, DeskApprovalState::Closed, None, None);
        }
        let asks = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.ask.as_ref());
        if asks.is_some_and(|ask| ask.item == item) {
            self.desk.threads.close_ask(thread);
        }
    }

    /// Whether approval `item` stands unanswered in thread `thread`.
    fn desk_away_card_waits(&self, thread: u64, item: u64) -> bool {
        self.desk.threads.body(thread).is_some_and(|body| {
            body.conversation.items.iter().any(|one| {
                matches!(one, DeskItem::Approval { id, state: DeskApprovalState::Waiting, .. }
                    if *id == item)
            })
        })
    }

    /// What `now` asks that thread `thread` does not hold yet stands in it as
    /// bot `bot`'s: its words on the way to it first, then its cards, with
    /// the agent's own options, and its question.
    fn desk_away_cards_new(&mut self, thread: u64, bot: &str, now: &bots::SeatNow) {
        // One answered here may still be named by a doing read late.
        let known = |runtime: &Self, id: &str| {
            let Some((line, body)) = runtime.desk.threads.parts(thread) else {
                return true;
            };
            line.away_seat(bot).is_none_or(|seat| {
                seat.cards.iter().any(|card| card.id == id)
                    || body.heard(&card_heard(&seat.seat, id))
            })
        };
        let cards: Vec<&bots::Card> = now
            .cards
            .iter()
            .filter(|card| !known(self, &card.id))
            .collect();
        let question = now
            .question
            .as_ref()
            .filter(|question| !known(self, &question.id));
        if cards.is_empty() && question.is_none() {
            return;
        }
        if let (Some(words), Some(agent)) = (
            &now.words,
            now.agent.as_deref().and_then(crate::desk::AdapterId::named),
        ) {
            self.desk_away_words(thread, bot, agent, words);
        }
        for card in cards {
            let Some(item) = self.desk_away_card_placed(thread, bot, card) else {
                continue;
            };
            self.desk_away_card_kept(thread, bot, &card.id, item);
        }
        if let Some(question) = question
            && !self.desk_away_guest_asked(thread, bot, question)
            && let Ok((item, _)) = self.desk_place_ask(
                thread,
                &question.text,
                &question.choices,
                None,
                None,
                super::ask::AskOf {
                    by: Some(bot.to_owned()),
                    no_result: question.no_result,
                    ..Default::default()
                },
            )
        {
            self.desk_away_card_kept(thread, bot, &question.id, item);
            // Asked once the talk's count was used up, it carries `3번 더`,
            // so the turn that asks is no conclusion (`desk_talk_kept_open`).
            if let Some(line) = self.desk.threads.line_mut(thread)
                && super::talk::more_stands(line)
                && let Some(said) = line
                    .away_seat_mut(bot)
                    .and_then(|seat| seat.said.iter_mut().find(|said| said.taken))
            {
                said.called = true;
            }
        }
    }

    fn desk_away_card_kept(&mut self, thread: u64, bot: &str, id: &str, item: u64) {
        if let Some(seat) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.away_seat_mut(bot))
        {
            seat.cards.push(AwayCard {
                id: id.to_owned(),
                item,
                since_ms: crate::links::now_ms(),
                answer: None,
            });
        }
        self.desk.threads.line_changed(thread);
    }

    /// `words` of bot `bot`'s turn under way stand in thread `thread` before
    /// what it asks; the same words before its next card stand once.
    fn desk_away_words(
        &mut self,
        thread: u64,
        bot: &str,
        agent: crate::desk::AdapterId,
        words: &str,
    ) {
        let asked_by = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.away_seat(bot)?.said.first())
            .map(|said| said.item);
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return;
        };
        let said = body
            .conversation
            .items
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::Reply {
                    bot: Some(by),
                    text,
                    ..
                } if by == bot => Some(text.as_str()),
                _ => None,
            });
        if words.trim().is_empty() || said == Some(words) {
            return;
        }
        let wake = asked_by.is_none_or(|item| !body.operator_said(item));
        let id = body.conversation.next_id();
        let ended = (DeskReplyState::Done, None);
        body.conversation
            .push(reply_of(id, bot, agent, words, ended, wake));
    }

    /// Card `card` of bot `bot` as an item of thread `thread`. One a stop
    /// left in the words alone, before the index said so, is that card.
    fn desk_away_card_placed(&mut self, thread: u64, bot: &str, card: &bots::Card) -> Option<u64> {
        let options: Vec<DeskOption> = card
            .options
            .iter()
            .map(|option| DeskOption {
                id: option.id.clone(),
                kind: match option.kind {
                    bots::ChoiceKind::AllowOnce => ChoiceKind::AllowOnce,
                    bots::ChoiceKind::AllowAlways => ChoiceKind::AllowAlways,
                    bots::ChoiceKind::RejectOnce => ChoiceKind::RejectOnce,
                    bots::ChoiceKind::RejectAlways => ChoiceKind::RejectAlways,
                    bots::ChoiceKind::Other => ChoiceKind::Other,
                },
                name: option.name.clone(),
            })
            .collect();
        let (line, body) = self.desk.threads.parts_mut(thread)?;
        let stands = line.away_seat(bot)?;
        let left = body.conversation.items.iter().find_map(|item| match item {
            DeskItem::Approval {
                id,
                bot: Some(by),
                state: DeskApprovalState::Waiting,
                command,
                options: offered,
                ..
            } if by == bot
                && *command == card.command
                && *offered == options
                && !stands.cards.iter().any(|kept| kept.item == *id) =>
            {
                Some(*id)
            }
            _ => None,
        });
        if left.is_some() {
            return left;
        }
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Approval {
            id,
            card: match card.kind {
                bots::CardKind::Command => DeskCardKind::Command,
                bots::CardKind::Edit => DeskCardKind::Edit,
                bots::CardKind::Read => DeskCardKind::Read,
                bots::CardKind::Other => DeskCardKind::Other,
            },
            command: card.command.clone(),
            folder: card.folder.clone(),
            reason: card.reason.clone(),
            options,
            state: DeskApprovalState::Waiting,
            chosen: None,
            answer: None,
            refusal: None,
            runs: card.runs.clone(),
            plan_runs: card.plan_runs.clone(),
            bot: Some(bot.to_owned()),
        });
        Some(id)
    }

    /// The person's answer to a card of a bot of another device in thread
    /// `thread`: read here as a press on this machine's card is, and sent to
    /// the device that holds the agent, which checks and applies it. Refused
    /// while that device is away.
    pub(super) fn desk_away_answer(
        &mut self,
        thread: u64,
        payload: super::ApprovalPayload,
    ) -> Result<(), &'static str> {
        let (line, body) = self.desk.threads.parts(thread).ok_or("approval_unknown")?;
        let (bot, seat, card) = line
            .away
            .iter()
            .find_map(|bot| {
                let seat = bot.seat.as_ref()?;
                let card = seat
                    .cards
                    .iter()
                    .find(|card| card.item == payload.id && card.answer.is_none())?;
                Some((bot.id.clone(), seat, card))
            })
            .ok_or("approval_unknown")?;
        let Some(DeskItem::Approval {
            state: DeskApprovalState::Waiting,
            options,
            ..
        }) = body
            .conversation
            .items
            .iter()
            .find(|item| item.id() == payload.id)
        else {
            return Err("approval_unknown");
        };
        self.desk_away_reach(&bot, Some(&seat.key))
            .map_err(unreachable_code)?;
        let press = super::Press::read(options, &payload)?;
        let message = seat.answer_id(card.item);
        let answer = bots::Answer {
            to: card.id.clone(),
            option: payload.option.clone(),
            text: press.text.clone(),
        };
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_answered",
            "thread": thread,
            "bot": bot,
            "message": message,
        }));
        self.desk_away_answering(thread, payload.id, message, answer);
        let state = press.state();
        self.set_approval(thread, payload.id, state, press.option, press.text);
        self.desk.threads.changed(thread);
        self.desk_peers_wake();
        Ok(())
    }

    /// Answer `answer` to the card that is item `item` of thread `thread`
    /// waits to go to its seat, as message `id`.
    fn desk_away_answering(&mut self, thread: u64, item: u64, id: String, answer: bots::Answer) {
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return;
        };
        for card in line
            .away
            .iter_mut()
            .filter_map(|bot| bot.seat.as_mut())
            .flat_map(|seat| &mut seat.cards)
            .filter(|card| card.item == item)
        {
            card.answer = Some((id.clone(), answer.clone()));
        }
        self.desk.threads.line_changed(thread);
    }

    /// Question `ask` of thread `thread` waits here no more: the person
    /// answered it (`answer`, the choice pressed and their words), or it gave
    /// way. The seat of the bot of another device that asked is told, so it
    /// waits there no more either; their words go to the bot as a message of
    /// their own.
    pub(super) fn desk_away_ask_left(
        &mut self,
        thread: u64,
        ask: &ThreadAsk,
        answer: Option<(Option<u32>, &str)>,
    ) {
        let left = self.desk.threads.line_mut(thread).is_some_and(|line| {
            line.away
                .iter_mut()
                .filter_map(|bot| bot.seat.as_mut())
                .any(|seat| seat.question_left(ask.item, answer))
        });
        if left {
            self.desk.threads.line_changed(thread);
            self.desk_peers_wake();
        }
    }

    /// The seat of bot `bot` has the answer to item `item` of thread
    /// `thread`, or did not take it: a card settled there before it closes
    /// here, and one whose answer could not be read there stands again.
    fn desk_away_answer_acked(&mut self, thread: u64, bot: &str, item: u64, refused: Option<&str>) {
        let over = refused.is_none_or(|code| code == super::asked::NOT_WAITING);
        let approval = self.desk.threads.body(thread).is_some_and(|body| {
            body.conversation
                .items
                .iter()
                .any(|one| one.id() == item && matches!(one, DeskItem::Approval { .. }))
        });
        let mut pressed = None;
        if let Some((line, body)) = self.desk.threads.parts_mut(thread)
            && let Some(seat) = line.away_seat_mut(bot)
        {
            if over || !approval {
                if let Some(at) = seat.cards.iter().position(|card| card.item == item) {
                    let card = seat.cards.remove(at);
                    body.hear(&card_heard(&seat.seat, &card.id), Some(item));
                    pressed = card.answer.filter(|_| refused.is_none());
                }
            } else {
                for card in seat.cards.iter_mut().filter(|card| card.item == item) {
                    card.answer = None;
                }
            }
        }
        if refused.is_some() && approval {
            let state = if over {
                DeskApprovalState::Closed
            } else {
                DeskApprovalState::Waiting
            };
            self.set_approval(thread, item, state, None, None);
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.away_answer_refused",
                "thread": thread,
                "bot": bot,
                "item": item,
                "code": refused,
            }));
        }
        if let Some((_, answer)) = pressed {
            self.desk_away_pressed(thread, item, answer);
        }
        self.desk.threads.changed(thread);
        self.desk_changed();
    }

    /// The device of approval `item` of thread `thread` took the press
    /// `answer`. The words say so since the press, unless a stop came after
    /// the line that kept it and before them.
    fn desk_away_pressed(&mut self, thread: u64, item: u64, answer: bots::Answer) {
        let options = self.desk.threads.body(thread).and_then(|body| {
            body.conversation.items.iter().find_map(|one| match one {
                DeskItem::Approval {
                    id,
                    state: DeskApprovalState::Waiting,
                    options,
                    ..
                } if *id == item => Some(options.clone()),
                _ => None,
            })
        });
        let payload = super::ApprovalPayload {
            thread: Some(thread),
            id: item,
            option: answer.option,
            text: answer.text,
        };
        if let Some(press) = options.and_then(|options| super::Press::read(&options, &payload).ok())
        {
            self.set_approval(thread, item, press.state(), press.option, press.text);
        }
    }

    /// The first approval of a bot of another device that stands unanswered
    /// in thread `line`: the bot, and the card for its 내 차례 line.
    pub(super) fn desk_away_approval(
        &self,
        line: &ThreadLine,
    ) -> Option<(String, u64, u64, DeskCardKind)> {
        let body = self.desk.threads.body(line.number)?;
        line.away.iter().find_map(|bot| {
            bot.seat.as_ref()?.cards.iter().find_map(|held| {
                body.conversation.items.iter().find_map(|item| match item {
                    DeskItem::Approval {
                        id,
                        card,
                        state: DeskApprovalState::Waiting,
                        ..
                    } if *id == held.item => {
                        Some((bot.id.clone(), held.item, held.since_ms, *card))
                    }
                    _ => None,
                })
            })
        })
    }

    /// The work message `said` asked of a hidden seat on device `key` went
    /// with a stop of that device (`BotLost` `id`): the person is asked once
    /// whether the bot goes on with it ([`Self::desk_away_ask_lost`]). Under
    /// the id of that message's end it is the turn that answered it, and
    /// nothing where it ended or was stopped here since; under another it is
    /// what that turn, whose reply stands here, had left running.
    pub(super) fn desk_away_lost(
        &mut self,
        key: &str,
        id: &str,
        (seat, said): (&str, &str),
    ) -> Result<(), String> {
        let (thread, bot) = self
            .desk_away_thread(key, seat)
            .ok_or(SEAT_UNKNOWN)
            .map_err(str::to_owned)?;
        let lost = Some(DeskLostWork {
            at_unix_ms: crate::links::now_ms(),
        });
        let (line, body) = self
            .desk
            .threads
            .parts_mut(thread)
            .ok_or("desk_thread_unavailable")?;
        // Kept on the line alone, so a stop between the thread's two files
        // cannot leave it heard with nothing to ask; the words say what the
        // person decided on since.
        if body.heard(id) {
            return Ok(());
        }
        let held = line.away_seat_mut(&bot).ok_or(SEAT_UNKNOWN)?;
        if held.stop.is_some() {
            // The person stopped it already, and asks for no more of it.
            held.said.retain(|one| one.id != said);
            self.desk.threads.changed(thread);
            self.desk_changed();
            return Ok(());
        }
        if id == bots::end_id(said) {
            let Some(open) = held
                .said
                .iter_mut()
                .find(|one| one.id == said && one.lost.is_none())
            else {
                return Ok(());
            };
            open.taken = true;
            open.lost = lost;
        } else if held.said.iter().any(AwaySaid::left_running) {
            // A seat leaves work running once at a time, and is asked about
            // once.
            return Ok(());
        } else {
            held.said.push(AwaySaid {
                id: id.to_owned(),
                item: crate::desk::thread_store::away::LEFT_RUNNING,
                since: held.read,
                taken: true,
                called: true,
                lost,
            });
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_lost",
            "thread": thread,
            "bot": bot,
            "message": said,
        }));
        self.desk.threads.line_changed(thread);
        self.desk_changed();
        Ok(())
    }

    /// Asks the person about each work that went with a stop of its device,
    /// one a thread at a time: a thread holds one question, so another that
    /// waits there is answered first. Whether any was asked.
    pub(super) fn desk_away_ask_lost(&mut self) -> bool {
        let due: Vec<(u64, String, DeskLostWork)> = self
            .desk
            .threads
            .lines()
            .filter(|line| asks_room(line) && self.desk.threads.body(line.number).is_some())
            .filter_map(|line| {
                line.away.iter().find_map(|bot| {
                    let gone = bot.seat.as_ref()?.said.iter().find(|said| said.gone())?;
                    Some((line.number, bot.id.clone(), gone.lost?))
                })
            })
            .collect();
        let mut asked = false;
        for (thread, bot, lost) in due {
            let line = self.desk.threads.line(thread);
            if line.is_none_or(|line| !asks_room(line)) {
                continue;
            }
            let name = self.desk_talk_name(line, &bot);
            let (question, choices) = lost_words(self.interface_language(), &name);
            asked |= self
                .desk_place_ask(
                    thread,
                    &question,
                    &choices,
                    None,
                    None,
                    super::ask::AskOf {
                        by: Some(bot),
                        lost: Some(lost),
                        ..Default::default()
                    },
                )
                .is_ok();
        }
        asked
    }

    /// The person answered, as item `item` of thread `thread`, Hide's
    /// question about work of bot `bot` that went: `choice` 0 hands the same
    /// message again, saying what became of it, so a call keeps its place in
    /// its talk; 1 leaves it; and words of their own go in its place.
    pub(super) fn desk_away_lost_answered(
        &mut self,
        thread: u64,
        bot: &str,
        item: u64,
        choice: Option<u32>,
    ) -> Result<(), &'static str> {
        let (line, body) = self
            .desk
            .threads
            .parts_mut(thread)
            .ok_or("thread_not_found")?;
        let seat = line.away_seat_mut(bot).ok_or("thread_not_found")?;
        let gone = seat
            .said
            .iter()
            .position(AwaySaid::gone)
            .map(|at| seat.said.remove(at));
        if let Some(gone) = gone.as_ref().filter(|gone| gone.left_running()) {
            body.hear(&gone.id, Some(item));
        }
        self.desk.threads.changed(thread);
        match (choice, gone) {
            (Some(0), Some(gone)) => self.desk_away_send(
                thread,
                bot,
                AwaySaid {
                    // No message to hand again: the answer itself goes.
                    item: if gone.left_running() { item } else { gone.item },
                    taken: false,
                    ..gone
                },
            ),
            (Some(_), _) => Ok(()),
            (None, _) => self.desk_away_hand(thread, bot, item),
        }
    }

    /// ■ on thread `thread`, for the bots of other devices at work in it:
    /// each is told to stop, and its reply says so once it did. What had not
    /// gone yet goes no more, and what one asks waits no more. One whose
    /// device is away ends here at once, and is told once it is back. Whether
    /// one was at work.
    pub(super) fn desk_away_stop(&mut self, thread: u64) -> bool {
        let Some(line) = self.desk.threads.line(thread) else {
            return false;
        };
        let works: Vec<(String, bool)> = line
            .away
            .iter()
            .filter_map(|bot| {
                let seat = bot.seat.as_ref()?;
                (seat.works() || seat.runs()).then(|| {
                    let reach = self.desk_away_reach(&bot.id, Some(&seat.key));
                    (
                        bot.id.clone(),
                        reach.err() == Some(DeskBotUnreachable::NotConnected),
                    )
                })
            })
            .collect();
        for (bot, away) in &works {
            self.desk_away_approvals_closed(thread, bot, *away);
            let Some(seat) = self
                .desk
                .threads
                .line_mut(thread)
                .and_then(|line| line.away_seat_mut(bot))
            else {
                continue;
            };
            // What never went is handed with its next message.
            for said in seat.said.iter().filter(|said| !said.taken) {
                seat.read = seat.read.min(said.since);
            }
            let worked = seat.said.iter().any(|said| said.taken && !said.gone());
            seat.said
                .retain(|said| said.taken && (!away || said.gone()));
            // Told even when nothing it took stands here: one sent whose
            // answer is still on its way is at work there.
            if seat.stop.is_none() {
                seat.stop = Some(format!("{}/stop/{}", seat.seat, crate::links::now_ms()));
            }
            if *away {
                seat.state = None;
            }
            let agent = seat
                .agent
                .as_deref()
                .and_then(crate::desk::AdapterId::named)
                .filter(|_| *away && worked);
            if let Some(agent) = agent
                && let Some(body) = self.desk.threads.body_mut(thread)
            {
                let id = body.conversation.next_id();
                body.conversation.push(reply_of(
                    id,
                    bot,
                    agent,
                    "",
                    (DeskReplyState::Stopped, Some(0)),
                    false,
                ));
                self.desk.threads.changed(thread);
            }
        }
        if !works.is_empty() {
            self.desk.threads.line_changed(thread);
            self.desk_peers_wake();
        }
        !works.is_empty()
    }

    /// Hide Bot is off here: no bot of another device goes on for a thread
    /// of this machine.
    pub(super) fn desk_away_off(&mut self) {
        let threads: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| !line.away.is_empty())
            .map(|line| line.number)
            .collect();
        for thread in threads {
            self.desk_away_stop(thread);
        }
    }

    /// The approvals of bot `bot` that stand in thread `thread` close;
    /// `gone`, and nothing the seat tells later speaks of them.
    fn desk_away_approvals_closed(&mut self, thread: u64, bot: &str, gone: bool) {
        let items: Vec<u64> = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.away_seat(bot))
            .into_iter()
            .flat_map(|seat| &seat.cards)
            .map(|card| card.item)
            .filter(|item| self.desk_away_card_waits(thread, *item))
            .collect();
        for item in &items {
            self.set_approval(thread, *item, DeskApprovalState::Closed, None, None);
        }
        if gone
            && let Some(seat) = self
                .desk
                .threads
                .line_mut(thread)
                .and_then(|line| line.away_seat_mut(bot))
        {
            seat.cards.retain(|card| !items.contains(&card.item));
        }
    }

    /// Why no answer of bot `bot` of thread `line` can come any more, and
    /// whether it leaves the thread for good: this machine opens its device
    /// no more, or it was deleted there. One whose device paused this
    /// machine, or is paused here, stays for when that ends. None before the
    /// daemon told the paired devices.
    fn desk_away_end(&self, bot: &AwayBot) -> Option<(&'static str, bool)> {
        let seat = bot.seat.as_ref().filter(|_| self.core_machines_known())?;
        let Ok(machine) = self.peer_keyed(&seat.key) else {
            // It was paired when the bot joined.
            return Some((crate::access::MACHINE_NOT_PERMITTED, true));
        };
        match machine.opens {
            Some(PeerOpens::Confirming) => None,
            Some(PeerOpens::Active) => {
                // An empty list says Hide Bot is off there.
                let told = self.desk_peer_bots(machine);
                let there = away_parts(&bot.id).map(|(_, bot)| bot);
                (!told.is_empty() && !told.iter().any(|told| Some(&*told.id) == there))
                    .then_some(("desk_bot_unknown", true))
            }
            Some(PeerOpens::Paused | PeerOpens::PausedThere) => {
                Some((crate::access::MACHINE_NOT_PERMITTED, false))
            }
            Some(PeerOpens::Removing | PeerOpens::Unpaired) | None => {
                Some((crate::access::MACHINE_NOT_PERMITTED, true))
            }
        }
    }

    /// Whether a bot of another device leaves thread `line`, which says so in
    /// its words once they are read in.
    pub(super) fn desk_away_leaves(&self, line: &ThreadLine) -> bool {
        line.away
            .iter()
            .any(|bot| self.desk_away_end(bot).is_some_and(|(_, leaves)| leaves))
    }

    /// Ends what the bots of other devices do in the threads here where no
    /// answer can come any more ([`Self::desk_away_end`]): each open message
    /// is refused with why, its cards and questions close, and the work there
    /// is told to stop where a device can still hear it. A bot that leaves
    /// goes with a line that says so, its thread and what it wrote staying.
    /// Whether any did.
    pub(super) fn desk_away_over(&mut self) -> bool {
        let mut over: Vec<(u64, String, &'static str, bool)> = Vec::new();
        let mut unread = false;
        for line in self.desk.threads.lines() {
            for bot in &line.away {
                let (Some(seat), Some((code, leaves))) = (&bot.seat, self.desk_away_end(bot))
                else {
                    continue;
                };
                let open = seat.works()
                    || seat.runs()
                    || seat.behind()
                    || !seat.said.is_empty()
                    || !seat.cards.is_empty();
                if leaves && self.desk.threads.body(line.number).is_none() {
                    unread = true;
                } else if leaves || open {
                    over.push((line.number, bot.id.clone(), code, leaves));
                }
            }
        }
        if unread {
            self.desk_load_owed_bodies();
        }
        for (thread, bot, code, leaves) in &over {
            self.desk_away_ended(*thread, bot, code, *leaves);
        }
        !over.is_empty()
    }

    fn desk_away_ended(&mut self, thread: u64, bot: &str, code: &str, leaves: bool) {
        self.desk_away_approvals_closed(thread, bot, true);
        let asks = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.ask.as_ref())
            .filter(|ask| ask.by.as_deref() == Some(bot))
            .cloned();
        if let Some(ask) = asks {
            self.desk_away_card_closed(thread, ask.item);
            self.desk_away_ask_left(thread, &ask, None);
        }
        let Some(seat) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.away_seat_mut(bot))
        else {
            return;
        };
        if seat.stop.is_none() && (seat.works() || seat.runs() || seat.behind()) {
            seat.stop = Some(format!("{}/stop/{}", seat.seat, crate::links::now_ms()));
        }
        seat.state = None;
        let open: Vec<AwaySaid> = seat
            .said
            .iter()
            .filter(|said| !said.gone())
            .cloned()
            .collect();
        seat.said.clear();
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.away_over",
            "thread": thread,
            "bot": bot,
            "code": code,
            "messages": open.len(),
            "leaves": leaves,
        }));
        self.desk.threads.line_changed(thread);
        for said in open {
            self.desk_away_refused(thread, bot, &said, code);
        }
        if leaves {
            self.desk_talk_left(thread, bot);
        }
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
            let approval = self
                .desk_away_approval(line)
                .is_some_and(|(asker, ..)| asker == bot.id);
            let asks = approval
                || line
                    .open_ask()
                    .is_some_and(|ask| ask.by.as_deref() == Some(bot.id.as_str()));
            // Its question outlives the turn that asked it, which is over
            // once no message is under way there; an approval holds a turn.
            let runs = match seat.state {
                Some(bots::SeatState::Asking) if !approval => seat.works(),
                _ => seat.runs(),
            };
            let state = if asks {
                DeskThreadState::Asking
            } else if runs {
                DeskThreadState::Thinking
            } else if seat.works() {
                DeskThreadState::Waiting
            } else if seat.behind() {
                DeskThreadState::Working
            } else {
                DeskThreadState::Done
            };
            facts.turn |= runs;
            facts.guest_waits |= state == DeskThreadState::Waiting;
            facts.behind |= state == DeskThreadState::Working;
            facts.guest_work |= !seat.said.is_empty() || seat.runs() || !seat.cards.is_empty();
            if line.lead.as_deref() == Some(bot.id.as_str()) {
                facts.bots.lead = Some(state);
            } else {
                facts.bots.of_guest(line, &bot.id, state);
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

/// What card `id` of seat `seat` is heard by once it was answered
/// ([`crate::desk::thread_store::ThreadBody::hear`]).
fn card_heard(seat: &str, id: &str) -> String {
    format!("{seat}/card/{id}")
}

/// Whether thread `line` has room for Hide's question about lost work: it
/// holds one question, and one the person put away is not waited for, but for
/// that question itself.
pub(super) fn asks_room(line: &ThreadLine) -> bool {
    line.open_ask().is_none() && line.ask.as_ref().is_none_or(|ask| ask.lost.is_none())
}

/// What bot `bot` of another device wrote, as item `id` of the thread it
/// takes part in: its words alone, the steps of its turn staying where they
/// ran. `cut` is how long a turn that was stopped had worked, and `wake`
/// whether it answers no message of the operator's.
pub(super) fn reply_of(
    id: u64,
    bot: &str,
    agent: crate::desk::AdapterId,
    text: &str,
    (state, cut): (DeskReplyState, Option<u64>),
    wake: bool,
) -> DeskItem {
    DeskItem::Reply {
        id,
        agent,
        text: text.to_owned(),
        at_ms: crate::links::now_ms(),
        state,
        bot: Some(bot.to_owned()),
        wake,
        thought_ms: None,
        end: cut.map(|worked_ms| crate::model::DeskReplyEnd {
            reason: crate::model::SessionEnd::Interrupted,
            worked_ms,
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
        told_threads: Vec::new(),
        changed_automations: Vec::new(),
    }
}

/// Hide's question about work of bot `name` that went with a stop of its
/// device or was cut by an end of this Hide, and its two answers, in the core's interface language: a screen
/// that knows it words its own.
pub(super) fn lost_words(
    language: crate::model::InterfaceLanguage,
    name: &str,
) -> (String, [String; 2]) {
    use crate::model::InterfaceLanguage::{English, Japanese, Korean, SimplifiedChinese};
    let (question, go, stop) = match language {
        English => (
            format!(
                "{name} was cut off in the middle of its work. Ask it to see how far it got and go on?"
            ),
            "Go on",
            "Stop here",
        ),
        Korean => (
            format!(
                "{name}: 하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?"
            ),
            "이어서 시키기",
            "그만하기",
        ),
        Japanese => (
            format!("{name}: 作業が途中で止まりました。どこまで進んだか確認して続けさせますか？"),
            "続けさせる",
            "ここでやめる",
        ),
        SimplifiedChinese => (
            format!("{name}：工作中途停止了。要让它看看做到哪里，然后继续吗？"),
            "继续",
            "到此为止",
        ),
    };
    (question, [go.to_owned(), stop.to_owned()])
}

#[cfg(test)]
mod tests;
