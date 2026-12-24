//! Hide ends while a bot works and starts again over the same files: the
//! person is asked once, and what they answer goes once.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

use serde_json::{Value, json};

use super::super::Report;
use super::super::parent::tests::{Bot, ended};
use super::super::seat::{SeatOrder, SeatReport, Send, TurnOutcome};
use super::super::tests::{claude_options, opened_in, permission_with, send};
use super::super::thread_call::tests::{call, started};
use super::super::worker::Order;
use crate::desk::AdapterId;
use crate::model::{
    DeskAgentState, DeskApprovalState, DeskItem, DeskNotice, DeskRunningWork, DeskThreadAsk,
    DeskThreadState,
};
use crate::runtime::Runtime;

/// This machine's Hide over the files under `root`.
struct Hide<'a> {
    root: &'a Path,
    runtime: Runtime,
    received: Receiver<Order>,
}

impl<'a> Hide<'a> {
    fn start(root: &'a Path) -> Self {
        let (runtime, received) = started(root);
        Self {
            root,
            runtime,
            received,
        }
    }

    /// Hide ends, whatever runs, and starts again.
    fn again(self) -> Self {
        let root = self.root;
        drop((self.runtime, self.received));
        Self::start(root)
    }

    /// The Hide that starts over the threads and bots as their files are at
    /// this moment, copied to `to`: what a kill now would leave.
    fn killed_now(&self, to: &'a Path) -> Self {
        let (state, copied) = (self.root.join("state"), to.join("state"));
        let threads = hide_kit::layout::desk_threads_dir;
        copy(&threads(&state), &threads(&copied));
        let bots = hide_kit::layout::desk_bots_store;
        std::fs::copy(bots(&state), bots(&copied)).unwrap();
        Self::start(to)
    }

    /// The look at the agents finds Claude's adapter `state`.
    fn finds(&mut self, state: DeskAgentState) {
        let look = vec![(AdapterId::CLAUDE, state, None)];
        self.runtime.desk_report(Report::Availability(look));
    }

    fn says(&mut self, send: Value) -> Result<Value, String> {
        call(&mut self.runtime, json!({ "send": send }))
    }

    /// The messages handed to an agent since the last look.
    fn sent(&self) -> Vec<Send> {
        let orders = self.received.try_iter();
        orders
            .filter_map(|order| match order {
                Order::Seat(_, SeatOrder::Send(send)) => Some(*send),
                _ => None,
            })
            .collect()
    }

    /// The one message handed to an agent, which has it.
    fn works(&mut self) -> Send {
        let send = self.opens();
        self.report(send.thread, SeatReport::Prompted { tag: send.tag });
        send
    }

    /// The one message due to an agent whose session is open and which has
    /// not been given it yet.
    fn opens(&mut self) -> Send {
        let mut sent = self.sent();
        assert_eq!(sent.len(), 1, "one message goes");
        let send = sent.remove(0);
        let seat = self.runtime.desk.seats.of(send.thread).unwrap();
        opened_in(&mut self.runtime, seat, AdapterId::CLAUDE);
        send
    }

    fn report(&mut self, thread: u64, report: SeatReport) {
        let seat = self.runtime.desk.seats.of(thread).unwrap();
        self.runtime.desk_report(Report::Seat(seat, report));
    }

    fn ends(&mut self, send: &Send, text: &str) {
        let (tag, text) = (send.tag, text.to_owned());
        self.report(send.thread, SeatReport::Text { tag, text });
        let outcome = TurnOutcome::Done;
        self.report(send.thread, SeatReport::TurnEnded { tag, outcome });
    }

    fn items(&mut self, thread: u64) -> Vec<DeskItem> {
        let loaded = self.runtime.load_for_call(Some(thread));
        let body = self.runtime.desk.threads.body(thread).expect("its words");
        let items = body.conversation.items.clone();
        self.runtime.desk_thread_end_call(loaded);
        items
    }

