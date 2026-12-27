//! The letter ledger under commands in an order nobody chose: sends, hooks,
//! bells, receipts, agents ending and handing over, clocks jumping, restarts
//! and saves that fail or are left in doubt, from fixed seeds, each step
//! checked against what every letter is owed.
//!
//! A step is what the store does with one request (`super::run`): its upkeep,
//! the command, one save to a real store file, and a read of that file again
//! when the save is in doubt. A seed that breaks a rule prints its steps; the
//! order it found becomes a named test of its own at the end of this file.

use std::collections::BTreeSet;

use super::tests::upkeep;
use super::*;
use crate::coordination::room::Held;
use crate::coordination::room::tests::agent;
use crate::coordination::{AgentRecord, PaneGone, Succession};
use crate::delivery::doorbell::bell_target;
use crate::delivery::ledger::{BELL_ROUND_MS, BELLS, Letter, State};
use crate::delivery::typed::SendRoute;
use crate::delivery::{ANSWER_WAIT_MS, RETENTION_MS, prompt_digest};
use crate::model::InterfaceLanguage::English;
use hide_node_link::panes::PullPoint;

const SEEDS: u64 = 32;
const STEPS: usize = 150;
/// One agent of each way a kind takes its letters: a bell and a hook that
/// hands them over, a bell whose line names `hide inbox`, a bell and a tool
/// event, any prompt of its own, and `hide inbox` alone.
const KINDS: [&str; 5] = ["claude", "codex", "grok", "pi", "cursor"];
const MINUTE: u64 = 60_000;

/// SplitMix64: the same numbers from the same seed on every system.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, of: &'a [T]) -> Option<&'a T> {
        (!of.is_empty()).then(|| &of[self.below(of.len())])
    }
}

struct World {
    random: Random,
    now: u64,
    path: PathBuf,
    /// None only while the file is read again.
    file: Option<LedgerStore>,
    /// What the file holds and the core shows.
    kept: Ledger,
    upkeep: Upkeep,
    /// The number the next agent takes, which names it, its pane's terminal
    /// and its session.
    agents: u64,
    /// The letters a hook handed each agent, by its session, that it has not
    /// confirmed.
    handed: BTreeMap<String, Vec<String>>,
    /// The digest of the prompt that opened each session's turn.
    prompted: BTreeMap<String, String>,
    /// The letters whose receipt was saved.
    taken: BTreeSet<String>,
    /// Every save goes through: the run is over and only settles.
    calm: bool,
    seed: u64,
    steps: Vec<String>,
    _root: tempfile::TempDir,
}

impl Drop for World {
    #[allow(clippy::disallowed_macros)] // a failing test's own words, in its output
    fn drop(&mut self) {
        if thread::panicking() {
            eprintln!("seed {}, the steps to here:", self.seed);
            for step in &self.steps {
                eprintln!("  {step}");
            }
        }
    }
}

impl World {
    fn new(seed: u64) -> Self {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        hide_platform::fs::private::create_dir_all(&state).unwrap();
        let path = hide_kit::layout::delivery_store(&state);
        let (mut file, empty, _) = LedgerStore::open(&path).unwrap();
        let mut kept = empty.clone();
        for (index, kind) in KINDS.iter().enumerate() {
            kept.agents
                .push(running(index as u64 + 1, index as u64 + 1, kind));
        }
        // The first agent answers for the others.
        for child in &mut kept.agents[1..] {
            child.parent = Some("agent-1".into());
        }
        kept.next_id = KINDS.len() as u64 + 1;
        file.write(&empty, &kept).unwrap();
        Self {
            random: Random(seed),
            now: 1_800_000_000_000,
            path,
            file: Some(file),
            kept,
            upkeep: upkeep(),
            agents: KINDS.len() as u64,
            handed: BTreeMap::new(),
            prompted: BTreeMap::new(),
            taken: BTreeSet::new(),
            calm: false,
            seed,
            steps: Vec::new(),
            _root: root,
        }
    }

