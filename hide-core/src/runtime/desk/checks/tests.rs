//! What stands over a main box, how it is answered there and what is refused.

use std::sync::mpsc::Receiver;

use serde_json::{Value, json};

use super::super::Report;
use super::super::limit::Limit;
use super::super::seat::{SeatOrder, SeatReport, Send, TurnOutcome};
use super::super::tests::{
    ask_permission, claude_options, event, opened_in, permission_with, sent,
};
use super::super::thread_call::tests::{call, started};
use super::super::worker::Order;
use crate::model::{DeskCheck, DeskCheckKind, DeskItem, DeskLimit};
use crate::runtime::Runtime;
use crate::workspace_control::desk_caller_id;

const ROOM: u64 = hide_kit::layout::DESK_CONVERSATION_BASE;
const SESSION_PANE: &str = "w1:p7";

/// The default bot with its main conversation and its threads, their agents
/// played by the test.
struct Desk {
    runtime: Runtime,
    received: Receiver<Order>,
    root: tempfile::TempDir,
}

impl Desk {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received) = started(root.path());
        Self {
            runtime,
            received,
            root,
        }
    }

    /// Sends `send`, whose turn starts; what its agent was sent and the
    /// grant of the process that runs it.
    fn turn(&mut self, send: Value) -> (Send, u64) {
        call(&mut self.runtime, json!({ "send": send })).expect("taken");
        self.next()
    }

    fn next(&mut self) -> (Send, u64) {
        let job = sent(&self.received);
        let seat = self.runtime.desk.seats.of(job.thread).expect("a seat");
        let held = self.runtime.desk.seats.get(seat).unwrap();
        let grant = held.grant.filter(|_| held.host.open);
        let grant = grant.unwrap_or_else(|| opened_in(&mut self.runtime, seat, job.adapter));
        (job, grant)
    }

    fn say(&mut self, text: &str) -> (Send, u64) {
        self.turn(json!({"text": text, "source": "conversation"}))
    }

    /// A new thread whose first turn runs.
    fn thread(&mut self, text: &str) -> (Send, u64) {
        self.turn(json!({"text": text, "start": "new", "intent": text}))
    }

    fn report(&mut self, job: &Send, report: SeatReport) {
        let seat = self.runtime.desk.seats.of(job.thread).expect("its seat");
        self.runtime.desk_report(Report::Seat(seat, report));
    }

    fn end(&mut self, job: &Send, outcome: TurnOutcome) {
        self.report(
            job,
            SeatReport::Text {
                tag: job.tag,
                text: "Done with that.".into(),
            },
        );
        self.report(
            job,
            SeatReport::TurnEnded {
                tag: job.tag,
                outcome,
            },
        );
    }

    /// `hide thread ask` from the process `grant`; its card.
    fn ask(&mut self, grant: u64, question: &str, options: &[&str]) -> u64 {
        let node = self.runtime.node.as_str().to_owned();
        let options: Vec<String> = options.iter().map(|one| (*one).to_owned()).collect();
        let (asked, _) = self
            .runtime
            .desk_thread_ask_command(&node, &desk_caller_id(grant), question, &options, None)
            .expect("asked");
        asked["item"].as_u64().unwrap()
    }

    /// `hide thread ask '<name>' --thread <of>`: a waiting card said to ask
    /// what a result asks.
    fn stands_for(&mut self, grant: u64, name: &str, of: Option<u64>) -> Result<u64, String> {
        let node = self.runtime.node.as_str().to_owned();
        let caller = desk_caller_id(grant);
        let runtime = &mut self.runtime;
        // As the handle does (`Core::desk_thread_ask`): a resting
        // thread's words may be on disk alone.
        let target = runtime.desk_talk_target(&node, &caller, of);
        let loaded = target.and_then(|thread| runtime.load_for_call(Some(thread)));
        let asked = runtime.desk_thread_ask_in(&node, &caller, (name, &[]), None, of, false);
        if target.is_some() {
            runtime.desk_thread_end_call(loaded);
        }
        asked.map(|(asked, _)| asked["item"].as_u64().unwrap())
    }

    /// The words of the threads at rest leave memory, as they do once a save
    /// ends.
    fn rest(&mut self) {
        let threads = &mut self.runtime.desk.threads;
        threads.test_saved();
        threads.evict(|number| number == ROOM);
    }

    /// `hide thread ask` from the process `grant`, in thread `of`.
    fn ask_in(&mut self, grant: u64, of: u64, question: &str) -> u64 {
        self.stands_for(grant, question, Some(of)).expect("asked")
    }

    /// A thread whose agent asked `question` and ended its turn; the thread
    /// and the card.
    fn asking(&mut self, question: &str, options: &[&str]) -> (u64, u64) {
        let (job, grant) = self.thread(question);
        let card = self.ask(grant, question, options);
        self.end(&job, TurnOutcome::Done);
        (job.thread, card)
    }

    /// `hide thread answer` from the process `grant`.
    fn answer(&mut self, grant: u64, thread: u64, item: u64) -> Result<Value, String> {
        self.answer_said(grant, (thread, item, None))
    }

    fn answer_said(&mut self, grant: u64, named: (u64, u64, Option<u64>)) -> Result<Value, String> {
        let node = self.runtime.node.as_str().to_owned();
        let loaded = self.runtime.load_for_call(Some(named.0));
        let caller = desk_caller_id(grant);
        let answered = self.runtime.desk_thread_answer(&node, &caller, named);
        self.runtime.desk_thread_end_call(loaded);
        answered.map(|(answer, _)| answer)
    }

    /// `desk_ask_fold`: `×` or `되돌리기` on question `id`.
    fn fold(&mut self, id: &str, status: &str) {
        let payload = json!({"ids": [id], "status": status});
        assert!(event(&mut self.runtime, "desk_ask_fold", payload));
    }

    /// A thread whose work ended, its result due in the main conversation.
    fn worked(&mut self, text: &str) -> u64 {
        let (job, _) = self.thread(text);
        self.end(&job, TurnOutcome::Done);
        job.thread
    }

    /// The main conversation's turn that tells the results that are due.
    fn told(&mut self) -> (Send, u64) {
        assert!(self.runtime.tick_desk_results(u64::MAX), "a result is due");
        let (turn, grant) = self.next();
        assert_eq!(turn.thread, ROOM);
        (turn, grant)
    }

    /// Whether nothing goes to an agent, however long it waits.
    fn quiet(&mut self) -> bool {
        self.runtime.tick_desk_results(u64::MAX);
        let mut orders = self.received.try_iter();
        !orders.any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))))
    }

    /// Hide AI reads the last reply of thread `thread` as a question.
    fn read_as_question(&mut self, thread: u64, line: &str) -> String {
        let reply = self.runtime.desk.threads.line(thread).unwrap().last_reply;
        self.runtime
            .desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
                number: thread,
                title: None,
                working_line: None,
                reply,
                verdict: Some((line.into(), true)),
                relayed: Vec::new(),
            }]);
        format!("desk:{thread}:{}", reply.unwrap())
    }

    /// A session thread `thread` started stops on an approval at `at`, which
    /// wakes the thread, or on a step only a person does (`human`), which
    /// stands at once; the question's id.
    fn session_asks(&mut self, thread: u64, at: u64, human: bool) -> String {
        let mut row = crate::sidebar::project_agents(
            serde_json::from_value(json!({"agents": [{
                "pane_id": SESSION_PANE, "agent": "claude", "agent_status": "idle",
                "state_change_seq": 1,
            }]}))
            .unwrap(),
        )
        .agents
        .remove(0);
        row.bot_owner = Some(crate::model::BotOwner::kept(thread));
        row.changed_at_unix_ms = Some(at);
        row.set_activity("stopped");
        row.demand = "approval".into();
        row.blocked = true;
        row.detail = Some("Run the release?".into());
        row.human_turn = human.then(|| crate::model::HumanTurnLead {
            id: "h1".into(),
            kind: crate::coordination::human_turn::HumanKind::Auth,
            place: "github.com/login".into(),
            pane_id: SESSION_PANE.into(),
            title: "release".into(),
            device_id: None,
            since_unix_ms: Some(at),
            own: true,
        });
        self.runtime.snapshot.navigator.agents = vec![row];
        // A resting thread's words leave memory once they are saved, and the
        // read that brings them back to wake it runs on a core's own thread
        // (`Runtime::desk_load_owed_bodies`), which none is here.
        let loaded = self.runtime.load_for_call(Some(thread));
        self.runtime.desk_note_session_asks();
        self.runtime.desk_thread_end_call(loaded);
        format!("desk:{thread}:{at}")
    }

    fn checks(&self) -> &[DeskCheck] {
        let section = self.runtime.snapshot.desk_threads.as_deref().unwrap();
        &section.bots[0].checks
    }

    fn ids(&self) -> Vec<&str> {
        self.checks()
            .iter()
            .map(|check| check.id.as_str())
            .collect()
    }

    fn card(&self, thread: u64, card: u64) -> DeskItem {
        let body = self.runtime.desk.threads.body(thread).unwrap();
        let mut items = body.conversation.items.iter();
        items.find(|item| item.id() == card).cloned().unwrap()
    }

    /// The newest message thread `thread` was sent.
    fn newest(&self, thread: u64) -> u64 {
        let items = &self
            .runtime
            .desk
            .threads
            .body(thread)
            .unwrap()
            .conversation
            .items;
        let sent = items
            .iter()
            .rev()
            .find(|item| matches!(item, DeskItem::User { .. }));
        sent.expect("a message").id()
    }

    /// `text` typed in the main box while its turn runs and given to that
    /// turn (`지금 전달`), which takes it; its number.
    fn deliver(&mut self, turn: &Send, grant: u64, text: &str) -> u64 {
        let seat = self.runtime.desk.seats.of(turn.thread).unwrap();
        self.runtime.desk.seats.get_mut(seat).unwrap().steers = true;
        call(
            &mut self.runtime,
            json!({"send": {"text": text, "source": "conversation"}}),
        )
        .unwrap();
        let body = self.runtime.desk.threads.body(ROOM).unwrap();
        let message = body.queued.last().unwrap().id;
        call(
            &mut self.runtime,
            json!({"deliver": {"thread": ROOM, "id": message}}),
        )
        .unwrap();
        let handed = SeatReport::Handed {
            grant,
            message,
            steered: hide_desk::session::Steered::Taken,
        };
        self.report(turn, handed);
        message
    }

    /// The operator's messages thread `thread` holds or has waiting.
    fn said(&self, thread: u64) -> Vec<String> {
        let body = self.runtime.desk.threads.body(thread).unwrap();
        let held = body
            .conversation
            .items
            .iter()
            .filter_map(|item| match item {
                DeskItem::User { text, .. } => Some(text.clone()),
                _ => None,
            });
        held.chain(body.queued.iter().map(|message| message.text.clone()))
            .collect()
    }
}

