//! Hide ends while a bot works and starts again beside its room, played in
//! this process ([`TestRoom`]): the runtime and the seat's runner are the
//! ones that ship, over the files the first Hide left.

use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use hide_holder_protocol::room::Side;
use serde_json::{Value, json};

use super::super::seat::tests::house_of;
use super::super::seat::{Runner, SeatOrder, SeatReport, Send, TurnOutcome};
use super::super::test_room::{TestRoom, state_folder};
use super::super::tests::{ask_permission, claude_options, event, opened_in, permission_with};
use super::super::thread_call::tests::{call, started};
use super::super::worker::{Order, Report, Reporter};
use super::Heard;
use crate::desk::left_rooms::RoomNote;
use crate::desk::{AdapterId, DeskCredential, DeskPlaces, DeskPlatform};
use crate::model::{DeskApprovalState, DeskItem, DeskReplyState, DeskThreadState, DeskTurnLine};
use crate::runtime::Runtime;

/// What hided provides over the state folder `state`: every identity it is
/// asked for is written down.
struct Platform {
    state: std::path::PathBuf,
    identities: Arc<Mutex<Vec<String>>>,
}

impl DeskPlatform for Platform {
    fn issue(&self, grant: u64) -> Result<DeskCredential, String> {
        self.identities.lock().unwrap().push(format!("new {grant}"));
        Err("nothing opens in this test".into())
    }
    fn bind(&self, _: &DeskCredential, _: u32, _: u64) -> Result<(), String> {
        Ok(())
    }
    fn issue_again(
        &self,
        grant: u64,
        nonce: &str,
        _: u32,
        _: u64,
    ) -> Result<DeskCredential, String> {
        let mut identities = self.identities.lock().unwrap();
        identities.push(format!("again {grant} {nonce}"));
        Ok(DeskCredential {
            reference: self.state.join(nonce),
            nonce: nonce.into(),
        })
    }
    fn revoke(&self, credential: &DeskCredential) {
        let mut identities = self.identities.lock().unwrap();
        identities.push(format!("revoked {}", credential.nonce));
    }
    fn places(&self) -> DeskPlaces {
        DeskPlaces {
            adapters: self.state.clone(),
            desk: self.state.join("desk"),
            hide_dir: self.state.clone(),
        }
    }
    fn house(&self) -> Result<hide_desk::host::House, String> {
        Ok(house_of(&self.state))
    }
}

/// What a Hide that starts beside a room does with it: the seat is taken
/// over, and the runner that ships reads the room.
pub(in crate::runtime::desk) struct Beside {
    runtime: Arc<Mutex<Runtime>>,
    runner: Runner,
    identities: Arc<Mutex<Vec<String>>>,
}

impl Beside {
    pub(in crate::runtime::desk) fn start(
        runtime: &Arc<Mutex<Runtime>>,
        state: &std::path::Path,
    ) -> Self {
        Self::start_as(runtime, state, |_| ())
    }

    /// [`Self::start`], with `meanwhile` done before a line of the room is
    /// read.
    fn start_as(
        runtime: &Arc<Mutex<Runtime>>,
        state: &std::path::Path,
        meanwhile: impl FnOnce(&mut Runtime),
    ) -> Self {
        let identities = Arc::default();
        let platform = Platform {
            state: state.to_owned(),
            identities: Arc::clone(&identities),
        };
        let mut held = runtime.lock().unwrap();
        let (taken, grant) = &held.desk.taken;
        assert_eq!(taken.len(), 1, "one room was found at work");
        let grant = *grant;
        ask_permission(&mut held);
        held.desk_identities_again(&platform);
        held.desk_take_over();
        meanwhile(&mut held);
        let tags = Arc::clone(&held.desk.tags);
        drop(held);
        let runner = Runner::start(
            0,
            Arc::new(platform),
            Reporter::for_test(runtime),
            Arc::default(),
            Arc::new(AtomicU64::new(grant)),
            tags,
        )
        .unwrap();
        Self {
            runtime: Arc::clone(runtime),
            runner,
            identities,
        }
    }

    /// Hands the runner what the runtime ordered since the last look.
    pub(in crate::runtime::desk) fn pump(&self, received: &Receiver<Order>) {
        for order in received.try_iter() {
            if let Order::Seat(0, order) = order {
                let _ = self.runner.send(order);
            }
        }
    }

    pub(in crate::runtime::desk) fn wait(
        &self,
        received: &Receiver<Order>,
        what: &str,
        is: impl Fn(&Runtime) -> bool,
    ) {
        crate::runtime::tests::wait_for(what, || {
            self.pump(received);
            is(&self.runtime.lock().unwrap())
        });
    }

    /// Waits until everything said before is read.
    pub(in crate::runtime::desk) fn read(&self, received: &Receiver<Order>) {
        self.wait(received, "the room to be read", |runtime| {
            let mut seats = runtime.desk.seats.iter();
            seats.all(|(_, seat)| seat.taking_over.is_none())
        });
    }
}

fn note(thread: u64, grant: u64) -> RoomNote {
    RoomNote {
        thread: Some(thread),
        grant,
        nonce: NONCE.into(),
        adapter: AdapterId::CLAUDE,
        profile: hide_agent_adapter::ProfileId::default_profile(),
        account: Default::default(),
        made: None,
        session: Some("claude-session".into()),
        steers: true,
        loads: true,
        windows: None,
        running: Default::default(),
        over: None,
    }
}

/// Room `id` of the seat that runs thread `thread` of `runtime`, whose agent
/// was given `text` as the turn under way: the room, and the prompt's id.
pub(in crate::runtime::desk) fn room_at_work(
    runtime: &Runtime,
    state: &std::path::Path,
    (id, thread): (&str, u64),
    before: &[(Side, Value)],
    text: &str,
) -> (TestRoom, u64) {
    let seat = runtime.desk.seats.of(thread).unwrap();
    let grant = runtime.desk.seats.get(seat).unwrap().grant.unwrap();
    let room = TestRoom::play_in(state, id, &note(thread, grant).written());
    for (side, message) in before {
        room.say(*side, message);
    }
    let turn = runtime.desk.threads.line(thread).unwrap().turn.unwrap();
    room.say(Side::Hided, &prompt(turn.at_ms, text));
    (room, turn.at_ms)
}