    fn live(&self) -> Vec<AgentRecord> {
        self.kept
            .agents
            .iter()
            .filter(|record| !record.ended)
            .cloned()
            .collect()
    }

    fn any_live(&mut self) -> AgentRecord {
        let live = self.live();
        self.random.pick(&live).unwrap().clone()
    }

    fn letters(&self, of: impl Fn(&Letter) -> bool) -> Vec<Letter> {
        let kept = self.kept.letters.iter();
        kept.filter(|letter| of(letter)).cloned().collect()
    }

    /// One request to the store: `change` after the upkeep, saved or not.
    /// Answers what its caller hears.
    fn step(
        &mut self,
        what: String,
        change: impl Fn(&mut Ledger, u64) -> Result<Value, String>,
    ) -> Result<Value, String> {
        let now = self.now;
        let before = self.kept.clone();
        let mut candidate = before.clone();
        self.upkeep.apply(&mut candidate, now, &Held::default());
        let upkept = candidate.clone();
        let answer = change(&mut candidate, now);
        if answer.is_err() {
            candidate = upkept;
        }
        let save = if self.calm { 0 } else { self.random.below(100) };
        let (landed, doubt) = match save {
            0..80 => (true, false),
            80..87 => (false, false),
            87..94 => (true, true),
            _ => (false, true),
        };
        let says = match &answer {
            Ok(value) => value["id"].as_str().unwrap_or("ok").to_owned(),
            Err(code) => code.clone(),
        };
        self.steps.push(format!(
            "{now} {what} -> {says}{}{}",
            if landed { "" } else { ", not saved" },
            if doubt { ", in doubt" } else { "" }
        ));
        if landed {
            let file = self.file.as_mut().unwrap();
            file.write(&before, &candidate).unwrap();
            self.kept = candidate;
        }
        if doubt {
            self.read_again();
        }
        self.check(&before);
        if landed && !doubt {
            answer
        } else {
            Err("ledger_unavailable".into())
        }
    }

    /// The file opened anew, by a restart or after a save in doubt: it holds
    /// exactly what was kept.
    fn read_again(&mut self) {
        self.file = None;
        let (file, held, _) = LedgerStore::open(&self.path).unwrap();
        // Record by record first, so a failure names the one that differs.
        for (held, kept) in held.letters.iter().zip(&self.kept.letters) {
            assert_eq!(held, kept, "the file holds another letter");
        }
        for (held, kept) in held.agents.iter().zip(&self.kept.agents) {
            assert_eq!(held, kept, "the file holds another agent");
        }
        assert_eq!(held, self.kept, "the file holds another ledger");
        self.file = Some(file);
    }

    /// [`Self::step`] of a command its caller may send again when it hears a
    /// failure or nothing: the second time changes nothing, and is answered
    /// as the first was.
    fn ask(
        &mut self,
        what: String,
        change: impl Fn(&mut Ledger, u64) -> Result<Value, String>,
    ) -> Result<Value, String> {
        let mut answer = self.step(what.clone(), &change);
        while answer
            .as_ref()
            .is_err_and(|code| code == "ledger_unavailable")
        {
            answer = self.step(format!("again: {what}"), &change);
        }
        if let Ok(first) = &answer {
            let mut again = self.kept.clone();
            let second = change(&mut again, self.now);
            let id = |answer: &Value| answer["id"].clone();
            assert_eq!(second.as_ref().map(id), Ok(id(first)), "{what} asked again");
            assert_eq!(again, self.kept, "{what} asked again");
        }
        answer
    }

    fn command(
        &mut self,
        actor: &Actor,
        target: Option<&Actor>,
        command: Command,
    ) -> Result<Value, String> {
        let words = match &command {
            Command::Send {
                intent, body, kind, ..
            } => format!("send {kind} {intent} {body:?}"),
            Command::Reply { id, body, .. } => format!("reply {id} {body:?}"),
            other => format!("{other:?}"),
        };
        let to = target.map_or(String::new(), |target| format!(" to {}", target.name));
        self.ask(format!("{}: {words}{to}", actor.name), |ledger, now| {
            run_command(ledger, actor, target, &command, now)
        })
    }