fn answered(card: &DeskItem) -> Option<&str> {
    match card {
        DeskItem::Ask { answer, .. } => answer.as_ref().map(|answer| answer.text.as_str()),
        other => panic!("not a card: {other:?}"),
    }
}

/// Decisions 6 and 7: what a thread asks and a thread that stopped stand
/// over the main box with what answers them, the oldest first, read or not,
/// and leave it once answered or tried again.
#[test]
fn a_threads_question_and_a_stopped_thread_stand_until_answered() {
    let mut desk = Desk::new();
    let (asks, card) = desk.asking("Merge the fix?", &["Merge", "Not yet"]);
    let (broken, _) = desk.thread("run the checks");
    desk.end(&broken, TurnOutcome::Failed(Some("network".into())));

    let [question, stopped] = desk.checks() else {
        panic!("{:?}", desk.checks());
    };
    assert_eq!(question.id, format!("desk:{asks}:{card}"));
    assert_eq!(question.thread, Some(asks));
    assert_eq!(
        question.what,
        DeskCheckKind::Question {
            question: "Merge the fix?".into(),
            choices: vec!["Merge".into(), "Not yet".into()],
            item: Some(card),
            writes: true,
            more: false,
        }
    );
    assert_eq!(stopped.what, DeskCheckKind::Stopped { limit: None });
    assert_eq!(stopped.thread, Some(broken.thread));
    assert!(question.folds && stopped.folds);

    let before = desk.checks().to_vec();
    event(
        &mut desk.runtime,
        "desk_thread_seen",
        json!({"thread": asks}),
    );
    event(
        &mut desk.runtime,
        "desk_thread_seen",
        json!({"thread": broken.thread}),
    );
    let read: Vec<_> = desk.checks().iter().map(|check| &check.id).collect();
    let was: Vec<_> = before.iter().map(|check| &check.id).collect();
    assert_eq!(read, was, "read, they still wait");

    let stop = json!({"retry": {"thread": broken.thread, "since": before[1].since_unix_ms}});
    call(&mut desk.runtime, stop.clone()).unwrap();
    assert_eq!(desk.ids(), [before[0].id.as_str()]);
    call(&mut desk.runtime, stop).expect("pressed again it is taken");
    assert_eq!(
        desk.said(broken.thread),
        ["run the checks", "run the checks"],
        "sent again once"
    );

    call(
        &mut desk.runtime,
        json!({"send": {"thread": asks, "text": "Merge", "ask": card, "way": "choice"}}),
    )
    .unwrap();
    assert!(desk.checks().is_empty(), "{:?}", desk.checks());
}

/// Decision 22: each one is put away and brought back on its own.
#[test]
fn each_is_put_away_and_brought_back_by_itself() {
    let mut desk = Desk::new();
    let (first, one) = desk.asking("Which day?", &[]);
    let (second, two) = desk.asking("Which room?", &[]);
    let (one, two) = (
        format!("desk:{first}:{one}"),
        format!("desk:{second}:{two}"),
    );
    let fold = |desk: &mut Desk, id: &str, status: &str| {
        event(
            &mut desk.runtime,
            "desk_ask_fold",
            json!({"ids": [id], "status": status}),
        )
    };
    assert!(fold(&mut desk, &one, "dismissed"));
    assert_eq!(desk.ids(), [two.as_str()]);
    assert!(fold(&mut desk, &two, "dismissed"));
    assert!(desk.checks().is_empty());
    assert!(fold(&mut desk, &one, "open"));
    assert_eq!(desk.ids(), [one.as_str()]);
    let (broken, _) = desk.thread("a stop goes too");
    desk.end(&broken, TurnOutcome::Failed(None));
    let stop = desk.checks()[1].id.clone();
    assert!(fold(&mut desk, &stop, "dismissed"));
    assert_eq!(desk.ids(), [one.as_str()]);
    assert!(fold(&mut desk, &stop, "open"));
    assert_eq!(desk.ids(), [one.as_str(), stop.as_str()]);
}

/// `모두 치우기` is one press: every question it names goes, one that is gone
/// already is left out of it, and `되돌리기` brings them back in one press too
/// (operator, 2026-12-24).
#[test]
fn one_press_puts_several_away_and_brings_them_back() {
    let mut desk = Desk::new();
    let (first, one) = desk.asking("Which day?", &[]);
    let (second, two) = desk.asking("Which room?", &[]);
    let ids = [
        format!("desk:{first}:{one}"),
        format!("desk:{second}:{two}"),
    ];
    let gone = format!("desk:{first}:999");
    let fold = |desk: &mut Desk, ids: &[&String], status: &str| {
        let payload = json!({"ids": ids, "status": status});
        event(&mut desk.runtime, "desk_ask_fold", payload)
    };
    assert!(!fold(&mut desk, &[&gone], "dismissed"), "nothing to fold");
    assert!(fold(&mut desk, &[&gone, &ids[0], &ids[1]], "dismissed"));
    assert!(desk.checks().is_empty(), "{:?}", desk.checks());
    assert!(fold(&mut desk, &[&ids[0], &ids[1]], "open"));
    assert_eq!(desk.ids(), [ids[0].as_str(), ids[1].as_str()]);
}

impl Desk {
    /// The operator opens thread `thread`, or marks it unread.
    fn reads(&mut self, thread: u64, unread: bool) {
        let payload = match unread {
            true => json!({"thread": thread, "unread": true}),
            false => json!({"thread": thread}),
        };
        assert!(event(&mut self.runtime, "desk_thread_seen", payload));
    }
}

/// What Hide AI read as a question in a thread's reply leaves the main box
/// once the operator read that reply in its thread, which keeps it (operator,
/// 2026-12-24). The bot telling the reply's result is no such read, whichever
/// came first, and unread again it stands again.
#[test]
fn a_question_read_in_a_reply_leaves_the_main_box_once_its_thread_is_read() {
    for told_first in [true, false] {
        let mut desk = Desk::new();
        let thread = desk.worked("draw the list");
        let mut read = String::new();
        if !told_first {
            read = desk.read_as_question(thread, "Merge it?");
        }
        let (told, _) = desk.told();
        desk.end(&told, TurnOutcome::Done);
        if told_first {
            read = desk.read_as_question(thread, "Merge it?");
        }
        assert_eq!(desk.ids(), [read.as_str()], "told first: {told_first}");
        let mut desk = desk.restarted();
        assert_eq!(desk.ids(), [read.as_str()], "told first: {told_first}");

        desk.reads(thread, false);
        assert!(desk.checks().is_empty(), "told first: {told_first}");
        let page = call(&mut desk.runtime, json!({"read": {"thread": thread}})).unwrap();
        assert_eq!(page["question"]["id"], read.as_str(), "its thread keeps it");
        let mut desk = desk.restarted();
        assert!(desk.checks().is_empty(), "told first: {told_first}");

        desk.reads(thread, true);
        assert_eq!(desk.ids(), [read.as_str()], "told first: {told_first}");
    }
}

impl Desk {
    /// `hide thread mark-read` from `caller`.
    fn marks_read(&mut self, caller: &str, thread: u64) -> Result<(), String> {
        let node = self.runtime.node.as_str().to_owned();
        let marked = self.runtime.desk_thread_mark_read(&node, caller, thread);
        marked.map(|(answer, _)| assert_eq!(answer, json!({"thread": thread})))
    }

    /// The threads in 읽을 것, and the questions in 내 차례.
    fn lists(&self) -> (Vec<u64>, Vec<&str>) {
        let section = self.runtime.snapshot.desk_threads.as_deref().unwrap();
        let asks = section.asks.iter().map(|ask| ask.id.as_str());
        (section.reads.clone(), asks.collect())
    }
}

/// with-hide/hide#4407: an agent clears a finished thread's line in 읽을 것,
/// which claims no reading: a question Hide AI reads in that reply only later
/// still calls the operator, and they can mark the thread unread again.
#[test]
fn a_thread_marked_read_by_a_command_leaves_unread_and_a_late_question_still_calls() {
    let mut desk = Desk::new();
    let thread = desk.worked("draw the list");
    assert_eq!(desk.lists(), (vec![thread], vec![]));
    desk.marks_read("w1:p1", thread).unwrap();
    desk.marks_read("w1:p1", thread)
        .expect("again, it converges");
    let mut desk = desk.restarted();
    assert_eq!(desk.lists(), (vec![], vec![]), "kept across a restart");

    desk.reads(thread, true);
    assert_eq!(desk.lists(), (vec![thread], vec![]), "unread again by hand");
    desk.marks_read("w1:p1", thread).unwrap();

    let late = desk.read_as_question(thread, "Merge it?");
    assert_eq!(desk.lists(), (vec![], vec![late.as_str()]));
    assert_eq!(desk.ids(), [late.as_str()]);
}

/// with-hide/hide#4407: what waits on the operator, a turn under way and a
/// bot's own conversation are not a command's to clear, and stay as they were.
#[test]
fn a_command_marks_read_no_thread_that_waits_on_the_operator_or_still_answers() {
    let mut desk = Desk::new();
    let (card, _) = desk.asking("Which day?", &[]);
    let guess = desk.worked("draw the list");
    desk.read_as_question(guess, "Merge it?");
    let (broken, _) = desk.thread("run the checks");
    desk.end(&broken, TurnOutcome::Failed(None));
    let (working, _) = desk.thread("read the log");
    let before = desk.ids().join(" ");
    for (thread, code) in [
        (card, "desk_thread_asks"),
        (guess, "desk_thread_asks"),
        (broken.thread, "desk_thread_asks"),
        (working.thread, "desk_thread_working"),
        (ROOM, "desk_thread_room"),
        (999, "thread_not_found"),
    ] {
        assert_eq!(desk.marks_read("w1:p1", thread), Err(code.into()));
    }
    assert_eq!(desk.ids().join(" "), before);
    desk.end(&working, TurnOutcome::Done);
    desk.marks_read("w1:p1", working.thread).unwrap();
}

/// with-hide/hide#4407: a bot clears its own work from its conversation, as
/// it stops it; a work thread's agent clears no result, its own included.
#[test]
fn a_bot_marks_its_threads_read_from_its_conversation_alone() {
    let mut desk = Desk::new();
    let thread = desk.worked("draw the list");
    let (other, work) = desk.thread("read the log");
    for named in [thread, other.thread] {
        assert_eq!(
            desk.marks_read(&desk_caller_id(work), named),
            Err("desk_conversation_only".into())
        );
    }
    let (_, room) = desk.say("clear what is done");
    desk.marks_read(&desk_caller_id(room), thread).unwrap();
    assert!(!desk.lists().0.contains(&thread));
}

/// The operator answers a question Hide AI read in the main box and opens its
/// thread before the bot passed the words on: they still reach it.
#[test]
fn words_typed_before_their_thread_was_opened_still_answer_what_it_asked() {
    let mut desk = Desk::new();
    let thread = desk.worked("draw the list");
    let read = desk.read_as_question(thread, "Merge it?");
    let (_, item) = super::ask_of(&read).unwrap();
    let (turn, grant) = desk.say("yes, merge it");
    let name = format!("#{thread}:{item}:");
    assert!(turn.text.contains(&name), "{}", turn.text);
    desk.reads(thread, false);
    assert!(desk.checks().is_empty());
    desk.answer(grant, thread, item).unwrap();
    assert_eq!(desk.said(thread), ["draw the list", "yes, merge it"]);
}

