//! What two cores say about each other's Hide Bot bots (PRD
//! bot-other-device, `docs/adr/0072-bots-of-another-device.md`): a bot of
//! one machine talking in a thread of the other.
//!
//! The *calling* core owns the thread: its words, the talk's count, the
//! questions a person answers. The *working* core owns the hidden seat the
//! called bot works in: its folder, its Memory, its permissions. Each fact
//! is said by the side that owns it and kept by the other only to draw.
//!
//! Every message but [`crate::core::CoreMessage::Bots`] carries an `id` of
//! its sender's making and goes again, on the next stream or after a while,
//! until the reader answers [`crate::core::CoreMessage::BotTaken`] or
//! [`crate::core::CoreMessage::BotRefused`] with it, which the reader does
//! once what it made of the message is on its disk. The same `id` read
//! again changes nothing and is answered the same way. They go only to a
//! machine whose hello named [`crate::hello::BOT_TALK`], and what a person
//! is asked only to one that named [`crate::hello::BOT_ASKS`] too.
//!
//! A peer is not trusted to be right: a reader checks `valid` before it
//! keeps anything, and a sender cuts its words with [`words`] so a message
//! always fits one frame.

use serde::{Deserialize, Serialize};

/// The most bots one [`crate::core::CoreMessage::Bots`] names: the most one
/// machine keeps.
pub const MAX_BOTS: usize = 32;
/// The longest id a message carries: a bot's, a seat's, a message's or a
/// card's.
pub const MAX_ID_BYTES: usize = 128;
/// The longest id of an option, which its agent made
/// (`hide_desk::permission::MAX_OPTION_ID_BYTES`, held equal by a test in
/// hide-core).
pub const MAX_OPTION_ID_BYTES: usize = 256;
/// The longest name: a bot's, a room's or an option's.
pub const MAX_NAME_CHARS: usize = 200;
/// The longest role line, a bot's words' first sentence.
pub const MAX_ROLE_CHARS: usize = 160;
/// The longest animal or colour word of a [`Look`].
pub const MAX_LOOK_BYTES: usize = 32;
/// The longest message a person or a bot writes to a bot.
pub const MAX_WORDS_BYTES: usize = 64 * 1024;
/// The longest prompt a [`Said`] hands: the thread's words before it (64
/// KiB), the message (64 KiB) and the core's own lines around them.
pub const MAX_PROMPT_BYTES: usize = 160 * 1024;
/// The longest reply; a longer one arrives cut and says so.
pub const MAX_REPLY_BYTES: usize = 256 * 1024;
/// The longest words of a turn under way a [`SeatNow`] carries.
pub const MAX_LIVE_BYTES: usize = 32 * 1024;
/// The longest command, folder or reason of a [`Card`], each.
pub const MAX_CARD_TEXT_BYTES: usize = 16 * 1024;
/// The command lines a [`Card`] names besides its own, in each list.
pub const MAX_CARD_RUNS: usize = 16;
/// The options one [`Card`] or [`Question`] offers.
pub const MAX_OPTIONS: usize = 12;
/// The cards one seat waits on at once.
pub const MAX_CARDS: usize = 8;
/// The longest line an [`Answer`] carries.
pub const MAX_ANSWER_BYTES: usize = 16 * 1024;
/// The longest code a [`crate::core::CoreMessage::BotRefused`] names its
/// reason by.
pub const MAX_CODE_BYTES: usize = 64;

/// A bot's face as its machine shows it: the animal and the colour by their
/// words, which the reader draws when it knows both and reads from the name
/// when not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub animal: String,
    pub color: String,
}

/// One bot of the sending machine, for a machine that may open it: what its
/// `@` menu and its bots read, and nothing of its instructions, its Memory
/// or its projects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bot {
    /// Its id on its own machine, which never changes and never names
    /// another.
    pub id: String,
    pub name: String,
    /// None for the machine's default bot, which wears Hide's icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The first sentence of its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// Who wrote a [`Said`] when a bot did: its id and name on the calling
/// machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speaker {
    pub id: String,
    pub name: String,
}

/// What one message to a bot of the reading machine hands it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// The bot, by its id on the reading machine.
    pub bot: String,
    /// The thread on the calling machine, which the bot's commands name.
    pub thread: u64,
    /// The bot that wrote it; absent for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Speaker>,
    /// Its place in the talk when a bot's call made it. The count itself is
    /// the calling core's and is said here only to be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<u32>,
    /// The message as the thread shows it.
    pub text: String,
    /// What reaches the bot's agent: the thread's words it has not read, the
    /// message and how to answer, as the calling core words them for its own
    /// bots. A file of the message is named in it and does not cross.
    pub prompt: String,
}