/// The Hide that ends: a bot of its works in thread `thread`.
struct First {
    folder: Arc<tempfile::TempDir>,
    runtime: Runtime,
    received: Receiver<Order>,
    send: Send,
    grant: u64,
    room: TestRoom,
}

const NONCE: &str = "5eed";

impl First {
    /// The person said `text`, and its bot was asked.
    fn works(text: &str) -> Self {
        let folder = state_folder();
        let (mut runtime, received) = started(folder.path());
        call(&mut runtime, json!({"send": {"text": text}})).unwrap();
        Self::asked(folder, runtime, received)
    }

    /// The message that goes now is given to its agent, whose room holds it.
    fn asked(
        folder: Arc<tempfile::TempDir>,
        mut runtime: Runtime,
        received: Receiver<Order>,
    ) -> Self {
        let send = sent(&received).expect("a message goes");
        let seat = runtime.desk.seats.of(send.thread).unwrap();
        let grant = opened_in(&mut runtime, seat, AdapterId::CLAUDE);
        // What opened the session, and an earlier turn of another prompt.
        let before = [
            (Side::Hided, json!({"id": 1, "method": "initialize"})),
            (Side::Program, json!({"id": 1, "result": {}})),
            (Side::Hided, prompt(17, "earlier")),
            (Side::Program, words("of an earlier turn")),
            (Side::Program, ended(17)),
        ];
        let state = folder.path().join("state");
        let (room, id) = room_at_work(&runtime, &state, ("r1", send.thread), &before, &send.text);
        assert_eq!(id, send.prompt, "the prompt goes under the turn's mark");
        let mut first = Self {
            folder,
            runtime,
            received,
            grant,
            room,
            send,
        };
        first.report(SeatReport::Prompted {
            tag: first.send.tag,
        });
        first
    }

    fn report(&mut self, report: SeatReport) {
        let seat = self.runtime.desk.seats.of(self.send.thread).unwrap();
        self.runtime.desk_report(Report::Seat(seat, report));
    }

    /// The agent wrote `text`, and this Hide heard it.
    fn writes(&mut self, text: &str) {
        self.room.say(Side::Program, &words(text));
        let (tag, text) = (self.send.tag, text.to_owned());
        self.report(SeatReport::Text { tag, text });
    }

    /// The agent asks to run `line`; the card it stands on.
    fn asks(&mut self, line: &str) -> u64 {
        ask_permission(&mut self.runtime);
        self.room.say(Side::Program, &asks(7, line));
        let request = permission_with(self.grant, line, claude_options());
        self.report(request);
        let seat = self.runtime.desk.seats.of(self.send.thread).unwrap();
        self.runtime.desk.seats.get(seat).unwrap().approvals[0].item
    }

    /// The turn ended with a build left running, and its agent began one by
    /// itself, which said `text` so far.
    fn wakes(&mut self, text: &str) {
        let (tag, grant) = (self.send.tag, self.grant);
        self.writes("Started.");
        self.room.say(Side::Program, &ended(self.send.prompt));
        self.report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        self.report(SeatReport::OwnTurn {
            grant,
            tag: tag + 100,
            adapter: AdapterId::CLAUDE,
            line: 9,
        });
        self.room.say(Side::Program, &words(text));
        let mut note = note(self.send.thread, grant);
        let build = json!({"background": 1, "background_rows": [{"id": "bg:b1", "task": "make"}]});
        note.running = serde_json::from_value(build).unwrap();
        note.over = Some(8);
        self.room.rooms().note("r1", &note.written()).unwrap();
    }

    /// This Hide ends, with what it wrote on disk, and the next one starts.
    fn again(self) -> Next {
        self.again_as(|_| ())
    }

    /// [`Self::again`], with `meanwhile` done before the next one read a line.
    fn again_as(self, meanwhile: impl FnOnce(&mut Runtime)) -> Next {
        let Self {
            folder,
            runtime,
            received,
            room,
            send,
            ..
        } = self;
        drop((runtime, received));
        Next::start_as(folder, room, send.thread, meanwhile)
    }
}

/// The Hide that starts beside the room.
struct Next {
    folder: Arc<tempfile::TempDir>,
    runtime: Arc<Mutex<Runtime>>,
    received: Receiver<Order>,
    beside: Beside,
    room: TestRoom,
    thread: u64,
}

impl Next {
    fn start(folder: Arc<tempfile::TempDir>, room: TestRoom, thread: u64) -> Self {
        Self::start_as(folder, room, thread, |_| ())
    }

    fn start_as(
        folder: Arc<tempfile::TempDir>,
        room: TestRoom,
        thread: u64,
        meanwhile: impl FnOnce(&mut Runtime),
    ) -> Self {
        let (runtime, received) = started(folder.path());
        let runtime = Arc::new(Mutex::new(runtime));
        let next = Self {
            beside: Beside::start_as(&runtime, &folder.path().join("state"), meanwhile),
            folder,
            runtime,
            received,
            room,
            thread,
        };
        next.pump();
        next
    }

    fn pump(&self) {
        self.beside.pump(&self.received);
    }

    fn wait(&self, what: &str, is: impl Fn(&Runtime) -> bool) {
        self.beside.wait(&self.received, what, is);
    }

    /// Everything said before this Hide is read.
    fn read(self) -> Self {
        self.beside.read(&self.received);
        self
    }

    fn with<T>(&self, look: impl FnOnce(&mut Runtime) -> T) -> T {
        let answer = look(&mut self.runtime.lock().unwrap());
        self.pump();
        answer
    }

    fn items(&self) -> Vec<DeskItem> {
        self.with(|runtime| {
            let loaded = runtime.load_for_call(Some(self.thread));
            let body = runtime.desk.threads.body(self.thread).expect("its words");
            let items = body.conversation.items.clone();
            runtime.desk_thread_end_call(loaded);
            items
        })
    }

