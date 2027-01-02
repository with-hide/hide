//! The facts a session file states about where its work went (PRD
//! link-graph D-15, D-27): the branch it worked on and when, the pull request
//! addresses its tools printed, the pull requests its tool calls named
//! (`crate::named_prs`), the operator's request before each, whether
//! it was an interactive run, and the pointers that say it continues another
//! session.
//!
//! They are read by the same line parser as the conversation
//! ([`crate::parse_events_at`]): one JSON parse of a record feeds both, so a
//! session file read for search, labels or links is read the same way.
//! Nothing here keeps a conversation body: a request is cut to
//! [`REQUEST_CHARS`] characters, and only the requests that a link needs
//! (the last one per branch span and the one before each pull request
//! address) leave this module.

use crate::account::Accounts;
use crate::source::rollout;
use crate::store::SessionFiles;
use crate::{EventKind, PrSighting, call_shell};
use hide_agent_adapter::HookDialect;
use hide_shell::Syntax;
use serde_json::Value;

/// A request is kept to this many characters (D-40).
pub const REQUEST_CHARS: usize = 500;
pub const REQUESTS_PER_READ: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RequestMark {
    pub offset: u64,
    pub at_unix_ms: u64,
    pub text: String,
    #[serde(default)]
    pub sender: Option<String>,
    #[serde(default)]
    pub letter_kind: Option<String>,
}

/// One stretch of records that ran on one branch.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BranchSpan {
    /// The branch the records name, or `None` for a record on no branch
    /// (a detached head) or one whose chunk did not say.
    pub branch: Option<String>,
    /// The chunk had not stated a branch when these records came (a Codex
    /// chunk read after its `session_meta`): the span is on the branch the
    /// file was last read on, which only its reader's cursor knows.
    #[serde(default)]
    pub inherited: bool,
    pub first_at_unix_ms: u64,
    pub last_at_unix_ms: u64,
    /// The last operator request made inside this span.
    pub last_request: Option<String>,
}

/// A pull request address the session printed, from a tool's output or from
/// the agent's own `pr-link` record.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PrMark {
    /// `owner/name` as printed.
    pub repository: String,
    pub number: u64,
    pub at_unix_ms: u64,
    /// The operator's last request before the address, when this chunk held
    /// one; `None` means the request before it is the session's last one
    /// recorded so far.
    pub request: Option<String>,
    /// The output that printed it answered a call that makes a pull request
    /// (`named_prs::creates_pull_request`): the session made it, whatever
    /// the two clocks say of when.
    #[serde(default)]
    pub made: bool,
}

/// The most calls that make a pull request one reader keeps waiting for
/// their output; past it the oldest is let go, and its output is judged by
/// time alone, as an output of no known call is.
pub(crate) const CREATING_LIMIT: usize = 16;

/// A pull request one of the session's tool calls named
/// ([`crate::named_prs`]): work on it, where a printed address is only a
/// sighting.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NamedMark {
    #[serde(flatten)]
    pub pr: crate::NamedPr,
    pub at_unix_ms: u64,
    /// The operator's last request before the call, as [`PrMark::request`].
    pub request: Option<String>,
}

/// The most named pull requests one read keeps; past it the read counts
/// what it dropped (`named_capped`).
pub const NAMED_PER_READ: usize = 200;

/// What one chunk of a session file says about links.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LinkFacts {
    #[serde(default)]
    pub requests: Vec<RequestMark>,
    #[serde(default)]
    pub requests_capped: usize,
    #[serde(default)]
    pub issues: Vec<PrMark>,
    /// The session the records belong to: Claude Code's `sessionId`, which a
    /// subagent file shares with its parent (D-28), or Codex's `session_meta`
    /// id, or for a Codex subagent thread its parent thread.
    pub session_id: Option<String>,
    pub cwd: Option<String>,
    /// `Some(false)` for a run the agent recorded as non-interactive (Claude
    /// Code's `sdk-*` entrypoint, a Codex `exec` source), `Some(true)` for an
    /// interactive one, `None` when this chunk did not say (D-43).
    pub interactive: Option<bool>,
    /// The chunk came from a subagent's file or thread; its requests are the
    /// parent's prompt to it, not the operator's.
    pub subagent: bool,
    /// Claude Code: the parent pointer of the file's first record, which a
    /// session that continues another (compaction, resume) points into the
    /// previous file's last record with.
    pub first_parent_uuid: Option<String>,
    /// Claude Code: the last record's id.
    pub last_uuid: Option<String>,
    /// Codex: the session this one was forked from; a fork is its own line.
    pub forked_from: Option<String>,
    pub spans: Vec<BranchSpan>,
    pub prs: Vec<PrMark>,
    /// The pull requests its tool calls named, in record order.
    #[serde(default)]
    pub named: Vec<NamedMark>,
    #[serde(default)]
    pub named_capped: usize,
    pub first_at_unix_ms: Option<u64>,
    pub last_at_unix_ms: Option<u64>,
    /// The last operator request in the chunk with its time.
    pub last_request: Option<(u64, String)>,
    /// When the chunk's last `git commit` call ran
    /// (`named_prs::runs_git_commit`).
    #[serde(default)]
    pub committed_at: Option<u64>,
}