/// Decision 21: the bot is handed what stands with the operator's message,
/// and passes their own words to the thread that asked, once, as their own
/// answer.
#[test]
fn words_typed_in_the_main_box_reach_the_thread_that_asked_once() {
    let mut desk = Desk::new();
    let (asks, card) = desk.asking("Merge the fix?", &["Merge", "Not yet"]);
    let (turn, grant) = desk.say("go ahead, but after lunch");
    assert!(
        turn.text.contains(&format!(
            "- #{asks}:{card}:{} thread #{asks}",
            desk.newest(ROOM)
        )),
        "{}",
        turn.text
    );
    assert!(turn.text.contains("Merge the fix?") && turn.text.ends_with("after lunch"));
    assert_eq!(desk.ids().len(), 1, "nothing is answered by itself");

    let first = desk.answer(grant, asks, card).unwrap();
    assert!(desk.checks().is_empty());
    assert_eq!(
        answered(&desk.card(asks, card)),
        Some("go ahead, but after lunch")
    );
    assert_eq!(desk.answer(grant, asks, card).unwrap(), first);
    let said = desk.said(asks);
    assert_eq!(said, ["Merge the fix?", "go ahead, but after lunch"]);
    let (reached, _) = desk.next();
    assert_eq!(reached.thread, asks);
    assert!(
        reached
            .text
            .starts_with("The operator answered your question"),
        "{}",
        reached.text
    );
}

/// The words are read from the message the turn answers, so a bot has none
/// to pass outside one, and what only a card or a mission answers takes none.
#[test]
fn a_bot_passes_no_words_the_operator_did_not_say() {
    let mut desk = Desk::new();
    let (asks, card) = desk.asking("Merge the fix?", &[]);
    let (broken, _) = desk.thread("run the checks");
    desk.end(&broken, TurnOutcome::Failed(None));
    let stop = desk.checks()[1].since_unix_ms;
    let (turn, grant) = desk.say("yes");
    assert_eq!(
        desk.answer(grant, broken.thread, stop),
        Err("desk_answer_on_card".into())
    );
    assert_eq!(
        desk.answer(grant, asks, card + 100),
        Err("desk_ask_not_waiting".into())
    );
    desk.end(&turn, TurnOutcome::Done);
    assert_eq!(
        desk.answer(grant, asks, card),
        Err("desk_answer_no_words".into()),
        "its turn is over"
    );
    let (work, thread_grant) = desk.thread("another");
    assert_eq!(
        desk.answer(thread_grant, asks, card),
        Err("desk_conversation_only".into())
    );
    desk.end(&work, TurnOutcome::Done);
    assert!(desk.ids().contains(&format!("desk:{asks}:{card}").as_str()));
    let node = desk.runtime.node.as_str().to_owned();
    let pane = desk
        .runtime
        .desk_thread_answer(&node, "w1:p1", (asks, card, None));
    assert_eq!(pane.map(|_| ()), Err("desk_answer_not_bot".into()));
}

/// Verify round 1, S1: words typed in the main box may be about anything, so
/// they answer the bot's own question only when it says they do, also while
/// nothing else stands there.
#[test]
fn words_typed_in_the_main_box_answer_the_bots_own_question_only_when_it_says_so() {
    let mut desk = Desk::new();
    let (turn, grant) = desk.say("plan the release");
    let card = desk.ask(grant, "Tuesday or Friday?", &["Tuesday", "Friday"]);
    desk.end(&turn, TurnOutcome::Done);
    let name = format!("- #{ROOM}:{card}");

    let (turn, _) = desk.say("ask about the room too");
    assert!(
        turn.text
            .contains(&format!("{name}:{} your question", desk.newest(ROOM)))
    );
    desk.end(&turn, TurnOutcome::Done);
    assert_eq!(answered(&desk.card(ROOM, card)), None);
    assert_eq!(desk.ids(), [format!("desk:{ROOM}:{card}")]);

    let (turn, grant) = desk.say("the second one");
    desk.answer(grant, ROOM, card).unwrap();
    assert_eq!(answered(&desk.card(ROOM, card)), Some("the second one"));
    desk.answer(grant, ROOM, card)
        .expect("run again it is the same");
    let said = desk.said(ROOM);
    let times = said.iter().filter(|text| *text == "the second one").count();
    assert_eq!(times, 1, "{said:?}");
    assert!(desk.checks().is_empty());
    desk.end(&turn, TurnOutcome::Done);
}

/// How a turn was cut in [`a_cut_thread_stands_and_goes_again_by_one_rule`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    /// Its agent answered with an error and runs on.
    Failed,
    /// Its process ended under it.
    Died,
    /// Its process ended after it had answered.
    DiedAnswered,
}

/// Verify round 2, S3: a thread stands as stopped only while a message it
/// left without an answer waits for a press. `다시 시도` sends that message,
/// ahead of what waits behind it, and never one that went or waits already.
#[test]
fn a_cut_thread_stands_and_goes_again_by_one_rule() {
    use super::super::seat::{EndCause, SeatOrder, TurnEnd};
    const CUT: &str = "run the checks";
    const WAITS: &str = "then the notes";
    // How it was cut and whether a message waits; whether it stands, what
    // goes by itself, and what goes after a press, in order.
    type Row = (
        Cut,
        bool,
        bool,
        &'static [&'static str],
        &'static [&'static str],
    );
    let rows: [Row; 5] = [
        (Cut::Failed, false, true, &[], &[CUT]),
        (Cut::Failed, true, false, &[WAITS], &[]),
        (Cut::Died, false, true, &[], &[CUT]),
        (Cut::Died, true, true, &[], &[CUT, WAITS]),
        (Cut::DiedAnswered, false, false, &[], &[]),
    ];
    for (cut, waits, stands, alone, pressed) in rows {
        let row = format!("{cut:?}, a message waits: {waits}");
        let mut desk = Desk::new();
        let (turn, grant) = desk.thread(CUT);
        let thread = turn.thread;
        if waits {
            let behind = json!({"send": {"thread": thread, "text": WAITS}});
            call(&mut desk.runtime, behind).unwrap();
        }
        if cut == Cut::DiedAnswered {
            desk.end(&turn, TurnOutcome::Done);
        }
        if cut == Cut::Failed {
            desk.end(&turn, TurnOutcome::Failed(None));
        } else {
            let ended = SeatReport::Ended {
                grant,
                cause: EndCause::Crashed,
                detail: None,
                turn: (cut == Cut::Died).then_some(TurnEnd {
                    tag: turn.tag,
                    outcome: TurnOutcome::Ended,
                }),
            };
            desk.report(&turn, ended);
        }
        // What goes now, each answered as it goes.
        let went = |desk: &mut Desk| {
            let mut went = Vec::new();
            while let Some(send) = desk.received.try_iter().find_map(|order| match order {
                Order::Seat(_, SeatOrder::Send(send)) if send.thread == thread => Some(send),
                _ => None,
            }) {
                let seat = desk.runtime.desk.seats.of(thread).unwrap();
                let held = desk.runtime.desk.seats.get(seat).unwrap();
                if held.grant.is_none() || !held.host.open {
                    opened_in(&mut desk.runtime, seat, send.adapter);
                }
                // A press while it works sends nothing a second time.
                call(&mut desk.runtime, json!({"retry": {"thread": thread}})).unwrap();
                desk.end(&send, TurnOutcome::Done);
                went.push(if send.text.ends_with(CUT) { CUT } else { WAITS });
            }
            went
        };
        let stop = desk.checks().first().map(|check| check.since_unix_ms);
        assert_eq!(stop.is_some(), stands, "{row}: {:?}", desk.checks());
        assert_eq!(went(&mut desk), alone, "{row}, not pressed");
        if waits && stands {
            // Put away, what waits still waits in the thread.
            let id = desk.checks()[0].id.clone();
            for (status, left) in [("dismissed", 0), ("open", 1)] {
                let fold = json!({"ids": [id], "status": status});
                assert!(event(&mut desk.runtime, "desk_ask_fold", fold));
                assert_eq!(desk.checks().len(), left, "{row}");
                let read = json!({"read": {"thread": thread}});
                let page = call(&mut desk.runtime, read).unwrap();
                assert_eq!(page["queued"][0]["text"], WAITS, "{row}");
            }
        }
        if let Some(since) = stop {
            let retry = json!({"retry": {"thread": thread, "since": since}});
            call(&mut desk.runtime, retry.clone()).unwrap();
            call(&mut desk.runtime, retry).expect("pressed again it is taken");
            assert!(desk.checks().is_empty(), "{row}: {:?}", desk.checks());
        }
        assert_eq!(went(&mut desk), pressed, "{row}, pressed");
    }
}

/// Verify round 2, S3: a process's end that comes once the thread's next
/// turn runs stops nothing, and `다시 시도` on a thread at work sends nothing
/// a second time.
#[test]
fn a_thread_whose_next_turn_runs_neither_stands_as_stopped_nor_goes_again() {
    let mut desk = Desk::new();
    let (first, grant) = desk.thread("run the checks");
    let thread = first.thread;
    call(
        &mut desk.runtime,
        json!({"send": {"thread": thread, "text": "then the notes"}}),
    )
    .unwrap();
    desk.end(&first, TurnOutcome::Failed(None));
    let next = sent(&desk.received);
    assert!(next.text.ends_with("then the notes"), "{}", next.text);
    let late = SeatReport::Ended {
        grant,
        cause: super::super::seat::EndCause::Crashed,
        detail: None,
        turn: None,
    };
    desk.report(&next, late);
    assert!(desk.checks().is_empty(), "{:?}", desk.checks());
    call(&mut desk.runtime, json!({"retry": {"thread": thread}})).unwrap();
    let said = desk.said(thread);
    let times = said.iter().filter(|text| *text == "then the notes").count();
    assert_eq!(times, 1, "{said:?}");
}

/// Verify round 1, O1: the words beside a card ask nothing the card does
/// not, so a card put away does not come back as a question Hide AI read.
#[test]
fn a_card_put_away_does_not_come_back_as_its_reply_read_as_a_question() {
    let mut desk = Desk::new();
    let (asks, card) = desk.asking("Which day?", &["Tuesday", "Friday"]);
    let reply = desk.runtime.desk.threads.line(asks).unwrap().last_reply;
    let id = format!("desk:{asks}:{card}");
    assert!(event(
        &mut desk.runtime,
        "desk_ask_fold",
        json!({"ids": [id], "status": "dismissed"}),
    ));
    desk.runtime
        .desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
            number: asks,
            title: None,
            working_line: None,
            reply,
            verdict: Some(("Which day suits you?".into(), true)),
            relayed: Vec::new(),
        }]);
    assert!(desk.checks().is_empty(), "{:?}", desk.checks());
}