    /// The replies of the thread: words and how each ended.
    fn replies(&self) -> Vec<(String, DeskReplyState)> {
        let items = self.items().into_iter();
        items
            .filter_map(|item| match item {
                DeskItem::Reply { text, state, .. } => Some((text, state)),
                _ => None,
            })
            .collect()
    }

    /// The words written so far in the turn that runs.
    fn written(&self) -> String {
        self.with(|runtime| {
            let seat = runtime.desk.seats.of(self.thread).unwrap();
            let turn = runtime.desk.seats.get(seat).unwrap().turn.as_ref();
            turn.expect("a turn runs").answer.text().to_owned()
        })
    }

    fn card(&self, item: u64) -> (DeskApprovalState, Option<String>) {
        let items = self.items().into_iter();
        items
            .filter_map(|one| match one {
                DeskItem::Approval {
                    id, state, answer, ..
                } if id == item => Some((state, answer)),
                _ => None,
            })
            .next()
            .expect("the card")
    }

    fn asked_about_cut_work(&self) -> bool {
        self.with(|runtime| {
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            section.asks.iter().any(|ask| ask.lost.is_some())
        })
    }

    fn state(&self) -> DeskThreadState {
        self.with(|runtime| {
            let line = runtime.desk.threads.line(self.thread).unwrap();
            let facts = runtime.desk_thread_facts_of(self.thread);
            super::super::threads::desk_thread_state(line, &facts)
        })
    }

    /// Waits until no turn is under way.
    fn rests(&self) {
        self.wait("the turn to end", |runtime| {
            let line = runtime.desk.threads.line(self.thread).unwrap();
            line.turn.is_none()
        });
    }

    /// The agent ends the turn whose prompt went under `id`.
    fn ends(&self, id: u64) {
        self.room.say(Side::Program, &ended(id));
        self.wait("the turn to end", |runtime| {
            let line = runtime.desk.threads.line(self.thread).unwrap();
            line.turn.is_none()
        });
    }
}

fn sent(received: &Receiver<Order>) -> Option<Send> {
    received.try_iter().find_map(|order| match order {
        Order::Seat(_, SeatOrder::Send(send)) => Some(*send),
        _ => None,
    })
}

pub(in crate::runtime::desk) fn prompt(id: u64, text: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt",
        "params": {"sessionId": "claude-session", "prompt": [{"type": "text", "text": text}]}})
}

fn update(update: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "session/update",
        "params": {"sessionId": "claude-session", "update": update}})
}

pub(in crate::runtime::desk) fn words(text: &str) -> Value {
    update(
        json!({"sessionUpdate": "agent_message_chunk", "messageId": "m1",
        "content": {"type": "text", "text": text}}),
    )
}

pub(in crate::runtime::desk) fn asks(id: u64, line: &str) -> Value {
    let options: Vec<Value> = claude_options()
        .iter()
        .map(|one| json!({"optionId": one.id, "kind": one.kind, "name": one.name}))
        .collect();
    json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission",
        "params": {"sessionId": "claude-session", "options": options,
            "toolCall": {"toolCallId": format!("t{id}"), "kind": "execute", "title": line,
                "rawInput": {"command": line}}}})
}

pub(in crate::runtime::desk) fn answers(id: u64, option: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id,
        "result": {"outcome": {"outcome": "selected", "optionId": option}}})
}

/// The agent's own end of a turn it began itself.
fn own_end() -> Value {
    update(
        json!({"sessionUpdate": "usage_update", "used": 1, "size": 2,
        "cost": {"amount": 1, "currency": "USD"}}),
    )
}

pub(in crate::runtime::desk) fn ended(id: u64) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "end_turn"}})
}

/// Hide goes in the middle of an answer. The next one asks nothing, writes the
/// answer on from the words that stood and sends the message no second time;
/// a message sent after it goes to a session opened again, the room of before
/// ended. The bot acts under the identity it had.
#[test]
fn a_turn_goes_on_from_its_half_answer_and_its_prompt_goes_once() {
    let mut first = First::works("build it");
    first.writes("Half of ");
    let (id, grant) = (first.send.prompt, first.grant);
    let next = first.again().read();
    assert_eq!(next.written(), "Half of ");
    assert_eq!(next.state(), DeskThreadState::Thinking);
    assert!(!next.asked_about_cut_work());

    next.room.say(Side::Program, &words("the answer."));
    next.ends(id);
    let whole = ("Half of the answer.".to_owned(), DeskReplyState::Done);
    assert_eq!(next.replies(), [whole]);
    assert_eq!(next.state(), DeskThreadState::Done);
    let prompts = next.room.heard(Some("session/prompt"));
    assert_eq!(prompts.iter().filter(|one| one["id"] == id).count(), 1);
    assert_eq!(prompts.len(), 2, "{prompts:?}");

    let again = format!("again {grant} {NONCE}");
    assert_eq!(*next.beside.identities.lock().unwrap(), [again.as_str()]);
    let live = next.with(|runtime| runtime.desk_grant_live(grant));
    assert!(live, "its commands are answered");
    next.with(|runtime| {
        let send = json!({"send": {"thread": next.thread, "text": "and now?"}});
        call(runtime, send).unwrap();
    });
    crate::runtime::tests::wait_for("the old room's end", || next.room.ended());
    let new = format!("new {}", grant + 1);
    crate::runtime::tests::wait_for("a new process", || {
        next.beside.identities.lock().unwrap().contains(&new)
    });
    assert_eq!(next.room.heard(Some("session/prompt")).len(), 2);
}

/// The turn ended while no Hide ran: its answer is whole, nothing asks and
/// nothing failed.
#[test]
fn a_turn_that_ended_with_no_hide_there_leaves_its_whole_answer() {
    let mut first = First::works("build it");
    first.writes("Half of ");
    let id = first.send.prompt;
    first.room.say(Side::Program, &words("the answer."));
    first.room.say(Side::Program, &ended(id));
    let next = first.again().read();
    let whole = ("Half of the answer.".to_owned(), DeskReplyState::Done);
    assert_eq!(next.replies(), [whole]);
    assert_eq!(next.state(), DeskThreadState::Done);
    assert!(!next.asked_about_cut_work());
    let unread = next.with(|runtime| {
        let line = runtime.desk.threads.line(next.thread).unwrap();
        line.reply_unread()
    });
    assert!(unread, "it is an answer nobody has read");
}