impl LinkFacts {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// Collects [`LinkFacts`] while the line parser walks a chunk.
#[derive(Debug, Default)]
pub(crate) struct LinkAccumulator {
    facts: LinkFacts,
    requests: std::collections::VecDeque<RequestMark>,
    /// The branch the chunk's records are on so far.
    current: Option<Option<String>>,
    /// The record being read came from a subagent.
    sidechain_line: bool,
    meta_seen: bool,
    /// The calls that make a pull request whose output has not been read
    /// yet, by the id the format pairs a call with its output; a reader that
    /// reads in polls carries them to the next poll.
    creating: Vec<String>,
    /// The addresses the record being read gave back as made.
    made_here: Vec<(String, u64)>,
}

impl LinkAccumulator {
    /// A reader that resumes a file, still waiting for these calls' output.
    pub(crate) fn resuming(creating: Vec<String>) -> Self {
        Self {
            creating,
            ..Self::default()
        }
    }

    /// The calls still waiting for their output.
    pub(crate) fn creating(&self) -> &[String] {
        &self.creating
    }

    pub(crate) fn finish(mut self) -> LinkFacts {
        self.facts.requests = self.requests.into_iter().collect();
        self.facts
    }

    /// A new record: what the last one gave back as made is not this one's.
    pub(crate) fn begin_record(&mut self) {
        self.made_here.clear();
    }

    /// A call `id`, read in `syntax`, that makes a pull request, when it
    /// does.
    fn call_made(&mut self, id: Option<&str>, name: Option<&str>, input: &Value, syntax: Syntax) {
        let Some(id) = id.filter(|id| !id.is_empty()) else {
            return;
        };
        if !crate::named_prs::creates_pull_request(name, input, syntax)
            || self.creating.iter().any(|kept| kept == id)
        {
            return;
        }
        if self.creating.len() == CREATING_LIMIT {
            self.creating.remove(0);
        }
        self.creating.push(id.to_owned());
    }

    /// The output of call `id`: when the call makes a pull request and its
    /// record does not say it `failed`, the addresses it gave back are made
    /// here, at `at`. A failed `gh pr create` prints the pull request that
    /// already holds its branch, which it did not make.
    fn output_of(&mut self, id: Option<&str>, outputs: &[&str], at: u64, failed: bool) {
        let Some(at_call) = id.and_then(|id| self.creating.iter().position(|kept| kept == id))
        else {
            return;
        };
        self.creating.remove(at_call);
        if !failed {
            self.made_now(crate::named_prs::created_addresses(outputs), at);
        }
    }

    /// Addresses a call and its output, read together, gave back as made.
    fn made_now(&mut self, made: Vec<(String, u64)>, at: u64) {
        for (repository, number) in made {
            self.pr(&repository, number, at, true);
            self.made_here.push((repository, number));
        }
    }

    fn activity(&mut self, at: u64) {
        let facts = &mut self.facts;
        facts.first_at_unix_ms = Some(facts.first_at_unix_ms.map_or(at, |first| first.min(at)));
        facts.last_at_unix_ms = Some(facts.last_at_unix_ms.map_or(at, |last| last.max(at)));
        let inherited = self.current.is_none();
        let branch = self.current.clone().unwrap_or(None);
        match self.facts.spans.last_mut() {
            Some(span) if span.branch == branch && span.inherited == inherited => {
                span.first_at_unix_ms = span.first_at_unix_ms.min(at);
                span.last_at_unix_ms = span.last_at_unix_ms.max(at);
            }
            _ => self.facts.spans.push(BranchSpan {
                branch,
                inherited,
                first_at_unix_ms: at,
                last_at_unix_ms: at,
                last_request: None,
            }),
        }
    }

    fn set_branch(&mut self, branch: Option<&str>) {
        let branch = branch
            .map(str::trim)
            .filter(|branch| is_branch(branch))
            .map(str::to_owned);
        // A record that names no branch (detached `HEAD`, an empty value)
        // is no link, and it ends the span it interrupts.
        self.current = Some(branch);
    }

    /// The parser judged one record an event; an operator request is kept
    /// for the span it was made in.
    pub(crate) fn event(&mut self, kind: EventKind, at: u64, text: &str, offset: u64) {
        // A Hide letter is another agent's message, not the operator's; the
        // doorbell's line that wakes the pane for one names no request.
        if kind != EventKind::Human
            || self.sidechain_line
            || text.trim().is_empty()
            || crate::is_bell_line(text)
        {
            return;
        }
        let envelope = crate::envelope_header(text);
        if envelope.as_ref().is_some_and(|(_, kind)| kind != "request") {
            return;
        }
        let request = cut(text);
        if self.requests.len() == REQUESTS_PER_READ {
            self.requests.pop_front();
            self.facts.requests_capped += 1;
        }
        self.requests.push_back(RequestMark {
            offset,
            at_unix_ms: at,
            text: request.clone(),
            sender: envelope.as_ref().map(|(sender, _)| sender.clone()),
            letter_kind: envelope.as_ref().map(|(_, kind)| kind.clone()),
        });
        if envelope.is_some() {
            return;
        }
        if let Some(span) = self.facts.spans.last_mut() {
            span.last_request = Some(request.clone());
        }
        self.facts.last_request = Some((at, request));
    }