    fn effect(&mut self, what: String, effect: Effect) -> Result<Value, String> {
        let request = Request {
            effect,
            reply: mpsc::sync_channel(1).0,
        };
        self.step(what, |ledger, now| {
            apply(ledger, &request, now, &Held::default()).map(|(value, _)| value)
        })
    }

    fn send(&mut self) {
        let (from, to) = (self.any_live(), self.any_live());
        let word = |random: &mut Random, of: &[&str]| of[random.below(of.len())].to_owned();
        let command = Command::Send {
            target: to.id.clone(),
            intent: word(&mut self.random, &["plan", "done"]),
            body: word(&mut self.random, &["first", "second"]),
            kind: word(
                &mut self.random,
                &["request", "block", "report", "progress"],
            ),
            now: self.random.chance(20),
            force: false,
        };
        let _ = self.command(&from.actor, Some(&to.actor), command);
    }

    /// The agent `actor` does something with a letter it was sent, or that
    /// it sent: also with one that ended, as a late command does.
    fn answer(&mut self) {
        let actor = self.any_live().actor;
        let received = self.letters(|letter| letter.recipient.same_identity(&actor));
        let sent = self.letters(|letter| letter.sender.same_identity(&actor));
        let id = |letter: Option<&Letter>| letter.map(|letter| letter.id.clone());
        let received = id(self.random.pick(&received));
        let sent = id(self.random.pick(&sent));
        let (command, taking) = match (self.random.below(6), received, sent) {
            (0..3, Some(id), _) => {
                let body = ["yes", "no"][self.random.below(2)].to_owned();
                let command = Command::Reply {
                    id,
                    intent: "answer".into(),
                    body,
                    now: false,
                };
                (command, None)
            }
            (3, Some(id), _) => (Command::Ack { id: id.clone() }, Some(id)),
            (4, _, Some(id)) => (Command::Cancel { id }, None),
            (5, _, Some(id)) => (Command::Ack { id }, None),
            _ => return,
        };
        if self.command(&actor, None, command).is_ok() {
            // An acknowledgement of a letter that ended another way is
            // answered with the letter as it stands.
            let receipt = |id: &String| {
                self.kept
                    .letters
                    .iter()
                    .any(|letter| letter.id == *id && letter.intake_confirmed())
            };
            self.taken.extend(taking.filter(receipt));
        }
    }

    /// The doorbell rings for a letter that waits, and its result reaches the
    /// store or is lost.
    fn ring(&mut self) {
        let due = self.letters(|letter| {
            letter.state == State::Pending
                && self.kept.rings(letter, |_| false)
                && bell_target(&letter.recipient.kind)
                && !letter.bell_in_flight()
                && letter.attempts() < BELLS
        });
        let Some(letter) = self.random.pick(&due).cloned() else {
            return;
        };
        if self.bell(&letter).is_ok() && self.random.chance(85) {
            self.bell_result(&letter);
        }
    }

    fn bell(&mut self, letter: &Letter) -> Result<Value, String> {
        let id = letter.id.clone();
        self.step(format!("bell for {id}"), move |ledger, _| {
            let mut letters = ledger.letters.iter_mut();
            let letter = letters.find(|letter| letter.id == id).unwrap();
            let line = format!("Hide letter {id}");
            Ok(json!({"attempt": letter.reserve_bell(line)?}))
        })
    }

    fn bell_result(&mut self, letter: &Letter) {
        let rang = match self.random.below(4) {
            0 => Rang::Failed {
                code: "engine_refused",
                maybe_typed: false,
            },
            1 => Rang::Failed {
                code: "engine_call_failed",
                maybe_typed: true,
            },
            _ => Rang::Sent(SendRoute::Typed),
        };
        self.bell_ended(letter, rang);
    }