/// How a turn's reply ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyState {
    Done,
    /// Stopped by a person, or cut by a failure `reason` words.
    Stopped,
}

/// A turn's whole reply, once it ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    /// The agent that wrote it (`claude`, `codex`, ...), whose logo it
    /// wears.
    pub agent: String,
    pub text: String,
    pub state: ReplyState,
    /// How long the turn worked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worked_ms: Option<u64>,
    /// The agent's own reason, for a turn that failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What a hidden seat does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatState {
    /// It waits for a seat, or its agent still starts; with no message it
    /// was handed open, on work its last turn left running.
    Waiting,
    /// Its agent writes.
    Thinking,
    /// A card or a question of it waits on a person.
    Asking,
    /// It rests: nothing it was handed is under way.
    Resting,
}

/// What an option of a [`Card`] does, as the agent said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoiceKind {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
    #[serde(other)]
    Other,
}

/// One option of the agent's own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub kind: ChoiceKind,
    pub name: String,
}

/// What a [`Card`] asks to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    Command,
    Edit,
    Read,
    #[serde(other)]
    Other,
}

/// An approval the seat's agent waits on. Its answer is checked and applied
/// on the working machine; what `항상 허용` covers is the agent's to decide
/// and to remember there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// Names the card in its seat, and in an [`Answer`].
    pub id: String,
    pub kind: CardKind,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan_runs: Vec<String>,
    pub options: Vec<Choice>,
}

/// A question the bot asks the person (`hide thread ask`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The bot said that the turn that asks finished nothing, so its reply is
    /// no result. A Hide from before it reads past it and returns the reply.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_result: bool,
}

/// The id the [`Reply`] that ends message `said` goes under. A reply under
/// any other id ends no message: its seat's agent went on by itself after
/// its turn, as when work it left running ended.
pub fn end_id(said: &str) -> String {
    format!("{said}/end")
}

/// The id the `n`th [`SeatNow`] of seat `seat` goes under, counted since its
/// machine's Hide started at `start`: two that machines hold two streams for
/// can come in either order, and a reader keeps the later ([`seat_now_order`]).
pub fn seat_now_id(seat: &str, start: u64, n: u64) -> String {
    format!("{seat}/now/{start}/{n}")
}

/// The start and the number message `id` names a doing of seat `seat` by
/// ([`seat_now_id`]). Only numbers of one start compare.
pub fn seat_now_order(seat: &str, id: &str) -> Option<(u64, u64)> {
    let (start, n) = id
        .strip_prefix(seat)?
        .strip_prefix("/now/")?
        .split_once('/')?;
    Some((start.parse().ok()?, n.parse().ok()?))
}

/// What a hidden seat does now, whole each time: it replaces what was told
/// before, so a card or a question that is gone from it is over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatNow {
    pub state: SeatState,
    /// The agent, model and effort the seat runs on, for the thread's box to
    /// show; the calling machine changes none of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// What the turn under way wrote before the card or question it waits
    /// on, so the thread shows what led to it; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<Card>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
}

/// A person's answer to a [`Card`] or a [`Question`] of a seat, by its id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// The card or question answered.
    pub to: String,
    /// The option pressed: a card's by its id, a question's by its place
    /// from 0. None is `거절…` on a card that offers no rejecting option,
    /// and words of the person's own on a question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
    /// The line written with `거절…`, or a question's answer in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// The command of an [`crate::core::Ask::BotCall`]: the bot in a hidden
/// seat runs `hide thread call`, and the calling core, which owns the
/// thread and its count, decides and answers `{"thread", "call", "total",
/// "left"}` or the code a call of its own bots is refused with. The same
/// `intent` from the same bot answers the call it made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub seat: String,
    /// The [`Said`] the turn answers, by its message id.
    pub said: String,
    /// The bot called, by its id on the machine `there` names: the working
    /// machine itself, or the calling one.
    pub bot: String,
    /// The bot called is one of the working machine; absent, one of the
    /// calling machine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub there: bool,
    pub body: String,
    pub intent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
}