    /// The addresses a record's tool output printed; one its call made is
    /// marked so on the sighting too, for the label worker's judgment.
    pub(crate) fn sightings(&mut self, sightings: &mut [PrSighting]) {
        for sighting in sightings {
            sighting.made |= self.made_here.iter().any(|(repository, number)| {
                *number == sighting.number && repository.eq_ignore_ascii_case(&sighting.repository)
            });
            self.pr(
                &sighting.repository,
                sighting.number,
                sighting.at_unix_ms,
                sighting.made,
            );
        }
    }

    pub(crate) fn issue_sightings(&mut self, sightings: &[PrSighting]) {
        for sighting in sightings {
            if self.facts.issues.len() >= crate::MAX_SIGHTINGS_PER_OUTPUT {
                break;
            }
            if !self.facts.issues.iter().any(|seen| {
                seen.number == sighting.number
                    && seen.repository.eq_ignore_ascii_case(&sighting.repository)
            }) {
                self.facts.issues.push(PrMark {
                    repository: sighting.repository.clone(),
                    number: sighting.number,
                    at_unix_ms: sighting.at_unix_ms,
                    request: self
                        .facts
                        .last_request
                        .as_ref()
                        .map(|(_, text)| text.clone()),
                    made: false,
                });
            }
        }
    }

    /// The pull requests one tool call named, at the call's time.
    fn named(&mut self, named: Vec<crate::NamedPr>, at: u64) {
        let request = self
            .facts
            .last_request
            .as_ref()
            .map(|(_, text)| text.clone());
        for pr in named {
            if self.facts.named.iter().any(|mark| mark.pr == pr) {
                continue;
            }
            if self.facts.named.len() >= NAMED_PER_READ {
                self.facts.named_capped += 1;
                continue;
            }
            self.facts.named.push(NamedMark {
                pr,
                at_unix_ms: at,
                request: request.clone(),
            });
        }
    }

    /// Every tool call among `calls`, each `(input, folder, syntax)`, the
    /// last the syntax of the shell that ran it (`crate::call_shell`).
    fn calls<'a>(
        &mut self,
        calls: impl Iterator<Item = (&'a Value, Option<&'a str>, Syntax)>,
        at: u64,
    ) {
        for (input, folder, syntax) in calls {
            let named = crate::named_prs::tool_call(input, folder, syntax);
            if !named.is_empty() {
                self.named(named, at);
            }
            if crate::named_prs::runs_git_commit(input, syntax) {
                self.committed(at);
            }
        }
    }

    /// A `git commit` call at `at`.
    fn committed(&mut self, at: u64) {
        self.facts.committed_at = self.facts.committed_at.max(Some(at));
    }

    fn pr(&mut self, repository: &str, number: u64, at: u64, made: bool) {
        let request = self
            .facts
            .last_request
            .as_ref()
            .map(|(_, text)| text.clone());
        match self
            .facts
            .prs
            .iter_mut()
            .find(|mark| mark.number == number && mark.repository.eq_ignore_ascii_case(repository))
        {
            Some(mark) => mark.made |= made,
            None => self.facts.prs.push(PrMark {
                repository: repository.to_owned(),
                number,
                at_unix_ms: at,
                request,
                made,
            }),
        }
    }
}

/// A value names a branch Hide can link: not empty and not a detached head.
pub fn is_branch(branch: &str) -> bool {
    !branch.is_empty() && branch != "HEAD"
}

/// A request cut to [`REQUEST_CHARS`] characters on a character boundary.
pub fn cut(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(REQUEST_CHARS) {
        Some((end, _)) => text[..end].to_owned(),
        None => text.to_owned(),
    }
}

