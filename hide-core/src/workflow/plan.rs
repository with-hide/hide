//! A plan judged against the blueprint it replaces: the checks, in the
//! order a refusal names the first one that fails, and the new blueprint
//! with what changed.

use std::collections::{BTreeMap, BTreeSet};

use super::paths::check_paths_ordered;
use super::{Blueprint, NodePlan};
use crate::code_host::CodeHosts;
use crate::mission_criteria::{CheckKind, Criterion, CriterionKind};
use crate::mission_repos::{NODE_REPO_STAGE_LIMIT, RepoPlan, Repository};
use crate::missions::{
    CAP_LIMIT, DEPENDENCY_LIMIT, Delivery, GateInput, GateWhen, LINE_LIMIT, MissionScope,
    NODE_LIMIT, NodeInput, NodeKind, OPERATOR_MERGE_CHARS, PlanInput, Preset, STEP_CHARS,
    STEP_LIMIT, TITLE_LIMIT, TOUCH_LIMIT, check_worker, preset_row, takes_model, text_fault,
    valid_text,
};
use crate::model::InterfaceLanguage;
use crate::waits::WaitTarget;

/// What a replan reads of the run it replaces: its nodes in their order,
/// a key the run does not hold reading as planned with no lines. A book
/// read from disk may repeat a key: a node is found by its first record, as
/// the run finds it, while a started record of any of them keeps the key in
/// the plan.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct RunSummary {
    pub nodes: Vec<NodeRun>,
}

/// One node of the run, as a replan reads it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct NodeRun {
    pub key: String,
    /// Past planned, or planned with a worker, pull request or branch.
    pub started: bool,
    pub done: bool,
    /// The key and kind of each finish line the node holds, which the plan's
    /// lines are joined with (`mission_criteria::planned_lines`).
    pub lines: Vec<(String, CriterionKind)>,
    /// Its wait ran out, so a plan naming a span starts the wait over.
    pub wait_expired: bool,
}

impl RunSummary {
    fn node(&self, key: &str) -> Option<&NodeRun> {
        self.nodes.iter().find(|node| node.key == key)
    }

    pub(crate) fn started(&self, key: &str) -> bool {
        self.node(key).is_some_and(|node| node.started)
    }

    fn done(&self, key: &str) -> bool {
        self.node(key).is_some_and(|node| node.done)
    }

    fn wait_expired(&self, key: &str) -> bool {
        self.node(key).is_some_and(|node| node.wait_expired)
    }

    /// The keys of the finish lines `plan` gives its node after this plan,
    /// joined with the lines the run holds by the one rule the run applies
    /// (`mission_criteria::planned_lines`).
    fn line_keys(
        &self,
        plan: &NodePlan,
        with_check: bool,
        same_check: bool,
        gate_changed: bool,
    ) -> Vec<String> {
        let held: Vec<Criterion> = self
            .node(&plan.key)
            .map(|node| {
                node.lines
                    .iter()
                    .map(|(key, kind)| Criterion::new(key.clone(), *kind))
                    .collect()
            })
            .unwrap_or_default();
        crate::mission_criteria::planned_lines(&held, plan, with_check, same_check, gate_changed)
            .into_iter()
            .map(|line| line.key)
            .collect()
    }
}

/// What a plan is judged in besides the blueprint and the run: the mission's
/// repositories after it, whether it predates finish lines, the language a
/// preset's gate is written in, and the time a wait is counted from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlanContext<'a> {
    /// The home first, then the table the plan keeps
    /// (`Mission::repositories_with`), each path already read on the
    /// mission's machine: the module reads their keys and kinds only.
    pub repositories: &'a [Repository],
    /// The table the plan keeps besides the home (`Blueprint::repos`).
    pub table: &'a [RepoPlan],
    /// Made before node finish lines: none needed, and no gate.
    pub exempt: bool,
    pub language: InterfaceLanguage,
    pub now: u64,
}

/// A plan taken: the new blueprint, and what it changed of the one before.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Planned {
    pub blueprint: Blueprint,
    pub changes: Changes,
}

/// What a replan changed, which the run it replans resets: the nodes it
/// left out, the nodes whose gate it set anew (a new node's gate included),
/// the waits it starts over, and the repositories whose destination or
/// check command moved, by key (D-6, D-11).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Changes {
    pub removed: BTreeSet<String>,
    pub gates: BTreeSet<String>,
    pub waits: BTreeSet<String>,
    pub destinations: BTreeSet<String>,
    pub checks: BTreeSet<String>,
}

/// The repository a node of the plan works in, its first one: the one its
/// `repos` names first, else the home (D-4, D-19).
pub(crate) fn node_repository<'a>(
    repositories: &'a [Repository],
    keys: &[String],
) -> Option<&'a Repository> {
    match keys.first() {
        Some(key) => repositories.iter().find(|repo| repo.key == *key),
        None => repositories.first(),
    }
}

