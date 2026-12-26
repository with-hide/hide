//! What the hook keeps of the pane's plan and mission between events (PRD
//! hide-plan D-14, D-15, D-30).
//!
//! The core hands a small summary ([`PlanContext`]) with the answer to the
//! prompt hook's letter pull and with every `hide task` command's answer;
//! the hook or the CLI writes it to the pane's record here. The prompt hook
//! turns it into one line of session context ([`hint`]), and the pre-tool
//! hook reads only this record to refuse the three things a plan or a
//! mission rules out ([`refusal`]): a tool call never asks the core.
//!
//! A pane with no record is not a Hide pane as far as this module knows, and
//! gets neither a line nor a refusal. A record of another session than the
//! call's is ignored, so a new session in a reused pane starts clean.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::guardrails::Action;
use crate::guardrails::host::{Host, HostCall, host_call};
use hide_shell::{command_words, shell_line};

/// The record's version; one of another version is not read.
const RECORD_VERSION: u32 = 1;
/// The largest record read. A summary is a few hundred bytes.
const RECORD_LIMIT: u64 = 16 * 1024;
/// A plan not updated for this long gets the command that updates it on
/// the hint (D-14).
pub const STALE_AFTER_MS: u64 = 30 * 60 * 1000;

/// The summary the core sends: fixed and small, the same shape on every
/// path that carries it (`contracts/delivery-envelope.json`, `plan_context`).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlanContext {
    /// The session's own plan, absent when it has none.
    pub plan: Option<PlanSummary>,
    /// The mission node this session works on as a worker.
    pub mission: Option<MissionWork>,
    /// The mission this session conducts.
    pub conductor: Option<ConductorWork>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSummary {
    /// `approved` or `proposed`.
    pub review: String,
    pub current: Option<StepName>,
    pub next: Option<StepName>,
    pub done: u32,
    pub total: u32,
    pub finished: bool,
    pub updated_at_unix_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StepName {
    pub key: String,
    pub title: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MissionWork {
    pub mission: String,
    pub node: String,
    /// `pr` or `merge`: a `pr` mission's worker never merges (D-15).
    pub scope: String,
    /// The node's own criteria, or its title when it has none.
    pub range: String,
    /// `worker`, or `checker` for an agent bound to one of the node's
    /// reviews or verifications (PRD mission-map-git-criteria B5). A
    /// summary from before checkers is a worker's.
    #[serde(default = "worker_role")]
    pub role: String,
    /// The checker's line, `review` or `verify`.
    #[serde(default)]
    pub line: Option<String>,
    /// How far the node's finish lines are (B22); none for a mission made
    /// before them, or a summary from a core before them.
    #[serde(default)]
    pub criteria: Option<CriteriaLeft>,
}

fn worker_role() -> String {
    "worker".to_owned()
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CriteriaLeft {
    pub met: u32,
    pub total: u32,
    /// The keys of the lines left, in the node's order.
    pub left: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConductorWork {
    pub mission: String,
    pub done: u32,
    pub nodes: u32,
    pub working: u32,
    pub letters: u32,
    pub decision: bool,
    /// The nodes whose worker reported them done while lines are left
    /// (B22); none in a summary from a core before them.
    #[serde(default)]
    pub unmet: Vec<String>,
}

impl PlanContext {
    pub fn proposed(&self) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|plan| plan.review == "proposed" && !plan.finished)
    }

    /// The kinds of call [`refusal`] could refuse under it.
    pub fn bounds(&self) -> Bounds {
        Bounds {
            write: self.proposed(),
            shell: self.proposed() || self.mission.is_some(),
        }
    }
}

/// The kinds of call a pane's plan or mission could refuse.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Bounds {
    pub write: bool,
    pub shell: bool,
}

#[derive(Debug, Deserialize, Serialize)]
struct Record {
    version: u32,
    /// The native session the summary is for.
    session: String,
    /// [`PlanContext::bounds`], which a script reads here before it asks the
    /// helper about a call, so it holds no copy of the rule. A script that
    /// finds no such word, as in a record of an older `hide`, asks.
    #[serde(default)]
    bounds: Bounds,
    context: PlanContext,
}

/// Where the pane's record lives, under Hide's own directory. A state route
/// that does not resolve is that error, so a hook writes no plan record into
/// another daemon's folder (engineering rule 4).
pub fn record_path(home: &Path, pane_id: &str) -> std::io::Result<PathBuf> {
    Ok(crate::route::pane_file(
        &crate::route::pane_records(home)?.join("plans"),
        pane_id,
    ))
}

/// Writes the pane's record whole, private to the account.
pub fn write(
    home: &Path,
    pane_id: &str,
    session: &str,
    context: &PlanContext,
) -> std::io::Result<()> {
    let path = record_path(home, pane_id)?;
    if let Some(parent) = path.parent() {
        hide_platform::fs::private::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec(&Record {
        version: RECORD_VERSION,
        session: session.to_owned(),
        bounds: context.bounds(),
        context: context.clone(),
    })?;
    hide_platform::fs::atomic::write_file(&path, &bytes, hide_platform::fs::Access::Private)
        .map(|_| ())
}

/// The pane's record for `session`, if the hook wrote one for it.
pub fn read(home: &Path, pane_id: &str, session: Option<&str>) -> Option<PlanContext> {
    use std::io::Read;
    let file = std::fs::File::open(record_path(home, pane_id).ok()?).ok()?;
    let mut bytes = Vec::new();
    file.take(RECORD_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > RECORD_LIMIT {
        return None;
    }
    let record: Record = serde_json::from_slice(&bytes).ok()?;
    (record.version == RECORD_VERSION && session.is_none_or(|session| session == record.session))
        .then_some(record.context)
}

/// How long ago, in the words the hint uses.
fn elapsed(since: u64, now: u64) -> String {
    let minutes = now.saturating_sub(since) / 60_000;
    match minutes {
        0 => "updated just now".to_owned(),
        1..=59 => format!("updated {minutes} min ago"),
        _ => format!("updated {} h ago", minutes / 60),
    }
}

/// The session context the prompt hook adds for `context` at `now`: one
/// line for the plan, one for the mission node or the mission conducted,
/// and nothing for a pane with neither (B17, B18). A finished plan stops
/// its line (B9).
pub fn hint(context: &PlanContext, now: u64) -> Option<String> {
    let mut lines = Vec::new();
    if let Some(plan) = context.plan.as_ref().filter(|plan| !plan.finished) {
        let mut line = format!(
            "Task: now {}",
            plan.current
                .as_ref()
                .map_or("-", |step| step.title.as_str())
        );
        line.push_str(&format!(" ({}/{})", plan.done, plan.total));
        if let Some(next) = &plan.next {
            line.push_str(&format!(" · next {}", next.title));
        }
        line.push_str(&format!(" · {}", elapsed(plan.updated_at_unix_ms, now)));
        lines.push(line);
        if context.proposed() {
            lines.push(
                "The task's steps wait for the operator's review: writing files, git commit and git push are blocked until the operator answers in the conversation. If they approve, run hide task approve; if they ask for changes, send the revised steps with hide task set --inline '<plan>' --ask rather than a file; if they say not to, run hide task drop.".to_owned(),
            );
        } else if now.saturating_sub(plan.updated_at_unix_ms) > STALE_AFTER_MS {
            let key = plan
                .current
                .as_ref()
                .map_or("<key>", |step| step.key.as_str());
            lines.push(format!(
                "Mark a finished step with `hide task node {key} --status done` and the step you are on with `--status working`."
            ));
        }
    }
    if let Some(work) = &context.mission {
        let checker = work.role == "checker";
        let mut line = if checker {
            format!(
                "Mission {} · checking node {} ({}) · range {}",
                work.mission,
                work.node,
                work.line.as_deref().unwrap_or("review"),
                work.range
            )
        } else {
            format!(
                "Mission {} · node {} · range {}",
                work.mission, work.node, work.range
            )
        };
        if let Some(criteria) = &work.criteria {
            line.push_str(&format!(" · criteria {}/{}", criteria.met, criteria.total));
            if !criteria.left.is_empty() {
                line.push_str(&format!(" · left: {}", criteria.left.join(", ")));
            }
        }
        if work.scope == "pr" {
            line.push_str(" · no merging");
        }
        line.push_str(" · no starting agents");
        lines.push(line);
        if checker {
            lines.push(format!(
                "Record your verdict with `hide mission record {} {} --pass|--fail --evidence <every finding, graded>`: your record is your answer, send your Conductor no letter about it.",
                work.node,
                work.line.as_deref().unwrap_or("review")
            ));
        } else if work
            .criteria
            .as_ref()
            .is_some_and(|criteria| !criteria.left.is_empty())
        {
            lines.push(format!(
                "Record each of your lines when it is done: `hide mission record {} <line> --pass|--fail --evidence <one line>`, the check line with `--commit <sha>` it ran on.",
                work.node
            ));
        }
    }
    if let Some(conductor) = &context.conductor {
        let mut line = format!(
            "Mission {}/{} · working {} · letters {} · decision waiting: {}",
            conductor.done,
            conductor.nodes,
            conductor.working,
            conductor.letters,
            if conductor.decision { "yes" } else { "no" }
        );
        if !conductor.unmet.is_empty() {
            line.push_str(&format!(
                " · reported with lines left: {}",
                conductor.unmet.join(", ")
            ));
        }
        lines.push(line);
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Which of the three refusals a call meets (D-15).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    /// A file write, `git commit` or `git push` while the plan waits for
    /// the operator's review.
    ProposedPlan,
    /// A merge (`gh pr merge`, `glab mr merge`, a merge through the host's
    /// API or a push option that arms one) by a worker of a mission that
    /// goes up to pull requests, on the host the call names.
    MissionMerge(Host),
    /// `git push --force*` or `git rebase` by an agent of a mission node,
    /// whose checked commit has to stay the one checked. Outside a mission
    /// the project's guardrails alone judge these.
    HistoryRewrite,
}

impl Refused {
    pub fn code(self) -> &'static str {
        match self {
            Self::ProposedPlan => "plan_proposed",
            Self::MissionMerge(_) => "mission_merge",
            Self::HistoryRewrite => "history_rewrite",
        }
    }

    /// The one line the agent reads, in its runtime's deny shape.
    pub fn reason(self) -> &'static str {
        match self {
            Self::ProposedPlan => {
                "Not run: the task's steps are waiting for the operator's review (run hide task approve once they answer). Reading and looking around still run; write, commit and push wait for the operator's answer. Revised steps go up with hide task set --inline '<plan>' --ask."
            }
            Self::MissionMerge(Host::GitHub) => {
                "Not run: this mission goes up to pull requests, so its workers do not merge. Report the pull request to the Conductor; the operator merges."
            }
            Self::MissionMerge(Host::GitLab) => {
                "Not run: this mission goes up to merge requests, so its workers do not merge. Report the merge request to the Conductor; the operator merges."
            }
            Self::HistoryRewrite => {
                "Not run: an agent of a mission does not force push or rebase, so the commit its node was checked on stays the one checked. Do not replace it with another command; tell the Conductor what you needed and wait for its answer."
            }
        }
    }
}

/// One refusal, as one line in the guard's log: which rule, the runtime and
/// the pane; never the command.
pub fn record_refusal(home: &Path, runtime: &str, pane: &str, refused: Refused) {
    let line = serde_json::json!({
        "component": "plans",
        "kind": "plan.refused",
        "rule": refused.code(),
        "runtime": runtime,
        "pane": pane,
        "at_unix_ms": crate::hook_log::now_ms(),
    })
    .to_string();
    crate::hook_log::append(home, &line);
}

/// The refusal `action` meets under `context`, if any. Reading, searching
/// and every other shell command run (D-15).
pub fn refusal(context: &PlanContext, action: &Action) -> Option<Refused> {
    let proposed = context.proposed();
    let merge_barred = context
        .mission
        .as_ref()
        .is_some_and(|work| work.scope == "pr");
    let rewrite_barred = context.mission.is_some();
    match action {
        Action::Write(_) | Action::Rewrite(_) | Action::UnreadWrite if proposed => {
            Some(Refused::ProposedPlan)
        }
        Action::Shell { command, syntax } => {
            shell(command, *syntax, proposed, merge_barred, rewrite_barred)
        }
        _ => None,
    }
}

/// The subcommand and its arguments of a `git` call, after Git's own
/// options.
fn git_subcommand(args: &[String]) -> Option<(&str, &[String])> {
    let mut at = 0;
    while let Some(arg) = args.get(at) {
        match arg.as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--exec-path"
            | "--config-env" | "--super-prefix" => at += 2,
            other if other.starts_with('-') => at += 1,
            _ => break,
        }
    }
    Some((args.get(at)?.as_str(), &args[at + 1..]))
}

fn shell(
    command: &str,
    syntax: hide_shell::Syntax,
    proposed: bool,
    merge_barred: bool,
    rewrite_barred: bool,
) -> Option<Refused> {
    let line = shell_line(command, syntax);
    for words in &line.commands {
        let words = command_words(words, true);
        let Some((first, args)) = words.split_first() else {
            continue;
        };
        let program = syntax.program(first);
        if merge_barred && let Some(HostCall::Merge { host, .. }) = host_call(&program, args) {
            return Some(Refused::MissionMerge(host));
        }
        if program != "git" {
            continue;
        }
        let Some((subcommand, rest)) = git_subcommand(args) else {
            continue;
        };
        let force = rest.iter().any(|arg| {
            arg.starts_with("--force")
                || (arg.starts_with('-') && !arg.starts_with("--") && arg[1..].contains('f'))
                || (arg.starts_with('+') && arg.len() > 1)
        });
        match subcommand {
            "push" if rewrite_barred && force => return Some(Refused::HistoryRewrite),
            "rebase"
                if rewrite_barred
                    && !rest
                        .iter()
                        .any(|arg| matches!(arg.as_str(), "--abort" | "--quit")) =>
            {
                return Some(Refused::HistoryRewrite);
            }
            "commit" | "push" if proposed => return Some(Refused::ProposedPlan),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(review: &str, updated: u64) -> PlanSummary {
        PlanSummary {
            review: review.to_owned(),
            current: Some(StepName {
                key: "core".into(),
                title: "Core events".into(),
            }),
            next: Some(StepName {
                key: "web".into(),
                title: "Web map".into(),
            }),
            done: 1,
            total: 4,
            finished: false,
            updated_at_unix_ms: updated,
        }
    }

    fn shell_action(command: &str) -> Action {
        Action::Shell {
            command: command.to_owned(),
            syntax: hide_shell::Syntax::Posix,
        }
    }

    #[test]
    fn a_record_says_which_kinds_of_call_its_plan_or_mission_could_refuse() {
        let kinds = |write, shell| Bounds { write, shell };
        assert_eq!(PlanContext::default().bounds(), kinds(false, false));
        for (review, bounds) in [
            ("approved", kinds(false, false)),
            ("proposed", kinds(true, true)),
        ] {
            let context = PlanContext {
                plan: Some(plan(review, 0)),
                ..PlanContext::default()
            };
            assert_eq!(context.bounds(), bounds, "{review}");
        }
        // A mission refuses its worker commands alone.
        assert_eq!(
            mission_agent("merge", "worker").bounds(),
            kinds(false, true)
        );
    }

    #[test]
    fn a_proposed_plan_refuses_writes_commits_and_pushes_and_lets_reading_run() {
        let context = PlanContext {
            plan: Some(plan("proposed", 0)),
            ..PlanContext::default()
        };
        for write in [
            Action::Write(vec!["src/main.rs".into()]),
            Action::Rewrite(vec!["src/**".into()]),
            Action::UnreadWrite,
        ] {
            assert_eq!(refusal(&context, &write), Some(Refused::ProposedPlan));
        }
        assert_eq!(
            refusal(&context, &shell_action("cd repo && git commit -m 'x'")),
            Some(Refused::ProposedPlan)
        );
        assert_eq!(
            refusal(&context, &shell_action("git -C repo push origin HEAD")),
            Some(Refused::ProposedPlan)
        );
        for allowed in ["git status", "rg plan src", "cat README.md", "git log -3"] {
            assert_eq!(refusal(&context, &shell_action(allowed)), None, "{allowed}");
        }
        assert_eq!(refusal(&context, &Action::Read(vec!["a".into()])), None);
    }

    fn mission_agent(scope: &str, role: &str) -> PlanContext {
        PlanContext {
            mission: Some(MissionWork {
                mission: "m1".into(),
                node: "core".into(),
                scope: scope.into(),
                range: "up to the PR".into(),
                role: role.into(),
                line: None,
                criteria: None,
            }),
            ..PlanContext::default()
        }
    }

    const REWRITES: [&str; 5] = [
        "git push --force origin b",
        "git push -f",
        "git push --force-with-lease",
        "git push origin +b",
        "git rebase main",
    ];

    /// A user's agent asked to rebase was refused in every Hide pane and
    /// merged the base instead; outside a mission a rebase or a force push
    /// is the operator's call and the project's guardrails alone judge it.
    #[test]
    fn outside_a_mission_a_rebase_or_force_push_runs() {
        let approved = PlanContext {
            plan: Some(plan("approved", 0)),
            ..PlanContext::default()
        };
        for context in [&approved, &PlanContext::default()] {
            for rewrite in REWRITES {
                assert_eq!(refusal(context, &shell_action(rewrite)), None, "{rewrite}");
            }
        }
        assert_eq!(
            refusal(&approved, &shell_action("git commit -m x && git push")),
            None
        );
    }

    #[test]
    fn a_mission_agent_is_refused_a_rebase_or_force_push() {
        for context in [
            mission_agent("pr", "worker"),
            mission_agent("merge", "worker"),
            mission_agent("pr", "checker"),
        ] {
            for rewrite in REWRITES {
                assert_eq!(
                    refusal(&context, &shell_action(rewrite)),
                    Some(Refused::HistoryRewrite),
                    "{rewrite}"
                );
            }
            assert_eq!(refusal(&context, &shell_action("git rebase --abort")), None);
        }
    }

    /// The refusal names no other command to run in its place: a reason
    /// that offered one was followed over the operator's own request.
    #[test]
    fn no_refusal_offers_another_command_in_its_place() {
        for refused in [
            Refused::ProposedPlan,
            Refused::MissionMerge(Host::GitHub),
            Refused::MissionMerge(Host::GitLab),
            Refused::HistoryRewrite,
        ] {
            let reason = refused.reason();
            assert!(!reason.contains("instead"), "{reason}");
        }
    }

    #[test]
    fn only_a_pr_scope_worker_is_refused_a_merge() {
        let worker = |scope: &str| mission_agent(scope, "worker");
        assert_eq!(
            refusal(&worker("pr"), &shell_action("gh pr merge 12 --squash")),
            Some(Refused::MissionMerge(Host::GitHub))
        );
        assert_eq!(
            refusal(&worker("merge"), &shell_action("gh pr merge 12")),
            None
        );
        assert_eq!(refusal(&worker("pr"), &shell_action("gh pr view 12")), None);
    }

    /// The merge bar reads a call as the project guardrails do
    /// (`guardrails::host`): the `-R` and `--repo` forms, `glab`, a merge
    /// through the host's API and a push option that arms one, in both
    /// shell syntaxes and from every runtime's shell tool.
    #[test]
    fn a_pr_scope_worker_is_refused_every_form_of_a_merge_on_either_host() {
        let worker = mission_agent("pr", "worker");
        let judged = |command: &str, syntax| {
            refusal(
                &worker,
                &Action::Shell {
                    command: command.to_owned(),
                    syntax,
                },
            )
        };
        let github = [
            "gh -R owner/repo pr merge 12",
            "gh --repo owner/repo pr merge 12",
            "gh --repo=owner/repo pr merge 12 --auto",
            "gh pr -R owner/repo merge",
            "gh api -X PUT repos/owner/repo/pulls/12/merge",
            "gh api --method=PUT repos/owner/repo/pulls/12/merge",
        ];
        let gitlab = [
            "glab mr merge 3",
            "glab mr accept 3",
            "glab mr merge -R group/sub/app 3",
            "glab mr --repo group/app merge 3",
            "glab api -X PUT projects/89295207/merge_requests/3/merge",
            "glab mr create --fill --auto-merge",
            "glab mr new --fill --auto-merge",
            "git push -o merge_request.auto_merge origin m91/guards",
            "git push --push-option=mr.merge_when_pipeline_succeeds",
            "git -c push.pushOption=merge_request.auto_merge push",
            "glab mr --sha abc merge 3",
            "git --config-env=push.pushOption=OPT push",
            "git config push.pushOption merge_request.auto_merge get",
            "git -c \"$key=merge_request.auto_merge\" push",
            "glab api -XPUT --method=GET projects/1/merge_requests/3/merge",
        ];
        for syntax in [hide_shell::Syntax::Posix, hide_shell::Syntax::PowerShell] {
            for (host, commands) in [(Host::GitHub, &github[..]), (Host::GitLab, &gitlab[..])] {
                for command in commands {
                    assert_eq!(
                        judged(command, syntax),
                        Some(Refused::MissionMerge(host)),
                        "{command} ({syntax:?})"
                    );
                }
            }
            for command in [
                "gh pr create --fill",
                "gh api repos/owner/repo/pulls/12/merge",
                "glab mr create --fill",
                "glab mr view 3",
                "glab mr checkout 3",
                "git push -o merge_request.create origin m91/guards",
                "glab mr create -t x -d --auto-merge",
                "glab mr --title merge create -t x",
                "git -c push.pushOption=merge_request.auto_merge status",
                "git config get push.pushOption",
                "glab api --method GET projects/1/merge_requests/3/merge",
            ] {
                assert_eq!(judged(command, syntax), None, "{command} ({syntax:?})");
            }
        }
        assert_eq!(
            refusal(&worker, &shell_action("command -v glab mr merge 3")),
            None
        );
        for command in ["command -- glab mr merge 3", "env -u NAME gh pr merge 12"] {
            assert!(
                matches!(
                    refusal(&worker, &shell_action(command)),
                    Some(Refused::MissionMerge(_))
                ),
                "{command}"
            );
        }
        for command in ["gh -R owner/repo pr merge 12", "glab mr merge 3"] {
            for (runtime, action) in crate::guardrails::payload::every_runtimes_shell_call(command)
            {
                assert!(
                    matches!(refusal(&worker, &action), Some(Refused::MissionMerge(_))),
                    "{command} ({runtime})"
                );
            }
        }
        // A mission that goes through the merge lets its worker merge.
        assert_eq!(
            refusal(
                &mission_agent("merge", "worker"),
                &shell_action("glab mr merge 3")
            ),
            None
        );
        assert!(
            Refused::MissionMerge(Host::GitLab)
                .reason()
                .contains("Report the merge request to the Conductor")
        );
    }

    /// with-hide/hide-private#576: Claude Code's PowerShell tool call is
    /// judged, read as PowerShell reads it, command names without case.
    #[test]
    fn a_powershell_call_meets_the_same_refusals() {
        let proposed = PlanContext {
            plan: Some(plan("proposed", 0)),
            ..PlanContext::default()
        };
        let payload = |command: &str| {
            serde_json::json!({
                "cwd": "/r",
                "tool_name": "PowerShell",
                "tool_input": { "command": command },
            })
            .to_string()
        };
        let judged = |context: &PlanContext, command: &str| {
            let call = crate::guardrails::payload::read_hook(
                payload(command).as_bytes(),
                false,
                hide_agent_adapter::HookDialect::ClaudeCode,
            )
            .expect("a PowerShell call is read");
            refusal(context, &call.action)
        };
        assert_eq!(
            judged(&proposed, r"Set-Location .\repo; Git commit -m 'x'"),
            Some(Refused::ProposedPlan)
        );
        assert_eq!(
            judged(
                &mission_agent("pr", "worker"),
                "GIT.EXE push --force origin x"
            ),
            Some(Refused::HistoryRewrite)
        );
        assert_eq!(
            judged(&PlanContext::default(), "GIT.EXE push --force origin x"),
            None
        );
        assert_eq!(
            judged(&proposed, "$r = git commit -m x"),
            Some(Refused::ProposedPlan)
        );
        assert_eq!(judged(&proposed, "Get-Content README.md"), None);
        // A line PowerShell refuses to parse runs, as it does today.
        assert_eq!(judged(&proposed, "git commit -m 'x"), None);
    }

    #[test]
    fn the_hint_names_the_current_and_next_step_and_adds_the_update_command_when_stale() {
        let fresh = PlanContext {
            plan: Some(plan("approved", 0)),
            ..PlanContext::default()
        };
        assert_eq!(
            hint(&fresh, 5 * 60_000).unwrap(),
            "Task: now Core events (1/4) · next Web map · updated 5 min ago"
        );
        let stale = hint(&fresh, 31 * 60_000).unwrap();
        assert!(
            stale.ends_with(
                "`hide task node core --status done` and the step you are on with `--status working`."
            ),
            "{stale}"
        );
        let mut finished = plan("approved", 0);
        finished.finished = true;
        let done = PlanContext {
            plan: Some(finished),
            ..PlanContext::default()
        };
        assert_eq!(hint(&done, 0), None);
        assert_eq!(hint(&PlanContext::default(), 0), None);
    }

    /// The hook's line and refusals for each summary the core sends
    /// (`contracts/delivery-envelope.json`, `plan_context`).
    #[test]
    fn the_hint_and_refusals_match_the_delivery_envelope_contract() {
        let contract: serde_json::Value =
            serde_json::from_str(include_str!("../../contracts/delivery-envelope.json")).unwrap();
        for example in contract["plan_context"]["examples"].as_array().unwrap() {
            let name = &example["name"];
            let context: PlanContext =
                serde_json::from_value(example["context"].clone()).expect("the fixed shape");
            assert_eq!(
                serde_json::to_value(&context).unwrap(),
                example["context"],
                "{name}"
            );
            let now = example["now_unix_ms"].as_u64().unwrap();
            assert_eq!(
                hint(&context, now).as_deref(),
                example["hint"].as_str(),
                "{name}"
            );
            for call in example["commands"].as_array().unwrap() {
                let input = call["input"].as_str().unwrap().to_owned();
                let action = match call["tool"].as_str().unwrap() {
                    "shell" => Action::Shell {
                        command: input,
                        syntax: hide_shell::Syntax::Posix,
                    },
                    "write" => Action::Write(vec![input]),
                    other => panic!("unknown tool {other}"),
                };
                assert_eq!(
                    refusal(&context, &action).map(Refused::code),
                    call["refused"].as_str(),
                    "{name}: {action:?}"
                );
            }
        }
    }

    #[test]
    fn a_record_is_read_back_only_for_its_own_session() {
        let home = tempfile::tempdir().unwrap();
        let context = PlanContext {
            plan: Some(plan("proposed", 7)),
            ..PlanContext::default()
        };
        write(home.path(), "w1:p2", "session-a", &context).unwrap();
        assert_eq!(
            read(home.path(), "w1:p2", Some("session-a")),
            Some(context.clone())
        );
        assert_eq!(read(home.path(), "w1:p2", None), Some(context));
        assert_eq!(read(home.path(), "w1:p2", Some("session-b")), None);
        assert_eq!(read(home.path(), "w9:p9", None), None);
    }

    /// A summary from a core before node criteria, as its letter pull sent
    /// it and as the hook saved it then, still reads, with the same lines:
    /// a worker's without criteria, a Conductor's with no node listed.
    #[test]
    fn a_summary_from_before_node_criteria_still_reads_and_hints_as_before() {
        let worker = serde_json::json!({"plan": null, "mission": {"mission": "mission-3", "node": "core", "scope": "pr", "range": "up to the PR; the operator merges"}, "conductor": null});
        let conductor = serde_json::json!({"plan": null, "mission": null, "conductor": {"mission": "mission-3", "done": 2, "nodes": 5, "working": 2, "letters": 1, "decision": true}});
        let read_worker: PlanContext = serde_json::from_value(worker.clone()).unwrap();
        let work = read_worker.mission.as_ref().unwrap();
        assert_eq!(
            (work.role.as_str(), &work.line, &work.criteria),
            ("worker", &None, &None)
        );
        assert_eq!(
            hint(&read_worker, 0).as_deref(),
            Some(
                "Mission mission-3 · node core · range up to the PR; the operator merges · no merging · no starting agents"
            )
        );
        let read_conductor: PlanContext = serde_json::from_value(conductor.clone()).unwrap();
        assert_eq!(
            read_conductor.conductor.as_ref().unwrap().unmet,
            Vec::<String>::new()
        );
        assert_eq!(
            hint(&read_conductor, 0).as_deref(),
            Some("Mission 2/5 · working 2 · letters 1 · decision waiting: yes")
        );
        // The record the hook wrote before the change.
        let home = tempfile::tempdir().unwrap();
        let path = record_path(home.path(), "w1:p2").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let saved = serde_json::json!({"version": 1, "session": "session-a", "context": worker});
        std::fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(
            read(home.path(), "w1:p2", Some("session-a")),
            Some(read_worker)
        );
    }
}