    fn bell_ended(&mut self, letter: &Letter, rang: Rang) {
        let _ = self.effect(
            format!("bell for {} ended: {rang:?}", letter.id),
            Effect::Bell {
                id: letter.id.clone(),
                recipient: letter.recipient.clone(),
                rang,
            },
        );
    }

    /// The agent's next turn: its prompt hook asks, with the bell's line when
    /// one was typed for it or with the operator's own words.
    fn prompt(&mut self, record: &AgentRecord, operator: bool) {
        let line = self
            .letters(|letter| {
                letter.recipient.same_identity(&record.actor) && letter.state == State::Pending
            })
            .iter()
            .rev()
            .find_map(|letter| letter.bell_line.clone())
            .filter(|_| !operator)
            .unwrap_or_else(|| "What is next?".into());
        let command = Command::Pull {
            prompt_digest: Some(prompt_digest(&line)),
            session: Some(record.session.clone()),
            point: PullPoint::Prompt,
            bundle: true,
        };
        self.prompted
            .insert(record.session.clone(), prompt_digest(&line));
        let actor = &record.actor;
        let what = format!("{}: prompt {line:?}", actor.name);
        let pulled = self.step(what, |ledger, now| {
            run_command(ledger, actor, None, &command, now)
        });
        self.hand(record, pulled);
    }

    /// The agent's tool event or turn end asks, naming the turn's prompt, whose
    /// own hook may have brought nothing.
    fn gap(&mut self, record: &AgentRecord, point: PullPoint) {
        let actor = &record.actor;
        let prompt = self.prompted.get(&record.session).cloned();
        let since = self.now - MINUTE * self.random.below(12) as u64;
        let what = format!("{}: {point:?} hook", actor.name);
        let pulled = self.step(what, |ledger, now| {
            runs(ledger, actor)?;
            let intake = mailbox::gap_pull(
                ledger,
                actor,
                point,
                prompt.as_deref(),
                Some(since),
                false,
                now,
                English,
                mailbox::Bundling::PerSender,
            )?;
            mailbox::record_tool_handover(ledger, actor, prompt.as_deref(), &intake, now);
            Ok(json!(intake))
        });
        self.hand(record, pulled);
    }

    /// What a hook got is in front of the agent: only letters to it that
    /// still wait for it.
    fn hand(&mut self, record: &AgentRecord, pulled: Result<Value, String>) {
        let Ok(pulled) = pulled else { return };
        let ids: Vec<String> = serde_json::from_value(pulled["ids"].clone()).unwrap();
        for id in &ids {
            assert!(!self.taken.contains(id), "{id} was handed over again");
            let letter = self.letters(|letter| letter.id == *id).remove(0);
            assert!(letter.recipient.same_identity(&record.actor), "{id}");
            assert!(letter.awaiting_intake(), "{id} ended and was handed over");
        }
        if !ids.is_empty() {
            self.handed.insert(record.session.clone(), ids);
        }
    }

    /// The hook confirms what it handed over, or the pane's node hands over
    /// what the hook could not confirm; either may come late or twice.
    fn receipt(&mut self, record: &AgentRecord) {
        let Some(mut ids) = self.handed.get(&record.session).cloned() else {
            return;
        };
        ids.retain(|id| self.kept.letters.iter().any(|letter| letter.id == *id));
        let done = if self.calm || self.random.chance(70) {
            let command = Command::Confirm { ids: ids.clone() };
            self.command(&record.actor, None, command).is_ok()
        } else {
            let owed = hide_agent_hooks::owed::Owed {
                session: record.session.clone(),
                ids: ids.clone(),
            };
            let effect = Effect::Owed {
                recipient: record.actor.clone(),
                owed,
            };
            self.effect(format!("{}: owed {ids:?}", record.actor.name), effect)
                .is_ok()
        };
        if done {
            self.taken.extend(ids);
            if self.calm || self.random.chance(80) {
                self.handed.remove(&record.session);
            }
        }
    }

