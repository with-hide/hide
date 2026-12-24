//! A mission node's finish lines (PRD mission-map-git-criteria D-09-D-16,
//! D-21, D-23): the criteria the plan names for the node, the lines Hide
//! adds (the plan's check command, the pull request's CI), the reviews and
//! verifications other agents give, the defects a later node found, and the
//! one place the operator looks before the node is done (PRD
//! mission-human-gate D-02, `human`).
//!
//! Each line keeps who recorded it. A line is recorded by its owner only:
//! the node's worker for its own lines, the check command and its defects,
//! the bound checker for its slot of a review or verification, and Hide for
//! the CI. Only the Conductor skips a line, and the check command and the CI
//! only on the operator's answered decision (D-13). The core refuses a
//! node's done while a line is unmet (`runtime/mission_criteria.rs`); this
//! module holds the values and the rules that need nothing but them.

#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::missions::{GateWhen, Worker};

/// Lines of its own one node's plan names (D-09).
pub const OWN_LIMIT: usize = 3;
/// Agents one review or verification names.
pub const CHECKER_LIMIT: usize = 5;
/// Defects one node keeps; one more is refused, never evicted.
pub const DEFECT_LIMIT: usize = 16;
/// Reruns one commit gets after its check command or CI failed (D-14).
pub const RERUN_LIMIT: u8 = 1;
/// The longest text of a node's human gate, in characters (PRD
/// mission-human-gate D-13): what to look at, which a card shows whole.
pub const GATE_CHARS: usize = 80;
/// The key of a node's one human line.
pub const GATE_KEY: &str = "human";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionCriterionKind"))]
pub enum CriterionKind {
    /// One of the node's own criteria, in the Conductor's words.
    Own,
    /// The plan's check command passed on the node's current commit.
    Check,
    /// The pull request's CI passed on its current head.
    Ci,
    Review,
    Verify,
    /// A defect a later node found, which the node's worker fixes (D-21),
    /// or the operator's words that sent a gated node back to work.
    Defect,
    /// The place the operator looks before the node is done (PRD
    /// mission-human-gate D-02): passed only by the operator's answer
    /// (`Runtime::settle_gate`), never by its owner's record or a skip.
    Human,
}

impl CriterionKind {
    /// Whether the node's worker answers for a line of this kind: it records
    /// the line itself (`Runtime::record_criterion`), where the CI is Hide's,
    /// the review and verification a checker's and the gate the operator's.
    /// An end gate asks once these are met (`Runtime::gate_reached`), and an
    /// open one of these waits on the worker. The match names every kind, so
    /// a new kind is placed here before it compiles.
    pub fn worker_answers(self) -> bool {
        match self {
            Self::Own | Self::Check | Self::Defect => true,
            Self::Ci | Self::Review | Self::Verify | Self::Human => false,
        }
    }

    /// Whether other agents, the plan's checkers, judge a line of this kind:
    /// the review and the verification. Each counts its rounds
    /// (`Criterion::rounds`) against the mission's strength, and either
    /// failing at the limit warns its Conductor the same way
    /// (`NodeState::review_line`).
    pub fn checker_judges(self) -> bool {
        match self {
            Self::Review | Self::Verify => true,
            Self::Own | Self::Check | Self::Ci | Self::Defect | Self::Human => false,
        }
    }
}

/// Where the operator's answer to a human gate came from (PRD
/// mission-human-gate D-21): the decision card, the phone, or the
/// Conductor's pane, where it relays the operator's words.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionGateVia"))]
pub enum GateVia {
    Card,
    Phone,
    Pane,
}

impl GateVia {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Phone => "phone",
            Self::Pane => "pane",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionCriterionState"))]
pub enum CriterionState {
    #[default]
    Open,
    Pass,
    Fail,
    Skipped,
}

impl CriterionState {
    /// Its stored spelling, which names it in a node's resume mark.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Skipped => "skipped",
        }
    }
}

/// How several checkers decide one line (D-07).
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionCheckRule"))]
pub enum Rule {
    #[default]
    All,
    Majority,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    Review,
    Verify,
}

impl CheckKind {
    pub(crate) fn kind(self) -> CriterionKind {
        match self {
            Self::Review => CriterionKind::Review,
            Self::Verify => CriterionKind::Verify,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Verify => "verify",
        }
    }
}

/// Who recorded a line (D-23).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionRecordedRole"))]
pub enum Role {
    Worker,
    Checker,
    Conductor,
    Hide,
    /// The operator, from a raised node's `끝으로` (PRD mission-node-simple
    /// B15).
    Operator,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct Recorded {
    pub role: Role,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    pub at_unix_ms: u64,
}

/// The operator as the one who recorded a line at `now`.
pub(crate) fn operator(now: u64) -> Recorded {
    Recorded {
        role: Role::Operator,
        name: "operator".to_owned(),
        agent_id: None,
        at_unix_ms: now,
    }
}

/// Why the Conductor went past a line (D-13). `decision` names the
/// operator's answered question it rests on, which the check command and
/// the CI need. `follow_up` names the node of the same mission that carries
/// what a review or verification left open when its round budget was spent
/// (`Criterion::budget_spent`), which a skip of such a line needs; an older
/// build ignores it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct Skip {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up: Option<String>,
}

/// One agent of a review or verification: what the plan asked for, the
/// registration the Conductor bound to it, and its own answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionChecker"))]
pub struct Checker {
    pub worker: Worker,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub state: CriterionState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    /// The checker's answer in one short line of the operator's words,
    /// which the map shows before the evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_unix_ms: Option<u64>,
    /// The head the answer was given on: the commit the checker named, else
    /// the node's pull request head when it answered. A later answer on
    /// another head replaces this one in the line's verdict (`Criterion::settle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The rounds this checker's answers opened: its first answer, then each
    /// answer on a head other than its last, or naming no head at all (a
    /// node with no pull request, whose checker answers again only on new
    /// work). A fresh checker in the slot carries it on (`Criterion::bind`).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub rounds: u32,
    /// The bound checker's pane and its machine, as the ledger names them
    /// now (B29): the view fills them, the book never keeps them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// How many of the checkers that decide a review or verify line passed, as
/// `Criterion::settle` counts them: the one number the map draws.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct Tally {
    pub passed: u32,
    pub total: u32,
}

/// A checker's answer to its line: the words it gives and the head it gave
/// them on (`--evidence`, `--summary`, `--commit`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Answer {
    pub evidence: Option<String>,
    pub summary: Option<String>,
    pub commit: Option<String>,
}

/// A review or verification the plan asks of other agents (D-07, B3).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CheckInput {
    #[serde(rename = "as")]
    pub kind: CheckKind,
    #[serde(default)]
    pub rule: Rule,
    pub by: Vec<Worker>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionCriterion"))]
