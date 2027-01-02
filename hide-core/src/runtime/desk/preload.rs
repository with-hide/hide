//! A seat opened while its box is written in (mission-132, ADR 0066,
//! Seats): the operator's first keystroke in a thread's box, or in a bot's
//! box for a new post, tells the daemon (`desk_typing`), which keeps each
//! window's boxes and tells the core every box some window writes in, and
//! lets a window's go with its connection; the core opens each such box's
//! process in the background so its message finds it ready. The core keeps
//! that set ([`Writing`]) and one fit step in `desk_dispatch` keeps the seats
//! to it: it closes a preload whose box is no longer written in or that
//! would open another process now, and opens one for each box that has
//! none while the seats leave room (`Seats::preload_room`). A message from
//! its box hands the seat to its thread as its ordinary seat
//! (`desk_preload_sent`). A seat that rested long enough closes on the
//! minute, unless its box is written in (`desk_sleep_seats`).

use serde::Deserialize;
use serde_json::json;

use super::super::Runtime;
use super::seat::{self, SeatOrder};
use super::seats::{Close, Preload};
use super::worker::Order;
use crate::model::{DeskAgentState, DeskHostState, DeskSelection};

/// A box the operator writes in: a thread's reply box, or a bot's box for a
/// new post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::runtime::desk) enum DeskBox {
    Thread(u64),
    Post(String),
}

/// The boxes written in, at most [`MAX_WRITING`].
///
/// - Counts: each box some window writes in now, as the daemon last told
///   the core; a window that closes lets go of its own there, so the set
///   only holds windows still open. In memory only.
/// - Past it: the boxes past the first [`MAX_WRITING`] the daemon names are
///   left out, with a diagnostic, and open nothing; the daemon caps the set
///   it tells at the same number, so this holds only against a wrong one.
const MAX_WRITING: usize = crate::model::DESK_MAX_WRITING;

/// The boxes being written in, and those of them that open nothing until
/// the windows let them go.
#[derive(Default)]
pub(in crate::runtime::desk) struct Writing {
    boxes: Vec<DeskBox>,
    /// A box a message was sent from, or whose open failed, while the
    /// windows still write in it: it opens nothing again until they let it
    /// go (a sent box's draft is cleared after its send) and write in it
    /// anew, so a send or a failure never opens a second process for the
    /// same words.
    held_back: Vec<DeskBox>,
}

impl Writing {
    /// The daemon's set; whether it changed.
    fn set(&mut self, mut boxes: Vec<DeskBox>) -> bool {
        if boxes.len() > MAX_WRITING {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.writing_capped",
                "boxes": boxes.len(), "limit": MAX_WRITING,
            }));
            boxes.truncate(MAX_WRITING);
        }
        self.held_back.retain(|held| boxes.contains(held));
        if boxes == self.boxes {
            return false;
        }
        self.boxes = boxes;
        true
    }

    /// Whether a window writes in box `of`.
    pub(in crate::runtime::desk) fn holds(&self, of: &DeskBox) -> bool {
        self.boxes.contains(of)
    }

    /// Whether box `of` is written in and may open its process.
    fn wants(&self, of: &DeskBox) -> bool {
        self.holds(of) && !self.held_back.contains(of)
    }

    /// Box `of` opens nothing more until the windows let it go.
    fn hold_back(&mut self, of: &DeskBox) {
        if self.holds(of) && !self.held_back.contains(of) {
            self.held_back.push(of.clone());
        }
    }
}

/// How a box is named in the log: a thread by number, a bot's box by its id.
fn box_name(of: &DeskBox) -> serde_json::Value {
    match of {
        DeskBox::Thread(thread) => json!({"thread": thread}),
        DeskBox::Post(bot) => json!({"bot": bot}),
    }
}

/// `desk_typing` as the daemon tells the core: every box some window writes
/// in now. A window tells the daemon one box at a time (`{thread|bot,
/// typing}`, `contracts/hided-ws.schema.json`); the daemon keeps each
/// connection's and sends the core their union.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::runtime) struct TypingPayload {
    #[serde(default)]
    boxes: Vec<TypingBox>,
}

/// One box as a window names it: a thread's by its number, a bot's new
/// post's by its bot, none being the default bot.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TypingBox {
    #[serde(default)]
    thread: Option<u64>,
    #[serde(default)]
    bot: Option<String>,
}

/// The thread a box opens for (none for a new post) and its current pick.
struct Wanted {
    thread: Option<u64>,
    pick: DeskSelection,
}

impl Runtime {
    /// The daemon's `desk_typing`; whether the writing changed. A box it
    /// names that no longer is (a bot deleted) is left out; what it opens or
    /// closes is the fit step's, which runs after every event.
    pub(in crate::runtime::desk) fn desk_typing(&mut self, payload: TypingPayload) -> bool {
        let mut boxes: Vec<DeskBox> = Vec::new();
        for named in payload.boxes {
            let of = match (named.thread, named.bot) {
                (Some(thread), None) => DeskBox::Thread(thread),
                (None, bot) => match self.desk.bots.live(bot.as_deref()) {
                    Ok(bot) => DeskBox::Post(bot.id.clone()),
                    Err(_) => continue,
                },
                (Some(_), Some(_)) => continue,
            };
            if !boxes.contains(&of) {
                boxes.push(of);
            }
        }
        self.desk.writing.set(boxes)
    }

