//! A Hide Bot thread's question to the operator (PRD Hide Bot 2 D-22, B18,
//! B46): `hide thread ask` puts its card in the thread and one bot line in
//! Needs You, both kept on the thread's line until the operator answers.
//! The operator answers with a reply, from the card's choices, its
//! `직접 답하기` or the box: the reply goes to the agent as the thread's next
//! message, naming the question, and the agent passes it on to its session.

use serde_json::{Value, json};

use crate::desk::thread_store::ThreadAsk;
use crate::model::{DeskAskAnswer, DeskAskSession, DeskItem, DeskQueuedMessage};
use crate::runtime::Runtime;
use crate::workspace_control::Caller;

/// The ask's first line Needs You shows, in characters.
const ASK_LINE_CHARS: usize = 200;

impl Runtime {
    /// `hide thread ask`, its sizes already admitted
    /// (`DeskThreadCommand::valid`): only a Hide Bot thread's agent, in the
    /// seat it sits in now, asks; a session it names is one of its own
    /// (D-34). The thread holds one question: a new one takes the place of
    /// one still waiting, whose card says so, since the agent asks what it
    /// needs now.
    pub(crate) fn desk_thread_ask_command(
        &mut self,
        device: &str,
        caller: &str,
        question: &str,
        choices: &[String],
        session: Option<&str>,
    ) -> Result<Value, String> {
        let Caller::Desk { grant } = Caller::parse(caller) else {
            return Err("desk_ask_not_bot".into());
        };
        if self.node != device || !self.desk_grant_live(grant) {
            return Err("desk_not_running".into());
        }
        let thread = self.desk_grant_thread(grant).ok_or("desk_not_running")?;
        let question = question.trim();
        let session = match session {
            Some(pane) => {
                let work = self
                    .desk_thread_work_in(thread, device, pane)
                    .ok_or(crate::access::DESK_NOT_OWN_PANE)?;
                let pane_id = work.pane(self.node.as_str());
                let agent_id = work.agent_id.clone();
                let name = self
                    .agent_rows()
                    .find(|row| row.pane_id == pane_id)
                    .map_or_else(|| pane_id.clone(), |row| row.identity_label.clone());
                Some(DeskAskSession {
                    agent_id,
                    pane_id,
                    name,
                })
            }
            None => None,
        };
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return Err("thread_not_found".into());
        };
        if let Some(waiting) = line.ask.take()
            && let Some(DeskItem::Ask { replaced, .. }) = body
                .conversation
                .items
                .iter_mut()
                .find(|item| item.id() == waiting.item)
        {
            *replaced = true;
        }
        let at_ms = crate::links::now_ms();
        let id = body.conversation.next_id();
        line.ask = Some(ThreadAsk {
            item: id,
            at_ms,
            line: first_line(question),
            pane: session.as_ref().map(|session| session.pane_id.clone()),
        });
        body.conversation.push(DeskItem::Ask {
            id,
            question: question.to_owned(),
            choices: choices
                .iter()
                .map(|choice| choice.trim().to_owned())
                .collect(),
            session,
            at_ms,
            answer: None,
            replaced: false,
        });
        self.desk_mark_item(thread, id);
        self.desk.threads.changed(thread);
        self.desk_changed();
        Ok(json!({"thread": thread, "item": id}))
    }

    /// A reply to thread `thread` while its agent asks answers the ask: the
    /// card keeps what was answered, the bot line leaves, and the reply,
    /// queued as `message`, carries the question to the agent.
    pub(super) fn desk_answer_ask(&mut self, thread: u64, text: &str, message: u64) {
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return;
        };
        let Some(ask) = line.ask.take() else {
            return;
        };
        let card = body
            .conversation
            .items
            .iter_mut()
            .find(|item| item.id() == ask.item);
        if let Some(DeskItem::Ask {
            choices, answer, ..
        }) = card
        {
            *answer = Some(DeskAskAnswer {
                choice: choices
                    .iter()
                    .position(|choice| choice == text)
                    .and_then(|at| u32::try_from(at).ok()),
                text: text.to_owned(),
                at_ms: crate::links::now_ms(),
                message,
            });
        }
    }

    /// What reaches the agent for `message` when it answers its question:
    /// the question and its session first, so the agent knows which ask it
    /// answers and whom to pass it on to; none for any other message.
    pub(super) fn desk_answer_words(
        &self,
        thread: u64,
        message: &DeskQueuedMessage,
    ) -> Option<String> {
        let body = self.desk.threads.body(thread)?;
        body.conversation
            .items
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::Ask {
                    question,
                    session,
                    answer: Some(answer),
                    ..
                } if answer.message == message.id => {
                    let about = session.as_ref().map_or_else(String::new, |session| {
                        format!(" about {} (pane {})", session.name, session.pane_id)
                    });
                    Some(format!(
                        "The operator answered your question{about}: \"{}\"\nTheir answer:\n{}",
                        first_line(question),
                        message.text
                    ))
                }
                _ => None,
            })
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_control())
        .take(ASK_LINE_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::parent::tests::{Bot, CHILD_PANE, ended};
    use super::super::seat::{SeatReport, TurnOutcome};
    use super::super::tests::{opened, send, sent};
    use super::super::thread_call::tests::{call, rows, started};
    use crate::desk::AdapterId;
    use crate::model::{DeskItem, DeskThreadAskKind, DeskThreadState};
    use crate::runtime::Runtime;
    use crate::workspace_control::desk_caller_id;

    const QUESTION: &str = "Merge the fix?";

    /// `hide thread ask` from `caller` on this machine.
    fn ask_as(
        runtime: &mut Runtime,
        caller: &str,
        options: &[&str],
        pane: Option<&str>,
    ) -> Result<Value, String> {
        let node = runtime.node.as_str().to_owned();
        let options: Vec<String> = options.iter().map(|option| (*option).to_owned()).collect();
        runtime.desk_thread_ask_command(&node, caller, QUESTION, &options, pane)
    }

    fn the_ask(items: &[DeskItem]) -> DeskItem {
        items
            .iter()
            .find(|item| matches!(item, DeskItem::Ask { .. }))
            .cloned()
            .expect("the card")
    }

    /// B18, B46: the bot's question is a card in its thread and one bot
    /// line in Needs You until the operator answers; a choice pressed goes
    /// to the bot as its next message, with the question and its session.
    #[test]
    fn a_bots_question_waits_as_its_card_and_line_and_the_answer_reaches_it_with_the_question() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "merge when green"})
        ));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        let caller = desk_caller_id(bot.grant);
        let asked = ask_as(
            &mut bot.runtime,
            &caller,
            &["Merge", "Not yet"],
            Some(CHILD_PANE),
        );
        assert_eq!(asked.map(|value| value["thread"].clone()), Ok(json!(1)));
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(
            bot.asks(),
            [DeskThreadAskKind::Bot {
                line: QUESTION.into()
            }]
        );
        assert_eq!(bot.state(), DeskThreadState::Asking);
        let DeskItem::Ask {
            choices, session, ..
        } = the_ask(&bot.items())
        else {
            unreachable!()
        };
        assert_eq!(choices, ["Merge", "Not yet"]);
        assert!(session.is_some_and(|session| session.pane_id.ends_with(CHILD_PANE)));

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "Merge"})));
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the answer woke the bot: {sends:?}");
        let text = &sends[0].1;
        assert!(
            text.contains(&format!("\"{QUESTION}\""))
                && text.contains(CHILD_PANE)
                && text.ends_with("Merge"),
            "{text}"
        );
        assert!(bot.asks().is_empty(), "the bot line left with the answer");
        let DeskItem::Ask { answer, .. } = the_ask(&bot.items()) else {
            unreachable!()
        };
        assert_eq!(answer.map(|answer| answer.choice), Some(Some(0)));
    }

    /// B18: the thread holds one question, the one its agent needs now: a
    /// new one takes the place of one still waiting, whose card waits no
    /// more, and the answer then answers the new one.
    #[test]
    fn a_new_question_takes_the_place_of_one_still_waiting() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "go on"})));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        let caller = desk_caller_id(bot.grant);
        ask_as(&mut bot.runtime, &caller, &["Trust it"], None).unwrap();
        let node = bot.runtime.node.as_str().to_owned();
        bot.runtime
            .desk_thread_ask_command(&node, &caller, "Which greeting?", &[], Some(CHILD_PANE))
            .unwrap();
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(
            bot.asks(),
            [DeskThreadAskKind::Bot {
                line: "Which greeting?".into()
            }]
        );
        let cards: Vec<(String, bool)> = bot
            .items()
            .into_iter()
            .filter_map(|item| match item {
                DeskItem::Ask {
                    question, replaced, ..
                } => Some((question, replaced)),
                _ => None,
            })
            .collect();
        assert_eq!(
            cards,
            [(QUESTION.into(), true), ("Which greeting?".into(), false)]
        );

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "Hello"})));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(
            text.contains("\"Which greeting?\"") && text.ends_with("Hello"),
            "{text}"
        );
        let answered: Vec<bool> = bot
            .items()
            .into_iter()
            .filter_map(|item| match item {
                DeskItem::Ask { answer, .. } => Some(answer.is_some()),
                _ => None,
            })
            .collect();
        assert_eq!(
            answered,
            [false, true],
            "the replaced card stays unanswered"
        );
    }

    /// B46: words of the operator's own answer the card as a choice does.
    #[test]
    fn the_operators_own_words_answer_the_card_as_a_choice_does() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "merge when green"})
        ));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        ask_as(
            &mut bot.runtime,
            &desk_caller_id(bot.grant),
            &["Merge"],
            None,
        )
        .unwrap();
        ended(&mut bot.runtime, 0, tag);

        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Wait for Monday"})
        ));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(
            text.contains(QUESTION) && text.ends_with("Wait for Monday"),
            "{text}"
        );
        let DeskItem::Ask { answer, .. } = the_ask(&bot.items()) else {
            unreachable!()
        };
        let answer = answer.expect("answered");
        assert_eq!(
            (answer.choice, answer.text.as_str()),
            (None, "Wait for Monday")
        );
    }

    /// B18, D-34: only a Hide Bot thread's agent in its seat asks, and only
    /// about a session it started; a refused ask leaves nothing.
    #[test]
    fn only_a_bot_in_its_seat_asks_and_only_about_its_own_sessions() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert_eq!(
            ask_as(&mut bot.runtime, "w1:p9", &[], None),
            Err("desk_ask_not_bot".into())
        );
        assert_eq!(
            ask_as(&mut bot.runtime, &desk_caller_id(bot.grant + 99), &[], None),
            Err("desk_not_running".into())
        );
        assert_eq!(
            ask_as(
                &mut bot.runtime,
                &desk_caller_id(bot.grant),
                &[],
                Some("w1:p9")
            ),
            Err(crate::access::DESK_NOT_OWN_PANE.into())
        );
        assert!(bot.asks().is_empty());
        assert!(
            !bot.items()
                .iter()
                .any(|item| matches!(item, DeskItem::Ask { .. }))
        );
    }

    /// B18: the card and the bot line stay across a start until answered.
    #[test]
    fn a_waiting_question_stays_across_a_start_until_answered() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "deploy?"}})).unwrap();
        let tag = sent(&received).tag;
        let grant = opened(&mut runtime, AdapterId::CLAUDE);
        ask_as(&mut runtime, &desk_caller_id(grant), &["Deploy"], None).unwrap();
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        drop((runtime, received));

        let (mut runtime, received) = started(root.path());
        assert_eq!(rows(&runtime)[0]["state"], "asking");
        let asks = &runtime
            .snapshot
            .desk_threads
            .as_deref()
            .expect("threads")
            .asks;
        assert_eq!(
            asks.iter().map(|ask| ask.ask.clone()).collect::<Vec<_>>(),
            [DeskThreadAskKind::Bot {
                line: QUESTION.into()
            }]
        );
        call(
            &mut runtime,
            json!({"send": {"thread": 1, "text": "Deploy"}}),
        )
        .unwrap();
        assert!(sent(&received).text.contains(QUESTION));
        assert_ne!(rows(&runtime)[0]["state"], "asking");
    }
}