pub struct Criterion {
    /// `c1`-`c3` for the node's own, `check`, `ci`, `review`, `verify`,
    /// `d1`… for defects: stable while the line stays.
    pub key: String,
    pub kind: CriterionKind,
    /// The Conductor's words, for an own line or a defect; the lines Hide
    /// adds carry none and the screen words them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default)]
    pub state: CriterionState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Recorded>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    /// The result in one short line of the operator's words, which the map
    /// shows before the evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The commit the check command ran on, or the head the CI was read on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Reruns on `commit` after a failure (D-14).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reruns: u8,
    /// A failed CI on `commit` runs again (GitHub reads it pending).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rerunning: bool,
    /// The CI on `commit` failed after its rerun and sent the node back to
    /// work, which it does once per head (D-15).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sent_back: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip: Option<Skip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<Rule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checkers: Vec<Checker>,
    /// Of the checkers that decide the line, how many passed, while several
    /// were asked for. Made from `checkers` by `count_tally` on every change
    /// to them and on every restore, so it is never read from the book.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub tally: Option<Tally>,
    /// The node whose work found a defect (D-21).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found_by: Option<String>,
    /// A review's or verification's rounds: the most any one of its
    /// checkers opened (`Checker::rounds`), so a slow checker's late answer
    /// on a head another already moved past opens none. The line keeps only
    /// each checker's last answer, so this is what remembers the rounds
    /// before it; it never goes down, and a replan that keeps the line keeps
    /// it too. Counted against the mission's strength
    /// (`Strength::review_rounds`) from `budget_from`. A book from before it
    /// reads 0.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub rounds: u32,
    /// The `rounds` the node's current worker started from: binding a fresh
    /// worker to the node (`apply_patch`, `Criterion::fresh_budget`) gives
    /// its checkers a fresh round budget, so the strength's limit counts the
    /// rounds since (`budget_rounds`). A book from before it reads 0, every
    /// round counting, as it did.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub budget_from: u32,
    /// Where the operator answered from, on a human line they passed and on
    /// a defect their answer to its gate wrote; the words are `evidence`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<GateVia>,
    /// On a human line: the key of the mission's decision that asks it now
    /// (`Runtime::raise_gates`), so the gate's state is read from the line
    /// and the open decision together (PRD mission-human-gate D-09).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<u64>,
    /// On a human line: the Views the Conductor showed the operator for it
    /// while the node works, before its own lines are met (`hide mission
    /// gate <node> --show`, operator decision 2026-11-14), each with when.
    /// The gate asks with them; the operator's answer spends them, and so
    /// does the node going back to work from a finish
    /// (`NodeState::back_to_work`), so the gate waits for the next showing
    /// or for the node's own lines. An older build ignores the field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<crate::missions::ViewLink>,
    /// On a human line: whether it asks before the node starts or before
    /// its CI and checkers (PRD node-presets D-06); a line written before
    /// start gates asks at the end. A build before them ignores the field
    /// and asks a start gate at the end (docs/missions.md in hide-private,
    /// the downgrade limits).
    #[serde(default, skip_serializing_if = "GateWhen::is_end")]
    pub when: GateWhen,
    /// On a human line: the node's step, counted from 1, after which the
    /// operator looks (`GateInput::after`); none looks before the first step
    /// on a start gate and after the last on an end gate. An older build
    /// ignores the field and a line written before it names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u32>,
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

/// Whether two spellings name one commit: a recorded commit may be the
/// short form of the full one Git reports.
pub(crate) fn same_commit(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    short.len() >= 7
        && long
            .get(..short.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(short))
}

/// What one record or reading did to its node beyond the line.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Effect {
    pub changed: bool,
    /// A check or CI failed again on the commit its rerun was for: the node
    /// goes back to work (B13).
    pub spent: bool,
}

impl Criterion {
    pub(crate) fn new(key: impl Into<String>, kind: CriterionKind) -> Self {
        Self {
            key: key.into(),
            kind,
            text: None,
            state: CriterionState::Open,
            by: None,
            evidence: None,
            summary: None,
            commit: None,
            reruns: 0,
            rerunning: false,
            sent_back: false,
            skip: None,
            rule: None,
            checkers: Vec::new(),
            tally: None,
            found_by: None,
            rounds: 0,
            budget_from: 0,
            via: None,
            asked: None,
            shown: Vec::new(),
            when: GateWhen::End,
            after: None,
        }
    }

    /// A ci line an earlier build saved before `sent_back` existed: failed
    /// with its rerun counted is how it recorded a spent rerun, which had
    /// sent the node back to work already. Read on every restore; a line
    /// this build saved in that state has `sent_back` set anyway.
    pub(crate) fn carry_spent_rerun(&mut self) {
        if self.kind == CriterionKind::Ci
            && self.state == CriterionState::Fail
            && self.reruns >= RERUN_LIMIT
        {
            self.sent_back = true;
        }
    }

    /// Whether the line, as it is shown now, is one only the operator's
    /// answer goes past (D-13, narrowed by the principle of 2026-11-11): a
    /// failed CI, on an answered decision. A check line and a CI line with
    /// no failed answer are the Conductor's to skip with its reason; a human
    /// gate is passed only by the operator's answer itself
    /// (`Runtime::settle_gate`) and never skipped.
    pub(crate) fn protected(&self) -> bool {
        self.kind == CriterionKind::Ci && self.state == CriterionState::Fail
    }

    /// The operator passes the node's human gate with `words` from `via`
    /// (PRD mission-human-gate D-11, D-21); whether the line changed. The
    /// one change a human line takes, made only by `Runtime::settle_gate`.
    pub(crate) fn pass_gate(&mut self, words: String, via: GateVia, now: u64) -> bool {
        if self.kind != CriterionKind::Human || self.state == CriterionState::Pass {
            return false;
        }
        self.state = CriterionState::Pass;
        self.skip = None;
        self.evidence = Some(words);
        self.via = Some(via);
        self.asked = None;
        self.shown.clear();
        self.by = Some(operator(now));
        true
    }

    /// The state the line shows against `heads`: a check command passes
    /// for the commit the node's work folder is at now, or for the head of
    /// its pull request, which that pass proves whatever checkout the folder
    /// has out (with-hide/hide#4469), as its CI and its reviews are judged;
    /// one that passed on another commit is open
    /// again (B7, D-16), unless the node's pull request landed with its CI
    /// passed on the merged head (`Heads::landed`): the commits after the
    /// check, a merge of main among them, were proved there, and a check
    /// nobody can run again on a merged branch is no question for the
    /// operator; a CI verdict holds only for the head it was read
    /// on, so once a read names another head the line is open, whatever
    /// that head's checks are known to be (D-15).
    pub fn shown(&self, heads: Heads<'_>) -> CriterionState {
        let on = |head: &str| {
            self.commit
                .as_deref()
                .is_some_and(|commit| same_commit(commit, head))
        };
        match (self.kind, self.state) {
            (CriterionKind::Check, CriterionState::Pass)
                if !heads.landed && !heads.work.is_some_and(on) && !heads.pull.is_some_and(on) =>
            {
                CriterionState::Open
            }
            (CriterionKind::Ci, CriterionState::Pass | CriterionState::Fail)
                if heads.pull.is_some_and(|head| !on(head)) =>
            {
                CriterionState::Open
            }
            (_, state) => state,
        }
    }

    /// Whether the line lets its node be done.
    pub(crate) fn met(&self, heads: Heads<'_>) -> bool {
        matches!(
            self.shown(heads),
            CriterionState::Pass | CriterionState::Skipped
        )
    }

    /// A review's or verification's state from its checkers and its rule,
    /// or skipped by the Conductor (B6).
    ///
    /// Only the checkers that were bound count: a slot the plan asked for and
    /// nobody took is no answer the line waits for. Of those, an answer given
    /// on another head than the newest answer's is an older review of
    /// older work, and the newest head's answers decide; two answers are
    /// compared by head only when both name one.
    fn settle(&mut self) {
        self.count_tally();
        if self.skip.is_some() {
            self.state = CriterionState::Skipped;
            return;
        }
        let (passed, total) = self.deciding();
        let failed = self.deciding_failed();
        self.state = match self.rule.unwrap_or_default() {
            _ if total == 0 => CriterionState::Open,
            Rule::All if failed > 0 => CriterionState::Fail,
            Rule::All if passed == total => CriterionState::Pass,
            Rule::Majority if passed * 2 > total => CriterionState::Pass,
            Rule::Majority if failed * 2 >= total => CriterionState::Fail,
            _ => CriterionState::Open,
        };
    }

    /// The checkers whose answers decide the line now: the bound ones, on
    /// the head of the newest answer.
    fn deciding_checkers(&self) -> Vec<&Checker> {
        let newest = self.newest_head();
        self.checkers
            .iter()
            .filter(|checker| checker.agent_id.is_some())
            .filter(|checker| match (newest, checker.commit.as_deref()) {
                (Some(newest), Some(commit)) => same_commit(newest, commit),
                _ => true,
            })
            .collect()
    }

    /// The head of the line's newest answer, the round its verdict is read
    /// on (`deciding_checkers`) and the one an answer joins past the round
    /// limit (`record_checker`); none when that answer named no head.
    fn newest_head(&self) -> Option<&str> {
        self.checkers
            .iter()
            .filter(|checker| checker.agent_id.is_some() && checker.state != CriterionState::Open)
            .max_by_key(|checker| checker.at_unix_ms)
            .and_then(|checker| checker.commit.as_deref())
    }