/// Claude Code: what one record says about links.
pub(crate) fn claude_line(item: &Value, offset: u64, links: &mut LinkAccumulator) {
    links.sidechain_line = item
        .get("isSidechain")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if links.sidechain_line {
        links.facts.subagent = true;
    }
    if links.facts.session_id.is_none()
        && let Some(id) = item.get("sessionId").and_then(Value::as_str)
    {
        links.facts.session_id = Some(id.to_owned());
    }
    if links.facts.cwd.is_none()
        && let Some(cwd) = item.get("cwd").and_then(Value::as_str)
    {
        links.facts.cwd = Some(cwd.to_owned());
    }
    if let Some(entrypoint) = item.get("entrypoint").and_then(Value::as_str) {
        // `claude -p` and the SDKs record `sdk-cli`, `sdk-ts`, `sdk-py`.
        let interactive = !entrypoint.starts_with("sdk");
        links.facts.interactive = Some(links.facts.interactive.unwrap_or(true) && interactive);
    }
    if offset == 0 && links.facts.first_parent_uuid.is_none() {
        links.facts.first_parent_uuid = item
            .get("logicalParentUuid")
            .or_else(|| item.get("parentUuid"))
            .and_then(Value::as_str)
            .map(str::to_owned);
    }
    if let Some(uuid) = item.get("uuid").and_then(Value::as_str) {
        links.facts.last_uuid = Some(uuid.to_owned());
    }
    let at = crate::timestamp_ms(item.get("timestamp")).ok();
    if item.get("type").and_then(Value::as_str) == Some("pr-link") {
        // `prRepository` is a bare `owner/name`, which names a GitHub
        // repository; an address of another host is read from `prUrl`.
        let url = item.get("prUrl").and_then(Value::as_str);
        // An address with a user part (`hide_session::hosts::carries_user`)
        // names nothing, its record's other fields included.
        if url.is_some_and(|url| url.contains('@')) {
            return;
        }
        let repository = item.get("prRepository").and_then(Value::as_str);
        let number = item.get("prNumber").and_then(Value::as_u64);
        let from_url = url.and_then(crate::hosts::change_request_address);
        let address = match (from_url, repository, number) {
            (Some((host, repository, number)), _, _)
                if crate::hosts::recorded_key(host).is_some() =>
            {
                Some((repository, number))
            }
            (_, Some(repository), Some(number)) => Some((repository.to_owned(), number)),
            (from_url, _, _) => from_url.map(|(_, repository, number)| (repository, number)),
        };
        if let (Some((repository, number)), Some(at)) = (address, at) {
            links.pr(&repository, number, at, false);
        }
        return;
    }
    if !matches!(
        item.get("type").and_then(Value::as_str),
        Some("user" | "assistant" | "system")
    ) {
        return;
    }
    if item.get("gitBranch").is_some() {
        links.set_branch(item.get("gitBranch").and_then(Value::as_str));
    }
    if let Some(at) = at {
        links.activity(at);
        let blocks = item
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        match item.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                let folder = item.get("cwd").and_then(Value::as_str);
                let uses: Vec<(&Value, Syntax)> = blocks
                    .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
                    .map(|block| {
                        let tool = block.get("name").and_then(Value::as_str);
                        let syntax =
                            call_shell::syntax(HookDialect::ClaudeCode, tool.unwrap_or_default());
                        (block, syntax)
                    })
                    .collect();
                for (block, syntax) in &uses {
                    if let Some(input) = block.get("input") {
                        links.call_made(
                            block.get("id").and_then(Value::as_str),
                            block.get("name").and_then(Value::as_str),
                            input,
                            *syntax,
                        );
                    }
                }
                let calls = uses
                    .into_iter()
                    .filter_map(|(block, syntax)| Some((block.get("input")?, folder, syntax)));
                links.calls(calls, at);
            }
            Some("user") => {
                for block in blocks.filter(|block| {
                    block.get("type").and_then(Value::as_str) == Some("tool_result")
                }) {
                    let mut outputs = Vec::new();
                    crate::collect_text(block.get("content"), &mut outputs);
                    links.output_of(
                        block.get("tool_use_id").and_then(Value::as_str),
                        &outputs,
                        at,
                        block.get("is_error").and_then(Value::as_bool) == Some(true),
                    );
                }
            }
            _ => {}
        }
    }
}

/// The checkout a Pi-family header names, in the filesystem's own spelling.
/// A program may spell it through a link (macOS's `/tmp`), and the index
/// compares the folder it is told with a registered place as text; a file
/// replaced with every record is told from its start each time, so the
/// header's spelling would take the place of the pane's. A folder that is
/// gone stays as the header spells it.
fn own_spelling(cwd: &str) -> String {
    hide_platform::fs::identity::canonical(cwd)
        .ok()
        .and_then(|folder| folder.to_str().map(str::to_owned))
        .unwrap_or_else(|| cwd.to_owned())
}

