//! Bots talking in one thread (PRD bot-to-bot-talk 3, 4): the bots taking
//! part beside the room's own, and the talk, the counted chain of calls
//! that began from one person's message or one automation run.
//!
//! A thread holds [`THREAD_BOTS_MAX`] bots at most: its lead, which owns it
//! and whose seat is the line's own, the room's bot when it called from its
//! conversation, and its guests, each with a seat on a line of its own that
//! names this thread as its host ([`ThreadGuest`]). A bot wakes another only
//! by a call that names the other by id (`hide thread call`), never by
//! reading `@name` out of words, and every call has the lead at one end.
//! Each call costs one from the talk's count; nothing else counts: a
//! person's `@`, the lead's question to the person and a conclusion's return
//! are free. A talk always ends: the lead's calls that are out are one
//! [`Round`], it hears of them once when the last has ended, and its turn
//! that calls nobody is the conclusion; once the count is used up no call
//! goes until a person adds three more ([`ThreadTalk::more`]).

use serde::{Deserialize, Serialize};

/// The bots that take part in one thread at most, its lead among them
/// (mission-194, M1). One more is refused `desk_thread_bots_full` with
/// nothing placed; a bot that leaves gives its place up.
pub(crate) const THREAD_BOTS_MAX: usize = crate::model::DESK_THREAD_BOTS_MAX as usize;
/// The guests of one thread at most.
pub(crate) const GUESTS_MAX: usize = THREAD_BOTS_MAX - 1;
/// The most calls a bot's setting allows in one talk (PRD 7).
pub(crate) const TALK_LIMIT_MAX: u8 = 20;
/// A bot's setting when it set none (PRD 7).
pub(crate) const TALK_LIMIT_DEFAULT: u8 = 6;
/// What `3번 더` adds to a talk whose count ran out (PRD 3, 4).
pub(crate) const TALK_MORE: u32 = 3;
/// The calls a talk remembers by their intent, so a retry of the same one
/// answers the call it made and counts nothing ([`ThreadTalk::call`]): a
/// talk holds at most [`TALK_LIMIT_MAX`] calls and three more for each
/// `3번 더`, so past this the oldest is let go and logged
/// (`desk.talk_call_dropped`).
pub(crate) const TALK_CALLS_KEPT: usize = 64;
/// The characters of a talk's `받으면 끝` line.
pub(crate) const TALK_EXPECT_CHARS: usize = 120;
/// The characters of a bot's role line, its words' first sentence, as the
/// other bots' seats and the `@` menu read it (PRD 4, 역할과 봇 목록).
pub(crate) const ROLE_CHARS: usize = 80;

/// A bot of a thread that a person's `@` or its lead's call brought in (PRD
/// 3, 7): its seat is line `line`, a line of its own bot's folder, Memory and
/// agent that names this thread as its host (`ThreadLine::host`), so it
/// opens, waits for a seat and closes as every other seat does (ADR 0068).
/// An older Hide reads past it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadGuest {
    /// The guest bot, by id.
    pub bot: String,
    /// The line its seat runs on.
    pub line: u64,
    /// The newest item of this thread it was handed: its next call carries
    /// the items after it.
    #[serde(default)]
    pub read: u64,
    /// The items of this thread to hand it, oldest first: a call to it or
    /// a person's `@` of it, each handed with what came before it once both
    /// threads' words are in memory (`Runtime::desk_talk_hand_owed`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owed: Vec<u64>,
}

impl ThreadGuest {
    /// The line of this machine its seat runs on; none for a bot of another
    /// device, whose seat is there.
    pub(crate) fn seat_line(&self) -> Option<u64> {
        (self.line != super::away::ELSEWHERE).then_some(self.line)
    }
}

/// Where a talk began (PRD 3, 용어 `체인`): a person's message, the room's
/// one for a talk the room's bot opened from it, or an automation's run.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub(crate) enum TalkStart {
    /// Item `item` of thread `thread`.
    Message { thread: u64, item: u64 },
    /// The run of an automation by its key in its thread
    /// (`automation-<id>-at<due>`, ADR 0070).
    Run { key: String },
}