    /// How many of the deciding checkers passed, and how many there are.
    fn deciding(&self) -> (usize, usize) {
        let current = self.deciding_checkers();
        let passed = current
            .iter()
            .filter(|checker| checker.state == CriterionState::Pass)
            .count();
        (passed, current.len())
    }

    fn deciding_failed(&self) -> usize {
        self.deciding_checkers()
            .iter()
            .filter(|checker| checker.state == CriterionState::Fail)
            .count()
    }

    /// Makes `tally` from the checkers: present while the plan asked several
    /// and one is bound, since one checker's count says nothing the line's
    /// state does not.
    pub(crate) fn count_tally(&mut self) {
        let (passed, total) = self.deciding();
        let several = self.checkers.len() > 1;
        self.tally = (several && total > 0).then_some(Tally {
            passed: passed as u32,
            total: total as u32,
        });
    }

    /// Binds registration `id`, an agent of kind `agent`, to the line's next
    /// free slot asking for that kind, and judges the line again: a checker
    /// taken after the line passed is one more it waits for. With no free
    /// slot, it takes the first slot of that kind whose checker `ended`
    /// (the caller's reading: gone, or ended as the mission reads its
    /// life), whose answer goes with it: an
    /// ended checker never answers again, so its slot would otherwise hold
    /// the line open, or keep an old answer deciding, with no way to put a
    /// fresh checker in its place. A refusal names why: no checker of that
    /// kind in the line, or every one of them held by a checker still alive.
    pub(crate) fn bind(
        &mut self,
        id: &str,
        agent: &str,
        ended: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        if self
            .checkers
            .iter()
            .any(|checker| checker.agent_id.as_deref() == Some(id))
        {
            return Ok(());
        }
        let asks =
            |checker: &Checker| hide_agent_adapter::canonical_kind(&checker.worker.agent) == agent;
        let at = self
            .checkers
            .iter()
            .position(|checker| checker.agent_id.is_none() && asks(checker))
            .or_else(|| {
                self.checkers.iter().position(|checker| {
                    asks(checker) && checker.agent_id.as_deref().is_some_and(&ended)
                })
            })
            .ok_or_else(|| {
                let held: Vec<&str> = self
                    .checkers
                    .iter()
                    .filter(|checker| asks(checker))
                    .filter_map(|checker| checker.agent_id.as_deref())
                    .collect();
                let why = if held.is_empty() {
                    format!("the line names no {agent} checker")
                } else {
                    format!(
                        "every {agent} place is held by a live checker: {}",
                        held.join(", ")
                    )
                };
                crate::coordination::refusal("mission_checker_unknown", &why)
            })?;
        let slot = &mut self.checkers[at];
        *slot = Checker {
            worker: slot.worker.clone(),
            agent_id: Some(id.to_owned()),
            state: CriterionState::Open,
            evidence: None,
            summary: None,
            at_unix_ms: None,
            commit: None,
            rounds: slot.rounds,
            pane_id: None,
            machine: None,
        };
        self.settle();
        Ok(())
    }

    /// The owner's result for the line (B5, B7, B13). A check command's
    /// result names the commit it ran on; on that commit a failure gets one
    /// rerun, a pass after it counts it, and a record the same as the last
    /// one changes nothing, so a repeated command converges.
    pub(crate) fn record(
        &mut self,
        pass: bool,
        evidence: Option<String>,
        summary: Option<String>,
        commit: Option<String>,
        rerun: bool,
        by: Recorded,
    ) -> Result<Effect, String> {
        let state = if pass {
            CriterionState::Pass
        } else {
            CriterionState::Fail
        };
        match self.kind {
            CriterionKind::Check => {
                let commit = commit.ok_or("mission_commit_required")?;
                let same = self
                    .commit
                    .as_deref()
                    .is_some_and(|before| same_commit(before, &commit));
                let mut spent = false;
                if same {
                    match (self.state, state) {
                        // The same answer on the same commit is the same
                        // record, a repeated failed rerun included.
                        (before, now)
                            if before == now
                                && (!rerun
                                    || now == CriterionState::Pass
                                    || self.reruns >= RERUN_LIMIT) =>
                        {
                            return Ok(Effect::default());
                        }
                        (CriterionState::Fail, _) => {
                            if self.reruns >= RERUN_LIMIT {
                                return Err("mission_rerun_spent".into());
                            }
                            self.reruns += 1;
                            spent = !pass;
                        }
                        _ => {}
                    }
                } else {
                    self.reruns = 0;
                }
                self.commit = Some(commit);
                self.state = state;
                self.skip = None;
                self.evidence = evidence;
                self.summary = summary;
                self.by = Some(by);
                Ok(Effect {
                    changed: true,
                    spent,
                })
            }
            CriterionKind::Own | CriterionKind::Defect => {
                if self.state == state
                    && self.evidence == evidence
                    && self.summary == summary
                    && commit == self.commit
                {
                    return Ok(Effect::default());
                }
                self.state = state;
                self.skip = None;
                self.evidence = evidence;
                self.summary = summary;
                self.commit = commit;
                self.by = Some(by);
                Ok(Effect {
                    changed: true,
                    spent: false,
                })
            }
            CriterionKind::Ci | CriterionKind::Review | CriterionKind::Verify => {
                Err("mission_criterion_not_yours".into())
            }
            CriterionKind::Human => Err("mission_gate_operator_only".into()),
        }
    }

    /// A bound checker's answer for its own slot of a review or
    /// verification (B6), under the mission's round `limit`: while the line
    /// holds its node at the limit (`budget_spent`), an answer that opens a
    /// new round of the line is the re-look the Conductor asked for, allowed
    /// once in the worker's rounds, so a line already past its limit refuses
    /// it (`mission_relook_spent`, with-hide/hide#3295). An answer on the head
    /// of the line's newest answer (`newest_head`) joins that round, as any
    /// other checker of the line answers it; where neither names a head (a
    /// node with no pull request), one whose checker is behind the line's
    /// rounds joins it.
    pub(crate) fn record_checker(
        &mut self,
        slot: usize,
        pass: bool,
        answer: Answer,
        now: u64,
        limit: u32,
    ) -> Result<bool, String> {
        let checker = self
            .checkers
            .get_mut(slot)
            .ok_or("mission_criterion_not_yours")?;
        let state = if pass {
            CriterionState::Pass
        } else {
            CriterionState::Fail
        };
        let Answer {
            evidence,
            summary,
            commit,
        } = answer;
        if checker.state == state
            && checker.evidence == evidence
            && checker.summary == summary
            && checker.commit == commit
        {
            return Ok(false);
        }
        let opens = checker.at_unix_ms.is_none()
            || match (&checker.commit, &commit) {
                (Some(last), Some(head)) => !same_commit(last, head),
                _ => true,
            };
        let behind = checker.rounds < self.rounds;
        let joins = match (self.newest_head(), commit.as_deref()) {
            (Some(newest), Some(head)) => same_commit(newest, head),
            (None, None) => behind,
            _ => false,
        };
        if opens && !joins && self.budget_spent(limit) && self.budget_rounds() > limit {
            return Err("mission_relook_spent".into());
        }
        let checker = &mut self.checkers[slot];
        if opens {
            checker.rounds = checker.rounds.saturating_add(1);
            self.rounds = self.rounds.max(checker.rounds);
        }
        checker.state = state;
        checker.evidence = evidence;
        checker.summary = summary;
        checker.commit = commit;
        checker.at_unix_ms = Some(now);
        self.settle();
        Ok(true)
    }

    /// The rounds this line's checkers opened for the node's current worker
    /// (`budget_from`), which the strength's limit counts.
    pub fn budget_rounds(&self) -> u32 {
        self.rounds.saturating_sub(self.budget_from)
    }