/// A card that waits stands as it stood, one card, asked since when it was,
/// and the press after the start reaches the agent once.
#[test]
fn a_waiting_card_stays_and_its_answer_goes_once() {
    let mut first = First::works("build it");
    let card = first.asks("touch a");
    let seat = first.runtime.desk.seats.of(first.send.thread).unwrap();
    let since = first.runtime.desk.seats.get(seat).unwrap().approvals[0].since_ms;
    let next = first.again().read();
    assert_eq!(next.card(card), (DeskApprovalState::Waiting, None));
    assert_eq!(next.state(), DeskThreadState::Asking);
    let held = next.with(|runtime| {
        let seat = runtime.desk.seats.of(next.thread).unwrap();
        let held = &runtime.desk.seats.get(seat).unwrap().approvals;
        held.iter()
            .map(|one| (one.item, one.since_ms))
            .collect::<Vec<_>>()
    });
    assert_eq!(held, [(card, since)], "the ask everyone was told of");
    next.with(|runtime| {
        let press = json!({"thread": next.thread, "id": card, "option": "allow-once"});
        assert!(event(runtime, "desk_approval", press));
    });
    assert_eq!(next.room.wait_heard(None, 1), [answers(7, "allow-once")]);
    assert_eq!(next.card(card).0, DeskApprovalState::Allowed);
}

/// From the first moment of the next Hide its card stands as what everyone
/// was told waits, so no notice of it is taken back or sent again; it takes a
/// press once its room is read.
#[test]
fn a_card_stands_while_its_room_is_read_and_takes_no_press() {
    let asks = |runtime: &mut Runtime| {
        runtime.desk_changed();
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        serde_json::to_value(&section.asks).unwrap()
    };
    let mut first = First::works("build it");
    let card = first.asks("touch a");
    let told = asks(&mut first.runtime);
    assert_eq!(told.as_array().map(Vec::len), Some(1), "{told}");
    let First {
        folder,
        runtime,
        received,
        send,
        room,
        ..
    } = first;
    drop((runtime, received));

    let (mut runtime, received) = started(folder.path());
    runtime.desk_take_over();
    assert_eq!(asks(&mut runtime), told);
    let press = json!({"thread": send.thread, "id": card, "option": "allow-once"});
    assert!(!event(&mut runtime, "desk_approval", press));
    assert_eq!(asks(&mut runtime), told);
    let answered = received
        .try_iter()
        .any(|order| matches!(order, Order::Seat(_, SeatOrder::Answer { .. })));
    assert!(!answered);
    drop(room);
}

/// The room says whether an answer reached the agent, not the file: a press
/// the room holds is not sent again, saved or not, and one it does not hold
/// leaves the card standing.
#[test]
fn an_answer_the_room_holds_is_not_sent_again_and_one_it_does_not_leaves_the_card() {
    // In the room, and not on disk.
    let mut first = First::works("build it");
    let card = first.asks("touch a");
    first.room.say(Side::Hided, &answers(7, "reject-once"));
    let next = first.again().read();
    let shown = (DeskApprovalState::Rejected, Some("No".to_owned()));
    assert_eq!(next.card(card), shown);
    assert_eq!(next.room.heard(None).len(), 1, "it went once");

    // On disk, and never in the room.
    let mut first = First::works("build it");
    let card = first.asks("touch a");
    let press = json!({"thread": first.send.thread, "id": card, "option": "allow-once"});
    assert!(event(&mut first.runtime, "desk_approval", press));
    let next = first.again().read();
    assert_eq!(next.card(card), (DeskApprovalState::Waiting, None));
    assert_eq!(next.room.heard(None), Vec::<Value>::new());
}

/// What the agent asked while no Hide ran is asked now: on a new card, or
/// answered at once where Hide answers for the person.
#[test]
fn a_request_made_with_no_hide_there_is_asked_now() {
    let first = First::works("build it");
    first.room.say(Side::Program, &asks(8, "touch b"));
    let next = first.again().read();
    assert_eq!(next.state(), DeskThreadState::Asking);
    let cards = next.items().into_iter();
    let cards: Vec<_> = cards
        .filter_map(|item| match item {
            DeskItem::Approval { command, state, .. } => Some((command, state)),
            _ => None,
        })
        .collect();
    assert_eq!(cards, [("touch b".into(), DeskApprovalState::Waiting)]);

    let hide = if cfg!(windows) { "hide.exe" } else { "hide" };
    let first = First::works("build it");
    let own = first.folder.path().join("state").join(hide);
    let line = format!("'{}' thread list", own.display());
    first.room.say(Side::Program, &asks(9, &line));
    let next = first.again().read();
    assert_eq!(next.room.wait_heard(None, 1), [answers(9, "allow-once")]);
    assert_eq!(next.state(), DeskThreadState::Thinking);
}

/// A stop the room holds is not sent again, and one that never reached it is;
/// the turn ends as one the person stopped.
#[test]
fn a_stop_goes_once_and_the_turn_ends_as_stopped() {
    for in_room in [true, false] {
        let mut first = First::works("build it");
        first.writes("Half");
        let id = first.send.prompt;
        first.runtime.desk_stop(first.send.thread, false).unwrap();
        if in_room {
            let stop = json!({"jsonrpc": "2.0", "method": "session/cancel",
                "params": {"sessionId": "claude-session"}});
            first.room.say(Side::Hided, &stop);
        }
        let next = first.again().read();
        assert_eq!(next.room.wait_heard(Some("session/cancel"), 1).len(), 1);
        let cancelled = json!({"id": id, "result": {"stopReason": "cancelled"}});
        next.room.say(Side::Program, &cancelled);
        next.wait("the turn to end", |runtime| {
            let line = runtime.desk.threads.line(next.thread).unwrap();
            line.turn.is_none()
        });
        assert_eq!(
            next.replies(),
            [("Half".to_owned(), DeskReplyState::Stopped)],
            "in the room: {in_room}"
        );
        assert_eq!(next.room.heard(Some("session/cancel")).len(), 1);
        assert!(!next.asked_about_cut_work());
    }
}