/// The repositories a node of the plan works in: the ones its entry names,
/// else the ones it had (D-19: one Hide recorded for its worker stands).
pub(crate) fn planned_repos(before: &Blueprint, node: &NodeInput) -> Vec<String> {
    match &node.repos {
        Some(repos) => repos.clone(),
        None => before
            .node(&node.key)
            .map(|was| was.repos.clone())
            .unwrap_or_default(),
    }
}

/// A node's repositories as the plan names them: within its kind's limit
/// (D-5, D-23), each once (D-13) and each one the mission read (D-3).
fn check_node_repos<'a>(
    node: &NodeInput,
    repos: &[String],
    repositories: &'a [Repository],
) -> Result<&'a Repository, String> {
    if repos.len() > NODE_REPO_STAGE_LIMIT {
        return Err(crate::coordination::refusal(
            "mission_repos_too_many",
            &format!("{}: at most {NODE_REPO_STAGE_LIMIT}", node.key),
        ));
    }
    for (index, key) in repos.iter().enumerate() {
        if repos[..index].contains(key) {
            return Err(crate::coordination::refusal(
                "mission_repo_twice",
                &format!("{}: {key} twice", node.key),
            ));
        }
        if !repositories.iter().any(|repo| repo.key == *key) {
            return Err(crate::coordination::refusal(
                "mission_repo_unknown",
                &format!("{key}: not read"),
            ));
        }
    }
    node_repository(repositories, repos).ok_or_else(|| "mission_repo_unknown".to_owned())
}

/// Refuses a text of the plan `text_fault` finds wrong, by its name.
fn check_text(name: &str, value: Option<&str>, limit: usize) -> Result<(), String> {
    match value.and_then(|value| text_fault(value, limit)) {
        Some(fault) => Err(crate::coordination::refusal(
            "mission_text_invalid",
            &format!("{name} {fault}"),
        )),
        None => Ok(()),
    }
}

/// A node's words and lists within their limits, each refusal naming the
/// node and what of it is wrong (with-hide/hide#4468).
fn check_node_texts(node: &NodeInput) -> Result<(), String> {
    let key = &node.key;
    check_text(&format!("{key}: title"), Some(&node.title), TITLE_LIMIT)?;
    for (at, line) in node.criteria.iter().enumerate() {
        check_text(
            &format!("{key}: criteria {}", at + 1),
            Some(line),
            LINE_LIMIT,
        )?;
    }
    check_text(
        &format!("{key}: change"),
        node.change.as_deref(),
        LINE_LIMIT,
    )?;
    for (list, count, limit) in [
        ("depends_on", node.depends_on.len(), DEPENDENCY_LIMIT),
        ("issues", node.issues.len(), TOUCH_LIMIT),
        ("paths", node.paths.len(), TOUCH_LIMIT),
    ] {
        if count > limit {
            return Err(crate::coordination::refusal(
                "mission_text_invalid",
                &format!("{key}: {list} has {count} entries, at most {limit}"),
            ));
        }
    }
    for (at, path) in node.paths.iter().enumerate() {
        check_text(&format!("{key}: paths {}", at + 1), Some(path), LINE_LIMIT)?;
    }
    Ok(())
}