    /// Hide's questions about cut work in 내 차례.
    fn asks(&self) -> Vec<DeskThreadAsk> {
        let section = self.runtime.snapshot.desk_threads.as_deref().unwrap();
        let asks = section.asks.iter();
        asks.filter(|ask| ask.lost.is_some()).cloned().collect()
    }

    /// The cards of those questions that stand in thread `thread`.
    fn cards(&mut self, thread: u64) -> Vec<(u64, Vec<String>)> {
        let items = self.items(thread);
        let cards = items.into_iter().filter_map(|item| match item {
            DeskItem::Ask {
                id,
                choices,
                answer: None,
                replaced: false,
                lost: Some(_),
                ..
            } => Some((id, choices)),
            _ => None,
        });
        cards.collect()
    }

    /// Presses answer `at` of the one question that stands in `thread`.
    fn press(&mut self, thread: u64, at: usize) -> Value {
        let cards = self.cards(thread);
        let [(card, choices)] = &cards[..] else {
            panic!("one question stands: {cards:?}");
        };
        let press = json!({"thread": thread, "text": choices[at], "ask": card, "way": "choice"});
        self.says(press.clone()).unwrap();
        press
    }

    fn state(&self, thread: u64) -> DeskThreadState {
        let line = self.runtime.desk.threads.line(thread).unwrap();
        super::super::threads::desk_thread_state(line, &self.runtime.desk_thread_facts_of(thread))
    }
}

/// Copies folder `from` to `to`.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).unwrap();
        }
    }
}

/// The turn Hide's end cut stands as one question in its thread and in 내
/// 차례, its open card closed, and nothing goes by itself, what waited
/// behind it either. `이어서 시키기` goes once, ahead of that, says what
/// happened and not the message again, which the conversation a new session
/// is handed holds.
#[test]
fn a_cut_turn_is_asked_about_once_and_goes_on_once_ahead_of_what_waits() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "배포 스크립트를 고쳐 줘"}))
        .unwrap();
    let turn = hide.works();
    super::super::tests::ask_permission(&mut hide.runtime);
    let grant = hide.runtime.desk.seats.get(0).unwrap().grant.unwrap();
    hide.report(1, permission_with(grant, "rm -rf x", claude_options()));
    hide.says(json!({"thread": turn.thread, "text": "끝나면 알려 줘"}))
        .unwrap();

    let mut hide = hide.again();
    assert_eq!(hide.sent().len(), 0, "nothing goes by itself");
    let asks = hide.asks();
    assert_eq!(asks.len(), 1);
    assert_eq!((asks[0].thread, asks[0].asker.as_deref()), (1, None));
    assert_eq!(hide.state(1), DeskThreadState::Asking);
    assert!(hide.items(1).iter().any(|item| matches!(
        item,
        DeskItem::Approval {
            state: DeskApprovalState::Closed,
            ..
        }
    )));

    // Ended and started again before an answer, it is the same question.
    let mut hide = hide.again();
    assert_eq!(hide.asks(), asks);

    let press = hide.press(1, 0);
    assert_eq!(hide.says(press), Err("desk_ask_not_waiting".into()));
    let goes_on = hide.works();
    assert!(
        goes_on.text.contains("Hide stopped in the middle") && !goes_on.text.contains("배포"),
        "{}",
        goes_on.text
    );
    assert_eq!(goes_on.resume.as_deref(), Some("claude-session"));
    let handed = goes_on.fresh_words(&hide.runtime).expect("a new session's");
    assert!(handed.contains("배포 스크립트를 고쳐 줘"), "{handed}");
    assert_eq!(hide.asks(), []);
    hide.ends(&goes_on, "다 고쳤어요.");
    let waited = hide.works();
    assert_eq!(waited.text, "끝나면 알려 줘");
    hide.ends(&waited, "네.");

    let hide = hide.again();
    assert_eq!((hide.sent().len(), hide.asks()), (0, vec![]));
    assert_eq!(hide.state(1), DeskThreadState::Done);
}