/// One call of a talk, kept by its intent.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct TalkCall {
    /// The calling bot's retry key.
    pub intent: String,
    /// The calling bot.
    pub from: String,
    /// The bot it woke.
    pub to: String,
    /// Its place in the talk, from 1.
    pub n: u32,
    /// The message it placed, once placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
}

/// A call refused because the count ran out, kept so `3번 더` sends it as
/// it was asked (PRD 4, 횟수 다 씀).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct HeldCall {
    pub from: String,
    pub to: String,
    pub intent: String,
    /// Its message, placed in the thread where the count stopped it.
    pub item: u64,
}

/// How a call of the lead's ended.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub(crate) enum CallEnd {
    /// The bot's turn on it is over, its last word item `item` of the
    /// thread: its reply, or its own call back to the lead.
    Said { item: u64 },
    /// No answer comes, and why, as a refusal's code.
    Nothing { why: String },
}

/// One call of a [`Round`].
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoundCall {
    /// The bot it woke.
    pub to: String,
    /// Its place in its talk.
    pub n: u32,
    /// The message it placed in the thread.
    pub item: u64,
    /// How it ended; none while it is out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<CallEnd>,
    /// Since when its bot could not go on with it: its device is away, or
    /// its agent is held (`Runtime::desk_talk_stuck`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck_ms: Option<u64>,
}

/// The calls a thread's lead has out (mission-194, M3): the one state that
/// says whether its talk waits for a bot. Each ends once, and when the last
/// has, the lead is told of them all in one message
/// (`Runtime::desk_talk_tell`). A call it makes after that begins the next
/// round. At most as many as the count lets it make.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Round {
    pub calls: Vec<RoundCall>,
    /// The item the lead was told under, the newest of the calls and their
    /// ends; none until it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<u64>,
}

impl Round {
    /// Whether a call of it is still out.
    pub(crate) fn waits(&self) -> bool {
        self.calls.iter().any(|call| call.end.is_none())
    }

    /// The item to tell it under, once every call ended and it was not told.
    pub(crate) fn to_tell(&self) -> Option<u64> {
        if self.told.is_some() || self.waits() {
            return None;
        }
        self.calls
            .iter()
            .map(|call| match call.end {
                Some(CallEnd::Said { item }) => item.max(call.item),
                _ => call.item,
            })
            .max()
    }
}

/// A thread's talk (PRD 4, 체인과 횟수), kept on its line so a restart or
/// an update keeps its count. A person's new message in the thread starts
/// a new one in its place, which the lead's calls still out go on in
/// ([`ThreadTalk::anew`]).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadTalk {
    pub start: TalkStart,
    /// The bot that made its first call: it takes the last turn when the
    /// count runs out, which can only ask the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter: Option<String>,
    /// The calls it may hold: the room bot's setting when it started, and
    /// [`TALK_MORE`] for each `3번 더`. Zero is the setting that turns
    /// calls off in that room.
    pub total: u32,
    /// The calls it made.
    #[serde(default)]
    pub used: u32,
    /// What ends it, as its first call said (`받으면 끝`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
    /// Its newest calls, at most [`TALK_CALLS_KEPT`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<TalkCall>,
    /// The call refused when the count ran out, which `3번 더` sends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<HeldCall>,
    /// The starter was handed its last turn, once a talk, until that turn
    /// ends: a `3번 더` pressed while it still runs leaves it set, so its
    /// end is never read as the talk's conclusion.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_turn: bool,
    /// The item the latest `3번 더` sent: the held call, or, with none
    /// held, the press itself, handed to the bot that asked. From then on
    /// a bot it wakes is told calls are open again (PRD 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more_at: Option<u64>,
    /// The reply that ended it, a turn of the talk that called nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
    /// Calls to the room's bot that called from its conversation, by their
    /// items here, oldest first, until each reaches that conversation as a
    /// call receipt (`Runtime::desk_talk_hand_rooms`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub for_room: Vec<u64>,
    /// The lead's calls that are out, or that it was told of and has not
    /// answered yet. An older Hide reads past it, and ends the talk at the
    /// first reply that calls nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<Round>,
    /// The bots the person named with `@` in the message it began at, for
    /// the lead to hand the work to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<String>,
    /// The person's earlier messages in the thread that its conclusion
    /// answers as well: those whose calls were still out as it began.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<u64>,
}

