//! A seat opened while its box is written in (mission-132, ADR 0066, A seat
//! ahead of its post): the operator's first keystroke in a thread's box, or
//! in a bot's box for a new post, tells the core (`desk_typing`), and the
//! core opens that box's process in the background so the post finds it
//! ready. The core keeps which boxes are written in ([`Writing`]) and one
//! fit step in `desk_dispatch` keeps the seats to it: it closes a preload
//! whose box is no longer written in or whose pick moved on, and opens one
//! for each box that has none while the seats leave room
//! (`Seats::preload_room`). A message from its box hands the seat to its
//! thread as its ordinary seat (`desk_preload_sent`). A seat of any kind
//! that rested past the session sleep setting closes on the minute
//! (`desk_sleep_seats`).

use std::collections::VecDeque;

use serde::Deserialize;
use serde_json::json;

use super::super::Runtime;
use super::seat::{self, SeatOrder};
use super::seats::{Close, Preload};
use super::worker::Order;
use crate::model::{DESK_THREADS_CAP_MAX, DeskAgentState, DeskHostState, DeskSelection};

/// A box the operator writes in: a thread's reply box, or a bot's box for a
/// new post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::runtime::desk) enum DeskBox {
    Thread(u64),
    Post(String),
}

/// The boxes written in, at most [`MAX_WRITING`].
///
/// - Counts: each box a window said it started writing in and has not said
///   it left, sent from or cleared; in memory only, so after a restart a box
///   counts again once a window starts writing in it anew.
/// - Past it: the box that started longest ago goes, and its preload closes
///   at the next fit, so the newest writing keeps its seat.
const MAX_WRITING: usize = 2 * DESK_THREADS_CAP_MAX as usize;

/// The boxes being written in, oldest first, each with when it started.
#[derive(Default)]
pub(in crate::runtime::desk) struct Writing {
    boxes: VecDeque<(DeskBox, u64)>,
}

impl Writing {
    /// Box `of` is written in from `at_ms`; whether that is new.
    fn start(&mut self, of: DeskBox, at_ms: u64) -> bool {
        if self.holds(&of) {
            return false;
        }
        if self.boxes.len() == MAX_WRITING
            && let Some((dropped, _)) = self.boxes.pop_front()
        {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.writing_dropped",
                "box": box_name(&dropped),
            }));
        }
        self.boxes.push_back((of, at_ms));
        true
    }

    /// Box `of` is no longer written in; whether it was.
    pub(in crate::runtime::desk) fn stop(&mut self, of: &DeskBox) -> bool {
        let before = self.boxes.len();
        self.boxes.retain(|(held, _)| held != of);
        self.boxes.len() != before
    }

    fn holds(&self, of: &DeskBox) -> bool {
        self.boxes.iter().any(|(held, _)| held == of)
    }

    /// Lets go of every box that started before `before_ms`.
    fn expire(&mut self, before_ms: u64) {
        self.boxes.retain(|(_, since)| *since >= before_ms);
    }

    pub(in crate::runtime::desk) fn clear(&mut self) {
        self.boxes.clear();
    }
}

/// How a box is named in the log: a thread by number, a bot's box by its id.
fn box_name(of: &DeskBox) -> serde_json::Value {
    match of {
        DeskBox::Thread(thread) => json!({"thread": thread}),
        DeskBox::Post(bot) => json!({"bot": bot}),
    }
}

/// `desk_typing`: the operator started writing in a box (`typing`), or
/// cleared it or left it. A thread's box names its thread; a bot's box for a
/// new post names its bot, none being the default bot.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::runtime) struct TypingPayload {
    #[serde(default)]
    thread: Option<u64>,
    #[serde(default)]
    bot: Option<String>,
    typing: bool,
}

/// What a box's process opens with now: the thread it opens for (none for a
/// new post), its bot and its pick.
struct Wanted {
    thread: Option<u64>,
    bot: String,
    pick: DeskSelection,
}