#[test]
fn the_fold_of_the_part_is_kept_per_bot_across_a_restart() {
    let mut desk = Desk::new();
    let folded = |runtime: &Runtime| {
        let lane = serde_json::to_value(&runtime.snapshot.desk.as_deref().unwrap().lane).unwrap();
        lane["bot_sides"]["hide"]["checks_folded"].clone()
    };
    assert_eq!(folded(&desk.runtime), Value::Null);
    let fold = json!({"checks_fold": {"bot": "hide", "folded": true}});
    assert!(event(&mut desk.runtime, "desk_lane", fold));
    assert_eq!(folded(&desk.runtime), true);
    let Desk { runtime, root, .. } = desk;
    drop(runtime);
    let (runtime, _received) = started(root.path());
    assert_eq!(folded(&runtime), true);
}

/// Decision 16: what the main conversation asks apart stands apart, each is
/// answered on its own whichever comes first, and a restart keeps what waits.
#[test]
fn the_main_conversations_questions_all_stand_and_each_is_answered_on_its_own() {
    let mut desk = Desk::new();
    let (turn, grant) = desk.say("plan the launch");
    let day = desk.ask(grant, "Which day?", &["Tuesday", "Friday"]);
    let room = desk.ask(grant, "Which room?", &[]);
    let guests = desk.ask(grant, "Who comes?", &[]);
    assert_eq!(
        desk.ask(grant, "Which room?", &[]),
        room,
        "asked again while it waits it is the same question"
    );
    desk.end(&turn, TurnOutcome::Done);
    let id = |card: u64| format!("desk:{ROOM}:{card}");
    assert_eq!(desk.ids(), [id(day), id(room), id(guests)]);

    let press = |desk: &mut Desk, text: &str, card: u64| {
        let answer = json!({"send": {
            "bot": "hide", "source": "conversation", "text": text, "ask": card, "way": "direct",
        }});
        call(&mut desk.runtime, answer)
    };
    press(&mut desk, "the team", guests).unwrap();
    assert_eq!(answered(&desk.card(ROOM, guests)), Some("the team"));
    assert_eq!(desk.ids(), [id(day), id(room)], "the older two still wait");
    assert!(
        press(&mut desk, "the team", guests).is_err(),
        "it was answered"
    );

    let (answer, _) = desk.next();
    desk.end(&answer, TurnOutcome::Done);
    let Desk {
        runtime,
        received,
        root,
    } = desk;
    drop((runtime, received));
    let (runtime, received) = started(root.path());
    let mut desk = Desk {
        runtime,
        received,
        root,
    };
    assert_eq!(desk.ids(), [id(day), id(room)], "and after a restart");
    press(&mut desk, "Friday", day).unwrap();
    assert_eq!(desk.ids(), [id(room)]);
    assert!(event(
        &mut desk.runtime,
        "desk_ask_fold",
        json!({"ids": [id(room)], "status": "dismissed"}),
    ));
    assert!(desk.checks().is_empty());
}

/// At its cap the conversation lets go of a question the operator put away,
/// and refuses one more while every one still waits for them.
#[test]
fn past_the_cap_a_question_put_away_makes_room_and_none_else_does() {
    use crate::desk::thread_store::WAITING_ASKS;
    let mut desk = Desk::new();
    let (_, grant) = desk.say("ask me everything");
    let cards: Vec<u64> = (0..WAITING_ASKS)
        .map(|n| desk.ask(grant, &format!("Question {n}?"), &[]))
        .collect();
    let node = desk.runtime.node.as_str().to_owned();
    let refused =
        desk.runtime
            .desk_thread_ask_command(&node, &desk_caller_id(grant), "One more?", &[], None);
    assert_eq!(refused.map(|_| ()), Err("desk_ask_full".into()));
    assert_eq!(desk.ids().len(), WAITING_ASKS);

    let away = cards[2];
    event(
        &mut desk.runtime,
        "desk_ask_fold",
        json!({"ids": [format!("desk:{ROOM}:{away}")], "status": "dismissed"}),
    );
    desk.ask(grant, "One more?", &[]);
    assert_eq!(desk.ids().len(), WAITING_ASKS);
    assert!(
        matches!(
            desk.card(ROOM, away),
            DeskItem::Ask {
                replaced: true,
                answer: None,
                ..
            }
        ),
        "the one put away is closed"
    );
}

/// Review round 1, S2: a turn given a second message while it worked has two
/// of the operator's; the one the question's name came with, or the newest,
/// goes to the thread that asked, and what they asked beside it never does.
#[test]
fn only_the_message_that_answers_goes_to_the_thread_that_asked() {
    let mut desk = Desk::new();
    let (asks, card) = desk.asking("Which one?", &["The first", "The second"]);
    let (notes, other) = desk.asking("Keep the notes?", &[]);
    let (turn, grant) = desk.say("delete the old branch");
    let first = desk.newest(ROOM);
    desk.deliver(&turn, grant, "the first");
    desk.answer(grant, asks, card).unwrap();
    assert_eq!(desk.said(asks), ["Which one?", "the first"]);
    desk.answer_said(grant, (notes, other, Some(first)))
        .unwrap();
    assert_eq!(
        answered(&desk.card(notes, other)),
        Some("delete the old branch")
    );
    assert_eq!(
        desk.answer_said(grant, (notes, other, Some(first + 1000))),
        Err("desk_answer_no_words".into()),
        "a message this turn was never given"
    );
}

/// Review round 1, O3: a message that is a card's answer already is no other
/// question's, whatever its agent runs.
#[test]
fn an_answer_pressed_on_one_card_answers_no_other_question() {
    let mut desk = Desk::new();
    let (turn, grant) = desk.say("plan it");
    let own = desk.ask(grant, "Go on?", &["Yes", "No"]);
    desk.end(&turn, TurnOutcome::Done);
    let (asks, card) = desk.asking("Delete it?", &["Yes", "No"]);
    let (turn, grant) = desk.turn(json!({
        "text": "Yes", "bot": "hide", "source": "conversation", "ask": own, "way": "choice",
    }));
    assert!(
        !turn.text.contains(&format!("#{asks}:{card}")),
        "its message names no question: {}",
        turn.text
    );
    assert_eq!(
        desk.answer(grant, asks, card),
        Err("desk_answer_no_words".into())
    );
    assert_eq!(answered(&desk.card(asks, card)), None);
}

/// Review round 1, S1: `다시 시도` sends the message as whoever wrote it and
/// as its agent read it, never another's words as the operator's.
#[test]
fn a_retry_keeps_who_wrote_the_message_and_what_it_answered() {
    let mut desk = Desk::new();
    // A connection's words stay its own, where they stand.
    let (asked, _) = desk.thread("from outside");
    let thread = asked.thread;
    let hermes = crate::model::DeskThreadOpener::Connection {
        id: "c1".into(),
        name: "Hermes".into(),
    };
    let body = desk.runtime.desk.threads.body_mut(thread).unwrap();
    let wrote = body
        .conversation
        .items
        .iter_mut()
        .find_map(|item| match item {
            DeskItem::User { author, .. } => Some(author),
            _ => None,
        });
    *wrote.unwrap() = hermes.clone();
    desk.end(&asked, TurnOutcome::Failed(Some("network".into())));
    call(&mut desk.runtime, json!({"retry": {"thread": thread}})).unwrap();
    let (again, _) = desk.next();
    assert!(again.text.ends_with("from outside"), "{}", again.text);
    assert_eq!(desk.said(thread), ["from outside"], "not said twice");
    let body = desk.runtime.desk.threads.body(thread).unwrap();
    assert!(
        body.conversation.items.iter().all(|item| match item {
            DeskItem::User { author, .. } => *author == hermes,
            _ => true,
        }),
        "no word of it is the operator's"
    );
    desk.end(&again, TurnOutcome::Done);

    // An answer pressed on a card goes again with its question.
    let (asks, card) = desk.asking("Merge the fix?", &["Yes", "No"]);
    let (pressed, _) =
        desk.turn(json!({"thread": asks, "text": "Yes", "ask": card, "way": "choice"}));
    desk.end(&pressed, TurnOutcome::Failed(None));
    call(&mut desk.runtime, json!({"retry": {"thread": asks}})).unwrap();
    let (again, _) = desk.next();
    assert!(
        again.text.contains("Merge the fix?") && again.text.ends_with("Yes"),
        "{}",
        again.text
    );
}

/// Decision 6: an approval and an agent that is signed out stand with the
/// rest, oldest first. Each is answered in its thread, so it is neither put
/// away here nor answered by words typed in the main box.
#[test]
fn an_approval_and_a_signed_out_agent_stand_and_take_no_words() {
    let mut desk = Desk::new();
    let (asks, card) = desk.asking("Which day?", &[]);
    ask_permission(&mut desk.runtime);
    let (work, grant) = desk.thread("clean up");
    let request = permission_with(grant, "rm -r build", claude_options());
    desk.report(&work, request);
    let [first, approval] = desk.checks() else {
        panic!("{:?}", desk.checks());
    };
    assert_eq!(first.id, format!("desk:{asks}:{card}"));
    assert!(matches!(approval.what, DeskCheckKind::Approval { .. }));
    assert_eq!(
        (approval.thread, approval.folds),
        (Some(work.thread), false)
    );
    let (_, item) = super::super::threads::ask_of(&approval.id).unwrap();

    let (turn, grant) = desk.say("yes, go on");
    assert!(
        !turn.text.contains(&format!("#{}:{item}", work.thread)),
        "it is listed with no name: {}",
        turn.text
    );
    assert_eq!(
        desk.answer(grant, work.thread, item),
        Err("desk_answer_on_card".into())
    );
    desk.end(&turn, TurnOutcome::Done);
    desk.end(&work, TurnOutcome::Cancelled);

    call(
        &mut desk.runtime,
        json!({"send": {"text": "look it up", "start": "new", "intent": "held"}}),
    )
    .unwrap();
    let held = sent(&desk.received);
    let refused = SeatReport::OpenFailed {
        adapter: held.adapter,
        error: super::super::OpenError::Login,
        turn: held.tag,
    };
    desk.report(&held, refused);
    let blocked = desk
        .checks()
        .iter()
        .find(|check| check.thread == Some(held.thread));
    let blocked = blocked.expect("the signed-out thread stands");
    assert!(
        matches!(blocked.what, DeskCheckKind::Blocked { .. }) && !blocked.folds,
        "{blocked:?}"
    );
}