/// Pi records a native owner and cwd, but no branch, interactive marker or
/// subagent identity. parentSession is a file pointer, not a native id.
pub(crate) fn pi_line(item: &Value, offset: u64, links: &mut LinkAccumulator) {
    if offset == 0 && crate::pi::session_header(item) {
        links.facts.session_id = item["id"].as_str().map(str::to_owned);
        links.facts.cwd = item["cwd"].as_str().map(own_spelling);
    }
    if let Ok(at) = crate::timestamp_ms(item.get("timestamp")) {
        links.activity(at);
        if item["type"] != "message" {
            return;
        }
        let message = &item["message"];
        match message["role"].as_str() {
            Some("assistant") => {
                let uses: Vec<&Value> = message["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|block| block["type"] == "toolCall")
                    .collect();
                let syntax = |block: &Value| {
                    call_shell::syntax(HookDialect::Pi, block["name"].as_str().unwrap_or_default())
                };
                for block in &uses {
                    if let Some(input) = block.get("arguments") {
                        links.call_made(
                            block["id"].as_str(),
                            block["name"].as_str(),
                            input,
                            syntax(block),
                        );
                    }
                }
                let calls = uses
                    .into_iter()
                    .filter_map(|block| Some((block.get("arguments")?, None, syntax(block))));
                links.calls(calls, at);
            }
            Some("toolResult") => {
                let mut outputs = Vec::new();
                crate::collect_text(message.get("content"), &mut outputs);
                links.output_of(
                    message["toolCallId"].as_str(),
                    &outputs,
                    at,
                    message["isError"] == true,
                );
            }
            // The operator's own `!` command and its output, in one record.
            Some("bashExecution") => {
                if let (Some(command), Some(output)) =
                    (message["command"].as_str(), message["output"].as_str())
                    && message["exitCode"] == 0
                    && message["cancelled"] != true
                    && crate::named_prs::creates_pull_request(
                        None,
                        &serde_json::json!({ "command": command }),
                        call_shell::syntax(HookDialect::Pi, "bash"),
                    )
                {
                    links.made_now(crate::named_prs::created_addresses(&[output]), at);
                }
            }
            _ => {}
        }
    }
}

/// Grok keeps its owner and cwd in `summary.json`, which the link reader
/// proves beside the file; a record says only when the session was active.
pub(crate) fn grok_line(item: &Value, _offset: u64, links: &mut LinkAccumulator) {
    let at = item
        .pointer("/params/_meta/agentTimestampMs")
        .and_then(Value::as_u64)
        .map_or_else(|| crate::timestamp_ms(item.get("timestamp")), Ok);
    if let Ok(at) = at {
        links.activity(at);
        let Some(update) = item.pointer("/params/update") else {
            return;
        };
        let id = update.get("toolCallId").and_then(Value::as_str);
        match update.get("sessionUpdate").and_then(Value::as_str) {
            Some("tool_call") => {
                if let Some(input) = update.get("rawInput") {
                    let syntax = call_shell::syntax(HookDialect::Grok, "run_terminal_command");
                    links.call_made(id, None, input, syntax);
                    links.calls(std::iter::once((input, None, syntax)), at);
                }
            }
            Some("tool_call_update") if crate::grok::terminal(update) => {
                if let Some(text) = crate::grok::tool_text(update) {
                    links.output_of(id, &[&text], at, update["status"] == "failed");
                }
            }
            _ => {}
        }
    }
}

/// agy keeps its owner and cwd in its conversation index, which the link
/// reader proves beside the file; a step says only when it was written. Its
/// tool results name no call, so an address its tools print is judged by
/// time alone, the time its tool ended (`antigravity::parse_line`).
pub(crate) fn antigravity_line(item: &Value, _offset: u64, links: &mut LinkAccumulator) {
    if let Ok(at) = crate::timestamp_ms(item.get("created_at")) {
        links.activity(at);
        let calls = item
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|call| call.get("args"))
            .map(|input| {
                let syntax = call_shell::syntax(HookDialect::Antigravity, "run_command");
                (input, None, syntax)
            });
        links.calls(calls, at);
    }
}

/// Hermes keeps a session's id and folder in the session's own row, which the
/// link reader proves beside its messages; a message says when the session
/// was active and what its tools were asked and printed.
pub(crate) fn hermes_line(item: &Value, _offset: u64, links: &mut LinkAccumulator) {
    let Ok(at) = crate::timestamp_ms(item.get("timestamp")) else {
        return;
    };
    links.activity(at);
    let calls: Vec<_> = item["calls"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|call| {
            let name = call["name"].as_str();
            let syntax = call_shell::syntax(HookDialect::Hermes, name.unwrap_or_default());
            links.call_made(call["id"].as_str(), name, &call["input"], syntax);
            (&call["input"], None, syntax)
        })
        .collect();
    links.calls(calls.into_iter(), at);
    if item["role"] == "tool" {
        links.output_of(
            item["call"].as_str(),
            &[&crate::hermes::printed(item)],
            at,
            crate::hermes::failed(item),
        );
    }
}

/// OpenCode keeps a session's id and folder in the session's own row, as
/// Hermes does; a message of the agent's holds its calls with their results.
pub(crate) fn opencode_line(item: &Value, _offset: u64, links: &mut LinkAccumulator) {
    let Ok(at) = crate::timestamp_ms(item.get("timestamp")) else {
        return;
    };
    if item["open"] == true {
        return;
    }
    links.activity(at);
    let calls: Vec<_> = crate::opencode::calls(item)
        .map(|call| {
            let (name, input) = (call["name"].as_str(), &call["state"]["input"]);
            let syntax = call_shell::syntax(HookDialect::OpenCode, name.unwrap_or_default());
            links.call_made(call["id"].as_str(), name, input, syntax);
            (input, None, syntax)
        })
        .collect();
    links.calls(calls.into_iter(), at);
    for call in crate::opencode::calls(item).filter(|call| crate::opencode::ended(call)) {
        links.output_of(
            call["id"].as_str(),
            &[&crate::opencode::printed(call)],
            call["time"]["completed"].as_u64().unwrap_or(at),
            crate::opencode::failed(call),
        );
    }
}

