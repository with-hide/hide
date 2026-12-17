//! The `Memory` hook request: an agent hook's Project Memory, answered by the core
//! from the one store it owns, whichever machine's agent asks (PRD
//! core-host-node-move D-12, B14).
//!
//! The Project is the one holding the checkout the caller's pane is attested
//! to, from the catalog facts already prepared by that checkout's node;
//! nothing the hook sends names it. The Project, bounded confirmed task and
//! store path are taken under the lock as owned values ([`Scope`]); the
//! read-only lookup and receipt tag run off it, inside the caller's deadline.
//! Every linked device uses this store; no Memory database is copied to it.

use std::path::PathBuf;
use std::time::{Duration, Instant};

pub use hide_memory::hook::HookContext;
use hide_memory::hook::{HookEvent, HookOutcome, HookRequest};
use hide_node_link::protocol::Call;
use serde_json::Value;
#[cfg(test)]
use serde_json::json;

pub use hide_memory::hook::{PROMPT_LIMIT_BYTES, prefix};

/// The answer for a hook whose Memory cannot be read, carrying only the Hide
/// global instruction a session start still gets (PRD memory-self-improve
/// D-31), the open questions a prompt still gets and the Project's other
/// sessions a session start still gets.
pub fn without_memory(
    global: Option<String>,
    asks: Option<String>,
    sessions: Option<String>,
) -> HookContext {
    HookContext {
        context: None,
        outcome: HookOutcome::Unavailable,
        global,
        asks,
        sessions,
    }
}

use crate::node::NodeId;
use crate::node_access::{NodeLink, call_as};

/// How long the core spends on one hook's Memory once the request is
/// admitted, inside the 1,250 ms the hook waits for it.
pub const WITHIN: Duration = Duration::from_millis(1_000);

/// What the core answers a hook's Memory read from.
pub struct Scope {
    pub(crate) store: PathBuf,
    pub(crate) project: hide_project::ProjectIdentity,
    pub(crate) task_context: Option<String>,
    /// The briefs Hide submitted into the caller's pane as a spawned agent's
    /// first prompt (`Runtime::briefs_in`): Hide's words, not the
    /// operator's, so a prompt that is one of them gets no card.
    pub(crate) briefs: Vec<String>,
    /// The Hide Bot bot whose own Memory this is, read by its seat beside
    /// its project's ([`joined`], ADR 0068), which names its cards
    /// (`b3:m12`); none for a project's Memory.
    pub(crate) owner: Option<String>,
}

/// What one hook asks, as the CLI sent it.
pub struct Ask {
    runtime: String,
    event: HookEvent,
    session: String,
    prompt: Option<String>,
    /// The whole prompt's identity (`hide_agent_hooks::delivery::
    /// prompt_digest`), which the hook sends beside the cut prompt.
    prompt_digest: Option<String>,
}

impl Ask {
    /// Whether this ask starts a session, which carries the Hide global
    /// instruction beside Memory (PRD memory-self-improve D-29).
    pub fn starts_session(&self) -> bool {
        self.event == HookEvent::SessionStart
    }

    /// The session the hook names, when it starts one: a start is when the
    /// agent is given the Project's other sessions (`links::session_brief`).
    pub fn start_session(&self) -> Option<&str> {
        self.starts_session().then_some(self.session.as_str())
    }

    /// The session the hook names, when it asks at a prompt: a prompt is
    /// when the agent is given its open questions (`links::agent_asks`).
    pub fn prompt_session(&self) -> Option<&str> {
        (self.event == HookEvent::UserPromptSubmit).then_some(self.session.as_str())
    }

    /// The ask a `memory_hook` request carries: an event Memory answers, the
    /// runtime as Memory names its sessions, the agent's own session id, and
    /// the prompt and its whole digest when the hook has them.
    pub fn from_wire(value: &Value) -> Option<Self> {
        let event = match value["event"].as_str()? {
            "SessionStart" => HookEvent::SessionStart,
            "UserPromptSubmit" => HookEvent::UserPromptSubmit,
            _ => return None,
        };
        let runtime = value["runtime"]
            .as_str()
            .filter(|runtime| memory_runtimes().any(|known| known == *runtime))?;
        let session = value["session"]
            .as_str()
            .filter(|session| crate::delivery::valid_session(session))?;
        let prompt = match value.get("prompt") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(text.clone()),
            Some(_) => return None,
        };
        let prompt_digest = match value.get("prompt_digest") {
            None | Some(Value::Null) => None,
            Some(Value::String(digest))
                if hide_agent_hooks::delivery::valid_prompt_digest(digest) =>
            {
                Some(digest.clone())
            }
            Some(_) => return None,
        };
        Some(Self {
            runtime: runtime.to_owned(),
            event,
            session: session.to_owned(),
            prompt,
            prompt_digest,
        })
    }
}