/// Review round 1, a: a call the thread's own bot made before its turn
/// failed is no message to it, so what it was asked goes again.
#[test]
fn a_retry_passes_over_a_call_the_threads_own_bot_made() {
    let mut desk = Desk::new();
    let (asked, _) = desk.thread("compare the two");
    let body = desk.runtime.desk.threads.body_mut(asked.thread).unwrap();
    let id = body.conversation.next_id();
    body.conversation.push(DeskItem::User {
        id,
        text: "what do you think?".into(),
        at_ms: 1,
        mentions: Vec::new(),
        attachments: Vec::new(),
        author: crate::model::DeskThreadOpener::Bot {
            id: "hide".into(),
            name: "Hide".into(),
        },
        intent: None,
        spoken: false,
        call: Some(crate::model::DeskCall {
            to: "b1".into(),
            n: 1,
        }),
    });
    desk.end(&asked, TurnOutcome::Failed(None));
    call(
        &mut desk.runtime,
        json!({"retry": {"thread": asked.thread}}),
    )
    .unwrap();
    let (again, _) = desk.next();
    assert!(again.text.ends_with("compare the two"), "{}", again.text);
}

/// One asking, one line: the bot tells a thread's result with a card, so
/// what Hide AI reads in that reply is the card's to ask, read before the
/// card or after it, across a restart and once it is answered. A later reply
/// of the thread asks for itself.
#[test]
fn a_card_asked_while_telling_a_result_stands_for_what_that_thread_asks() {
    for read_first in [true, false] {
        let mut desk = Desk::new();
        let one = desk.worked("draw the list");
        let (told, grant) = desk.told();
        assert!(told.text.contains("stands for what this result asks too"));
        if read_first {
            let early = desk.read_as_question(one, "Sign in to upload?");
            assert_eq!(desk.ids(), [early.as_str()], "no card asks it yet");
        }
        let card = desk.ask(grant, "Sign in to the board?", &["Signed in", "Later"]);
        let line = format!("desk:{ROOM}:{card}");
        assert_eq!(desk.ids(), [line.as_str()]);
        desk.end(&told, TurnOutcome::Done);
        if !read_first {
            desk.read_as_question(one, "Sign in to upload?");
            assert_eq!(desk.ids(), [line.as_str()], "read after the card too");
        }

        desk.fold(&line, "dismissed");
        assert!(desk.checks().is_empty(), "both are put away as one");
        desk.fold(&line, "open");
        assert_eq!(desk.ids(), [line.as_str()]);

        let Desk { runtime, root, .. } = desk;
        drop(runtime);
        let (runtime, received) = started(root.path());
        let mut desk = Desk {
            runtime,
            received,
            root,
        };
        assert_eq!(desk.ids(), [line.as_str()]);

        let (answer, _) = desk.turn(
            json!({"source": "conversation", "text": "Signed in", "ask": card, "way": "choice"}),
        );
        assert!(desk.checks().is_empty(), "answered: {:?}", desk.checks());
        assert!(
            answer
                .text
                .contains(&format!("the result of thread #{one}")),
            "the bot hears whom it asked for: {}",
            answer.text
        );
        desk.end(&answer, TurnOutcome::Done);

        let (more, _) = desk.turn(json!({"thread": one, "text": "Now the footer"}));
        desk.end(&more, TurnOutcome::Done);
        let later = desk.read_as_question(one, "Which colour?");
        assert_eq!(desk.ids(), [later.as_str()]);
    }
}

/// Of several results told at once only the bot knows which its card asks
/// about: none is hidden until it says so, each by its thread, and the
/// operator's words answer it for those alone.
#[test]
fn a_card_asked_while_telling_several_results_stands_only_for_the_threads_the_bot_names() {
    let mut desk = Desk::new();
    let (one, two) = (desk.worked("draw the list"), desk.worked("draw the menu"));
    let (told, grant) = desk.told();
    let read = desk.read_as_question(one, "Sign in to upload?");
    let other = desk.read_as_question(two, "Which colour?");
    let card = desk.ask(grant, "Sign in to the board?", &["Signed in", "Later"]);
    let line = format!("desk:{ROOM}:{card}");
    let stands = |desk: &Desk, ids: &[&String]| {
        let shown = desk.ids();
        shown.len() == ids.len() && ids.iter().all(|id| shown.contains(&id.as_str()))
    };
    assert!(stands(&desk, &[&read, &other, &line]), "{:?}", desk.ids());

    let name = format!("#{ROOM}:{card}");
    assert_eq!(desk.stands_for(grant, &name, Some(one)), Ok(card));
    assert!(stands(&desk, &[&other, &line]), "{:?}", desk.ids());
    desk.end(&told, TurnOutcome::Done);

    // A thread told in an earlier turn that asks the same, and never one
    // whose result the bot was not told.
    let three = desk.worked("draw the footer");
    let untold = desk.read_as_question(three, "Sign in to upload?");
    let (turn, grant) = desk.say("wait a moment");
    let gone = Err("invalid_request".into());
    assert_eq!(desk.stands_for(grant, &name, Some(99)), gone);
    assert_eq!(desk.stands_for(grant, &name, Some(two)), Ok(card));
    assert!(stands(&desk, &[&line, &untold]), "{:?}", desk.ids());
    desk.end(&turn, TurnOutcome::Done);

    let (turn, grant) = desk.say("I signed in");
    assert!(turn.text.contains(&format!("{name}:")), "{}", turn.text);
    let answer = desk.answer(grant, ROOM, card).unwrap();
    assert_eq!(answer["asked_for"], json!([one, two]));
    assert!(stands(&desk, &[&untold]), "{:?}", desk.ids());
}

/// The result of a later thread asks what the bot's card asks already: the
/// bot names that card in place of asking again, and it stands once. A card
/// put away or answered stands for nothing.
#[test]
fn a_bot_says_that_its_waiting_card_asks_what_a_later_result_asks() {
    let mut desk = Desk::new();
    let (turn, grant) = desk.say("draw both");
    let card = desk.ask(grant, "Sign in to the board?", &["Signed in"]);
    desk.end(&turn, TurnOutcome::Done);
    let thread = desk.worked("draw the menu");
    // Told while the bot answers the operator, whose list names a question
    // with the message it came with.
    let (told, grant) = desk.say("and then?");
    let read = desk.read_as_question(thread, "Sign in to upload?");
    let line = format!("desk:{ROOM}:{card}");
    let name = format!("#{ROOM}:{card}");
    let ids = desk.ids();
    assert!(ids.len() == 2 && ids.contains(&line.as_str()) && ids.contains(&read.as_str()));

    desk.fold(&line, "dismissed");
    let gone = Err("desk_ask_not_waiting".into());
    assert_eq!(desk.stands_for(grant, &name, Some(thread)), gone);
    assert_eq!(desk.ids(), [read.as_str()], "nothing hides behind it");
    desk.fold(&line, "open");

    let listed = format!("{name}:{}", desk.newest(ROOM));
    assert!(told.text.contains(&format!("- {listed} ")), "{}", told.text);
    assert_eq!(desk.stands_for(grant, &listed, Some(thread)), Ok(card));
    assert_eq!(desk.ids(), [line.as_str()], "and no second card");
    desk.end(&told, TurnOutcome::Done);

    desk.turn(json!({"source": "conversation", "text": "Signed in", "ask": card, "way": "choice"}));
    assert!(desk.checks().is_empty(), "{:?}", desk.checks());
    let gone = Err("desk_ask_not_waiting".into());
    assert_eq!(desk.stands_for(grant, &name, Some(thread)), gone);
}

/// The bot put what two threads ask on a card in one of them before it put it
/// on its own: that one gives its place to the bot's, and only a card the bot
/// put there does. The threads' words are on disk alone before each command,
/// and there the card stays replaced.
#[test]
fn a_card_the_bot_put_in_a_thread_gives_its_place_to_the_bots_own() {
    let mut desk = Desk::new();
    let one = desk.worked("draw the list");
    let two = desk.worked("draw the menu");
    let (told, grant) = desk.say("and then?");
    desk.rest();
    let there = desk.ask_in(grant, one, "Tuesday or Thursday?");
    let named = format!("#{one}:{there}");
    let gone = Err("invalid_request".into());
    assert_eq!(desk.stands_for(grant, &named, Some(two)), gone);

    let card = desk.ask(grant, "Tuesday or Thursday?", &[]);
    let line = format!("desk:{ROOM}:{card}");
    assert_eq!(desk.ids().len(), 2);
    let name = format!("#{ROOM}:{card}");
    for of in [one, two] {
        desk.rest();
        assert_eq!(desk.stands_for(grant, &name, Some(of)), Ok(card));
    }
    assert_eq!(desk.ids(), [line.as_str()]);
    desk.rest();
    let loaded = desk.runtime.load_for_call(Some(one));
    let DeskItem::Ask { replaced, .. } = desk.card(one, there) else {
        panic!("no card");
    };
    assert!(replaced, "read again, it takes no answer");
    desk.runtime.desk_thread_end_call(loaded);
    desk.end(&told, TurnOutcome::Done);

    let (_, grant) = desk.say("Thursday");
    let answer = desk.answer(grant, ROOM, card).unwrap();
    assert_eq!(answer["asked_for"], json!([one, two]));
    assert!(desk.checks().is_empty(), "{:?}", desk.checks());
}

/// The bot's own card takes the place of no card about a session, which no
/// result asks, and a card named in place of a question brings its own
/// choices.
#[test]
fn a_named_card_leaves_a_session_question_and_takes_no_choices() {
    let mut desk = Desk::new();
    let one = desk.worked("draw the list");
    let (_, grant) = desk.say("and then?");
    let there = desk.ask_in(grant, one, "Answer the session?");
    let line = desk.runtime.desk.threads.line_mut(one).unwrap();
    line.ask.as_mut().unwrap().session = Some(crate::model::DeskAskSession {
        agent_id: Some("agent-1".into()),
        pane_id: SESSION_PANE.into(),
        name: "worker".into(),
    });
    let card = desk.ask(grant, "Tuesday or Thursday?", &[]);
    let name = format!("#{ROOM}:{card}");
    let node = desk.runtime.node.as_str().to_owned();
    let refused = desk.runtime.desk_thread_ask_in(
        &node,
        &desk_caller_id(grant),
        (&name, &["Tuesday".to_owned()]),
        None,
        Some(one),
        false,
    );
    assert_eq!(refused.map(|_| ()), Err("invalid_request".to_owned()));
    assert_eq!(desk.stands_for(grant, &name, Some(one)), Ok(card));
    let ids = desk.ids();
    assert!(
        ids.contains(&format!("desk:{one}:{there}").as_str()),
        "{ids:?}"
    );
}

/// A result that rides with a message of the operator's: the card may be
/// about that message, so what the thread asks keeps its own line.
#[test]
fn a_card_put_up_while_answering_the_operator_hides_no_threads_question() {
    let mut desk = Desk::new();
    let thread = desk.worked("draw the list");
    let (turn, grant) = desk.say("which release goes first?");
    assert!(turn.text.contains("[Result #"), "{}", turn.text);
    let card = desk.ask(grant, "Which release?", &["1.6", "1.7"]);
    desk.end(&turn, TurnOutcome::Done);
    let read = desk.read_as_question(thread, "Sign in to upload?");
    let ids = desk.ids();
    assert!(ids.contains(&read.as_str()) && ids.len() == 2, "{ids:?}");
    assert!(ids.contains(&format!("desk:{ROOM}:{card}").as_str()));
}