/// Codex: what one record says about links.
pub(crate) fn codex_line(item: &Value, _offset: u64, links: &mut LinkAccumulator) {
    links.sidechain_line = links.facts.subagent;
    let at = crate::timestamp_ms(item.get("timestamp")).ok();
    if item.get("type").and_then(Value::as_str) == Some("session_meta") {
        // A forked rollout repeats its parent's `session_meta` after its own;
        // only the first one describes this file.
        if links.meta_seen {
            return;
        }
        links.meta_seen = true;
        let Some(payload) = item.get("payload") else {
            return;
        };
        let parent_thread = payload
            .pointer("/source/subagent/thread_spawn/parent_thread_id")
            .and_then(Value::as_str);
        let subagent = parent_thread.is_some()
            || payload.get("thread_source").and_then(Value::as_str) == Some("subagent");
        links.facts.subagent = subagent;
        links.sidechain_line = subagent;
        links.facts.session_id = parent_thread
            .or_else(|| payload.get("parent_thread_id").and_then(Value::as_str))
            .filter(|_| subagent)
            .or_else(|| payload.get("id").and_then(Value::as_str))
            .map(str::to_owned);
        links.facts.cwd = payload
            .get("cwd")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let exec = payload.get("source").and_then(Value::as_str) == Some("exec")
            || payload.get("originator").and_then(Value::as_str) == Some("codex_exec");
        links.facts.interactive = Some(!exec);
        links.facts.forked_from = payload
            .get("forked_from_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        links.set_branch(payload.pointer("/git/branch").and_then(Value::as_str));
        if let Some(at) = at {
            links.activity(at);
        }
        return;
    }
    if !matches!(
        item.get("type").and_then(Value::as_str),
        Some("response_item" | "event_msg" | "turn_context")
    ) {
        return;
    }
    let Some(at) = at else {
        return;
    };
    links.activity(at);
    if item.get("type").and_then(Value::as_str) != Some("response_item") {
        return;
    }
    let payload = item.get("payload");
    match payload
        .and_then(|payload| payload.get("type"))
        .and_then(Value::as_str)
    {
        // A function call's arguments are a JSON text: `exec_command`'s
        // `{cmd, workdir}`, `shell`'s argv, an MCP tool's own fields.
        Some("function_call") => {
            if let Some(input) = payload
                .and_then(|payload| payload.get("arguments"))
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
            {
                let name = payload
                    .and_then(|payload| payload.get("name"))
                    .and_then(Value::as_str);
                let syntax = call_shell::syntax(HookDialect::Codex, name.unwrap_or_default());
                links.call_made(call_id(payload), name, &input, syntax);
                links.calls(std::iter::once((&input, None, syntax)), at);
            }
        }
        Some("local_shell_call") => {
            if let Some(action) = payload.and_then(|payload| payload.get("action")) {
                let syntax = call_shell::syntax(HookDialect::Codex, "local_shell");
                links.call_made(call_id(payload), None, action, syntax);
                links.calls(std::iter::once((action, None, syntax)), at);
            }
        }
        Some("function_call_output" | "custom_tool_call_output") => {
            let mut outputs = Vec::new();
            match payload.and_then(|payload| payload.get("output")) {
                Some(Value::Object(object)) => {
                    crate::collect_text(
                        object.get("content").or(object.get("output")),
                        &mut outputs,
                    );
                }
                other => crate::collect_text(other, &mut outputs),
            }
            let failed =
                crate::tools::codex_failed(payload.and_then(|payload| payload.get("output")));
            links.output_of(call_id(payload), &outputs, at, failed);
        }
        _ => {}
    }
}

/// The id Codex pairs a call with its output by.
fn call_id(payload: Option<&Value>) -> Option<&str> {
    payload?.get("call_id")?.as_str()
}

/// The line-level link reader for a provider, paired with its event parser.
pub(crate) type LinkLine = fn(&Value, u64, &mut LinkAccumulator);

/// The most files one listing names, newest first; older ones wait for a
/// later listing with an earlier `since`.
pub const CANDIDATE_LIMIT: usize = 2_000;
/// The most files one read request may name.
pub const READ_FILE_LIMIT: usize = 8;

/// A session file changed since a time.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Candidate {
    pub agent: crate::Agent,
    /// The file's path in this machine's spelling, or a session's below the
    /// database that keeps it (`crate::hermes`).
    pub path: String,
    /// Length and modification time: a changed stamp is a file to read.
    pub stamp: String,
    pub modified_unix_ms: u64,
}

/// One file to read from where the last read stopped.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReadRequest {
    pub agent: crate::Agent,
    pub path: String,
    #[serde(default)]
    pub checkpoint: Option<crate::ConversationCheckpoint>,
}

/// What one file's read found.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReadAnswer {
    pub agent: crate::Agent,
    pub path: String,
    /// Where the next read resumes.
    #[serde(default)]
    pub checkpoint: Option<crate::ConversationCheckpoint>,
    pub has_more: bool,
    /// The read started over (the file was replaced or truncated); the
    /// caller drops what it had from this file before applying `facts`.
    pub rescanned: bool,
    #[serde(default)]
    pub facts: LinkFacts,
    /// A code naming why the file could not be read; never a path.
    #[serde(default)]
    pub error: Option<String>,
}

/// Where a listing for links finds a store's sessions.
pub(crate) enum Links {
    /// In the session files of folders at most `depth` below the place.
    Files { depth: usize, files: SessionFiles },
    /// In the rows of a database.
    Rows(Changed),
    /// Nowhere: its history has no link reader (`ReaderFeature::Links`).
    Unread,
}

/// The sessions in a database written from one time to another, the newest at
/// most so many, each as its path, its stamp and when it was last written.
pub(crate) type Changed = fn(
    database: &std::path::Path,
    since: u64,
    until: u64,
    limit: i64,
) -> Result<Vec<(std::path::PathBuf, String, u64)>, crate::ReadRefusal>;