/// What a call did to its talk.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Called {
    /// It is the talk's call `n`, counted now.
    New(u32),
    /// The same caller's same intent was counted before: this is that call,
    /// counted once.
    Again(TalkCall),
}

/// Why a talk refused a call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TalkRefused {
    /// The room's bot set its count to zero: bots do not call bots there.
    Off,
    /// Its count is used up: only the starter's last turn, which can only
    /// ask the person, is left.
    UsedUp,
}

impl TalkRefused {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Off => "desk_talk_off",
            Self::UsedUp => "desk_talk_used_up",
        }
    }
}

impl ThreadTalk {
    /// A talk that starts at `start` with `total` calls.
    pub(crate) fn new(start: TalkStart, total: u32) -> Self {
        Self {
            start,
            starter: None,
            total,
            used: 0,
            expect: None,
            calls: Vec::new(),
            held: None,
            last_turn: false,
            more_at: None,
            ended: None,
            for_room: Vec::new(),
            round: None,
            named: Vec::new(),
            asked: Vec::new(),
        }
    }

    /// The talk that begins at `start` in the place of `old` in thread
    /// `here`. What the room is owed of the old one reaches it all the same,
    /// and with `goes_on` so does its round: the calls still out count in
    /// the new one, whose conclusion answers the old one's message too.
    pub(crate) fn anew(
        old: Option<Self>,
        goes_on: bool,
        here: u64,
        start: TalkStart,
        total: u32,
    ) -> Self {
        let mut talk = Self::new(start, total);
        let Some(old) = old else {
            return talk;
        };
        talk.for_room = old.for_room;
        let Some(round) = old.round.filter(|_| goes_on) else {
            return talk;
        };
        talk.asked = old.asked;
        if let TalkStart::Message { thread, item } = old.start
            && thread == here
        {
            talk.asked.push(item);
        }
        let of_round = |call: &TalkCall| round.calls.iter().any(|one| Some(one.item) == call.item);
        talk.calls = old.calls.into_iter().filter(of_round).collect();
        talk.used = u32::try_from(round.calls.len()).unwrap_or(u32::MAX);
        talk.starter = old.starter;
        talk.round = Some(round);
        talk
    }

    /// The lead's call `n` to bot `to`, placed as `item`, is out: of the
    /// round under way, or the first of the next once the lead was told.
    pub(crate) fn goes_out(&mut self, to: &str, n: u32, item: u64) {
        let mut round = match self.round.take() {
            Some(round) if round.told.is_none() => round,
            _ => Round::default(),
        };
        // One that goes to its bot again is still that one call.
        round.calls.retain(|call| call.item != item);
        // The talk is not over while its lead waits.
        self.ended = None;
        self.round.insert(round).calls.push(RoundCall {
            to: to.to_owned(),
            n,
            item,
            end: None,
            stuck_ms: None,
        });
    }

    /// Whether a call of the lead's is still out.
    pub(crate) fn waits(&self) -> bool {
        self.round.as_ref().is_some_and(Round::waits)
    }

    /// Whether the lead was told of its round under item `item`.
    pub(crate) fn told(&self, item: u64) -> bool {
        self.round
            .as_ref()
            .is_some_and(|round| round.told == Some(item))
    }

    /// Whether bots called each other in it and nothing ended it yet: a
    /// reply that comes meanwhile is no result of the thread's.
    pub(crate) fn open(&self) -> bool {
        self.round.is_some() || self.used > 0 && self.ended.is_none()
    }

    /// The calls it has left.
    pub(crate) fn left(&self) -> u32 {
        self.total.saturating_sub(self.used)
    }

    /// Whether its count is used up while calls were on.
    pub(crate) fn out(&self) -> bool {
        self.total > 0 && self.used >= self.total
    }

    /// The call `from` made with `intent`, if this talk counted it.
    pub(crate) fn counted(&self, from: &str, intent: &str) -> Option<&TalkCall> {
        self.calls
            .iter()
            .find(|call| call.from == from && call.intent == intent)
    }