/// Told to go on and ended again before a seat took it, it goes by itself
/// at the next start, once; cut again while it goes on, it is asked again,
/// once.
#[test]
fn told_to_go_on_it_goes_once_across_another_end_of_hide() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "하나"})).unwrap();
    hide.works();
    let mut hide = hide.again();
    // The one seat is another thread's.
    hide.says(json!({"text": "둘"})).unwrap();
    hide.works();
    hide.press(1, 0);
    assert_eq!(hide.sent().len(), 0, "it waits for the seat");

    let mut hide = hide.again();
    let goes_on = hide.works();
    assert_eq!(goes_on.thread, 1);
    assert!(goes_on.text.contains("Hide stopped in the middle"));
    let asked: Vec<u64> = hide.asks().iter().map(|ask| ask.thread).collect();
    assert_eq!(asked, [2], "its own turn is asked about, not the first");

    let mut hide = hide.again();
    assert_eq!(hide.sent().len(), 0);
    let mut asked: Vec<u64> = hide.asks().iter().map(|ask| ask.thread).collect();
    asked.sort_unstable();
    assert_eq!(asked, [1, 2]);
    assert_eq!(hide.cards(1).len(), 1);
}

/// `그만하기` sends nothing and leaves the thread at rest, over the next
/// start too; what waited behind the turn goes on, a full line of it too,
/// which refuses no answer.
#[test]
fn left_it_sends_nothing_and_what_waited_goes() {
    for waits in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut hide = Hide::start(root.path());
        hide.says(json!({"text": "하나"})).unwrap();
        hide.works();
        let behind = if waits {
            crate::model::DESK_QUEUED_MAX
        } else {
            0
        };
        for n in 0..behind {
            hide.says(json!({"thread": 1, "text": format!("다음 {n}")}))
                .unwrap();
        }
        let mut hide = hide.again();
        hide.press(1, 1);
        for n in 0..behind {
            let mut sent = hide.sent();
            assert_eq!(sent.len(), 1);
            let next = sent.remove(0);
            assert_eq!(next.text, format!("다음 {n}"));
            if n == 0 {
                opened_in(&mut hide.runtime, 0, AdapterId::CLAUDE);
            }
            hide.ends(&next, "했어요.");
        }
        assert_eq!(hide.sent().len(), 0);
        assert_eq!(hide.state(1), DeskThreadState::Done);
        let hide = hide.again();
        assert_eq!((hide.sent().len(), hide.asks()), (0, vec![]));
    }
}

/// A turn cut before its prompt went into the session: its agent has none of
/// the message, so what goes on carries it, with its files, however often
/// Hide ends again before the agent has it, the operator's own words in its
/// place too. Once it was given, none of it goes again.
#[test]
fn a_message_its_agent_never_got_goes_with_what_goes_on() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "하나를 해 줘"})).unwrap();
    hide.opens();
    let body = hide.runtime.desk.threads.body_mut(1).unwrap();
    for item in &mut body.conversation.items {
        if let DeskItem::User { attachments, .. } = item {
            attachments.push(crate::model::DeskAttachment {
                name: "표.csv".into(),
                bytes: 1,
                path: "/files/표.csv".into(),
            });
        }
    }
    hide.runtime.desk.threads.changed(1);
    let first = |turn: &Send| {
        assert_eq!(turn.resume.as_deref(), Some("claude-session"));
        turn.text.contains("하나를 해 줘") && turn.text.contains("\"/files/표.csv\"")
    };
    for _ in 0..2 {
        hide = hide.again();
        hide.press(1, 0);
        let turn = hide.opens();
        assert!(
            first(&turn)
                && turn
                    .text
                    .contains("nothing that reached outside a second time"),
            "{}",
            turn.text
        );
    }
    hide = hide.again();
    hide.says(json!({"thread": 1, "text": "둘을 먼저 해 줘"}))
        .unwrap();
    let turn = hide.opens();
    assert!(
        first(&turn) && turn.text.contains("둘을 먼저 해 줘"),
        "{}",
        turn.text
    );
    hide = hide.again();
    hide.press(1, 0);
    let turn = hide.works();
    assert!(
        first(&turn) && turn.text.contains("둘을 먼저 해 줘"),
        "{}",
        turn.text
    );
    let said = hide.items(1);
    let said = said
        .iter()
        .filter(|item| matches!(item, DeskItem::User { text, .. } if text == "하나를 해 줘"));
    assert_eq!(said.count(), 1);

    hide = hide.again();
    hide.press(1, 0);
    let turn = hide.works();
    assert!(
        !first(&turn) && !turn.text.contains("둘을 먼저"),
        "{}",
        turn.text
    );
}