/// A database of sessions one listing could not read, as it is while its agent
/// writes. It rides the node's answer as a row of its own, which every core
/// reads as a file its reader refused, changed at that time: the listing's time
/// moves on for the others, and this one is listed from there again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefusedStore {
    pub agent: crate::Agent,
    #[serde(rename = "store_refused")]
    pub reason: String,
    /// Where the listing began, since what changed in the store is unknown.
    pub modified_unix_ms: u64,
}

/// What one listing found.
#[derive(Debug, Default)]
pub struct Candidates {
    pub files: Vec<Candidate>,
    pub refused: Vec<RefusedStore>,
}

/// How often one listing asks a database again that its agent is writing, and
/// the wait before each: a write takes milliseconds.
const STORE_WAITS: [std::time::Duration; 3] = [std::time::Duration::from_millis(40); 3];

/// One account's sessions in a database, asked again while the agent writes.
#[allow(clippy::disallowed_methods)] // a production wait, not test code: bounded by `STORE_WAITS`
fn stored(
    changed: Changed,
    database: &std::path::Path,
    window: Window,
) -> Result<Vec<(std::path::PathBuf, String, u64)>, crate::ReadRefusal> {
    let read = || changed(database, window.since, window.until, CANDIDATE_LIMIT as i64);
    for wait in STORE_WAITS {
        match read() {
            Err(crate::ReadRefusal::InMotion(_)) => std::thread::sleep(wait),
            answer => return answer,
        }
    }
    read()
}

/// The session files of every account the node registered (`accounts`)
/// modified at or after `since_unix_ms` and, with `until_unix_ms`, at or
/// before it, newest first, at most [`CANDIDATE_LIMIT`], the databases that
/// could not be read among them. A full page may hide older files: the caller
/// asks again with `until_unix_ms` at the page's oldest time.
pub fn candidates(
    accounts: &Accounts,
    since_unix_ms: u64,
    until_unix_ms: Option<u64>,
) -> Result<Candidates, String> {
    let window = Window {
        since: since_unix_ms,
        until: until_unix_ms.unwrap_or(u64::MAX),
    };
    let mut found = Vec::new();
    let mut refused = Vec::new();
    let mut visited = 0_usize;
    for agent in crate::Agent::supported() {
        let (depth, files) = match crate::store::of(agent).links {
            Links::Files { depth, files } => (depth, files),
            // The refusal of one database ends neither this listing nor
            // another account's.
            Links::Rows(changed) => {
                for (_, root) in accounts.roots(agent) {
                    match stored(changed, &root.place, window) {
                        Ok(sessions) => {
                            found.extend(sessions.into_iter().map(|(path, stamp, modified)| {
                                Candidate {
                                    agent,
                                    path: path.to_string_lossy().into_owned(),
                                    stamp,
                                    modified_unix_ms: modified,
                                }
                            }))
                        }
                        // Listing it again meets the same form, and the
                        // session catalog says why its sessions are absent.
                        Err(refusal) if refusal.is_unread_form() => {}
                        Err(refusal) => refused.push(RefusedStore {
                            agent,
                            reason: String::from(refusal),
                            modified_unix_ms: window.since,
                        }),
                    }
                }
                continue;
            }
            Links::Unread => continue,
        };
        for root in crate::catalog::stores(accounts, agent) {
            walk(&root, agent, depth, files, window, &mut found, &mut visited)?;
        }
    }
    found.sort_by(|left, right| {
        right
            .modified_unix_ms
            .cmp(&left.modified_unix_ms)
            .then_with(|| left.path.cmp(&right.path))
    });
    // A rollout that changed form under the walk was met in both, its time kept.
    found.dedup_by(|left, right| left.path == right.path);
    found.truncate(CANDIDATE_LIMIT.saturating_sub(refused.len()));
    Ok(Candidates {
        files: found,
        refused,
    })
}

/// The modification times one listing takes, both ends included.
#[derive(Clone, Copy)]
struct Window {
    since: u64,
    until: u64,
}

/// The most directory entries one listing visits.
const VISIT_LIMIT: usize = 100_000;

fn walk(
    root: &std::path::Path,
    agent: crate::Agent,
    depth: usize,
    files: SessionFiles,
    window: Window,
    found: &mut Vec<Candidate>,
    visited: &mut usize,
) -> Result<(), String> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("links_root_unreadable".to_owned()),
    };
    for entry in entries {
        *visited += 1;
        if *visited > VISIT_LIMIT {
            return Err("links_listing_capacity".to_owned());
        }
        let Ok(entry) = entry else { continue };
        match files {
            SessionFiles::InEach(file) => {
                if let Some(file) = file(&entry.path())
                    && let Ok(metadata) = std::fs::symlink_metadata(&file)
                    && metadata.is_file()
                {
                    take(
                        agent,
                        &file,
                        &rollout::Metadata::of_plain(&metadata),
                        window,
                        found,
                    );
                }
                continue;
            }
            SessionFiles::Named(_) | SessionFiles::Rollouts => {}
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if depth > 0 {
                walk(&path, agent, depth - 1, files, window, found, visited)?;
            }
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let Some(session) = files.listed(path.clone()) else {
            continue;
        };
        // A compressed rollout is looked at through its own path.
        let looked = if session == path {
            entry
                .metadata()
                .map(|metadata| rollout::Metadata::of_plain(&metadata))
        } else {
            rollout::metadata(&session)
        };
        let Ok(metadata) = looked else {
            continue;
        };
        take(agent, &session, &metadata, window, found);
    }
    Ok(())
}