    /// Bot `from` calls bot `to` with `intent`: a call this talk already
    /// counted answers as it was, else it is counted while the count has one
    /// left, the first call naming its starter. The one place a call counts.
    pub(crate) fn call(
        &mut self,
        from: &str,
        to: &str,
        intent: &str,
    ) -> Result<Called, TalkRefused> {
        if let Some(call) = self.counted(from, intent) {
            return Ok(Called::Again(call.clone()));
        }
        if self.total == 0 {
            return Err(TalkRefused::Off);
        }
        if self.used >= self.total {
            return Err(TalkRefused::UsedUp);
        }
        self.used += 1;
        self.starter.get_or_insert_with(|| from.to_owned());
        if self.calls.len() >= TALK_CALLS_KEPT {
            let dropped = self.calls.remove(0);
            crate::diagnostic!(serde_json::json!({
                "component": "desk",
                "kind": "desk.talk_call_dropped",
                "call": dropped.n,
                "kept": TALK_CALLS_KEPT,
            }));
        }
        self.calls.push(TalkCall {
            intent: intent.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            n: self.used,
            item: None,
        });
        Ok(Called::New(self.used))
    }

    /// Call `intent` of `from` placed its message as `item`.
    pub(crate) fn placed(&mut self, from: &str, intent: &str, item: u64) {
        if let Some(call) = self
            .calls
            .iter_mut()
            .find(|call| call.from == from && call.intent == intent)
        {
            call.item = Some(item);
        }
    }

    /// The call placed as message `item` never reached its bot: its count
    /// goes back.
    pub(crate) fn give_back_item(&mut self, item: u64) {
        let call = self.calls.iter().find(|call| call.item == Some(item));
        if let Some(TalkCall { from, intent, .. }) = call.cloned() {
            self.give_back(&from, &intent);
        }
    }

    /// Call `intent` of `from` never reached its bot (no seat came in
    /// time): its count goes back, and a retry is a new call.
    pub(crate) fn give_back(&mut self, from: &str, intent: &str) -> bool {
        let Some(at) = self
            .calls
            .iter()
            .position(|call| call.from == from && call.intent == intent)
        else {
            return false;
        };
        self.calls.remove(at);
        self.used = self.used.saturating_sub(1);
        true
    }

    /// `3번 더`: three more calls, and the call held when the count ran
    /// out, to send now. Nothing for a talk whose count is not used up.
    pub(crate) fn more(&mut self) -> Option<Option<HeldCall>> {
        if !self.out() {
            return None;
        }
        self.total = self.total.saturating_add(TALK_MORE);
        Some(self.held.take())
    }
}