impl Runtime {
    /// A window's `desk_typing`; whether the writing changed. What it opens
    /// or closes is the fit step's, which runs after every event.
    pub(in crate::runtime::desk) fn desk_typing(&mut self, payload: TypingPayload) -> bool {
        let of = match (payload.thread, payload.bot) {
            (Some(thread), None) => DeskBox::Thread(thread),
            (None, bot) => match self.desk.bots.live(bot.as_deref()) {
                Ok(bot) => DeskBox::Post(bot.id.clone()),
                Err(code) => return super::refused(code),
            },
            (Some(_), Some(_)) => return super::refused("invalid_request"),
        };
        if let DeskBox::Thread(thread) = of
            && self.desk.threads.line(thread).is_none()
        {
            return super::refused("thread_not_found");
        }
        if payload.typing {
            self.desk.writing.start(of, crate::links::now_ms())
        } else {
            self.desk.writing.stop(&of)
        }
    }

    /// A message from box `of` came for thread `thread`: the box is no
    /// longer written in, and the seat it opened becomes its thread's
    /// ordinary seat, a new post's taking it for its new thread when its
    /// bot's box opened it with the pick the post took. Run before the
    /// fit, so it never closes a seat a message is about to use.
    pub(in crate::runtime::desk) fn desk_preload_sent(&mut self, of: DeskBox, thread: u64) {
        self.desk.writing.stop(&of);
        let seat = match &of {
            DeskBox::Thread(number) => self.desk.seats.of(*number),
            DeskBox::Post(bot) => self.desk.seats.of_post(bot),
        };
        let Some(seat) = seat else {
            return;
        };
        let pick = self.desk.threads.line(thread).map(|line| DeskSelection {
            agent: line.agent,
            model: line.model.clone(),
            effort: line.effort.clone(),
            profile: line.profile.clone(),
        });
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
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.seat_started",
            "seat": seat,
            "thread": thread,
            "preloaded": true,
        }));
    }

    /// Bot `bot` is being deleted: its boxes, its new post's and its
    /// threads', are written in no more, and the seats they opened ahead of
    /// a post close as the bot's (PRD Hide Bot 2 B28).
    pub(in crate::runtime::desk) fn desk_preloads_leave_bot(&mut self, bot: &str) {
        let of_bot = |of: &DeskBox| match of {
            DeskBox::Post(owner) => owner == bot,
            DeskBox::Thread(thread) => self
                .desk
                .threads
                .line(*thread)
                .is_some_and(|line| line.bot.as_deref() == Some(bot)),
        };
        let boxes: Vec<DeskBox> = self
            .desk
            .writing
            .boxes
            .iter()
            .map(|(of, _)| of.clone())
            .filter(|of| of_bot(of))
            .collect();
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
        for of in &boxes {
            self.desk.writing.stop(of);
        }
        for seat in seats {
            self.desk_seat_close(seat, Close::BotDeleted);
        }
        self.compose_desk_live();
    }

    /// The fit step's first half, at the head of `desk_dispatch`: closes
    /// each seat opened ahead of a post whose box is no longer written in or
    /// would open another process now (its thread's profile switched, its
    /// bot's pick moved, its agent is not ready, Hide Bot cannot take its
    /// post). Whether a seat closed.
    pub(in crate::runtime::desk) fn desk_preloads_settle(&mut self) -> bool {
        let stale: Vec<usize> = self
            .desk
            .seats
            .iter()
            .filter(|(_, held)| held.turn.is_none())
            .filter_map(|(seat, held)| {
                let preload = held.preload.as_ref()?;
                let kept = self.desk.writing.holds(&preload.for_box)
                    && self
                        .desk_preload_wanted(&preload.for_box)
                        .is_some_and(|wanted| self.desk_preload_serves(held, preload, &wanted));
                (!kept).then_some(seat)
            })
            .collect();
        for seat in &stale {
            self.desk_seat_close(*seat, Close::Abandoned);
        }
        if stale.is_empty() {
            return false;
        }
        self.compose_desk_live();
        true
    }

    /// The fit step's second half, at the end of `desk_dispatch`, once every
    /// message that can go took its seat: opens the process of each box
    /// written in that has none, oldest first, while the seats leave room
    /// (`Seats::preload_room`). Whether a seat opened.
    pub(in crate::runtime::desk) fn desk_preloads_open(&mut self) -> bool {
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
            .map(|(of, _)| of.clone())
            .collect();
        let mut opened = false;
        for of in boxes {
            let seated = match &of {
                DeskBox::Thread(thread) => self.desk.seats.of(*thread).is_some(),
                DeskBox::Post(bot) => self.desk.seats.of_post(bot).is_some(),
            };
            if seated {
                continue;
            }
            let Some(wanted) = self.desk_preload_wanted(&of) else {
                continue;
            };
            let cap = self.desk.stored.settings.threads_cap;
            let Some(seat) = self.desk.seats.preload_room(cap, line_waits) else {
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
        if !self.desk.stored.settings.enabled || self.desk.threads.unreadable() {
            return None;
        }
        let wanted = match of {
            DeskBox::Thread(thread) => {
                let (line, _) = self.desk.threads.parts(*thread)?;
                if self.desk.bots.leaving(line.bot.as_deref())
                    || line.stopped.is_some()
                    || line.line_since_ms.is_some()
                    || self.desk_thread_blocked(line).is_some()
                {
                    return None;
                }
                Wanted {
                    thread: Some(*thread),
                    bot: self.desk.bots.owner(line.bot.as_deref()).to_owned(),
                    pick: DeskSelection {
                        agent: line.agent,
                        model: line.model.clone(),
                        effort: line.effort.clone(),
                        profile: line.profile.clone(),
                    },
                }
            }
            DeskBox::Post(bot) => {
                let bot = self.desk.bots.live(Some(bot)).ok()?.id.clone();
                let pick = self.desk_selection(&bot).clone();
                Wanted {
                    thread: None,
                    bot,
                    pick,
                }
            }
        };
        let agent = wanted.pick.agent?;
        let profile = wanted.pick.profile.as_deref();
        let ready = self.desk_agent_state(agent) == DeskAgentState::Ready
            && !self
                .desk
                .sign_in_refused
                .contains(&(agent, profile.map(str::to_owned)))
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
    /// post in the same pick.
    fn desk_preload_serves(
        &self,
        held: &super::seats::Seat,
        preload: &Preload,
        wanted: &Wanted,
    ) -> bool {
        match wanted.thread {
            Some(thread) => held.thread == Some(thread) && held.profile == wanted.pick.profile,
            None => preload.pick.as_ref() == Some(&wanted.pick),
        }
    }

    /// Opens box `of`'s process in empty seat `seat`, as its first message's
    /// turn would open it, with no words sent.
    fn desk_preload_start(&mut self, seat: usize, of: DeskBox, wanted: Wanted) {
        let Wanted { thread, bot, pick } = wanted;
        let Some(agent) = pick.agent else {
            return;
        };
        let (carried, resume, retell, known) =
            match thread.and_then(|thread| self.desk.threads.parts(thread)) {
                Some((line, body)) => (
                    body.conversation.carried(),
                    line.session.clone(),
                    line.session.is_some()
                        && line.guide.as_deref() != Some(hide_desk::instructions_digest().as_str()),
                    line.profile_name.clone(),
                ),
                None => (None, None, false, None),
            };
        let recent = self.desk_bot_recent_threads(&bot, thread);
        let request = self.desk_launch_request(agent, pick.profile.as_deref(), known.as_deref());
        let made = self.desk_bot_seat_of(&bot);
        self.desk.next_tag += 1;
        let tag = self.desk.next_tag;
        let node = self.own_node();
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        held.thread = thread;
        held.profile = pick.profile.clone();
        held.preload = Some(Preload {
            for_box: of.clone(),
            pick: thread.is_none().then(|| pick.clone()),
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
                carried,
                recent,
                resume,
                retell,
                model: pick.model,
                effort: pick.effort,
                profile: Box::new(request),
                node,
                ends: 0,
                bot: Box::new(made),
            })),
        ));
    }

    /// The open a preload ordered failed, or its process ended before any
    /// message came: the seat lets the box go, which is written in no longer,
    /// so the next keystroke after the box is cleared opens it again; the
    /// operator is told nothing, since nothing of theirs was sent, and a
    /// message sent meanwhile opens its own process and says its own failure
    /// (design principle 13).
    pub(in crate::runtime::desk) fn desk_preload_failed(&mut self, seat: usize, why: &str) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        held.opening = None;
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
        self.desk.writing.stop(&preload.for_box);
        if let Some(thread) = thread {
            self.desk.threads.line_changed(thread);
        }
    }

    /// Closes every seat that rested past the session sleep setting
    /// (`agent_sleep_after_hours`, mission-132), the minute decision's
    /// part for Hide Bot, never while it is Off: a thread's seat gives its
    /// process up and loads its session on its next message (D-08), and a
    /// box written in that long lets go of its preload and of its writing.
    /// Whether anything closed.
    pub(crate) fn desk_sleep_seats(&mut self, now_ms: u64) -> bool {
        let Some(hours) = self.snapshot.ui_state.agent_sleep_after_hours else {
            return false;
        };
        if self.desk.worker.is_none() {
            return false;
        }
        let after_ms = u64::from(hours) * 60 * 60 * 1000;
        self.desk.writing.expire(now_ms.saturating_sub(after_ms));
        let keeps = |thread: u64| {
            self.desk
                .threads
                .line(thread)
                .is_some_and(|line| self.desk_goes(line))
        };
        let rested = self.desk.seats.rested(after_ms, now_ms, keeps);
        for seat in &rested {
            if let Some(preload) = self
                .desk
                .seats
                .get(*seat)
                .and_then(|held| held.preload.clone())
            {
                self.desk.writing.stop(&preload.for_box);
            }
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
            if held.turn.is_some() || held.host.open {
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

    use super::super::seat::{Open, SeatOrder, SeatReport, TurnOutcome};
    use super::super::seats::Close;
    use super::super::tests::event;
    use super::super::thread_call::tests::{call, rows, started};
    use super::super::worker::{Order, Report};
    use crate::desk::AdapterId;
    use crate::runtime::Runtime;
    use hide_desk::session::{Choice, Choices};

    const HOUR: u64 = 60 * 60 * 1000;

    /// A Desk with `cap` seats, on Claude.
    fn seated(root: &std::path::Path, cap: u8) -> (Runtime, Receiver<Order>) {
        let (mut runtime, received) = started(root);
        runtime.desk.stored.settings.threads_cap = cap;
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

    fn typing(runtime: &mut Runtime, of: Value, typing: bool) {
        let mut payload = of;
        payload["typing"] = json!(typing);
        event(runtime, "desk_typing", payload);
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
        runtime.desk_report(Report::Choices {
            adapter: AdapterId::CLAUDE,
            choices: told("default", "medium"),
        });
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

    /// Mission-132, engineering principle 15: the boxes written in stay at
    /// 16; the one written in longest ago goes for a new one, a box already
    /// held is not counted twice, and the newest stay.
    #[test]
    fn the_boxes_written_in_keep_the_newest_sixteen() {
        let mut writing = super::Writing::default();
        for thread in 1..=16 {
            assert!(writing.start(super::DeskBox::Thread(thread), thread));
        }
        assert!(!writing.start(super::DeskBox::Thread(16), 99), "held once");
        assert!(writing.start(super::DeskBox::Post("hide".into()), 17));
        assert_eq!(writing.boxes.len(), super::MAX_WRITING);
        assert!(!writing.holds(&super::DeskBox::Thread(1)), "the oldest went");
        assert!(writing.holds(&super::DeskBox::Thread(2)));
        assert!(writing.holds(&super::DeskBox::Post("hide".into())));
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

        // Its open failed: let go, told nothing, and not opened again by
        // the next event.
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
        let (seat, _) = first(&received).expect("a new keystroke opens again");

        // Hide Bot turned off.
        event(&mut runtime, "desk_settings_set", json!({"enabled": false}));
        let sent = orders(&received);
        assert_eq!(ends(&sent), vec![seat]);
        assert_eq!(runtime.desk.seats.occupied(), 0);
        assert!(runtime.desk.writing.boxes.is_empty());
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
        assert!(runtime.desk.writing.boxes.is_empty());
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

        // A box written in and left that long.
        let seat = runtime.desk.seats.of(thread).unwrap();
        done(&mut runtime, seat);
        typing(&mut runtime, json!({}), true);
        let sent = orders(&received);
        let (preload, _) = opens(&sent)[0];
        let since = runtime.desk.seats.get(preload).unwrap().quiet_since_ms;
        runtime.snapshot.ui_state.agent_sleep_after_hours = Some(1);
        assert!(runtime.desk_sleep_seats(since + HOUR));
        let sent = orders(&received);
        assert!(ends(&sent).contains(&preload));
        assert!(
            opens(&sent).is_empty(),
            "the box left that long opens nothing again"
        );
        assert!(runtime.desk.writing.boxes.is_empty());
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