/// The runtimes whose adapter declares Memory, as Memory names their
/// sessions (`claude` for Claude Code).
fn memory_runtimes() -> impl Iterator<Item = String> {
    hide_agent_adapter::ADAPTERS
        .iter()
        .filter(|row| row.memory.is_some())
        .filter_map(|row| row.session)
        .filter_map(|format| {
            serde_json::to_value(hide_session::Agent::from_format(format))
                .ok()
                .and_then(|name| name.as_str().map(str::to_owned))
        })
}

/// The Memory context for `ask` from one Memory, or none with why, before
/// `deadline` and within the hook's own 100 ms.
fn answer(scope: &Scope, ask: &Ask, deadline: Instant) -> HookContext {
    let started = Instant::now();
    let answer = answer_until(
        scope,
        ask,
        hide_memory::hook::within_hook_budget(move || Instant::now() >= deadline),
    );
    recorded(ask, started, answer)
}

/// `answer`, the answer to `ask` begun at `started`, with its record when
/// Memory was not read. A read that did not end in time, or whose store
/// could not be read, gives the hook an empty context and its turn goes on,
/// so this record is the only place that says it happened (engineering rule
/// 10): which ask, how it ended and how long it took, never the prompt.
fn recorded(ask: &Ask, started: Instant, answer: HookContext) -> HookContext {
    let unread = match answer.outcome {
        HookOutcome::Unavailable => Some("unavailable"),
        HookOutcome::Deadline => Some("deadline"),
        _ => None,
    };
    if let Some(outcome) = unread {
        crate::diagnostic!(serde_json::json!({
            "component": "memory", "kind": "hook.unread", "event": ask.event.name(),
            "runtime": ask.runtime, "session": ask.session, "outcome": outcome,
            "elapsed_ms": u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        }));
    }
    answer
}

/// [`answer_joined`]'s read of one Memory bounded by `expired` alone, which
/// a test that is not about the budget holds still.
fn answer_until<E>(scope: &Scope, ask: &Ask, expired: E) -> HookContext
where
    E: Fn() -> bool + Clone + Send + 'static,
{
    answer_within(scope, ask, expired, hide_memory::hook::RENDERED_TOKEN_LIMIT)
}

/// [`answer_until`] rendered within `limit` estimated tokens.
fn answer_within<E>(scope: &Scope, ask: &Ask, expired: E, limit: usize) -> HookContext
where
    E: Fn() -> bool + Clone + Send + 'static,
{
    let without = |outcome| HookContext {
        context: None,
        outcome,
        global: None,
        asks: None,
        sessions: None,
    };
    // A brief Hide submitted is known by the identity that confirms it
    // (`Runtime::confirm_brief_by_hook`), never by its text's shape, and
    // opens no store.
    if ask.event == HookEvent::UserPromptSubmit
        && ask.prompt_digest.as_deref().is_some_and(|digest| {
            scope
                .briefs
                .iter()
                .any(|brief| hide_agent_hooks::delivery::matches_prompt_digest(brief, digest))
        })
    {
        return without(HookOutcome::Empty);
    }
    // A store that does not exist yet costs no node call. No Project of this
    // core has had Memory turned on, so it is off, not unread: a hook asks
    // again for what an unread start owes its session, and not for this.
    if !scope.store.is_file() {
        return without(HookOutcome::Disabled);
    }
    if expired() {
        return without(HookOutcome::Deadline);
    }
    let prompt = hide_memory::hook::prompt_prefix(ask.prompt.as_deref().unwrap_or_default());
    hide_memory::hook::context_within(
        &scope.store,
        &scope.project,
        HookRequest {
            runtime_id: &ask.runtime,
            event: ask.event,
            session_id: &ask.session,
            prompt: Some(prompt),
            task_context: scope.task_context.as_deref(),
            card_owner: scope.owner.as_deref(),
        },
        expired,
        limit,
    )
}