/// The first sentence of a bot's words, its role as another bot and the
/// `@` menu read it (PRD 3, `@` 메뉴): up to the first sentence end or line
/// end, on one line, at most `chars` characters with `…` when cut; none for
/// words with nothing in them.
pub(crate) fn role_line(words: &str, chars: usize) -> Option<String> {
    let line = words.lines().map(str::trim).find(|line| !line.is_empty())?;
    let mut end = line.len();
    for (at, character) in line.char_indices() {
        if matches!(character, '.' | '!' | '?' | '。' | '！' | '？') {
            let next = at + character.len_utf8();
            if line[next..].starts_with(char::is_whitespace) || next == line.len() {
                end = next;
                break;
            }
        }
    }
    let sentence: String = line[..end]
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    if sentence.chars().count() <= chars {
        return Some(sentence);
    }
    let mut cut: String = sentence.chars().take(chars.saturating_sub(1)).collect();
    cut.push('…');
    Some(cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(total: u32) -> ThreadTalk {
        ThreadTalk::new(TalkStart::Message { thread: 7, item: 3 }, total)
    }

    #[test]
    fn past_its_cap_a_talk_lets_its_oldest_call_go_and_counts_a_retry_of_it_anew() {
        let mut talk = ThreadTalk::new(TalkStart::Run { key: "run".into() }, 0);
        talk.total = u32::try_from(TALK_CALLS_KEPT).unwrap() + 2;
        for n in 0..=TALK_CALLS_KEPT {
            assert!(matches!(
                talk.call("a", "b", &format!("i{n}")),
                Ok(Called::New(_))
            ));
        }
        assert_eq!(talk.calls.len(), TALK_CALLS_KEPT);
        assert!(talk.counted("a", "i0").is_none());
        assert!(talk.counted("a", &format!("i{TALK_CALLS_KEPT}")).is_some());
        assert!(matches!(talk.call("a", "b", "i0"), Ok(Called::New(n)) if n == talk.total));
    }

    #[test]
    fn each_call_counts_once_and_the_same_intent_answers_the_first_call() {
        let mut talk = talk(6);
        assert_eq!(talk.call("hide", "b2", "a"), Ok(Called::New(1)));
        talk.placed("hide", "a", 41);
        assert_eq!(talk.call("b2", "hide", "b"), Ok(Called::New(2)));
        let Ok(Called::Again(again)) = talk.call("hide", "b2", "a") else {
            panic!("a retry is the first call");
        };
        assert_eq!((again.n, again.item), (1, Some(41)));
        assert_eq!((talk.used, talk.left()), (2, 4));
        assert_eq!(talk.starter.as_deref(), Some("hide"));
        // Another bot's same key is its own call.
        assert_eq!(talk.call("b2", "hide", "a"), Ok(Called::New(3)));
    }

    #[test]
    fn a_used_up_count_refuses_until_three_more_and_zero_is_off() {
        let mut talk = talk(1);
        assert_eq!(talk.call("hide", "b2", "a"), Ok(Called::New(1)));
        assert_eq!(talk.call("b2", "hide", "b"), Err(TalkRefused::UsedUp));
        assert!(talk.out());
        talk.held = Some(HeldCall {
            from: "b2".into(),
            to: "hide".into(),
            intent: "b".into(),
            item: 9,
        });
        let held = talk.more().expect("a talk that ran out takes three more");
        assert_eq!(held.map(|held| held.intent), Some("b".into()));
        assert_eq!((talk.total, talk.left()), (4, 3));
        assert_eq!(talk.more(), None);
        let mut off = self::talk(0);
        assert_eq!(off.call("hide", "b2", "a"), Err(TalkRefused::Off));
        assert!(!off.out());
        assert_eq!(off.more(), None);
    }

    #[test]
    fn a_call_given_back_frees_its_count_and_a_retry_counts_anew() {
        let mut talk = talk(2);
        assert_eq!(talk.call("hide", "b2", "a"), Ok(Called::New(1)));
        assert!(talk.give_back("hide", "a"));
        assert_eq!(talk.used, 0);
        assert_eq!(talk.call("hide", "b2", "a"), Ok(Called::New(1)));
    }

    #[test]
    fn a_talk_keeps_its_count_and_calls_across_its_file() {
        let mut talk = talk(6);
        talk.expect = Some("공지 문구 한 줄".into());
        talk.call("hide", "b2", "a").unwrap();
        talk.placed("hide", "a", 41);
        let read: ThreadTalk =
            serde_json::from_str(&serde_json::to_string(&talk).unwrap()).unwrap();
        assert_eq!(read, talk);
        let mut read = read;
        assert!(matches!(read.call("hide", "b2", "a"), Ok(Called::Again(_))));
        assert_eq!(read.used, 1);
        let run: ThreadTalk = serde_json::from_value(serde_json::json!({
            "start": {"by": "run", "key": "automation-a1-at9"},
            "total": 6,
        }))
        .unwrap();
        assert_eq!(
            run.start,
            TalkStart::Run {
                key: "automation-a1-at9".into()
            }
        );
        assert_eq!(run.used, 0);
    }

    #[test]
    fn a_role_is_the_words_first_sentence_on_one_line_cut_at_its_cap() {
        assert_eq!(
            role_line("공지와 출시 문구를 맡아요. 톤은 짧게.\n둘째 줄", 80).as_deref(),
            Some("공지와 출시 문구를 맡아요.")
        );
        assert_eq!(
            role_line("\n  Writes notes", 80).as_deref(),
            Some("Writes notes")
        );
        assert_eq!(
            role_line("v1.6 release notes. More", 80).as_deref(),
            Some("v1.6 release notes.")
        );
        assert_eq!(role_line("가나다라마바사", 4).as_deref(), Some("가나다…"));
        assert_eq!(role_line("  \n ", 80), None);
    }
}