/// What a thread asks the operator, as each test of its results takes it.
#[derive(Clone, Copy, Debug)]
enum Asks {
    /// By its own card.
    Card,
    /// In its reply, as Hide AI reads it before the result goes.
    Reply,
    /// By a session of its work.
    Session,
}

const ASKS: [Asks; 3] = [Asks::Card, Asks::Reply, Asks::Session];

impl Desk {
    /// A thread that finished its work and asks something; the thread and the
    /// question's id.
    fn worked_and_asks(&mut self, asks: Asks) -> (u64, String) {
        let (job, grant) = self.thread("fix the list");
        let id = match asks {
            Asks::Card => format!("desk:{}:{}", job.thread, self.ask(grant, "Which day?", &[])),
            Asks::Session => self.session_asks(job.thread, 7, true),
            Asks::Reply => String::new(),
        };
        self.end(&job, TurnOutcome::Done);
        let id = match asks {
            Asks::Reply => self.read_as_question(job.thread, "Which day?"),
            _ => id,
        };
        assert_eq!(self.ids(), [id.as_str()], "{asks:?}");
        (job.thread, id)
    }

    /// `hide thread ask --no-result` from the process `grant`; its card.
    fn ask_no_result(&mut self, grant: u64) -> Result<u64, String> {
        let node = self.runtime.node.as_str().to_owned();
        let caller = desk_caller_id(grant);
        let question = ("Which day?", &[][..]);
        let asked = self
            .runtime
            .desk_thread_ask_in(&node, &caller, question, None, None, true);
        asked.map(|(asked, _)| asked["item"].as_u64().unwrap())
    }

    /// Hide ended and started again on what it had saved.
    fn restarted(self) -> Self {
        let Desk {
            runtime,
            received,
            root,
        } = self;
        drop((runtime, received));
        let (runtime, received) = started(root.path());
        Desk {
            runtime,
            received,
            root,
        }
    }

    /// Its agent ends turn `job` with no word.
    fn end_silent(&mut self, job: &Send) {
        let ended = SeatReport::TurnEnded {
            tag: job.tag,
            outcome: TurnOutcome::Done,
        };
        self.report(job, ended);
    }

    /// The results the main conversation holds and what its bot said there.
    fn held(&self) -> (usize, usize) {
        let body = self.runtime.desk.threads.body(ROOM).unwrap();
        let count = |wanted: fn(&DeskItem) -> bool| {
            let items = body.conversation.items.iter();
            items.filter(|item| wanted(item)).count()
        };
        (
            count(|item| matches!(item, DeskItem::Letter { .. })),
            count(|item| matches!(item, DeskItem::Reply { .. })),
        )
    }
}

/// A finished reply goes to the bot as it settles, once, whatever the thread
/// asks: the bot hears that the question waits already, and may end without a
/// word. Putting the question away says nothing more, and what the thread
/// finishes after the answer given in the main conversation is a result too.
#[test]
fn a_finished_reply_reaches_the_bot_once_while_its_thread_asks() {
    for asks in ASKS {
        let mut desk = Desk::new();
        let (thread, id) = desk.worked_and_asks(asks);
        let (told, _) = desk.told();
        let result = format!("[Result #{thread}] Done with that.");
        assert!(told.text.contains(&result), "{asks:?}: {}", told.text);
        let waits = format!("a question of thread #{thread} is on the operator's list");
        assert!(told.text.contains(&waits), "{asks:?}: {}", told.text);
        assert!(!told.text.contains("stands for what this result asks too"));
        desk.end_silent(&told);
        assert_eq!(desk.held(), (1, 0), "{asks:?}: told once, nothing said");
        assert_eq!(desk.ids(), [id.as_str()], "{asks:?}: it still waits");
        let section = desk.runtime.snapshot.desk_threads.as_deref().unwrap();
        let calls: Vec<&str> = section.asks.iter().map(|ask| ask.id.as_str()).collect();
        assert_eq!(calls, [id.as_str()], "{asks:?}: and calls the operator");

        desk.fold(&id, "dismissed");
        assert!(desk.quiet(), "{asks:?}: put away");
        desk.fold(&id, "open");
        assert!(desk.quiet(), "{asks:?}: brought back");
        assert_eq!(desk.held(), (1, 0), "{asks:?}");

        let said = json!({"thread": thread, "text": "Friday", "from_conversation": true});
        let (on, _) = desk.turn(said);
        assert!(desk.quiet(), "{asks:?}: it works on");
        desk.end(&on, TurnOutcome::Done);
        // What it asked is over.
        desk.runtime.snapshot.navigator.agents.clear();
        desk.runtime.desk_note_session_asks();
        let (told, _) = desk.told();
        assert!(told.text.contains(&result), "{asks:?}: {}", told.text);
        assert!(!told.text.contains(&waits), "{asks:?}: {}", told.text);
        desk.end(&told, TurnOutcome::Done);
        assert_eq!(desk.held(), (2, 1), "{asks:?}");

        // Work asked of the thread itself stays there.
        let (own, _) = desk.turn(json!({"thread": thread, "text": "and the menu"}));
        desk.end(&own, TurnOutcome::Done);
        assert!(desk.quiet(), "{asks:?}");
    }
}

/// `×` before the result went: it goes with the question told as put away.
#[test]
fn a_result_says_that_its_threads_question_was_put_away() {
    for asks in ASKS {
        let mut desk = Desk::new();
        let (thread, id) = desk.worked_and_asks(asks);
        desk.fold(&id, "dismissed");
        let (told, _) = desk.told();
        let away = format!("the operator put away a question of thread #{thread}.");
        assert!(told.text.contains(&away), "{asks:?}: {}", told.text);
        assert!(
            !told.text.contains("on the operator's list"),
            "{}",
            told.text
        );
        desk.end_silent(&told);
        assert!(desk.quiet(), "{asks:?}");
        assert_eq!(desk.held(), (1, 0), "{asks:?}");
    }
}

/// Told that a thread asks already, the bot puts up a card of its own about
/// something else: the thread's question stands beside it.
#[test]
fn a_card_asked_while_told_of_a_standing_question_takes_no_place_of_it() {
    for asks in ASKS {
        let mut desk = Desk::new();
        let (thread, id) = desk.worked_and_asks(asks);
        let (told, grant) = desk.told();
        let card = desk.ask(grant, "Fix the menu too?", &["Fix it"]);
        desk.end(&told, TurnOutcome::Done);
        let line = format!("desk:{ROOM}:{card}");
        let ids = desk.ids();
        assert!(
            ids.len() == 2 && ids.contains(&id.as_str()),
            "{asks:?}: {ids:?}"
        );
        assert!(ids.contains(&line.as_str()), "{asks:?}: {ids:?}");

        let press =
            json!({"source": "conversation", "text": "Fix it", "ask": card, "way": "choice"});
        let (answer, _) = desk.turn(press);
        let other = format!("the result of thread #{thread}");
        assert!(!answer.text.contains(&other), "{asks:?}: {}", answer.text);
        assert_eq!(desk.ids(), [id.as_str()], "{asks:?}");
    }
}

/// Work the operator asks of a thread itself, its question put away, stays
/// there however often they do, and so it does in a thread whose index a stop
/// left still owing the result it returned.
#[test]
fn work_asked_of_a_thread_whose_question_was_put_away_stays_there() {
    for asks in ASKS {
        let mut desk = Desk::new();
        let (thread, id) = desk.worked_and_asks(asks);
        let (told, _) = desk.told();
        desk.end_silent(&told);
        desk.fold(&id, "dismissed");
        for text in ["draw the menu", "and the footer"] {
            let (own, _) = desk.turn(json!({"thread": thread, "text": text}));
            desk.end(&own, TurnOutcome::Done);
            assert!(desk.quiet(), "{asks:?}: {text}");
        }
        assert_eq!(desk.held(), (1, 0), "{asks:?}");
    }

    let mut desk = Desk::new();
    let thread = desk.worked("draw the list");
    let (told, _) = desk.told();
    desk.end(&told, TurnOutcome::Done);
    let line = desk.runtime.desk.threads.line_mut(thread).unwrap();
    line.reporting = true;
    let (own, _) = desk.turn(json!({"thread": thread, "text": "and the menu"}));
    desk.end(&own, TurnOutcome::Done);
    assert!(desk.quiet(), "it returned before the stop");
}

/// Hide AI reads a reply after it went back as often as before: the answer to
/// what it read, given in the main conversation, goes on with that work, which
/// reports once more.
#[test]
fn a_reply_read_as_a_question_after_it_went_back_owes_the_next_result() {
    let mut desk = Desk::new();
    let thread = desk.worked("draw the list");
    let (told, _) = desk.told();
    desk.end(&told, TurnOutcome::Done);
    desk.read_as_question(thread, "Merge it?");
    assert!(desk.quiet(), "the reply went once");
    let said = json!({"thread": thread, "text": "Merge it", "from_conversation": true});
    let (on, _) = desk.turn(said);
    desk.end(&on, TurnOutcome::Done);
    let (told, _) = desk.told();
    assert!(told.text.contains(&format!("[Result #{thread}]")));
}

/// The operator's words are answered where they said them (2026-12-28): once
/// the result went back, what they say in the thread goes on there alone,
/// answer or not, though it asks again; an answer given in the main
/// conversation, over its box or in its words, brings what comes of it back,
/// and never the reply that stayed in the thread.
#[test]
fn an_answer_is_told_where_the_operator_gave_it() {
    for asks in ASKS {
        let mut desk = Desk::new();
        let (thread, _) = desk.worked_and_asks(asks);
        let (told, _) = desk.told();
        desk.end(&told, TurnOutcome::Done);

        let (on, grant) = desk.turn(json!({"thread": thread, "text": "Friday"}));
        desk.runtime.snapshot.navigator.agents.clear();
        desk.runtime.desk_note_session_asks();
        let card = desk.ask(grant, "Which room?", &["The big one", "The small one"]);
        desk.end(&on, TurnOutcome::Done);
        assert!(desk.quiet(), "{asks:?}: said in the thread");

        let press = json!({"thread": thread, "text": "The big one", "ask": card, "way": "choice",
            "from_conversation": true});
        let (on, grant) = desk.turn(press);
        let card = desk.ask(grant, "Who opens?", &[]);
        desk.end(&on, TurnOutcome::Done);
        let (told, _) = desk.told();
        assert_eq!(told.text.matches("[Result #").count(), 1, "{asks:?}");
        desk.end(&told, TurnOutcome::Done);

        let (words, bot) = desk.say("Mina does");
        desk.answer(bot, thread, card).unwrap();
        let (on, _) = desk.next();
        assert_eq!(on.thread, thread, "{asks:?}");
        desk.end(&words, TurnOutcome::Done);
        desk.end(&on, TurnOutcome::Done);
        let (told, _) = desk.told();
        assert_eq!(told.text.matches("[Result #").count(), 1, "{asks:?}");
    }
}