    /// Whether this checker line spent the `limit` rounds of the mission's
    /// strength and has not passed or been skipped since: the one fact that
    /// the node's round limit is reached and no round opens until its
    /// Conductor chooses how it goes on (operator decision 2026-11-28).
    /// While it holds, the worker's check wakes no checker
    /// (`Runtime::ask_checkers`), the Conductor is warned once the line
    /// stands failed (`WarningKind::ReviewFails`), and a skip of the line
    /// names a follow-up node (`Runtime::skip_criterion`). It ends only
    /// when the line passes (a re-look the Conductor asked the checker
    /// for, once: `record_checker` refuses a second), is skipped, or the
    /// node's fresh worker starts a fresh budget
    /// (`fresh_budget`): a fresh checker bound in an ended one's place
    /// carries that slot's rounds (`bind`), so it keeps the stop.
    pub fn budget_spent(&self, limit: u32) -> bool {
        self.kind.checker_judges()
            && self.budget_rounds() >= limit
            && !matches!(self.state, CriterionState::Pass | CriterionState::Skipped)
    }

    /// The node's worker changed: the rounds from now are the fresh
    /// worker's budget.
    pub(crate) fn fresh_budget(&mut self) {
        self.budget_from = self.rounds;
    }

    /// The Conductor goes past the line with its reason (B11, B12); the
    /// caller has checked the decision a protected line needs and the
    /// follow-up node a spent round budget needs.
    pub(crate) fn skip(
        &mut self,
        reason: String,
        decision: Option<u64>,
        follow_up: Option<String>,
        by: Recorded,
    ) -> bool {
        let skip = Skip {
            reason,
            decision,
            follow_up,
        };
        if self.skip.as_ref() == Some(&skip) {
            return false;
        }
        self.skip = Some(skip);
        self.state = CriterionState::Skipped;
        self.by = Some(by);
        true
    }

    /// The CI GitHub reports for the pull request's head (B8, B13, D-15):
    /// the line follows the run that finished last on that head, whoever
    /// started it. On one head the first failure gets one rerun: the next
    /// answer after it is that rerun, a pass counting it and a failure
    /// spending it; a failure after the rerun passed spends it too. Spending
    /// it sends the node back to work, once per head. A failure is read only
    /// once nothing on the head runs (`PullRequestSnapshot::ci_end`), the
    /// moment the Conductor's CI letter is sent.
    pub(crate) fn read_ci(&mut self, head: &str, end: crate::model::CiEnd, now: u64) -> Effect {
        use crate::missions::CiResult;
        use crate::model::CiEnd;
        let same = self
            .commit
            .as_deref()
            .is_some_and(|before| same_commit(before, head));
        let before = (
            self.state,
            self.reruns,
            self.rerunning,
            self.sent_back,
            self.commit.clone(),
        );
        // A skip made while the head was not known (GitHub could not be read)
        // was for the head that read now names: it stands, and a later head
        // opens the line again.
        let blind_skip = !same && self.commit.is_none() && self.skip.is_some();
        if !same {
            self.commit = Some(head.to_owned());
            self.reruns = 0;
            self.rerunning = false;
            self.sent_back = false;
            if !blind_skip {
                self.state = CriterionState::Open;
                // A skip was for the commit the operator was asked about.
                self.skip = None;
            }
        }
        let mut spent = false;
        if self.skip.is_none() {
            match end {
                CiEnd::Ended(CiResult::Passed) => {
                    let after_failure = self.state == CriterionState::Fail || self.rerunning;
                    if after_failure && self.reruns < RERUN_LIMIT {
                        self.reruns += 1;
                    }
                    self.rerunning = false;
                    self.state = CriterionState::Pass;
                }
                CiEnd::Running => {
                    // A run after a failure is the rerun; the line is open
                    // while it is queued or running.
                    self.rerunning |= self.state == CriterionState::Fail;
                    self.state = CriterionState::Open;
                }
                CiEnd::Ended(CiResult::Failed | CiResult::Cancelled) => {
                    let rerun_failed = self.rerunning;
                    let after_rerun =
                        !self.rerunning && self.state != CriterionState::Fail && self.reruns > 0;
                    if (rerun_failed || after_rerun) && !self.sent_back {
                        self.reruns = self.reruns.max(RERUN_LIMIT);
                        self.sent_back = true;
                        spent = true;
                    }
                    self.rerunning = false;
                    self.state = CriterionState::Fail;
                }
                CiEnd::NoChecks | CiEnd::Unread => {}
            }
        }
        let changed = before
            != (
                self.state,
                self.reruns,
                self.rerunning,
                self.sent_back,
                self.commit.clone(),
            );
        if changed && !blind_skip {
            self.by = Some(Recorded {
                role: Role::Hide,
                name: "hide".into(),
                agent_id: None,
                at_unix_ms: now,
            });
        }
        Effect { changed, spent }
    }
}

/// The index of the node's CI line, made open when it has none: after the
/// check command, before the reviews. A node with a pull request holds one
/// whether or not GitHub can be read, so a Conductor can see it and skip it
/// on the operator's answer; a read that finds no checks takes it away again.
/// Whether it was made is the second answer.
pub(crate) fn ensure_ci_line(criteria: &mut Vec<Criterion>) -> (usize, bool) {
    if let Some(at) = criteria
        .iter()
        .position(|line| line.kind == CriterionKind::Ci)
    {
        return (at, false);
    }
    let place = criteria
        .iter()
        .position(|line| {
            matches!(
                line.kind,
                CriterionKind::Review | CriterionKind::Verify | CriterionKind::Defect
            )
        })
        .unwrap_or(criteria.len());
    criteria.insert(place, Criterion::new("ci", CriterionKind::Ci));
    (place, true)
}

/// The lines a plan makes of a node (B1-B3): its own criteria in order,
/// the check command where the plan has one, the CI GitHub reported, the
/// reviews and verifications it asks for, the human gate the node has
/// (`set_gate` changes it, PRD mission-human-gate D-02), and the defects
/// already found. A line the plan keeps the same keeps what was recorded on
/// it; the check command's line keeps it only while the command is the same
/// one (`same_check`), since a pass of one command is no pass of another.
pub(crate) fn plan_lines(
    existing: &[Criterion],
    own: &[String],
    checks: &[CheckInput],
    with_check: bool,
    same_check: bool,
) -> Vec<Criterion> {
    let mut out = Vec::new();
    for (at, text) in own.iter().enumerate() {
        let key = format!("c{}", at + 1);
        let kept = existing.iter().find(|line| {
            line.kind == CriterionKind::Own && line.key == key && line.text.as_deref() == Some(text)
        });
        out.push(kept.cloned().unwrap_or_else(|| {
            let mut line = Criterion::new(key, CriterionKind::Own);
            line.text = Some(text.clone());
            line
        }));
    }
    let of = |kind: CriterionKind| existing.iter().find(|line| line.kind == kind);
    if with_check {
        out.push(
            of(CriterionKind::Check)
                .filter(|_| same_check)
                .cloned()
                .unwrap_or_else(|| Criterion::new("check", CriterionKind::Check)),
        );
    }
    if let Some(ci) = of(CriterionKind::Ci) {
        out.push(ci.clone());
    }
    for kind in [CheckKind::Review, CheckKind::Verify] {
        let Some(input) = checks.iter().find(|check| check.kind == kind) else {
            continue;
        };
        let before = of(kind.kind());
        let mut line = Criterion::new(kind.key(), kind.kind());
        line.rule = Some(input.rule);
        line.skip = before.and_then(|line| line.skip.clone());
        line.by = before.and_then(|line| line.by.clone());
        line.rounds = before.map_or(0, |line| line.rounds);
        line.budget_from = before.map_or(0, |line| line.budget_from);
        line.checkers = input
            .by
            .iter()
            .enumerate()
            .map(|(at, worker)| {
                let slot = before.and_then(|line| line.checkers.get(at));
                slot.filter(|checker| checker.worker == *worker)
                    .cloned()
                    .unwrap_or_else(|| Checker {
                        worker: worker.clone(),
                        agent_id: None,
                        state: CriterionState::Open,
                        evidence: None,
                        summary: None,
                        at_unix_ms: None,
                        commit: None,
                        // Another worker in the slot counts on from its rounds, as a fresh checker does (`bind`).
                        rounds: slot.map_or(0, |checker| checker.rounds),
                        pane_id: None,
                        machine: None,
                    })
            })
            .collect();
        line.settle();
        out.push(line);
    }
    if let Some(gate) = of(CriterionKind::Human) {
        out.push(gate.clone());
    }
    out.extend(
        existing
            .iter()
            .filter(|line| line.kind == CriterionKind::Defect)
            .cloned(),
    );
    out
}