/// The blueprint `input` makes of `before`, the blueprint of a run that
/// stands as `run`, or why it is refused. A plan replaces the one before it
/// whole: a node keeps its run while its key stays, a planned node left out
/// goes, and a node that already ran must be dropped first rather than
/// vanish.
pub(crate) fn plan(
    before: &Blueprint,
    run: &RunSummary,
    input: &PlanInput,
    context: &PlanContext,
) -> Result<Planned, String> {
    if input.nodes.len() > NODE_LIMIT {
        return Err("mission_too_many_nodes".into());
    }
    check_text("plan.title", input.title.as_deref(), TITLE_LIMIT)?;
    check_text("plan.github", input.github.as_deref(), TITLE_LIMIT)?;
    check_text("plan.check", input.check.as_deref(), LINE_LIMIT)?;
    check_text(
        "plan.strength_why",
        input.strength_why.as_deref(),
        LINE_LIMIT,
    )?;
    if input
        .destination
        .as_deref()
        .is_some_and(|branch| !valid_destination(branch))
    {
        return Err("mission_destination_invalid".into());
    }
    // A plain folder has no branch to send results to (with-hide/hide#2478).
    let home = context.repositories.first().ok_or("mission_repo_unknown")?;
    if !home.git && input.destination.is_some() {
        return Err("mission_needs_git".into());
    }
    if input
        .repos
        .values()
        .filter_map(|repo| repo.destination.as_deref())
        .any(|branch| !valid_destination(branch))
    {
        return Err("mission_destination_invalid".into());
    }
    for (key, repo) in &input.repos {
        check_text(
            &format!("plan.repos.{key}.check"),
            repo.check.as_deref(),
            LINE_LIMIT,
        )?;
        check_text(
            &format!("plan.repos.{key}.path"),
            repo.path.as_deref(),
            LINE_LIMIT,
        )?;
    }
    if input.cap.is_some_and(|cap| !(1..=CAP_LIMIT).contains(&cap)) {
        return Err("mission_cap_out_of_range".into());
    }
    let mut keys = BTreeSet::new();
    for node in &input.nodes {
        if crate::dag::admit_key(&mut keys, &node.key).is_err() {
            return Err("mission_node_key_invalid".into());
        }
        check_node_texts(node)?;
        check_node_kind(node)?;
        let repository =
            check_node_repos(node, &planned_repos(before, node), context.repositories)?;
        // A code node works on a branch and a waiting node waits on a pull
        // request or a branch; a plain folder has neither, so a node there
        // is a general node, working in the folder itself
        // (with-hide/hide#2478), unless its `repos` names a repository (D-4).
        // A wait on another mission or its node needs no branch.
        let book_wait = node.kind() == NodeKind::Wait
            && node
                .wait
                .as_ref()
                .is_some_and(|wait| wait.mission.is_some());
        if !repository.git && node.kind() != NodeKind::General && !book_wait {
            return Err(crate::coordination::refusal("mission_needs_git", &node.key));
        }
        if node.criteria.len() > crate::mission_criteria::OWN_LIMIT {
            return Err(crate::coordination::refusal(
                "mission_criteria_too_many",
                &node.key,
            ));
        }
        if node.criteria.is_empty() && node.kind() != NodeKind::Wait && !context.exempt {
            return Err(crate::coordination::refusal(
                "mission_criteria_missing",
                &node.key,
            ));
        }
        if node.steps.as_ref().is_some_and(|steps| !valid_steps(steps)) {
            return Err(crate::coordination::refusal(
                "mission_steps_invalid",
                &node.key,
            ));
        }
        // An issue the runtime could not place is refused by its node, never
        // by its words, which may carry a credential (with-hide/hide#3466).
        if crate::mission_issues::placed(&node.issues, CodeHosts::STANDARD).is_none() {
            return Err(crate::coordination::refusal(
                "mission_issue_invalid",
                &node.key,
            ));
        }
        check_gate(before, run, node, context)?;
        check_operator_merge(before, input, node)?;
        check_checkers(node)?;
        if node.kind() == NodeKind::Change && node.delivery.is_none() {
            return Err("mission_delivery_required".into());
        }
        if node.kind() != NodeKind::Change && node.delivery.is_some() {
            return Err("mission_delivery_invalid".into());
        }
        if let Some(worker) = &node.worker {
            check_worker(
                &worker.agent,
                worker.model.as_deref(),
                worker.effort.as_deref(),
            )
            .map_err(|code| format!("mission_{code}"))?;
            // A worker that takes a model names one, so the map and the
            // start never read an empty choice; an agent that takes none
            // keeps `null` (PRD mission fixes (b)).
            if worker.model.is_none() && takes_model(&worker.agent) {
                return Err("mission_model_missing".into());
            }
        }
    }
    // A node stacks on one branch: its finish-line dependencies name one node.
    for node in &input.nodes {
        let mut by_line = node
            .depends_on
            .iter()
            .filter(|dependency| dependency.line.is_some())
            .map(|dependency| dependency.node.as_str());
        if let Some(first) = by_line.next()
            && by_line.any(|other| other != first)
        {
            return Err(crate::coordination::refusal(
                "mission_dependency_stack_split",
                &node.key,
            ));
        }
    }
    let edges = crate::dag::check_edges(&input.nodes);
    if let Err(crate::dag::Refusal::Unknown { node, dependency }) = &edges {
        return Err(crate::coordination::refusal(
            "mission_dependency_unknown",
            &format!("{node} → {dependency}"),
        ));
    }
    // Each node at most once, so the order is never longer than the plan.
    let mut ordered = BTreeSet::new();
    if input
        .merge_order
        .iter()
        .any(|key| !keys.contains(key.as_str()) || !ordered.insert(key.as_str()))
    {
        return Err("mission_dependency_unknown".into());
    }
    if edges.is_err() {
        return Err("mission_dependency_cycle".into());
    }
    // A stacked pull request merges after the one under it; a node the
    // order leaves out merges after every node it names
    // (`mission_landing::landing_order`).
    let merged_at = |key: &str| input.merge_order.iter().position(|named| named == key);
    for node in &input.nodes {
        if let Some(lower) = node
            .depends_on
            .iter()
            .find(|dependency| dependency.line.is_some())
            && let Some(upper) = merged_at(&node.key)
            && merged_at(&lower.node).is_none_or(|below| upper < below)
        {
            return Err(crate::coordination::refusal(
                "mission_merge_order_stack",
                &node.key,
            ));
        }
    }
    // A node that ran keeps its record; one that is gone from the plan must
    // be dropped first, so a replan cannot hide work that was done (B28).
    if run
        .nodes
        .iter()
        .any(|node| node.started && !keys.contains(node.key.as_str()))
    {
        return Err("mission_node_in_progress".into());
    }
    let mut changes = Changes::default();
    let check = input.check.clone().or_else(|| before.check.clone());
    // Each repository's check command, before and after: its own, else the
    // mission's (D-11). A repository new to the table had none before.
    let check_of = |table: &[RepoPlan], mission: &Option<String>, key: &str| {
        if key == home.key {
            return mission.clone();
        }
        table
            .iter()
            .find(|repo| repo.key == key)
            .and_then(|repo| repo.check.clone())
            .or_else(|| mission.clone())
    };
    for repo in context.repositories {
        if check_of(context.table, &check, &repo.key)
            != check_of(&before.repos, &before.check, &repo.key)
        {
            changes.checks.insert(repo.key.clone());
        }
    }
    let nodes: Vec<NodePlan> = input
        .nodes
        .iter()
        .map(|node| {
            let was = before.node(&node.key);
            let gate = match planned_gate(before, node, context) {
                Some(gate) => gate.into_iter().next().map(|gate| GateInput {
                    look: gate.look.trim().to_owned(),
                    ..gate
                }),
                None => was.and_then(|was| was.gate.clone()),
            };
            if gate != was.and_then(|was| was.gate.clone()) {
                changes.gates.insert(node.key.clone());
            }
            let (wait_target, wait_until_unix_ms, restarted) = plan_wait(
                was,
                node.wait.as_ref(),
                run.wait_expired(&node.key),
                context.now,
            );
            if restarted {
                changes.waits.insert(node.key.clone());
            }
            // Admitted above, so every issue is placed.
            let (issues, other_issues) =
                crate::mission_issues::placed(&node.issues, CodeHosts::STANDARD)
                    .unwrap_or_default();
            NodePlan {
                key: node.key.clone(),
                title: node.title.clone(),
                kind: node.kind(),
                preset: node.preset(),
                depends_on: node.depends_on.clone(),
                delivery: node.delivery,
                worker: node.worker.clone(),
                repos: planned_repos(before, node),
                criteria: node.criteria.clone(),
                // In the order the node's lines hold them, review first, so
                // the blueprint is the one its record reads back.
                checks: {
                    let mut checks = node.checks.clone();
                    checks.sort_by_key(|check| check.kind == CheckKind::Verify);
                    checks
                },
                gate,
                steps: match &node.steps {
                    Some(steps) => steps.iter().map(|step| step.trim().to_owned()).collect(),
                    None => was.map(|was| was.steps.clone()).unwrap_or_default(),
                },
                wait_target,
                wait_until_unix_ms,
                issues,
                other_issues,
                paths: node.paths.clone(),
                change: node
                    .change
                    .clone()
                    .or_else(|| was.and_then(|was| was.change.clone())),
                operator_merge: match &node.operator_merge {
                    Some(merge) => merge.as_deref().map(|why| why.trim().to_owned()),
                    None => was.and_then(|was| was.operator_merge.clone()),
                },
            }
        })
        .collect();
    changes.removed = before
        .nodes
        .iter()
        .filter(|node| !keys.contains(node.key.as_str()))
        .map(|node| node.key.clone())
        .collect();
    if input.destination.is_some() && input.destination != before.destination {
        changes.destinations.insert(home.key.clone());
    }
    for repo in context.table {
        if before
            .repo(&repo.key)
            .is_some_and(|was| was.root == repo.root && was.destination != repo.destination)
        {
            changes.destinations.insert(repo.key.clone());
        }
    }
    let after = Blueprint {
        title: input.title.clone().unwrap_or_else(|| before.title.clone()),
        scope: input.scope.unwrap_or(before.scope),
        destination: input
            .destination
            .clone()
            .or_else(|| before.destination.clone()),
        cap: input.cap.unwrap_or(before.cap),
        strength: input.strength.or(before.strength),
        github: input.github.clone().or_else(|| before.github.clone()),
        check,
        merge_order: input.merge_order.clone(),
        repos: context.table.to_vec(),
        nodes,
    };
    // A finish line a node waits on is one its node has after this plan.
    // Each lower node's lines are worked out once, however many nodes wait
    // on them.
    let mut held: BTreeMap<&str, Option<Vec<String>>> = BTreeMap::new();
    for node in &after.nodes {
        for dependency in &node.depends_on {
            let Some(line) = &dependency.line else {
                continue;
            };
            let keys = held.entry(dependency.node.as_str()).or_insert_with(|| {
                after.node(&dependency.node).map(|lower| {
                    let repo = node_repository(context.repositories, &lower.repos);
                    let runs = repo.is_some_and(|repo| {
                        check_of(context.table, &after.check, &repo.key).is_some()
                    });
                    run.line_keys(
                        lower,
                        runs && !context.exempt,
                        repo.is_none_or(|repo| !changes.checks.contains(&repo.key)),
                        changes.gates.contains(&lower.key),
                    )
                })
            });
            if !keys.as_ref().is_some_and(|keys| keys.contains(line)) {
                return Err(crate::coordination::refusal(
                    "mission_dependency_line_unknown",
                    &format!("{} → {dependency}", node.key),
                ));
            }
        }
    }
    check_paths_ordered(&after, run, context.repositories)?;
    Ok(Planned {
        blueprint: after,
        changes,
    })
}