/// The Memory context for `ask` from a pane's project's Memory, or from a
/// Hide Bot seat's project's and its bot's own (`bot`, ADR 0068), before
/// `deadline`, each read within the hook's own 100 ms; none when neither
/// was asked. A seat's two share the one quota a pane's has
/// ([`seat_within`]), so what the hook prints is no longer than a pane's.
pub fn answer_joined(
    project: Option<&Scope>,
    bot: Option<&Scope>,
    ask: &Ask,
    deadline: Instant,
) -> Option<HookContext> {
    let Some(bot) = bot else {
        return Some(answer(project?, ask, deadline));
    };
    let started = Instant::now();
    let budget = || hide_memory::hook::within_hook_budget(move || Instant::now() >= deadline);
    Some(recorded(
        ask,
        started,
        seat_within(project, bot, ask, budget),
    ))
}

/// A Hide Bot seat's one Memory answer from its project's Memory, when it
/// has one, and its bot's own, the project's first, so every hook that gives
/// the project's index or cards gives the bot's beside it, after a context
/// compaction too (ADR 0068). Both share [`RENDERED_TOKEN_LIMIT`]: each read
/// alone first, and when together they pass it, a side that needs at most
/// half keeps what it has and the other is read again within what is left,
/// else each is read again within half, its least salient cards giving way,
/// and a side left empty by half gives the other its whole read. A read
/// again that missed its deadline or failed keeps its outcome ([`joined`]).
/// `budget` bounds each read.
///
/// [`RENDERED_TOKEN_LIMIT`]: hide_memory::hook::RENDERED_TOKEN_LIMIT
pub(crate) fn seat_within<E>(
    project: Option<&Scope>,
    bot: &Scope,
    ask: &Ask,
    budget: impl Fn() -> E,
) -> HookContext
where
    E: Fn() -> bool + Clone + Send + 'static,
{
    use hide_memory::hook::{RENDERED_TOKEN_LIMIT, estimated_tokens};
    let tokens = |answer: &HookContext| answer.context.as_deref().map_or(0, estimated_tokens);
    let read = |scope: &Scope, limit: usize| answer_within(scope, ask, budget(), limit);
    let mut bot_answer = read(bot, RENDERED_TOKEN_LIMIT);
    let Some(project) = project else {
        return bot_answer;
    };
    let mut project_answer = read(project, RENDERED_TOKEN_LIMIT);
    let (project_tokens, bot_tokens) = (tokens(&project_answer), tokens(&bot_answer));
    if project_tokens + bot_tokens > RENDERED_TOKEN_LIMIT {
        let half = RENDERED_TOKEN_LIMIT / 2;
        if project_tokens <= half {
            bot_answer = read(bot, RENDERED_TOKEN_LIMIT - project_tokens);
        } else if bot_tokens <= half {
            project_answer = read(project, RENDERED_TOKEN_LIMIT - bot_tokens);
        } else {
            // A card longer than half (a long Korean body) leaves its side
            // empty within half: the other side's whole read goes instead,
            // the project's when both are empty, so a card that fits the
            // quota is never dropped for sharing it.
            let (project_half, bot_half) =
                (read(project, half), read(bot, RENDERED_TOKEN_LIMIT - half));
            (project_answer, bot_answer) =
                match (project_half.context.is_some(), bot_half.context.is_some()) {
                    (true, true) => (project_half, bot_half),
                    (false, true) => (project_half, bot_answer),
                    (_, false) => (project_answer, bot_half),
                };
        }
    }
    joined(project_answer, bot_answer)
}

