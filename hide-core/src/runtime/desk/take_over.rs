//! The runtime's side of taking over a bot at work that an earlier Hide left
//! in its room (docs/adr/0073, The takeover).
//!
//! The seat holds the thread and its turn from the start, so nothing reads
//! the thread as cut or at rest. Its runner reads what was said before, in
//! order, and tells it by the reports of a live turn ([`super::seat`]), so the
//! reply is built again by the one path that builds it. While it does
//! ([`TakingOver`]) nothing is sent, answered or started for the seat; what
//! was left open goes on once it is done ([`Heard::All`]).
//!
//! The room decides what the agent got and what was answered; the thread's
//! mark decides that the turn goes on; the thread's words and the turn's
//! record in them ([`TurnKept`]) hold what only Hide knew.

use std::collections::VecDeque;

use hide_desk::session::Choices;
use serde_json::Value;

use super::seat::{Began, SeatOrder, TakeOver};
use super::{Approval, Order, Refusal, SeatReport, Turn, TurnItem, TurnKept, talk};
use crate::desk::left_rooms::{LeftRooms, RoomNote};
use crate::model::{DeskApprovalState, DeskHostState, DeskItem, DeskReplyState};
use crate::runtime::Runtime;

/// What the runner of a seat being taken over heard in its room beside the
/// turn's own words and calls.
pub(super) enum Heard {
    /// The front of the turn is not kept any more: its reply begins in the
    /// middle.
    Missed,
    /// Hide had stopped the turn.
    Stopped,
    /// Hide had answered the agent's request.
    Answered { rpc_id: Value, outcome: Value },
    /// Hide had given the turn a waiting message.
    Steered { message: u64 },
    /// Everything said before is read, and the agent is heard from here on.
    All,
    /// The turn cannot go on. Its agent never got what began it, or it may
    /// have (`got`) and the room is gone.
    Lost { got: bool },
}

/// A seat whose runner reads what was said before (`Seat::taking_over`).
#[derive(Default)]
pub(super) struct TakingOver {
    /// The items to stand in the reply again, where they stood.
    items: VecDeque<TurnItem>,
    /// The agent's requests no card of the thread stands for yet.
    asked: Vec<SeatReport>,
    /// The room holds a stop of the turn.
    stopped: bool,
    /// The front of the turn is gone.
    missed: bool,
}

impl Runtime {
    /// Seats each bot whose room this Hide took over with its turn and has its
    /// runner read its room.
    pub(super) fn desk_take_over(&mut self) {
        // One at a time, since the words of the ones to come are kept for as
        // long as they stand here ([`Self::desk_left_at_work`]).
        while let Some(taken) = self.desk.taken.0.pop() {
            let Some((seat, tag, since_ms, prompt)) = self.desk_seat_taken(&taken.note) else {
                crate::diagnostic!(serde_json::json!({
                    "component": "desk",
                    "kind": "desk.room_unseated",
                    "thread": taken.note.thread,
                    "room": taken.joined.record.room,
                }));
                continue;
            };
            let note = &taken.note;
            let opened = SeatReport::Opened {
                tag,
                adapter: note.adapter,
                session_id: note.session.clone().unwrap_or_default(),
                resume_failed: false,
                choices: Choices::default(),
                steers: note.steers,
                grant: note.grant,
            };
            if note.session.is_some() {
                self.desk_apply_seat_report(seat, opened);
            }
            // Until the next process opens in the seat.
            let held = self.desk.seats.opened(seat);
            held.reopens = note.loads;
            held.left = true;
            let node = self.own_node();
            self.order(Order::Seat(
                seat,
                SeatOrder::TakeOver(Box::new(TakeOver {
                    tag,
                    prompt,
                    since_ms,
                    taken,
                    node,
                    ends: 0,
                })),
            ));
        }
    }

    /// Gives each agent whose room this Hide took over its identity again. It
    /// is done before hided answers anyone, so a `hide` command of such an
    /// agent finds either no Hide or its own seat.
    pub(super) fn desk_identities_again(&mut self, platform: &dyn crate::desk::DeskPlatform) {
        for taken in &mut self.desk.taken.0 {
            let (note, joined) = (&taken.note, &taken.joined);
            let given =
                platform.issue_again(note.grant, &note.nonce, joined.pid(), joined.started());
            match given {
                Ok(credential) => taken.credential = Some(credential),
                // Its agent works on, and its `hide` is refused as an ended
                // seat's is.
                Err(error) => crate::diagnostic!(serde_json::json!({
                    "component": "desk",
                    "kind": "desk.identity_not_given_again",
                    "thread": note.thread,
                    "grant": note.grant,
                    "error": error,
                })),
            }
        }
    }