impl crate::dag::Node for NodeInput {
    fn key(&self) -> &str {
        &self.key
    }
    fn depends_on(&self) -> impl Iterator<Item = &str> {
        self.depends_on
            .iter()
            .map(|dependency| dependency.node.as_str())
    }
}

/// Whether `branch` can name a destination: one line that Git takes as a
/// branch and never as an option, a range or a remote's copy, since Hide
/// reads `<branch>` and `origin/<branch>` itself.
fn valid_destination(branch: &str) -> bool {
    valid_text(branch, TITLE_LIMIT)
        && branch == branch.trim()
        && !branch.starts_with('-')
        && !branch.contains("..")
        && !branch.chars().any(char::is_whitespace)
        && !branch.starts_with("origin/")
        && branch != "HEAD"
}

/// A node's steps: at most `STEP_LIMIT`, each one line of text.
fn valid_steps(steps: &[String]) -> bool {
    steps.len() <= STEP_LIMIT
        && steps.iter().all(|step| {
            let step = step.trim();
            !step.is_empty()
                && step.chars().count() <= STEP_CHARS
                && !step.chars().any(char::is_control)
        })
}

/// A node's gate as the plan names it (PRD mission-human-gate D-13, D-15):
/// at most one, one line of at most `GATE_CHARS` characters, and none on a
/// node already done, whose work the operator can no longer look at before
/// it finishes; a mission made before node criteria gates nothing, so it
/// takes none.
///
/// A start gate (PRD node-presets D-06) asks before the node's worker is
/// bound, so a plan cannot put one on a node that already started
/// (`mission_gate_node_started`), whether it names it or the node's preset
/// brings it.
///
/// The step a gate looks after (`after`) is one of the node's steps after
/// the plan, on an end gate only (`mission_gate_after_invalid`), so a plan
/// that cuts the steps below a gate it keeps is refused as well, unless the
/// node is done and its gate can no longer change.
fn check_gate(
    before: &Blueprint,
    run: &RunSummary,
    node: &NodeInput,
    context: &PlanContext,
) -> Result<(), String> {
    let refused = |code: &str| Err(crate::coordination::refusal(code, &node.key));
    let was = before.node(&node.key);
    // The step a gate looks after is one of the steps the node has after
    // this plan, whether the plan names the gate or keeps the one it has.
    let steps = node
        .steps
        .as_ref()
        .map(Vec::len)
        .or(was.map(|was| was.steps.len()))
        .unwrap_or(0);
    let past_steps =
        |after: u32| after == 0 || usize::try_from(after).map_or(true, |after| after > steps);
    let done = run.done(&node.key);
    let Some(gate) = planned_gate(before, node, context) else {
        let kept = was
            .and_then(|was| was.gate.as_ref())
            .and_then(|gate| gate.after);
        // A done node's gate cannot change (`mission_gate_node_done`), so its
        // steps may still be cut: the pin then stands after the last cell.
        if kept.is_some_and(past_steps) && !done {
            return refused("mission_gate_after_invalid");
        }
        return Ok(());
    };
    if gate.len() > 1 {
        return refused("mission_gate_too_many");
    }
    let gate = gate.first();
    let text = gate.map(|gate| gate.look.trim());
    if let Some(text) = text {
        if text.is_empty() || text.chars().any(char::is_control) {
            return refused("mission_gate_invalid");
        }
        if text.chars().count() > crate::mission_criteria::GATE_CHARS {
            return refused("mission_gate_too_long");
        }
        if context.exempt {
            return refused("mission_gate_exempt");
        }
    }
    if let Some(gate) = gate
        && let Some(after) = gate.after
        && (gate.when == GateWhen::Start || past_steps(after))
    {
        return refused("mission_gate_after_invalid");
    }
    let now = was
        .and_then(|was| was.gate.as_ref())
        .map(|gate| (gate.look.as_str(), gate.when, gate.after));
    let next = gate.map(|gate| (gate.look.trim(), gate.when, gate.after));
    if done && now != next {
        return refused("mission_gate_node_done");
    }
    if next.is_some_and(|(_, when, _)| when == GateWhen::Start)
        && now != next
        && run.started(&node.key)
    {
        return refused("mission_gate_node_started");
    }
    Ok(())
}