    /// `hide inbox`, and the one command it gives an agent that acknowledges.
    fn inbox(&mut self, record: &AgentRecord) {
        let actor = &record.actor;
        let read = Command::Inbox { bundle: true };
        let Ok(inbox) = self.command(actor, None, read) else {
            return;
        };
        let listed: Vec<String> = [&inbox["letters"], &inbox["folded"]]
            .into_iter()
            .flat_map(|shown| shown.as_array().cloned().unwrap_or_default())
            .flat_map(|entry| match entry["ids"].as_array() {
                Some(ids) => ids.clone(),
                None => vec![entry["id"].clone()],
            })
            .map(|id| id.as_str().unwrap().to_owned())
            .collect();
        for id in &listed {
            assert!(!self.taken.contains(id), "{id} is in the inbox again");
        }
        let waiting = self.letters(|letter| {
            letter.recipient.same_identity(actor) && letter.state == State::Pending
        });
        assert!(waiting.iter().all(|letter| listed.contains(&letter.id)));
        if let Some(line) = inbox["ack_command"].as_str() {
            let bundle = line.rsplit(' ').next().unwrap().to_owned();
            let what = format!("{}: ack bundle", actor.name);
            let command = Command::AckBundle { bundle };
            let acked = self.step(what, |ledger, now| {
                run_command(ledger, actor, None, &command, now)
            });
            if acked.is_ok() {
                self.taken.extend(listed);
            }
        } else if self.calm {
            for id in listed {
                self.command(actor, None, Command::Ack { id: id.clone() })
                    .unwrap();
                self.taken.insert(id);
            }
        }
    }

    /// A pane closes, or runs another agent: known to the upkeep until the
    /// ledger shows it, as the core keeps it.
    fn end_agent(&mut self) {
        let live = self.live();
        let index = self.random.below(live.len());
        // The first agent and one more stay, so letters have two ends.
        if index == 0 {
            return;
        }
        let record = &live[index];
        if self.random.chance(60) || live.len() < 3 {
            let kind = KINDS[self.random.below(KINDS.len())];
            self.replace(record, kind);
        } else {
            self.steps.push(format!("{} closed", record.actor.name));
            self.upkeep.gone.insert(record.id.clone(), PaneGone::Left);
        }
        self.tick();
    }

    /// The pane of `record` runs a new agent of `kind` from the next upkeep.
    fn replace(&mut self, record: &AgentRecord, kind: &str) {
        self.agents += 1;
        let mut successor = running(self.agents, self.agents, kind);
        successor.pane.clone_from(&record.pane);
        successor.actor.pane_id.clone_from(&record.actor.pane_id);
        self.steps
            .push(format!("{} runs {} now", record.pane, successor.actor.name));
        self.upkeep
            .successions
            .insert(record.id.clone(), Succession { successor });
    }

    fn tick(&mut self) {
        let _ = self.step("upkeep".into(), |_, _| Ok(Value::Null));
        let live: BTreeSet<_> = self.live().into_iter().map(|record| record.id).collect();
        self.upkeep.gone.retain(|id, _| live.contains(id));
        self.upkeep.successions.retain(|id, _| live.contains(id));
    }

    fn turn(&mut self) {
        match self.random.below(100) {
            0..28 => self.send(),
            28..42 => self.answer(),
            42..56 => self.ring(),
            56..68 => {
                let record = self.any_live();
                let operator = self.random.chance(30);
                self.prompt(&record, operator);
            }
            68..75 => {
                let record = self.any_live();
                let point = [PullPoint::Tool, PullPoint::TurnEnd][self.random.below(2)];
                self.gap(&record, point);
            }
            75..84 => {
                let record = self.any_live();
                self.receipt(&record);
            }
            84..88 => {
                let record = self.any_live();
                self.inbox(&record);
            }
            88..91 => self.end_agent(),
            91..93 => {
                self.steps.push("restart".into());
                self.read_again();
            }
            _ => {
                let minutes = [1, 6, 31, 360, 1_500][self.random.below(5)];
                self.now += minutes * MINUTE;
                self.tick();
            }
        }
        self.now += 1 + self.random.below(5_000) as u64;
    }