/// The lines a node has after a plan (`workflow::plan`): the plan's lines
/// joined with the ones it held (`plan_lines`), then its gate set anew when
/// the plan changed it. `with_check` is whether the node's repository has a
/// check command (`mission_repos::Repository::check`), in a mission made
/// after finish lines;
/// only a change node takes the `check` line.
pub(crate) fn planned_lines(
    held: &[Criterion],
    plan: &crate::workflow::NodePlan,
    with_check: bool,
    same_check: bool,
    gate_changed: bool,
) -> Vec<Criterion> {
    let mut lines = plan_lines(
        held,
        &plan.criteria,
        &plan.checks,
        with_check && plan.kind == crate::missions::NodeKind::Change,
        same_check,
    );
    if gate_changed {
        set_gate(
            &mut lines,
            plan.gate
                .as_ref()
                .map(|gate| (gate.look.as_str(), gate.when, gate.after)),
        );
    }
    lines
}

/// The node's human gate, where it has one.
pub fn gate(lines: &[Criterion]) -> Option<&Criterion> {
    lines.iter().find(|line| line.kind == CriterionKind::Human)
}

/// The node's human gate made `text`, asked `when` after step `after`, or taken away with none
/// (PRD mission-human-gate D-15, PRD node-presets D-06): the same text and
/// time and place keep the line as it stands, a new one is open, and it goes before
/// the defects. Whether it changed.
pub(crate) fn set_gate(
    lines: &mut Vec<Criterion>,
    gate: Option<(&str, GateWhen, Option<u32>)>,
) -> bool {
    let at = lines
        .iter()
        .position(|line| line.kind == CriterionKind::Human);
    match (at, gate) {
        (Some(at), Some((text, when, after)))
            if lines[at].text.as_deref() == Some(text)
                && lines[at].when == when
                && lines[at].after == after =>
        {
            false
        }
        (None, None) => false,
        (at, gate) => {
            if let Some(at) = at {
                lines.remove(at);
            }
            if let Some((text, when, after)) = gate {
                let mut line = Criterion::new(GATE_KEY, CriterionKind::Human);
                line.text = Some(text.to_owned());
                line.when = when;
                line.after = after;
                let place = lines
                    .iter()
                    .position(|line| line.kind == CriterionKind::Defect)
                    .unwrap_or(lines.len());
                lines.insert(place, line);
            }
            true
        }
    }
}

/// Adds a defect a later node found (B21) and answers its key; past
/// `DEFECT_LIMIT` it is refused.
pub(crate) fn add_defect(
    lines: &mut Vec<Criterion>,
    text: String,
    found_by: String,
    by: Recorded,
) -> Result<String, String> {
    push_defect(lines, text, Some(found_by), by)
}

/// Adds a defect, found by a later node or, with `found_by` none, the
/// operator's words that sent a gated node back to work (PRD
/// mission-human-gate D-11), and answers its key; past `DEFECT_LIMIT` it is
/// refused.
pub(crate) fn push_defect(
    lines: &mut Vec<Criterion>,
    text: String,
    found_by: Option<String>,
    by: Recorded,
) -> Result<String, String> {
    let defects = lines
        .iter()
        .filter(|line| line.kind == CriterionKind::Defect)
        .count();
    if defects >= DEFECT_LIMIT {
        return Err("mission_defects_too_many".into());
    }
    let next = lines
        .iter()
        .filter_map(|line| line.key.strip_prefix('d')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let key = format!("d{next}");
    let mut line = Criterion::new(key.clone(), CriterionKind::Defect);
    line.text = Some(text);
    line.found_by = found_by;
    line.by = Some(by);
    lines.push(line);
    Ok(key)
}

/// The commits a node's lines are judged against now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heads<'a> {
    /// The commit the node's work folder is on, which a check command's
    /// line is for, as for `pull`; `None` when Hide cannot read it.
    pub work: Option<&'a str>,
    /// The head of the node's pull request as the last read names it, which
    /// its CI line is for, and its check line whatever the work folder has
    /// out; `None` when no read names it.
    pub pull: Option<&'a str>,
    /// The node's pull request is merged and its CI line passed on the
    /// merged head: a check that passed on an earlier commit stands.
    pub landed: bool,
}