/// The gate a plan gives `node`, or none to keep the one it has: the gate it
/// names; left out, its preset's (`PresetRow::gate`, none included) for a
/// node new to the plan or one whose preset changes (PRD node-presets D-06,
/// D-07), so a node moved off `deploy` loses its start gate and one moved
/// onto it gains one. A node's preset is its general node's preset, so a
/// move between a general node and another kind changes it.
fn planned_gate(
    before: &Blueprint,
    node: &NodeInput,
    context: &PlanContext,
) -> Option<Vec<GateInput>> {
    if node.gate.is_some() {
        return node.gate.clone();
    }
    let preset =
        |kind: NodeKind, preset: Option<Preset>| (kind == NodeKind::General).then_some(preset);
    let next = preset(node.kind(), node.preset());
    if context.exempt
        || before
            .node(&node.key)
            .is_some_and(|was| preset(was.kind, was.preset) == next)
    {
        return None;
    }
    let gate = next.and_then(|preset| preset_row(preset).gate.as_ref());
    Some(
        gate.into_iter()
            .map(|(look, when)| GateInput {
                look: look.get(context.language).to_owned(),
                when: *when,
                after: None,
            })
            .collect(),
    )
}

/// Who merges a node as the plan leaves it (PRD mission-destination D-10):
/// the operator only for a change delivered by pull request, in a mission
/// whose scope has the Conductor merge (with scope `pr` every such node is
/// the operator's already), with why in one line. What a replan leaves out
/// is what the node has, so it is judged too.
fn check_operator_merge(
    before: &Blueprint,
    input: &PlanInput,
    node: &NodeInput,
) -> Result<(), String> {
    let why = match &node.operator_merge {
        Some(merge) => merge.as_deref(),
        None => before
            .node(&node.key)
            .and_then(|was| was.operator_merge.as_deref()),
    };
    let Some(why) = why.map(str::trim) else {
        return Ok(());
    };
    let scope = input.scope.unwrap_or(before.scope);
    if why.is_empty()
        || why.chars().any(char::is_control)
        || why.chars().count() > OPERATOR_MERGE_CHARS
        || node.kind() != NodeKind::Change
        || node.delivery != Some(Delivery::Pr)
        || scope != MissionScope::Merge
    {
        return Err(crate::coordination::refusal(
            "mission_operator_merge_invalid",
            &node.key,
        ));
    }
    Ok(())
}