/// ■ was pressed and Hide ended before the agent said it stopped: the
/// operator wanted nothing more of the turn, so nothing is asked.
#[test]
fn a_turn_the_operator_stopped_is_not_asked_about() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "하나"})).unwrap();
    hide.works();
    call(&mut hide.runtime, json!({"stop": {"thread": 1}})).unwrap();
    let mut hide = hide.again();
    assert_eq!((hide.sent().len(), hide.asks()), (0, vec![]));
    assert_eq!(hide.cards(1), []);
    assert_ne!(hide.state(1), DeskThreadState::Thinking);
}

/// Words asked over another app's window go in a cut turn's place with what
/// that window held.
#[test]
fn words_asked_over_a_window_go_in_its_place_with_what_it_held() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "하나", "source": "conversation"}))
        .unwrap();
    hide.works();
    let mut hide = hide.again();
    let context = "Slack · #general";
    hide.says(json!({"text": "이거 답장 써 줘", "source": "hotkey", "context": context}))
        .unwrap();
    let turn = hide.works();
    assert!(
        turn.text.contains("이거 답장 써 줘") && turn.text.contains(context),
        "{}",
        turn.text
    );
}

/// A message asked over another app's window that its agent never got goes
/// again as it went, with what that window held.
#[test]
fn a_message_asked_over_a_window_goes_again_with_what_it_held() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    let context = "Slack · #general";
    hide.says(json!({"text": "이거 답장 써 줘", "source": "hotkey", "context": context}))
        .unwrap();
    let turn = hide.opens();
    assert!(turn.text.contains(context), "{}", turn.text);
    let mut hide = hide.again();
    hide.press(turn.thread, 0);
    let again = hide.works();
    assert!(
        again.text.contains("이거 답장 써 줘") && again.text.contains(context),
        "{}",
        again.text
    );
}

/// Words of the operator's own go in place of both answers, written in the
/// thread or in the main conversation's box, whose bot reads nothing while
/// Hide asks; its next message waits for nothing more.
#[test]
fn words_of_their_own_go_in_place_of_the_answers() {
    for main in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut hide = Hide::start(root.path());
        let mut send = json!({"text": "하나"});
        if main {
            send["source"] = json!("conversation");
        }
        hide.says(send).unwrap();
        let thread = hide.works().thread;
        let mut hide = hide.again();
        assert_eq!(hide.asks().len(), 1);
        hide.says(json!({"thread": thread, "text": "그건 됐고 둘을 해 줘"}))
            .unwrap();
        assert_eq!((hide.asks(), hide.cards(thread)), (vec![], vec![]));
        let turn = hide.works();
        assert!(
            turn.text.contains("Hide stopped in the middle")
                && turn.text.contains("그건 됐고 둘을 해 줘"),
            "{}",
            turn.text
        );
        let said = hide.items(thread);
        let said = said.iter().filter(
            |item| matches!(item, DeskItem::User { text, .. } if text == "그건 됐고 둘을 해 줘"),
        );
        assert_eq!(said.count(), 1);
    }
}

