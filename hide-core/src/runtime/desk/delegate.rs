//! The conversation uses the ordinary post, seat, stop and letter paths.
//! Only the running conversation can attach new work to its own reply.
use crate::delivery::Actor;
use crate::desk::Initial;
use crate::model::{DeskItem, DeskReplyState, DeskThreadCommand, DeskThreadOpener, OldSteps};
use crate::runtime::Runtime;
use crate::workspace_control::Caller;
use serde_json::{Value, json};

impl Runtime {
    pub(in crate::runtime) fn desk_require_work_thread(&self, actor: &Actor) -> Result<(), String> {
        if actor
            .desk_thread_on(self.node.as_str())
            .and_then(|n| self.desk.threads.line(n))
            .is_some_and(|line| line.is_conversation())
        {
            return Err("desk_open_thread".into());
        }
        Ok(())
    }

    fn own_work(&self, room: u64, target: u64) -> Result<(), String> {
        let source = self
            .desk
            .threads
            .line(room)
            .ok_or("desk_conversation_only")?;
        let line = self.desk.threads.line(target).ok_or("thread_not_found")?;
        if !source.is_conversation()
            || line.bot != source.bot
            || line.source.is_some()
            || matches!(line.opener, DeskThreadOpener::Connection { .. })
        {
            return Err("thread_not_found".into());
        }
        Ok(())
    }

    // A thread need never have spawned a session (and hence have no
    // registration). Resolve the canonical local address for sends only.
    pub(in crate::runtime) fn desk_letter_to_work(
        &self,
        actor: &Actor,
        key: &str,
    ) -> Result<Option<Actor>, String> {
        let Some(room) = actor.desk_thread_on(self.node.as_str()).filter(|n| {
            self.desk
                .threads
                .line(*n)
                .is_some_and(|line| line.is_conversation())
        }) else {
            return Ok(None);
        };
        let Some(digits) = key.strip_prefix("hide:thread:") else {
            return Ok(None);
        };
        let n = digits.parse().map_err(|_| "thread_not_found")?;
        let recipient = Actor::desk_thread(n, self.node.as_str());
        if recipient.pane_id != key {
            return Err("thread_not_found".into());
        }
        self.own_work(room, n)?;
        Ok(Some(recipient))
    }

    fn work_turn(&self, device: &str, caller: &str) -> Result<(usize, &super::Turn), String> {
        let Caller::Desk { grant } = Caller::parse(caller) else {
            return Err("desk_conversation_only".into());
        };
        self.desk_authority(device, grant)?;
        let seat = self.desk.seats.granted(grant).ok_or("desk_not_running")?;
        let turn = self
            .desk
            .seats
            .get(seat)
            .and_then(|held| held.turn.as_ref())
            .ok_or("desk_not_running")?;
        if !self
            .desk
            .threads
            .line(turn.thread)
            .is_some_and(|line| line.is_conversation())
        {
            return Err("desk_conversation_only".into());
        }
        Ok((seat, turn))
    }