/// Hide went between the turn's mark and its prompt: the living room says the
/// agent never got it, so it goes back in its line and goes, as itself and
/// without a question.
#[test]
fn a_message_its_room_never_got_goes_back_in_line_without_a_question() {
    let folder = state_folder();
    let (mut runtime, received) = started(folder.path());
    call(&mut runtime, json!({"send": {"text": "first"}})).unwrap();
    let mut first = First::asked(folder, runtime, received);
    let (tag, thread) = (first.send.tag, first.send.thread);
    let next = json!({"send": {"thread": thread, "text": "second"}});
    call(&mut first.runtime, next).unwrap();
    first.report(SeatReport::TurnEnded {
        tag,
        outcome: TurnOutcome::Done,
    });
    let second = sent(&first.received).expect("the second message goes");
    assert_eq!(second.text, "second");
    let next = first.again();
    // The room of before is ended, and the message opens a session again.
    crate::runtime::tests::wait_for("the old room's end", || {
        next.pump();
        next.room.ended()
    });
    next.wait("the message to go again", |runtime| {
        let line = runtime.desk.threads.line(thread).unwrap();
        line.stopped.is_some()
    });
    assert!(!next.asked_about_cut_work());
    let said = next.items().into_iter().filter_map(|item| match item {
        DeskItem::User { text, .. } => Some(text),
        _ => None,
    });
    let queued = next.with(|runtime| {
        let body = runtime.desk.threads.body(thread).unwrap();
        body.queued
            .iter()
            .map(|one| one.text.clone())
            .collect::<Vec<_>>()
    });
    // This test's platform opens nothing, so it waits; it stands once.
    assert_eq!(said.chain(queued).collect::<Vec<_>>(), ["first", "second"]);
}

/// A waiting message given to the turn: one the room never got waits again,
/// and one the agent took stands in the conversation, whichever Hide heard
/// its word. Neither is given twice.
#[test]
fn a_message_given_to_the_turn_is_given_once() {
    let steer = |item: u64| {
        json!({"jsonrpc": "2.0", "id": hide_desk::session::steer_id(item),
            "method": "_session/steering", "params": {}})
    };
    let word = |item: u64| {
        json!({"jsonrpc": "2.0", "id": hide_desk::session::steer_id(item),
            "result": {"outcome": "injected"}})
    };
    for (given, answered) in [(false, false), (true, false), (true, true)] {
        let mut first = First::works("build it");
        let thread = first.send.thread;
        let seat = first.runtime.desk.seats.of(thread).unwrap();
        first.runtime.desk.seats.get_mut(seat).unwrap().steers = true;
        let waits = json!({"send": {"thread": thread, "text": "also this"}});
        call(&mut first.runtime, waits).unwrap();
        let item = {
            let body = first.runtime.desk.threads.body(thread).unwrap();
            body.queued[0].id
        };
        first.runtime.desk_deliver(thread, item).unwrap();
        if given {
            first.room.say(Side::Hided, &steer(item));
        }
        if answered {
            first.room.say(Side::Program, &word(item));
        }
        let next = first.again().read();
        if given && !answered {
            next.room.say(Side::Program, &word(item));
        }
        let stands = |runtime: &Runtime| {
            let body = runtime.desk.threads.body(thread).unwrap();
            let items = body.conversation.items.iter();
            items.filter(|one| one.id() == item).count() == 1 && body.queued.is_empty()
        };
        if given {
            next.wait("the agent's word", stands);
        } else {
            let waits = next.with(|runtime| {
                let body = runtime.desk.threads.body(thread).unwrap();
                (body.queued.len(), body.queued[0].handing)
            });
            assert_eq!(waits, (1, false), "it waits as any does");
        }
        let steers = next.room.heard(Some("_session/steering")).len();
        assert_eq!(steers, usize::from(given));
    }
}

/// What only Hide knew of the turn is there again: the file the bot opened is
/// on its reply, the item that came in the middle stands in the middle, and
/// the calls and the thought are among its steps.
#[test]
fn the_reply_carries_the_files_and_items_of_before_where_they_came() {
    let mut first = First::works("build it");
    first.writes("Before the card. ");
    let card = first.asks("touch a");
    let (id, thread) = (first.send.prompt, first.send.thread);
    let file = crate::model::DeskReplyFile {
        device: "d".into(),
        root: "/r".into(),
        path: "a.md".into(),
    };
    first
        .runtime
        .desk_turn_keep(thread, |kept| kept.files.push(file.clone()));
    first.runtime.desk.threads.save_body(thread);
    let call = json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "kind": "execute",
        "status": "pending", "title": "touch a", "rawInput": {"command": "touch a"}});
    first.room.say(Side::Hided, &answers(7, "allow-once"));
    first.room.say(Side::Program, &update(call));
    first.room.say(Side::Program, &words("After it."));
    let next = first.again().read();
    next.ends(id);
    let reply = next.items().into_iter().find_map(|item| match item {
        DeskItem::Reply {
            text,
            lines,
            files,
            thought_ms,
            ..
        } => Some((text, lines, files, thought_ms)),
        _ => None,
    });
    let (text, lines, files, thought_ms) = reply.expect("the reply");
    assert_eq!(text, "After it.");
    assert_eq!(files, [file]);
    assert_eq!(thought_ms, None, "nobody saw when its first word came");
    let kinds: Vec<&str> = lines
        .iter()
        .map(|line| match line {
            DeskTurnLine::Item { id, .. } if *id == card => "card",
            DeskTurnLine::Tool { call, .. } if call["title"] == "touch a" => {
                assert_eq!(call["_meta"], Value::Null, "its time is not known");
                "call"
            }
            DeskTurnLine::Tool { call, .. } => call["title"].as_str().unwrap_or("words"),
            _ => "words",
        })
        .collect();
    let place = |kind: &str| kinds.iter().position(|one| *one == kind);
    assert!(place("card").unwrap() < place("call").unwrap(), "{kinds:?}");
}