/// The main conversation's own question, answered over its box, is told
/// nothing of itself.
#[test]
fn an_answer_to_the_main_conversations_own_question_is_no_result() {
    let mut desk = Desk::new();
    let (turn, grant) = desk.say("plan the week");
    let card = desk.ask(grant, "Which day?", &["Tuesday", "Friday"]);
    desk.end(&turn, TurnOutcome::Done);
    let press = json!({"thread": ROOM, "text": "Friday", "ask": card, "way": "choice",
        "from_conversation": true});
    let (on, _) = desk.turn(press);
    desk.end(&on, TurnOutcome::Done);
    assert!(desk.quiet());
    assert_eq!(desk.held().0, 0);
}

/// A thread whose turn holds nothing but its card has no result, before the
/// card is put away and after, over a restart too; what it finishes once the
/// card is answered is one.
#[test]
fn a_thread_that_only_asked_returns_nothing_until_its_answer() {
    let mut desk = Desk::new();
    let (job, grant) = desk.thread("ask me the day");
    // The command it asked with stays as what its turn did.
    let ran = json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "kind": "execute",
        "rawInput": {"command": "hide thread ask"}});
    let ran = SeatReport::Call {
        tag: job.tag,
        call: crate::desk::kept_call(&ran, 1),
    };
    desk.report(&job, ran);
    let card = desk.ask(grant, "Which day?", &["Tuesday", "Friday"]);
    desk.end_silent(&job);
    let line = desk.runtime.desk.threads.line(job.thread).unwrap();
    assert!(line.last_reply.is_some(), "a reply of its lines alone");
    let id = format!("desk:{}:{card}", job.thread);
    assert_eq!(desk.ids(), [id.as_str()]);
    assert!(desk.quiet(), "the card is all there is");
    desk.fold(&id, "dismissed");
    assert!(desk.quiet(), "put away");
    desk.fold(&id, "open");
    let mut desk = desk.restarted();
    assert!(desk.quiet(), "after a restart");

    let press = json!({"thread": job.thread, "text": "Friday", "ask": card, "way": "choice"});
    let (on, _) = desk.turn(press);
    desk.end(&on, TurnOutcome::Done);
    let (told, _) = desk.told();
    assert!(told.text.contains(&format!("[Result #{}]", job.thread)));
    assert_eq!(desk.held(), (1, 0));
}

/// The bot told of a result asks in that thread what the thread's own card
/// asks already, its card put away or not: it is refused, told which of the
/// two it is, and the card stands with its choices and its answer goes back to the thread. A question the bot
/// put there itself it may ask anew.
#[test]
fn a_bot_takes_no_place_of_a_question_its_thread_asks() {
    for away in [false, true] {
        let mut desk = Desk::new();
        let (job, grant) = desk.thread("fix the list, then ask me the day");
        let card = desk.ask(grant, "Which day?", &["Tuesday", "Friday"]);
        desk.end(&job, TurnOutcome::Done);
        let id = format!("desk:{}:{card}", job.thread);
        if away {
            desk.fold(&id, "dismissed");
        }
        let (told, bot) = desk.told();
        let code = if away {
            "desk_ask_put_away"
        } else {
            "desk_ask_stands"
        };
        let refused = Err(code.into());
        let again = desk.stands_for(bot, "Tuesday or Friday?", Some(job.thread));
        assert_eq!(again, refused, "{away}");
        desk.end_silent(&told);
        if away {
            desk.fold(&id, "open");
        }
        assert_eq!(desk.ids(), [id.as_str()], "{away}: the thread's own");
        let press = json!({"thread": job.thread, "text": "Friday", "ask": card, "way": "choice",
            "from_conversation": true});
        let (on, _) = desk.turn(press);
        assert_eq!(on.thread, job.thread, "{away}: back to who asked");
        desk.end(&on, TurnOutcome::Done);
        let (told, bot) = desk.told();
        let first = desk.ask_in(bot, job.thread, "Which room?");
        let next = desk.ask_in(bot, job.thread, "Which room, then?");
        assert_ne!(first, next);
        desk.end(&told, TurnOutcome::Done);
        assert_eq!(desk.ids(), [format!("desk:{}:{next}", job.thread)]);
    }
}

/// Its agent says as it asks that the turn finished nothing: the words it
/// writes beside the card are no result, put away or not. The next reply is
/// one, whatever it says; and a main conversation has no result to say it of.
#[test]
fn a_reply_beside_a_card_that_says_nothing_was_finished_is_no_result() {
    let mut desk = Desk::new();
    let (job, grant) = desk.thread("ask me the day");
    let card = desk.ask_no_result(grant).unwrap();
    desk.end(&job, TurnOutcome::Done);
    let id = format!("desk:{}:{card}", job.thread);
    assert!(desk.quiet(), "it finished nothing");
    desk.fold(&id, "dismissed");
    assert!(desk.quiet(), "put away");
    desk.fold(&id, "open");
    let press = json!({"thread": job.thread, "text": "Friday", "ask": card, "way": "direct"});
    let (on, grant) = desk.turn(press);
    let next = desk.ask(grant, "Which room?", &[]);
    desk.end(&on, TurnOutcome::Done);
    // The bot never heard of the question, so it is told that it is settled.
    let (told, _) = desk.told();
    assert!(told.text.contains(&format!("[Result #{}]", job.thread)));
    let settled = format!(
        "The operator answered the question of thread #{}",
        job.thread
    );
    assert!(told.text.contains(&settled), "{}", told.text);
    desk.end(&told, TurnOutcome::Done);
    desk.fold(&format!("desk:{}:{next}", job.thread), "dismissed");
    desk.session_asks(job.thread, 9, false);
    let (woke, _) = desk.next();
    assert_eq!(woke.thread, job.thread);
    desk.end(&woke, TurnOutcome::Done);
    let (told, _) = desk.told();
    assert!(
        !told.text.contains(&settled),
        "of its own turn alone: {}",
        told.text
    );
    desk.end(&told, TurnOutcome::Done);
    desk.runtime.snapshot.navigator.agents.clear();
    desk.runtime.desk_note_session_asks();

    let (_, grant) = desk.say("plan the launch");
    assert_eq!(desk.ask_no_result(grant), Err("invalid_request".into()));
    assert!(desk.ids().is_empty(), "no card stands");
}

/// What a card says of its turn's reply is about that turn alone: a turn its
/// sessions woke that asked so and left no reply, silent or cut by an end of
/// Hide, leaves the next one's reply a result, the card still standing or put
/// away.
#[test]
fn a_card_that_says_nothing_was_finished_says_nothing_of_a_later_turn() {
    for (cut, away) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut desk = Desk::new();
        let (thread, _) = desk.worked_and_asks(Asks::Session);
        let (told, _) = desk.told();
        desk.end_silent(&told);
        desk.session_asks(thread, 9, false);
        let (woke, grant) = desk.next();
        assert_eq!(woke.thread, thread);
        let card = desk.ask_no_result(grant).unwrap();
        if cut {
            desk = desk.restarted();
        } else {
            desk.end_silent(&woke);
            assert!(desk.quiet(), "it only asked");
        }
        if away {
            desk.fold(&format!("desk:{thread}:{card}"), "dismissed");
        }
        desk.session_asks(thread, 11, false);
        let (woke, _) = desk.next();
        assert_eq!(woke.thread, thread);
        desk.end(&woke, TurnOutcome::Done);
        let (told, _) = desk.told();
        let result = format!("[Result #{thread}] Done with that.");
        assert!(told.text.contains(&result), "{cut} {away}: {}", told.text);
    }
}

/// Said wrongly and then asked again without it, as the command's answer says
/// to: the later card stands for the turn, and its result goes back.
#[test]
fn a_card_asked_again_without_the_word_takes_it_back() {
    let mut desk = Desk::new();
    let (job, grant) = desk.thread("fix the list, then ask me the day");
    desk.ask_no_result(grant).unwrap();
    let card = desk.ask(grant, "Which day?", &[]);
    desk.end(&job, TurnOutcome::Done);
    assert_eq!(desk.ids(), [format!("desk:{}:{card}", job.thread)]);
    let (told, _) = desk.told();
    assert!(told.text.contains(&format!("[Result #{}]", job.thread)));
}

/// Said wrongly, it hides nothing the turn left on its reply: an automation
/// it changed goes back with the reply.
#[test]
fn a_reply_with_something_of_its_turn_on_it_is_a_result_whatever_its_card_says() {
    let mut desk = Desk::new();
    let (job, grant) = desk.thread("move the time");
    desk.ask_no_result(grant).unwrap();
    desk.end(&job, TurnOutcome::Done);
    let body = desk.runtime.desk.threads.body_mut(job.thread).unwrap();
    let Some(DeskItem::Reply {
        changed_automations,
        ..
    }) = body.conversation.items.last_mut()
    else {
        panic!("its reply");
    };
    changed_automations.push("issues".into());
    desk.runtime.compose_desk_threads();
    let (told, _) = desk.told();
    assert!(told.text.contains(&format!("[Result #{}]", job.thread)));
}

/// A reply an older Hide held back beside a question goes at the first start
/// after it: what that Hide saved to hold it is read past.
#[test]
fn a_reply_an_older_hide_held_back_goes_once_it_is_read_here() {
    let mut desk = Desk::new();
    let (thread, id) = desk.worked_and_asks(Asks::Card);
    let line = desk.runtime.desk.threads.line(thread).unwrap();
    let (reply, card) = (line.last_reply.unwrap(), line.ask.as_ref().unwrap().item);
    let written = desk.runtime.desk.threads.save_index_written();
    written
        .unwrap()
        .wait(crate::latest_file::DISK_WAIT)
        .unwrap();
    let Desk {
        runtime,
        received,
        root,
    } = desk;
    drop((runtime, received));
    let threads = hide_kit::layout::desk_threads_dir(&root.path().join("state"));
    let index = hide_kit::layout::desk_threads_index(&threads);
    let mut saved: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    let lines = saved["lines"].as_array_mut().unwrap();
    let line = lines.iter_mut().find(|line| line["number"] == thread);
    let line = line.expect("its line");
    line["beside"] = json!({"reply": reply, "card": card});
    line["put_away_at"] = json!(reply);
    std::fs::write(&index, serde_json::to_vec(&saved).unwrap()).unwrap();

    let (runtime, received) = started(root.path());
    let mut desk = Desk {
        runtime,
        received,
        root,
    };
    assert_eq!(desk.ids(), [id.as_str()]);
    let (told, _) = desk.told();
    assert!(told.text.contains(&format!("[Result #{thread}]")));
}