/// A new topic asked for while the main conversation's turn ran, which an
/// end of Hide cut: the turn that goes on is of the topic before, so the
/// divider stands after it, and a next message begins the new one with no
/// word of the old.
#[test]
fn a_new_topic_asked_for_in_a_cut_turn_stands_after_it_or_leaves_it() {
    for go_on in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let mut hide = Hide::start(root.path());
        hide.says(json!({"text": "표 만들어 줘", "source": "conversation"}))
            .unwrap();
        let room = hide.works().thread;
        call(&mut hide.runtime, json!({"topic": {}})).unwrap();
        let mut hide = hide.again();
        assert_eq!(hide.asks().len(), 1);
        let topics = |hide: &mut Hide| {
            let items = hide.items(room);
            let topics = items
                .iter()
                .filter(|item| matches!(item, DeskItem::Topic { .. }));
            topics.count()
        };
        if go_on {
            hide.press(room, 0);
            let turn = hide.works();
            assert!(turn.text.contains("Hide stopped in the middle"));
            assert_eq!(topics(&mut hide), 0);
            hide.ends(&turn, "만들었어요.");
        } else {
            hide.says(json!({"text": "여행 짜 줘", "source": "conversation"}))
                .unwrap();
            assert_eq!(hide.works().text, "여행 짜 줘");
            assert_eq!((hide.asks(), hide.cards(room)), (vec![], vec![]));
        }
        assert_eq!(topics(&mut hide), 1);
    }
}

/// A turn the agent began by itself is asked about as a message's is.
#[test]
fn a_turn_the_agent_began_by_itself_is_asked_about() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "찾아보고 알려 줘"})).unwrap();
    let turn = hide.works();
    hide.ends(&turn, "찾는 중이에요.");
    let grant = hide.runtime.desk.seats.get(0).unwrap().grant.unwrap();
    hide.report(
        1,
        SeatReport::OwnTurn {
            tag: turn.tag + 1,
            adapter: AdapterId::CLAUDE,
            line: 1,
            grant,
        },
    );
    assert_eq!(hide.state(1), DeskThreadState::Thinking);
    let mut hide = hide.again();
    assert_eq!(hide.asks().len(), 1);
    hide.press(1, 0);
    let goes_on = hide.works();
    assert_eq!(goes_on.resume.as_deref(), Some("claude-session"));
}

/// A question the bot put to the operator in the turn that was cut still
/// stands, and its answer goes on with the work: Hide asks nothing beside
/// it.
#[test]
fn a_question_of_the_bot_s_own_stands_in_place_of_hide_s() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "배포해 줘"})).unwrap();
    hide.works();
    let grant = hide.runtime.desk.seats.get(0).unwrap().grant.unwrap();
    let node = hide.runtime.node.as_str().to_owned();
    let caller = crate::workspace_control::desk_caller_id(grant);
    let choices = ["지금".to_owned(), "나중에".to_owned()];
    hide.runtime
        .desk_thread_ask_command(&node, &caller, "언제 할까요?", &choices, None)
        .unwrap();
    let mut hide = hide.again();
    assert_eq!(hide.asks(), []);
    hide.says(json!({"thread": 1, "text": "지금"})).unwrap();
    let turn = hide.works();
    assert!(turn.text.contains("언제 할까요?"), "{}", turn.text);
}