/// The front of a very long turn is gone: the reply does not read as a whole
/// one. Where only an earlier turn's lines went, it is whole.
#[test]
fn a_reply_whose_front_is_gone_says_so() {
    for (gone_before, shown) in [(8, "…\n\nEnd."), (6, "Front. End.")] {
        let mut first = First::works("build it");
        let id = first.send.prompt;
        first.writes("Front. ");
        first.writes("End.");
        first.room.let_go_before(gone_before);
        let next = first.again().read();
        assert_eq!(next.written(), shown);
        next.ends(id);
        assert_eq!(next.replies(), [(shown.to_owned(), DeskReplyState::Done)]);
    }
}

/// A turn its agent began by itself has no prompt in its room: its mark names
/// the line it began with, and it goes on from there.
#[test]
fn a_turn_the_agent_began_itself_goes_on() {
    let mut first = First::works("build it");
    let (id, tag, grant) = (first.send.prompt, first.send.tag, first.grant);
    first.writes("Started.");
    first.room.say(Side::Program, &ended(id));
    first.report(SeatReport::TurnEnded {
        tag,
        outcome: TurnOutcome::Done,
    });
    let own = tag + 100;
    first.report(SeatReport::OwnTurn {
        grant,
        tag: own,
        adapter: AdapterId::CLAUDE,
        line: 9,
    });
    first.room.say(Side::Program, &words("It is done"));
    let next = first.again().read();
    assert_eq!(next.written(), "It is done");
    next.room.say(Side::Program, &words(" now."));
    next.room.say(Side::Program, &own_end());
    next.wait("its turn to end", |runtime| {
        let line = runtime.desk.threads.line(next.thread).unwrap();
        line.turn.is_none()
    });
    let replies: Vec<String> = next.replies().into_iter().map(|one| one.0).collect();
    assert_eq!(replies, ["Started.", "It is done now."]);
}

/// A bot that ended its turn with a build running is at work too: the next
/// Hide holds its process, and what its agent said by itself with no Hide
/// there is one reply, beside a turn of its own that was told already.
#[test]
fn a_bot_over_work_it_left_running_is_taken_over() {
    for woke_before in [false, true] {
        let mut first = First::works("build it");
        let (id, tag, grant) = (first.send.prompt, first.send.tag, first.grant);
        first.writes("Started.");
        first.room.say(Side::Program, &ended(id));
        first.report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        let mut note = note(first.send.thread, grant);
        let build = json!({"background": 1, "background_rows": [{"id": "bg:b1", "task": "make"}]});
        note.running = serde_json::from_value(build).unwrap();
        note.over = Some(8);
        let mut said = vec!["Started."];
        if woke_before {
            let own = tag + 100;
            first.report(SeatReport::OwnTurn {
                grant,
                tag: own,
                adapter: AdapterId::CLAUDE,
                line: 9,
            });
            first.room.say(Side::Program, &words("Half of it."));
            first.room.say(Side::Program, &own_end());
            let text = "Half of it.".to_owned();
            first.report(SeatReport::Text { tag: own, text });
            first.report(SeatReport::TurnEnded {
                tag: own,
                outcome: TurnOutcome::Done,
            });
            note.over = Some(10);
            said.push("Half of it.");
        }
        first.room.rooms().note("r1", &note.written()).unwrap();
        first.room.say(Side::Program, &words("It is built."));
        let next = first.again().read();
        assert_eq!(next.written(), "It is built.");
        next.room.say(Side::Program, &own_end());
        next.wait("its turn to end", |runtime| {
            let line = runtime.desk.threads.line(next.thread).unwrap();
            line.turn.is_none()
        });
        said.push("It is built.");
        let replies: Vec<String> = next.replies().into_iter().map(|one| one.0).collect();
        assert_eq!(replies, said);
        assert!(!next.asked_about_cut_work());
        assert!(!next.room.ended());
    }
}

/// What a process an earlier Hide left started before the turn it was taken
/// over in is on no list, so it rests for the sleep setting's hours even once
/// its record names nothing running, whether its agent loads a session again
/// or not.
#[test]
fn a_process_an_earlier_hide_left_never_closes_after_half_an_hour() {
    const HOUR: u64 = 60 * 60 * 1000;
    for loads in [true, false] {
        let first = First::works("build it");
        let (id, grant) = (first.send.prompt, first.grant);
        let mut note = note(first.send.thread, grant);
        note.loads = loads;
        first.room.rooms().note("r1", &note.written()).unwrap();
        let next = first.again().read();
        next.room.say(Side::Program, &ended(id));
        next.wait("its turn to end", |runtime| {
            let line = runtime.desk.threads.line(next.thread).unwrap();
            line.turn.is_none()
        });
        let mut runtime = next.runtime.lock().unwrap();
        let seat = runtime.desk.seats.of(next.thread).unwrap();
        let idle = SeatReport::Running {
            grant,
            work: Default::default(),
            idle: true,
        };
        runtime.desk_report(Report::Seat(seat, idle));
        runtime.snapshot.ui_state.agent_sleep_after_hours = Some(12);
        let rested = runtime.desk.seats.get(seat).unwrap().quiet_since_ms;
        assert!(!runtime.desk_sleep_seats(rested + 12 * HOUR - 1), "{loads}");
        assert!(runtime.desk_sleep_seats(rested + 12 * HOUR), "{loads}");
    }
}

/// A turn taken over still waits on the subagent whose call is open, read back
/// from the room. One it had left in the background may have ended while no
/// Hide was there, so only the agent's record says that it runs.
#[test]
fn a_turn_taken_over_lists_the_subagent_it_waits_on_and_none_its_room_says_was_left() {
    let first = First::works("research it");
    let runs = |id: &str, task: &str, left: bool| {
        update(
            json!({"sessionUpdate": "tool_call", "toolCallId": id, "kind": "think",
            "title": task, "status": "pending", "_meta": {"claudeCode": {"toolName": "Agent"}},
            "rawInput": {"description": task, "run_in_background": left}}),
        )
    };
    let done =
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "left", "status": "completed"});
    first
        .room
        .say(Side::Program, &runs("left", "Watch the build", true));
    first.room.say(Side::Program, &update(done));
    first
        .room
        .say(Side::Program, &runs("open", "Compare prices", false));
    let next = first.again().read();
    let work = next.with(|runtime| {
        runtime.snapshot_delta_payload(0);
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let mut rows = section.rows.iter();
        let row = rows.find(|row| row.number == next.thread).unwrap();
        row.work.clone()
    });
    let named: Vec<_> = work.subagent_rows.iter().map(|row| &row.task).collect();
    assert_eq!(named, [&Some("Compare prices".to_owned())]);
    assert_eq!(work.subagents, 1);
}