    /// What every letter is owed after any step.
    fn check(&self, before: &Ledger) {
        self.kept.validate().unwrap();
        let live = |actor: &Actor| {
            let mut agents = self.kept.agents.iter();
            agents.any(|record| !record.ended && record.actor.same_identity(actor))
        };
        for letter in &self.kept.letters {
            let id = &letter.id;
            if self.taken.contains(id) {
                assert!(!letter.awaiting_intake(), "{id} waits again: {letter:?}");
                let rung = letter.clone().reserve_bell("Hide letter".into());
                assert!(rung.is_err(), "{id} may ring again");
            }
            if letter.state == State::Pending {
                assert!(live(&letter.recipient), "{id} waits for nobody");
                let same = |other: &&Letter| {
                    other.state == State::Pending
                        && other.intent == letter.intent
                        && other.kind == letter.kind
                        && other.reply_to == letter.reply_to
                        && other.sender.same_identity(&letter.sender)
                        && other.recipient.same_identity(&letter.recipient)
                };
                let versions = self.kept.letters.iter().filter(same).count();
                assert_eq!(versions, 1, "{id} waits beside another version of it");
            }
            // One its asker did not outlive keeps its wait to the deadline.
            if letter.waiting_answer && !letter.awaiting_intake() {
                assert!(live(&letter.recipient), "{id} waits on nobody's answer");
            }
            assert!(
                letter.open() || letter.finished_at_unix_ms.is_some(),
                "{id} ended and nothing lets it go: {letter:?}"
            );
            if let Some(asked) = letter.answered() {
                let mut letters = self.kept.letters.iter();
                let asked = letters.find(|letter| letter.id == asked);
                assert!(
                    asked.is_none_or(|asked| !asked.waiting_answer),
                    "{id} answers a letter that still waits"
                );
            }
        }
        for gone in &before.letters {
            assert!(
                !gone.retained(self.now)
                    || self.kept.letters.iter().any(|letter| letter.id == gone.id),
                "{} vanished: {gone:?}",
                gone.id
            );
        }
    }

    /// With the disk well and every agent taking its turns, each letter
    /// that still waits is taken in: by its bell where one rings for it, and
    /// from `hide inbox` otherwise. A day later no wait for an answer is
    /// left, and a day after that no letter is.
    fn settle(&mut self) {
        self.calm = true;
        self.tick();
        self.handed.clear();
        for record in self.live() {
            let mine = |letter: &Letter| {
                letter.recipient.same_identity(&record.actor) && letter.state == State::Pending
            };
            for letter in self.letters(mine) {
                let id = letter.id.clone();
                let still = |world: &Self| {
                    let waits = |letter: &Letter| letter.id == id && letter.state == State::Pending;
                    world.letters(waits).pop()
                };
                if letter.bell_in_flight() {
                    let code = crate::delivery::doorbell::INTERRUPTED;
                    let maybe_typed = true;
                    self.bell_ended(&letter, Rang::Failed { code, maybe_typed });
                }
                let rings = self.kept.rings(&letter, |_| false);
                let Some(waiting) = still(self).filter(|_| rings) else {
                    continue;
                };
                if !bell_target(&record.actor.kind) {
                    continue;
                }
                if waiting.attempts() >= BELLS {
                    self.now += BELL_ROUND_MS;
                    assert!(waiting.bell_round_due(self.now), "{id} has no bell left");
                    let effect = Effect::BellRound {
                        id: id.clone(),
                        recipient: letter.recipient.clone(),
                    };
                    self.effect(format!("bell round for {id}"), effect).unwrap();
                }
                self.bell(&letter).unwrap();
                self.bell_ended(&letter, Rang::Sent(SendRoute::Typed));
                self.prompt(&record, false);
                self.receipt(&record);
                if still(self).is_some() {
                    self.gap(&record, PullPoint::TurnEnd);
                    self.receipt(&record);
                }
                assert!(still(self).is_none(), "{id} was rung for and not taken in");
            }
            self.inbox(&record);
            assert!(self.letters(mine).is_empty(), "a letter waits on");
        }
        self.now += ANSWER_WAIT_MS;
        self.tick();
        assert!(self.letters(Letter::open).is_empty(), "a wait has no end");
        self.now += RETENTION_MS;
        self.tick();
        assert!(self.kept.letters.is_empty(), "a letter is never let go");
        self.read_again();
    }
}