/// A waiting node names one target, an optional deadline within its bounds
/// and nothing a worker would do (PRD core-wait B1, B11); no other node names
/// a wait. A preset is a general node's, and an old kind name stands for its
/// own preset only (PRD node-presets D-02, D-05).
fn check_node_kind(node: &NodeInput) -> Result<(), String> {
    if (node.preset.is_some() && node.kind() != NodeKind::General)
        || node
            .kind
            .preset()
            .is_some_and(|old| node.preset.is_some_and(|named| named != old))
    {
        return Err(crate::coordination::refusal(
            "mission_preset_invalid",
            &node.key,
        ));
    }
    let wait = node.kind() == NodeKind::Wait;
    // A run wait that is not one line, or spans out of bounds, is refused
    // with the form it takes (mission-151).
    if node
        .wait
        .as_ref()
        .is_some_and(|wait| wait.target() == Err(crate::waits::InputRefusal::Run))
    {
        return Err(crate::coordination::refusal(
            "mission_wait_run_invalid",
            &node.key,
        ));
    }
    let named = node.wait.as_ref().is_some_and(|wait| wait.target().is_ok());
    let bare = node.worker.is_none()
        && node.delivery.is_none()
        && node.criteria.is_empty()
        && node.steps.as_ref().is_none_or(Vec::is_empty)
        && node.checks.is_empty()
        && node.gate.as_ref().is_none_or(Vec::is_empty);
    if wait != node.wait.is_some() || (wait && (!named || !bare)) {
        return Err(crate::coordination::refusal(
            "mission_wait_invalid",
            &node.key,
        ));
    }
    if node
        .wait
        .as_ref()
        .is_some_and(|wait| wait.minutes().is_err())
    {
        return Err(crate::coordination::refusal(
            "mission_wait_deadline_invalid",
            &node.key,
        ));
    }
    Ok(())
}

/// The wait a planned node's entry names (PRD core-wait D-07), and whether
/// it starts over: a new target, or a deadline the entry names once the wait
/// ran out, waits from `now`; the same target with no deadline named keeps
/// the one it has, so a repeated plan converges. A node that is not a wait
/// keeps none.
fn plan_wait(
    was: Option<&NodePlan>,
    input: Option<&crate::waits::WaitInput>,
    expired: bool,
    now: u64,
) -> (Option<WaitTarget>, Option<u64>, bool) {
    let Some(input) = input else {
        return (None, None, false);
    };
    // `check_node_kind` refused an input without a target or deadline.
    let (Ok(target), Ok(minutes)) = (input.target(), input.minutes()) else {
        return (
            was.and_then(|was| was.wait_target.clone()),
            was.and_then(|was| was.wait_until_unix_ms),
            false,
        );
    };
    let kept = was
        .filter(|was| was.wait_target.as_ref() == Some(&target))
        .and_then(|was| was.wait_until_unix_ms);
    match kept {
        Some(until) if !(expired && input.for_span.is_some()) => (Some(target), Some(until), false),
        _ => (
            Some(target),
            Some(crate::waits::deadline(now, minutes)),
            true,
        ),
    }
}