/// The keys of the lines that keep a node from being done against `heads`.
pub(crate) fn unmet<'a>(lines: &'a [Criterion], heads: Heads<'_>) -> Vec<&'a str> {
    lines
        .iter()
        .filter(|line| !line.met(heads))
        .map(|line| line.key.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A work folder at `head`, with no pull request read.
    fn work(head: Option<&str>) -> Heads<'_> {
        Heads {
            work: head,
            ..Heads::default()
        }
    }
    use crate::missions::CiResult;
    use crate::model::CiEnd;

    fn by(role: Role) -> Recorded {
        Recorded {
            role,
            name: "w".into(),
            agent_id: Some("agent-2".into()),
            at_unix_ms: 1,
        }
    }

    /// The line with every slot its plan asked for taken by an agent, as the
    /// Conductor's bindings leave it.
    fn bound(mut line: Criterion) -> Criterion {
        for (at, checker) in line.checkers.iter_mut().enumerate() {
            checker.agent_id = Some(format!("agent-{}", at + 10));
        }
        line.settle();
        line
    }

    fn worker(agent: &str) -> Worker {
        Worker {
            agent: agent.into(),
            profile: None,
            model: Some("m".into()),
            effort: None,
            effort_auto: false,
        }
    }

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn a_check_passed_on_an_older_commit_is_open_again() {
        let mut line = Criterion::new("check", CriterionKind::Check);
        assert_eq!(
            line.record(true, None, None, None, false, by(Role::Worker)),
            Err("mission_commit_required".into())
        );
        line.record(
            true,
            None,
            None,
            Some(A[..7].into()),
            false,
            by(Role::Worker),
        )
        .unwrap();
        assert!(line.met(work(Some(A))));
        assert_eq!(line.shown(work(Some(B))), CriterionState::Open);
        assert!(!line.met(work(Some(B))));
        // A work folder Hide cannot read proves nothing (D-16).
        assert_eq!(line.shown(work(None)), CriterionState::Open);
        // Landed with its CI passed on the merged head, the earlier pass
        // stands, whatever commit the merge left as the head.
        let landed = Heads {
            work: Some(B),
            pull: Some(B),
            landed: true,
        };
        assert!(line.met(landed));
        // A check that never passed is not made to pass by the landing.
        assert!(!Criterion::new("check", CriterionKind::Check).met(landed));
    }

    #[test]
    fn a_failed_check_gets_one_rerun_per_commit_and_a_repeat_changes_nothing() {
        let mut line = Criterion::new("check", CriterionKind::Check);
        let fail = |line: &mut Criterion, commit: &str, rerun: bool| {
            line.record(
                false,
                None,
                None,
                Some(commit.into()),
                rerun,
                by(Role::Worker),
            )
        };
        assert!(fail(&mut line, A, false).unwrap().changed);
        // The same failure sent again is the same record.
        assert_eq!(fail(&mut line, A, false).unwrap(), Effect::default());
        // Its rerun failing too sends the node back to work.
        assert_eq!(
            fail(&mut line, A, true).unwrap(),
            Effect {
                changed: true,
                spent: true
            }
        );
        assert_eq!(fail(&mut line, A, true).unwrap(), Effect::default());
        assert_eq!(
            line.record(true, None, None, Some(A.into()), true, by(Role::Worker)),
            Err("mission_rerun_spent".into())
        );
        // A new commit gets its own rerun.
        fail(&mut line, B, false).unwrap();
        let passed = line
            .record(true, None, None, Some(B.into()), true, by(Role::Worker))
            .unwrap();
        assert!(passed.changed && !passed.spent);
        assert_eq!((line.state, line.reruns), (CriterionState::Pass, 1));
    }

    #[test]
    fn a_review_follows_its_rule_and_only_its_checkers_record_it() {
        let input = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::Majority,
            by: vec![worker("codex"), worker("claude"), worker("pi")],
        };
        let lines = plan_lines(
            &[],
            &["works".into()],
            std::slice::from_ref(&input),
            true,
            true,
        );
        let keys: Vec<&str> = lines.iter().map(|line| line.key.as_str()).collect();
        assert_eq!(keys, ["c1", "check", "review"]);
        let mut review = bound(lines[2].clone());
        assert_eq!(
            review.record(true, None, None, None, false, by(Role::Worker)),
            Err("mission_criterion_not_yours".into())
        );
        review
            .record_checker(0, true, Answer::default(), 2, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Open);
        review
            .record_checker(1, false, Answer::default(), 2, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Open);
        review
            .record_checker(2, true, Answer::default(), 2, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Pass);
        let mut all = review.clone();
        all.rule = Some(Rule::All);
        all.settle();
        assert_eq!(all.state, CriterionState::Fail);
        // A replan that keeps a checker keeps its answer.
        let again = plan_lines(&[review], &["works".into()], &[input], false, true);
        assert_eq!(again[1].checkers[0].state, CriterionState::Pass);
        assert_eq!(again[1].state, CriterionState::Pass);
    }

    /// with-hide/hide-private#655: a slot nobody took is no answer the line
    /// waits for, and a line with no slot taken waits for the first.
    #[test]
    fn a_review_waits_on_no_slot_that_nobody_took() {
        let input = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex"), worker("claude"), worker("pi")],
        };
        let lines = plan_lines(&[], &["works".into()], &[input], false, true);
        let mut review = lines[1].clone();
        assert_eq!(review.state, CriterionState::Open);
        review.checkers[0].agent_id = Some("agent-10".into());
        review.checkers[1].agent_id = Some("agent-11".into());
        review
            .record_checker(0, true, Answer::default(), 1, u32::MAX)
            .unwrap();
        assert_eq!(
            review.state,
            CriterionState::Open,
            "agent-11 has not answered"
        );
        review
            .record_checker(1, true, Answer::default(), 2, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Pass);
    }

    /// with-hide/hide-private#655: of answers on different heads the newest
    /// answer's head decides; answers that name no head are all current.
    #[test]
    fn a_review_is_decided_by_the_newest_head_answered() {
        let input = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex"), worker("claude")],
        };
        let lines = plan_lines(&[], &["works".into()], &[input], false, true);
        let mut review = bound(lines[1].clone());
        let on = |head: &str| Answer {
            evidence: Some("it ran".into()),
            commit: Some(head.into()),
            ..Answer::default()
        };
        review
            .record_checker(0, false, on("a1b2c3d4e5f6"), 1, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Fail);
        review
            .record_checker(1, true, on("b2c3d4e5f6a1"), 2, u32::MAX)
            .unwrap();
        assert_eq!(
            review.state,
            CriterionState::Pass,
            "the first answer is of an older head"
        );
        // An answer given later decides, whatever head it names; the same
        // answer sent again is no new answer.
        assert!(
            !review
                .record_checker(1, true, on("b2c3d4e5f6a1"), 3, u32::MAX)
                .unwrap()
        );
        let again = Answer {
            evidence: Some("again".into()),
            commit: Some("a1b2c3d4e5f6".into()),
            ..Answer::default()
        };
        review.record_checker(0, false, again, 4, u32::MAX).unwrap();
        assert_eq!(review.state, CriterionState::Fail);
        // With no head named by anyone, every answer counts.
        let mut unnamed = bound(lines[1].clone());
        unnamed
            .record_checker(0, false, Answer::default(), 1, u32::MAX)
            .unwrap();
        unnamed
            .record_checker(1, true, Answer::default(), 2, u32::MAX)
            .unwrap();
        assert_eq!(unnamed.state, CriterionState::Fail);
    }

    /// with-hide/hide-private#655: a checker taken after the line passed is
    /// one more it waits for, and the count the map draws follows.
    #[test]
    fn a_checker_bound_after_the_line_passed_opens_it_again() {
        let input = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex"), worker("claude"), worker("pi")],
        };
        let lines = plan_lines(&[], &["works".into()], &[input], false, true);
        let mut review = lines[1].clone();
        review.bind("agent-10", "codex", |_| false).unwrap();
        review
            .record_checker(0, true, Answer::default(), 1, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Pass);
        review.bind("agent-11", "claude", |_| false).unwrap();
        assert_eq!(review.state, CriterionState::Open);
        assert_eq!(
            review.tally,
            Some(Tally {
                passed: 1,
                total: 2
            })
        );
        // The same registration again binds nothing; a kind nobody asked for
        // is refused.
        review.bind("agent-11", "claude", |_| false).unwrap();
        assert_eq!(review.checkers[2].agent_id, None);
        assert_eq!(
            review.bind("agent-12", "grok", |_| false),
            Err("mission_checker_unknown\u{1f}the line names no grok checker".into())
        );
        review
            .record_checker(1, true, Answer::default(), 2, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Pass);
    }

    /// with-hide/hide-private#655: the tally counts the checkers that decide
    /// the line, so an empty slot and an answer of an older head are not in
    /// it, and a line asking one checker has none.
    #[test]
    fn the_tally_counts_the_checkers_that_decide_the_line() {
        let two_of_three = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex"), worker("claude"), worker("pi")],
        };
        let lines = plan_lines(&[], &["works".into()], &[two_of_three], false, true);
        let mut review = lines[1].clone();
        assert_eq!(review.tally, None, "none bound");
        review.bind("agent-10", "codex", |_| false).unwrap();
        review.bind("agent-11", "claude", |_| false).unwrap();
        let on = |head: &str| Answer {
            commit: Some(head.into()),
            ..Answer::default()
        };
        review
            .record_checker(0, true, on("a1b2c3d4e5f6"), 1, u32::MAX)
            .unwrap();
        assert_eq!(
            review.tally,
            Some(Tally {
                passed: 1,
                total: 2
            })
        );
        review
            .record_checker(1, false, on("b2c3d4e5f6a1"), 2, u32::MAX)
            .unwrap();
        assert_eq!(
            review.tally,
            Some(Tally {
                passed: 0,
                total: 1
            }),
            "the first answer is of an older head"
        );
        let one = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex")],
        };
        let mut single = plan_lines(&[], &["works".into()], &[one], false, true)[1].clone();
        single.bind("agent-10", "codex", |_| false).unwrap();
        assert_eq!(single.tally, None);
        // A line saved with a count reads it from its checkers, not the book.
        let mut saved: Criterion =
            serde_json::from_value(serde_json::to_value(&review).unwrap()).unwrap();
        assert_eq!(saved.tally, None);
        saved.count_tally();
        assert_eq!(saved.tally, review.tally);
    }

    /// A review's or verification's rounds are the most heads any one of
    /// its checkers answered: a second checker on the same head, the same
    /// answer again, or a slow checker's answer on a head another moved past
    /// adds none; a checker's answer on another head than its last opens the
    /// next round, whatever it says, and a skip keeps the count (mission-82).
    #[test]
    fn a_check_by_others_counts_one_round_for_each_head_its_checkers_answer() {
        for kind in [CheckKind::Review, CheckKind::Verify] {
            let input = CheckInput {
                kind,
                rule: Rule::All,
                by: vec![worker("codex"), worker("claude")],
            };
            let lines = plan_lines(&[], &["works".into()], &[input], false, true);
            let mut line = bound(lines[1].clone());
            assert_eq!(line.kind, kind.kind());
            assert_eq!(line.rounds, 0);
            let answer = |line: &mut Criterion, slot: usize, pass: bool, head: Option<&str>, at| {
                line.record_checker(
                    slot,
                    pass,
                    Answer {
                        evidence: Some(format!("{pass} on {head:?}")),
                        commit: head.map(str::to_owned),
                        ..Answer::default()
                    },
                    at,
                    u32::MAX,
                )
                .unwrap()
            };
            assert!(answer(&mut line, 0, false, Some("a1b2c3d4e5f6"), 1));
            assert_eq!(line.rounds, 1, "{kind:?}");
            assert!(!answer(&mut line, 0, false, Some("a1b2c3d4e5f6"), 2));
            answer(&mut line, 1, true, Some("a1b2c3d"), 3);
            assert_eq!((line.state, line.rounds), (CriterionState::Fail, 1));
            answer(&mut line, 0, true, Some("b2c3d4e5f6a1"), 4);
            assert_eq!(line.rounds, 2, "{kind:?}");
            // A slow checker's answer on the head the other moved past opens
            // no round: each checker counts its own heads.
            answer(&mut line, 1, false, Some("a1b2c3d4e5f6"), 5);
            assert_eq!((line.state, line.rounds), (CriterionState::Fail, 2));
            answer(&mut line, 1, false, Some("b2c3d4e5f6a1"), 6);
            assert_eq!(line.rounds, 2, "{kind:?}");
            answer(&mut line, 1, false, Some("c3d4e5f6a1b2"), 7);
            assert_eq!((line.state, line.rounds), (CriterionState::Fail, 3));
            line.skip("issues #1".into(), None, None, by(Role::Conductor));
            assert_eq!((line.state, line.rounds), (CriterionState::Skipped, 3));
        }
    }

    /// A node with no pull request names no head: there each new answer of
    /// a checker is its next round, as it answers again only on new work,
    /// so a review failing round after round reaches the limit (mission-82
    /// review, S2). A fresh checker in an ended one's slot keeps counting
    /// from the slot's rounds.
    #[test]
    fn a_check_with_no_head_counts_each_new_answer_of_a_checker_as_a_round() {
        let input = CheckInput {
            kind: CheckKind::Verify,
            rule: Rule::All,
            by: vec![worker("codex")],
        };
        let lines = plan_lines(&[], &["works".into()], &[input], false, true);
        let mut line = bound(lines[1].clone());
        let answer = |line: &mut Criterion, pass: bool, evidence: &str, at| {
            line.record_checker(
                0,
                pass,
                Answer {
                    evidence: Some(evidence.into()),
                    ..Answer::default()
                },
                at,
                u32::MAX,
            )
            .unwrap()
        };
        answer(&mut line, false, "two findings", 1);
        assert!(
            !answer(&mut line, false, "two findings", 2),
            "the same answer again"
        );
        assert_eq!(line.rounds, 1);
        answer(&mut line, false, "one finding left", 3);
        answer(&mut line, false, "still one", 4);
        assert_eq!((line.state, line.rounds), (CriterionState::Fail, 3));
        line.bind("agent-20", "codex", |_| true).unwrap();
        answer(&mut line, true, "fixed", 5);
        assert_eq!((line.state, line.rounds), (CriterionState::Pass, 4));
    }

    /// with-hide/hide#3295: the re-look is one round of the line, the head of
    /// its newest answer, so the refusal past the limit is the line's. At
    /// limit 1 the line stops at round 1; the re-look fails on head two, and
    /// the other checker's answer on that head is the same round; a third
    /// head is refused to both, and to a checker bound in a free place while
    /// the line stands stopped, which may only answer the round the line is
    /// on; a checker correcting its answer on the same head opens nothing.
    #[test]
    fn past_the_limit_only_an_answer_on_a_new_head_of_the_line_is_refused() {
        let input = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex"), worker("claude"), worker("codex")],
        };
        let lines = plan_lines(&[], &["works".into()], &[input], false, true);
        let mut line = bound(lines[1].clone());
        line.checkers[2].agent_id = None;
        line.settle();
        let on = |head: &str, pass: bool| Answer {
            evidence: Some(format!("{pass} on {head}")),
            commit: Some(head.into()),
            ..Answer::default()
        };
        let limit = 1;
        let (one, two, three) = ("a1b2c3d4e5f6", "b2c3d4e5f6a1", "c3d4e5f6a1b2");
        line.record_checker(0, false, on(one, false), 1, limit)
            .unwrap();
        line.record_checker(1, false, on(one, false), 2, limit)
            .unwrap();
        assert!(line.budget_spent(limit));
        // The re-look fails on its first answer; the other checker's answer
        // on the same head is that round's.
        line.record_checker(0, false, on(two, false), 3, limit)
            .unwrap();
        line.record_checker(1, true, on(two, true), 4, limit)
            .unwrap();
        assert_eq!((line.state, line.rounds), (CriterionState::Fail, 2));
        let stopped = line.clone();
        for slot in [0, 1] {
            assert_eq!(
                line.record_checker(slot, true, on(three, true), 5, limit),
                Err("mission_relook_spent".into())
            );
        }
        line.bind("agent-30", "codex", |_| false).unwrap();
        assert_eq!(line.checkers[2].rounds, 0);
        assert_eq!(
            line.record_checker(2, true, on(three, true), 6, limit),
            Err("mission_relook_spent".into()),
            "a checker in a free place does not end the stop on a new head"
        );
        line.record_checker(2, false, on(two, false), 7, limit)
            .unwrap();
        assert_eq!((line.state, line.rounds), (CriterionState::Fail, 2));
        // A correction on the same head is no round.
        line.record_checker(1, false, on(two, false), 8, limit)
            .unwrap();
        assert_eq!(line.rounds, stopped.rounds);
    }

    /// A checker whose registration ended never answers again: a fresh one
    /// of the same agent takes its slot, with its old answer gone, so the
    /// line waits for the fresh answer instead of standing open for good
    /// (an ended checker with no answer) or kept by a stale one. A slot
    /// whose checker still lives is never taken.
    #[test]
    fn a_fresh_checker_takes_the_slot_of_one_that_ended() {
        let input = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex"), worker("claude")],
        };
        let lines = plan_lines(&[], &["works".into()], &[input], false, true);
        let mut review = lines[1].clone();
        review.bind("agent-10", "codex", |_| false).unwrap();
        review.bind("agent-11", "claude", |_| false).unwrap();
        review
            .record_checker(1, true, Answer::default(), 1, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Open, "agent-10 never answers");
        // Every slot taken and both checkers alive: nothing is free.
        assert_eq!(
            review.bind("agent-12", "codex", |_| false),
            Err(
                "mission_checker_unknown\u{1f}every codex place is held by a live checker: agent-10"
                    .into()
            )
        );
        let ended = |id: &str| id == "agent-10";
        review.bind("agent-12", "codex", ended).unwrap();
        assert_eq!(review.checkers[0].agent_id.as_deref(), Some("agent-12"));
        assert_eq!(review.checkers[1].agent_id.as_deref(), Some("agent-11"));
        review
            .record_checker(0, true, Answer::default(), 2, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Pass);
        // A failed answer leaves with its checker: the line waits again.
        review
            .record_checker(1, false, Answer::default(), 3, u32::MAX)
            .unwrap();
        assert_eq!(review.state, CriterionState::Fail);
        review
            .bind("agent-13", "claude", |id| id == "agent-11")
            .unwrap();
        assert_eq!(review.checkers[1].state, CriterionState::Open);
        assert_eq!(review.checkers[1].at_unix_ms, None);
        assert_eq!(review.state, CriterionState::Open);
        // Another agent's ended slot is not this agent's to take.
        assert_eq!(
            review.bind("agent-14", "pi", |_| true),
            Err("mission_checker_unknown\u{1f}the line names no pi checker".into())
        );
    }

    /// A replan that keeps the review line keeps its rounds, its current
    /// worker's budget and each checker's rounds, as it keeps its checkers'
    /// answers and its skip, so the same
    /// plan applied again leaves the count where the reviews put it.
    #[test]
    fn a_replan_that_keeps_the_review_keeps_its_rounds() {
        let input = CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker("codex")],
        };
        let plan = |existing: &[Criterion]| {
            plan_lines(
                existing,
                &["works".into()],
                std::slice::from_ref(&input),
                false,
                true,
            )
        };
        let mut lines = plan(&[]);
        lines[1] = bound(lines[1].clone());
        for head in ["a1b2c3d4e5f6", "b2c3d4e5f6a1"] {
            lines[1]
                .record_checker(
                    0,
                    false,
                    Answer {
                        evidence: Some(head.into()),
                        commit: Some(head.into()),
                        ..Answer::default()
                    },
                    1,
                    u32::MAX,
                )
                .unwrap();
        }
        assert_eq!(lines[1].rounds, 2);
        // A fresh worker's budget, which the replan keeps too.
        lines[1].fresh_budget();
        let again = plan(&lines);
        assert_eq!(
            (again[1].state, again[1].rounds, again[1].checkers[0].rounds),
            (CriterionState::Fail, 2, 2)
        );
        assert_eq!((again[1].budget_from, again[1].budget_rounds()), (2, 0));
    }

    /// A replan that hands a review slot to another worker carries the
    /// slot's rounds to it, as a fresh checker in an ended one's slot does,
    /// so the next head the new worker answers is the line's next round and
    /// the limit comes when it should (mission-82 review O6).
    #[test]
    fn a_replan_that_hands_a_slot_to_another_worker_counts_on_from_its_rounds() {
        let input = |agent: &str| CheckInput {
            kind: CheckKind::Review,
            rule: Rule::All,
            by: vec![worker(agent)],
        };
        let mut lines = plan_lines(&[], &["works".into()], &[input("codex")], false, true);
        lines[1] = bound(lines[1].clone());
        for head in ["a1b2c3d4e5f6", "b2c3d4e5f6a1"] {
            lines[1]
                .record_checker(
                    0,
                    false,
                    Answer {
                        commit: Some(head.into()),
                        ..Answer::default()
                    },
                    1,
                    u32::MAX,
                )
                .unwrap();
        }
        let mut again = plan_lines(&lines, &["works".into()], &[input("claude")], false, true);
        assert_eq!((again[1].rounds, again[1].checkers[0].rounds), (2, 2));
        again[1] = bound(again[1].clone());
        again[1]
            .record_checker(
                0,
                false,
                Answer {
                    commit: Some("c3d4e5f6a1b2".into()),
                    ..Answer::default()
                },
                2,
                u32::MAX,
            )
            .unwrap();
        assert_eq!((again[1].state, again[1].rounds), (CriterionState::Fail, 3));
    }

    /// A line saved before the rounds, the count of failures in a row it
    /// kept then included, reads as no round yet and writes no old count.
    #[test]
    fn a_review_line_from_before_the_rounds_reads_no_round() {
        let line: Criterion = serde_json::from_str(
            r#"{"key":"review","kind":"review","state":"fail","fails_in_a_row":2}"#,
        )
        .unwrap();
        assert_eq!(line.rounds, 0);
        let written = serde_json::to_string(&line).unwrap();
        assert!(!written.contains("fails_in_a_row") && !written.contains("rounds"));
    }

    /// with-hide/hide#2080 review: a run queued or running again after a
    /// failure leaves the line open, not failed, while it still counts as
    /// the rerun.
    #[test]
    fn a_ci_line_is_open_while_a_run_after_its_failure_has_not_finished() {
        let mut line = Criterion::new("ci", CriterionKind::Ci);
        line.read_ci(A, CiEnd::Ended(CiResult::Failed), 1);
        line.read_ci(A, CiEnd::Running, 2);
        assert_eq!((line.state, line.rerunning), (CriterionState::Open, true));
        assert!(
            line.read_ci(A, CiEnd::Ended(CiResult::Failed), 3).spent,
            "its rerun failed"
        );
    }

    /// with-hide/hide#2463: a CI line skipped while no head was known (GitHub
    /// could not be read) keeps the skip, and who made it, when the first read
    /// names a head; a later head opens it again.
    #[test]
    fn a_skip_made_before_any_head_was_read_stands_for_the_first_head_read() {
        let mut line = Criterion::new("ci", CriterionKind::Ci);
        assert!(line.skip("GitHub unreadable".into(), None, None, by(Role::Conductor)));
        let effect = line.read_ci(A, CiEnd::Ended(CiResult::Failed), 5);
        assert!(effect.changed, "the head is recorded");
        assert_eq!(line.state, CriterionState::Skipped);
        assert!(line.skip.is_some());
        assert_eq!(line.by.as_ref().map(|by| by.role), Some(Role::Conductor));
        assert_eq!(line.commit.as_deref(), Some(A));
        line.read_ci(B, CiEnd::Running, 6);
        assert_eq!(line.state, CriterionState::Open);
        assert!(line.skip.is_none());
    }

    #[test]
    fn a_ci_fail_then_pass_on_one_head_counts_its_rerun() {
        let mut line = Criterion::new("ci", CriterionKind::Ci);
        line.read_ci(A, CiEnd::Ended(CiResult::Failed), 1);
        line.read_ci(A, CiEnd::Running, 2);
        assert!(line.rerunning);
        line.read_ci(A, CiEnd::Ended(CiResult::Passed), 3);
        assert_eq!((line.state, line.reruns), (CriterionState::Pass, 1));
        // A failure on a rerun sends the node back; a new head starts over.
        let mut again = Criterion::new("ci", CriterionKind::Ci);
        again.read_ci(A, CiEnd::Ended(CiResult::Failed), 1);
        again.read_ci(A, CiEnd::Running, 2);
        assert!(again.read_ci(A, CiEnd::Ended(CiResult::Failed), 3).spent);
        again.read_ci(B, CiEnd::Running, 4);
        assert_eq!((again.state, again.reruns), (CriterionState::Open, 0));
    }

    /// B13, D-14, D-15: one rerun per head however often GitHub's runs go
    /// round, and a spent line still follows the run that finished last on
    /// its head: a run someone started again that passed is a pass
    /// (with-hide/hide #2075, #2077), and the node is sent back once.
    #[test]
    fn a_ci_gets_one_rerun_per_head_and_follows_the_last_run_after_it() {
        let mut line = Criterion::new("ci", CriterionKind::Ci);
        line.read_ci(A, CiEnd::Ended(CiResult::Failed), 1);
        line.read_ci(A, CiEnd::Running, 2);
        assert!(line.read_ci(A, CiEnd::Ended(CiResult::Failed), 3).spent);
        line.read_ci(A, CiEnd::Running, 4);
        assert!(line.read_ci(A, CiEnd::Ended(CiResult::Passed), 5).changed);
        assert_eq!(line.state, CriterionState::Pass);
        let again = line.read_ci(A, CiEnd::Ended(CiResult::Failed), 6);
        assert!(again.changed && !again.spent, "the node was sent back once");
        assert_eq!(line.state, CriterionState::Fail);
        // A pass on its rerun, then another failure on the same head,
        // spends it as well, and a later pass is still read.
        let mut passed = Criterion::new("ci", CriterionKind::Ci);
        passed.read_ci(A, CiEnd::Ended(CiResult::Failed), 1);
        passed.read_ci(A, CiEnd::Ended(CiResult::Passed), 2);
        passed.read_ci(A, CiEnd::Running, 3);
        assert!(passed.read_ci(A, CiEnd::Ended(CiResult::Failed), 4).spent);
        passed.read_ci(A, CiEnd::Ended(CiResult::Passed), 5);
        assert_eq!(passed.state, CriterionState::Pass);
        passed.read_ci(B, CiEnd::Ended(CiResult::Passed), 6);
        assert_eq!((passed.state, passed.reruns), (CriterionState::Pass, 0));
    }

    /// B2, B7: a replan with another check command opens its line, though
    /// the commit is the same.
    #[test]
    fn a_changed_check_command_opens_its_line_again() {
        let mut lines = plan_lines(&[], &["works".into()], &[], true, true);
        lines[1]
            .record(true, None, None, Some(A.into()), false, by(Role::Worker))
            .unwrap();
        assert!(plan_lines(&lines, &["works".into()], &[], true, true)[1].met(work(Some(A))));
        let changed = plan_lines(&lines, &["works".into()], &[], true, false);
        assert_eq!(changed[1].state, CriterionState::Open);
        assert_eq!(changed[1].commit, None);
    }

    #[test]
    fn a_defect_takes_the_next_key_and_the_cap_refuses_one_more() {
        let mut lines = Vec::new();
        for _ in 0..DEFECT_LIMIT {
            add_defect(&mut lines, "x".into(), "b".into(), by(Role::Conductor)).unwrap();
        }
        assert_eq!(lines.last().unwrap().key, format!("d{DEFECT_LIMIT}"));
        assert_eq!(
            add_defect(&mut lines, "x".into(), "b".into(), by(Role::Conductor)),
            Err("mission_defects_too_many".into())
        );
        assert_eq!(unmet(&lines, Heads::default()).len(), DEFECT_LIMIT);
    }
}