    /// Whether thread `number`, or its guest, is of a room this Hide holds and
    /// has not seated yet: a start puts its screens together before that, and
    /// lets go of the words of a thread nobody works in.
    pub(super) fn desk_left_at_work(&self, number: u64) -> bool {
        let threads = &self.desk.threads;
        let left = self.desk.taken.0.iter();
        left.filter_map(|taken| taken.note.thread).any(|thread| {
            let host = threads.line(thread).and_then(|line| line.host_here());
            thread == number || host == Some(number)
        })
    }

    /// Gives the thread `note` names a seat with its turn as it was marked and
    /// kept; the seat, the turn's tag, when it started and how it began. One
    /// whose bot runs on work a finished turn left has no turn.
    fn desk_seat_taken(&mut self, note: &RoomNote) -> Option<(usize, u64, u64, Began)> {
        let thread = note.thread?;
        let (line, body) = self.desk.threads.parts(thread)?;
        let Some(mark) = line.turn else {
            let tag = self.desk_next_tag();
            let seat = self.desk_seat_left(note, thread);
            self.desk.seats.opened(seat).opening = Some(tag);
            let began = Began::Before(note.over.unwrap_or(u64::MAX));
            return Some((seat, tag, crate::links::now_ms(), began));
        };
        if mark.cut.is_some() {
            return None;
        }
        let kept = body.kept_of(&mark).cloned().unwrap_or(TurnKept {
            at_ms: mark.at_ms,
            ..TurnKept::default()
        });
        // The empty reply that holds the turn's place in the conversation.
        let anchor = body
            .conversation
            .items
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::Reply {
                    id,
                    text,
                    lines,
                    end: None,
                    bot: None,
                    state: DeskReplyState::Stopped,
                    ..
                } if *id >= mark.from && text.is_empty() && lines.is_empty() => Some(*id),
                _ => None,
            });
        let began = kept.message.as_ref().zip(mark.message);
        let hotkey = kept.message.as_ref().and_then(|one| one.hotkey.clone());
        let turn = Turn {
            anchor,
            tag: self.desk_next_tag(),
            thread,
            agent: note.adapter,
            message: mark.message,
            answer: hide_desk::Answer::default(),
            cut: false,
            started_at_ms: mark.at_ms,
            sent_at_ms: began.map_or(mark.at_ms, |(message, _)| message.at_ms.min(mark.at_ms)),
            first_text_at_ms: None,
            lines: Default::default(),
            now: None,
            waited: Vec::new(),
            kind: match kept.command {
                true => hide_desk::commands::Kind::Command,
                false => hide_desk::commands::Kind::Message,
            },
            stopped_first: false,
            prompted: mark.prompted,
            stopping: false,
            delivered: Vec::new(),
            own: mark.own.is_some(),
            talking: began.and_then(|(message, id)| talk::Talking::of(message, id)),
            kept,
        };
        let (tag, read) = (turn.tag, turn.kept.read.clone());
        let seat = self.desk_seat_left(note, thread);
        let held = self.desk.seats.opened(seat);
        held.taking_over = Some(TakingOver {
            items: turn.kept.items.iter().copied().collect(),
            ..TakingOver::default()
        });
        held.turn = Some(turn);
        self.desk_cards_left(seat);
        self.desk_fold_told(thread, &read);
        if let Some(ask) = hotkey {
            self.desk_hotkey_started(thread, ask);
        }
        let began = match mark.own {
            Some(line) => Began::Own(line),
            None => Began::Prompt(mark.at_ms),
        };
        Some((seat, tag, mark.at_ms, began))
    }

    /// A seat for thread `thread` that holds the process of `note`'s room,
    /// whose lines are to be read.
    fn desk_seat_left(&mut self, note: &RoomNote, thread: u64) -> usize {
        let seat = self.desk.seats.empty();
        let held = self.desk.seats.opened(seat);
        held.thread = Some(thread);
        held.profile = (!note.profile.is_default()).then(|| note.profile.0.clone());
        held.grant = Some(note.grant);
        held.host.state = Some(DeskHostState::Starting);
        held.running = note.running.clone();
        held.taking_over = Some(TakingOver::default());
        seat
    }

    /// Has `seat` hold the cards of its turn that stood waiting as the Hide
    /// before ended, so none is missing from what waits for the person, or
    /// closed on the device that asked, while its room is read. The room says
    /// whether one was answered.
    fn desk_cards_left(&mut self, seat: usize) {
        let held = self.desk.seats.get(seat);
        let Some((thread, turn)) = held.and_then(|held| held.thread.zip(held.turn.as_ref())) else {
            return;
        };
        let shown = self.desk.threads.body(self.desk_card_thread(thread));
        let items = shown.map_or(&[][..], |body| body.conversation.items.as_slice());
        let left = turn.kept.cards.iter().filter_map(|kept| {
            let item = items.iter().rev().find(|item| item.id() == kept.item)?;
            let DeskItem::Approval {
                card,
                command,
                options,
                state: DeskApprovalState::Waiting,
                ..
            } = item
            else {
                return None;
            };
            Some(Approval {
                item: kept.item,
                since_ms: kept.since_ms,
                card: *card,
                rpc_id: kept.request.clone(),
                options: options.clone(),
                command: command.clone(),
                kind: super::permission_kind(*card),
            })
        });
        let left = left.collect();
        if let Some(held) = self.desk.seats.get_mut(seat) {
            held.approvals = left;
        }
    }

    /// Whether the runner of `seat` still reads what was said before.
    pub(super) fn desk_taking_over(&self, seat: usize) -> bool {
        let held = self.desk.seats.get(seat);
        held.is_some_and(|held| held.taking_over.is_some())
    }

    /// The prompt of the turn being taken over was found in its room: what
    /// was read ahead of it, with its front gone, is an earlier turn's.
    pub(super) fn desk_turn_found(&mut self, seat: usize) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        if let (Some(taking), Some(turn)) = (&mut held.taking_over, &mut held.turn) {
            taking.items = turn.kept.items.iter().copied().collect();
            taking.missed = false;
            taking.stopped = false;
            taking.asked.clear();
            held.refusal = None;
            held.handing = None;
            turn.answer = hide_desk::Answer::default();
            turn.lines = Default::default();
            turn.first_text_at_ms = None;
            turn.delivered.clear();
            turn.cut = false;
        }
        self.desk_cards_left(seat);
    }

    /// Stands each item of the conversation that came by now in the reply of
    /// `seat`'s turn again; with `all`, every one left.
    pub(super) fn desk_items_again(&mut self, seat: usize, all: bool) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let (Some(taking), Some(turn)) = (&mut held.taking_over, &mut held.turn) else {
            return;
        };
        while let Some(item) = taking.items.front() {
            let reached = turn.answer.settled() >= item.words && turn.lines.placed() >= item.lines;
            if !reached && !all {
                break;
            }
            turn.lines.item(turn.answer.settled(), item.id);
            taking.items.pop_front();
        }
    }

    /// A request the agent made before this Hide came: the pressed card it
    /// stands on is found again beside those that waited, and one with none
    /// waits for the room to say whether it was answered.
    pub(super) fn desk_asked_before(&mut self, seat: usize, report: SeatReport) {
        let SeatReport::Permission {
            rpc_id,
            options,
            card,
            ..
        } = &report
        else {
            return;
        };
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        if held.approvals.iter().any(|one| one.rpc_id == *rpc_id) {
            return;
        }
        let known = held
            .turn
            .as_ref()
            .and_then(|turn| turn.kept.cards.iter().find(|one| one.request == *rpc_id));
        match known {
            Some(known) => held.approvals.push(Approval {
                item: known.item,
                since_ms: known.since_ms,
                card: super::card_kind(card.kind),
                rpc_id: rpc_id.clone(),
                options: options.clone(),
                command: card.command.clone(),
                kind: card.kind,
            }),
            None => {
                if let Some(taking) = &mut held.taking_over {
                    taking.asked.push(report);
                }
            }
        }
    }

    /// What the runner of `seat` heard in the room it takes over; whether
    /// anything a screen shows moved.
    pub(super) fn desk_heard_before(&mut self, seat: usize, heard: Heard) -> bool {
        match heard {
            Heard::Missed => {
                if let Some(held) = self.desk.seats.get_mut(seat)
                    && let (Some(taking), Some(turn)) = (&mut held.taking_over, &mut held.turn)
                {
                    taking.missed = true;
                    // As a cut text ends, this one begins.
                    turn.answer.push("…\n\n");
                }
            }
            Heard::Stopped => self.desk_stop_heard(seat),
            Heard::Answered { rpc_id, outcome } => self.desk_answer_heard(seat, &rpc_id, &outcome),
            Heard::Steered { message } => self.desk_steer_heard(seat, message),
            Heard::All => self.desk_all_heard(seat),
            Heard::Lost { got } => self.desk_turn_lost(seat, got),
        }
        true
    }

    /// The room holds a stop. One the person pressed marks the turn; the one
    /// that follows a refusal's line does not (`desk_answer`).
    fn desk_stop_heard(&mut self, seat: usize) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        if let Some(taking) = &mut held.taking_over {
            taking.stopped = true;
        }
        let told = held.refusal.as_ref().is_some_and(|one| one.text.is_some());
        let Some(turn) = held.turn.as_mut().filter(|_| !told) else {
            return;
        };
        let untouched = turn.untouched();
        turn.stopped_first |= turn.message.is_some_and(|one| untouched.contains(&one));
        turn.stopping = true;
        let thread = turn.thread;
        if let Some(mark) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.turn.as_mut())
        {
            mark.stopped = true;
        }
    }

    /// The room holds the answer to a request: its card says so, whether or
    /// not the press reached the disk.
    fn desk_answer_heard(&mut self, seat: usize, rpc_id: &Value, outcome: &Value) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        if let Some(taking) = &mut held.taking_over {
            taking.asked.retain(
                |asked| !matches!(asked, SeatReport::Permission { rpc_id: id, .. } if id == rpc_id),
            );
        }
        let Some(at) = held.approvals.iter().position(|one| one.rpc_id == *rpc_id) else {
            return;
        };
        let approval = held.approvals.remove(at);
        let chosen = outcome
            .pointer("/outcome/optionId")
            .and_then(Value::as_str)
            .and_then(|id| approval.options.iter().find(|option| option.id == id))
            .cloned();
        let said = held.turn.as_ref().map_or(0, |turn| turn.answer.written());
        let Some(thread) = held.thread else {
            return;
        };
        let shown = self.desk_card_thread(thread);
        let standing = self
            .desk
            .threads
            .body(shown)
            .and_then(|body| {
                let mut items = body.conversation.items.iter().rev();
                items.find(|item| item.id() == approval.item)
            })
            .and_then(|item| match item {
                DeskItem::Approval { state, refusal, .. } => Some((*state, refusal.clone())),
                _ => None,
            });
        let Some((state, line)) = standing else {
            return;
        };
        let rejects = chosen.as_ref().is_some_and(|option| option.kind.rejects());
        if state == DeskApprovalState::Waiting {
            let now = match &chosen {
                None => DeskApprovalState::Closed,
                Some(_) if rejects => DeskApprovalState::Rejected,
                Some(_) => DeskApprovalState::Allowed,
            };
            self.set_approval(thread, approval.item, now, chosen, None);
        }
        if rejects
            && let Some(held) = self.desk.seats.get_mut(seat)
            && (line.is_some()
                || held
                    .refusal
                    .as_ref()
                    .is_none_or(|refusal| refusal.text.is_none()))
        {
            held.refusal = Some(Refusal {
                command: approval.command,
                kind: approval.kind,
                text: line,
                said,
                due: false,
            });
        }
    }

    /// The room holds waiting message `message` as given to the turn. One
    /// that still waits is on its way until the agent's word on it; one that
    /// stands in the conversation was taken before.
    fn desk_steer_heard(&mut self, seat: usize, message: u64) {
        let Some(thread) = self.desk_seat_thread(seat) else {
            return;
        };
        let waits = self
            .desk
            .threads
            .body(thread)
            .is_some_and(|body| body.queued.iter().any(|one| one.id == message));
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        if waits {
            held.handing = held
                .grant
                .map(|grant| super::deliver::Handing::again(thread, message, grant));
        } else if let Some(turn) = &mut held.turn
            && let Some((_, to_agent)) = turn.kept.delivered.iter().find(|one| one.0 == message)
        {
            let to_agent = to_agent.clone();
            let after = turn.done();
            turn.delivered.push(super::Delivered {
                message,
                to_agent,
                after,
            });
        }
    }

    /// Everything said before is read. What was left open goes on: a card
    /// whose answer never reached the agent stands again, a request made with
    /// no Hide there is asked now, a stop the agent never got is sent, and a
    /// message it was never given waits again.
    fn desk_all_heard(&mut self, seat: usize) {
        self.desk_items_again(seat, true);
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let (Some(taking), Some(thread)) = (held.taking_over.take(), held.thread) else {
            return;
        };
        let open: Vec<u64> = held.approvals.iter().map(|one| one.item).collect();
        let given = held.handing.is_some();
        let runs = held.turn.is_some();
        let refused = held.refusal.as_ref().is_some_and(|one| one.text.is_some());
        for item in open {
            self.desk_card_again(thread, item);
        }
        self.desk_close_left_cards(thread);
        if let Some((line, body)) = self.desk.threads.parts_mut(thread) {
            // Unknown as it was before, whatever its line waits for: nobody
            // can say whether the agent has it.
            let unknown = line.paused || taking.missed;
            for message in body.queued.iter_mut().filter(|one| one.handing && !given) {
                message.handing = unknown;
                line.paused |= unknown;
            }
        }
        for asked in taking.asked {
            self.desk_apply_seat_report(seat, asked);
        }
        if runs && !taking.stopped {
            let stopped = self
                .desk
                .threads
                .line(thread)
                .and_then(|line| line.turn)
                .is_some_and(|turn| turn.stopped);
            if stopped {
                self.desk_stop_seat(thread, false);
            } else if refused {
                self.order(Order::Seat(seat, SeatOrder::Cancel));
            }
        }
        self.desk.threads.changed(thread);
    }

    /// The process of `seat` went while what was said before was read: the
    /// rest of it is not heard, and nothing of it is answered.
    pub(super) fn desk_reading_over(&mut self, seat: usize) {
        self.desk_items_again(seat, true);
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        if held.taking_over.take().is_some()
            && let Some(thread) = held.thread
        {
            self.desk_close_left_cards(thread);
        }
    }

    /// Card `item` of thread `thread`'s seat waits: pressed or not, its agent
    /// never got an answer.
    fn desk_card_again(&mut self, thread: u64, item: u64) {
        let shown = self.desk_card_thread(thread);
        let Some(body) = self.desk.threads.body_mut(shown) else {
            return;
        };
        for entry in &mut body.conversation.items {
            if let DeskItem::Approval {
                id,
                state,
                chosen,
                answer,
                refusal,
                ..
            } = entry
                && *id == item
            {
                *state = DeskApprovalState::Waiting;
                *chosen = None;
                *answer = None;
                *refusal = None;
            }
        }
        self.desk.threads.changed(shown);
    }

    /// Closes the cards of the thread `thread`'s cards stand in that no agent
    /// waits on, once neither its own seat nor its guest's is being taken
    /// over: a start left them all standing for this.
    fn desk_close_left_cards(&mut self, thread: u64) {
        let shown = self.desk_card_thread(thread);
        let guest = self
            .desk
            .threads
            .line(shown)
            .and_then(|line| line.guest.as_ref())
            .map(|guest| guest.line);
        let seats: Vec<usize> = [Some(shown), guest]
            .into_iter()
            .flatten()
            .filter_map(|number| self.desk.seats.of(number))
            .collect();
        if seats.iter().any(|seat| self.desk_taking_over(*seat)) {
            return;
        }
        let waits: Vec<u64> = seats
            .iter()
            .filter_map(|seat| self.desk.seats.get(*seat))
            .flat_map(|held| held.approvals.iter().map(|one| one.item))
            .collect();
        let Some(body) = self.desk.threads.body(shown) else {
            return;
        };
        let left: Vec<u64> = body
            .conversation
            .items
            .iter()
            .filter_map(|item| match item {
                DeskItem::Approval {
                    id,
                    state: DeskApprovalState::Waiting,
                    bot: None,
                    ..
                } if !waits.contains(id) => Some(*id),
                _ => None,
            })
            .collect();
        for item in left {
            self.set_approval(shown, item, DeskApprovalState::Closed, None, None);
        }
    }

    /// The turn of `seat` cannot go on. What its agent never got is put back
    /// as if it had never left (`got` false); anything else was cut, as a
    /// start that finds no room says it.
    fn desk_turn_lost(&mut self, seat: usize, got: bool) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let turn = held.turn.take();
        held.taking_over = None;
        held.handing = None;
        held.refusal = None;
        held.approvals.clear();
        held.release();
        let Some(thread) = held.thread.take() else {
            return;
        };
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return;
        };
        // One the person stopped ends as stopped, whether or not its agent
        // got it, and goes nowhere by itself.
        let stopped = line.turn.is_some_and(|turn| turn.stopped);
        if got || stopped {
            line.settle_start(body, &LeftRooms::default());
        } else if let Some(turn) = turn {
            for result in &mut body.conversation.results {
                result.attempted &= !turn.kept.read.results.contains(&result.item);
            }
            match turn.kept.message {
                Some(message) => {
                    line.turn_untaken(message.id);
                    if !message.placed {
                        body.conversation.remove(message.id);
                    }
                    let once = line.paused;
                    body.queued
                        .insert(0, crate::model::DeskQueuedMessage { once, ..message });
                }
                None => line.turn = None,
            }
            body.turn = None;
            self.desk_fold_untold(thread, &turn.kept.read);
        }
        self.desk_close_left_cards(thread);
        self.desk.threads.changed(thread);
    }
}

#[cfg(test)]
pub(super) mod tests;