/// The project's answer and the bot's in one, the project's context first.
/// A side that was not read (its deadline passed, or its store could not be
/// read) names the outcome, `Deadline` before `Unavailable`, whatever the
/// other gave, so a session start still owes the index it missed and asks
/// for it again; else the answer is provided when either gave cards, and
/// the project's outcome when neither did.
fn joined(project: HookContext, bot: HookContext) -> HookContext {
    let outcomes = [&project.outcome, &bot.outcome];
    let given: usize = outcomes
        .iter()
        .map(|outcome| match outcome {
            HookOutcome::Provided { count } => *count,
            _ => 0,
        })
        .sum();
    let outcome = if outcomes.contains(&&HookOutcome::Deadline) {
        HookOutcome::Deadline
    } else if outcomes.contains(&&HookOutcome::Unavailable) {
        HookOutcome::Unavailable
    } else if given > 0 {
        HookOutcome::Provided { count: given }
    } else {
        project.outcome.clone()
    };
    let context = match (project.context, bot.context) {
        (Some(project), Some(bot)) => Some(project + &bot),
        (project, bot) => project.or(bot),
    };
    HookContext {
        context,
        outcome,
        global: None,
        asks: None,
        sessions: None,
    }
}

/// The Project that holds `checkout_path`, as the node that holds it reads
/// it; the id names the node.
pub(crate) fn project_identity(
    link: &dyn NodeLink,
    node: &NodeId,
    checkout_path: &str,
    within: Duration,
) -> Result<hide_project::ProjectIdentity, String> {
    let facts: hide_project::ProjectFacts = call_as(
        link,
        Call::Project {
            path: checkout_path.to_owned(),
        },
        within,
    )
    .map_err(|error| error.to_string())?;
    Ok(hide_project::ProjectIdentity {
        id: hide_project::project_id(node.as_str(), &facts.root),
        root: facts.root,
        checkout_root: facts.checkout_root,
        device_id: node.as_str().to_owned(),
        kind: facts.kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The hook's 100 ms is `hide_memory::hook`'s tests' to hold; these read
    /// which cards an ask gets, with a clock that never ends.
    fn never() -> bool {
        false
    }

    /// A Project with Memory on whose store holds `cards`, each a text, a
    /// title and one alias, and no confirmed task.
    fn seeded(temp: &std::path::Path, cards: &[(&str, &str, &str)]) -> Scope {
        let project = hide_project::resolve(temp, "local").unwrap();
        let path = hide_memory::database_path(temp);
        let mut store = hide_memory::MemoryStore::open(&path).unwrap();
        store
            .ensure_project(&project.id, &project.root, "local")
            .unwrap();
        store.set_enabled(&project.id, true, true).unwrap();
        let candidates: Vec<_> = (1..)
            .zip(cards)
            .map(|(offset, (text, title, alias))| hide_memory::Candidate {
                text: (*text).into(),
                title: (*title).into(),
                aliases: vec![(*alias).into()],
                kind: hide_memory::CandidateKind::Rule,
                confidence: 0.9,
                salience: 0.9,
                source_offsets: vec![offset],
                human_offsets: vec![offset],
                source_times: Default::default(),
                source_words: Default::default(),
                cited_paths: vec![],
                relation: hide_memory::CandidateRelation::New,
            })
            .collect();
        store
            .apply_candidates(
                &hide_memory::AnalysisBatch {
                    id: "seed".into(),
                    project_id: project.id.clone(),
                    provider: "claude".into(),
                    analysis_provider: "claude".into(),
                    session_id: "source".into(),
                    content_hash: "seed".into(),
                    created_at_unix_ms: 1,
                },
                &candidates,
            )
            .unwrap();
        Scope {
            store: path,
            project,
            task_context: None,
            briefs: Vec::new(),
            owner: None,
        }
    }

    /// The card every bell below and the ordinary prompt beside them match.
    const GRANITE: [(&str, &str, &str); 1] = [(
        "Granite reviews run nextest before the pull request opens",
        "Granite review runner",
        "화강암",
    )];

    #[test]
    fn short_continuations_use_only_the_prepared_confirmed_task() {
        let temp = tempfile::tempdir().unwrap();
        let mut scope = seeded(
            temp.path(),
            &[
                (
                    "Use nextest for test execution",
                    "Repository test runner",
                    "테스트 실행기",
                ),
                (
                    "Granite slabs are catalogued by quarry",
                    "Granite catalogue",
                    "화강암",
                ),
            ],
        );
        let ask = Ask::from_wire(&json!({"event":"UserPromptSubmit","runtime":"claude","session":"task-session","prompt":"계속해 주세요"})).unwrap();
        assert_eq!(
            answer_until(&scope, &ask, never).outcome,
            HookOutcome::Empty
        );
        scope.task_context = Some("테스트 실행기 점검".into());
        let unrelated = Ask::from_wire(&json!({"event":"UserPromptSubmit","runtime":"claude","session":"other-task","prompt":"Investigate the basalt specimen archive and document the geological history of the volcanic rocks collected last year."})).unwrap();
        assert_eq!(
            answer_until(&scope, &unrelated, never).outcome,
            HookOutcome::Empty
        );

        let own_topic = Ask::from_wire(&json!({"event":"UserPromptSubmit","runtime":"claude","session":"short-own-topic","prompt":"granite 목록 정리해줘"})).unwrap();
        let result = answer_until(&scope, &own_topic, never);
        assert_eq!(
            result.outcome,
            HookOutcome::Provided { count: 1 },
            "a short prompt that finds its own card spends nothing on the task's"
        );
        assert!(result.context.unwrap().contains("Granite slabs"));
        hide_memory::MemoryStore::open(&scope.store)
            .unwrap()
            .record_receipt(
                &scope.project.id,
                "claude",
                "short-own-topic",
                "event:1",
                "m2@1",
                5,
            )
            .unwrap();
        assert_eq!(
            answer_until(&scope, &own_topic, never).outcome,
            HookOutcome::Empty,
            "a prompt whose own card was already given gets nothing, never the task's"
        );

        let result = answer_until(&scope, &ask, never);
        assert_eq!(result.outcome, HookOutcome::Provided { count: 1 });
        assert!(
            result
                .context
                .unwrap()
                .contains("Use nextest for test execution")
        );
        scope.task_context = Some(format!(
            "{}테스트 실행기",
            "basalt ".repeat(hide_memory::hook::PROMPT_LIMIT_BYTES / 7 + 1)
        ));
        assert_eq!(
            answer_until(&scope, &ask, never).outcome,
            HookOutcome::Empty,
            "ranking context beyond the combined 8 KiB limit is never searched"
        );
    }

    fn prompt(runtime: &str, session: &str, prompt: &str) -> Ask {
        Ask::from_wire(&json!({
            "event": "UserPromptSubmit", "runtime": runtime, "session": session, "prompt": prompt,
        }))
        .unwrap()
    }

    /// The line the core's own bell writer types reads as no words of the
    /// operator's; that such a turn opens no store is `hide_memory::hook`'s
    /// to show.
    #[test]
    fn a_doorbells_turn_gets_no_card() {
        use crate::delivery::bell::{Ring, line};
        use crate::model::InterfaceLanguage;
        let temp = tempfile::tempdir().unwrap();
        let scope = seeded(temp.path(), &GRANITE);
        let ring = |inbox| {
            line(&Ring {
                sender: "granite-review",
                kind: "report",
                body: "granite review nextest passed",
                others: 1,
                inbox,
                language: InterfaceLanguage::English,
            })
        };
        let claude = ring(false);
        let codex = ring(true);
        // Codex CLI on Windows records the line without the owl.
        let codex_windows: String = codex.chars().filter(|c| u32::from(*c) <= 0xFFFF).collect();
        assert!(!codex_windows.contains(hide_session::bell_line::BELL_MARK));
        let ordinary = prompt("claude", "operator", "granite review nextest passed");
        assert_eq!(
            answer_until(&scope, &ordinary, never).outcome,
            HookOutcome::Provided { count: 1 },
            "the bells' own words find the card when the operator types them"
        );
        for (runtime, bell) in [
            ("claude", &claude),
            ("codex", &codex),
            ("codex", &codex_windows),
        ] {
            let ask = prompt(runtime, &format!("{runtime}-bell"), bell);
            let result = answer_until(&scope, &ask, never);
            assert_eq!(result.outcome, HookOutcome::Empty, "{bell}");
            assert!(result.context.is_none(), "{bell}");
        }
    }

    /// A spawned agent's first prompt is the brief Hide submitted for its
    /// parent, so it gets no card even where its words find one; words the
    /// operator types in the same pane still find it. Which briefs the core
    /// hands a pane is `Runtime::briefs_in`'s to show.
    #[test]
    fn a_spawned_agents_first_brief_gets_no_card() {
        const BRIEF: &str =
            "# Granite review\n\tRun the granite review with nextest.\nReport by letter.";
        let temp = tempfile::tempdir().unwrap();
        let mut scope = seeded(temp.path(), &GRANITE);
        // The hook's digest of the agent's record of the brief: Claude Code
        // records the typed tab as four spaces.
        let first = Ask::from_wire(&json!({
            "event": "UserPromptSubmit", "runtime": "claude", "session": "child",
            "prompt": BRIEF.replace('\t', "    "),
            "prompt_digest": hide_agent_hooks::delivery::prompt_digest(&BRIEF.replace('\t', "    ")),
        }))
        .unwrap();
        assert_eq!(
            answer_until(&scope, &first, never).outcome,
            HookOutcome::Provided { count: 1 },
            "without Hide's record of the brief its words find the card"
        );
        scope.briefs = vec![BRIEF.to_owned()];
        let result = answer_until(&scope, &first, never);
        assert_eq!(result.outcome, HookOutcome::Empty);
        assert!(result.context.is_none());
        let typed = Ask::from_wire(&json!({
            "event": "UserPromptSubmit", "runtime": "claude", "session": "child",
            "prompt": "Run the granite review with nextest.",
            "prompt_digest": hide_agent_hooks::delivery::prompt_digest("Run the granite review with nextest."),
        }))
        .unwrap();
        assert_eq!(
            answer_until(&scope, &typed, never).outcome,
            HookOutcome::Provided { count: 1 },
            "the operator's own prompt in the same pane still finds the card"
        );
        for refused in [json!("not-a-digest"), json!(7)] {
            assert!(
                Ask::from_wire(&json!({
                    "event": "UserPromptSubmit", "runtime": "claude", "session": "child",
                    "prompt": BRIEF, "prompt_digest": refused,
                }))
                .is_none(),
                "{refused}"
            );
        }
    }

    #[test]
    fn a_session_start_and_an_ordinary_prompt_still_read_the_store() {
        let temp = tempfile::tempdir().unwrap();
        let scope = seeded(temp.path(), &GRANITE);
        let missing = Scope {
            store: temp.path().join("missing.sqlite3"),
            project: scope.project.clone(),
            task_context: None,
            briefs: Vec::new(),
            owner: None,
        };
        let start = Ask::from_wire(&json!({
            "event": "SessionStart", "runtime": "claude", "session": "starting",
        }))
        .unwrap();
        let ordinary = prompt("claude", "operator", "화강암 리뷰 규칙 알려줘");
        // No store is Memory turned on nowhere: off, and nothing to record.
        for ask in [&start, &ordinary] {
            let (off, records) =
                crate::diagnostics::capture(|| answer(&missing, ask, Instant::now() + WITHIN));
            assert_eq!(off.outcome, HookOutcome::Disabled);
            assert_eq!(records, Vec::<Value>::new());
        }
        assert_eq!(
            answer_until(&scope, &ordinary, never).outcome,
            HookOutcome::Provided { count: 1 }
        );
        assert_ne!(
            answer_until(&scope, &start, never).outcome,
            HookOutcome::Unavailable
        );
    }

    /// A read that ran out of time answers an empty context, which the hook
    /// and its agent cannot tell from a Project with no card: the core's
    /// record is what says a session started without its index.
    #[test]
    fn a_read_that_did_not_end_in_time_is_recorded() {
        let temp = tempfile::tempdir().unwrap();
        let scope = seeded(temp.path(), &GRANITE);
        let start = Ask::from_wire(&json!({
            "event": "SessionStart", "runtime": "claude", "session": "starting",
        }))
        .unwrap();
        let (late, records) =
            crate::diagnostics::capture(|| answer(&scope, &start, Instant::now()));
        assert_eq!(late.outcome, HookOutcome::Deadline);
        assert_eq!(late.context, None);
        let [record] = records.as_slice() else {
            panic!("{records:?}");
        };
        assert_eq!(
            (
                &record["component"],
                &record["kind"],
                &record["event"],
                &record["session"],
                &record["outcome"]
            ),
            (
                &json!("memory"),
                &json!("hook.unread"),
                &json!("SessionStart"),
                &json!("starting"),
                &json!("deadline")
            )
        );
        assert!(record["elapsed_ms"].is_u64(), "{record}");
        // A read that ended records nothing; it is given no budget here,
        // since a loaded machine reads this store in more than the hook's.
        let (read, records) = crate::diagnostics::capture(|| {
            recorded(&start, Instant::now(), answer_until(&scope, &start, never))
        });
        assert!(
            matches!(read.outcome, HookOutcome::Provided { .. }),
            "{read:?}"
        );
        assert_eq!(records, Vec::<Value>::new());
    }

    #[test]
    fn the_memory_wire_admits_exactly_the_runtimes_whose_adapter_declares_memory() {
        let schema: Value =
            serde_json::from_str(include_str!("../../contracts/hided-ws.schema.json")).unwrap();
        let wire: BTreeSet<String> =
            schema["$defs"]["memoryHookAsk"]["properties"]["runtime"]["enum"]
                .as_array()
                .expect("memory runtime enum")
                .iter()
                .map(|value| value.as_str().unwrap().to_owned())
                .collect();
        assert_eq!(wire, memory_runtimes().collect::<BTreeSet<_>>());
        for runtime in &wire {
            let ask = Ask::from_wire(&json!({
                "event": "UserPromptSubmit", "runtime": runtime, "session": "s-1",
            }));
            assert!(ask.is_some(), "{runtime}");
        }
        for refused in [
            json!({"event": "UserPromptSubmit", "runtime": "grok", "session": "s-1"}),
            json!({"event": "Stop", "runtime": "codex", "session": "s-1"}),
            json!({"event": "SessionStart", "runtime": "codex", "session": ""}),
            json!({"event": "SessionStart", "runtime": "codex", "session": "s-1", "prompt": 7}),
        ] {
            assert!(Ask::from_wire(&refused).is_none(), "{refused}");
        }
    }

    /// `count` cards whose titles are long Korean lines, so an index of all of
    /// them alone passes the hook's quota; `owner` names a bot's own Memory.
    fn long_titles(temp: &std::path::Path, count: usize, owner: Option<&str>) -> Scope {
        let cards: Vec<(String, String, String)> = (0..count)
            .map(|n| {
                (
                    format!("규칙 {n}: 배포 전에는 반드시 검토자 두 명의 승인을 받는다"),
                    format!(
                        "{n}번 규칙 {}",
                        "배포 승인 절차를 지키는 방법의 자세한 설명 ".repeat(3)
                    ),
                    format!("별칭{n}"),
                )
            })
            .collect();
        let cards: Vec<(&str, &str, &str)> = cards
            .iter()
            .map(|(text, title, alias)| (text.as_str(), title.as_str(), alias.as_str()))
            .collect();
        Scope {
            owner: owner.map(str::to_owned),
            ..seeded(temp, &cards)
        }
    }

    /// ADR 0068: a seat's project's and bot's Memory share the one quota a
    /// pane's answer has, so the hook's quota (`bounded_capsule`) and the
    /// session start's length hold as for a pane: two full indexes are each
    /// cut to half and both stay; a small one stays whole and the other takes
    /// what it leaves.
    #[test]
    fn a_seat_s_two_memories_share_one_quota_and_neither_is_starved() {
        use hide_memory::hook::{RENDERED_TOKEN_LIMIT, estimated_tokens};
        let start = Ask::from_wire(&json!({
            "event": "SessionStart", "runtime": "claude", "session": "seat",
        }))
        .unwrap();
        let (project_dir, bot_dir, small_dir) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let project = long_titles(project_dir.path(), 16, None);
        let bot = long_titles(bot_dir.path(), 16, Some("b1"));
        let alone = |scope: &Scope| answer_until(scope, &start, never).context.unwrap();
        assert!(
            estimated_tokens(&alone(&project)) + estimated_tokens(&alone(&bot))
                > RENDERED_TOKEN_LIMIT,
            "the two indexes together pass the quota"
        );

        let both = seat_within(Some(&project), &bot, &start, || never);
        let text = both.context.clone().unwrap();
        assert!(estimated_tokens(&text) <= RENDERED_TOKEN_LIMIT, "{text}");
        // Card lines of each source: `m<n> …` the project's, `b1:m<n> …` the bot's.
        let cards = |text: &str, prefix: &str| {
            text.lines()
                .filter(|line| {
                    line.strip_prefix(prefix)
                        .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_digit()))
                })
                .count()
        };
        let (project_cards, bot_cards) = (cards(&text, "m"), cards(&text, "b1:m"));
        assert!(project_cards > 0 && bot_cards > 0, "{text}");
        assert!(
            text.find("Project Memory index") < text.find("Bot Memory index"),
            "{text}"
        );
        assert_eq!(
            both.outcome,
            HookOutcome::Provided {
                count: project_cards + bot_cards
            },
            "{text}"
        );

        // A one-card project keeps its card; the bot takes the rest.
        let small = seeded(small_dir.path(), &GRANITE);
        let text = seat_within(Some(&small), &bot, &start, || never)
            .context
            .unwrap();
        assert!(estimated_tokens(&text) <= RENDERED_TOKEN_LIMIT, "{text}");
        assert!(text.contains("\nm1 Granite review runner\n"), "{text}");
        assert!(
            cards(&text, "b1:m") > cards(&alone(&bot), "b1:m") / 2,
            "{text}"
        );

        // With no project, the bot's own index alone, whole.
        assert_eq!(
            seat_within(None, &bot, &start, || never).context,
            Some(alone(&bot))
        );
    }

    /// A card longer than half the quota (a long Korean rule) on both sides:
    /// half fits neither, so the project's whole read goes rather than none.
    #[test]
    fn a_card_longer_than_half_the_quota_still_reaches_a_seat() {
        use hide_memory::hook::{RENDERED_TOKEN_LIMIT, estimated_tokens};
        let body =
            "훅 응답은 백 밀리초 안에 끝나야 하고 느린 작업은 워커 스레드로 넘긴다. ".repeat(14);
        let card = [(body.trim(), "훅 응답 시간 규칙", "훅 응답")];
        let (project_dir, bot_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let project = seeded(project_dir.path(), &card);
        let bot = Scope {
            owner: Some("b1".to_owned()),
            ..seeded(bot_dir.path(), &card)
        };
        let ask = prompt("claude", "seat", "훅 응답 시간을 줄여줘");
        for alone in [&project, &bot] {
            let text = answer_until(alone, &ask, never).context.unwrap();
            assert!(estimated_tokens(&text) > RENDERED_TOKEN_LIMIT / 2, "{text}");
        }

        let answer = seat_within(Some(&project), &bot, &ask, || never);
        let text = answer.context.unwrap();
        assert!(estimated_tokens(&text) <= RENDERED_TOKEN_LIMIT, "{text}");
        assert!(text.contains("\"id\":\"m1\""), "{text}");
        assert_eq!(answer.outcome, HookOutcome::Provided { count: 1 });
    }

    /// A side that was not read keeps its start owed, whatever the other
    /// side gave, and its context still goes; else either side's cards make
    /// the answer provided.
    #[test]
    fn a_seat_s_answer_owes_what_one_side_did_not_read() {
        let side = |outcome: HookOutcome, context: Option<&str>| HookContext {
            context: context.map(str::to_owned),
            outcome,
            global: None,
            asks: None,
            sessions: None,
        };
        let given = |count| HookOutcome::Provided { count };
        for (project, bot, outcome) in [
            (given(2), HookOutcome::Deadline, HookOutcome::Deadline),
            (HookOutcome::Deadline, given(1), HookOutcome::Deadline),
            (
                HookOutcome::Disabled,
                HookOutcome::Unavailable,
                HookOutcome::Unavailable,
            ),
            (
                HookOutcome::Unavailable,
                HookOutcome::Deadline,
                HookOutcome::Deadline,
            ),
            (HookOutcome::Empty, given(1), given(1)),
            (given(2), given(3), given(5)),
            (
                HookOutcome::Disabled,
                HookOutcome::Empty,
                HookOutcome::Disabled,
            ),
        ] {
            let project_text = matches!(project, HookOutcome::Provided { .. }).then_some("P\n");
            let bot_text = matches!(bot, HookOutcome::Provided { .. }).then_some("B\n");
            let answer = joined(
                side(project.clone(), project_text),
                side(bot.clone(), bot_text),
            );
            assert_eq!(answer.outcome, outcome, "{project:?} + {bot:?}");
            let text: String = [project_text, bot_text].into_iter().flatten().collect();
            assert_eq!(answer.context, (!text.is_empty()).then_some(text));
        }
    }
}