/// Hide is killed again while it takes the room over, before and after it
/// read it: the third one goes on the same.
#[test]
fn a_second_start_inside_the_takeover_leaves_one_turn() {
    let mut first = First::works("build it");
    first.writes("Half of ");
    let id = first.send.prompt;
    let mut next = first.again();
    for read in [false, true] {
        if read {
            next = next.read();
        }
        let Next {
            folder,
            runtime,
            received,
            beside,
            room,
            thread,
        } = next;
        beside.runner.leave();
        drop(beside);
        drop((runtime, received));
        next = Next::start(folder, room, thread);
    }
    let next = next.read();
    assert_eq!(next.written(), "Half of ");
    next.room.say(Side::Program, &words("the answer."));
    next.ends(id);
    let whole = ("Half of the answer.".to_owned(), DeskReplyState::Done);
    assert_eq!(next.replies(), [whole]);
    assert_eq!(next.room.heard(Some("session/prompt")).len(), 2);
}

/// Orders given while the room is still being read: the thread's end ends the
/// agent, and Hide Bot switched off before the start takes nothing over.
#[test]
fn an_end_ordered_during_the_takeover_ends_the_agent() {
    let mut first = First::works("build it");
    first.writes("Half");
    let next = first.again();
    next.with(|runtime| {
        assert!(event(
            runtime,
            "desk_settings_set",
            json!({"enabled": false})
        ));
    });
    assert!(next.beside.runner.send(SeatOrder::End).is_ok());
    crate::runtime::tests::wait_for("the agent's end", || next.room.ended());

    let first = First::works("build it");
    let folder = Arc::clone(&first.folder);
    let mut first = first;
    assert!(event(
        &mut first.runtime,
        "desk_settings_set",
        json!({"enabled": false})
    ));
    drop((first.runtime, first.received));
    let desk = crate::desk::restore(&folder.path().join("state"));
    assert!(
        desk.taken.is_empty(),
        "a switched-off Hide Bot takes nothing"
    );
    assert_eq!(
        desk.grant, first.grant,
        "its identity is not given to another"
    );
}

/// ■ on a turn its agent began by itself reaches the agent once, pressed
/// before Hide ended or while the next one reads the room.
#[test]
fn a_stop_reaches_a_turn_its_agent_began_itself() {
    for before in [true, false] {
        let mut first = First::works("build it");
        first.wakes("Half of it.");
        let thread = first.send.thread;
        let press = |runtime: &mut Runtime| {
            runtime.desk_stop(thread, false).expect("a turn to stop");
        };
        if before {
            press(&mut first.runtime);
        }
        let next = first.again_as(|runtime| {
            if !before {
                press(runtime);
            }
        });
        let next = next.read();
        assert_eq!(next.room.wait_heard(Some("session/cancel"), 1).len(), 1);
        next.rests();
        let stopped = ("Half of it.".to_owned(), DeskReplyState::Stopped);
        assert_eq!(next.replies().pop(), Some(stopped), "before: {before}");
        assert!(!next.asked_about_cut_work());
    }
}

/// ■ was pressed on a message that never reached its agent: it goes nowhere by
/// itself, and nothing is asked.
#[test]
fn a_stopped_message_its_room_never_got_goes_nowhere() {
    let folder = state_folder();
    let (mut runtime, received) = started(folder.path());
    call(&mut runtime, json!({"send": {"text": "first"}})).unwrap();
    let mut first = First::asked(folder, runtime, received);
    let (tag, thread) = (first.send.tag, first.send.thread);
    let next = json!({"send": {"thread": thread, "text": "second"}});
    call(&mut first.runtime, next).unwrap();
    first.report(SeatReport::TurnEnded {
        tag,
        outcome: TurnOutcome::Done,
    });
    assert!(sent(&first.received).is_some(), "the second message goes");
    first.runtime.desk_stop(thread, false).unwrap();
    let next = first.again();
    next.rests();
    let queued = next.with(|runtime| {
        let line = runtime.desk.threads.line(thread).unwrap();
        (line.queued, line.stopped)
    });
    assert_eq!(queued.0, 0, "{queued:?}");
    assert!(!next.asked_about_cut_work());
    let none = next.with(|runtime| sent(&next.received).is_none() && !runtime.desk_dispatch());
    assert!(none, "nothing goes");
}

/// A room noted before its session opened, and never after, says nothing of
/// the prompt but in its lines: one that is there is not sent again.
#[test]
fn a_prompt_is_not_sent_again_for_a_note_that_was_never_written() {
    let first = First::works("build it");
    let bare = RoomNote {
        session: None,
        ..note(first.send.thread, first.grant)
    };
    first.room.rooms().note("r1", &bare.written()).unwrap();
    let next = first.again();
    next.wait("the person to be asked", |runtime| {
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        section.asks.iter().any(|ask| ask.lost.is_some())
    });
    assert_eq!(next.room.heard(Some("session/prompt")).len(), 2);
}

#[test]
fn a_model_read_does_not_wait_for_a_room_left_without_a_session() {
    let first = First::works("build it");
    let bare = RoomNote {
        session: None,
        ..note(first.send.thread, first.grant)
    };
    first.room.rooms().note("r1", &bare.written()).unwrap();
    drop((first.runtime, first.received));
    let (mut rt, rx) = started(first.folder.path());
    rt.desk.stored.settings.threads_cap = Some(2);
    rt.desk_take_over();
    assert!(rt.desk_taking_over(0));
    assert!(event(&mut rt, "desk_models", json!({"agent":"claude"})));
    assert!(
        rx.try_iter()
            .any(|order| matches!(order, Order::Seat(_, SeatOrder::Open(_))))
    );
}