/// A named card stands for the result of the thread the command names. With
/// none named it is refused, whatever this turn tells, so a card the bot put
/// in that thread, put away and its words on disk alone, never stands again
/// beside the bot's own.
#[test]
fn a_named_card_without_its_thread_is_refused() {
    let mut desk = Desk::new();
    let (first, grant) = desk.say("plan the launch");
    let own = desk.ask(grant, "Tuesday or Thursday?", &[]);
    desk.end(&first, TurnOutcome::Done);
    let thread = desk.worked("draw the list");
    let (_, grant) = desk.told();
    let there = desk.ask_in(grant, thread, "Tuesday or Thursday?");
    let id = format!("desk:{thread}:{there}");
    desk.fold(&id, "dismissed");
    desk.rest();
    assert!(desk.runtime.desk.threads.body(thread).is_none());

    let name = format!("#{ROOM}:{own}");
    let refused = Err("invalid_request".into());
    assert_eq!(desk.stands_for(grant, &name, None), refused);
    assert_eq!(desk.stands_for(grant, &name, Some(thread)), Ok(own));
    assert_eq!(desk.ids(), [format!("desk:{ROOM}:{own}")]);
    let line = desk.runtime.desk.threads.line(thread).unwrap();
    assert!(
        line.waiting_asks().next().is_none(),
        "nothing to bring back"
    );
}

/// A thread stopped at its account's limit says so with the time its agent
/// named, until it goes on; another agent goes on with the message it was cut
/// in, once however often the press is sent.
#[test]
fn a_thread_stopped_at_a_limit_says_when_it_opens_and_goes_on_with_another_agent() {
    let mut desk = Desk::new();
    let (job, _) = desk.thread("sort the pull requests");
    let told = Limit {
        opens_at_unix_ms: Some(1_800_347_520_000),
        rolling_hours: None,
    };
    desk.end(
        &job,
        TurnOutcome::Limited(Some("You've hit your usage limit.".into()), told),
    );
    let limit = DeskLimit {
        agent: job.adapter,
        opens_at_unix_ms: told.opens_at_unix_ms,
        rolling_hours: None,
        said: None,
        fixed: false,
    };
    let [stopped] = desk.checks() else {
        panic!("{:?}", desk.checks());
    };
    assert_eq!(
        stopped.what,
        DeskCheckKind::Stopped {
            limit: Some(limit.clone())
        }
    );
    let row = |desk: &Desk| {
        let section = desk.runtime.snapshot.desk_threads.as_deref().unwrap();
        let mut rows = section.live_rows.iter().chain(&section.rows);
        rows.find(|row| row.number == job.thread)
            .unwrap()
            .limit
            .clone()
    };
    assert_eq!(row(&desk), Some(limit.clone()));
    let body = desk.runtime.desk.threads.body(job.thread).unwrap();
    assert!(matches!(
        body.conversation.items.last(),
        Some(DeskItem::Notice { limit: Some(said), detail: Some(detail), .. })
            if *said == limit && detail == "You've hit your usage limit."
    ));

    let on = json!({"thread": job.thread, "text": "", "intent": "on", "continue_with": "codex"});
    let (again, _) = desk.turn(on.clone());
    assert_eq!(again.adapter, crate::desk::AdapterId::CODEX);
    assert!(
        again.text.contains("sort the pull requests"),
        "{}",
        again.text
    );
    call(&mut desk.runtime, json!({ "send": on })).expect("sent again it is taken");
    assert_eq!(
        desk.said(job.thread),
        ["sort the pull requests", "sort the pull requests"],
        "sent again once"
    );
    assert!(desk.checks().is_empty() && row(&desk).is_none());
}

/// What waits behind a turn past the limit does not go into it one by one:
/// it is held, and the message the turn was cut in goes ahead of it, by a
/// retry or with another agent.
#[test]
fn what_waits_behind_a_limit_is_held_and_follows_the_message_it_cut() {
    for other in [None, Some("codex")] {
        let mut desk = Desk::new();
        let (job, _) = desk.thread("sort them");
        for text in ["then close the old ones", "and tell me"] {
            let send = json!({"send": {"thread": job.thread, "text": text}});
            call(&mut desk.runtime, send).unwrap();
        }
        desk.end(&job, TurnOutcome::Limited(None, Limit::default()));
        assert!(desk.quiet(), "nothing goes into the same limit");

        let press = match other {
            None => json!({"retry": {"thread": job.thread}}),
            Some(agent) => {
                json!({"send": {"thread": job.thread, "text": "", "intent": "on", "continue_with": agent}})
            }
        };
        call(&mut desk.runtime, press).unwrap();
        for text in ["sort them", "then close the old ones", "and tell me"] {
            let (next, _) = desk.next();
            assert!(next.text.contains(text), "{text}: {}", next.text);
            assert_eq!(
                next.adapter,
                other.map_or(job.adapter, |_| crate::desk::AdapterId::CODEX)
            );
            desk.end(&next, TurnOutcome::Done);
        }
        assert!(desk.checks().is_empty());
    }
}

/// A turn that told results and stopped at the limit cut none of the
/// operator's words, which were answered before: going on tells the results
/// again and asks nothing twice.
#[test]
fn going_on_after_a_limit_repeats_no_message_answered_before() {
    let mut desk = Desk::new();
    let (asked, _) = desk.say("book the room");
    desk.end(&asked, TurnOutcome::Done);
    let thread = desk.worked("draw the list");
    let (told, _) = desk.told();
    desk.end(&told, TurnOutcome::Limited(None, Limit::default()));
    let said = desk.said(ROOM);
    call(&mut desk.runtime, json!({"retry": {"thread": ROOM}})).unwrap();
    desk.runtime.tick_desk_results(u64::MAX);
    let (again, _) = desk.next();
    assert_eq!(again.thread, ROOM);
    let result = format!("[Result #{thread}]");
    assert!(again.text.contains(&result), "{}", again.text);
    assert_eq!(desk.said(ROOM), said, "no message of theirs went again");
}

/// With no time in the refusal, the usage Hide reads of that account names it
/// while a window of it is used up; else the agent's own line stands.
#[test]
fn a_limit_with_no_time_takes_the_one_hide_reads_else_the_agents_own_line() {
    use crate::usage::model::{
        Cell, Freshness, LimitReading, Scope, WindowKind, WindowOutcome, WindowReading,
    };
    let opens = crate::links::now_ms() / 1000 + 3600;
    for read in [None, Some(opens)] {
        let mut desk = Desk::new();
        if let Some(resets_at_s) = read {
            let agents = &mut desk.runtime.snapshot.usage.nodes[0].agents;
            let claude = agents.iter_mut().find(|row| row.agent == "claude").unwrap();
            claude.limits = Cell::Reading {
                value: LimitReading {
                    windows: vec![WindowReading {
                        kind: WindowKind::FiveHour,
                        scope: Scope::All,
                        outcome: WindowOutcome::Open {
                            used_percent: 100.0,
                            resets_at_s,
                        },
                    }],
                },
                freshness: Freshness::Fresh,
                observed_at_ms: 0,
            };
        }
        let (job, _) = desk.thread("sort the pull requests");
        let said = "You've hit your session limit";
        desk.end(
            &job,
            TurnOutcome::Limited(Some(said.into()), Limit::default()),
        );
        let DeskCheckKind::Stopped { limit: Some(limit) } = &desk.checks()[0].what else {
            panic!("{:?}", desk.checks());
        };
        assert_eq!(limit.opens_at_unix_ms, read.map(|at| at * 1000));
        assert_eq!(limit.said.as_deref(), read.is_none().then_some(said));
    }
}

/// An agent whose connector hides a failure ends the turn as done with
/// nothing in it (Pi's, its key refused): the operator's message was not
/// answered. A turn that asked, or that no message of theirs began, may end
/// without a word.
#[test]
fn a_turn_that_leaves_the_operators_message_with_nothing_did_not_finish() {
    let silent = |desk: &mut Desk, turn: &Send| {
        let ended = SeatReport::TurnEnded {
            tag: turn.tag,
            outcome: TurnOutcome::Silent,
        };
        desk.report(turn, ended);
    };
    let failed = |desk: &Desk, thread: u64| {
        let body = desk.runtime.desk.threads.body(thread).unwrap();
        let mut items = body.conversation.items.iter();
        items.any(|item| {
            matches!(
                item,
                DeskItem::Notice {
                    notice: crate::model::DeskNotice::TurnFailed,
                    detail: None,
                    limit: None,
                    ..
                }
            )
        })
    };
    let mut desk = Desk::new();
    let (turn, _) = desk.say("anything urgent?");
    silent(&mut desk, &turn);
    assert!(failed(&desk, ROOM));
    let (work, _) = desk.thread("sort them");
    silent(&mut desk, &work);
    assert!(failed(&desk, work.thread));
    assert_eq!(
        desk.checks().last().unwrap().what,
        DeskCheckKind::Stopped { limit: None },
        "it can be tried again"
    );

    let mut desk = Desk::new();
    let (turn, grant) = desk.say("which day?");
    desk.ask(grant, "Which day?", &[]);
    silent(&mut desk, &turn);
    assert!(!failed(&desk, ROOM), "it asked");
    let (turn, _) = desk.say("tidy up");
    let ran = json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "kind": "execute",
        "rawInput": {"command": "rm -r build"}});
    let ran = SeatReport::Call {
        tag: turn.tag,
        call: crate::desk::kept_call(&ran, 1),
    };
    desk.report(&turn, ran);
    silent(&mut desk, &turn);
    assert!(
        !failed(&desk, ROOM),
        "it did its work, which a retry repeats"
    );
    desk.worked("draw the list");
    let (told, _) = desk.told();
    silent(&mut desk, &told);
    assert!(
        !failed(&desk, ROOM),
        "no message of the operator's began it"
    );
}

/// Mission-186: words a phone said with no link go by themselves only while
/// the row says the thread stands where it did. A card moves it with no word
/// said and no turn ended, since plain words sent then would answer it; so
/// does a reply once it is done, which is when a phone draws it, and more of
/// one begun before. The operator's own message does not.
#[test]
fn a_thread_stands_by_what_its_bot_said_and_asks() {
    use crate::runtime::desk::thread_call::tests::rows;
    let stand = |desk: &Desk| {
        let row = rows(&desk.runtime)[0]["stand"].clone();
        row.as_str().expect("a thread stands somewhere").to_owned()
    };
    let mut desk = Desk::new();
    let (job, grant) = desk.thread("배포 봐 줘");
    let begun = stand(&desk);
    call(
        &mut desk.runtime,
        json!({"send": {"thread": job.thread, "text": "천천히 해", "intent": "own"}}),
    )
    .unwrap();
    assert_eq!(stand(&desk), begun, "the operator's own words");
    desk.report(
        &job,
        SeatReport::Text {
            tag: job.tag,
            text: "확인 중".into(),
        },
    );
    desk.ask(grant, "지금 배포할까요?", &["네", "아니오"]);
    let asked = stand(&desk);
    assert_ne!(asked, begun, "a card alone");
    desk.report(
        &job,
        SeatReport::Text {
            tag: job.tag,
            text: " 끝났어요.".into(),
        },
    );
    desk.end(&job, TurnOutcome::Done);
    assert_ne!(stand(&desk), asked, "the reply done");
}