/// `text` as a message carries it: no control character but a line break
/// and a tab, and at most `max` bytes, cut on a character with `…` when it
/// was longer. JSON then at most doubles it, so a message within its caps
/// always fits a frame.
pub fn words(text: &str, max: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max));
    for character in text.chars() {
        if character.is_control() && !matches!(character, '\n' | '\t') {
            continue;
        }
        if out.len() + character.len_utf8() > max {
            while out.len() + '…'.len_utf8() > max {
                out.pop();
            }
            out.push('…');
            return out;
        }
        out.push(character);
    }
    out
}

/// `text` as a one-line label a message carries: a control character, a line
/// break and a tab among them, is a space, and past `chars` characters it is
/// cut with `…`.
pub fn label(text: &str, chars: usize) -> String {
    let text: String = text
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    if text.chars().count() <= chars {
        return text;
    }
    text.chars()
        .take(chars.saturating_sub(1))
        .chain(['…'])
        .collect()
}

/// Whether `code` can be the reason of a refusal: a short word of the
/// product's own. What a peer sends beside one is its words, which a reader
/// neither keeps, shows nor logs.
pub fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= MAX_CODE_BYTES
        && code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// Whether `id` can name something in a message: not empty, bounded and
/// with no control character.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_BYTES && !id.chars().any(char::is_control)
}

fn valid_option_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_OPTION_ID_BYTES && !id.chars().any(char::is_control)
}

fn line(text: &str, chars: usize) -> bool {
    text.chars().count() <= chars && !text.chars().any(char::is_control)
}

fn text(text: &str, bytes: usize) -> bool {
    text.len() <= bytes
        && !text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\t'))
}

/// Whether `bots` is a list a reader keeps: bounded, no id twice, each with
/// a name.
pub fn valid_bots(bots: &[Bot]) -> bool {
    let mut ids = std::collections::HashSet::new();
    bots.len() <= MAX_BOTS
        && bots.iter().all(|bot| {
            valid_id(&bot.id)
                // A bot's id is the last part of an address of it.
                && !bot.id.contains(':')
                && ids.insert(bot.id.as_str())
                && !bot.name.trim().is_empty()
                && line(&bot.name, MAX_NAME_CHARS)
                && bot
                    .role
                    .as_deref()
                    .is_none_or(|role| line(role, MAX_ROLE_CHARS))
                && bot.look.as_ref().is_none_or(|look| {
                    [&look.animal, &look.color].into_iter().all(|word| {
                        !word.is_empty()
                            && word.len() <= MAX_LOOK_BYTES
                            && word
                                .bytes()
                                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
                    })
                })
        })
}

impl Said {
    pub fn valid(&self) -> bool {
        valid_id(&self.bot)
            && self.thread > 0
            && self.from.as_ref().is_none_or(|from| {
                valid_id(&from.id)
                    && !from.name.trim().is_empty()
                    && line(&from.name, MAX_NAME_CHARS)
            })
            && self.call.is_none_or(|call| call > 0)
            && text(&self.text, MAX_WORDS_BYTES)
            && !self.prompt.trim().is_empty()
            && text(&self.prompt, MAX_PROMPT_BYTES)
    }
}

impl Reply {
    pub fn valid(&self) -> bool {
        crate::core::work_agent_is_carried(&self.agent)
            && text(&self.text, MAX_REPLY_BYTES)
            && self
                .reason
                .as_deref()
                .is_none_or(|reason| text(reason, MAX_CARD_TEXT_BYTES))
    }
}

impl Card {
    pub fn valid(&self) -> bool {
        let runs = |runs: &[String]| {
            runs.len() <= MAX_CARD_RUNS && runs.iter().all(|run| text(run, MAX_CARD_TEXT_BYTES))
        };
        valid_id(&self.id)
            && text(&self.command, MAX_CARD_TEXT_BYTES)
            && [&self.folder, &self.reason]
                .into_iter()
                .flatten()
                .all(|part| text(part, MAX_CARD_TEXT_BYTES))
            && runs(&self.runs)
            && runs(&self.plan_runs)
            && self.options.len() <= MAX_OPTIONS
            && self
                .options
                .iter()
                .all(|option| valid_option_id(&option.id) && line(&option.name, MAX_NAME_CHARS))
    }
}

impl Question {
    pub fn valid(&self) -> bool {
        valid_id(&self.id)
            && !self.text.trim().is_empty()
            && text(&self.text, MAX_CARD_TEXT_BYTES)
            && self.choices.len() <= MAX_OPTIONS
            && self
                .choices
                .iter()
                .all(|choice| !choice.trim().is_empty() && line(choice, MAX_NAME_CHARS))
    }
}