/// A question the bot left standing from a turn before the cut one says
/// nothing of the cut one: once it is answered, Hide asks.
#[test]
fn an_older_question_of_the_bot_s_does_not_stand_in_place_of_hide_s() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.says(json!({"text": "배포해 줘"})).unwrap();
    let turn = hide.works();
    let grant = hide.runtime.desk.seats.get(0).unwrap().grant.unwrap();
    let node = hide.runtime.node.as_str().to_owned();
    let caller = crate::workspace_control::desk_caller_id(grant);
    let choices = ["지금".to_owned(), "나중에".to_owned()];
    hide.runtime
        .desk_thread_ask_command(&node, &caller, "언제 할까요?", &choices, None)
        .unwrap();
    hide.ends(&turn, "물어볼게요.");
    let asked = crate::links::now_ms();
    while crate::links::now_ms() == asked {
        std::hint::spin_loop();
    }
    hide.report(
        1,
        SeatReport::OwnTurn {
            tag: turn.tag + 1,
            adapter: AdapterId::CLAUDE,
            line: 1,
            grant,
        },
    );
    let mut hide = hide.again();
    hide.says(json!({"thread": 1, "text": "지금"})).unwrap();
    assert_eq!((hide.sent().len(), hide.asks().len()), (0, 1));
    hide.press(1, 1);
    let turn = hide.works();
    assert!(turn.text.contains("언제 할까요?"), "{}", turn.text);
}

/// What goes once the started Hide knows its letters: a thread that owes a
/// turn has its words read in first when they are away, which they are as
/// soon as the start's own save of them is on disk.
fn letters_read(bot: &mut Bot) -> Vec<(u64, String)> {
    bot.read_in();
    bot.runtime.desk_dispatch();
    bot.sends()
}

/// A turn Hide started on a session's letter is given the letter again, as
/// before, and asks nothing: nothing took it. Its agent may have answered it
/// or done half of it, so it is told to look first, that once, whichever turn
/// it comes with, and that word is of the letter alone.
#[test]
fn a_turn_a_letter_woke_is_given_it_again_and_asked_nothing() {
    let look = "nothing that reached outside a second time";
    let has = |bot: &mut Bot, tag: u64| {
        bot.runtime.test_seat_report(SeatReport::Prompted { tag });
        ended(&mut bot.runtime, 0, tag);
    };
    for writes in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        bot.letter("request", "merge now?");
        let sends = bot.sends();
        assert!(sends[0].1.contains("merge now?"));
        bot.runtime
            .test_seat_report(SeatReport::Prompted { tag: sends[0].0 });
        if writes {
            assert!(send(&mut bot.runtime, Some(1), json!({"text": "새 부탁"})));
        }
        let mut bot = bot.restart(root.path());
        if writes {
            // What waited goes as Hide starts, before the letters are read.
            let sends = bot.sends();
            assert_eq!(sends.len(), 1, "{sends:?}");
            assert_eq!(sends[0].1, "새 부탁");
            assert!(send(&mut bot.runtime, Some(1), json!({"text": "하나 더"})));
            has(&mut bot, sends[0].0);
        }
        let sends = letters_read(&mut bot);
        assert_eq!(sends.len(), 1, "{sends:?}");
        let text = &sends[0].1;
        let (had, new) = text
            .split_once("[What that turn had ends here.]")
            .unwrap_or_else(|| panic!("{text}"));
        assert!(had.contains("merge now?") && had.contains(look), "{had}");
        assert!(!had.contains("하나 더") && !new.contains(look), "{text}");
        assert_eq!(new.contains("하나 더"), writes, "{text}");
        assert_eq!(bot.asks(), []);
        has(&mut bot, sends[0].0);
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "고마워"})));
        let next = bot.sends();
        assert!(!next[0].1.contains(look), "{}", next[0].1);
    }
}

/// A turn on a letter that was cut before its agent got anything did nothing
/// to look at: the letter goes again as any that waits, and no later one
/// comes with a word about it.
#[test]
fn a_letter_no_agent_got_goes_again_with_no_word_of_work_done() {
    let look = "nothing that reached outside a second time";
    let root = tempfile::tempdir().unwrap();
    let mut bot = Bot::stored(root.path());
    bot.letter("request", "merge now?");
    assert_eq!(bot.sends().len(), 1);
    let mut bot = bot.restart(root.path());
    let sends = letters_read(&mut bot);
    assert_eq!(sends.len(), 1, "{sends:?}");
    assert!(sends[0].1.contains("merge now?"), "{}", sends[0].1);
    assert!(!sends[0].1.contains(look), "{}", sends[0].1);
}