/// Whether the store still takes `actor` for a party of a command, as it
/// judges just before one applies (`super::current`): an agent whose pane
/// runs another now, or closed, is none.
fn runs(ledger: &Ledger, actor: &Actor) -> Result<(), String> {
    crate::coordination::registered_id(ledger, actor)
        .map(drop)
        .ok_or_else(|| "caller_identity_changed".into())
}

fn run_command(
    ledger: &mut Ledger,
    actor: &Actor,
    target: Option<&Actor>,
    command: &Command,
    now: u64,
) -> Result<Value, String> {
    runs(ledger, actor)?;
    target.map_or(Ok(()), |target| runs(ledger, target))?;
    mailbox::apply_in(ledger, actor, target, command, now, English, &[], None)
}

/// Agent `n`, of `kind`, running in pane `pane`.
fn running(n: u64, pane: u64, kind: &str) -> AgentRecord {
    let mut record = agent(n, false);
    let session = crate::engine::tokens::session_digest(&record.session);
    record.name = Some(format!("{kind}-{n}"));
    record.pane = format!("w1:p{pane}");
    record.actor.pane_id.clone_from(&record.pane);
    record.actor.name = format!("{kind}-{n}");
    record.actor.kind = kind.into();
    record.actor.session = session;
    record
}

#[test]
fn letters_in_any_order_of_commands_restarts_and_failed_saves_keep_what_they_are_owed() {
    for seed in 0..SEEDS {
        let mut world = World::new(seed);
        for _ in 0..STEPS {
            world.turn();
        }
        world.settle();
    }
}

/// A world whose every save goes through, for an order written by hand, with
/// the agent that answers for the others and one of those.
fn calm() -> (World, AgentRecord, AgentRecord) {
    let mut world = World::new(0);
    world.calm = true;
    let mut live = world.live();
    let child = live.remove(1);
    (world, live.remove(0), child)
}

fn letter(kind: &str) -> Command {
    Command::Send {
        target: "named by the caller".into(),
        intent: "word".into(),
        body: "first".into(),
        kind: kind.into(),
        now: false,
        force: false,
    }
}

/// Seed 0: a child's letter still waited for its parent when another agent
/// took the child's pane, and the letter with it. The new agent's word to
/// the parent was unset until a restart read it from that letter.
#[test]
fn a_letter_handed_to_the_next_agent_is_its_word_before_a_restart_too() {
    let (mut world, parent, child) = calm();
    let sent = world.command(&child.actor, Some(&parent.actor), letter("block"));
    sent.unwrap();
    let at = world.now;
    world.replace(&child, "pi");
    world.now += MINUTE;
    world.tick();
    let heir = world.live().pop().unwrap();
    assert_eq!((heir.pane, heir.said_at), (child.pane, Some(at)));
    world.read_again();
}

/// A child's progress letter rings once its parent asks it something, as the
/// answer to that: its word to the parent from then on, which only a restart
/// noted.
#[test]
fn a_progress_letter_that_became_an_answer_is_a_word_before_a_restart_too() {
    let (mut world, parent, child) = calm();
    let said = |world: &World| world.live()[1].said_at;
    let sent = world.command(&child.actor, Some(&parent.actor), letter("progress"));
    sent.unwrap();
    assert_eq!(said(&world), None);
    let asked = world.command(&parent.actor, Some(&child.actor), letter("request"));
    asked.unwrap();
    assert_eq!(said(&world), Some(world.now));
    world.read_again();
}