/// A node's reviews and verifications: each kind at most once, each with
/// one to `CHECKER_LIMIT` agents the machine takes (B3).
fn check_checkers(node: &NodeInput) -> Result<(), String> {
    let mut kinds = BTreeSet::new();
    for check in &node.checks {
        if !kinds.insert(check.kind.kind() as u8)
            || check.by.is_empty()
            || check.by.len() > crate::mission_criteria::CHECKER_LIMIT
        {
            return Err(crate::coordination::refusal(
                "mission_checkers_invalid",
                &node.key,
            ));
        }
        for worker in &check.by {
            check_worker(
                &worker.agent,
                worker.model.as_deref(),
                worker.effort.as_deref(),
            )
            .map_err(|code| format!("mission_{code}"))?;
            if worker.model.is_none() && takes_model(&worker.agent) {
                return Err("mission_model_missing".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::missions::tests::{node, plan as plan_of};

    fn empty() -> Blueprint {
        Blueprint {
            title: "issues".into(),
            scope: MissionScope::Pr,
            destination: None,
            cap: 4,
            strength: None,
            github: None,
            check: None,
            merge_order: Vec::new(),
            repos: Vec::new(),
            nodes: Vec::new(),
        }
    }

    fn context(now: u64) -> PlanContext<'static> {
        static HOME: std::sync::LazyLock<Vec<Repository>> = std::sync::LazyLock::new(|| {
            vec![Repository {
                key: "repo".into(),
                root: "/repo".into(),
                git: true,
                home: true,
                destination: None,
                check: None,
            }]
        });
        PlanContext {
            repositories: &HOME,
            table: &[],
            exempt: false,
            language: InterfaceLanguage::English,
            now,
        }
    }

    fn deploy(key: &str) -> NodeInput {
        let mut input = node(key, NodeKind::General, &[]);
        input.preset = Some(Preset::Deploy);
        input
    }

    /// with-hide/hide#4468: a text or a list past its limit names the node,
    /// what of it is wrong and the limit, and never the text itself.
    #[test]
    fn a_plan_text_refusal_names_what_is_wrong_and_the_limit() {
        let refused = |change: &dyn Fn(&mut PlanInput)| {
            let mut input = plan_of(vec![node("wire", NodeKind::Change, &[])]);
            change(&mut input);
            let refused = plan(&empty(), &RunSummary::default(), &input, &context(1)).unwrap_err();
            let (code, detail) = crate::coordination::split_refusal(&refused);
            assert_eq!(code, "mission_text_invalid");
            detail.expect("the refusal says what is wrong").to_owned()
        };
        let many = |count: usize| (0..count).map(|at| format!("n{at}")).collect::<Vec<_>>();
        let list = |field: &'static str, values: serde_json::Value| {
            move |input: &mut PlanInput| {
                let mut node = serde_json::to_value(&input.nodes[0]).unwrap();
                node[field] = values.clone();
                input.nodes[0] = serde_json::from_value(node).unwrap();
            }
        };
        assert_eq!(
            refused(&list("depends_on", serde_json::json!(many(17)))),
            "wire: depends_on has 17 entries, at most 16"
        );
        assert_eq!(
            refused(&list(
                "issues",
                serde_json::json!((1..=33).collect::<Vec<_>>())
            )),
            "wire: issues has 33 entries, at most 32"
        );
        assert_eq!(
            refused(&list("paths", serde_json::json!(many(33)))),
            "wire: paths has 33 entries, at most 32"
        );
        assert_eq!(
            refused(&list("paths", serde_json::json!(["src", " "]))),
            "wire: paths 2 is empty"
        );
        assert_eq!(
            refused(&|input| input.nodes[0].criteria = vec!["it works".into(), "a".repeat(601)]),
            "wire: criteria 2 is 601 bytes, at most 600"
        );
        assert_eq!(
            refused(&|input| input.nodes[0].title = "a\u{7}b".into()),
            "wire: title holds a control character"
        );
        assert_eq!(
            refused(&|input| input.nodes[0].change = Some(String::new())),
            "wire: change is empty"
        );
        assert_eq!(
            refused(&|input| input.check = Some("c".repeat(601))),
            "plan.check is 601 bytes, at most 600"
        );
        assert_eq!(
            refused(&|input| {
                input.repos.insert(
                    "api".into(),
                    crate::mission_repos::RepoInput {
                        path: Some(String::new()),
                        destination: None,
                        check: None,
                    },
                );
            }),
            "plan.repos.api.path is empty"
        );
        // Sixteen dependencies stay within the limit: what is wrong then is
        // that the plan does not hold them.
        let mut input = plan_of(vec![node("wire", NodeKind::Change, &[])]);
        list("depends_on", serde_json::json!(many(16)))(&mut input);
        let refused = plan(&empty(), &RunSummary::default(), &input, &context(1)).unwrap_err();
        assert_eq!(
            crate::coordination::split_refusal(&refused).0,
            "mission_dependency_unknown"
        );
    }

    /// D-19: a replan answers the blueprint and what it changed, and keeps
    /// what a node entry leaves out (its steps, its change line).
    #[test]
    fn a_replan_answers_the_new_blueprint_and_what_it_changed() {
        let mut a = node("a", NodeKind::Change, &[]);
        a.steps = Some(vec![" read ".into()]);
        a.change = Some("first".into());
        let first = plan(
            &empty(),
            &RunSummary::default(),
            &plan_of(vec![a, node("b", NodeKind::General, &[]), deploy("d")]),
            &context(1),
        )
        .unwrap();
        // A new deploy node brings its preset's start gate.
        assert_eq!(first.changes.gates, BTreeSet::from(["d".to_owned()]));
        let d = first.blueprint.node("d").unwrap();
        assert_eq!(d.gate.as_ref().unwrap().when, GateWhen::Start);
        assert_eq!(first.blueprint.node("a").unwrap().steps, ["read"]);

        let mut again = plan_of(vec![
            node("a", NodeKind::Change, &[]),
            node("d", NodeKind::General, &[]),
        ]);
        again.destination = Some("release".into());
        again.check = Some("cargo test".into());
        let next = plan(
            &first.blueprint,
            &RunSummary::default(),
            &again,
            &context(2),
        )
        .unwrap();
        let a = next.blueprint.node("a").unwrap();
        assert_eq!(a.steps, ["read"]);
        assert_eq!(a.change.as_deref(), Some("first"));
        assert_eq!(next.changes.removed, BTreeSet::from(["b".to_owned()]));
        // Off `deploy`, the node loses its gate.
        assert_eq!(next.changes.gates, BTreeSet::from(["d".to_owned()]));
        assert_eq!(next.blueprint.node("d").unwrap().gate, None);
        assert_eq!(
            next.changes.destinations,
            BTreeSet::from(["repo".to_owned()])
        );
        assert_eq!(next.changes.checks, BTreeSet::from(["repo".to_owned()]));
        assert_eq!(next.blueprint.destination.as_deref(), Some("release"));
    }

    /// B2: a node the run started cannot leave the plan, and a done node's
    /// gate cannot change, read from the run summary alone.
    #[test]
    fn a_replan_is_judged_against_the_run_summary() {
        let first = plan(
            &empty(),
            &RunSummary::default(),
            &plan_of(vec![node("a", NodeKind::Change, &[]), deploy("d")]),
            &context(1),
        )
        .unwrap();
        let run = |key: &str, done: bool| RunSummary {
            nodes: vec![NodeRun {
                key: key.to_owned(),
                started: true,
                done,
                ..NodeRun::default()
            }],
        };
        let without_a = plan_of(vec![deploy("d")]);
        assert_eq!(
            plan(&first.blueprint, &run("a", false), &without_a, &context(2)).unwrap_err(),
            "mission_node_in_progress"
        );
        // A book that repeats a key: any of its records that started holds
        // the key in the plan.
        let repeated = RunSummary {
            nodes: vec![
                NodeRun {
                    key: "a".into(),
                    ..NodeRun::default()
                },
                NodeRun {
                    key: "a".into(),
                    started: true,
                    ..NodeRun::default()
                },
            ],
        };
        assert_eq!(
            plan(&first.blueprint, &repeated, &without_a, &context(2)).unwrap_err(),
            "mission_node_in_progress"
        );
        let ungated = plan_of(vec![
            node("a", NodeKind::Change, &[]),
            node("d", NodeKind::General, &[]),
        ]);
        assert!(
            plan(&first.blueprint, &run("d", true), &ungated, &context(2))
                .unwrap_err()
                .starts_with("mission_gate_node_done")
        );
    }

    /// B2: a dependency names a line the node holds after the plan, the
    /// lines the run keeps (`ci`, a kept `check` line under the key it was
    /// stored with) included, by the rule the run applies.
    #[test]
    fn a_dependency_names_the_lines_the_node_will_hold() {
        let first = plan(
            &empty(),
            &RunSummary::default(),
            &plan_of(vec![node("a", NodeKind::Change, &[])]),
            &context(1),
        )
        .unwrap();
        let on = |line: &str, check: Option<&str>| {
            let mut upper = node("b", NodeKind::Change, &[line]);
            upper.delivery = Some(Delivery::Pr);
            let mut input = plan_of(vec![node("a", NodeKind::Change, &[]), upper]);
            input.check = check.map(str::to_owned);
            input
        };
        let holding = |lines: &[(&str, CriterionKind)]| RunSummary {
            nodes: vec![NodeRun {
                key: "a".into(),
                lines: lines
                    .iter()
                    .map(|(key, kind)| ((*key).to_owned(), *kind))
                    .collect(),
                ..NodeRun::default()
            }],
        };
        let refused = |run: &RunSummary, input: &PlanInput| {
            plan(&first.blueprint, run, input, &context(2))
                .err()
                .is_some_and(|code| code.starts_with("mission_dependency_line_unknown"))
        };
        assert!(refused(&RunSummary::default(), &on("a:ci", None)));
        assert!(
            plan(
                &first.blueprint,
                &holding(&[("ci", CriterionKind::Ci)]),
                &on("a:ci", None),
                &context(2)
            )
            .is_ok()
        );
        // A check line kept from before keeps its stored key.
        let mut blueprint = first.blueprint.clone();
        blueprint.check = Some("cargo test".into());
        let old = holding(&[("old-check", CriterionKind::Check)]);
        let input = on("a:check", Some("cargo test"));
        let judged =
            |run: &RunSummary, input: &PlanInput| plan(&blueprint, run, input, &context(2));
        assert!(
            judged(&old, &input)
                .err()
                .is_some_and(|code| code.starts_with("mission_dependency_line_unknown"))
        );
        assert!(judged(&old, &on("a:old-check", Some("cargo test"))).is_ok());
        // A new check command makes a fresh `check` line.
        assert!(judged(&old, &on("a:check", Some("cargo nextest run"))).is_ok());
    }
}