/// What hided reads for its idle exit: a bot is at work while its turn runs
/// or its card waits, and while work it left running goes on, and a seat at
/// rest is not.
#[test]
fn a_bot_is_at_work_until_its_turn_and_what_it_left_running_end() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    let at_work = hide.runtime.bots_at_work();
    let works = || at_work.load(Ordering::SeqCst);
    assert!(!works());
    hide.says(json!({"text": "하나"})).unwrap();
    assert!(works(), "from its start");
    let turn = hide.works();
    let grant = hide.runtime.desk.seats.get(0).unwrap().grant.unwrap();
    let running = |rows: Value| SeatReport::Running {
        grant,
        work: serde_json::from_value::<DeskRunningWork>(json!({
            "background": 1, "background_rows": rows,
        }))
        .unwrap(),
    };
    hide.report(1, running(json!([{"id": "b1", "task": "make test"}])));
    hide.ends(&turn, "돌려 뒀어요.");
    assert!(works(), "what it left running goes on");
    hide.report(1, running(json!([])));
    assert!(!works(), "its process rests in its seat");
}

/// Hide killed the moment it took a message, a new thread's or the main
/// conversation's own, finds it at the next start: it goes, or the person is
/// asked about its turn, and it never stands without either.
#[test]
fn a_message_hide_took_is_found_by_the_start_after_a_kill_at_that_moment() {
    for place in [json!({"start": "new"}), json!({"source": "conversation"})] {
        let (root, copied) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut hide = Hide::start(root.path());
        let mut send = json!({"bot": "hide", "text": "빌드 돌려 줘", "intent": "one"});
        send.as_object_mut()
            .unwrap()
            .extend(place.as_object().unwrap().clone());
        let taken = hide.says(send).unwrap();
        let next = hide.killed_now(copied.path());
        let thread = taken["thread"].as_u64().unwrap();
        assert!(
            next.runtime.desk.threads.line(thread).is_some(),
            "{place}: its thread"
        );
        assert_eq!(next.asks().len() + next.sent().len(), 1, "{place}");
    }
}

/// A kill between a message's thread and the index leaves words the index
/// knows nothing of, whose turn no agent was given: the person is asked about
/// it, in a conversation at the start and in a thread once its words are
/// read, and the same press sent again is told it stands there.
#[test]
fn a_message_killed_before_its_index_is_asked_about() {
    for conversation in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let mut hide = Hide::start(root.path());
        let place = |text: &str| match conversation {
            true => json!({"bot": "hide", "source": "conversation", "text": text}),
            false => json!({"text": text}),
        };
        let thread = hide.says(place("하나")).unwrap()["thread"]
            .as_u64()
            .unwrap();
        let turn = hide.works();
        hide.ends(&turn, "했어요.");
        // A thread that owes its conversation no result has no work, so a
        // start reads none of its words.
        let kept = &mut hide.runtime.desk.threads;
        kept.line_mut(thread).unwrap().reporting = false;
        kept.changed(thread);
        kept.test_saved();
        let threads = hide_kit::layout::desk_threads_dir(&root.path().join("state"));
        let indexes = ["index.json", "rooms.json"].map(|name| threads.join(name));
        let before = indexes.each_ref().map(|index| std::fs::read(index).ok());
        // Two messages of one millisecond are not told apart.
        let written = crate::links::now_ms();
        while crate::links::now_ms() == written {
            std::thread::yield_now();
        }

        let mut send = place("둘");
        send["intent"] = json!("k");
        if !conversation {
            send["thread"] = json!(thread);
        }
        hide.says(send.clone()).unwrap();
        drop(hide);
        for (index, before) in indexes.iter().zip(before) {
            if let Some(before) = before {
                std::fs::write(index, before).unwrap();
            }
        }

        let mut hide = Hide::start(root.path());
        assert_eq!(hide.asks().len(), usize::from(conversation), "at the start");
        hide.says(send).unwrap();
        assert_eq!(hide.asks().len(), 1, "conversation: {conversation}");
        assert_eq!(hide.cards(thread).len(), 1);
        assert!(hide.sent().is_empty(), "nothing goes by itself");
        hide.press(thread, 0);
        assert_eq!(hide.sent().len(), 1, "it goes once");
    }
}