/// Its agent woke by itself under one Hide and again with none there: each
/// turn is told once, and what the second asks is asked.
#[test]
fn a_turn_begun_with_no_hide_there_is_heard_after_one_taken_over() {
    let mut first = First::works("build it");
    first.wakes("Half of it.");
    let next = first.again().read();
    assert_eq!(next.written(), "Half of it.");
    next.room.say(Side::Program, &own_end());
    next.rests();
    let Next {
        folder,
        runtime,
        received,
        beside,
        room,
        thread,
    } = next;
    beside.runner.leave();
    drop(beside);
    drop((runtime, received));
    assert!(!room.ended(), "its build goes on");
    room.say(Side::Program, &words("One more thing."));
    room.say(Side::Program, &asks(8, "touch b"));
    let next = Next::start(folder, room, thread).read();
    assert_eq!(next.written(), "One more thing.");
    assert_eq!(next.state(), DeskThreadState::Asking);
    let replies: Vec<String> = next.replies().into_iter().map(|one| one.0).collect();
    assert_eq!(replies, ["Started.", "Half of it."]);
}

/// The process opened for the message after a turn taken over is the
/// thread's for the messages after it too: only the one an earlier Hide
/// started is let go for a new one.
#[test]
fn only_the_process_of_before_is_let_go_for_a_new_one() {
    let First {
        folder,
        runtime,
        received,
        send,
        grant,
        room: _room,
    } = First::works("build it");
    drop((runtime, received));
    let (mut runtime, received) = started(folder.path());
    runtime.desk_take_over();
    let tell = |runtime: &mut Runtime, report| {
        runtime.desk_report(Report::Seat(0, report));
    };
    let mut tag = {
        let seat = runtime.desk.seats.get(0).unwrap();
        seat.turn.as_ref().unwrap().tag
    };
    let heard = Heard::All;
    tell(&mut runtime, SeatReport::Before { grant, heard });
    received.try_iter().for_each(drop);
    for expected in [&["end", "send"][..], &["send"], &["send"]] {
        let outcome = TurnOutcome::Done;
        tell(&mut runtime, SeatReport::TurnEnded { tag, outcome });
        let next = json!({"send": {"thread": send.thread, "text": "and now?"}});
        call(&mut runtime, next).unwrap();
        let orders = received.try_iter().filter_map(|order| match order {
            Order::Seat(_, SeatOrder::End) => Some("end"),
            Order::Seat(_, SeatOrder::Send(send)) => {
                tag = send.tag;
                Some("send")
            }
            _ => None,
        });
        let orders: Vec<&str> = orders.collect();
        assert_eq!(orders, expected);
        if expected.len() == 2 {
            opened_in(&mut runtime, 0, AdapterId::CLAUDE);
        }
        tell(&mut runtime, SeatReport::Prompted { tag });
    }
}

/// A start keeps the room whose thread has a turn under way and closes the
/// others: a bot's that rests, and one whose thread is gone.
#[test]
fn a_start_closes_the_rooms_of_bots_at_rest() {
    let mut first = First::works("build it");
    first.writes("Half");
    let state = first.folder.path().join("state");
    let rests = TestRoom::play_in(&state, "r2", &note(99, first.grant + 1).written());
    let no_seat = TestRoom::play_in(&state, "r3", "a read of an agent's commands");
    drop((first.runtime, first.received));
    let (runtime, _received) = started(first.folder.path());
    let runtime = Arc::new(Mutex::new(runtime));
    let identities: Arc<Mutex<Vec<String>>> = Arc::default();
    let platform = Platform {
        state,
        identities: Arc::clone(&identities),
    };
    runtime.lock().unwrap().install_desk(
        Arc::new(platform),
        Arc::downgrade(&runtime),
        crate::handle::ChangeNotifier::new(),
    );
    // Before hided answers anyone.
    let again = format!("again {} {NONCE}", first.grant);
    assert_eq!(*identities.lock().unwrap(), [again]);
    crate::runtime::tests::wait_for("the resting rooms to end", || {
        rests.ended() && no_seat.ended()
    });
    crate::runtime::tests::wait_for("the bot at work to be read", || {
        let runtime = runtime.lock().unwrap();
        let mut seats = runtime.desk.seats.iter();
        seats.all(|(_, seat)| seat.taking_over.is_none())
    });
    assert!(!first.room.ended(), "the bot at work goes on");
    // The Hide's own end leaves it to the next.
    drop(runtime);
    assert!(!first.room.ended());
}

/// A room of a version this build does not speak is not taken over: its work
/// was cut, and the person is asked.
#[test]
fn a_room_this_build_cannot_speak_to_is_asked_about() {
    let mut first = First::works("build it");
    first.writes("Half");
    first.room.foreign();
    drop((first.runtime, first.received));
    let (mut runtime, _received) = started(first.folder.path());
    assert!(runtime.desk.taken.0.is_empty());
    runtime.desk_dispatch();
    let line = runtime.desk.threads.line(first.send.thread).unwrap();
    assert!(line.cut_turn().is_some());
}

/// The room is gone when the next Hide starts, or goes while it is read: the
/// work was cut, and the person is asked.
#[test]
fn work_whose_room_is_gone_is_asked_about() {
    let mut first = First::works("build it");
    first.writes("Half");
    first.room.kill();
    drop((first.runtime, first.received));
    let (mut runtime, _received) = started(first.folder.path());
    assert!(
        runtime.desk.taken.0.is_empty(),
        "nothing is left to take over"
    );
    runtime.desk_dispatch();
    let lost = |runtime: &Runtime| {
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        section.asks.iter().filter(|ask| ask.lost.is_some()).count()
    };
    assert_eq!(lost(&runtime), 1);

    let mut first = First::works("build it");
    first.writes("Half");
    let grant = first.grant;
    drop((first.runtime, first.received));
    let (mut runtime, _received) = started(first.folder.path());
    runtime.desk_take_over();
    assert_eq!(lost(&runtime), 0);
    let heard = Heard::Lost { got: true };
    runtime.desk_report(Report::Seat(0, SeatReport::Before { grant, heard }));
    runtime.desk_dispatch();
    assert_eq!(lost(&runtime), 1);
}