/// `path` as a candidate, when it was modified inside the listing's window.
fn take(
    agent: crate::Agent,
    path: &std::path::Path,
    metadata: &rollout::Metadata,
    window: Window,
    found: &mut Vec<Candidate>,
) {
    let modified = modified_ms(metadata);
    if modified < window.since || modified > window.until {
        return;
    }
    found.push(Candidate {
        agent,
        path: path.to_string_lossy().into_owned(),
        stamp: format!("{}:{}", metadata.len(), modified_ns(metadata)),
        modified_unix_ms: modified,
    });
}

fn modified_ns(metadata: &rollout::Metadata) -> u128 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos())
}

fn modified_ms(metadata: &rollout::Metadata) -> u64 {
    (modified_ns(metadata) / 1_000_000) as u64
}

/// Read each file from its checkpoint, at most [`READ_FILE_LIMIT`] files
/// and one read's budget each. A path outside the agent's transcript roots
/// in every account the node registered (`accounts`) is refused, so a
/// request can never make the reader open a file elsewhere.
pub fn read(accounts: &Accounts, requests: &[ReadRequest]) -> Vec<ReadAnswer> {
    requests
        .iter()
        .take(READ_FILE_LIMIT)
        .map(|request| read_one(accounts, request))
        .collect()
}

fn read_one(accounts: &Accounts, request: &ReadRequest) -> ReadAnswer {
    let mut answer = ReadAnswer {
        agent: request.agent,
        path: request.path.clone(),
        checkpoint: request.checkpoint.clone(),
        has_more: false,
        rescanned: false,
        facts: LinkFacts::default(),
        error: None,
    };
    let path = match inside_root(accounts, request.agent, std::path::Path::new(&request.path)) {
        Ok(path) => path,
        Err(code) => {
            answer.error = Some(code);
            return answer;
        }
    };
    let mut cursor = request.checkpoint.clone().map_or_else(
        crate::ConversationCursor::new,
        crate::ConversationCursor::restore,
    );
    let pi_before = if let Some(header) = crate::store::of(request.agent).header {
        match header(accounts, &path).and_then(|header| {
            crate::confirm_session_file(
                accounts,
                request.agent,
                &path,
                Some(&header.id),
                header.cwd.to_str(),
            )
            .map(|proof| (header, proof))
        }) {
            Ok(before) => Some(before),
            Err(error) => {
                answer.error = Some(error.to_string());
                return answer;
            }
        }
    } else {
        None
    };
    let stamp = crate::stamp::stamp_at(&path);
    match cursor.read(request.agent, &path) {
        Ok(parsed) => {
            let mut facts = parsed.links;
            if let Some((header, before)) = pi_before {
                let after = crate::confirm_session_file(
                    accounts,
                    request.agent,
                    &path,
                    Some(&header.id),
                    header.cwd.to_str(),
                );
                if !after.is_ok_and(|after| {
                    crate::label_owner::same_read(
                        request.agent,
                        &path,
                        &before,
                        &after,
                        stamp.as_deref(),
                    )
                }) {
                    answer.error = Some("label_session_read_changed".to_owned());
                    return answer;
                }
                facts.session_id = Some(header.id);
                facts.cwd = header.cwd.to_str().map(own_spelling);
            }
            answer.rescanned = parsed.rescan_reason.is_some();
            answer.facts = facts;
            answer.checkpoint = Some(cursor.checkpoint());
            answer.has_more = cursor.has_more();
        }
        // Only a file that is not there is gone; a read the system refused
        // is a failure, never a disappearance (D-35).
        Err(crate::SessionError::Io { source, .. }) => {
            let missing = source
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound);
            answer.error = Some(
                if missing {
                    "session_file_missing"
                } else {
                    "session_unreadable"
                }
                .to_owned(),
            );
        }
        Err(crate::SessionError::SessionFileMissing) => {
            answer.error = Some("session_file_missing".to_owned());
        }
        Err(crate::SessionError::Capacity { .. }) => {
            answer.error = Some("session_capacity".to_owned());
        }
        Err(crate::SessionError::InMotion(reason)) => answer.error = Some(reason.to_owned()),
        Err(_) => answer.error = Some("session_unreadable".to_owned()),
    }
    answer
}

/// [`crate::inside_session_root`] for one agent, as a read answer's error.
fn inside_root(
    accounts: &Accounts,
    agent: crate::Agent,
    path: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    crate::inside_session_root(accounts, &[agent], path).map_err(|refusal| {
        match refusal {
            crate::RootRefusal::Unsupported => "session_kind_unsupported",
            crate::RootRefusal::Outside => "links_session_outside_roots",
            crate::RootRefusal::Missing => "session_file_missing",
            crate::RootRefusal::Unreadable => "session_unreadable",
        }
        .to_owned()
    })
}