    // Only a turn carrying operator input can start another return trip.
    // A prompt that also carries earlier results still has that input.
    fn work_message(turn: &super::Turn) -> Result<u64, &'static str> {
        turn.message.ok_or("desk_conversation_only")
    }

    // A new topic is the operator's to ask for: an automation's or an
    // outside writer's post in the room never starts one (mission-163).
    fn operator_message(&self, turn: &super::Turn) -> Result<(), &'static str> {
        let message = Self::work_message(turn)?;
        let body = self
            .desk
            .threads
            .body(turn.thread)
            .ok_or("desk_conversation_unreadable")?;
        match body
            .conversation
            .items
            .iter()
            .find(|item| item.id() == message)
        {
            Some(DeskItem::User { author, .. }) if author.is_operator() => Ok(()),
            _ => Err("desk_topic_operator_only"),
        }
    }

    pub(in crate::runtime) fn desk_check_work_request(
        &self,
        device: &str,
        caller: &str,
        sender: &Actor,
        recipient: &Actor,
    ) -> Result<(), String> {
        let node = self.node.as_str();
        if sender
            .desk_thread_on(node)
            .is_some_and(|room| self.desk.threads.exempt(room))
            && recipient.desk_thread_on(node).is_some()
        {
            let (_, turn) = self.work_turn(device, caller)?;
            Self::work_message(turn)?;
        }
        Ok(())
    }

    pub(crate) fn desk_prepare_work(
        &self,
        device: &str,
        caller: &str,
        command: &DeskThreadCommand,
    ) -> Result<impl FnOnce() -> Result<(u64, Initial), String> + use<>, String> {
        if !command.valid() {
            return Err("invalid_request".into());
        }
        let (_, turn) = self.work_turn(device, caller)?;
        let tag = turn.tag;
        let load = match command {
            DeskThreadCommand::Open { .. } => {
                let message = Self::work_message(turn)?;
                Some(
                    self.desk
                        .threads
                        .body(turn.thread)
                        .ok_or("desk_conversation_unreadable")?
                        .initial(Some(message), false),
                )
            }
            DeskThreadCommand::Stop { thread } => {
                self.own_work(turn.thread, *thread)?;
                None
            }
            DeskThreadCommand::Topic {} => {
                self.operator_message(turn)?;
                None
            }
            _ => return Err("invalid_request".into()),
        };
        let dir = self.desk.threads.dir();
        Ok(move || {
            Ok((
                tag,
                load.map(|load| load(dir.as_deref()))
                    .transpose()?
                    .unwrap_or_default(),
            ))
        })
    }

    /// Called only after admission. Save the room before the new thread
    /// and its index, just as for an operator's direct post.
    pub(super) fn desk_work_anchor(&mut self, room: u64) -> Result<u64, &'static str> {
        let seat = self.desk.seats.of(room).ok_or("desk_not_running")?;
        let turn = self
            .desk
            .seats
            .get_mut(seat)
            .and_then(|seat| seat.turn.as_mut())
            .ok_or("desk_not_running")?;
        if let Some(id) = turn.anchor {
            return Ok(id);
        }
        let agent = turn.agent;
        let at_ms = turn.started_at_ms;
        // Even if this process ends before the first word, the
        // origin has a real address in the conversation.
        let body = self
            .desk
            .threads
            .body_mut(room)
            .ok_or("desk_conversation_unreadable")?;
        let anchor = body.conversation.next_id();
        turn.anchor = Some(anchor);
        body.conversation.push(DeskItem::Reply {
            id: anchor,
            agent,
            text: String::new(),
            at_ms,
            state: DeskReplyState::Stopped,
            mission_wake: false,
            thought_ms: None,
            end: None,
            lines: vec![],
            lines_cut: 0,
            compactions: vec![],
            steps: OldSteps,
            mentions: vec![],
            missions: vec![],
            automations: vec![],
            files: vec![],
        });
        self.desk.threads.save_body(room);
        Ok(anchor)
    }

    pub(crate) fn desk_apply_work(
        &mut self,
        device: &str,
        caller: &str,
        command: &DeskThreadCommand,
        (tag, initial): (u64, Initial),
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let (_, turn) = self.work_turn(device, caller)?;
        if turn.tag != tag {
            return Err("desk_not_running".into());
        }
        let room = turn.thread;
        let thread = match command {
            DeskThreadCommand::Open { brief, intent } => {
                let line = self.desk.threads.line(room).ok_or("desk_not_running")?;
                let bot = self.desk.bots.owner(line.bot.as_deref()).to_owned();
                let opener = DeskThreadOpener::Bot {
                    id: bot.clone(),
                    name: self.desk_bot_name(&bot).ok_or("desk_bot_unknown")?,
                };
                if let Some(thread) = self.desk.threads.by_intent(intent, Some(&opener)) {
                    let same_turn = self
                        .desk
                        .threads
                        .line(thread)
                        .and_then(|line| line.origin)
                        .is_some_and(|origin| {
                            Some(origin.item) == turn.anchor && origin.conversation == room
                        });
                    if !same_turn
                        || self
                            .desk
                            .threads
                            .body(thread)
                            .is_none_or(|body| body.head.text != *brief)
                    {
                        return Err(crate::coordination::refusal(
                            "intent_conflict",
                            &thread.to_string(),
                        ));
                    }
                    return Ok((
                        json!({"thread":thread}),
                        self.desk.threads.changed_written(thread),
                    ));
                }
                let selection = self.desk_post_selection(&bot, None);
                self.desk_thread_from_post(super::Post {
                    initial: Some(Box::new(initial)),
                    bot: &bot,
                    text: brief,
                    mentions: vec![],
                    files: vec![],
                    intent: Some(intent.clone()),
                    selection,
                    opener,
                    to_agent: None,
                    source: None,
                    surface: None,
                })?
            }
            DeskThreadCommand::Stop { thread } => {
                self.own_work(room, *thread)?;
                if self.desk_stop(*thread).is_none() {
                    self.desk_thread_cancel(*thread)?;
                }
                *thread
            }
            DeskThreadCommand::Topic {} => {
                self.operator_message(turn)?;
                self.desk_new_topic(room)?;
                room
            }
            _ => return Err("invalid_request".into()),
        };
        self.desk_changed();
        Ok((
            json!({"thread":thread}),
            self.desk.threads.save_index_written(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::seat::{SeatReport, TurnOutcome};
    use super::super::tests::{opened, sent};
    use super::super::thread_call::tests::{call, started};
    use super::*;
    use crate::model::{DeskThreadAskedIn, DeskThreadOpenedBy};

    #[test]
    fn a_letter_reopens_the_same_thread_once_and_its_answer_waits_for_a_room_turn() {
        check_letter("request", true);
        check_letter("request", false);
        check_letter("report", false);
    }

    fn check_letter(kind: &str, reply: bool) {
        use crate::delivery::{mailbox, worker::Worker};
        use crate::handle::ChangeNotifier;
        use crate::model::DeskItem;
        use std::sync::{Arc, Mutex};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        let thread = runtime.test_new_thread();
        call(
            &mut runtime,
            json!({"send":{"source":"conversation","text":"tell it"}}),
        )
        .unwrap();
        let room = sent(&rx);
        let caller = crate::workspace_control::desk_caller_id(opened(&mut runtime, room.adapter));
        let device = runtime.node.as_str().to_owned();
        let context = crate::desk::desk_context(&device);
        let target = Actor::desk_thread(thread, &device);
        let sender = Actor::desk_thread(room.thread, &device);
        let core = Arc::new(Mutex::new(runtime));
        let (_worker, client) = Worker::store(
            Arc::downgrade(&core),
            ChangeNotifier::noop(),
            root.path().join("state/delivery.sqlite3"),
        )
        .unwrap();
        {
            let mut runtime = core.lock().unwrap();
            runtime.install_delivery_client(client);
            runtime.hand_test_desk(Arc::downgrade(&core), ChangeNotifier::noop());
        }
        let send = || {
            let command = mailbox::Command::Send {
                target: target.pane_id.clone(),
                intent: "tell".into(),
                body: "recheck the file".into(),
                kind: kind.into(),
                now: false,
                force: false,
            };
            let prepared = core
                .lock()
                .unwrap()
                .prepare_delivery(&device, &caller, &context, None, command)
                .unwrap();
            prepared.run(std::time::Duration::from_secs(5)).unwrap()
        };
        let first = send();
        assert_eq!(first["id"], send()["id"]);
        let mut runtime = core.lock().unwrap();
        let work = sent(&rx);
        assert_eq!(work.thread, thread);
        assert!(work.text.contains("recheck the file"));
        let id = first["id"].as_str().unwrap();
        let items = runtime.test_thread_items(room.thread).unwrap();
        let count = items
            .iter()
            .filter(|item| {
                matches!(
                    item, DeskItem::Handed { thread: Some(n), letter_id: Some(key), .. }
                    if *n == thread && key == id
                )
            })
            .count();
        assert_eq!(count, 1);
        let items = runtime.test_thread_items(thread).unwrap();
        let count = items
            .iter()
            .filter(|item| {
                matches!(
                    item, DeskItem::Letter { thread: Some(n), letter_id: key, .. }
                    if *n == room.thread && key == id
                )
            })
            .count();
        assert_eq!(count, 1);
        if reply {
            let mut ledger = runtime.delivery_state().unwrap().as_ref().clone();
            mailbox::send(
                &mut ledger,
                &target,
                &sender,
                "checked",
                "checked twice",
                "reply",
                Some(id.into()),
                crate::links::now_ms(),
            )
            .unwrap();
            runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
            runtime.desk_note_letters(&ledger);
            assert!(!runtime.desk_owes(runtime.desk.threads.line(room.thread).unwrap()));
            assert!(
                runtime
                    .test_thread_input(room.thread)
                    .unwrap()
                    .contains("checked twice")
            );
        }
        let seat = runtime.desk.seats.of(thread).unwrap();
        runtime.desk_report(super::super::Report::Seat(
            seat,
            SeatReport::Text {
                tag: work.tag,
                text: "done checking".into(),
            },
        ));
        runtime.desk_report(super::super::Report::Seat(
            seat,
            SeatReport::TurnEnded {
                tag: work.tag,
                outcome: TurnOutcome::Done,
            },
        ));
        assert!(
            runtime
                .snapshot
                .desk_threads
                .as_ref()
                .unwrap()
                .asks
                .is_empty()
        );
        assert_eq!(runtime.tick_desk_results(u64::MAX), kind == "request");
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: room.tag,
            outcome: TurnOutcome::Done,
        });
        if kind == "request" {
            let summary = sent(&rx);
            assert_eq!(summary.thread, room.thread);
            assert_eq!(summary.text.matches("[Result #1] done checking").count(), 1);
            if !reply {
                let follow_up = |kind: &str| mailbox::Command::Send {
                    target: target.pane_id.clone(),
                    intent: "again".into(),
                    body: "one more thing".into(),
                    kind: kind.into(),
                    now: false,
                    force: false,
                };
                let request = runtime.prepare_delivery(
                    &device,
                    &caller,
                    &context,
                    None,
                    follow_up("request"),
                );
                assert!(matches!(request, Err(code) if code == "desk_conversation_only"));
                let note = runtime
                    .prepare_delivery(&device, &caller, &context, None, follow_up("report"))
                    .unwrap();
                drop(runtime);
                note.run(std::time::Duration::from_secs(5)).unwrap();
                let mut runtime = core.lock().unwrap();
                let note_turn = sent(&rx);
                assert_eq!(note_turn.thread, thread);
                assert!(note_turn.text.contains("one more thing"));
                let seat = runtime.desk.seats.of(thread).unwrap();
                runtime.desk_report(super::super::Report::Seat(
                    seat,
                    SeatReport::Text {
                        tag: note_turn.tag,
                        text: "noted".into(),
                    },
                ));
                runtime.desk_report(super::super::Report::Seat(
                    seat,
                    SeatReport::TurnEnded {
                        tag: note_turn.tag,
                        outcome: TurnOutcome::Done,
                    },
                ));
                runtime.test_seat_report(SeatReport::TurnEnded {
                    tag: summary.tag,
                    outcome: TurnOutcome::Done,
                });
                assert!(!runtime.tick_desk_results(u64::MAX));
                assert!(rx.try_iter().all(|order| !matches!(
                    order,
                    super::super::worker::Order::Seat(_, super::super::seat::SeatOrder::Send(_))
                )));
            }
        } else {
            assert!(!runtime.desk_has_results(runtime.desk.threads.line(room.thread).unwrap()));
        }
    }

    /// Mission-163, N1, G5: the room's agent starts the new topic the
    /// operator asked for in that turn; its divider stands after the answer
    /// and before the message that waited, the room's next session opens on
    /// the same agent carried nothing from before it, and a second ask with
    /// nothing said since places no second divider. A pane, and a turn that
    /// carries no operator's message, start none.
    #[test]
    fn the_room_s_agent_starts_a_new_topic_after_its_answer_and_the_next_session_carries_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"pay by card, never send the invoice","source":"conversation"}}),
        )
        .unwrap();
        let first = sent(&rx);
        let room = first.thread;
        let caller = crate::workspace_control::desk_caller_id(opened(&mut runtime, first.adapter));
        let device = runtime.node.as_str().to_owned();
        let run = |runtime: &mut Runtime, caller: &str| -> Result<u64, String> {
            let command = DeskThreadCommand::Topic {};
            let prepared = runtime.desk_prepare_work(&device, caller, &command)?()?;
            let (answer, _) = runtime.desk_apply_work(&device, caller, &command, prepared)?;
            Ok(answer["thread"].as_u64().unwrap())
        };
        assert!(run(&mut runtime, "pane").is_err());
        assert_eq!(run(&mut runtime, &caller), Ok(room));
        assert_eq!(
            run(&mut runtime, &caller),
            Ok(room),
            "asked twice, one divider"
        );
        let topics = |runtime: &Runtime| {
            runtime
                .desk
                .threads
                .body(room)
                .unwrap()
                .conversation
                .items
                .iter()
                .filter(|item| matches!(item, DeskItem::Topic { .. }))
                .count()
        };
        assert_eq!(topics(&runtime), 0, "it waits for the answer to end");
        call(
            &mut runtime,
            json!({"send":{"text":"plan a trip","source":"conversation","intent":"trip"}}),
        )
        .unwrap();
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        let next = sent(&rx);
        assert_eq!(
            (next.adapter, next.text.as_str()),
            (first.adapter, "plan a trip")
        );
        assert!(next.resume.is_none(), "a new session");
        assert!(
            next.fresh_words(&runtime)
                .is_none_or(|words| !words.contains("pay by card")),
            "nothing of the earlier topic is carried"
        );
        assert!(next.recent.threads.is_empty());
        let items = &runtime.desk.threads.body(room).unwrap().conversation.items;
        let at = |find: &dyn Fn(&DeskItem) -> bool| items.iter().position(find);
        let paid = at(
            &|item| matches!(item, DeskItem::User { text, .. } if text.starts_with("pay by card")),
        );
        let divider = at(&|item| matches!(item, DeskItem::Topic { .. }));
        let trip = at(&|item| matches!(item, DeskItem::User { text, .. } if text == "plan a trip"));
        let reply = at(&|item| matches!(item, DeskItem::Reply { .. }));
        assert!(
            paid < divider && divider < trip && reply.is_none_or(|reply| Some(reply) < divider),
            "{paid:?} {reply:?} {divider:?} {trip:?}"
        );
        assert_eq!(topics(&runtime), 1);
        assert!(!runtime.desk.threads.line(room).unwrap().topic_due);
        // Pressed again with nothing said since: still one divider.
        assert_eq!(
            call(&mut runtime, json!({"topic":{}})).unwrap(),
            json!({"thread": room})
        );
        assert_eq!(topics(&runtime), 1);
        // An automation's post is no operator's ask.
        let caller = crate::workspace_control::desk_caller_id(opened(&mut runtime, next.adapter));
        let item = runtime
            .desk
            .threads
            .body(room)
            .unwrap()
            .conversation
            .items
            .iter()
            .rev()
            .find(|item| matches!(item, DeskItem::User { .. }))
            .map(DeskItem::id)
            .unwrap();
        if let Some(DeskItem::User { author, .. }) = runtime
            .desk
            .threads
            .body_mut(room)
            .unwrap()
            .conversation
            .items
            .iter_mut()
            .find(|found| found.id() == item)
        {
            *author = DeskThreadOpener::Automation {
                id: "daily".into(),
                name: "Daily".into(),
                day: "2026-12-17".into(),
            };
        }
        assert_eq!(
            run(&mut runtime, &caller),
            Err("desk_topic_operator_only".into())
        );
    }

    #[test]
    fn only_the_room_can_open_under_its_reply_and_address_or_stop_its_work() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"change the file","source":"conversation"}}),
        )
        .unwrap();
        let send = sent(&rx);
        let caller = crate::workspace_control::desk_caller_id(opened(&mut runtime, send.adapter));
        let device = runtime.node.as_str().to_owned();
        let actor = Actor::desk_thread(send.thread, &device);
        assert_eq!(
            runtime.desk_require_work_thread(&actor),
            Err("desk_open_thread".into())
        );
        let run = |runtime: &mut Runtime, command: DeskThreadCommand| -> Result<u64, String> {
            let prepared = runtime.desk_prepare_work(&device, &caller, &command)?()?;
            let (answer, _) = runtime.desk_apply_work(&device, &caller, &command, prepared)?;
            Ok(answer["thread"].as_u64().unwrap())
        };
        let open = |intent: usize| DeskThreadCommand::Open {
            brief: "edit it".into(),
            intent: intent.to_string(),
        };
        assert!(
            runtime
                .desk_prepare_work(&device, "pane", &open(1))
                .is_err()
        );
        let n = run(&mut runtime, open(1)).unwrap();
        assert_eq!(run(&mut runtime, open(1)), Ok(n));
        let origin = runtime.desk.threads.line(n).unwrap().origin.unwrap();
        assert_eq!(origin.opened_by, DeskThreadOpenedBy::Bot);
        assert_eq!(origin.asked_in, DeskThreadAskedIn::Conversation);
        assert_eq!(origin.conversation, send.thread);
        let child = Actor::desk_thread(n, &device);
        assert_eq!(
            runtime.desk_letter_to_work(&actor, &child.pane_id),
            Ok(Some(child.clone()))
        );
        assert!(runtime.desk_require_work_thread(&child).is_ok());
        assert!(
            run(
                &mut runtime,
                DeskThreadCommand::Stop {
                    thread: send.thread
                }
            )
            .is_err()
        );
        let mut last = n;
        assert_eq!(
            run(
                &mut runtime,
                DeskThreadCommand::Open {
                    brief: "something else".into(),
                    intent: "1".into()
                }
            ),
            Err(crate::coordination::refusal(
                "intent_conflict",
                &n.to_string()
            ))
        );
        // One runs, four bot starts wait and four operator places remain.
        for i in 2..=5 {
            last = run(&mut runtime, open(i)).unwrap();
        }
        assert_eq!(
            run(&mut runtime, open(6)),
            Err("desk_bot_posts_full".into())
        );
        for i in 0..4 {
            call(
                &mut runtime,
                json!({"send":{"text":format!("mine {i}"),"start":"new"}}),
            )
            .unwrap();
        }
        assert_eq!(run(&mut runtime, open(7)), Err("desk_posts_full".into()));
        assert_eq!(
            run(&mut runtime, DeskThreadCommand::Stop { thread: last }),
            Ok(last)
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Done,
        });
        let work = sent(&rx);
        assert_eq!(work.thread, n);
        assert!(work.carried.unwrap().contains("change the file"));
        let items = &runtime
            .desk
            .threads
            .body(send.thread)
            .unwrap()
            .conversation
            .items;
        assert_eq!(
            items
                .iter()
                .filter(|item| matches!(item, DeskItem::Reply { id, .. } if *id == origin.item))
                .count(),
            1
        );
        call(
            &mut runtime,
            json!({"send":{"text":"next","source":"conversation"}}),
        )
        .unwrap();
        assert_eq!(sent(&rx).thread, send.thread);
        let conflict = run(&mut runtime, open(1)).unwrap_err();
        assert_eq!(
            crate::coordination::split_refusal(&conflict),
            ("intent_conflict", Some("1"))
        );
    }
}