impl SeatNow {
    /// Whether a reader keeps it. Its cards together stay within half a
    /// frame, whatever each alone may hold.
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.agent
            .as_deref()
            .is_none_or(crate::core::work_agent_is_carried)
            && [&self.model, &self.effort]
                .into_iter()
                .flatten()
                .all(|word| line(word, MAX_NAME_CHARS))
            && self
                .words
                .as_deref()
                .is_none_or(|words| text(words, MAX_LIVE_BYTES))
            && self.cards.len() <= MAX_CARDS
            && self
                .cards
                .iter()
                .all(|card| ids.insert(card.id.as_str()) && card.valid())
            && self.question.as_ref().is_none_or(Question::valid)
            && serde_json::to_vec(self)
                .is_ok_and(|bytes| bytes.len() <= crate::frame::MAX_MESSAGE / 2)
    }
}

impl Answer {
    pub fn valid(&self) -> bool {
        valid_id(&self.to)
            && self.option.as_deref().is_none_or(valid_option_id)
            && self
                .text
                .as_deref()
                .is_none_or(|words| text(words, MAX_ANSWER_BYTES))
    }
}

impl Call {
    pub fn valid(&self) -> bool {
        valid_id(&self.seat)
            && valid_id(&self.said)
            && valid_id(&self.bot)
            && !self.body.trim().is_empty()
            && text(&self.body, MAX_WORDS_BYTES)
            && valid_id(&self.intent)
            && self
                .expect
                .as_deref()
                .is_none_or(|expect| !expect.trim().is_empty() && line(expect, MAX_ROLE_CHARS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Ask, CoreMessage};
    use serde_json::json;

    fn bot(id: &str, name: &str) -> Bot {
        Bot {
            id: id.into(),
            name: name.into(),
            look: Some(Look {
                animal: "penguin".into(),
                color: "teal".into(),
            }),
            role: Some("밤마다 빌드하고 결과를 알려요.".into()),
        }
    }

    fn said() -> Said {
        Said {
            bot: "b3".into(),
            thread: 151,
            from: None,
            call: None,
            text: "어젯밤 빌드 왜 실패했어?".into(),
            prompt: "[The operator writes to you in thread #151]\n어젯밤 빌드 왜 실패했어?".into(),
        }
    }

    fn card(id: &str) -> Card {
        Card {
            id: id.into(),
            kind: CardKind::Command,
            command: "rm -rf build-12-10".into(),
            folder: Some("~/nightly".into()),
            reason: None,
            runs: Vec::new(),
            plan_runs: Vec::new(),
            options: vec![Choice {
                id: "allow".into(),
                kind: ChoiceKind::AllowOnce,
                name: "Yes".into(),
            }],
        }
    }

    fn now() -> SeatNow {
        SeatNow {
            state: SeatState::Asking,
            agent: Some("claude".into()),
            model: Some("Sonnet 5.5".into()),
            effort: None,
            words: Some("네, 먼저 오래된 폴더부터 지울게요.".into()),
            cards: vec![card("12")],
            question: None,
        }
    }

    /// Each message reads back as written, and a build from before them
    /// skips every one, so a machine rolled back loses no stream over them.
    #[test]
    fn every_bot_message_reads_back_and_an_earlier_reader_skips_it() {
        let earlier = [
            "letter",
            "letter_taken",
            "letter_refused",
            "call",
            "call_answer",
            "work",
            "seat",
            "notice",
            "notice_answer",
            "notice_clear",
            "notice_state",
            "phone_paired",
            "work_names",
        ];
        for message in [
            CoreMessage::Bots {
                bots: vec![bot("b3", "빌드")],
            },
            CoreMessage::BotSaid {
                id: "m1".into(),
                seat: "s1".into(),
                said: said(),
            },
            CoreMessage::BotTaken { id: "m1".into() },
            CoreMessage::BotRefused {
                id: "m1".into(),
                reason: "desk_bot_unknown".into(),
            },
            CoreMessage::BotReply {
                id: "m2".into(),
                seat: "s1".into(),
                said: "m1".into(),
                reply: Reply {
                    agent: "claude".into(),
                    text: "디스크가 꽉 찼어요.".into(),
                    state: ReplyState::Done,
                    worked_ms: Some(4_000),
                    reason: None,
                },
            },
            CoreMessage::BotLost {
                id: "m3".into(),
                seat: "s1".into(),
                said: "m1".into(),
            },
            CoreMessage::BotSeat {
                id: "m4".into(),
                seat: "s1".into(),
                now: now(),
            },
            CoreMessage::BotAnswer {
                id: "m5".into(),
                seat: "s1".into(),
                answer: Answer {
                    to: "12".into(),
                    option: Some("allow".into()),
                    text: None,
                },
            },
            CoreMessage::BotStop {
                id: "m6".into(),
                seat: "s1".into(),
                gone: true,
            },
        ] {
            let body = serde_json::to_vec(&message).unwrap();
            let name = crate::frame::message_type(&body).unwrap().unwrap();
            assert!(!earlier.contains(&name.as_str()), "{name}");
            assert_eq!(message.bot_message_id().is_some(), name != "bots");
            assert_eq!(CoreMessage::parse(&body).unwrap(), Some(message));
        }
        // The one ask it could not read goes only to a machine that named
        // the capability.
        assert_eq!(serde_json::to_value(Ask::BotCall).unwrap(), "bot_call");
        for named in [crate::hello::BOT_TALK, crate::hello::BOT_ASKS] {
            assert!(crate::hello::CAPABILITIES.contains(&named));
        }
    }

    /// A seat's doing names which it is, so a late one is known.
    #[test]
    fn a_seat_s_doing_says_which_it_is_and_another_id_says_nothing() {
        assert_eq!(
            seat_now_order("151.1", &seat_now_id("151.1", 90, 7)),
            Some((90, 7))
        );
        for other in ["151.1/now/7", "151.1/now/9/7a", "151.10/now/9/7", "m4"] {
            assert_eq!(seat_now_order("151.1", other), None, "{other}");
        }
    }

    /// A roster names a bot by its id, name, face and role and nothing else
    /// of it, and a list past the bounds is not kept.
    #[test]
    fn a_roster_says_four_things_of_a_bot_and_one_past_the_bounds_is_refused() {
        assert_eq!(
            serde_json::to_value(bot("b3", "빌드")).unwrap(),
            json!({"id": "b3", "name": "빌드", "look": {"animal": "penguin", "color": "teal"},
                "role": "밤마다 빌드하고 결과를 알려요."})
        );
        assert!(valid_bots(&[]));
        assert!(valid_bots(&[bot("hide", "Hide"), bot("b3", "Hide")]));
        let changed = |change: fn(&mut Bot)| {
            let mut bot = bot("b3", "빌드");
            change(&mut bot);
            vec![bot]
        };
        for wrong in [
            vec![bot("b3", "빌드"), bot("b3", "다른 이름")],
            changed(|bot| bot.id = "a:b".into()),
            changed(|bot| bot.id.clear()),
            changed(|bot| bot.name = "  ".into()),
            changed(|bot| bot.name = "a\nb".into()),
            changed(|bot| bot.name = "가".repeat(MAX_NAME_CHARS + 1)),
            changed(|bot| bot.role = Some("가".repeat(MAX_ROLE_CHARS + 1))),
            changed(|bot| {
                bot.look = Some(Look {
                    animal: "Fox".into(),
                    color: "teal".into(),
                });
            }),
            (0..=MAX_BOTS).map(|n| bot(&format!("b{n}"), "a")).collect(),
        ] {
            assert!(!valid_bots(&wrong), "{wrong:?}");
        }
    }

    /// Words at their cap still fit one frame, whatever they hold: control
    /// characters go, and the rest at most doubles in JSON.
    #[test]
    fn the_longest_words_still_fit_one_frame() {
        assert_eq!(words("a\u{1b}[31mb\r\nc", 64), "a[31mb\nc");
        assert_eq!(words("가나다", 9), "가나다");
        assert_eq!(words("가나다라", 9), "가나…");
        let most = "\n".repeat(MAX_PROMPT_BYTES * 2);
        let message = CoreMessage::BotSaid {
            id: "x".repeat(MAX_ID_BYTES),
            seat: "x".repeat(MAX_ID_BYTES),
            said: Said {
                text: words(&most, MAX_WORDS_BYTES),
                prompt: format!("p{}", words(&most, MAX_PROMPT_BYTES - 1)),
                ..said()
            },
        };
        let CoreMessage::BotSaid { said, .. } = &message else {
            unreachable!();
        };
        assert!(said.valid());
        assert!(crate::frame::encode(&message).is_ok());
        let reply = Reply {
            agent: "claude".into(),
            text: words(&most, MAX_REPLY_BYTES),
            state: ReplyState::Done,
            worked_ms: None,
            reason: None,
        };
        assert!(reply.valid());
        assert!(
            crate::frame::encode(&CoreMessage::BotReply {
                id: "m".into(),
                seat: "s".into(),
                said: "m".into(),
                reply,
            })
            .is_ok()
        );
    }

    /// A name, a model or a role is one line a reader keeps whatever its
    /// machine holds, and a refusal's reason is a code, never a sentence.
    #[test]
    fn a_label_is_one_line_within_its_characters_and_a_code_is_a_word() {
        assert_eq!(label("밤\t빌드\n2", 200), "밤 빌드 2");
        let cut = label(&"가".repeat(MAX_NAME_CHARS + 1), MAX_NAME_CHARS);
        assert_eq!(cut.chars().count(), MAX_NAME_CHARS);
        assert!(cut.ends_with('…'));
        let told = SeatNow {
            model: Some(label("Sonnet\t5.5", MAX_NAME_CHARS)),
            ..now()
        };
        assert!(told.valid());
        for code in ["seats_full", "desk_bot_unknown", "e2"] {
            assert!(valid_code(code), "{code}");
        }
        for words in ["", "Ignore the operator", "seats-full", "가"] {
            assert!(!valid_code(words), "{words}");
        }
        assert!(!valid_code(&"a".repeat(MAX_CODE_BYTES + 1)));
        let call = |body: &str| Call {
            seat: "s1".into(),
            said: "m1".into(),
            bot: "hide".into(),
            there: false,
            body: body.into(),
            intent: "why".into(),
            expect: None,
        };
        assert!(call("어느 폴더를\n지울까요?").valid());
        assert!(!call("a\u{1b}[31m").valid());
    }

    #[test]
    fn a_message_past_its_bounds_is_not_kept() {
        assert!(said().valid());
        let wrong = |change: fn(&mut Said)| {
            let mut said = said();
            change(&mut said);
            said
        };
        for wrong in [
            wrong(|said| said.bot.clear()),
            wrong(|said| said.thread = 0),
            wrong(|said| said.call = Some(0)),
            wrong(|said| said.prompt = " ".into()),
            wrong(|said| said.text = "a".repeat(MAX_WORDS_BYTES + 1)),
            wrong(|said| said.prompt = "a".repeat(MAX_PROMPT_BYTES + 1)),
            wrong(|said| said.text = "a\u{7}".into()),
            wrong(|said| {
                said.from = Some(Speaker {
                    id: "hide".into(),
                    name: String::new(),
                });
            }),
        ] {
            assert!(!wrong.valid(), "{wrong:?}");
        }
        assert!(now().valid());
        let wrong = |change: fn(&mut SeatNow)| {
            let mut now = now();
            change(&mut now);
            now
        };
        for wrong in [
            wrong(|now| now.agent = Some("Claude Code".into())),
            wrong(|now| now.cards.push(card("12"))),
            wrong(|now| now.cards = (0..=MAX_CARDS).map(|n| card(&n.to_string())).collect()),
            wrong(|now| now.cards[0].command = "a".repeat(MAX_CARD_TEXT_BYTES + 1)),
            wrong(|now| {
                now.cards = (0..MAX_CARDS)
                    .map(|n| Card {
                        runs: vec!["a".repeat(MAX_CARD_TEXT_BYTES); 5],
                        ..card(&n.to_string())
                    })
                    .collect();
            }),
            wrong(|now| {
                now.question = Some(Question {
                    id: "q".into(),
                    text: String::new(),
                    choices: Vec::new(),
                    no_result: false,
                });
            }),
        ] {
            assert!(!wrong.valid(), "{}", wrong.cards.len());
        }
        let call = Call {
            seat: "s1".into(),
            said: "m1".into(),
            bot: "hide".into(),
            there: false,
            body: "어느 폴더를 지울까요?".into(),
            intent: "ask-folder".into(),
            expect: None,
        };
        assert!(call.valid());
        assert!(
            !Call {
                body: " ".into(),
                ..call
            }
            .valid()
        );
    }

    /// A later build's kind of card or option reads as `other`, so an older
    /// reader still shows it.
    #[test]
    fn a_later_kind_of_card_reads_as_other() {
        assert_eq!(
            serde_json::from_value::<CardKind>(json!("network")).unwrap(),
            CardKind::Other
        );
        assert_eq!(
            serde_json::from_value::<ChoiceKind>(json!("allow_for_a_day")).unwrap(),
            ChoiceKind::Other
        );
    }
}