    /// A message from box `of` came for thread `thread`: the box is no
    /// longer written in, and the seat it opened becomes its thread's
    /// ordinary seat, a new post's taking it for its new thread when its
    /// bot's box opened it with the pick the post took. Run before the
    /// fit, so it never closes a seat a message is about to use.
    pub(in crate::runtime::desk) fn desk_preload_sent(&mut self, of: DeskBox, thread: u64) {
        self.desk.writing.hold_back(&of);
        let pick = self.desk.threads.line(thread).map(|line| DeskSelection {
            agent: line.agent,
            model: line.model.clone(),
            effort: line.effort.clone(),
            profile: line.profile.clone(),
        });
        let seat = match &of {
            DeskBox::Thread(number) => self.desk.seats.of(*number),
            DeskBox::Post(bot) => self.desk.seats.of_post(bot, pick.as_ref()).or_else(|| {
                let other = self.desk.seats.of_post(bot, None)?;
                (!self
                    .desk
                    .model_reads
                    .owns(self.desk.seats.get(other)?.opening))
                .then_some(other)
            }),
        };
        let Some(seat) = seat else { return };
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let Some(preload) = held.preload.take() else {
            return;
        };
        if let DeskBox::Post(bot) = &of
            && preload.pick != pick
        {
            // The post took another pick than its box opened with: the
            // process is not its thread's, and closes.
            held.preload = Some(preload);
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.preload_unused",
                "seat": seat, "bot": bot, "thread": thread,
            }));
            self.desk_seat_close(seat, Close::Abandoned);
            return;
        }
        held.thread = Some(thread);
        // A process its box opened is handed to the thread: its record
        // speaks for the thread from now; one still opening does once open.
        let handed = held.grant.filter(|_| held.host.open);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.seat_started",
            "seat": seat,
            "thread": thread,
            "preloaded": true,
        }));
        if let Some(grant) = handed {
            self.desk.threads.bind_choice(thread, grant);
        }
    }

    /// Bot `bot` is being deleted: the seats its boxes, its new post's and
    /// its threads', opened ahead of a post close as the bot's (PRD Hide Bot
    /// 2 B28); a box of a bot that is gone opens nothing again.
    pub(in crate::runtime::desk) fn desk_preloads_leave_bot(&mut self, bot: &str) {
        let of_bot = |of: &DeskBox| match of {
            DeskBox::Post(owner) => owner == bot,
            DeskBox::Thread(thread) => self
                .desk
                .threads
                .line(*thread)
                .is_some_and(|line| line.bot.as_deref() == Some(bot)),
        };
        let seats: Vec<usize> = self
            .desk
            .seats
            .iter()
            .filter(|(_, held)| held.turn.is_none())
            .filter(|(_, held)| {
                held.preload
                    .as_ref()
                    .is_some_and(|preload| of_bot(&preload.for_box))
            })
            .map(|(seat, _)| seat)
            .collect();
        for seat in seats {
            self.desk_seat_close(seat, Close::BotDeleted);
        }
        self.compose_desk_live();
    }

    /// The fit step's first half, at the head of `desk_dispatch`: closes
    /// each seat opened ahead of a post whose box is no longer written in or
    /// whose message cannot go now (`abandoned`), or that would open another
    /// process now (`changed`: its thread's profile switched, its bot's pick
    /// moved, its bot was edited). Whether a seat closed.
    pub(in crate::runtime::desk) fn desk_preloads_settle(&mut self) -> bool {
        let stale: Vec<(usize, Close)> = self
            .desk
            .seats
            .iter()
            .filter(|(_, held)| held.turn.is_none())
            .filter_map(|(seat, held)| {
                let preload = held.preload.as_ref()?;
                if self.desk.model_reads.owns(held.opening) {
                    return None;
                }
                if !self.desk.writing.wants(&preload.for_box) {
                    return Some((seat, Close::Abandoned));
                }
                match self.desk_preload_wanted(&preload.for_box) {
                    None => Some((seat, Close::Abandoned)),
                    Some(wanted) if !self.desk_preload_serves(held, preload, &wanted) => {
                        Some((seat, Close::Changed))
                    }
                    Some(_) => None,
                }
            })
            .collect();
        for (seat, why) in &stale {
            self.desk_seat_close(*seat, *why);
        }
        if stale.is_empty() {
            return false;
        }
        self.compose_desk_live();
        true
    }

    /// The fit step for a change a call or a report made, which runs no
    /// `desk_dispatch` (a bot edited, its Memory turned on or off): a seat
    /// opened ahead of a post that would open otherwise now closes and its
    /// box opens again (review round 1, S2).
    pub(in crate::runtime::desk) fn desk_preloads_refit(&mut self) {
        if self.desk_preloads_settle() {
            self.desk_preloads_open();
        }
    }

    /// The fit step's second half, at the end of `desk_dispatch`, once every
    /// message that can go took its seat: opens the process of each box
    /// written in that has none, oldest first, while the seats leave room
    /// (`Seats::preload_room`). Whether a seat opened.
    pub(in crate::runtime::desk) fn desk_preloads_open(&mut self) -> bool {
        if self.desk.writing.boxes.is_empty() {
            return false;
        }
        let line_waits = self
            .desk
            .threads
            .lines()
            .any(|line| line.line_since_ms.is_some());
        let boxes: Vec<DeskBox> = self
            .desk
            .writing
            .boxes
            .iter()
            .filter(|of| self.desk.writing.wants(of))
            .cloned()
            .collect();
        let mut opened = false;
        for of in boxes {
            let Some(wanted) = self.desk_preload_wanted(&of) else {
                continue;
            };
            let seated = match &of {
                DeskBox::Thread(thread) => self.desk.seats.of(*thread).is_some(),
                DeskBox::Post(bot) => self.desk.seats.of_post(bot, Some(&wanted.pick)).is_some(),
            };
            if seated {
                continue;
            }
            let cap = self.desk.stored.settings.threads_cap;
            let Some(seat) = self
                .desk
                .seats
                .preload_room(cap, line_waits, |n| self.desk.threads.exempt(n))
            else {
                break;
            };
            self.desk_preload_start(seat, of, wanted);
            opened = true;
        }
        if opened {
            self.compose_desk_live();
        }
        opened
    }

    /// What box `of`'s process would open with now; none while it would open
    /// none: Hide Bot cannot take its message, its agent is not ready or its
    /// account refused it, its thread is stopped (its `다시 시작` is the
    /// operator's), waiting in the seat line or gone, or its bot is leaving.
    fn desk_preload_wanted(&self, of: &DeskBox) -> Option<Wanted> {
        if !self.desk.stored.settings.enabled
            || self.desk.worker.is_none()
            || self.desk.threads.unreadable()
        {
            return None;
        }
        let wanted = match of {
            DeskBox::Thread(thread) => {
                let (line, _) = self.desk.threads.parts(*thread)?;
                // Another agent chosen for it opens with its next message,
                // never ahead of it (mission-163 switch).
                if self.desk.bots.leaving(line.bot.as_deref())
                    || line.switch.is_some()
                    || line.stopped.is_some()
                    || line.line_since_ms.is_some()
                    || self.desk_thread_blocked(line).is_some()
                {
                    return None;
                }

                Wanted {
                    thread: Some(*thread),
                    pick: DeskSelection {
                        agent: line.agent,
                        model: line.model.clone(),
                        effort: line.effort.clone(),
                        profile: line.profile.clone(),
                    },
                }
            }
            DeskBox::Post(bot) => {
                let bot = self.desk.bots.live(Some(bot)).ok()?;
                Wanted {
                    thread: None,
                    pick: self.desk_box_selection(&bot.id),
                }
            }
        };
        let agent = wanted.pick.agent?;
        let profile = wanted.pick.profile.as_deref();
        let ready = self.desk_agent_state(agent) == DeskAgentState::Ready
            && self.desk_sign_in_word(agent, profile) != Some(false)
            && self.desk_profile_refusal(agent, profile).is_none();
        ready.then_some(wanted)
    }

    /// The box's pick `before` took the session's current model and effort
    /// where it named none (`learn_choices`): a bot's box's process opened
    /// in `before` runs that pick still, so it follows, and the post takes
    /// it rather than opening a second one.
    pub(super) fn desk_preloads_taught(&mut self, before: &DeskSelection) {
        let now = self.desk.stored.selection.clone();
        let follows: Vec<usize> = self
            .desk
            .seats
            .iter()
            .filter(|(_, held)| {
                held.preload.as_ref().is_some_and(|preload| {
                    preload.pick.as_ref() == Some(before)
                        && matches!(&preload.for_box, DeskBox::Post(bot) if *self.desk_selection(bot) == now)
                })
            })
            .map(|(seat, _)| seat)
            .collect();
        for seat in follows {
            if let Some(preload) = self
                .desk
                .seats
                .get_mut(seat)
                .and_then(|held| held.preload.as_mut())
            {
                preload.pick = Some(now.clone());
            }
        }
    }

    /// Whether the process `held` holds for `preload` is the one `wanted`
    /// would open: the same thread's in its profile, or the same bot's new
    /// post in the same pick, told what its bot tells a new session now.
    fn desk_preload_serves(
        &self,
        held: &super::seats::Seat,
        preload: &Preload,
        wanted: &Wanted,
    ) -> bool {
        let same = match wanted.thread {
            Some(thread) => held.thread == Some(thread) && held.profile == wanted.pick.profile,
            None => preload.pick.as_ref() == Some(&wanted.pick),
        };
        same && preload.bot == self.desk_box_bot(&preload.for_box)
    }

    /// A menu read has no thread. Its seat can still become a matching
    /// post's seat while opening, just as one opened by typing can.
    pub(super) fn desk_model_preload(&mut self, bot: String, pick: DeskSelection) -> Option<u64> {
        let cap = self.desk.stored.settings.threads_cap;
        let seat = self
            .desk
            .seats
            .box_room(cap, false, |n| self.desk.threads.exempt(n))?;
        self.desk_preload_start(seat, DeskBox::Post(bot), Wanted { thread: None, pick });
        self.desk.seats.get(seat)?.opening
    }

    /// Opens box `of`'s process in empty seat `seat`, as its first message's
    /// turn would open it (`desk_opening`), with no words sent.
    fn desk_preload_start(&mut self, seat: usize, of: DeskBox, wanted: Wanted) {
        let Wanted { thread, pick } = wanted;
        let Some(agent) = pick.agent else {
            return;
        };
        let opening = self.desk_opening(&of, agent, pick.profile.as_deref());
        let tag = self.desk_next_tag();
        let node = self.own_node();
        let version = self.desk_profile_version(agent, pick.profile.as_deref());
        let held = self.desk.seats.opened(seat);
        held.profile_version = version;
        held.thread = thread;
        held.profile = pick.profile.clone();
        held.preload = Some(Preload {
            for_box: of.clone(),
            pick: thread.is_none().then(|| pick.clone()),
            bot: (*opening.bot).clone(),
        });
        held.opening = Some(tag);
        held.quiet_since_ms = crate::links::now_ms();
        held.host.state = Some(DeskHostState::Starting);
        held.host.detail = None;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.preload_started",
            "seat": seat,
            "box": box_name(&of),
            "adapter": agent.as_str(),
        }));
        if let Some(thread) = thread {
            self.desk.threads.line_changed(thread);
        }
        self.order(Order::Seat(
            seat,
            SeatOrder::Open(Box::new(seat::Open {
                tag,
                thread,
                adapter: agent,
                carried: opening.carried,
                recent: opening.recent,
                resume: opening.resume,
                retell: opening.retell,
                model: pick.model,
                effort: pick.effort,
                profile: opening.request,
                node,
                ends: 0,
                bot: opening.bot,
            })),
        ));
    }

    /// The open a preload ordered failed, or its process ended before any
    /// message came: the seat lets the box go, which opens nothing more
    /// until the windows let it go and write in it anew (`Writing`); the
    /// operator is told nothing, since nothing of theirs was sent, and a
    /// message sent meanwhile opens its own process and says its own failure
    /// (design principle 13).
    pub(in crate::runtime::desk) fn desk_preload_failed(&mut self, seat: usize, why: &str) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        if let Some(tag) = held.opening.take() {
            self.desk.model_reads.ended(tag, None);
        }
        if held.turn.is_some() {
            return;
        }
        let Some(preload) = held.preload.take() else {
            return;
        };
        let thread = held.thread.take();
        held.release();
        held.quiet_since_ms = 0;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.preload_failed",
            "seat": seat,
            "box": box_name(&preload.for_box),
            "reason": why,
        }));
        self.desk.writing.hold_back(&preload.for_box);
        if let Some(thread) = thread {
            self.desk.threads.line_changed(thread);
        }
    }

    /// Closes every seat that rested as long as it may ([`Seats::rested`]: 30
    /// minutes with nothing running, else the session sleep setting,
    /// `agent_sleep_after_hours`), the minute decision's part for Hide Bot,
    /// never while that setting is Off: a thread's seat gives its
    /// process up and loads its session on its next message (D-08). A seat
    /// whose box a window writes in stays, since the operator's words are
    /// on their way to it (review round 1, m1). Whether anything closed.
    pub(crate) fn desk_sleep_seats(&mut self, now_ms: u64) -> bool {
        let Some(hours) = self.snapshot.ui_state.agent_sleep_after_hours else {
            return false;
        };
        if self.desk.worker.is_none() {
            return false;
        }
        let sleep_ms = u64::from(hours) * 60 * 60 * 1000;
        let keeps = |thread: u64| {
            self.desk.writing.holds(&DeskBox::Thread(thread))
                || self
                    .desk
                    .threads
                    .line(thread)
                    .is_some_and(|line| self.desk_goes(line))
        };
        let rested: Vec<usize> = self
            .desk
            .seats
            .rested(sleep_ms, now_ms, keeps)
            .into_iter()
            .filter(|seat| {
                self.desk
                    .seats
                    .get(*seat)
                    .and_then(|held| held.preload.as_ref())
                    .is_none_or(|preload| !self.desk.writing.holds(&preload.for_box))
            })
            .collect();
        for seat in &rested {
            self.desk_seat_close(*seat, Close::Slept);
        }
        if rested.is_empty() {
            return false;
        }
        self.desk_dispatch();
        self.compose_desk();
        self.compose_desk_live();
        true
    }

    /// The boxes whose seat opens ahead of their post now, for the box's
    /// `준비 중`: a thread's by number, a bot's new post by the bot's id.
    pub(in crate::runtime::desk) fn desk_preloads_opening(&self) -> crate::model::DeskOpening {
        let mut opening = crate::model::DeskOpening::default();
        for (_, held) in self.desk.seats.iter() {
            let Some(preload) = &held.preload else {
                continue;
            };
            if held.turn.is_some() || held.host.open || self.desk.model_reads.owns(held.opening) {
                continue;
            }
            match &preload.for_box {
                DeskBox::Thread(thread) => opening.threads.push(*thread),
                DeskBox::Post(bot) => opening.bots.push(bot.clone()),
            }
        }
        opening
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use serde_json::{Value, json};

    use super::super::seat::{EndCause, Open, SeatOrder, SeatReport, TurnOutcome};
    use super::super::seats::Close;
    use super::super::tests::event;
    use super::super::thread_call::tests::{call, rows, started};
    use super::super::worker::{Order, Report};
    use super::DeskBox;
    use crate::desk::AdapterId;
    use crate::runtime::Runtime;
    use hide_desk::session::{Choice, Choices};

    const HOUR: u64 = 60 * 60 * 1000;

    fn request(runtime: &mut Runtime, profile: Option<&str>) -> bool {
        event(
            runtime,
            "desk_models",
            json!({"agent":"claude","profile":profile,"bot":"hide"}),
        )
    }

    #[test]
    fn only_a_request_fetches_and_retries_an_adapter_without_posting_or_selecting() {
        use crate::model::{DeskAgentState as Agent, DeskModelList as State};
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 1);
        let agent = AdapterId::CLAUDE;
        let status = |rt: &Runtime| rt.desk.model_reads.state(agent, None);
        let availability = |rt: &mut Runtime, state| {
            rt.desk_report(Report::Availability(vec![(agent, state, None)]))
        };
        availability(&mut rt, Agent::NotFetched);
        event(
            &mut rt,
            "desk_select",
            json!({"model":"kept","effort":"medium"}),
        );
        let before = rt.desk_selection("hide").clone();
        typing(&mut rt, json!({}), true);
        typing(&mut rt, json!({}), false);
        rt.compose_desk();
        assert!(
            !rx.try_iter()
                .any(|o| matches!(o, Order::Install { .. } | Order::Seat(..)))
        );
        for failed in [Agent::NodeMissing, Agent::InstallFailed, Agent::Ready] {
            assert!(request(&mut rt, None));
            assert!(!request(&mut rt, None));
            assert_eq!(status(&rt), State::Loading);
            assert_eq!(
                rx.try_iter()
                    .filter(|o| matches!(o,Order::Install{adapter,..} if *adapter == agent))
                    .count(),
                1
            );
            availability(&mut rt, failed);
            match failed {
                Agent::NodeMissing => assert_eq!(status(&rt), State::NodeMissing),
                Agent::InstallFailed => assert_eq!(status(&rt), State::InstallFailed),
                _ => assert_eq!(status(&rt), State::Loading),
            }
        }
        let sent = orders(&rx);
        let [(seat, SeatOrder::Open(open))] = &sent[..] else {
            panic!("one open without a prompt")
        };
        assert!(open.thread.is_none());
        assert!(!request(&mut rt, None));
        opened_with(&mut rt, *seat, open.tag, "read", 903, told("opus", "high"));
        assert_eq!(rt.desk_selection("hide"), &before);
        assert_eq!(status(&rt), State::Idle);
        assert_eq!(rt.desk.seats.occupied(), 0);
        assert_eq!(rt.desk.threads.lines().count(), 0);
        assert!(!request(&mut rt, None));
        assert!(!rx.try_iter().any(|o| matches!(
            o,
            Order::Install { .. } | Order::Seat(_, SeatOrder::Open(_) | SeatOrder::Send(_))
        )));
        assert_eq!(rt.known_choices(agent, None).unwrap().efforts.len(), 2);
    }

    #[test]
    fn a_message_during_the_fetch_opens_once_and_answers_the_menu_too() {
        use crate::model::{DeskAgentState as Agent, DeskModelList as State};
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 1);
        let agent = AdapterId::CLAUDE;
        rt.desk_report(Report::Availability(vec![(agent, Agent::NotFetched, None)]));
        assert!(request(&mut rt, None));
        let thread = post(&mut rt, "hello");
        let pending: Vec<_> = rx.try_iter().collect();
        assert_eq!(
            pending
                .iter()
                .filter(|o| matches!(o, Order::Install { .. }))
                .count(),
            1
        );
        assert!(!pending.iter().any(|o| matches!(o, Order::Seat(..))));
        rt.desk_report(Report::Availability(vec![(agent, Agent::Ready, None)]));
        let sent = orders(&rx);
        let [(seat, SeatOrder::Send(send))] = &sent[..] else {
            panic!("the post alone opens the session")
        };
        assert_eq!(send.thread, thread);
        assert_eq!(rt.desk.model_reads.state(agent, None), State::Loading);
        opened_with(&mut rt, *seat, send.tag, "sent", 506, told("opus", "high"));
        assert_eq!(rt.desk.model_reads.state(agent, None), State::Idle);
        assert_eq!(rt.known_choices(agent, None).unwrap().models.len(), 2);
        assert!(opens(&orders(&rx)).is_empty());
    }

    #[test]
    fn a_model_read_can_retry_when_the_turn_loses_its_files_before_opening() {
        use crate::model::DeskModelList as State;
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 2);
        let thread = post(&mut rt, "see attached");
        let seat = rt.desk.seats.of(thread).unwrap();
        let tag = rt.desk_turn_tag(seat).unwrap();
        assert!(request(&mut rt, None));
        assert!(opens(&orders(&rx)).is_empty());

        // The runner checks the files before opening the session.
        report(&mut rt, seat, SeatReport::AttachmentsGone { tag });
        report(
            &mut rt,
            seat,
            SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Cancelled,
            },
        );
        assert_eq!(
            rt.desk.model_reads.state(AdapterId::CLAUDE, None),
            State::Failed
        );
        assert!(request(&mut rt, None));
        assert_eq!(opens(&orders(&rx)).len(), 1);
    }

    #[test]
    fn a_timeout_or_process_exit_before_the_answer_allows_a_retry() {
        use crate::model::DeskModelList as State;
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 1);
        let agent = AdapterId::CLAUDE;
        for timeout in [true, false] {
            assert!(request(&mut rt, None));
            let sent = orders(&rx);
            let (seat, open) = opens(&sent)[0];
            let tag = open.tag;
            if timeout {
                report(
                    &mut rt,
                    seat,
                    SeatReport::OpenFailed {
                        adapter: agent,
                        error: hide_desk::session::OpenError::Failed(
                            "session/new: unanswered".into(),
                        ),
                        turn: tag,
                    },
                );
            } else {
                report(&mut rt, seat, SeatReport::Bound { tag, grant: 507 });
                report(
                    &mut rt,
                    seat,
                    SeatReport::Ended {
                        grant: 507,
                        cause: EndCause::Crashed,
                        detail: None,
                        turn: None,
                    },
                );
            }
            assert_eq!(rt.desk.model_reads.state(agent, None), State::Failed);
            assert_eq!(rt.desk.seats.occupied(), 0);
        }
        assert!(request(&mut rt, None));
        assert_eq!(opens(&orders(&rx)).len(), 1);
    }

    #[test]
    fn every_listed_acp_agent_reads_its_own_choices_and_reuses_them() {
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 1);
        let before = rt.desk_selection("hide").clone();
        for agent in AdapterId::all() {
            let ask = |rt: &mut Runtime| event(rt, "desk_models", json!({"agent":agent}));
            assert!(ask(&mut rt), "{agent:?}");
            let sent = orders(&rx);
            let (seat, open) = opens(&sent)[0];
            assert_eq!(open.adapter, agent);
            assert!(!sent.iter().any(|(_, o)| matches!(o, SeatOrder::Send(_))));
            let mut choices = told("opus", "high");
            choices.model.as_mut().unwrap().values[0].0 = agent.as_str().into();
            report(
                &mut rt,
                seat,
                SeatReport::Opened {
                    tag: open.tag,
                    adapter: agent,
                    session_id: "only".into(),
                    resume_failed: false,
                    choices,
                    steers: false,
                    grant: open.tag,
                },
            );
            assert!(!ask(&mut rt));
            assert_eq!(
                rt.known_choices(agent, None).unwrap().models[0].id,
                agent.as_str()
            );
        }
        assert_eq!(rt.desk.threads.lines().count(), 0);
        assert_eq!(rt.desk_selection("hide"), &before);
    }

    #[test]
    fn profiles_read_independently_and_late_answers_cannot_finish_a_retry() {
        use super::super::profiles::tests::{listed, profile};
        use crate::model::DeskModelList as State;
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 3);
        let agent = AdapterId::CLAUDE;
        listed(
            &mut rt,
            vec![
                profile(agent, "work", "Work"),
                profile(agent, "other", "Other"),
            ],
        );
        let status = |rt: &Runtime, id: &str| rt.desk.model_reads.state(agent, Some(id));
        let start = |rt: &mut Runtime, id: &str| {
            assert!(request(rt, Some(id)));
            let sent = orders(&rx);
            let (seat, open) = opens(&sent)[0];
            (seat, open.tag)
        };
        let (seat, old) = start(&mut rt, "work");
        report(
            &mut rt,
            seat,
            SeatReport::OpenFailed {
                adapter: agent,
                error: hide_desk::session::OpenError::Login,
                turn: old,
            },
        );
        assert_eq!(status(&rt, "work"), State::SignIn);
        let (retry, tag) = start(&mut rt, "work");
        opened_with(&mut rt, seat, old, "late", 501, told("opus", "high"));
        report(
            &mut rt,
            retry,
            SeatReport::Opened {
                tag,
                adapter: AdapterId::CODEX,
                session_id: "mismatched".into(),
                resume_failed: false,
                choices: told("wrong", "high"),
                steers: false,
                grant: 555,
            },
        );
        assert!(rt.known_choices(AdapterId::CODEX, Some("work")).is_none());
        assert_eq!(status(&rt, "work"), State::Loading);
        assert!(rt.known_choices(agent, Some("work")).is_none());
        let (other, second) = start(&mut rt, "other");
        opened(&mut rt, other, second, "empty", 502);
        assert_eq!(status(&rt, "other"), State::Empty);
        opened_with(&mut rt, retry, tag, "work", 503, told("opus", "high"));
        assert_eq!(
            rt.known_choices(agent, Some("work")).unwrap().models.len(),
            2
        );
        assert!(!request(&mut rt, Some("work")));
        assert!(rt.known_choices(agent, None).is_none());
        assert!(
            rt.known_choices(agent, Some("other"))
                .unwrap()
                .models
                .is_empty()
        );
        assert_eq!(rt.desk_selection("hide").model, None);
        assert_eq!(rt.desk.threads.lines().count(), 0);
    }

    #[test]
    fn changing_the_profile_discards_cached_choices_and_old_process_answers() {
        use super::super::profiles::tests::{listed, profile};
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 2);
        let agent = AdapterId::CLAUDE;
        let set_version = |rt: &mut Runtime, version| {
            let mut work = profile(agent, "work", "Work");
            work.version = version;
            listed(rt, vec![work]);
        };
        let start = |rt: &mut Runtime| {
            assert!(request(rt, Some("work")));
            let sent = orders(&rx);
            let (seat, open) = opens(&sent)[0];
            (seat, open.tag)
        };
        set_version(&mut rt, 1);
        let (seat, tag) = start(&mut rt);
        opened_with(&mut rt, seat, tag, "v1", 508, told("opus", "high"));
        assert!(!request(&mut rt, Some("work")));
        set_version(&mut rt, 2);
        assert!(rt.known_choices(agent, Some("work")).is_none());
        let (seat, tag) = start(&mut rt);
        set_version(&mut rt, 3);
        opened_with(&mut rt, seat, tag, "v2", 509, told("opus", "high"));
        assert!(rt.known_choices(agent, Some("work")).is_none());
        let (seat, tag) = start(&mut rt);
        opened_with(&mut rt, seat, tag, "v3", 510, told("opus", "high"));
        assert_eq!(
            rt.known_choices(agent, Some("work"))
                .unwrap()
                .profile_version,
            Some(3)
        );
        listed(&mut rt, vec![]);
        assert!(rt.desk.stored.profile_choices.is_empty());
    }

    #[test]
    fn switching_profiles_before_send_releases_the_old_read_and_keeps_the_new_one() {
        use super::super::profiles::tests::{listed, profile};
        use crate::model::DeskModelList as State;
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 2);
        let agent = AdapterId::CLAUDE;
        let mut other = profile(agent, "other", "Other");
        other.version = 2;
        listed(&mut rt, vec![profile(agent, "work", "Work"), other]);
        let state = |rt: &Runtime, id: &str| rt.desk.model_reads.state(agent, Some(id));
        let thread = post(&mut rt, "a");
        answered_and_closed(&mut rt, &rx, thread);
        let select = |rt: &mut Runtime, id: &str| {
            event(rt, "desk_select", json!({"thread": thread, "profile": id}));
        };
        select(&mut rt, "work");
        typing(&mut rt, json!({"thread": thread}), true);
        let sent = orders(&rx);
        let (seat, open) = opens(&sent)[0];
        let tag = open.tag;
        assert_eq!(open.profile.target.profile.0, "work");
        assert!(request(&mut rt, Some("work")));
        assert!(opens(&orders(&rx)).is_empty());
        assert_eq!(state(&rt, "work"), State::Loading);

        select(&mut rt, "other");
        reply(&mut rt, thread, "b");
        let next = rt
            .desk_turn_tag(seat)
            .expect("the reply goes in the same seat");
        assert_eq!(state(&rt, "work"), State::Unavailable);
        assert!(request(&mut rt, Some("other")));
        assert!(opens(&orders(&rx)).is_empty());

        // The runner finishes opening the old profile before it starts the reply.
        report(&mut rt, seat, SeatReport::Bound { tag, grant: 601 });
        opened_with(&mut rt, seat, tag, "work-s", 601, told("opus", "high"));
        report(
            &mut rt,
            seat,
            SeatReport::Ended {
                grant: 601,
                cause: EndCause::Asked,
                detail: None,
                turn: None,
            },
        );
        assert_eq!(state(&rt, "other"), State::Loading);
        assert!(rt.known_choices(agent, Some("other")).is_none());
        report(
            &mut rt,
            seat,
            SeatReport::Bound {
                tag: next,
                grant: 602,
            },
        );
        opened_with(&mut rt, seat, next, "other-s", 602, told("opus", "high"));
        done(&mut rt, seat);
        typing(&mut rt, json!({"thread": thread}), false);
        assert_eq!(state(&rt, "other"), State::Idle);
        assert_eq!(
            rt.known_choices(agent, Some("other"))
                .unwrap()
                .profile_version,
            Some(2)
        );
        assert!(request(&mut rt, Some("work")));
        assert_eq!(opens(&orders(&rx)).len(), 1);
    }

    #[test]
    fn taking_the_last_seat_for_a_post_reports_unavailability_in_the_menu() {
        use super::super::profiles::tests::{listed, profile};
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 1);
        let agent = AdapterId::CLAUDE;
        listed(&mut rt, vec![profile(agent, "work", "Work")]);
        assert!(request(&mut rt, Some("work")));
        let sent = orders(&rx);
        let (seat, _) = opens(&sent)[0];
        post(&mut rt, "default account");
        assert_eq!(ends(&orders(&rx)), vec![seat]);
        assert_eq!(
            rt.desk.model_reads.state(agent, Some("work")),
            crate::model::DeskModelList::Unavailable
        );
    }

    #[test]
    fn writing_another_profile_at_capacity_displaces_the_oldest_write() {
        let root = tempfile::tempdir().unwrap();
        let (mut rt, _) = seated(root.path(), 1);
        let agent = AdapterId::CLAUDE;
        let cap = crate::desk::MAX_AGENTS_KEPT;
        for n in (0..cap).chain([0, cap]) {
            rt.learn_choices(agent, Some(n.to_string()), &told("opus", "high"), false);
        }
        assert_eq!(rt.desk.stored.profile_choices.len(), cap);
        assert!(rt.known_choices(agent, Some("1")).is_none());
        assert!(rt.known_choices(agent, Some("0")).is_some());
        assert!(rt.known_choices(agent, Some(&cap.to_string())).is_some());
    }

    #[test]
    fn the_first_room_send_uses_its_box_and_an_open_in_progress_once() {
        use super::super::profiles::tests::{listed, profile};
        let root = tempfile::tempdir().unwrap();
        let (mut rt, rx) = seated(root.path(), 2);
        listed(&mut rt, vec![profile(AdapterId::CLAUDE, "work", "Work")]);
        call(
            &mut rt,
            json!({"bot_edit":{"id":"hide","agent":"codex","model":"saved"}}),
        )
        .unwrap();
        event(
            &mut rt,
            "desk_select",
            json!({"agent":"claude","profile":"work","model":"opus","effort":"high"}),
        );
        assert!(request(&mut rt, Some("work")));
        let before = orders(&rx);
        let (seat, open) = opens(&before)[0];
        typing(&mut rt, json!({}), true);
        call(
            &mut rt,
            json!({"send":{"text":"hello","source":"conversation","check":true}}),
        )
        .unwrap();
        let answer = call(
            &mut rt,
            json!({"send":{"text":"hello","source":"conversation"}}),
        )
        .unwrap();
        let thread = answer["thread"].as_u64().unwrap();
        assert_eq!(
            rt.desk.threads.line(thread).unwrap().profile.as_deref(),
            Some("work")
        );
        let after = orders(&rx);
        assert!(opens(&after).is_empty());
        assert!(ends(&after).is_empty());
        let sends: Vec<_> = after
            .iter()
            .filter_map(|(id, o)| {
                if let SeatOrder::Send(send) = o {
                    Some((*id, send))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(sends.len(), 1);
        let (used, send) = sends[0];
        assert_eq!(used, seat);
        assert_eq!(send.adapter, open.adapter);
        assert_eq!(send.model.as_deref(), Some("opus"));
        assert_eq!(send.effort.as_deref(), Some("high"));
        opened_with(
            &mut rt,
            seat,
            open.tag,
            "adopted",
            504,
            told("default", "medium"),
        );
        assert_eq!(rt.desk_selection("hide"), &rt.desk_bot_own("hide"));
        assert_eq!(rt.desk_bot_own("hide").model.as_deref(), Some("saved"));
        assert_eq!(
            rt.desk.threads.line(thread).unwrap().model.as_deref(),
            Some("opus")
        );
    }

    /// A Desk with `cap` seats, on Claude.
    fn seated(root: &std::path::Path, cap: u8) -> (Runtime, Receiver<Order>) {
        let (mut runtime, received) = started(root);
        runtime.desk.stored.settings.threads_cap = Some(cap.into());
        (runtime, received)
    }

    /// The orders to the seats since the last read, in order.
    fn orders(received: &Receiver<Order>) -> Vec<(usize, SeatOrder)> {
        received
            .try_iter()
            .filter_map(|order| match order {
                Order::Seat(seat, order) => Some((seat, order)),
                _ => None,
            })
            .collect()
    }

    fn opens(orders: &[(usize, SeatOrder)]) -> Vec<(usize, &Open)> {
        orders
            .iter()
            .filter_map(|(seat, order)| match order {
                SeatOrder::Open(open) => Some((*seat, open.as_ref())),
                _ => None,
            })
            .collect()
    }

    fn ends(orders: &[(usize, SeatOrder)]) -> Vec<usize> {
        orders
            .iter()
            .filter_map(|(seat, order)| matches!(order, SeatOrder::End).then_some(*seat))
            .collect()
    }

    /// One window starts (`typing`) or stops writing in box `of`, named as
    /// the window names it, and the daemon tells the core every box written
    /// in (`hided/src/demand.rs`, `BoxDemand`).
    fn typing(runtime: &mut Runtime, of: Value, typing: bool) {
        let of = match (of["thread"].as_u64(), of["bot"].as_str()) {
            (Some(thread), _) => DeskBox::Thread(thread),
            (None, bot) => DeskBox::Post(bot.unwrap_or("hide").to_owned()),
        };
        let mut boxes = runtime.desk.writing.boxes.clone();
        boxes.retain(|held| *held != of);
        if typing {
            boxes.push(of);
        }
        writing(runtime, &boxes);
    }

    /// The daemon tells the core that `boxes` are written in.
    fn writing(runtime: &mut Runtime, boxes: &[DeskBox]) {
        let named: Vec<Value> = boxes
            .iter()
            .map(|of| match of {
                DeskBox::Thread(thread) => json!({"thread": thread}),
                DeskBox::Post(bot) => json!({"bot": bot}),
            })
            .collect();
        event(runtime, "desk_typing", json!({"boxes": named}));
    }

    fn post(runtime: &mut Runtime, text: &str) -> u64 {
        let sent = call(runtime, json!({"send": {"text": text}})).expect("posted");
        sent["thread"].as_u64().expect("its thread")
    }

    fn reply(runtime: &mut Runtime, thread: u64, text: &str) {
        call(runtime, json!({"send": {"thread": thread, "text": text}})).expect("replied");
    }

    fn report(runtime: &mut Runtime, seat: usize, report: SeatReport) {
        runtime.desk_report(Report::Seat(seat, report));
    }

    /// The process the open `tag` started in `seat` opened its session.
    fn opened(runtime: &mut Runtime, seat: usize, tag: u64, session: &str, grant: u64) {
        opened_with(runtime, seat, tag, session, grant, Choices::default());
    }

    fn opened_with(
        runtime: &mut Runtime,
        seat: usize,
        tag: u64,
        session: &str,
        grant: u64,
        choices: Choices,
    ) {
        report(
            runtime,
            seat,
            SeatReport::Opened {
                tag,
                adapter: AdapterId::CLAUDE,
                session_id: session.into(),
                resume_failed: false,
                choices,
                steers: false,
                grant,
            },
        );
    }

    /// What claude-agent-acp tells of a session: its current model and
    /// effort among those it offers.
    fn told(model: &str, effort: &str) -> Choices {
        let choice = |config: &str, current: &str, values: &[&str]| Choice {
            config_id: config.into(),
            current: Some(current.into()),
            values: values
                .iter()
                .map(|one| ((*one).into(), (*one).into()))
                .collect(),
        };
        Choices {
            model: Some(choice("model", model, &["default", "opus"])),
            effort: Some(choice("effort", effort, &["medium", "high"])),
        }
    }

    fn done(runtime: &mut Runtime, seat: usize) {
        let tag = runtime.desk_turn_tag(seat).expect("a turn runs");
        report(
            runtime,
            seat,
            SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Done,
            },
        );
    }

    fn live(runtime: &Runtime) -> Value {
        serde_json::to_value(runtime.snapshot.desk_live.as_deref().expect("desk_live")).unwrap()
    }

    fn row(runtime: &Runtime, thread: u64) -> Value {
        rows(runtime)
            .into_iter()
            .find(|row| row["number"] == thread)
            .unwrap_or_else(|| panic!("no row of thread {thread}"))
    }

    /// Thread `thread` answered once in a seat and gave the seat up, as a
    /// thread whose seat closed: its session is kept to load again.
    fn answered_and_closed(runtime: &mut Runtime, received: &Receiver<Order>, thread: u64) {
        let seat = runtime.desk.seats.of(thread).expect("its seat");
        let tag = runtime.desk_turn_tag(seat).unwrap();
        opened(runtime, seat, tag, "claude-kept", 900 + thread);
        done(runtime, seat);
        runtime.desk_seat_close(seat, Close::Slept);
        orders(received);
    }

    #[test]
    fn continued_typing_keeps_one_process_for_each_kind_of_box() {
        for kind in ["post", "thread", "conversation"] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 8);
            let of = if kind == "post" {
                json!({"bot": "hide"})
            } else {
                let thread = if kind == "conversation" {
                    let sent = call(
                        &mut runtime,
                        json!({"send": {"source": "conversation", "text": "a"}}),
                    )
                    .expect("conversation");
                    sent["thread"].as_u64().unwrap()
                } else {
                    post(&mut runtime, "a")
                };
                answered_and_closed(&mut runtime, &received, thread);
                json!({"thread": thread})
            };

            typing(&mut runtime, of.clone(), true);
            let first = orders(&received);
            assert_eq!(opens(&first).len(), 1, "{kind}");
            assert!(ends(&first).is_empty(), "{kind}");
            let (seat, open) = opens(&first)[0];
            // The fit runs both while the process opens and after it reports ready.
            runtime.desk_dispatch();
            opened(&mut runtime, seat, open.tag, "claude-kept", 503);
            typing(&mut runtime, of, true);
            runtime.desk_dispatch();
            let again = orders(&received);
            assert!(ends(&again).is_empty(), "{kind} closed while typing");
            assert!(opens(&again).is_empty(), "{kind} opened again");
        }
    }

    /// Mission-132 c1: the first keystroke in a bot's box opens a process
    /// for its next post in an empty seat with no words sent, the box reads
    /// `준비 중` until it opened, and the post then goes in that process: no
    /// second open, its thread keeps the session once its answer is done.
    #[test]
    fn typing_in_a_bot_s_box_opens_its_post_s_process_ahead_and_the_post_takes_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        typing(&mut runtime, json!({}), true);
        let sent = orders(&received);
        let open = opens(&sent);
        assert_eq!(open.len(), 1, "one open: {}", sent.len());
        let (seat, open) = open[0];
        assert_eq!(
            (open.thread, open.adapter, open.resume.as_deref()),
            (None, AdapterId::CLAUDE, None)
        );
        let tag = open.tag;
        assert_eq!(
            live(&runtime)["opening"],
            json!({"threads": [], "bots": ["hide"]})
        );
        assert!(rows(&runtime).is_empty(), "nothing was posted");
        typing(&mut runtime, json!({"bot": "hide"}), true);
        assert!(
            opens(&orders(&received)).is_empty(),
            "the same box opens once"
        );

        opened(&mut runtime, seat, tag, "claude-ahead", 501);
        assert_eq!(live(&runtime).get("opening"), None, "ready: 준비 중 leaves");

        let thread = post(&mut runtime, "다음 주 일정만 다시 알려줘");
        let sent = orders(&received);
        assert!(ends(&sent).is_empty(), "the process is kept");
        assert!(opens(&sent).is_empty());
        let sends: Vec<_> = sent
            .iter()
            .filter_map(|(at, order)| match order {
                SeatOrder::Send(send) => Some((*at, send.thread, send.resume.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            sends,
            vec![(seat, thread, None)],
            "it goes in the seat its box opened"
        );
        let turn = &live(&runtime)["threads"][thread.to_string()];
        assert_eq!(turn.get("loading"), None, "its process is open: 생각 중");
        assert_eq!(row(&runtime, thread)["state"], "thinking");
        // with-hide/hide#3823, review round 2: the turn's first call reads
        // the record, which proves the model before the session is kept to
        // load again; the turn's last read moves nothing, and the bar keeps
        // what the session ran with.
        let choice = |runtime: &Runtime| {
            let read = crate::model::DeskThreadRead {
                thread: Some(thread),
                ..Default::default()
            };
            runtime
                .desk_thread_page(&read, crate::model::DESK_THREAD_PAGE_BYTES)
                .expect("the thread's page")
                .choice
        };
        let proved = crate::model::ThreadChoice {
            model: Some(crate::model::ChoiceValue {
                value: "claude-opus-5-5".into(),
                from: crate::model::ChoiceFrom::Replied,
            }),
            effort: None,
        };
        let told = |runtime: &mut Runtime, model: &str| {
            runtime.desk_report(Report::Seat(
                seat,
                SeatReport::Choice {
                    grant: 501,
                    thread,
                    choice: super::super::tests::session_choice(
                        json!({"model": model}),
                        json!({"model": {"after": true}}),
                    ),
                },
            ))
        };
        assert!(told(&mut runtime, "claude-opus-5-5"));
        assert_eq!(choice(&runtime), proved, "the untold session's own read");
        done(&mut runtime, seat);
        assert_eq!(
            runtime
                .desk
                .threads
                .line(thread)
                .unwrap()
                .session
                .as_deref(),
            Some("claude-ahead"),
            "the session told with its first message loads again"
        );
        assert_eq!(choice(&runtime), proved, "kept once the session is told");
    }

    /// with-hide/hide#3823, review round 3: a session a profile switch
    /// dropped proves nothing again, even when the thread comes back to the
    /// profile its process still runs in before the turn ends: the process
    /// no longer speaks for the thread, and only one opened for it does.
    #[test]
    fn a_dropped_untold_session_proves_nothing_after_switching_away_and_back() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        super::super::profiles::tests::listed(
            &mut runtime,
            vec![super::super::profiles::tests::profile(
                AdapterId::CLAUDE,
                "p-work",
                "work",
            )],
        );
        typing(&mut runtime, json!({}), true);
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        let tag = open.tag;
        opened(&mut runtime, seat, tag, "claude-ahead", 502);
        let thread = post(&mut runtime, "다음 주 일정만 다시 알려줘");
        let told = |runtime: &mut Runtime, model: &str| {
            runtime.desk_report(Report::Seat(
                seat,
                SeatReport::Choice {
                    grant: 502,
                    thread,
                    choice: super::super::tests::session_choice(
                        json!({"model": model}),
                        json!({"model": {"after": true}}),
                    ),
                },
            ))
        };
        assert!(told(&mut runtime, "claude-opus-5-5"));
        assert!(runtime.desk.threads.choice(thread).is_some());
        for profile in ["p-work", "default"] {
            assert!(event(
                &mut runtime,
                "desk_select",
                json!({"thread": thread, "profile": profile})
            ));
            assert_eq!(runtime.desk.threads.choice(thread), None, "{profile}");
            assert!(!told(&mut runtime, "claude-sonnet-5-5"), "{profile}");
        }
        done(&mut runtime, seat);
        assert_eq!(runtime.desk.threads.choice(thread), None, "after the turn");
        assert_eq!(
            runtime.desk.threads.line(thread).unwrap().session,
            None,
            "the dropped session is not kept to load again"
        );

        // The next message does not run in the process the switch dropped:
        // the seat ends it before the message goes, so the runner opens one
        // for the thread, whose record speaks for it from then on.
        orders(&received);
        reply(&mut runtime, thread, "이번 주도 알려줘");
        let sent = orders(&received);
        let at =
            |found: &dyn Fn(&SeatOrder) -> bool| sent.iter().position(|(_, order)| found(order));
        let end = at(&|order| matches!(order, SeatOrder::End)).expect("the dropped process ends");
        let send = at(&|order| matches!(order, SeatOrder::Send(send) if send.thread == thread))
            .expect("the message goes");
        assert!(end < send, "it ends before the message goes");
        let SeatOrder::Send(next) = &sent[send].1 else {
            unreachable!()
        };
        assert_eq!(next.resume, None, "the dropped session is not loaded again");
        assert!(
            next.fresh_words(&runtime).is_some(),
            "a new session carries the conversation"
        );
        let tag = next.tag;
        opened(&mut runtime, seat, tag, "claude-next", 503);
        assert!(
            !told(&mut runtime, "claude-sonnet-5-5"),
            "the old process stays no one's"
        );
        assert!(runtime.desk_report(Report::Seat(
            seat,
            SeatReport::Choice {
                grant: 503,
                thread,
                choice: super::super::tests::session_choice(
                    json!({"model": "claude-fable-5-2"}),
                    json!({"model": {"after": true}}),
                ),
            },
        )));
        assert_eq!(
            runtime
                .desk
                .threads
                .choice(thread)
                .and_then(|choice| choice.get(hide_session::thread::Field::Model))
                .map(|ran| ran.name.as_str()),
            Some("claude-fable-5-2"),
            "the new process's reply proves its model"
        );
    }

    /// Mission-132 (found in the candidate run): the session a bot's box
    /// opened tells its current model and effort, which the box's pick takes
    /// where it named none; the process is still the one the box's pick
    /// runs, so it stays and the post takes it, with no second open.
    #[test]
    fn the_model_and_effort_a_box_s_session_tells_keep_its_process_for_the_post() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        typing(&mut runtime, json!({}), true);
        let (seat, tag) = {
            let sent = orders(&received);
            let (seat, open) = opens(&sent)[0];
            (seat, open.tag)
        };
        opened_with(
            &mut runtime,
            seat,
            tag,
            "claude-ahead",
            504,
            told("default", "high"),
        );
        assert_eq!(
            runtime.desk_selection("hide").model.as_deref(),
            Some("default"),
            "the box learned it"
        );
        runtime.desk_report(Report::Seat(
            seat,
            SeatReport::Choices {
                grant: 504,
                choices: told("default", "medium"),
            },
        ));
        assert_eq!(
            runtime.desk_selection("hide").effort.as_deref(),
            Some("medium")
        );
        let sent = orders(&received);
        assert!(
            ends(&sent).is_empty() && opens(&sent).is_empty(),
            "kept: {}",
            sent.len()
        );
        assert_eq!(runtime.desk.seats.occupied(), 1);

        let thread = post(&mut runtime, "hi");
        let sent = orders(&received);
        assert!(ends(&sent).is_empty() && opens(&sent).is_empty());
        assert!(
            matches!(&sent[..], [(at, SeatOrder::Send(send))] if *at == seat && send.thread == thread)
        );
    }

    /// Mission-132, engineering principle 15: the core holds at most 16
    /// boxes written in, the first the daemon names; a box sent from opens
    /// nothing again until the windows let it go, and then writing in it
    /// anew opens it.
    #[test]
    fn the_boxes_written_in_stay_at_sixteen_and_a_sent_box_waits_to_be_let_go() {
        let mut writing = super::Writing::default();
        let many: Vec<DeskBox> = (1..=17).map(DeskBox::Thread).collect();
        assert!(writing.set(many.clone()));
        assert!(!writing.set(many), "the same set changes nothing");
        assert_eq!(writing.boxes.len(), super::MAX_WRITING);
        assert!(writing.holds(&DeskBox::Thread(16)));
        assert!(!writing.holds(&DeskBox::Thread(17)), "past the cap");

        let one = DeskBox::Post("hide".into());
        writing.set(vec![one.clone()]);
        writing.hold_back(&one);
        assert!(writing.holds(&one) && !writing.wants(&one));
        writing.set(vec![one.clone()]);
        assert!(!writing.wants(&one), "still written in: held back");
        writing.set(Vec::new());
        writing.set(vec![one.clone()]);
        assert!(writing.wants(&one), "let go and written in anew");
    }

    /// Mission-132 c1: a post sent while its box's process still opens joins
    /// the conversation at once and goes by itself once it opened: the
    /// working line counts from the send and reads `불러오는 중` until then.
    #[test]
    fn a_post_sent_before_its_process_opened_waits_in_it_and_goes_once_it_opens() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        typing(&mut runtime, json!({}), true);
        let (seat, tag) = {
            let sent = orders(&received);
            let (seat, open) = opens(&sent)[0];
            (seat, open.tag)
        };
        let thread = post(&mut runtime, "hi");
        let sent = orders(&received);
        assert!(ends(&sent).is_empty() && opens(&sent).is_empty());
        assert!(
            matches!(&sent[..], [(at, SeatOrder::Send(send))] if *at == seat && send.thread == thread),
            "queued behind the open in the same seat"
        );
        let turn = live(&runtime)["threads"][thread.to_string()].clone();
        assert_eq!(turn["loading"], true, "불러오는 중");
        assert!(turn["sent_at_ms"].as_u64().unwrap() <= turn["started_at_ms"].as_u64().unwrap());
        assert_eq!(row(&runtime, thread)["state"], "waiting");
        assert_eq!(
            live(&runtime).get("opening"),
            None,
            "the box sent: no 준비 중"
        );
        let page = call(&mut runtime, json!({"read": {"thread": thread}})).unwrap();
        assert_eq!(
            page["head"]["text"], "hi",
            "the post is in the conversation"
        );

        opened(&mut runtime, seat, tag, "claude-ahead", 502);
        assert_eq!(
            live(&runtime)["threads"][thread.to_string()].get("loading"),
            None
        );
        assert_eq!(row(&runtime, thread)["state"], "thinking");
    }

    /// Mission-132 c1: a thread's box opens the thread's own session ahead
    /// of its reply, which goes in it; a thread already in a seat opens
    /// nothing more.
    #[test]
    fn typing_in_a_thread_s_box_loads_its_session_ahead_and_the_reply_goes_in_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        let thread = post(&mut runtime, "a");
        typing(&mut runtime, json!({"thread": thread}), true);
        assert!(opens(&orders(&received)).is_empty(), "already in its seat");
        answered_and_closed(&mut runtime, &received, thread);
        typing(&mut runtime, json!({"thread": thread}), false);
        typing(&mut runtime, json!({"thread": thread}), true);
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        assert_eq!(
            (open.thread, open.resume.as_deref()),
            (Some(thread), Some("claude-kept"))
        );
        let tag = open.tag;
        assert_eq!(live(&runtime)["opening"]["threads"], json!([thread]));
        assert_eq!(
            row(&runtime, thread)["state"],
            "done",
            "nothing was sent: no wait"
        );
        opened(&mut runtime, seat, tag, "claude-kept", 503);
        reply(&mut runtime, thread, "again");
        let sent = orders(&received);
        assert!(ends(&sent).is_empty() && opens(&sent).is_empty());
        assert!(
            matches!(&sent[..], [(at, SeatOrder::Send(send))] if *at == seat && send.thread == thread)
        );
    }

    /// The small window's box written in opens the hotkey conversation's
    /// own process ahead, its thread's, which its next message takes.
    #[test]
    fn typing_in_the_small_window_loads_the_hotkey_conversation_ahead_and_its_message_takes_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        let ask = |text: &str| json!({"send": {"text": text, "source": "hotkey"}});
        let thread = call(&mut runtime, ask("a")).unwrap()["thread"]
            .as_u64()
            .unwrap();
        answered_and_closed(&mut runtime, &received, thread);
        typing(&mut runtime, json!({"thread": thread}), true);
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        assert_eq!(open.thread, Some(thread));
        let tag = open.tag;
        opened(&mut runtime, seat, tag, "claude-kept", 503);
        call(&mut runtime, ask("again")).unwrap();
        let sent = orders(&received);
        assert!(ends(&sent).is_empty() && opens(&sent).is_empty());
        assert!(
            matches!(&sent[..], [(at, SeatOrder::Send(send))] if *at == seat && send.thread == thread)
        );
    }

    /// Mission-132 c2, engineering principle 14: every way a box stops
    /// being written in closes the seat it opened, and nothing the operator
    /// sent stops: the box cleared, its pick moved, its thread deleted, its
    /// open failed, and Hide Bot turned off.
    #[test]
    fn every_way_a_box_is_left_closes_the_seat_it_opened() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        let first = |received: &Receiver<Order>| {
            let sent = orders(received);
            opens(&sent).first().map(|(seat, open)| (*seat, open.tag))
        };

        // Cleared.
        typing(&mut runtime, json!({}), true);
        let (seat, _) = first(&received).expect("opened");
        typing(&mut runtime, json!({}), false);
        let sent = orders(&received);
        assert_eq!(ends(&sent), vec![seat]);
        assert_eq!(runtime.desk.seats.occupied(), 0);

        // Its pick moved: closed, and opened again in the new pick.
        typing(&mut runtime, json!({}), true);
        let (seat, _) = first(&received).expect("opened");
        event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "model": "opus"}),
        );
        let sent = orders(&received);
        assert_eq!(ends(&sent), vec![seat]);
        let again = opens(&sent);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].1.model.as_deref(), Some("opus"));
        typing(&mut runtime, json!({}), false);
        orders(&received);

        // Its thread deleted.
        let thread = post(&mut runtime, "a");
        answered_and_closed(&mut runtime, &received, thread);
        typing(&mut runtime, json!({"thread": thread}), true);
        let (seat, _) = first(&received).expect("opened");
        call(&mut runtime, json!({"delete": {"thread": thread}})).unwrap();
        assert_eq!(ends(&orders(&received)), vec![seat]);
        assert_eq!(runtime.desk.seats.occupied(), 0);

        // Its open failed: let go, told nothing, and not opened again until
        // the box is let go and written in anew.
        typing(&mut runtime, json!({}), true);
        let (seat, tag) = first(&received).expect("opened");
        report(
            &mut runtime,
            seat,
            SeatReport::OpenFailed {
                adapter: AdapterId::CLAUDE,
                error: hide_desk::session::OpenError::Failed("boom".into()),
                turn: tag,
            },
        );
        assert_eq!(runtime.desk.seats.occupied(), 0);
        event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "model": "sonnet"}),
        );
        assert!(
            opens(&orders(&received)).is_empty(),
            "the failed box waits for a new keystroke"
        );
        typing(&mut runtime, json!({}), true);
        assert!(
            opens(&orders(&received)).is_empty(),
            "still written in, by this window or another"
        );
        typing(&mut runtime, json!({}), false);
        typing(&mut runtime, json!({}), true);
        let (seat, _) = first(&received).expect("written in anew opens again");

        // Hide Bot turned off: nothing opens while it is off, and the box
        // still written in opens once it is on.
        event(&mut runtime, "desk_settings_set", json!({"enabled": false}));
        let sent = orders(&received);
        assert_eq!(ends(&sent), vec![seat]);
        assert_eq!(runtime.desk.seats.occupied(), 0);
        event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "model": "haiku"}),
        );
        assert!(opens(&orders(&received)).is_empty());

        // The window that wrote in it went (closed, reloaded or lost): the
        // daemon lets its boxes go.
        event(&mut runtime, "desk_settings_set", json!({"enabled": true}));
        let (seat, _) = first(&received).expect("on again: opened");
        writing(&mut runtime, &[]);
        assert_eq!(ends(&orders(&received)), vec![seat]);
        assert_eq!(runtime.desk.seats.occupied(), 0);

        // Let go while Hide Bot is off: on again, it opens nothing (review
        // round 2, N1).
        typing(&mut runtime, json!({}), true);
        first(&received).expect("opened");
        event(&mut runtime, "desk_settings_set", json!({"enabled": false}));
        writing(&mut runtime, &[]);
        event(&mut runtime, "desk_settings_set", json!({"enabled": true}));
        let sent = orders(&received);
        assert!(opens(&sent).is_empty(), "no window writes in it");
        assert_eq!(runtime.desk.seats.occupied(), 0);
    }

    /// Mission-132 (review round 1, S2 and O4): a box's process that would
    /// open otherwise now closes and opens again as it would: its bot edited
    /// (what it tells a new session), its thread switched to another
    /// profile. A thread's model or effort switched while its process opens
    /// reaches that process in order, as it does an ordinary seat's, and
    /// opens nothing more.
    #[test]
    fn a_box_s_process_opens_again_when_its_bot_or_profile_changes_and_takes_a_model_switch() {
        use super::super::profiles::tests::{listed, profile};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Tax", "agent": "claude"}}),
        )
        .unwrap();
        orders(&received);
        typing(&mut runtime, json!({"bot": "b1"}), true);
        let sent = orders(&received);
        let (seat, before) = opens(&sent)[0];
        let before = before.bot.clone();
        call(
            &mut runtime,
            json!({"bot_edit": {"id": "b1", "words": "Answer in tables."}}),
        )
        .unwrap();
        let sent = orders(&received);
        assert_eq!(ends(&sent), vec![seat], "the old brief's process closes");
        let again = opens(&sent);
        assert_eq!(again.len(), 1);
        assert_ne!(*again[0].1.bot, *before, "it opens with the edit");
        typing(&mut runtime, json!({"bot": "b1"}), false);
        orders(&received);

        // A thread's box, its session loading ahead.
        let thread = post(&mut runtime, "a");
        let seat = runtime.desk.seats.of(thread).unwrap();
        let tag = runtime.desk_turn_tag(seat).unwrap();
        opened_with(
            &mut runtime,
            seat,
            tag,
            "claude-kept",
            801,
            told("default", "high"),
        );
        done(&mut runtime, seat);
        runtime.desk_seat_close(seat, Close::Slept);
        orders(&received);
        typing(&mut runtime, json!({"thread": thread}), true);
        let sent = orders(&received);
        let (seat, _) = opens(&sent)[0];
        event(
            &mut runtime,
            "desk_select",
            json!({"thread": thread, "model": "opus"}),
        );
        let sent = orders(&received);
        assert!(
            matches!(&sent[..], [(at, SeatOrder::SetChoice { config_id, value })]
                if *at == seat && config_id == "model" && value == "opus"),
            "the model goes to the opening process: {}",
            sent.len()
        );

        listed(
            &mut runtime,
            vec![profile(AdapterId::CLAUDE, "p-work", "work")],
        );
        event(
            &mut runtime,
            "desk_select",
            json!({"thread": thread, "profile": "p-work"}),
        );
        let sent = orders(&received);
        assert_eq!(ends(&sent), vec![seat], "the old profile's process closes");
        let again = opens(&sent);
        assert_eq!(again.len(), 1);
        let open = again[0].1;
        assert_eq!(open.profile.target.profile.0, "p-work");
        assert_eq!(open.resume, None, "a new account loads no session");
        assert!(open.carried.is_none(), "history waits for the first prompt");
        reply(&mut runtime, thread, "continue");
        assert!(orders(&received).iter().any(|(_,order)| matches!(order,
            SeatOrder::Send(send) if send.thread == thread && send.fresh_words(&runtime).is_some_and(|words|words.contains("Operator: a"))
        )));
    }

    /// Mission-132 (verify round 2, S1): a thread whose body is on disk
    /// alone, as a saved idle thread's is after a restart, loads ahead on
    /// the daemon's `desk_typing` through the core's own dispatch, which
    /// reads the body off the lock; the body stays while its box is written
    /// in, a seat free or not, and goes once the box is let go and its seat
    /// closed.
    #[test]
    fn a_thread_whose_body_is_on_disk_alone_loads_ahead_through_the_core() {
        use std::sync::{Arc, Mutex};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 1);
        let thread = post(&mut runtime, "a");
        answered_and_closed(&mut runtime, &received, thread);
        runtime
            .desk
            .threads
            .changed_written(thread)
            .expect("a store keeps the thread")
            .wait(std::time::Duration::from_secs(10))
            .unwrap();
        runtime.desk.threads.drop_body(thread);
        assert!(runtime.desk.threads.body(thread).is_none(), "on disk alone");
        let shared = Arc::new(Mutex::new(runtime));
        let (core, _notifier) = crate::Core::for_runtime_fixture(Arc::clone(&shared));
        let told = |boxes: Value| {
            json!({"schema_version": 2, "kind": "desk_typing", "payload": {"boxes": boxes}})
                .to_string()
                .into_bytes()
        };
        core.dispatch_bytes(&told(json!([{"thread": thread}])));
        assert!(
            opens(&orders(&received)).is_empty(),
            "no room under a cap of one"
        );
        {
            let mut runtime = shared.lock().unwrap();
            runtime.compose_desk();
            assert!(
                runtime.desk.threads.body(thread).is_some(),
                "kept while written in"
            );
        }
        let cap = json!({"schema_version": 2, "kind": "desk_settings_set", "payload": {"threads_cap": 8}});
        core.dispatch_bytes(cap.to_string().as_bytes());
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        assert_eq!(
            (open.thread, open.resume.as_deref()),
            (Some(thread), Some("claude-kept")),
            "its session loads ahead"
        );
        core.dispatch_bytes(&told(json!([])));
        assert_eq!(ends(&orders(&received)), vec![seat]);
        let mut runtime = shared.lock().unwrap();
        runtime.compose_desk();
        assert!(
            runtime.desk.threads.body(thread).is_none(),
            "let go with its box"
        );
    }

    /// Mission-132 (review round 2, O4): a post that went in another pick
    /// than its box's process opened with, its pick moved with no fit run
    /// between, does not take that process: it closes, unused, and the post
    /// opens its own; the box opens nothing more for it.
    #[test]
    fn a_post_in_another_pick_than_its_box_opened_with_closes_that_process_and_opens_its_own() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        typing(&mut runtime, json!({}), true);
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        assert_eq!(open.model, None);
        runtime.desk.stored.selection.model = Some("opus".into());
        let thread = post(&mut runtime, "hi");
        let sent = orders(&received);
        let end = sent
            .iter()
            .position(|(at, order)| *at == seat && matches!(order, SeatOrder::End))
            .expect("the box's process closes, unused");
        let send = sent
            .iter()
            .position(|(_, order)| matches!(order, SeatOrder::Send(send) if send.thread == thread && send.model.as_deref() == Some("opus")))
            .expect("the post goes in its own pick");
        assert!(end < send, "closed before the post opens its own");
        assert!(opens(&sent).is_empty(), "the box opens nothing more");
    }

    /// Mission-132 (review round 1, O4): a box's process that ended before
    /// any message came lets its box go, and the post then opens its own; an
    /// open that failed after a post took it leaves the post's turn in its
    /// seat, where the runner opens the post's own process.
    #[test]
    fn a_post_whose_box_s_process_ended_or_failed_opens_its_own() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        typing(&mut runtime, json!({}), true);
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        let tag = open.tag;
        opened(&mut runtime, seat, tag, "claude-ahead", 601);
        report(
            &mut runtime,
            seat,
            SeatReport::Ended {
                cause: EndCause::Crashed,
                detail: None,
                turn: None,
                grant: 601,
            },
        );
        assert_eq!(runtime.desk.seats.occupied(), 0);
        assert_eq!(live(&runtime).get("opening"), None);
        let thread = post(&mut runtime, "hi");
        let sent = orders(&received);
        assert!(opens(&sent).is_empty(), "the box opens nothing more");
        assert!(
            matches!(&sent[..], [(_, SeatOrder::Send(send))] if send.thread == thread),
            "the post opens its own"
        );

        typing(&mut runtime, json!({}), false);
        typing(&mut runtime, json!({}), true);
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        let tag = open.tag;
        let second = post(&mut runtime, "again");
        let orders_sent = orders(&received);
        assert!(orders_sent.iter().any(|(_,order)| matches!(order, SeatOrder::Send(send) if send.thread == second && send.carried.is_some())));
        report(
            &mut runtime,
            seat,
            SeatReport::OpenFailed {
                adapter: AdapterId::CLAUDE,
                error: hide_desk::session::OpenError::Failed("boom".into()),
                turn: tag,
            },
        );
        assert_eq!(
            runtime.desk.seats.of(second),
            Some(seat),
            "the post keeps its seat and its turn"
        );
        assert!(orders(&received).is_empty());
        assert_eq!(live(&runtime).get("opening"), None);
    }

    /// Mission-132 c2: deleting a bot closes the seat its box opened, as the
    /// bot's.
    #[test]
    fn deleting_a_bot_closes_the_seat_its_box_opened() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Tax", "agent": "claude"}}),
        )
        .unwrap();
        orders(&received);
        typing(&mut runtime, json!({"bot": "b1"}), true);
        let sent = orders(&received);
        let (seat, open) = opens(&sent)[0];
        assert_eq!(
            open.bot.made.as_deref(),
            Some("b1"),
            "it opens in the bot's folder"
        );
        call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
        assert_eq!(ends(&orders(&received)), vec![seat]);
        assert_eq!(runtime.desk.seats.occupied(), 0);
        event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "model": "haiku"}),
        );
        assert!(
            opens(&orders(&received)).is_empty(),
            "the gone bot's box opens nothing"
        );
    }

    /// Mission-132, engineering principle 15: a box opens its process only
    /// while another empty seat stays for a post sent meanwhile, and opens
    /// once a seat frees.
    #[test]
    fn a_box_opens_nothing_in_the_last_empty_seat_and_opens_once_one_frees() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 3);
        let a = post(&mut runtime, "a");
        post(&mut runtime, "b");
        orders(&received);
        typing(&mut runtime, json!({}), true);
        assert!(
            opens(&orders(&received)).is_empty(),
            "one seat left: a post's"
        );
        let seat = runtime.desk.seats.of(a).unwrap();
        let tag = runtime.desk_turn_tag(seat).unwrap();
        opened(&mut runtime, seat, tag, "claude-a", 601);
        done(&mut runtime, seat);
        runtime.desk_seat_close(seat, Close::Slept);
        orders(&received);
        typing(&mut runtime, json!({}), true);
        assert_eq!(opens(&orders(&received)).len(), 1, "a seat freed");
    }

    /// Mission-132 c2: a resting seat closes once the session sleep setting
    /// passed, its thread's conversation reads as before and its next
    /// message loads its session in a new process; with sleep off it never
    /// closes, and a box left that long lets go of its writing too.
    #[test]
    fn a_resting_seat_closes_after_the_sleep_setting_and_never_when_off() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        let thread = post(&mut runtime, "a");
        let seat = runtime.desk.seats.of(thread).unwrap();
        let tag = runtime.desk_turn_tag(seat).unwrap();
        opened(&mut runtime, seat, tag, "claude-kept", 701);
        done(&mut runtime, seat);
        orders(&received);
        let rested = runtime.desk.seats.get(seat).unwrap().quiet_since_ms;

        runtime.snapshot.ui_state.agent_sleep_after_hours = None;
        assert!(!runtime.desk_sleep_seats(rested + 72 * HOUR), "off: never");
        assert!(ends(&orders(&received)).is_empty());

        runtime.snapshot.ui_state.agent_sleep_after_hours = Some(12);
        assert!(!runtime.desk_sleep_seats(rested + 12 * HOUR - 1));
        assert!(runtime.desk_sleep_seats(rested + 12 * HOUR));
        assert_eq!(ends(&orders(&received)), vec![seat]);
        assert_eq!(runtime.desk.seats.of(thread), None);
        assert_eq!(
            row(&runtime, thread)["state"],
            "done",
            "it rests, not stopped"
        );
        let page = call(&mut runtime, json!({"read": {"thread": thread}})).unwrap();
        assert_eq!(page["head"]["text"], "a");

        reply(&mut runtime, thread, "again");
        let sent = orders(&received);
        let send = sent
            .iter()
            .find_map(|(_, order)| match order {
                SeatOrder::Send(send) => Some(send),
                _ => None,
            })
            .expect("the reply goes");
        assert_eq!(
            send.resume.as_deref(),
            Some("claude-kept"),
            "its session loads again"
        );

        // A seat whose box is written in stays however long it rested, a
        // thread's and one opened ahead of a post; Off or not.
        let seat = runtime.desk.seats.of(thread).unwrap();
        done(&mut runtime, seat);
        typing(&mut runtime, json!({"thread": thread}), true);
        typing(&mut runtime, json!({}), true);
        let sent = orders(&received);
        let (preload, _) = opens(&sent)[0];
        let since = runtime.desk.seats.get(preload).unwrap().quiet_since_ms;
        runtime.snapshot.ui_state.agent_sleep_after_hours = Some(1);
        assert!(!runtime.desk_sleep_seats(since + 48 * HOUR));
        assert!(ends(&orders(&received)).is_empty());
        runtime.snapshot.ui_state.agent_sleep_after_hours = None;
        assert!(!runtime.desk_sleep_seats(since + 480 * HOUR));
        typing(&mut runtime, json!({"thread": thread}), false);
        runtime.snapshot.ui_state.agent_sleep_after_hours = Some(1);
        assert!(runtime.desk_sleep_seats(since + 48 * HOUR));
        assert_eq!(ends(&orders(&received)), vec![seat], "let go: it sleeps");
        assert_eq!(runtime.desk.seats.of_post("hide", None), Some(preload));
    }

    /// Seat `seat`'s record says its agent runs `pieces` of work in the
    /// background, or proves that it runs none (`idle`).
    fn runs(runtime: &mut Runtime, seat: usize, pieces: u32, idle: bool) {
        let grant = runtime.desk.seats.get(seat).unwrap().grant.unwrap();
        let work = crate::model::DeskRunningWork {
            background: pieces,
            ..Default::default()
        };
        report(runtime, seat, SeatReport::Running { grant, work, idle });
    }

    /// A seat its record proves nothing runs in closes after half an hour
    /// whatever hours the sleep setting says, and one that runs work, or that
    /// nothing is proven of, only after those hours; off closes neither, and
    /// one whose box is written in stays.
    #[test]
    fn a_seat_with_nothing_running_closes_after_half_an_hour_and_any_other_after_the_setting() {
        const HALF: u64 = HOUR / 2;
        for hours in [1_u32, 12, 24] {
            let setting = u64::from(hours) * HOUR;
            for (says, closes_after) in [
                (Some((0, true)), HALF),
                (Some((1, false)), setting),
                (Some((0, false)), setting),
                (None, setting),
            ] {
                let root = tempfile::tempdir().unwrap();
                let (mut runtime, received) = seated(root.path(), 8);
                let thread = post(&mut runtime, "a");
                let seat = runtime.desk.seats.of(thread).unwrap();
                let tag = runtime.desk_turn_tag(seat).unwrap();
                opened(&mut runtime, seat, tag, "claude-kept", 701);
                done(&mut runtime, seat);
                if let Some((pieces, idle)) = says {
                    runs(&mut runtime, seat, pieces, idle);
                }
                orders(&received);
                let held = runtime.desk.seats.get(seat).unwrap();
                let rested = held.idle_since_ms.unwrap_or(held.quiet_since_ms);

                runtime.snapshot.ui_state.agent_sleep_after_hours = None;
                assert!(!runtime.desk_sleep_seats(rested + 72 * HOUR), "off: never");
                runtime.snapshot.ui_state.agent_sleep_after_hours = Some(hours);
                typing(&mut runtime, json!({"thread": thread}), true);
                assert!(!runtime.desk_sleep_seats(rested + 72 * HOUR), "written in");
                typing(&mut runtime, json!({"thread": thread}), false);
                assert!(
                    !runtime.desk_sleep_seats(rested + closes_after - 1),
                    "{says:?} of {hours} h: too early"
                );
                assert!(ends(&orders(&received)).is_empty());
                assert!(
                    runtime.desk_sleep_seats(rested + closes_after),
                    "{says:?} of {hours} h"
                );
                assert_eq!(ends(&orders(&received)), vec![seat]);
            }
        }
    }

    /// Work that ended long after its turn leaves the agent half an hour to
    /// wake and tell of it: rest counts from when nothing runs, not from the
    /// turn before.
    #[test]
    fn a_seat_whose_work_just_ended_rests_from_then() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 8);
        let thread = post(&mut runtime, "a");
        let seat = runtime.desk.seats.of(thread).unwrap();
        let tag = runtime.desk_turn_tag(seat).unwrap();
        opened(&mut runtime, seat, tag, "claude-kept", 701);
        done(&mut runtime, seat);
        runs(&mut runtime, seat, 1, false);
        // The turn ended forty minutes ago.
        let held = runtime.desk.seats.get_mut(seat).unwrap();
        held.quiet_since_ms -= 40 * 60 * 1000;
        runs(&mut runtime, seat, 0, true);
        orders(&received);
        let ended = runtime.desk.seats.get(seat).unwrap().idle_since_ms;
        let ended = ended.expect("nothing runs");
        runtime.snapshot.ui_state.agent_sleep_after_hours = Some(12);
        assert!(!runtime.desk_sleep_seats(ended), "its work just ended");
        assert!(!runtime.desk_sleep_seats(ended + HOUR / 2 - 1));
        assert!(runtime.desk_sleep_seats(ended + HOUR / 2));
        assert_eq!(ends(&orders(&received)), vec![seat]);
    }

    /// Mission-132 c1: a post that waited for a seat counts its working
    /// line from when it was sent, not from when its seat freed.
    #[test]
    fn a_post_that_waited_for_a_seat_counts_from_its_send() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = seated(root.path(), 1);
        let a = post(&mut runtime, "a");
        let b = post(&mut runtime, "b");
        assert_eq!(row(&runtime, b)["wait"], 1);
        runtime.desk.threads.body_mut(b).unwrap().queued[0].at_ms = 1_000;
        let seat = runtime.desk.seats.of(a).unwrap();
        let tag = runtime.desk_turn_tag(seat).unwrap();
        opened(&mut runtime, seat, tag, "claude-a", 801);
        orders(&received);
        done(&mut runtime, seat);
        let turn = live(&runtime)["threads"][b.to_string()].clone();
        assert_eq!(turn["sent_at_ms"], 1_000);
        assert!(turn["started_at_ms"].as_u64().unwrap() > 1_000);
        assert_eq!(turn["loading"], true, "b's own process opens");
    }
}