/// Hide does not say it took a message it could not write. The same message
/// sent again under its key is that one, saved then, and goes once.
#[test]
fn a_message_that_does_not_reach_the_disk_is_refused_and_is_the_same_one_sent_again() {
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.runtime.desk.threads.test_saved();
    let state = root.path().join("state");
    let index = hide_kit::layout::desk_threads_index(&hide_kit::layout::desk_threads_dir(&state));
    if index.exists() {
        std::fs::remove_file(&index).unwrap();
    }
    // A folder that holds something stands where the index goes.
    std::fs::create_dir_all(index.join("kept")).unwrap();
    let send = json!({"bot": "hide", "start": "new", "text": "빌드 돌려 줘", "intent": "one"});
    let unsaved = Err("desk_thread_unsaved".to_owned());
    assert_eq!(hide.says(send.clone()), unsaved);
    assert_eq!(hide.says(send.clone()), unsaved, "asked again");

    std::fs::remove_dir_all(&index).unwrap();
    let taken = hide.says(send).unwrap();
    assert_eq!(taken["thread"], 1);
    assert!(hide.runtime.desk.threads.line(2).is_none(), "one thread");
    // hided's check of a reply sent again names it, so its files are not
    // asked for again.
    let mut reply = json!({"thread": 1, "text": "둘", "intent": "two"});
    hide.says(reply.clone()).unwrap();
    reply["check"] = json!(true);
    assert!(hide.says(reply).unwrap()["item"].is_u64());
    assert_eq!(hide.sent().len(), 1);
    drop(hide);
    let hide = Hide::start(root.path());
    assert!(hide.runtime.desk.threads.line(1).is_some(), "it was saved");
}

/// The first message fetches its agent's adapter, and a Hide that ends in the
/// middle fetches it again at its next start: the thread says so in the one
/// line it says it in without an end of Hide, and one after a fetch that
/// failed is a line of its own.
#[test]
fn a_fetch_cut_with_hide_is_said_once_in_its_thread() {
    let said = |hide: &mut Hide| {
        let items = hide.items(1).into_iter();
        items
            .filter_map(|item| match item {
                DeskItem::Notice { notice, .. } => Some(notice),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let root = tempfile::tempdir().unwrap();
    let mut hide = Hide::start(root.path());
    hide.finds(DeskAgentState::NotFetched);
    hide.says(json!({"text": "하나"})).unwrap();
    assert_eq!(said(&mut hide), [DeskNotice::Preparing]);
    drop(hide);

    let (mut runtime, received) = super::super::tests::runtime(root.path());
    runtime.install_desk_store(crate::desk::restore(&root.path().join("state")));
    let mut hide = Hide {
        root: root.path(),
        runtime,
        received,
    };
    hide.finds(DeskAgentState::NotFetched);
    let fetches = hide.received.try_iter();
    let fetches = fetches.filter(|order| matches!(order, Order::Install { .. }));
    assert_eq!(fetches.count(), 1, "it is fetched again");
    assert_eq!(said(&mut hide), [DeskNotice::Preparing]);

    hide.finds(DeskAgentState::InstallFailed);
    hide.says(json!({"thread": 1, "text": "둘"})).unwrap();
    let failed = [
        DeskNotice::Preparing,
        DeskNotice::InstallFailed,
        DeskNotice::Preparing,
    ];
    assert_eq!(said(&mut hide), failed);
}
