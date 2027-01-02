//! Each open repository's pull requests, read through the operator's own `gh`.
//!
//! Hide holds no GitHub token and makes no network call: every remote fact
//! here comes from a `gh` subprocess that authenticates as the person running
//! the app. That is the whole security boundary, and it is why "gh is not
//! installed" and "gh is not logged in" are first-class states rather than
//! errors - they are the normal condition of a machine that has not opted in.
//!
//! Like the worktree reader, the subprocess runs on a worker thread: `gh pr
//! list` reaches the network and routinely takes a second or more, which would
//! otherwise be a second of coordinator latency for every engine pane event.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Deserialize;

pub(crate) mod card;
mod commits;
mod file;
pub(crate) mod host;
pub(crate) mod runs;

use crate::code_host::{
    ChangeHead, ChangeHeadFailure, CreateFailure, DueRead, Feedback, HostFailure, HostReads,
    MergedHead, Place, RepositoryRef, SearchTarget, Standing,
};
use crate::model::{
    ExtraQuery, GithubFailureCategory, GithubProjectSnapshot, GithubStatusSnapshot, MergeState,
    PR_REVIEWER_LIMIT, PartRead, PrFailedCheck, PrReviewer, PrReviewerState, PullRequestBadge,
    PullRequestChecks, PullRequestSnapshot, PullRequestWork, RepositoryIdentity, ReviewDecision,
    ReviewRequest, ReviewRequestKind,
};
use crate::node_access::NodeLink;
use hide_node_link::gh::{
    AUTH_STATUS, GhAnswer, OUTSIDE_PR_FIELDS, PLAN_PR_FIELDS, PR_FEEDBACK_FIELDS,
    REVIEW_ASKED_FIELDS, REVIEW_ASKED_SEARCH, SEARCH_ISSUE_FIELDS, SEARCH_LIMIT, SEARCH_PR_FIELDS,
    VIEWER_LOGIN, WAIT_PR_FIELDS, is_number,
};
pub(crate) use hide_node_link::gh::{SEARCH_QUERY_LIMIT, SEARCH_REPOSITORY_LIMIT};
use hide_node_link::protocol::Call;

/// The node bounds one `gh` command at fifteen seconds.
const GH_CALL_TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) use hide_node_link::gh::PULL_REQUEST_LIMIT;
use hide_node_link::gh::{
    GhVersion, ISSUE_LIST_FIELDS, ISSUE_LIST_LIMIT, ISSUE_LIST_PROJECT_FIELDS, ISSUE_LIST_SEARCH,
    MERGED_PROOF_FIELDS, MERGED_PROOF_LIMIT, MINIMUM_VERSION, OPEN_CHECK_FIELDS,
    PULL_REQUEST_FIELDS, VERSION,
};

/// A pull request's check rollup as it was last read, by number and head
/// commit. A settled pull request's checks are not asked for again, so this
/// is where one that was read while it was open is still found.
type KnownChecks = HashMap<(u32, String), PullRequestChecks>;

/// Linked issues GitHub answered for with nothing Hide can draw (gone,
/// transferred, private to this login), by when it said so. Each read used to
/// ask for every one again, and a repository whose issues moved elsewhere
/// asked for a hundred of them a minute; one is asked again only after
/// `UNRESOLVED_LINK_RETRY`, and only while something still links it.
type UnresolvedLinks = std::collections::BTreeMap<crate::issues::IssueReference, Instant>;

const UNRESOLVED_LINK_RETRY: Duration = Duration::from_secs(60 * 60);

/// What GitHub's read carries from one answer of a project to the next,
/// while the project is read at the same place.
struct Carried {
    place: Place,
    /// Kept across a failed read, so a pull request that merged while GitHub
    /// was unreachable still has the checks it was last seen with.
    checks: KnownChecks,
    unresolved: UnresolvedLinks,
    /// Whether the log already says this repository's server is not known,
    /// so it says so once, not every pass.
    server_unknown_logged: bool,
}

/// The Projects fields of an issue read that GitHub refused, with `gh`'s
/// reason, for the signed-in token that was refused (`ProjectFields`).
type RefusedProjects = Mutex<Option<(u64, String)>>;

/// What a pass knows about the Projects fields of an issue read. A token
/// without `read:project`, or a GitHub Enterprise server with no Projects,
/// refuses them while it answers the rest of the read, and goes on refusing
/// until the token changes: such a refusal is remembered for the token, and
/// every read until then asks without them, once instead of twice. A
/// refusal for another reason (the network) is not remembered.
pub(crate) struct ProjectFields<'a> {
    /// The signed-in token, as `gh auth status`'s answer names it with its
    /// account and scopes, hashed: `gh auth refresh -s read:project` or
    /// another login is another token.
    token: u64,
    refused: &'a RefusedProjects,
}

impl ProjectFields<'_> {
    fn refusal(&self) -> Option<String> {
        match &*self.refused.lock().unwrap_or_else(PoisonError::into_inner) {
            Some((token, reason)) if *token == self.token => Some(reason.clone()),
            _ => None,
        }
    }

    fn remember(&self, reason: &str) {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((self.token, reason.to_owned()));
    }
}

/// Whether `gh` refused an issue read for its Projects fields alone: the
/// token lacks `read:project`, or the server has no Projects. These are
/// `gh`'s own words for the two, the ones it ignores the same refusal by
/// (`ProjectsV2IgnorableError`, cli/cli `api/queries_projects_v2.go`).
fn projects_refused(reason: &str) -> bool {
    reason.contains("field requires one of the following scopes: ['read:project']")
        || reason.contains("Field 'projectItems' doesn't exist on type 'Issue'")
}

/// The signed-in account `gh` reads GitHub as.
struct Signed {
    /// The account's login, `None` when it could not be read.
    viewer: Option<String>,
    /// The servers `gh` is signed in to, as `auth status` names them: the
    /// only ones it can have answered from. An answer that is empty or cannot
    /// be read (a `gh` before 2.72 prints it to stderr) names none.
    servers: Vec<String>,
    /// The token, as [`ProjectFields::token`] names it.
    token: u64,
}

/// GitHub's read of its projects ([`HostReads`]): one `gh` sign-in check
/// per pass, and what each project carries from one answer to the next.
#[derive(Default)]
pub(crate) struct GithubReads {
    refused: RefusedProjects,
    carried: HashMap<PathBuf, Carried>,
}

impl HostReads for GithubReads {
    fn read(&mut self, node: &dyn NodeLink, due: &[DueRead<'_>]) -> Vec<GithubProjectSnapshot> {
        // One authentication check for the pass, not one per repository: `gh
        // auth status` is the same answer every time and it is the expensive
        // half of an unauthenticated machine's cost.
        let authentication = std::cell::OnceCell::new();
        due.iter()
            .map(|due| {
                let carried = match self.carried.remove(due.root) {
                    Some(carried) if carried.place == *due.place => carried,
                    _ => Carried {
                        place: due.place.clone(),
                        checks: KnownChecks::default(),
                        unresolved: UnresolvedLinks::new(),
                        server_unknown_logged: false,
                    },
                };
                let Carried {
                    place,
                    checks,
                    mut unresolved,
                    mut server_unknown_logged,
                } = carried;
                let answer = read_root(
                    node,
                    (&authentication, &self.refused),
                    due,
                    &checks,
                    &mut unresolved,
                );
                let checks = carried_checks(&answer, checks);
                if let Some(identity) = &answer.repository {
                    let unknown = identity.repository.is_none();
                    if unknown && !server_unknown_logged {
                        crate::diagnostic!(serde_json::json!({
                            "component": "github",
                            "kind": "repository.server_unknown",
                            "root": answer.root_path,
                            "repository": identity.name,
                        }));
                    }
                    server_unknown_logged = unknown;
                }
                self.carried.insert(
                    due.root.to_path_buf(),
                    Carried {
                        place,
                        checks,
                        unresolved,
                        server_unknown_logged,
                    },
                );
                answer
            })
            .collect()
    }

    fn forget(&mut self, asked: &dyn Fn(&Path) -> bool) {
        self.carried.retain(|root, _| asked(root));
    }
}

/// One repository's answer.
fn read_root(
    node: &dyn NodeLink,
    (authentication, refused): (
        &std::cell::OnceCell<Result<Signed, GhFailure>>,
        &RefusedProjects,
    ),
    due: &DueRead<'_>,
    known: &KnownChecks,
    unresolved: &mut UnresolvedLinks,
) -> GithubProjectSnapshot {
    let started = Instant::now();
    let place = host::where_of(due.place);
    let root_path = due.root_path.to_owned();
    let (project, warning) = match authentication.get_or_init(|| self::authentication(node)) {
        Err(reason) => (
            GithubProjectSnapshot {
                root_path,
                status: GithubStatusSnapshot {
                    available: false,
                    unavailable_reason: Some(reason.reason.clone()),
                    failure_category: Some(reason.category),
                    ..GithubStatusSnapshot::default()
                },
                ..GithubProjectSnapshot::default()
            },
            None,
        ),
        Ok(signed) => read_project(
            node,
            (due.place, &place),
            root_path,
            (
                signed.viewer.as_deref(),
                &signed.servers,
                &ProjectFields {
                    token: signed.token,
                    refused,
                },
            ),
            due.links,
            known,
            unresolved,
        ),
    };
    crate::code_host::read::log_answer(
        crate::code_host::CodeHost::key(&host::GITHUB),
        due.generation,
        &project,
        started,
        warning,
    );
    project
}

/// Authentication is read-only and uses the same bounded subprocess as PR
/// listing. A `gh` older than the commands need, or `gh auth status`
/// failing, is the machine's refusal and fails every read. The signed-in
/// account's login, read once per pass, only tells the operator's own pull
/// requests from others' (PRD work-tab-pr-lens D-25), so failing to read it
/// is `Ok(None)`: the read goes on with "mine" unknown (issue #1189).
fn authentication(node: &dyn NodeLink) -> Result<Signed, GhFailure> {
    use std::hash::{Hash, Hasher};
    supported_version(gh(node, None, &VERSION))?;
    let status = gh(node, None, &AUTH_STATUS)?;
    let mut token = std::collections::hash_map::DefaultHasher::new();
    status.hash(&mut token);
    let token = token.finish();
    // Each server opens its block on a line of its own; what it says of the
    // account is indented under it.
    let servers: Vec<String> = status
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with(char::is_whitespace))
        .map(|line| line.trim().to_ascii_lowercase())
        .collect();
    let login = match gh(node, None, &VIEWER_LOGIN) {
        Ok(login) => login,
        Err(reason) => {
            unread(ExtraQuery::Account, &reason.reason);
            return Ok(Signed {
                viewer: None,
                servers,
                token,
            });
        }
    };
    let login = login.trim();
    if login.is_empty() {
        unread(ExtraQuery::Account, "gh did not name the signed-in account");
    }
    Ok(Signed {
        viewer: (!login.is_empty()).then(|| login.to_owned()),
        servers,
        token,
    })
}

/// Refuses a `gh` older than [`MINIMUM_VERSION`]: it would refuse one of the
/// commands a read sends as an unknown field or flag, and that failure named
/// the field rather than the release to install. Only a version this reads
/// refuses: a `--version` that failed is followed by `auth status`, which
/// names a missing `gh` or a lapsed login as it did before, and a version
/// line this cannot read (an unversioned build prints `DEV`) goes on with a
/// diagnostic, since the commands themselves still fail if it is too old.
fn supported_version(answer: Result<String, GhFailure>) -> Result<(), GhFailure> {
    let output = match answer {
        Ok(output) => output,
        Err(failure) => {
            crate::diagnostic!(serde_json::json!({
                "component": "github",
                "kind": "gh.version_unread",
                "message": failure.reason,
            }));
            return Ok(());
        }
    };
    match GhVersion::of_output(&output) {
        Some(version) if version >= MINIMUM_VERSION => Ok(()),
        Some(version) => Err(GhFailure {
            category: GithubFailureCategory::Outdated,
            reason: format!(
                "gh {version} is older than {MINIMUM_VERSION}, the oldest release Hide reads GitHub with"
            ),
        }),
        None => {
            crate::diagnostic!(serde_json::json!({
                "component": "github",
                "kind": "gh.version_unread",
                "message": output.lines().next().unwrap_or_default(),
            }));
            Ok(())
        }
    }
}

/// States that an extra question went unanswered, with the reason, for the
/// diagnostic log (design principle 13): the operator sees which question,
/// not `gh`'s words.
fn unread(query: ExtraQuery, reason: &str) {
    crate::diagnostic!(serde_json::json!({
        "component": "github",
        "kind": "pull_requests.extra_unread",
        "query": query,
        "message": reason,
    }));
}

/// One repository's answer, and the warning of a read that succeeded
/// without its issues' Projects fields.
fn read_project(
    node: &dyn NodeLink,
    (place, root): (&Place, &Where),
    root_path: String,
    (viewer, servers, fields): (Option<&str>, &[String], &ProjectFields),
    links: &[crate::issues::IssueReference],
    known: &KnownChecks,
    unresolved: &mut UnresolvedLinks,
) -> (GithubProjectSnapshot, Option<String>) {
    let run = |arguments: &[&str]| gh_at(node, root, arguments);
    // The issues share nothing with the pull requests but the repository, so
    // they are read beside them: read one after the other, the issues held
    // every pull request's state back by as long again. The repository's
    // identity is read on its own, so a failed issue read never takes it.
    let (listed, viewed, issues) = std::thread::scope(|scope| {
        let issues = scope.spawn(|| read_issues(node, root, Some(fields), links, unresolved));
        let viewed = scope.spawn(|| read_identity(node, root));
        let listed = list_pull_requests(&run, known);
        let viewed = viewed
            .join()
            .unwrap_or_else(|_| Err(GhFailure::network("gh repository reader failed".to_owned())));
        let listed = listed.map(|mut listed| {
            judge_head_runs(
                &run,
                viewed.as_ref().map(|viewed| viewed.name.as_str()),
                &mut listed,
            );
            listed.pull_requests
        });
        (listed, viewed, issues.join())
    });
    let issues =
        issues.unwrap_or_else(|_| Err(GhFailure::network("gh issue reader failed".to_owned())));
    // `OWNER/NAME` as GitHub names it, without its server, which the
    // repository's own API paths take; the issues name it too when the
    // identity could not be read.
    let repository = match &viewed {
        Ok(viewed) => Ok(viewed.name.clone()),
        Err(failure) => issues
            .as_ref()
            .ok()
            .and_then(|(issues, _)| issues.repository.clone())
            .ok_or_else(|| failure.clone()),
    };
    // The addresses this pass read, which name the server a checkout's
    // repository is on.
    let issue_addresses: Vec<&str> = issues
        .as_ref()
        .map(|(issues, _)| {
            issues
                .issues
                .iter()
                .map(|issue| issue.url.as_str())
                .collect()
        })
        .unwrap_or_default();
    let pull_addresses: Vec<&str> = listed
        .as_ref()
        .map(|pulls| pulls.iter().map(|pull| pull.url.as_str()).collect())
        .unwrap_or_default();
    let addresses: Vec<&str> = pull_addresses
        .iter()
        .chain(&issue_addresses)
        .copied()
        .collect();
    let identity = viewed.map(|viewed| identity_on(place, viewed, servers, &addresses));
    drop((addresses, issue_addresses, pull_addresses));
    let mut pull_requests = match listed {
        Ok(value) => value,
        Err(reason) if reason.category == GithubFailureCategory::NoGithubRemote => {
            return (crate::code_host::read::no_remote(root_path), None);
        }
        // The issues and the repository's identity were read beside the
        // list and stand on their own: a mission admits a worker on another
        // machine by that identity, and a list `gh` refused once took it
        // away with every issue. The previous pull requests are kept as
        // stale (`keep_previous_reads`).
        Err(reason) => {
            let (issues, issues_read, warning) = match issues {
                Ok((issues, warning)) => (issues, PartRead::Read, warning),
                Err(_) => (Default::default(), PartRead::Failed, None),
            };
            let (repository, identity_read) = identity_outcome(&root_path, identity);
            return (
                GithubProjectSnapshot {
                    root_path,
                    issues,
                    issues_read,
                    repository,
                    identity_read,
                    status: failed(reason),
                    ..GithubProjectSnapshot::default()
                },
                warning,
            );
        }
    };
    // The pull request list alone decides whether the read succeeds. The
    // account, the review asks and the merge queue each fill the judgments
    // derived from them, and a failed one leaves those unknown on every pull
    // request, never "no" (issue #1189, replacing PRD work-tab-pr-lens D-25's
    // all-or-nothing rule).
    if let Ok(repository) = &repository {
        recheck_settled(&run, repository, &mut pull_requests, now_unix_ms());
    }
    let unread_queries = add_extra_facts(&run, repository, viewer, &mut pull_requests);
    let (identity, identity_read) = identity_outcome(&root_path, identity);
    match issues {
        Ok((issues, warning)) => (
            GithubProjectSnapshot {
                held: None,
                pull_requests_cut: crate::model::ListCut::default(),
                remotes_not_known: false,
                root_path,
                viewer: viewer.map(str::to_owned),
                issues,
                repository: identity,
                identity_read,
                pull_requests,
                pull_requests_read: true,
                issues_read: PartRead::Read,
                status: GithubStatusSnapshot {
                    available: true,
                    loading: false,
                    stale: false,
                    last_success_at_unix_ms: Some(now_unix_ms()),
                    unavailable_reason: None,
                    failure_category: None,
                    unread_queries,
                    host: None,
                    repository: None,
                },
            },
            warning,
        ),
        Err(reason) => (
            GithubProjectSnapshot {
                root_path,
                viewer: viewer.map(str::to_owned),
                repository: identity,
                identity_read,
                pull_requests,
                pull_requests_read: true,
                issues_read: PartRead::Failed,
                status: GithubStatusSnapshot {
                    unread_queries,
                    ..failed(reason)
                },
                ..Default::default()
            },
            None,
        ),
    }
}

/// The identity a pass read and how its read ended. A failed one is logged:
/// the operator cannot act on it, and the clock asks again
/// ([`GithubProjectSnapshot::read_outcome`]).
fn identity_outcome(
    root_path: &str,
    identity: Result<RepositoryIdentity, GhFailure>,
) -> (Option<RepositoryIdentity>, PartRead) {
    match identity {
        Ok(identity) => (Some(identity), PartRead::Read),
        Err(failure) => {
            crate::diagnostic!(serde_json::json!({
                "component": "github",
                "kind": "repository.identity_unread",
                "root": root_path,
                "reason": failure.reason,
            }));
            (None, PartRead::Failed)
        }
    }
}

/// Fills what the three extra questions tell about each pull request, and
/// returns the ones that went unanswered. Each is asked and judged on its own:
///
/// - the account decides "mine";
/// - the review-requested search, with the account and the request list,
///   decides whether a review was asked of the account or its team;
/// - the facts query decides the merge queue place and the time a review was
///   asked.
///
/// A judgment whose question failed stays unknown on every pull request, and
/// one the list itself answers is still made (a review request naming the
/// account, a request list with nobody who could be the account or its team).
fn add_extra_facts(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    repository: Result<String, GhFailure>,
    viewer: Option<&str>,
    pull_requests: &mut [PullRequestSnapshot],
) -> Vec<ExtraQuery> {
    let mut unread_queries = Vec::new();
    if viewer.is_none() {
        unread_queries.push(ExtraQuery::Account);
    }
    let bases = open_bases(pull_requests, repository.as_deref().ok());
    let (asked, facts) = std::thread::scope(|scope| {
        let facts = scope.spawn(|| {
            repository.and_then(|repository| {
                let facts = read_facts(run, &repository)?;
                Ok((facts, read_base_approvals(run, &repository, &bases)))
            })
        });
        let asked = read_review_asked(run);
        let facts = facts.join().unwrap_or_else(|_| {
            Err(GhFailure::network(
                "gh merge queue reader failed".to_owned(),
            ))
        });
        (asked, facts)
    });
    let asked = match asked {
        Ok(asked) => Some(asked),
        Err(reason) => {
            unread(ExtraQuery::ReviewRequests, &reason.reason);
            unread_queries.push(ExtraQuery::ReviewRequests);
            None
        }
    };
    let facts = match facts {
        Ok(facts) => Some(facts),
        Err(reason) => {
            unread(ExtraQuery::MergeQueue, &reason.reason);
            unread_queries.push(ExtraQuery::MergeQueue);
            unread_queries.push(ExtraQuery::Reviews);
            None
        }
    };
    for pull_request in pull_requests {
        let open = is_open(pull_request);
        let number = pull_request.number;
        let work = &mut pull_request.work;
        work.mine = viewer.map(|viewer| work.author.as_deref() == Some(viewer));
        work.asked_of_me = review_ask(
            open,
            &work.review_requests,
            viewer,
            asked.as_ref().map(|asked| asked.contains(&number)),
        );
        if let Some((facts, approvals)) = &facts {
            let fact = facts.get(&number);
            work.queue = match fact.and_then(|fact| fact.queue_position) {
                Some(position) => crate::model::MergeQueuePlace::At(position),
                None => crate::model::MergeQueuePlace::NotQueued,
            };
            work.review_requested_at_unix_ms = fact.and_then(|fact| fact.review_requested_at);
            // A pull request past the facts query's hundred has no answer:
            // its reviewers stay unknown rather than none.
            if let Some(fact) = fact.filter(|_| open) {
                let (reviewers, more) =
                    reviewers(&work.review_requests, work.author.as_deref(), fact);
                work.reviewers = Some(reviewers);
                work.reviewers_more = more;
                // A base whose rulesets were not read (a failed read, or past
                // the cap) has no count: the classic rule alone may be the
                // smaller one (design principle 10).
                work.required_approvals = approvals
                    .get(&pull_request.base_branch)
                    .copied()
                    .flatten()
                    .and_then(|rulesets| {
                        required_approvals(
                            pull_request.review,
                            [fact.classic_approvals, Some(rulesets)],
                        )
                    });
            }
        }
    }
    unread_queries
}

/// The most base branches one read asks the rulesets of: the bases of the
/// open pull requests review decides, newest pull request first; with no
/// review decision no count is drawn, so nothing is asked. A pull request to another
/// base has no ruleset answer, and its count is unknown (PRD
/// pr-review-status B17).
const APPROVAL_BASE_LIMIT: usize = 4;

fn open_bases(pull_requests: &[PullRequestSnapshot], repository: Option<&str>) -> Vec<String> {
    let mut bases: Vec<String> = Vec::new();
    for pull_request in pull_requests
        .iter()
        .filter(|pull_request| is_open(pull_request) && pull_request.review.is_some())
    {
        if !bases.contains(&pull_request.base_branch) {
            bases.push(pull_request.base_branch.clone());
        }
    }
    if bases.len() > APPROVAL_BASE_LIMIT {
        // Past the cap a base's count is unknown: the log says so once a
        // read, and the screen draws those pull requests without `n/m`.
        crate::diagnostic!(serde_json::json!({
            "component": "github",
            "kind": "pull_requests.approval_bases_capped",
            "repository": repository,
            "bases": bases.len(),
            "read": APPROVAL_BASE_LIMIT,
        }));
        bases.truncate(APPROVAL_BASE_LIMIT);
    }
    bases
}

/// The approvals each base's ruleset rules ask for, `None` for a base whose
/// read failed: an unreadable count is drawn as no number, and only the log
/// says why (B11).
fn read_base_approvals(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    repository: &str,
    bases: &[String],
) -> HashMap<String, Option<u32>> {
    // At most four reads, each its own round trip on a device: asked at once.
    std::thread::scope(|scope| {
        let reads = bases
            .iter()
            .map(|base| {
                (
                    base,
                    scope.spawn(|| read_base_approval(run, repository, base)),
                )
            })
            .collect::<Vec<_>>();
        reads
            .into_iter()
            .map(|(base, read)| {
                let count = read
                    .join()
                    .unwrap_or_else(|_| Err("the ruleset reader failed".to_owned()));
                let count = match count {
                    Ok(count) => Some(count),
                    Err(reason) => {
                        crate::diagnostic!(serde_json::json!({
                            "component": "github",
                            "kind": "pull_requests.approvals_unread",
                            "base": base,
                            "message": reason,
                        }));
                        None
                    }
                };
                (base.clone(), count)
            })
            .collect()
    })
}

fn read_base_approval(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    repository: &str,
    base: &str,
) -> Result<u32, String> {
    let arguments = hide_node_link::gh::required_approvals_arguments(repository, base)
        .ok_or_else(|| "the base branch cannot be asked about its rules".to_owned())?;
    let arguments = arguments.iter().map(String::as_str).collect::<Vec<_>>();
    let output = run(&arguments).map_err(|failure| failure.reason)?;
    output
        .trim()
        .parse::<u32>()
        .map_err(|error| format!("gh returned a ruleset count Hide could not read: {error}"))
}

/// The approvals a pull request needs, as the screen may draw it: only when
/// GitHub says review decides it (a review decision at all) and a rule that
/// answered asks for at least one. The larger of the rulesets' and the
/// classic protection's counts wins; a 0 while GitHub still decides by
/// review means the rule that asks is one this account cannot read (D-07).
fn required_approvals(decision: Option<ReviewDecision>, answers: [Option<u32>; 2]) -> Option<u32> {
    decision?;
    answers
        .into_iter()
        .flatten()
        .max()
        .filter(|count| *count > 0)
}

/// Each reviewer of one open pull request and where they stand, and how
/// many more there are than are kept. An opinionated review (approval,
/// change request, dismissal) stands over a later comment, a comment-only
/// reviewer is kept as such, and a review still asked of someone wins over
/// what they said before (D-13). Pending reviews are not submitted and are
/// not read.
fn reviewers(
    requests: &[ReviewRequest],
    author: Option<&str>,
    fact: &PullRequestFacts,
) -> (Vec<PrReviewer>, u32) {
    let mut by_name: std::collections::BTreeMap<(bool, String), PrReviewer> =
        std::collections::BTreeMap::new();
    // The author's own review is a reply in a thread, never a review of the
    // pull request: GitHub does not let them approve it, and on a repository
    // that does not require review it would open the review block (B10).
    let others = |review: &&FactReview| Some(review.login.as_str()) != author;
    for review in fact.opinionated.iter().chain(&fact.latest).filter(others) {
        by_name
            .entry((false, review.login.clone()))
            .or_insert_with(|| PrReviewer {
                login: review.login.clone(),
                team: false,
                state: review.state,
                at_unix_ms: review.at,
            });
    }
    for request in requests {
        let team = request.kind == ReviewRequestKind::Team;
        by_name.insert(
            (team, request.name.clone()),
            PrReviewer {
                login: request.name.clone(),
                team,
                state: PrReviewerState::Requested,
                at_unix_ms: fact.asked.get(&request.name).copied(),
            },
        );
    }
    let mut reviewers = by_name.into_values().collect::<Vec<_>>();
    reviewers.sort_by(|left, right| (left.state, &left.login).cmp(&(right.state, &right.login)));
    let past_cap = reviewers.len().saturating_sub(PR_REVIEWER_LIMIT);
    reviewers.truncate(PR_REVIEWER_LIMIT);
    (reviewers, fact.unlisted + past_cap as u32)
}

/// Whether a review was asked of the signed-in account or a team of it.
///
/// "Directly" is a review request naming the login; a request that `gh`'s
/// `review-requested:@me` search finds with no such name is the team's
/// (PRD work-tab-pr-lens D-15). `found` is whether that search found the pull
/// request, `None` when the search failed, and `viewer` is `None` when the
/// account is unknown. What the request list alone settles is settled: a
/// request naming the account is direct, and a list with no request that could
/// be the account (a team's, or any when the account is unknown) was asked of
/// neither.
fn review_ask(
    open: bool,
    requests: &[crate::model::ReviewRequest],
    viewer: Option<&str>,
    found: Option<bool>,
) -> crate::model::ReviewAsk {
    use crate::model::{ReviewAsk, ReviewRequestKind};
    if !open {
        return ReviewAsk::None;
    }
    let named = viewer.map(|viewer| {
        requests
            .iter()
            .any(|request| request.kind == ReviewRequestKind::User && request.name == viewer)
    });
    match (named, found) {
        (Some(true), _) => ReviewAsk::Direct,
        // The search finds every request made of the account or its teams.
        (_, Some(false)) => ReviewAsk::None,
        (Some(false), Some(true)) => ReviewAsk::Team,
        (Some(false), None) => {
            if requests
                .iter()
                .any(|request| request.kind == ReviewRequestKind::Team)
            {
                ReviewAsk::Unknown
            } else {
                ReviewAsk::None
            }
        }
        (None, Some(true)) => ReviewAsk::Unknown,
        (None, None) => {
            if requests.is_empty() {
                ReviewAsk::None
            } else {
                ReviewAsk::Unknown
            }
        }
    }
}

/// The numbers of the open pull requests `gh` finds a review asked for, of the
/// account or of a team of it.
fn read_review_asked(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
) -> Result<std::collections::HashSet<u32>, GhFailure> {
    let asked = run(&[
        "pr",
        "list",
        "--state",
        "open",
        "--search",
        REVIEW_ASKED_SEARCH,
        "--limit",
        PULL_REQUEST_LIMIT,
        "--json",
        REVIEW_ASKED_FIELDS,
    ])?;
    parse_review_asked(&asked).map_err(GhFailure::network)
}

fn parse_review_asked(output: &str) -> Result<std::collections::HashSet<u32>, String> {
    #[derive(Deserialize)]
    struct Row {
        number: u32,
    }
    let rows: Vec<Row> = serde_json::from_str(output)
        .map_err(|error| format!("gh pr list returned review asks Hide could not read: {error}"))?;
    Ok(rows.into_iter().map(|row| row.number).collect())
}

/// What the facts query knows of one open pull request.
struct PullRequestFacts {
    queue_position: Option<u32>,
    review_requested_at: Option<u64>,
    /// Each reviewer's latest approval, change request or dismissal.
    opinionated: Vec<FactReview>,
    /// Each reviewer's latest review of any kind, comments included.
    latest: Vec<FactReview>,
    /// Reviewers GitHub has past the page either list read.
    unlisted: u32,
    /// When a review was last asked of each login or team slug.
    asked: HashMap<String, u64>,
    /// The approvals the base's classic protection asks for; `None` when
    /// GitHub did not say (no protection, or not an administrator).
    classic_approvals: Option<u32>,
}

struct FactReview {
    login: String,
    state: PrReviewerState,
    at: Option<u64>,
}

/// The newest open pull requests of the repository with their place in its
/// merge queue and when a review was last asked; a repository without a queue
/// has no positions.
fn read_facts(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    repository: &str,
) -> Result<HashMap<u32, PullRequestFacts>, GhFailure> {
    let query = hide_node_link::gh::pr_facts_query(repository).ok_or_else(|| {
        GhFailure::network("the repository name cannot be asked about its queue".to_owned())
    })?;
    let answer = run(&["api", "graphql", "-f", &query])?;
    parse_facts(&answer).map_err(GhFailure::network)
}

fn parse_facts(output: &str) -> Result<HashMap<u32, PullRequestFacts>, String> {
    #[derive(Deserialize)]
    struct Answer {
        data: Data,
    }
    #[derive(Deserialize)]
    struct Data {
        repository: Option<Repository>,
    }
    #[derive(Deserialize)]
    struct Repository {
        #[serde(rename = "pullRequests")]
        pull_requests: Nodes,
    }
    #[derive(Deserialize)]
    struct Nodes {
        nodes: Vec<Node>,
    }
    #[derive(Deserialize)]
    struct Node {
        number: u32,
        #[serde(rename = "mergeQueueEntry")]
        entry: Option<Entry>,
        #[serde(rename = "timelineItems")]
        asked: Option<Asked>,
        #[serde(rename = "latestOpinionatedReviews")]
        opinionated: Option<Reviews>,
        #[serde(rename = "latestReviews")]
        latest: Option<Reviews>,
        #[serde(rename = "baseRef")]
        base: Option<BaseRef>,
    }
    #[derive(Deserialize)]
    struct Reviews {
        #[serde(rename = "totalCount")]
        total: u32,
        nodes: Vec<Review>,
    }
    #[derive(Deserialize)]
    struct Review {
        author: Option<Login>,
        state: String,
        #[serde(rename = "submittedAt")]
        submitted_at: Option<String>,
    }
    #[derive(Deserialize)]
    struct Login {
        login: String,
    }
    #[derive(Deserialize)]
    struct BaseRef {
        #[serde(rename = "branchProtectionRule")]
        rule: Option<ProtectionRule>,
    }
    #[derive(Deserialize)]
    struct ProtectionRule {
        #[serde(rename = "requiredApprovingReviewCount")]
        count: Option<u32>,
    }
    #[derive(Deserialize)]
    struct Reviewer {
        login: Option<String>,
        slug: Option<String>,
    }
    #[derive(Deserialize)]
    struct Entry {
        position: u32,
    }
    #[derive(Deserialize)]
    struct Asked {
        nodes: Vec<AskedNode>,
    }
    #[derive(Deserialize)]
    struct AskedNode {
        #[serde(rename = "createdAt")]
        created_at: Option<String>,
        #[serde(rename = "requestedReviewer")]
        reviewer: Option<Reviewer>,
    }
    // A pending review is the reviewer's own draft: not submitted, not read.
    let reviews = |reviews: Option<Reviews>| -> (Vec<FactReview>, u32) {
        let Some(reviews) = reviews else {
            return (Vec::new(), 0);
        };
        let unlisted = reviews.total.saturating_sub(reviews.nodes.len() as u32);
        let listed = reviews
            .nodes
            .into_iter()
            .filter_map(|review| {
                let state = match review.state.as_str() {
                    "APPROVED" => PrReviewerState::Approved,
                    "CHANGES_REQUESTED" => PrReviewerState::ChangesRequested,
                    "COMMENTED" => PrReviewerState::Commented,
                    "DISMISSED" => PrReviewerState::Dismissed,
                    _ => return None,
                };
                Some(FactReview {
                    login: review.author?.login,
                    state,
                    at: review.submitted_at.as_deref().and_then(parse_rfc3339_ms),
                })
            })
            .collect();
        (listed, unlisted)
    };
    let answer: Answer = serde_json::from_str(output)
        .map_err(|error| format!("gh returned a merge queue Hide could not read: {error}"))?;
    let repository = answer
        .data
        .repository
        .ok_or_else(|| "gh returned no repository for the merge queue".to_owned())?;
    Ok(repository
        .pull_requests
        .nodes
        .into_iter()
        .map(|node| {
            let asked_nodes = node.asked.map(|asked| asked.nodes).unwrap_or_default();
            let review_requested_at = asked_nodes
                .last()
                .and_then(|asked| asked.created_at.as_deref())
                .and_then(parse_rfc3339_ms);
            let mut asked = HashMap::new();
            for node in asked_nodes {
                let (Some(reviewer), Some(at)) = (
                    node.reviewer
                        .and_then(|reviewer| reviewer.login.or(reviewer.slug)),
                    node.created_at.as_deref().and_then(parse_rfc3339_ms),
                ) else {
                    continue;
                };
                // Oldest first: the last ask of each reviewer stands.
                asked.insert(reviewer, at);
            }
            let (opinionated, unlisted_opinionated) = reviews(node.opinionated);
            let (latest, unlisted_latest) = reviews(node.latest);
            (
                node.number,
                PullRequestFacts {
                    queue_position: node.entry.map(|entry| entry.position),
                    review_requested_at,
                    opinionated,
                    latest,
                    unlisted: unlisted_opinionated.max(unlisted_latest),
                    asked,
                    classic_approvals: node
                        .base
                        .and_then(|base| base.rule)
                        .map(|rule| rule.count.unwrap_or(0)),
                },
            )
        })
        .collect())
}

/// Every pull request, with the checks of the open ones.
///
/// Two lists, asked for at the same time under their own 15-second limits:
/// the 200 newest pull requests of any state without their checks, and the
/// open ones with nothing but their checks. A settled pull request's checks
/// are not asked for again: the ones read while it was open (`known`, by
/// number and head commit) stay, and without them its checks are `Unknown`,
/// never a guess. Either list failing fails the read, so half an answer is
/// never taken for a repository with no pull requests.
fn list_pull_requests(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    known: &KnownChecks,
) -> Result<Listed, GhFailure> {
    let list = |state: &str, fields: &str| {
        run(&[
            "pr",
            "list",
            "--state",
            state,
            "--limit",
            PULL_REQUEST_LIMIT,
            "--json",
            fields,
        ])
    };
    let (every, open) = std::thread::scope(|scope| {
        let open = scope.spawn(|| list("open", OPEN_CHECK_FIELDS));
        let every = list("all", PULL_REQUEST_FIELDS);
        (every, open.join())
    });
    let every = every?;
    let open = open.map_err(|_| {
        GhFailure::network("gh open pull request checks reader failed".to_owned())
    })??;
    let mut pull_requests = parse_pull_requests(&every).map_err(GhFailure::network)?;
    let mut open_checks = parse_open_checks(&open).map_err(GhFailure::network)?;
    let mut actions_jobs = HashMap::new();
    for pull_request in &mut pull_requests {
        // An open pull request's checks are the open list's or nothing: a
        // remembered value could be of a commit it has since moved past.
        if is_open(pull_request) {
            match open_checks.remove(&pull_request.number) {
                Some(mut open) => {
                    if let Some(jobs) = open.actions_jobs.take() {
                        actions_jobs.insert(pull_request.number, jobs);
                    }
                    open.apply(pull_request);
                }
                None => pull_request.checks = PullRequestChecks::Unknown,
            }
        } else {
            let head = pull_request.head_oid.clone();
            pull_request.checks = head
                .and_then(|head| known.get(&(pull_request.number, head)).copied())
                .unwrap_or(PullRequestChecks::Unknown);
        }
    }
    Ok(Listed {
        pull_requests,
        actions_jobs,
    })
}

/// A project's pull requests as its two lists read them, and the rollup rows
/// of the open ones whose rollup listed GitHub Actions jobs, by number, which
/// their runs judge instead.
struct Listed {
    pull_requests: Vec<PullRequestSnapshot>,
    actions_jobs: HashMap<u32, Vec<GhCheck>>,
}

/// Adds to each open pull request's checks what GitHub Actions' runs on its
/// head add up to (`runs`), which the open list's job rows cannot say: a
/// cancelled run's jobs stay listed beside its replacement's, and a run queued
/// before its first job is not listed. Its card then counts only the jobs
/// shown to be of the runs that decide. When the runs cannot be read, every
/// open pull request reads `Unknown`: nothing then says no run is queued on
/// its head, so neither a pass nor "no checks" is known, and the reason goes
/// to the diagnostic log.
fn judge_head_runs(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    repository: Result<&str, &GhFailure>,
    listed: &mut Listed,
) {
    let mut heads: Vec<String> = listed
        .pull_requests
        .iter()
        .filter(|pull_request| is_open(pull_request))
        .filter_map(|pull_request| pull_request.head_oid.clone())
        .filter(|head| hide_node_link::gh::is_commit(head))
        .collect();
    heads.sort_unstable();
    heads.dedup();
    let judged = read_head_runs(run, repository, &heads).unwrap_or_else(|failure| {
        crate::diagnostic!(serde_json::json!({
            "component": "github",
            "kind": "pull_requests.runs_unread",
            "repository": repository.ok(),
            "heads": heads,
            "message": failure.reason,
        }));
        HashMap::new()
    });
    for pull_request in listed
        .pull_requests
        .iter_mut()
        .filter(|pull_request| is_open(pull_request))
    {
        let runs = pull_request
            .head_oid
            .as_ref()
            .and_then(|head| judged.get(head));
        let jobs = listed.actions_jobs.remove(&pull_request.number);
        match (runs, jobs) {
            (Some(runs), jobs) => {
                if let (Some(counted), Some(jobs)) = (&runs.counted, jobs) {
                    let counted = jobs
                        .into_iter()
                        .filter(|job| {
                            !job.is_actions_job()
                                || job.run_id().is_some_and(|run| counted.contains(&run))
                        })
                        .collect();
                    OpenChecks::of(Some(counted)).apply(pull_request);
                }
                // The checks GitHub Actions does not run failing too makes
                // the failure theirs, not a cancellation.
                pull_request.work.checks_cancelled =
                    runs.cancelled && pull_request.checks != PullRequestChecks::Failed;
                pull_request.work.checks_running =
                    runs.running || pull_request.work.running_checks > 0;
                pull_request.checks = runs::worse(pull_request.checks, runs.checks);
            }
            (None, _) => pull_request.checks = PullRequestChecks::Unknown,
        }
    }
}

/// What the workflow runs on each of `heads` add up to, read in batches.
fn read_head_runs(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    repository: Result<&str, &GhFailure>,
    heads: &[String],
) -> Result<HashMap<String, runs::HeadRuns>, GhFailure> {
    let mut judged = HashMap::new();
    if heads.is_empty() {
        return Ok(judged);
    }
    let repository = repository.map_err(Clone::clone)?;
    for batch in heads.chunks(hide_node_link::gh::HEAD_RUNS_COMMIT_LIMIT) {
        let query = hide_node_link::gh::head_runs_query(repository, batch).ok_or_else(|| {
            GhFailure::network("the repository name cannot be asked about its runs".to_owned())
        })?;
        let answer = run(&["api", "graphql", "-f", &query])?;
        let verdicts =
            runs::parse_head_runs(&answer, repository, batch).map_err(GhFailure::network)?;
        judged.extend(batch.iter().cloned().zip(verdicts));
    }
    Ok(judged)
}

/// How long after a pull request settles its checks are read again while the
/// last read left them pending or failed. A rerun can pass, and the pull
/// request merge, between two reads; without this the read before the merge
/// is the last word, and a mission's CI line stays failed on a merged pull
/// request.
const SETTLED_RECHECK_WINDOW_MS: u64 = 15 * 60 * 1000;

/// The most settled pull requests one read asks about, the latest settled
/// first; the rest wait for the next read, inside the window.
const SETTLED_RECHECK_LIMIT: usize = 4;

/// Reads again the head commit's checks of each pull request that settled in
/// the last `SETTLED_RECHECK_WINDOW_MS` with checks last read pending or
/// failed, and takes what they add up to now. An answer that says nothing
/// (no checks, an unknown result) or a failed read keeps the remembered
/// checks, the failure going to the diagnostic log.
fn recheck_settled(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    repository: &str,
    pull_requests: &mut [PullRequestSnapshot],
    now: u64,
) {
    let mut due: Vec<(usize, String)> = pull_requests
        .iter()
        .enumerate()
        .filter(|(_, pull_request)| {
            !is_open(pull_request)
                && matches!(
                    pull_request.checks,
                    PullRequestChecks::Pending | PullRequestChecks::Failed
                )
                && pull_request
                    .closed_at_unix_ms
                    .is_some_and(|closed| now.saturating_sub(closed) <= SETTLED_RECHECK_WINDOW_MS)
        })
        .filter_map(|(at, pull_request)| Some((at, pull_request.head_oid.clone()?)))
        .collect();
    if due.is_empty() {
        return;
    }
    due.sort_by_key(|(at, _)| std::cmp::Reverse(pull_requests[*at].closed_at_unix_ms));
    if due.len() > SETTLED_RECHECK_LIMIT {
        crate::diagnostic!(serde_json::json!({
            "component": "github", "kind": "settled_checks.deferred",
            "due": due.len(), "cap": SETTLED_RECHECK_LIMIT,
        }));
        due.truncate(SETTLED_RECHECK_LIMIT);
    }
    let ask = |arguments: &[String]| {
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        run(&arguments).map_err(|failure| crate::github_poll::AskFailure {
            category: failure.category,
            reason: failure.reason,
        })
    };
    let answers: Vec<_> = std::thread::scope(|scope| {
        let reads: Vec<_> = due
            .iter()
            .map(|(at, head)| {
                let ask = &ask;
                let read =
                    scope.spawn(move || crate::github_poll::commit_checks(ask, repository, head));
                (*at, read)
            })
            .collect();
        reads
            .into_iter()
            .map(|(at, read)| (at, read.join()))
            .collect()
    });
    for (at, answer) in answers {
        let pull_request = &mut pull_requests[at];
        match answer {
            Ok(Ok("passing")) => pull_request.checks = PullRequestChecks::Passing,
            Ok(Ok("pending")) => pull_request.checks = PullRequestChecks::Pending,
            Ok(Ok("failed")) => pull_request.checks = PullRequestChecks::Failed,
            Ok(Ok(_)) => {}
            Ok(Err(failure)) => crate::diagnostic!(serde_json::json!({
                "component": "github", "kind": "settled_checks.unread",
                "pull_request": pull_request.number, "reason": failure.reason,
            })),
            Err(_) => crate::diagnostic!(serde_json::json!({
                "component": "github", "kind": "settled_checks.unread",
                "pull_request": pull_request.number, "reason": "reader_failed",
            })),
        }
    }
}

/// The checks to keep for the next read: this answer's, or, when it never
/// got as far as a pull request list, the ones kept before it.
fn carried_checks(answer: &GithubProjectSnapshot, previous: KnownChecks) -> KnownChecks {
    if answer.pull_requests_read {
        remembered_checks(&answer.pull_requests)
    } else {
        previous
    }
}

/// Every check that was actually read, by number and head commit.
fn remembered_checks(pull_requests: &[PullRequestSnapshot]) -> KnownChecks {
    pull_requests
        .iter()
        .filter(|pull_request| pull_request.checks != PullRequestChecks::Unknown)
        .filter_map(|pull_request| {
            Some((
                (pull_request.number, pull_request.head_oid.clone()?),
                pull_request.checks,
            ))
        })
        .collect()
}

/// Optional Project fields may be inaccessible with otherwise valid issue
/// permissions. A read with them that fails is asked once more without them,
/// and the reason is the answer's warning. A refusal `fields` remembers for
/// the token is not asked again: the read goes without them at once, and the
/// refusal is logged when it is learned, not on every read.
fn with_optional_projects<T>(
    fields: Option<&ProjectFields>,
    mut read: impl FnMut(bool) -> Result<T, GhFailure>,
) -> Result<(T, Option<String>), GhFailure> {
    if let Some(reason) = fields.and_then(ProjectFields::refusal) {
        return read(false).map(|value| (value, Some(reason)));
    }
    match read(true) {
        Ok(value) => Ok((value, None)),
        Err(reason) => {
            let remembered = projects_refused(&reason.reason)
                && fields
                    .inspect(|fields| fields.remember(&reason.reason))
                    .is_some();
            crate::diagnostic!(serde_json::json!({
                "component": "github",
                "kind": "project_metadata.unavailable",
                "message": reason.reason,
                "remembered": remembered,
            }));
            read(false).map(|value| (value, Some(reason.reason)))
        }
    }
}

/// What `gh repo view` says of a repository, with main's fields: its name,
/// the id a rename keeps, whether it is public and its default branch. Its
/// server is not among them ([`identity_on`]).
struct Viewed {
    name: String,
    id: Option<String>,
    public: Option<bool>,
    default_branch: Option<String>,
}

fn read_identity(node: &dyn NodeLink, root: &Where) -> Result<Viewed, GhFailure> {
    let output = gh_at(
        node,
        root,
        &[
            "repo",
            "view",
            "--json",
            hide_node_link::gh::REPOSITORY_FIELDS,
        ],
    )?;
    let viewed: serde_json::Value = serde_json::from_str(&output)
        .map_err(|error| GhFailure::network(format!("GitHub repository response: {error}")))?;
    let text = |field: &str| viewed.get(field).and_then(serde_json::Value::as_str);
    // An empty repository has no default branch, which GitHub answers as
    // `null` or an empty name.
    let default_branch = viewed
        .get("defaultBranchRef")
        .and_then(|reference| reference.get("name"))
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    // `PUBLIC`, `PRIVATE` or `INTERNAL`; anything else is not known (D-35).
    let public = match text("visibility") {
        Some("PUBLIC") => Some(true),
        Some("PRIVATE" | "INTERNAL") => Some(false),
        other => {
            crate::diagnostic!(
                serde_json::json!({"component":"github","kind":"repository.visibility_unknown","value":other})
            );
            None
        }
    };
    let name = text("nameWithOwner")
        .filter(|name| crate::issues::is_repository(name))
        .ok_or_else(|| GhFailure::network("GitHub repository identity is missing".into()))?;
    Ok(Viewed {
        name: name.to_owned(),
        id: text("id").map(str::to_owned),
        public,
        default_branch,
    })
}

/// The repository `gh` viewed, on the server GitHub's unit decides it is on
/// (`docs/ARCHITECTURE.md`, Code hosts). A Repository place carries its
/// server; a checkout `gh` read in place gets one from
/// [`server_of_checkout`], or none: then the identity keeps everything `gh`
/// said, and no address or key that needs the server is made from it.
fn identity_on(
    place: &Place,
    viewed: Viewed,
    signed_in: &[String],
    addresses: &[&str],
) -> RepositoryIdentity {
    let server = match place {
        Place::Repository { repository, .. } => Some(repository.authority.clone()),
        Place::Checkout {
            remotes,
            remotes_complete,
            ..
        } => server_of_checkout(
            (remotes, *remotes_complete),
            &viewed.name,
            signed_in,
            addresses,
        ),
    };
    let repository = server.and_then(|server| host::repository_on(&server, &viewed.name));
    RepositoryIdentity {
        url: repository.as_ref().map(host::repository_url),
        repository,
        name: viewed.name,
        id: viewed.id,
        public: viewed.public,
        default_branch: viewed.default_branch,
    }
}

/// The server of a checkout `gh` read in place, the first step that answers
/// deciding:
/// 1. this pass's pull request and issue addresses of the repository name
///    one server (when they disagree, the server is not known);
/// 2. `auth status` names exactly one server, the only one `gh` can have
///    answered from;
/// 3. every remote's host is claimed and they name one server, whatever its
///    path (a renamed or transferred repository's remote keeps its old path);
/// 4. the remotes whose path is the repository's name name one server, and
///    it is claimed.
///
/// Steps 3 and 4 answer only from a complete remote list: a remote no unit
/// read is an unconfirmed host, and could carry the repository's name.
///
/// A remote's host is claimed when it is `github.com`, or a server `auth
/// status` names; any other (an SSH alias, a server `gh` is not signed in to,
/// or every one but `github.com` when `auth status` names none) is
/// unconfirmed. `remotes` hold only the remotes the registry gave GitHub.
fn server_of_checkout(
    (remotes, complete): (&[RepositoryRef], bool),
    name: &str,
    signed_in: &[String],
    addresses: &[&str],
) -> Option<String> {
    // A server's name without its port, as `auth status` may write it.
    let host_name = |authority: &str| {
        authority
            .split(':')
            .next()
            .unwrap_or(authority)
            .to_ascii_lowercase()
    };
    let one = |mut servers: Vec<String>| {
        servers.sort();
        servers.dedup();
        servers
    };
    let named = one(addresses
        .iter()
        .filter_map(|address| {
            let (server, path) = address.strip_prefix("https://")?.split_once('/')?;
            let rest = path.get(name.len()..)?;
            (path[..name.len()].eq_ignore_ascii_case(name) && rest.starts_with('/'))
                .then(|| server.to_ascii_lowercase())
        })
        .collect());
    match named.as_slice() {
        [server] => return Some(server.clone()),
        [] => {}
        _ => return None,
    }
    if let [server] = one(signed_in.to_vec()).as_slice() {
        return Some(server.clone());
    }
    if !complete {
        return None;
    }
    let claimed = |remote: &&RepositoryRef| {
        let host = host_name(&remote.authority);
        host == host::SERVER || signed_in.iter().any(|server| host_name(server) == host)
    };
    let servers = |remotes: &[&RepositoryRef]| {
        one(remotes
            .iter()
            .map(|remote| remote.authority.clone())
            .collect())
    };
    let every: Vec<&RepositoryRef> = remotes.iter().collect();
    if every.iter().all(claimed)
        && let [server] = servers(&every).as_slice()
    {
        return Some(server.clone());
    }
    let same_path: Vec<&RepositoryRef> = remotes
        .iter()
        .filter(|remote| remote.path.eq_ignore_ascii_case(name))
        .collect();
    match servers(&same_path).as_slice() {
        [server] if same_path.iter().all(claimed) => Some(server.clone()),
        _ => None,
    }
}

fn read_issues(
    node: &dyn NodeLink,
    root: &Where,
    fields: Option<&ProjectFields>,
    links: &[crate::issues::IssueReference],
    unresolved: &mut UnresolvedLinks,
) -> Result<(crate::issues::ProjectIssuesSnapshot, Option<String>), GhFailure> {
    let repository = gh_at(node, root, &["repo", "view", "--json", "nameWithOwner"])?;
    let repository: serde_json::Value = serde_json::from_str(&repository)
        .map_err(|error| GhFailure::network(format!("GitHub repository response: {error}")))?;
    let repository = repository
        .get("nameWithOwner")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| GhFailure::network("GitHub repository identity is missing".into()))?
        .to_owned();
    crate::issues::IssueReference::parse(&format!("{repository}#1"), None)
        .map_err(GhFailure::network)?;
    let (listed, mut warning) = with_optional_projects(fields, |include_projects| {
        list_issues(&|arguments| gh_at(node, root, arguments), include_projects)
    })?;
    let mut overflow = listed.iter().filter(|issue| issue.state == "OPEN").count()
        > crate::issues::ISSUE_LIMIT
        || listed.iter().filter(|issue| issue.state != "OPEN").count() > crate::issues::ISSUE_LIMIT;
    let mut issues = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let links: Vec<_> = links
        .iter()
        .filter(|reference| seen.insert((*reference).clone()))
        .take(crate::issues::ISSUE_LIMIT)
        .collect();
    let now = Instant::now();
    unresolved.retain(|reference, at| {
        now.duration_since(*at) < UNRESOLVED_LINK_RETRY && links.contains(&reference)
    });
    let missing: Vec<_> = links
        .iter()
        .copied()
        .filter(|reference| !listed.iter().any(|issue| &issue.reference == *reference))
        .filter(|reference| !unresolved.contains_key(*reference))
        .collect();
    // Closed and cross-repository links are read together in one bounded
    // GraphQL query, rather than spawning one subprocess per card.
    let linked = if missing.is_empty() {
        Vec::new()
    } else {
        let (linked, linked_warning) = read_linked_issues(node, root, fields, &missing)?;
        if warning.is_none() {
            warning = linked_warning;
        }
        for reference in &missing {
            if !linked.iter().any(|issue| &issue.reference == *reference) {
                unresolved.insert((*reference).clone(), now);
            }
        }
        linked
    };
    for reference in links {
        if let Some(issue) = listed
            .iter()
            .chain(linked.iter())
            .find(|issue| &issue.reference == reference)
        {
            issues.push(issue.clone());
        }
    }
    for issue in listed {
        if issues
            .iter()
            .any(|known| known.reference == issue.reference)
        {
            continue;
        }
        if issues
            .iter()
            .filter(|known| (known.state == "OPEN") == (issue.state == "OPEN"))
            .count()
            >= crate::issues::ISSUE_LIMIT
        {
            overflow = true;
            continue;
        }
        issues.push(issue);
    }
    // Every kept issue's blockers in one bounded query, never one per card. A
    // failure keeps each issue's earlier blockers (`ingest_github`) and is
    // said beside the tasks, not in place of them.
    let dependency_issues: Vec<_> = issues
        .iter()
        .filter(|issue| issue.state == "OPEN")
        .cloned()
        .collect();
    let dependencies_failure = match read_dependencies(node, root, &dependency_issues) {
        Ok(mut dependencies) => {
            for issue in &mut issues {
                let known = dependencies.remove(&issue.reference).unwrap_or_default();
                issue.blocked_by = known.blocked_by;
                issue.sub_issues = known.sub_issues;
            }
            None
        }
        Err(reason) => {
            crate::diagnostic!(serde_json::json!({
                "component": "github",
                "kind": "issue_dependencies.unavailable",
                "category": reason.category.english(),
                "message": reason.reason,
            }));
            Some(reason.reason)
        }
    };
    Ok((
        crate::issues::ProjectIssuesSnapshot {
            repository: Some(repository),
            issues,
            overflow,
            dependencies_failure,
        },
        warning,
    ))
}

/// The open issues, most recently changed first (an ordinary `gh issue list`
/// sorts by creation), with their labels in the same answer, so every card
/// shows them without a read of its own. One more than `ISSUE_LIMIT` is asked
/// for, so the sentinel proves overflow.
fn list_issues(
    run: &(impl Fn(&[&str]) -> Result<String, GhFailure> + Sync),
    include_projects: bool,
) -> Result<Vec<crate::issues::IssueSnapshot>, GhFailure> {
    let fields = if include_projects {
        ISSUE_LIST_PROJECT_FIELDS
    } else {
        ISSUE_LIST_FIELDS
    };
    // Independent bounds preserve the open list when recent closed work is
    // busy. Each sentinel is retained until read_issues reports overflow. The
    // two lists are asked at the same time.
    let list = |state: &str| {
        let output = run(&[
            "issue",
            "list",
            "--state",
            state,
            "--limit",
            ISSUE_LIST_LIMIT,
            "--search",
            ISSUE_LIST_SEARCH,
            "--json",
            fields,
        ])?;
        crate::issues::parse_issues(&output).map_err(GhFailure::network)
    };
    let (open, closed) = std::thread::scope(|scope| {
        let closed = scope.spawn(|| list("closed"));
        (list("open"), closed.join())
    });
    let mut issues = open?;
    issues.extend(
        closed.map_err(|_| GhFailure::network("gh closed issue reader failed".to_owned()))??,
    );
    Ok(issues)
}

/// How many labels of one issue the linked-issue query reads, the number
/// `gh issue list --json labels` asks GitHub for.
const LABELS_PER_ISSUE: usize = 100;

/// How many blockers of one issue a read keeps; GitHub orders them, and an
/// issue blocked by more than this is drawn with the first ones.
const BLOCKERS_PER_ISSUE: usize = 20;

/// How many sub-issues of one issue a read lists: GitHub's own limit per
/// issue, so the list is never shorter than the count GitHub reports.
const SUB_ISSUES_PER_ISSUE: usize = 100;

/// What GitHub relates to one issue besides its pull requests.
#[derive(Default)]
struct IssueDependencies {
    blocked_by: Vec<crate::issues::IssueReference>,
    sub_issues: crate::issues::SubIssuesSnapshot,
}

type Dependencies = std::collections::BTreeMap<crate::issues::IssueReference, IssueDependencies>;

/// The open issues blocking each of `issues` (`Issue.blockedBy`) and their
/// sub-issues (`Issue.subIssuesSummary`, `Issue.subIssues`), read in one
/// GraphQL query grouped by repository. A closed blocker no longer blocks and
/// is left out.
fn read_dependencies(
    node: &dyn NodeLink,
    root: &Where,
    issues: &[crate::issues::IssueSnapshot],
) -> Result<Dependencies, GhFailure> {
    if issues.is_empty() {
        return Ok(Dependencies::new());
    }
    let query = dependency_query(issues)?;
    let output = gh_at(
        node,
        root,
        &["api", "graphql", "-f", &format!("query={query}")],
    )?;
    parse_dependencies(&output)
}

fn dependency_query(issues: &[crate::issues::IssueSnapshot]) -> Result<String, GhFailure> {
    let mut repositories: std::collections::BTreeMap<&str, Vec<u32>> =
        std::collections::BTreeMap::new();
    for issue in issues {
        repositories
            .entry(issue.reference.repository.as_str())
            .or_default()
            .push(issue.reference.number);
    }
    let mut query = String::from("query HideIssueDependencies {");
    for (index, (repository, numbers)) in repositories.iter().enumerate() {
        let valid = crate::issues::IssueReference::parse(&format!("{repository}#1"), None)
            .map_err(GhFailure::network)?;
        let (owner, name) = valid
            .repository
            .split_once('/')
            .expect("validated repository");
        query.push_str(&format!(
            "r{index}:repository(owner:\"{owner}\",name:\"{name}\"){{nameWithOwner"
        ));
        for number in numbers {
            query.push_str(&format!(" i{number}:issue(number:{number}){{number blockedBy(first:{BLOCKERS_PER_ISSUE}){{nodes{{number state repository{{nameWithOwner}}}}}} subIssuesSummary{{total completed}} subIssues(first:{SUB_ISSUES_PER_ISSUE}){{nodes{{number title state repository{{nameWithOwner}}}}}}}}"));
        }
        query.push('}');
    }
    query.push('}');
    Ok(query)
}

fn parse_dependencies(output: &str) -> Result<Dependencies, GhFailure> {
    let answer: serde_json::Value =
        serde_json::from_str(output).map_err(|error| GhFailure::network(error.to_string()))?;
    if answer.get("errors").is_some() {
        return Err(GhFailure::network(
            "GitHub could not read the issue dependencies".into(),
        ));
    }
    let data = answer
        .get("data")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| GhFailure::network("GitHub issue dependency response has no data".into()))?;
    let reference = |repository: &str, number: &serde_json::Value| {
        let number = number.as_u64().ok_or_else(|| {
            GhFailure::network("GitHub returned an issue without a number".into())
        })?;
        crate::issues::IssueReference::parse(&format!("{repository}#{number}"), None)
            .map_err(GhFailure::network)
    };
    let mut dependencies = Dependencies::new();
    for repository in data.values() {
        let Some(fields) = repository.as_object() else {
            continue;
        };
        let name = fields
            .get("nameWithOwner")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                GhFailure::network("GitHub dependency response names no repository".into())
            })?;
        for issue in fields.values().filter(|value| value.is_object()) {
            let blocked = reference(name, &issue["number"])?;
            let mut open = Vec::new();
            for node in issue
                .pointer("/blockedBy/nodes")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
            {
                if node["state"] != "OPEN" {
                    continue;
                }
                let owner = node
                    .pointer("/repository/nameWithOwner")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(name);
                open.push(reference(owner, &node["number"])?);
            }
            let count = |field: &str| {
                issue
                    .pointer(&format!("/subIssuesSummary/{field}"))
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|count| u32::try_from(count).ok())
                    .ok_or_else(|| {
                        GhFailure::network(
                            "GitHub returned an issue without sub-issue counts".into(),
                        )
                    })
            };
            let mut listed = Vec::new();
            for node in issue
                .pointer("/subIssues/nodes")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
            {
                let owner = node
                    .pointer("/repository/nameWithOwner")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(name);
                listed.push(crate::issues::SubIssueSnapshot {
                    reference: reference(owner, &node["number"])?,
                    title: node["title"].as_str().unwrap_or_default().to_owned(),
                    open: node["state"] == "OPEN",
                });
            }
            let sub_issues = crate::issues::SubIssuesSnapshot {
                total: count("total")?,
                completed: count("completed")?,
                listed,
            };
            dependencies.insert(
                blocked,
                IssueDependencies {
                    blocked_by: open,
                    sub_issues,
                },
            );
        }
    }
    Ok(dependencies)
}

pub(crate) fn read_linked_issue(
    node: &dyn NodeLink,
    place: &Where,
    reference: &crate::issues::IssueReference,
) -> Result<crate::issues::IssueSnapshot, String> {
    read_linked_issues(node, place, None, &[reference])
        .map_err(|error| error.reason)?
        .0
        .into_iter()
        .next()
        .ok_or_else(|| "GitHub issue was not found".to_owned())
}

/// Creates an issue in the repository `place` names (the backlog's add, and
/// a pull request's 새 이슈 만들기), one of Hide's writes to GitHub with
/// `write_closing_line` and `close_issue`. `gh issue create` prints the new
/// issue's URL, which names it; why `gh` failed is kept, which the backlog
/// shows.
pub(crate) fn create_issue(
    node: &dyn NodeLink,
    place: &Where,
    title: &str,
    body: &str,
) -> Result<crate::issues::IssueSnapshot, CreateFailure> {
    let output = gh_at(
        node,
        place,
        &["issue", "create", "--title", title, "--body", body],
    )
    .map_err(|failure| CreateFailure::Host(failure.into()))?;
    let url = output
        .lines()
        .map(str::trim)
        .rfind(|line| line.starts_with("https://github.com/"))
        .ok_or_else(|| {
            CreateFailure::Unreadable(format!(
                "gh issue create did not print the new issue's URL: {}",
                output.trim()
            ))
        })?;
    let reference =
        crate::issues::IssueReference::parse(url, None).map_err(CreateFailure::Unreadable)?;
    Ok(crate::issues::IssueSnapshot {
        reference,
        title: title.to_owned(),
        url: url.to_owned(),
        state: "OPEN".into(),
        project_status: None,
        updated_at_unix_ms: Some(now_unix_ms()),
        created_at_unix_ms: None,
        closed_at_unix_ms: None,
        blocked_by: Vec::new(),
        sub_issues: Default::default(),
        labels: Vec::new(),
        author: None,
        assignees: Vec::new(),
    })
}

pub(crate) fn issue_repository(node: &dyn NodeLink, place: &Where) -> Result<String, String> {
    let output = gh_at(node, place, &["repo", "view", "--json", "nameWithOwner"])
        .map_err(|_| "issue_github_unavailable")?;
    let value: serde_json::Value =
        serde_json::from_str(&output).map_err(|_| "issue_repository_invalid")?;
    value
        .get("nameWithOwner")
        .and_then(serde_json::Value::as_str)
        .filter(|name| crate::issues::is_repository(name))
        .map(str::to_owned)
        .ok_or_else(|| "issue_repository_invalid".into())
}

/// The commit a merged pull request's merge made on its base, or `None`
/// when GitHub says it did not merge.
pub(crate) fn merge_commit(
    node: &dyn NodeLink,
    repository: &str,
    number: u32,
) -> Result<Option<String>, String> {
    let arguments = hide_node_link::gh::merge_commit_arguments(repository, number)
        .ok_or("merge_commit_repository_invalid")?;
    let arguments = arguments.iter().map(String::as_str).collect::<Vec<_>>();
    let output = gh_at(node, &Where::Repository(repository.to_owned()), &arguments)
        .map_err(|failure| format!("merge commit unread: {}", failure.reason))?;
    parse_merge_commit(&output)
}

fn parse_merge_commit(output: &str) -> Result<Option<String>, String> {
    match output.trim() {
        "" | "null" => Ok(None),
        sha if hide_node_link::gh::is_commit(sha) => Ok(Some(sha.to_owned())),
        _ => Err("merge commit unreadable".into()),
    }
}

/// Whether GitHub's `base` of the repository checked out at `root` takes a
/// direct push from the account `gh` is signed in as: its classic protection,
/// read only when the branch is protected, and its rulesets both have to
/// allow it (`hide_node_link::gh::BranchPushRead`). An answer GitHub does not
/// give, as the protection of a repository the account does not administer,
/// is an error, which leaves the question open. The error is a code alone.
pub(crate) fn base_push(node: &dyn NodeLink, root: &Path, base: &str) -> Result<bool, String> {
    use hide_node_link::gh::{BranchPushRead, branch_push_arguments};
    let repository = issue_repository(node, &Where::Checkout(root.to_path_buf()))
        .map_err(|_| "branch_push_repository_unread".to_owned())?;
    let read = |kind: BranchPushRead| -> Result<String, String> {
        let arguments = branch_push_arguments(kind, &repository, base)
            .ok_or_else(|| "branch_push_invalid".to_owned())?;
        let arguments = arguments.iter().map(String::as_str).collect::<Vec<_>>();
        gh_at(node, &Where::Repository(repository.clone()), &arguments)
            .map(|output| output.trim().to_owned())
            .map_err(|_| "branch_push_unread".to_owned())
    };
    let verdict = |answer: String| match answer.as_str() {
        "push" => Ok(true),
        "pr_only" => Ok(false),
        _ => Err("branch_push_unreadable".to_owned()),
    };
    let protected = match read(BranchPushRead::Protected)?.as_str() {
        "true" => true,
        "false" => false,
        _ => return Err("branch_push_unreadable".to_owned()),
    };
    if protected && !verdict(read(BranchPushRead::Protection)?)? {
        return Ok(false);
    }
    verdict(read(BranchPushRead::Rules)?)
}

/// Whether `head` has `commit` in its history, by GitHub's compare of the
/// two: `ahead` or `identical` says it has, `behind` or `diverged` that it
/// has not; anything else is not known and an error.
pub(crate) fn contains_commit(
    node: &dyn NodeLink,
    repository: &str,
    commit: &str,
    head: &str,
) -> Result<bool, String> {
    let arguments = hide_node_link::gh::compare_arguments(repository, commit, head)
        .ok_or("compare_commits_invalid")?;
    let arguments = arguments.iter().map(String::as_str).collect::<Vec<_>>();
    let output = gh_at(node, &Where::Repository(repository.to_owned()), &arguments)
        .map_err(|failure| format!("compare unread: {}", failure.reason))?;
    parse_compare_status(&output)
}

fn parse_compare_status(output: &str) -> Result<bool, String> {
    match output.trim() {
        "ahead" | "identical" => Ok(true),
        "behind" | "diverged" => Ok(false),
        _ => Err("compare status unreadable".into()),
    }
}

/// Reconcile an uncertain create through the repository connection, not
/// the eventually updated search index. Crossing the page bound refuses a
/// new create unless this page already proves the attempted time is covered.
pub(crate) fn reconcile_issue_attempt(
    node: &dyn NodeLink,
    place: &Where,
    repository: &str,
    title: &str,
    since: u64,
    claimed: &[u64],
) -> Result<Option<crate::issues::IssueSnapshot>, String> {
    let query =
        hide_node_link::gh::issue_attempt_query(repository).ok_or("issue_repository_invalid")?;
    let output = gh_at(node, place, &["api", "graphql", "-f", &query])
        .map_err(|_| "issue_github_unavailable")?;
    let value: serde_json::Value =
        serde_json::from_str(&output).map_err(|_| "issue_reconcile_invalid")?;
    if value
        .get("errors")
        .is_some_and(|errors| errors.as_array().is_none_or(|errors| !errors.is_empty()))
    {
        return Err("issue_reconcile_failed".into());
    }
    let connection = value
        .pointer("/data/repository/issues")
        .ok_or("issue_reconcile_invalid")?;
    let nodes = connection
        .get("nodes")
        .and_then(serde_json::Value::as_array)
        .ok_or("issue_reconcile_invalid")?;
    if nodes.len() > 100 {
        return Err("issue_reconcile_capacity".into());
    }
    let more = connection
        .pointer("/pageInfo/hasNextPage")
        .and_then(serde_json::Value::as_bool)
        .ok_or("issue_reconcile_invalid")?;
    // GitHub timestamps have second precision. Include the attempted second.
    let since = since / 1000 * 1000;
    let mut oldest = u64::MAX;
    let mut found = None;
    for node in nodes {
        let created = node
            .get("createdAt")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_rfc3339_ms)
            .ok_or("issue_reconcile_invalid")?;
        oldest = oldest.min(created);
        let authored = node
            .get("viewerDidAuthor")
            .and_then(serde_json::Value::as_bool)
            .ok_or("issue_reconcile_invalid")?;
        if created < since
            || !authored
            || node.get("title").and_then(serde_json::Value::as_str) != Some(title)
            || node
                .get("number")
                .and_then(serde_json::Value::as_u64)
                .is_some_and(|number| claimed.contains(&number))
        {
            continue;
        }
        let url = node
            .get("url")
            .and_then(serde_json::Value::as_str)
            .ok_or("issue_reconcile_invalid")?;
        let reference = crate::issues::IssueReference::parse(url, None)?;
        if !reference.repository.eq_ignore_ascii_case(repository)
            || node.get("number").and_then(serde_json::Value::as_u64)
                != Some(u64::from(reference.number))
        {
            return Err("issue_reconcile_identity_changed".into());
        }
        if found.is_some() {
            return Err("issue_reconcile_ambiguous".into());
        }
        found = Some(crate::issues::IssueSnapshot {
            reference,
            title: title.into(),
            url: url.into(),
            state: node
                .get("state")
                .and_then(serde_json::Value::as_str)
                .filter(|state| ["OPEN", "CLOSED"].contains(state))
                .ok_or("issue_reconcile_invalid")?
                .into(),
            project_status: None,
            updated_at_unix_ms: Some(now_unix_ms()),
            created_at_unix_ms: Some(created),
            closed_at_unix_ms: None,
            blocked_by: Vec::new(),
            sub_issues: Default::default(),
            labels: Vec::new(),
            author: None,
            assignees: Vec::new(),
        });
    }
    if found.is_none() && more && oldest >= since {
        crate::diagnostic!(
            serde_json::json!({"component":"session_work","kind":"issue_reconcile.capacity","limit":100})
        );
        return Err("issue_reconcile_capacity".into());
    }
    Ok(found)
}

/// One issue as its panel reads it when it opens (PRD overview-lenses-issues
/// D-40), and the Start dialog's first prompt: the body, labels, author,
/// assignees and an oldest-first page of actual comments, in one fixed
/// GraphQL read on the caller's worker (overview-redesign B14).
pub(crate) fn issue_detail(
    node: &dyn NodeLink,
    place: &Where,
    reference: &crate::issues::IssueReference,
    after: Option<&str>,
) -> Result<crate::tasks::TaskDetail, String> {
    let arguments =
        hide_node_link::gh::issue_detail_arguments(&reference.repository, reference.number, after)
            .ok_or_else(|| "The issue detail cursor is invalid".to_owned())?;
    let output = gh_at(
        node,
        place,
        &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
    )
    .map_err(|error| error.reason)?;
    let detail = parse_issue_detail(&output)?;
    if detail.comments_has_more && after.is_some() && detail.comments_cursor.as_deref() == after {
        return Err("GitHub returned a comment cursor that did not advance".into());
    }
    Ok(detail)
}

fn parse_issue_detail(output: &str) -> Result<crate::tasks::TaskDetail, String> {
    #[derive(serde::Deserialize)]
    struct Person {
        login: String,
    }
    #[derive(serde::Deserialize)]
    struct Label {
        name: String,
        #[serde(default)]
        color: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct Comment {
        #[serde(default)]
        author: Option<Person>,
        #[serde(default, rename = "createdAt")]
        created_at: Option<String>,
        #[serde(default)]
        body: String,
    }
    #[derive(serde::Deserialize)]
    struct Nodes<T> {
        nodes: Vec<T>,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PageInfo {
        end_cursor: Option<String>,
        has_next_page: bool,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Comments {
        total_count: u32,
        nodes: Vec<Comment>,
        page_info: PageInfo,
    }
    #[derive(serde::Deserialize)]
    struct Viewed {
        body: String,
        labels: Nodes<Label>,
        #[serde(default)]
        author: Option<Person>,
        assignees: Nodes<Person>,
        comments: Comments,
        #[serde(default, rename = "createdAt")]
        created_at: Option<String>,
    }
    let answer: serde_json::Value = serde_json::from_str(output)
        .map_err(|error| format!("GitHub issue detail could not be read: {error}"))?;
    if answer.get("errors").is_some() {
        return Err("GitHub could not read the issue detail".into());
    }
    let viewed: Viewed = serde_json::from_value(
        answer
            .pointer("/data/repository/issue")
            .cloned()
            .ok_or_else(|| "GitHub returned no issue detail".to_owned())?,
    )
    .map_err(|error| format!("GitHub issue detail could not be read: {error}"))?;
    let limited = viewed
        .comments
        .nodes
        .iter()
        .any(|comment| comment.body.chars().count() > crate::tasks::COMMENT_BODY_LIMIT);
    if viewed.comments.nodes.len() > crate::tasks::DETAIL_COMMENTS
        || (viewed.comments.page_info.has_next_page
            && !viewed
                .comments
                .page_info
                .end_cursor
                .as_deref()
                .is_some_and(hide_node_link::gh::issue_detail_cursor_valid))
    {
        return Err("GitHub returned an invalid comment page".into());
    }
    Ok(crate::tasks::TaskDetail {
        body: viewed.body,
        labels: viewed
            .labels
            .nodes
            .into_iter()
            .map(|label| crate::tasks::TaskLabel::from_source(label.name, label.color))
            .collect(),
        author: viewed.author.map(|person| person.login),
        created_at_unix_ms: viewed.created_at.as_deref().and_then(parse_rfc3339_ms),
        assignees: viewed
            .assignees
            .nodes
            .into_iter()
            .map(|person| person.login)
            .collect(),
        comment_count: Some(viewed.comments.total_count),
        comments_cursor: viewed.comments.page_info.end_cursor,
        comments_has_more: viewed.comments.page_info.has_next_page,
        comments_limited: limited,
        comments: viewed
            .comments
            .nodes
            .into_iter()
            .map(|comment| crate::tasks::TaskComment {
                author: comment.author.map(|person| person.login),
                created_at_unix_ms: comment.created_at.as_deref().and_then(parse_rfc3339_ms),
                body: crate::tasks::capped_comment(&comment.body),
            })
            .collect(),
        ..Default::default()
    })
}

/// What a search found.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Pr,
    Issue,
}

impl SearchKind {
    fn subcommand(self) -> &'static str {
        match self {
            Self::Pr => "prs",
            Self::Issue => "issues",
        }
    }

    fn fields(self) -> &'static str {
        match self {
            Self::Pr => SEARCH_PR_FIELDS,
            Self::Issue => SEARCH_ISSUE_FIELDS,
        }
    }
}

/// Searches pull requests and issues for `query` in each target's
/// repository, on the caller's worker. A project the reader has not read yet
/// is resolved here with the same `gh repo view` the reader runs, so the
/// search never depends on what was read earlier. See `search_with`.
pub(crate) fn search(
    node: &dyn NodeLink,
    targets: &[SearchTarget],
    query: &str,
) -> Result<Vec<crate::model::GithubSearchResult>, String> {
    let repositories = resolve_repositories(|cwd, arguments| gh(node, cwd, arguments), targets)?;
    search_with(|arguments| gh(node, None, arguments), &repositories, query)
}

/// The targets' repositories, once each by `owner/name` (GitHub names ignore
/// case), in order. A project with no GitHub remote is left out; a project
/// whose repository could not be read for any other reason fails the search,
/// which then cannot say it covered every project.
fn resolve_repositories(
    run: impl Fn(Option<&Path>, &[&str]) -> Result<String, GhFailure>,
    targets: &[SearchTarget],
) -> Result<Vec<String>, String> {
    let mut repositories: Vec<String> = Vec::new();
    for target in targets {
        let repository = match &target.repository {
            Some(repository) => repository.clone(),
            None => match run(
                Some(&target.root),
                &["repo", "view", "--json", "nameWithOwner"],
            )
            .and_then(|output| {
                serde_json::from_str::<serde_json::Value>(&output)
                    .ok()
                    .and_then(|value| {
                        value
                            .get("nameWithOwner")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned)
                    })
                    .filter(|name| hide_node_link::gh::is_repository(name))
                    .ok_or_else(|| GhFailure::network("repository identity is missing".into()))
            }) {
                Ok(repository) => repository,
                // A project with no GitHub remote is not one to search; any
                // other failure means the search cannot say it covered it.
                Err(failure) if failure.category == GithubFailureCategory::NoGithubRemote => {
                    continue;
                }
                Err(failure) => {
                    return Err(format!(
                        "gh repo view in {}: {}",
                        target.root.display(),
                        failure.reason
                    ));
                }
            },
        };
        if !repositories
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&repository))
        {
            repositories.push(repository);
        }
    }
    Ok(repositories)
}

/// Searches pull requests and issues for `query` in all the repositories at
/// once: one `gh search prs` and one `gh search issues`, however many
/// repositories there are (GitHub's search allows about 30 calls a minute).
/// The query goes as separate words, so it matches the way a search box does,
/// not as one quoted phrase. At most `SEARCH_LIMIT` of each come back, pull
/// requests first. A failed call fails the whole search, naming the call.
fn search_with(
    run: impl Fn(&[&str]) -> Result<String, GhFailure>,
    repositories: &[String],
    query: &str,
) -> Result<Vec<crate::model::GithubSearchResult>, String> {
    if repositories.is_empty() {
        return Ok(Vec::new());
    }
    let limit = SEARCH_LIMIT.to_string();
    let mut found: Vec<Vec<crate::model::GithubSearchResult>> = Vec::new();
    for kind in [SearchKind::Pr, SearchKind::Issue] {
        let mut arguments = vec!["search", kind.subcommand()];
        for repository in repositories {
            arguments.extend(["--repo", repository]);
        }
        arguments.extend(["--limit", &limit, "--json", kind.fields(), "--"]);
        arguments.extend(query.split_whitespace());
        let output = run(&arguments)
            .map_err(|error| format!("gh search {}: {}", kind.subcommand(), error.reason))?;
        let mut hits = parse_search(&output, kind, repositories)?;
        hits.truncate(SEARCH_LIMIT);
        found.push(hits);
    }
    Ok(found.into_iter().flatten().collect())
}

/// One `gh search` answer. A hit outside `repositories` is dropped: a
/// `repo:` qualifier in the query widens GitHub's search to that repository
/// too, and a search only covers the projects registered here.
fn parse_search(
    output: &str,
    kind: SearchKind,
    repositories: &[String],
) -> Result<Vec<crate::model::GithubSearchResult>, String> {
    #[derive(Deserialize)]
    struct Found {
        number: u32,
        title: String,
        state: String,
        url: String,
        #[serde(default, rename = "isDraft")]
        is_draft: bool,
        repository: FoundRepository,
    }
    #[derive(Deserialize)]
    struct FoundRepository {
        #[serde(rename = "nameWithOwner")]
        name_with_owner: String,
    }
    let found = serde_json::from_str::<Vec<Found>>(output).map_err(|error| {
        format!(
            "gh search {} returned output Hide could not read: {error}",
            kind.subcommand()
        )
    })?;
    let mut results = Vec::new();
    for hit in found {
        let repository = hit.repository.name_with_owner;
        if !repositories
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&repository))
        {
            continue;
        }
        let state = hit.state.to_ascii_lowercase();
        if !matches!(state.as_str(), "open" | "closed" | "merged") {
            return Err(format!(
                "gh search {} returned the state {:?}",
                kind.subcommand(),
                hit.state
            ));
        }
        // The link is drawn from data, so only a github.com address passes.
        if !hit.url.starts_with("https://github.com/") {
            return Err(format!(
                "gh search {} returned a link that is not on github.com",
                kind.subcommand()
            ));
        }
        results.push(crate::model::GithubSearchResult {
            kind,
            repository,
            number: hit.number,
            title: hit.title,
            url: hit.url,
            pr_state: matches!(kind, SearchKind::Pr).then(|| {
                crate::model::PrState::of(
                    badge(&state, hit.is_draft, None),
                    hit.is_draft,
                    crate::model::PullRequestChecks::Unknown,
                    None,
                )
            }),
            state,
        });
    }
    Ok(results)
}

/// What a pull request says for the work handed on from it (PRD
/// overview-lenses-prs): its body, which a new issue made from it starts
/// with (B12), and its failed checks and the reviews still asking for
/// changes, which an agent it is handed to starts from (D-46).
/// `Feedback`, in one `gh pr view` at `place` on the caller's worker.
pub(crate) fn pr_feedback(
    node: &dyn NodeLink,
    place: &Where,
    number: u32,
) -> Result<Feedback, String> {
    let number = number.to_string();
    let output = gh_at(
        node,
        place,
        &["pr", "view", &number, "--json", PR_FEEDBACK_FIELDS],
    )
    .map_err(|error| error.reason)?;
    parse_pr_feedback(&output)
}

/// Where a pull request outside a mission stands (PRD
/// mission-map-git-criteria B19, B20), in one `gh pr view` at `place` on the
/// caller's worker.
pub(crate) fn pr_standing(
    node: &dyn NodeLink,
    place: &Where,
    number: u32,
) -> Result<Standing, String> {
    #[derive(serde::Deserialize)]
    struct Viewed {
        state: String,
    }
    let number = number.to_string();
    let output = gh_at(
        node,
        place,
        &["pr", "view", &number, "--json", OUTSIDE_PR_FIELDS],
    )
    .map_err(|error| error.reason)?;
    let viewed = serde_json::from_str::<Viewed>(&output)
        .map_err(|error| format!("gh pr view returned output Hide could not read: {error}"))?;
    match viewed.state.as_str() {
        "OPEN" => Ok(Standing::Open),
        "CLOSED" => Ok(Standing::Closed),
        "MERGED" => Ok(Standing::Merged),
        other => Err(format!("gh pr view answered the unknown state {other:?}")),
    }
}

/// Pull request `number` at `place` as the project's list holds one, its
/// checks judged as the list judges them (the rollup, then the GitHub
/// Actions runs on its head), for a CI wait on a pull request the list's 200
/// newest no longer hold (PRD core-wait D-05): one `gh pr view` with the
/// list's fields and the rollup, and while it is open the repository's name
/// and the runs on its head, on the caller's worker.
pub(crate) fn pr_as_listed(
    node: &dyn NodeLink,
    place: &Where,
    number: u32,
) -> Result<PullRequestSnapshot, String> {
    let run = |arguments: &[&str]| gh_at(node, place, arguments);
    let viewed = run(&["pr", "view", &number.to_string(), "--json", WAIT_PR_FIELDS])
        .map_err(|error| error.reason)?;
    let mut pull_request = parse_pull_requests(&format!("[{viewed}]"))?
        .pop()
        .ok_or("gh pr view returned no pull request")?;
    if !is_open(&pull_request) {
        return Ok(pull_request);
    }
    let checks: GhOpenChecks = serde_json::from_str(&viewed)
        .map_err(|error| format!("gh pr view returned checks Hide could not read: {error}"))?;
    let mut open = OpenChecks::of(checks.status_check_rollup);
    let actions_jobs = open
        .actions_jobs
        .take()
        .map(|jobs| HashMap::from([(number, jobs)]))
        .unwrap_or_default();
    open.apply(&mut pull_request);
    let mut listed = Listed {
        pull_requests: vec![pull_request],
        actions_jobs,
    };
    let repository = read_identity(node, place);
    judge_head_runs(
        &run,
        repository.as_ref().map(|viewed| viewed.name.as_str()),
        &mut listed,
    );
    listed
        .pull_requests
        .pop()
        .ok_or_else(|| "the pull request read was lost".to_owned())
}

/// Where pull request `number` at `place` was made from (PRD
/// hide-plan-delegate D-19): its head branch, whether that branch is in
/// another repository, and the repository it is in, read in one `gh pr
/// view` on the caller's worker.
pub(crate) fn pr_head(
    node: &dyn NodeLink,
    place: &Where,
    number: u32,
) -> Result<ChangeHead, ChangeHeadFailure> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Viewed {
        head_ref_name: String,
        is_cross_repository: bool,
        url: String,
    }
    let number = number.to_string();
    let output = gh_at(
        node,
        place,
        &["pr", "view", &number, "--json", PLAN_PR_FIELDS],
    )
    .map_err(|failure| {
        // gh names a number the repository has no pull request of only
        // in its words.
        if failure
            .reason
            .to_ascii_lowercase()
            .contains("could not resolve to a pullrequest")
        {
            ChangeHeadFailure::Missing
        } else {
            ChangeHeadFailure::Unread(failure.reason)
        }
    })?;
    let viewed = serde_json::from_str::<Viewed>(&output).map_err(|error| {
        ChangeHeadFailure::Unread(format!(
            "gh pr view returned output Hide could not read: {error}"
        ))
    })?;
    let repository = host::change_request_of(&viewed.url)
        .map(|(repository, _)| repository)
        .ok_or_else(|| {
            ChangeHeadFailure::Unread(format!(
                "gh pr view named no repository in {:?}",
                viewed.url
            ))
        })?;
    Ok(ChangeHead {
        branch: viewed.head_ref_name,
        cross_repository: viewed.is_cross_repository,
        repository,
    })
}

fn parse_pr_feedback(output: &str) -> Result<Feedback, String> {
    #[derive(serde::Deserialize)]
    struct Person {
        login: String,
    }
    #[derive(serde::Deserialize)]
    struct Review {
        #[serde(default)]
        author: Option<Person>,
        #[serde(default)]
        state: String,
        #[serde(default)]
        body: String,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Viewed {
        // All three are what was asked for: an answer without them is no
        // answer, never a pull request with nothing failing.
        body: String,
        status_check_rollup: Vec<GhCheck>,
        reviews: Vec<Review>,
    }
    let viewed = serde_json::from_str::<Viewed>(output)
        .map_err(|error| format!("gh pr view returned output Hide could not read: {error}"))?;
    let failed = viewed
        .status_check_rollup
        .iter()
        .filter_map(GhCheck::failure)
        .collect();
    // A reviewer's change request stands until that reviewer's next review
    // approves or dismisses it; a comment-only review leaves it standing, as
    // GitHub's own review decision reads it. Reviews come oldest first.
    let mut standing: Vec<(Option<String>, Review)> = Vec::new();
    for review in viewed.reviews {
        let author = review.author.as_ref().map(|person| person.login.clone());
        match review.state.as_str() {
            "CHANGES_REQUESTED" => {
                standing.retain(|(known, _)| *known != author);
                standing.push((author, review));
            }
            "APPROVED" | "DISMISSED" => standing.retain(|(known, _)| *known != author),
            _ => {}
        }
    }
    let requests = standing
        .into_iter()
        .map(|(author, review)| crate::model::PrChangeRequest {
            author,
            body: review.body.trim().to_owned(),
        })
        .collect();
    Ok(Feedback {
        body: viewed.body,
        failed_checks: failed,
        change_requests: requests,
    })
}

/// The log of CI job `job`'s failed steps, which the node answers cut to its
/// end (`hide_node_link::gh::JOB_LOG_TAIL_BYTES`), for a Hide AI suggestion
/// investigation's CI read (PRD hide-ai-suggestions B7).
pub(crate) fn failed_job_log(
    node: &dyn NodeLink,
    place: &Where,
    job: u64,
) -> Result<String, GhFailure> {
    let job = job.to_string();
    gh_at(node, place, &["run", "view", "--job", &job, "--log-failed"])
}

/// Writes `Closes #issue` at the end of pull request `number`'s body so
/// GitHub closes the issue when it merges (PRD overview-lenses-prs D-13,
/// D-47): the body is read first, and a body that already closes the issue
/// is left as it is, so a retry never adds a second line. This is Hide's one
/// write to a pull request; `place` is where `gh` reads its repository.
pub(crate) fn write_closing_line(
    node: &dyn NodeLink,
    place: &Where,
    number: u32,
    issue: u32,
) -> Result<bool, String> {
    write_closing_line_with(|arguments| gh_at(node, place, arguments), number, issue)
}

/// `write_closing_line` through `gh`, which a test answers with a fixture.
fn write_closing_line_with(
    gh: impl Fn(&[&str]) -> Result<String, GhFailure>,
    number: u32,
    issue: u32,
) -> Result<bool, String> {
    let number = number.to_string();
    let output = gh(&["pr", "view", &number, "--json", "body"]).map_err(|error| error.reason)?;
    #[derive(serde::Deserialize)]
    struct Viewed {
        #[serde(default)]
        body: String,
    }
    let body = serde_json::from_str::<Viewed>(&output)
        .map_err(|error| format!("gh pr view returned output Hide could not read: {error}"))?
        .body;
    if closes_issue(&body, issue) {
        return Ok(false);
    }
    let next = with_closing_line(&body, issue);
    gh(&["pr", "edit", &number, "--body", &next]).map_err(|error| error.reason)?;
    Ok(true)
}

/// The keywords GitHub reads as closing an issue from a pull request's body.
const CLOSING_KEYWORDS: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// Whether `body` already closes issue `issue` of the pull request's own
/// repository: a closing keyword followed by `#N`, `owner/repo#N` or the
/// issue's URL. GitHub's own rule is prose, so this reads it word by word at
/// this one boundary.
pub(crate) fn closes_issue(body: &str, issue: u32) -> bool {
    let words: Vec<&str> = body.split_whitespace().collect();
    words.windows(2).any(|pair| {
        let keyword = pair[0].trim_end_matches(':').to_ascii_lowercase();
        CLOSING_KEYWORDS.contains(&keyword.as_str()) && referenced_issue(pair[1]) == Some(issue)
    })
}

/// The issue number a word names: `#12`, `owner/repo#12` or
/// `https://github.com/owner/repo/issues/12`, trailing punctuation aside.
fn referenced_issue(word: &str) -> Option<u32> {
    let word = word.trim_end_matches(['.', ',', ';', ':', ')', '!', '?']);
    let number = if let Some(rest) = word.strip_prefix("https://github.com/") {
        rest.split_once("/issues/")?.1
    } else {
        let (repository, number) = word.rsplit_once('#')?;
        if !(repository.is_empty() || repository.split('/').count() == 2) {
            return None;
        }
        number
    };
    if !is_number(number) {
        return None;
    }
    number.parse().ok()
}

/// `body` with `Closes #issue` on its own line after a blank line.
fn with_closing_line(body: &str, issue: u32) -> String {
    let body = body.trim_end();
    if body.is_empty() {
        format!("Closes #{issue}")
    } else {
        format!("{body}\n\nCloses #{issue}")
    }
}

fn read_linked_issues(
    node: &dyn NodeLink,
    root: &Where,
    fields: Option<&ProjectFields>,
    links: &[&crate::issues::IssueReference],
) -> Result<(Vec<crate::issues::IssueSnapshot>, Option<String>), GhFailure> {
    with_optional_projects(fields, |include_projects| {
        let query = issue_query(links, include_projects)?;
        let output = gh_at(
            node,
            root,
            &["api", "graphql", "-f", &format!("query={query}")],
        )?;
        parse_linked_issues(&output)
    })
}

fn issue_query(
    links: &[&crate::issues::IssueReference],
    include_projects: bool,
) -> Result<String, GhFailure> {
    let mut query = String::from("query HideLinkedIssues {");
    let projects = if include_projects {
        " projectItems(first:100){nodes{status:fieldValueByName(name:\"Status\"){... on ProjectV2ItemFieldSingleSelectValue{name}}}}"
    } else {
        ""
    };
    for (index, reference) in links.iter().enumerate() {
        let valid = crate::issues::IssueReference::parse(&reference.token(), None)
            .map_err(GhFailure::network)?;
        let (owner, name) = valid
            .repository
            .split_once('/')
            .expect("validated repository");
        query.push_str(&format!("r{index}:repository(owner:\"{owner}\",name:\"{name}\"){{issue(number:{}){{number title url state updatedAt createdAt closedAt author{{login}} assignees(first:100){{nodes{{login}}}} labels(first:{LABELS_PER_ISSUE}){{nodes{{name color}}}}{projects}}}}}", valid.number));
    }
    query.push('}');
    Ok(query)
}

/// Each linked issue GitHub answered. A link whose repository or issue does
/// not resolve (gone, renamed away, private to this login, or never real) is
/// `null` beside a `NOT_FOUND` error while the others are answered, so it is
/// left out and the rest are kept: one such link once failed the project's
/// whole issue read. Any other error fails the read.
fn parse_linked_issues(output: &str) -> Result<Vec<crate::issues::IssueSnapshot>, GhFailure> {
    let answer: serde_json::Value =
        serde_json::from_str(output).map_err(|error| GhFailure::network(error.to_string()))?;
    if let Some(errors) = answer.get("errors") {
        let not_found = |error: &serde_json::Value| {
            error.get("type").and_then(serde_json::Value::as_str) == Some("NOT_FOUND")
        };
        if !errors
            .as_array()
            .is_some_and(|errors| errors.iter().all(not_found))
        {
            return Err(GhFailure::network(
                "GitHub could not resolve the linked issues".into(),
            ));
        }
    }
    let data = answer
        .get("data")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| GhFailure::network("GitHub linked issue response has no data".into()))?;
    let mut issues = Vec::new();
    let mut unavailable = 0_usize;
    for repository in data.values() {
        let Some(mut issue) = repository
            .get("issue")
            .filter(|issue| !issue.is_null())
            .cloned()
        else {
            unavailable += 1;
            continue;
        };
        // GraphQL nests a connection's items under `nodes`; `gh issue list`
        // prints them as the list itself, which `parse_issues` reads.
        for connection in ["projectItems", "labels", "assignees"] {
            let items = issue
                .pointer(&format!("/{connection}/nodes"))
                .cloned()
                .unwrap_or_else(|| serde_json::json!([]));
            issue[connection] = items;
        }
        issues.push(issue);
    }
    if unavailable > 0 {
        crate::diagnostic!(
            serde_json::json!({"component":"github","kind":"linked_issue.unavailable","count":unavailable})
        );
    }
    crate::issues::parse_issues(&serde_json::Value::Array(issues).to_string())
        .map_err(GhFailure::network)
}

fn failed(reason: GhFailure) -> GithubStatusSnapshot {
    GithubStatusSnapshot {
        available: true,
        loading: false,
        stale: true,
        last_success_at_unix_ms: None,
        unavailable_reason: Some(reason.reason),
        failure_category: Some(reason.category),
        unread_queries: Vec::new(),
        host: None,
        repository: None,
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhPullRequest {
    title: String,
    number: u32,
    head_ref_name: String,
    #[serde(default)]
    head_ref_oid: Option<String>,
    #[serde(default)]
    is_cross_repository: bool,
    base_ref_name: String,
    state: String,
    review_decision: Option<String>,
    is_draft: bool,
    url: String,
    merged_at: Option<String>,
    updated_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    closed_at: Option<String>,
    #[serde(default)]
    closing_issues_references: Vec<GhIssueReference>,
    #[serde(default)]
    author: Option<GhAuthor>,
    #[serde(default)]
    merge_state_status: Option<String>,
    #[serde(default)]
    review_requests: Vec<GhReviewRequest>,
}

#[derive(Debug, Deserialize)]
struct GhAuthor {
    #[serde(default)]
    login: Option<String>,
    #[serde(default)]
    is_bot: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "__typename")]
enum GhReviewRequest {
    User {
        login: String,
    },
    Team {
        #[serde(default)]
        slug: Option<String>,
        #[serde(default)]
        name: Option<String>,
    },
    #[serde(other)]
    Other,
}

/// One row of the open list: a number and its checks, nothing else.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhOpenChecks {
    number: u32,
    status_check_rollup: Option<Vec<GhCheck>>,
}

#[derive(Debug, Deserialize)]
struct GhIssueReference {
    url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhMergedPullRequestProof {
    head_ref_oid: String,
    base_ref_name: String,
}

/// Exact head commits and base branches of the merged pull requests on one
/// branch.
///
/// Cleanup uses this only when ordinary Git ancestry cannot prove that a
/// worktree is merged. A branch name alone is never deletion evidence: the
/// caller matches the head commit and the base.
pub(crate) fn merged_pull_request_proofs(
    node: &dyn NodeLink,
    place: &Where,
    branch: &str,
) -> Result<Vec<MergedHead>, String> {
    let listed = gh_at(
        node,
        place,
        &[
            "pr",
            "list",
            "--state",
            "merged",
            "--head",
            branch,
            "--limit",
            MERGED_PROOF_LIMIT,
            "--json",
            MERGED_PROOF_FIELDS,
        ],
    )
    .map_err(|failure| {
        format!(
            "GitHub merge proof is unavailable ({}): {}",
            failure.category.english(),
            failure.reason
        )
    })?;
    parse_merged_pull_request_proofs(&listed)
}

fn parse_merged_pull_request_proofs(output: &str) -> Result<Vec<MergedHead>, String> {
    let listed: Vec<GhMergedPullRequestProof> = serde_json::from_str(output)
        .map_err(|error| format!("gh pr list returned merge proof Hide could not read: {error}"))?;
    Ok(listed
        .into_iter()
        .map(|proof| MergedHead {
            head_oid: proof.head_ref_oid,
            base_ref: proof.base_ref_name,
        })
        .collect())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "__typename")]
enum GhCheck {
    CheckRun {
        status: String,
        conclusion: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default, rename = "detailsUrl")]
        details_url: Option<String>,
        /// Set for a GitHub Actions job, whose workflow run judges it.
        #[serde(default, rename = "workflowName")]
        workflow: Option<String>,
    },
    StatusContext {
        state: String,
        #[serde(default)]
        context: Option<String>,
        #[serde(default, rename = "targetUrl")]
        target_url: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

/// A finished check run that did not pass.
const FAILED_CONCLUSIONS: [&str; 6] = [
    "FAILURE",
    "TIMED_OUT",
    "CANCELLED",
    "ACTION_REQUIRED",
    "STARTUP_FAILURE",
    "STALE",
];

/// A commit status that did not pass.
const FAILED_STATES: [&str; 2] = ["FAILURE", "ERROR"];

impl GhCheck {
    /// A job of a GitHub Actions workflow run.
    fn is_actions_job(&self) -> bool {
        matches!(self, GhCheck::CheckRun { workflow: Some(workflow), .. } if !workflow.is_empty())
    }

    /// The workflow run a job belongs to, from the address GitHub gives it
    /// (`…/actions/runs/<run>/job/<job>`), the one place the rollup names it.
    fn run_id(&self) -> Option<u64> {
        let GhCheck::CheckRun {
            details_url: Some(url),
            ..
        } = self
        else {
            return None;
        };
        let (_, rest) = url.split_once("/actions/runs/")?;
        rest.split('/').next()?.parse().ok()
    }

    /// A check that has not finished.
    fn is_pending(&self) -> bool {
        match self {
            GhCheck::CheckRun { status, .. } => matches!(
                status.as_str(),
                "QUEUED" | "IN_PROGRESS" | "WAITING" | "PENDING" | "REQUESTED"
            ),
            GhCheck::StatusContext { state, .. } => {
                matches!(state.as_str(), "PENDING" | "EXPECTED")
            }
            GhCheck::Unknown => false,
        }
    }

    /// A pending check that has reported: a required check GitHub only
    /// expects (`EXPECTED`) may never run, so it is not running.
    fn is_running(&self) -> bool {
        match self {
            GhCheck::StatusContext { state, .. } => state == "PENDING",
            check => check.is_pending(),
        }
    }

    /// The check by the name GitHub shows and the page that says why, when
    /// it failed; `None` for any other check.
    fn failure(&self) -> Option<crate::model::PrFailedCheck> {
        let (name, url) = match self {
            GhCheck::CheckRun {
                status,
                conclusion,
                name,
                details_url,
                ..
            } if status == "COMPLETED"
                && conclusion
                    .as_deref()
                    .is_some_and(|value| FAILED_CONCLUSIONS.contains(&value)) =>
            {
                (name, details_url)
            }
            GhCheck::StatusContext {
                state,
                context,
                target_url,
            } if FAILED_STATES.contains(&state.as_str()) => (context, target_url),
            _ => return None,
        };
        Some(crate::model::PrFailedCheck {
            name: name.clone().filter(|name| !name.trim().is_empty()),
            url: url.clone().filter(|url| url.starts_with("https://")),
        })
    }
}

/// What a pull request's rollup adds up to without GitHub Actions' jobs,
/// which their workflow runs judge instead (`judge_head_runs`).
fn rollup_checks(checks: Option<&[GhCheck]>) -> PullRequestChecks {
    let Some(checks) = checks else {
        return PullRequestChecks::Unknown;
    };
    let checks: Vec<&GhCheck> = checks
        .iter()
        .filter(|check| !check.is_actions_job())
        .collect();
    if checks.is_empty() {
        return PullRequestChecks::None;
    }
    let mut pending = false;
    let mut unknown = false;
    for check in checks {
        match check {
            GhCheck::CheckRun {
                status, conclusion, ..
            } if status == "COMPLETED" => match conclusion.as_deref() {
                Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => {}
                Some(value) if FAILED_CONCLUSIONS.contains(&value) => {
                    return PullRequestChecks::Failed;
                }
                _ => unknown = true,
            },
            GhCheck::CheckRun { status, .. }
                if matches!(
                    status.as_str(),
                    "QUEUED" | "IN_PROGRESS" | "WAITING" | "PENDING" | "REQUESTED"
                ) =>
            {
                pending = true
            }
            GhCheck::StatusContext { state, .. } => match state.as_str() {
                "SUCCESS" => {}
                value if FAILED_STATES.contains(&value) => return PullRequestChecks::Failed,
                "PENDING" | "EXPECTED" => pending = true,
                _ => unknown = true,
            },
            _ => unknown = true,
        }
    }
    if pending {
        PullRequestChecks::Pending
    } else if unknown {
        PullRequestChecks::Unknown
    } else {
        PullRequestChecks::Passing
    }
}

/// Every pull request `gh pr list --json` named, checks not read yet.
///
/// None is dropped: which one belongs to a checkout depends on the checkout's
/// commit, so a branch's older pull requests are candidates too
/// (`pull_request_for_checkout`).
pub fn parse_pull_requests(output: &str) -> Result<Vec<PullRequestSnapshot>, String> {
    let listed: Vec<GhPullRequest> = serde_json::from_str(output)
        .map_err(|error| format!("gh pr list returned output Hide could not read: {error}"))?;
    listed.into_iter().map(project).collect()
}

/// The open list's rows as checks by pull request number. A row whose rollup
/// is absent is `Unknown`, as it always was.
fn parse_open_checks(output: &str) -> Result<HashMap<u32, OpenChecks>, String> {
    let listed: Vec<GhOpenChecks> = serde_json::from_str(output)
        .map_err(|error| format!("gh pr list returned checks Hide could not read: {error}"))?;
    Ok(listed
        .into_iter()
        .map(|row| (row.number, OpenChecks::of(row.status_check_rollup)))
        .collect())
}

/// One open pull request's checks as the open list read them: the rollup, the
/// checks that failed by name, and how many are still running.
struct OpenChecks {
    rollup: PullRequestChecks,
    counts: Option<crate::model::PrCheckCounts>,
    failed: Vec<PrFailedCheck>,
    pending: u32,
    /// The pending checks that reported: all but `EXPECTED`.
    running: u32,
    /// The rollup's rows when it listed GitHub Actions jobs, which their
    /// workflow runs judge: `rollup` leaves them out, and the counts are
    /// taken again from the jobs of the runs that decide (`judge_head_runs`).
    actions_jobs: Option<Vec<GhCheck>>,
}

impl OpenChecks {
    fn of(rollup: Option<Vec<GhCheck>>) -> Self {
        let checks = rollup.as_deref();
        let all = || checks.into_iter().flatten();
        Self {
            rollup: rollup_checks(checks),
            counts: checks.map(count_checks),
            failed: all().filter_map(GhCheck::failure).collect(),
            pending: all().filter(|check| check.is_pending()).count() as u32,
            running: all().filter(|check| check.is_running()).count() as u32,
            actions_jobs: rollup.filter(|checks| checks.iter().any(GhCheck::is_actions_job)),
        }
    }

    /// What the card shows of these checks.
    fn apply(self, pull_request: &mut PullRequestSnapshot) {
        pull_request.checks = self.rollup;
        pull_request.work.failed_checks = self.failed;
        pull_request.work.pending_checks = self.pending;
        pull_request.work.check_counts = self.counts;
        pull_request.work.running_checks = self.running;
    }
}

fn count_checks(checks: &[GhCheck]) -> crate::model::PrCheckCounts {
    let mut counts = crate::model::PrCheckCounts {
        total: checks.len() as u32,
        ..Default::default()
    };
    for check in checks {
        match check {
            GhCheck::CheckRun {
                status, conclusion, ..
            } if status == "COMPLETED" => match conclusion.as_deref() {
                Some("SUCCESS") => counts.passed += 1,
                Some("SKIPPED" | "NEUTRAL") => counts.skipped += 1,
                Some(value) if FAILED_CONCLUSIONS.contains(&value) => counts.failed += 1,
                _ => counts.unknown += 1,
            },
            GhCheck::CheckRun { status, .. } if status == "IN_PROGRESS" => counts.running += 1,
            GhCheck::CheckRun { .. } if check.is_pending() => counts.waiting += 1,
            GhCheck::StatusContext { state, .. } => match state.as_str() {
                "SUCCESS" => counts.passed += 1,
                value if FAILED_STATES.contains(&value) => counts.failed += 1,
                "PENDING" => counts.running += 1,
                "EXPECTED" => counts.waiting += 1,
                _ => counts.unknown += 1,
            },
            _ => counts.unknown += 1,
        }
    }
    counts
}

fn project(listed: GhPullRequest) -> Result<PullRequestSnapshot, String> {
    let review = review_decision(listed.review_decision.as_deref());
    let reference = host::change_request_of(&listed.url).map(|(repository, number)| {
        crate::code_host::change_request(&host::GITHUB, repository, number)
    });
    Ok(PullRequestSnapshot {
        reference,
        closing_issues: listed
            .closing_issues_references
            .into_iter()
            .map(|issue| crate::issues::IssueReference::parse(&issue.url, None))
            .collect::<Result<_, _>>()?,
        title: listed.title,
        checks: PullRequestChecks::Unknown,
        badge: badge(&listed.state, listed.is_draft, review),
        number: listed.number,
        head_branch: listed.head_ref_name,
        base_branch: listed.base_ref_name,
        url: listed.url,
        review: review.filter(|_| !listed.is_draft && listed.state.eq_ignore_ascii_case("OPEN")),
        is_draft: listed.is_draft,
        merged_at_unix_ms: listed.merged_at.as_deref().and_then(parse_rfc3339_ms),
        updated_at_unix_ms: listed.updated_at.as_deref().and_then(parse_rfc3339_ms),
        created_at_unix_ms: listed.created_at.as_deref().and_then(parse_rfc3339_ms),
        closed_at_unix_ms: listed.closed_at.as_deref().and_then(parse_rfc3339_ms),
        head_oid: listed.head_ref_oid.filter(|oid| !oid.is_empty()),
        cross_repository: listed.is_cross_repository,
        work: PullRequestWork {
            author_is_bot: listed.author.as_ref().is_some_and(|author| author.is_bot),
            author: listed.author.and_then(|author| author.login),
            merge_state: listed
                .merge_state_status
                .as_deref()
                .map_or(MergeState::Unknown, MergeState::parse),
            review_requests: listed
                .review_requests
                .into_iter()
                .filter_map(|request| match request {
                    GhReviewRequest::User { login } => Some(ReviewRequest {
                        kind: ReviewRequestKind::User,
                        name: login,
                    }),
                    GhReviewRequest::Team { slug, name } => {
                        slug.or(name).map(|name| ReviewRequest {
                            kind: ReviewRequestKind::Team,
                            name,
                        })
                    }
                    GhReviewRequest::Other => None,
                })
                .collect(),
            ..PullRequestWork::default()
        },
    })
}

/// The mapping the whole feature's colour scheme rests on.
///
/// A draft is `open` whatever its review decision says, because a draft is not
/// asking to be reviewed. Anything `gh` reports that is not one of the three
/// known states is `open` rather than being dropped: a branch with a pull
/// request must not present as a branch with none.
pub fn badge(state: &str, is_draft: bool, review: Option<ReviewDecision>) -> PullRequestBadge {
    if state.eq_ignore_ascii_case("MERGED") {
        return PullRequestBadge::Merged;
    }
    if state.eq_ignore_ascii_case("CLOSED") {
        return PullRequestBadge::Closed;
    }
    if !is_draft && review.is_some() {
        return PullRequestBadge::Review;
    }
    PullRequestBadge::Open
}

pub fn review_decision(value: Option<&str>) -> Option<ReviewDecision> {
    match value?.to_ascii_uppercase().as_str() {
        "REVIEW_REQUIRED" => Some(ReviewDecision::ReviewRequired),
        "CHANGES_REQUESTED" => Some(ReviewDecision::ChangesRequested),
        "APPROVED" => Some(ReviewDecision::Approved),
        // An empty string is what `gh` reports for a pull request nobody has
        // been asked to review, which is `open`, not an unknown decision.
        _ => None,
    }
}

/// Whether `pull_request` is the work of a checkout on `branch` at commit
/// `head`. Every place a pull request is tied to a checkout asks this and
/// nothing else, because a branch name is not an identity: it is used again.
///
/// - A pull request from a fork never belongs to a local branch of the same
///   name.
/// - An open pull request belongs to the checkout on its head branch.
/// - A merged or closed one belongs only while the checkout's commit is
///   exactly the pull request's head. A branch name reused for new work has
///   a new commit, and the old merge must not follow it.
///
/// A checkout whose commit is not known yet (`head` absent) takes no settled
/// pull request, since it cannot be told from the reused name.
pub(crate) fn belongs_to_checkout(
    pull_request: &PullRequestSnapshot,
    branch: Option<&str>,
    head: Option<&str>,
) -> bool {
    // A fork's branch name says nothing about this repository's branch of
    // the same name, whether the pull request is open or long merged.
    if pull_request.cross_repository || branch != Some(pull_request.head_branch.as_str()) {
        return false;
    }
    if is_open(pull_request) {
        return true;
    }
    matches!((pull_request.head_oid.as_deref(), head), (Some(pull), Some(head)) if pull == head)
}

/// The pull request a checkout shows when several qualify: an open one, then
/// a merged one, then a closed one, the most recently updated first among
/// equals. A branch merged and then reopened for more work shows the work in
/// flight, not the merge behind it.
pub(crate) fn pull_request_for_checkout<'a>(
    pull_requests: &'a [PullRequestSnapshot],
    branch: Option<&str>,
    head: Option<&str>,
) -> Option<&'a PullRequestSnapshot> {
    pull_requests
        .iter()
        .filter(|pull_request| belongs_to_checkout(pull_request, branch, head))
        .min_by(|left, right| precedence(left, right))
}

fn precedence(left: &PullRequestSnapshot, right: &PullRequestSnapshot) -> std::cmp::Ordering {
    let rank = |pull_request: &PullRequestSnapshot| match pull_request.badge {
        PullRequestBadge::Merged => 1,
        PullRequestBadge::Closed => 2,
        PullRequestBadge::Open | PullRequestBadge::Review => 0,
    };
    rank(left)
        .cmp(&rank(right))
        .then_with(|| right.updated_at_unix_ms.cmp(&left.updated_at_unix_ms))
        .then_with(|| right.number.cmp(&left.number))
}

/// One pull request per head branch, for the views that list a branch once
/// (the PRs view, a worktree's base): the one `precedence` puts first,
/// whatever the checkout's commit. Which pull request a checkout holds is
/// `pull_request_for_checkout`'s answer, never this one.
pub(crate) fn preferred_per_branch(
    pull_requests: &[PullRequestSnapshot],
) -> Vec<&PullRequestSnapshot> {
    let mut candidates: Vec<&PullRequestSnapshot> = pull_requests.iter().collect();
    // Open first, then the most recently updated whether merged or closed:
    // the order these lists have always kept, so what they show is unchanged.
    candidates.sort_by(|left, right| {
        left.head_branch
            .cmp(&right.head_branch)
            .then_with(|| is_open(right).cmp(&is_open(left)))
            .then_with(|| right.updated_at_unix_ms.cmp(&left.updated_at_unix_ms))
            .then_with(|| right.number.cmp(&left.number))
    });
    candidates.dedup_by(|later, kept| later.head_branch == kept.head_branch);
    candidates
}

fn is_open(pull_request: &PullRequestSnapshot) -> bool {
    !pull_request.badge.is_settled()
}

/// The pull request `branch` opened in `repository` itself, as the catalog
/// lists it: the one `pinned` by number, else one opened at or after
/// `opened_since` (any time for `None`), an open one first and then the
/// latest. A fork's branch of the same name, or a pull request whose address
/// names another repository or number, is never it.
pub(crate) fn branch_pull_request<'a>(
    catalog: &'a GithubProjectSnapshot,
    repository: &str,
    branch: &str,
    pinned: Option<u64>,
    opened_since: Option<u64>,
) -> Option<&'a PullRequestSnapshot> {
    catalog
        .pull_requests
        .iter()
        .filter(|pull| {
            pull.url
                .strip_prefix("https://github.com/")
                .and_then(|path| path.split_once("/pull/"))
                .is_some_and(|(actual_repository, number)| {
                    actual_repository.eq_ignore_ascii_case(repository)
                        && number == pull.number.to_string()
                })
        })
        .filter(|pull| !pull.cross_repository && pull.head_branch == branch)
        .filter(|pull| match (pinned, opened_since) {
            (Some(number), _) => u64::from(pull.number) == number,
            (None, Some(since)) => pull.created_at_unix_ms.is_some_and(|at| at >= since),
            (None, None) => true,
        })
        .max_by_key(|pull| {
            (
                matches!(
                    pull.badge,
                    PullRequestBadge::Open | PullRequestBadge::Review
                ),
                pull.number,
            )
        })
}

/// `gh` timestamps are RFC 3339 in UTC (`2026-09-03T04:15:00Z`). Only the
/// instant is needed - the card renders "N minutes ago" from it - so this
/// converts without pulling in a date library for one format.
pub fn parse_rfc3339_ms(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.len() < 20 {
        return None;
    }
    let bytes = value.as_bytes();
    let number = |start: usize, end: usize| -> Option<u64> {
        std::str::from_utf8(&bytes[start..end]).ok()?.parse().ok()
    };
    let year = number(0, 4)?;
    let month = number(5, 7)?;
    let day = number(8, 10)?;
    let hour = number(11, 13)?;
    let minute = number(14, 16)?;
    let second = number(17, 19)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000)
}

/// Days since 1970-01-01 for a proleptic Gregorian date at or after it.
///
/// Written as whole leap-year counts rather than an era formula: the inputs
/// are `gh` timestamps, all of them modern, and a reader can check this by
/// eye against a calendar.
fn days_from_civil(year: u64, month: u64, day: u64) -> u64 {
    const CUMULATIVE: [u64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap_days_before = |year: u64| {
        let previous = year - 1;
        previous / 4 - previous / 100 + previous / 400
    };
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    let leaps = leap_days_before(year) - leap_days_before(1970);
    let leap_day_this_year = u64::from(leap(year) && month > 2);
    365 * (year - 1970) + leaps + CUMULATIVE[(month - 1) as usize] + leap_day_this_year + day - 1
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug)]
pub(crate) struct GhFailure {
    pub(crate) category: GithubFailureCategory,
    pub(crate) reason: String,
}

/// Closes the one issue the backlog made (`되돌리기`, PRD overview-device-tasks
/// D-21). GitHub keeps a closed issue; Hide never deletes one.
pub(crate) fn close_issue(
    node: &dyn NodeLink,
    place: &Where,
    repository: &str,
    number: u32,
) -> Result<(), GhFailure> {
    gh_at(
        node,
        place,
        &["issue", "close", &number.to_string(), "--repo", repository],
    )
    .map(|_| ())
}

impl From<GhFailure> for HostFailure {
    fn from(failure: GhFailure) -> Self {
        Self {
            category: failure.category,
            reason: failure.reason,
        }
    }
}

impl GhFailure {
    fn network(reason: String) -> Self {
        Self {
            category: GithubFailureCategory::NetworkOrRateLimit,
            reason,
        }
    }
}

/// Where a `gh` command finds its repository: a checkout on the machine it
/// runs on, or, for a checkout on another machine, the repository's name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Where {
    Checkout(PathBuf),
    Repository(String),
}

fn gh_at(node: &dyn NodeLink, place: &Where, arguments: &[&str]) -> Result<String, GhFailure> {
    match place {
        Where::Checkout(root) => gh(node, Some(root), arguments),
        Where::Repository(repository) => run_gh_call(node, None, Some(repository), arguments),
    }
}

fn gh(node: &dyn NodeLink, cwd: Option<&Path>, arguments: &[&str]) -> Result<String, GhFailure> {
    run_gh_call(node, cwd, None, arguments)
}

fn run_gh_call(
    node: &dyn NodeLink,
    cwd: Option<&Path>,
    repository: Option<&str>,
    arguments: &[&str],
) -> Result<String, GhFailure> {
    run_gh_call_at(
        node,
        cwd.map(|cwd| cwd.to_string_lossy()).as_deref(),
        repository,
        arguments,
    )
}

fn run_gh_call_at(
    node: &dyn NodeLink,
    cwd: Option<&str>,
    repository: Option<&str>,
    arguments: &[&str],
) -> Result<String, GhFailure> {
    let call = Call::Gh {
        cwd: cwd.map(str::to_owned),
        args: arguments
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect(),
        repository: repository.map(str::to_owned),
    };
    match crate::node_access::call_as(node, call, GH_CALL_TIMEOUT) {
        Ok(GhAnswer::Output { stdout }) => Ok(stdout),
        Ok(GhAnswer::Failed { category, reason }) => Err(GhFailure { category, reason }),
        Err(error) => Err(GhFailure::network(format!(
            "gh could not be asked for: {error}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_host::{CheckoutRemotes, CodeHosts};
    use crate::model::GithubReadOutcome;

    /// A repository whose issue list is empty, and where every linked issue
    /// asked for is gone; it counts the linked-issue queries.
    #[derive(Default)]
    struct GoneLinks {
        linked_queries: std::sync::atomic::AtomicUsize,
    }

    impl NodeLink for GoneLinks {
        fn call(
            &self,
            call: Call,
            _timeout: Duration,
        ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
            let Call::Gh { args, .. } = call else {
                panic!("only gh is asked");
            };
            let stdout = match args.first().map(String::as_str) {
                Some("repo") => r#"{"nameWithOwner":"acme/project","id":"R1","visibility":"PUBLIC","defaultBranchRef":{"name":"main"}}"#.to_owned(),
                Some("issue") => "[]".to_owned(),
                _ if args.iter().any(|arg| arg.contains("HideLinkedIssues")) => {
                    self.linked_queries
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    r#"{"data":{"r0":{"issue":null}},"errors":[{"type":"NOT_FOUND"}]}"#.to_owned()
                }
                _ => r#"{"data":{}}"#.to_owned(),
            };
            Ok(serde_json::to_value(GhAnswer::Output { stdout })
                .unwrap()
                .into())
        }
    }

    #[test]
    fn a_linked_issue_github_cannot_find_is_not_asked_for_again_while_it_is_linked() {
        let node = GoneLinks::default();
        let root = Where::Repository("acme/project".to_owned());
        let gone = crate::issues::IssueReference::parse("acme/project#7", None).unwrap();
        let mut unresolved = UnresolvedLinks::new();
        let asked = || {
            node.linked_queries
                .load(std::sync::atomic::Ordering::Relaxed)
        };

        read_issues(
            &node,
            &root,
            None,
            std::slice::from_ref(&gone),
            &mut unresolved,
        )
        .unwrap();
        assert_eq!(asked(), 1);
        read_issues(
            &node,
            &root,
            None,
            std::slice::from_ref(&gone),
            &mut unresolved,
        )
        .unwrap();
        assert_eq!(asked(), 1, "the second read asks nothing for it");

        read_issues(&node, &root, None, &[], &mut unresolved).unwrap();
        assert!(unresolved.is_empty(), "a link nothing holds is let go");
        read_issues(
            &node,
            &root,
            None,
            std::slice::from_ref(&gone),
            &mut unresolved,
        )
        .unwrap();
        assert_eq!(asked(), 2, "linked again, it is asked again");
    }

    /// A repository whose `gh` prints `version` and refuses the list of every
    /// pull request when `list_fails`; it records every command asked.
    struct Repository {
        version: &'static str,
        list_fails: bool,
        /// `gh repo view` of the repository's identity fails; the issues'
        /// own name is still answered.
        identity_fails: bool,
        asked: Mutex<Vec<Vec<String>>>,
        /// Where each call was asked: its folder and its repository name.
        places: Mutex<Vec<(Option<String>, Option<String>)>>,
        /// What `gh auth status` prints; when its scopes leave out
        /// `read:project`, an issue list with Projects fields is refused.
        auth_status: Mutex<&'static str>,
    }

    const SCOPED: &str = "github.com\n  - Token scopes: 'gist', 'project', 'read:org', 'repo'\n";
    const UNSCOPED: &str = "github.com\n  - Token scopes: 'gist', 'read:org', 'repo'\n";
    /// Signed in to github.com and an Enterprise server, so neither alone is
    /// the server `gh` answered from.
    const TWO_SERVERS: &str = "github.com\n  - Token scopes: 'gist', 'project', 'read:org', 'repo'\nghe.example\n  - Token scopes: 'gist', 'project', 'read:org', 'repo'\n";

    impl Repository {
        fn new(version: &'static str, list_fails: bool) -> Self {
            Self {
                version,
                list_fails,
                identity_fails: false,
                asked: Mutex::default(),
                places: Mutex::default(),
                auth_status: Mutex::new(SCOPED),
            }
        }

        fn read(&self) -> GithubProjectSnapshot {
            self.read_with(&RefusedProjects::default())
        }

        /// One pass's read, with what earlier passes learned.
        fn read_with(&self, refused: &RefusedProjects) -> GithubProjectSnapshot {
            let place = crate::code_host::CodeHosts::STANDARD
                .place_of("acme/project")
                .unwrap();
            self.read_at(&place, refused)
        }

        /// One pass's read of `place`.
        fn read_at(&self, place: &Place, refused: &RefusedProjects) -> GithubProjectSnapshot {
            let due = DueRead {
                root: Path::new("/repo"),
                place,
                root_path: "/repo",
                links: &[],
                generation: 1,
            };
            read_root(
                self,
                (&std::cell::OnceCell::new(), refused),
                &due,
                &KnownChecks::default(),
                &mut UnresolvedLinks::new(),
            )
        }

        fn asked_for_pull_requests(&self) -> bool {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .any(|args| args.starts_with(&["pr".to_owned(), "list".to_owned()]))
        }
    }

    impl NodeLink for Repository {
        fn call(
            &self,
            call: Call,
            _timeout: Duration,
        ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
            let Call::Gh {
                args,
                cwd,
                repository,
            } = call
            else {
                panic!("only gh is asked");
            };
            self.asked.lock().unwrap().push(args.clone());
            self.places.lock().unwrap().push((cwd, repository));
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let output = |stdout: &str| GhAnswer::Output {
                stdout: stdout.to_owned(),
            };
            let unscoped = *self.auth_status.lock().unwrap() == UNSCOPED;
            let answer = match words.as_slice() {
                ["--version"] => output(self.version),
                ["auth", "status", "--active"] => output(*self.auth_status.lock().unwrap()),
                // What gh 2.105 answers when another stored account's token
                // has lapsed, though the active one is signed in (#2767).
                ["auth", "status"] => GhAnswer::Failed {
                    category: GithubFailureCategory::NotLoggedIn,
                    reason: "X Failed to log in to github.com account other (default)\n  - Active account: false\n  - The token in default is invalid.".to_owned(),
                },
                // What GitHub answers a token without `read:project` (gh 2.76).
                ["issue", ..] if unscoped && words.iter().any(|w| w.contains("projectItems")) => {
                    GhAnswer::Failed {
                        category: GithubFailureCategory::NetworkOrRateLimit,
                        reason: "GraphQL: Your token has not been granted the required scopes to execute this query. The 'projectItems' field requires one of the following scopes: ['read:project'], but your token has only been granted the: ['gist', 'read:org', 'repo'] scopes. Please modify your token's scopes at: https://github.com/settings/tokens.".to_owned(),
                    }
                }
                ["issue", ..] | ["pr", "list", "--state", "open", ..] => output("[]"),
                ["api", "user", ..] => output("example-user"),
                ["repo", "view", "--json", fields]
                    if self.identity_fails && *fields == hide_node_link::gh::REPOSITORY_FIELDS =>
                {
                    GhAnswer::Failed {
                        category: GithubFailureCategory::NetworkOrRateLimit,
                        reason: "HTTP 502: Bad Gateway".to_owned(),
                    }
                }
                ["repo", ..] => output(
                    r#"{"nameWithOwner":"acme/project","id":"R1","visibility":"PUBLIC","defaultBranchRef":{"name":"main"}}"#,
                ),
                ["pr", "list", "--state", "all", ..] if self.list_fails => GhAnswer::Failed {
                    category: GithubFailureCategory::NetworkOrRateLimit,
                    reason: "Unknown JSON field: \"closingIssuesReferences\"".to_owned(),
                },
                ["pr", "list", ..] => output("[]"),
                _ => output(r#"{"data":{}}"#),
            };
            Ok(serde_json::to_value(answer).unwrap().into())
        }
    }

    #[test]
    fn a_gh_older_than_the_commands_need_is_named_before_any_of_them_is_sent() {
        let old = Repository::new("gh version 2.58.0 (2024-10-01)\n", false);
        let project = old.read();
        assert_eq!(
            project.status.failure_category,
            Some(GithubFailureCategory::Outdated)
        );
        assert_eq!(
            project.status.unavailable_reason.as_deref(),
            Some("gh 2.58.0 is older than 2.72.0, the oldest release Hide reads GitHub with")
        );
        assert!(!old.asked_for_pull_requests());

        let current = Repository::new("gh version 2.72.0 (2025-04-30)\n", false);
        let project = current.read();
        assert_eq!(project.status.failure_category, None);
        assert!(project.pull_requests_read);
        assert_eq!(project.issues_read, PartRead::Read);
    }

    #[test]
    fn a_lapsed_inactive_account_beside_a_signed_in_active_one_still_reads_github() {
        let repository = Repository::new("gh version 2.76.2 (2025-07-30)\n", false);
        let project = repository.read();
        assert_eq!(project.status.failure_category, None);
        assert_eq!(project.status.unavailable_reason, None);
        assert!(project.pull_requests_read);
        assert_eq!(project.issues_read, PartRead::Read);
    }

    #[test]
    fn a_version_gh_does_not_say_leaves_the_refusal_to_auth_status() {
        for version in ["gh version DEV\n", ""] {
            let project = Repository::new(version, false).read();
            assert_eq!(project.status.failure_category, None, "{version:?}");
            assert!(project.pull_requests_read, "{version:?}");
        }
    }

    /// The lines main's read pass asks `gh` over this fake, in a checkout and
    /// by a device's repository name alike, sorted: taken from main's own pass
    /// (dafa8fc52b) run over the same answers.
    const MAIN_PASS: &[&str] = &[
        r#"["--version"]"#,
        r#"["api","graphql","-f","query=query HidePrFacts { repository(owner:\"acme\",name:\"project\") { pullRequests(states:OPEN,first:100,orderBy:{field:UPDATED_AT,direction:DESC}) { nodes { number mergeQueueEntry { position } timelineItems(last:10,itemTypes:[REVIEW_REQUESTED_EVENT]) { nodes { ... on ReviewRequestedEvent { createdAt requestedReviewer { ... on User { login } ... on Bot { login } ... on Mannequin { login } ... on Team { slug } } } } } latestOpinionatedReviews(first:20) { totalCount nodes { author { login } state submittedAt } } latestReviews(first:20) { totalCount nodes { author { login } state submittedAt } } baseRef { branchProtectionRule { requiredApprovingReviewCount } } } } } }"]"#,
        r#"["api","user","--jq",".login"]"#,
        r#"["auth","status","--active"]"#,
        r#"["issue","list","--state","closed","--limit","201","--search","sort:updated-desc","--json","number,title,url,state,labels,author,assignees,projectItems,updatedAt,createdAt,closedAt"]"#,
        r#"["issue","list","--state","open","--limit","201","--search","sort:updated-desc","--json","number,title,url,state,labels,author,assignees,projectItems,updatedAt,createdAt,closedAt"]"#,
        r#"["pr","list","--state","all","--limit","200","--json","number,title,headRefName,headRefOid,isCrossRepository,baseRefName,state,reviewDecision,isDraft,url,mergedAt,updatedAt,createdAt,closedAt,closingIssuesReferences,author,mergeStateStatus,reviewRequests"]"#,
        r#"["pr","list","--state","open","--limit","200","--json","number,statusCheckRollup"]"#,
        r#"["pr","list","--state","open","--search","review-requested:@me","--limit","200","--json","number"]"#,
        r#"["repo","view","--json","nameWithOwner"]"#,
        r#"["repo","view","--json","nameWithOwner,id,visibility,defaultBranchRef"]"#,
    ];

    /// A read pass asks `gh` exactly the lines main's asked, in a checkout and
    /// by a device's repository name: a device on an older Hide runs only the
    /// lines its allow-list names, so a new or changed line would lose that
    /// device's pull requests.
    #[test]
    fn a_read_pass_asks_gh_main_s_lines_in_a_checkout_and_by_name() {
        let main: Vec<Vec<String>> = MAIN_PASS
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let checkout = crate::code_host::CodeHosts::STANDARD
            .placement_of_checkout(
                Path::new("/repo"),
                crate::code_host::CheckoutRemotes::Unknown,
            )
            .place()
            .unwrap();
        let named = crate::code_host::CodeHosts::STANDARD
            .place_of("acme/project")
            .unwrap();
        for place in [checkout, named] {
            let fake = Repository::new("gh version 2.76.2 (2025-07-30)\n", false);
            fake.read_at(&place, &RefusedProjects::default());
            let mut asked = fake.asked.lock().unwrap().clone();
            asked.sort();
            assert_eq!(asked, main, "{place:?}");
        }
    }

    /// A repository place, a repository setting or a device's origin, is
    /// read by its name in no folder; a checkout, its remotes listed or not,
    /// in its folder by no name. Only the account's own questions carry
    /// neither.
    #[test]
    fn a_read_pass_asks_by_name_for_a_repository_place_and_in_its_folder_for_a_checkout() {
        let named = CodeHosts::STANDARD.place_of("acme/project").unwrap();
        let checkout = CodeHosts::STANDARD
            .placement_of_checkout(Path::new("/repo"), CheckoutRemotes::Unknown)
            .place()
            .unwrap();
        for (place, folder, name) in [
            (named, None, Some("acme/project")),
            (checkout, Some("/repo"), None),
        ] {
            let fake = Repository::new("gh version 2.76.2 (2025-07-30)\n", false);
            fake.read_at(&place, &RefusedProjects::default());
            let asked = fake.asked.lock().unwrap().clone();
            let places = fake.places.lock().unwrap().clone();
            for (args, (cwd, repository)) in asked.iter().zip(&places) {
                let account = matches!(
                    args.iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .as_slice(),
                    ["--version"] | ["auth", "status", "--active"] | ["api", "user", ..]
                );
                if account {
                    continue;
                }
                assert_eq!(cwd.as_deref(), folder, "{args:?}");
                assert_eq!(repository.as_deref(), name, "{args:?}");
            }
            assert!(fake.asked_for_pull_requests(), "{place:?}");
        }
    }

    /// A repository's identity from one `gh repo view`: its name, its id,
    /// its default branch (none for an empty repository) and whether it is
    /// public: `PUBLIC` is, `PRIVATE` and `INTERNAL` are not, anything else
    /// is not known.
    #[test]
    fn a_repositorys_identity_is_its_name_id_default_branch_and_visibility() {
        let viewed = |visibility: &'static str, branch: &'static str| {
            let node = Answering::new(move |words| match words {
                ["repo", "view", "--json", fields]
                    if *fields == hide_node_link::gh::REPOSITORY_FIELDS =>
                {
                    Some(format!(
                        r#"{{"nameWithOwner":"acme/app","id":"R1","visibility":"{visibility}","defaultBranchRef":{branch}}}"#
                    ))
                }
                other => panic!("not an identity read: {other:?}"),
            });
            read_identity(&node, &Where::Repository("acme/app".to_owned())).unwrap()
        };
        let public = viewed("PUBLIC", r#"{"name":"main"}"#);
        assert_eq!(public.name, "acme/app");
        assert_eq!(public.id.as_deref(), Some("R1"));
        assert_eq!(public.public, Some(true));
        assert_eq!(public.default_branch.as_deref(), Some("main"));
        assert_eq!(viewed("PRIVATE", "null").public, Some(false));
        assert_eq!(viewed("INTERNAL", "null").public, Some(false));
        assert_eq!(viewed("SECRET", "null").public, None);
        assert_eq!(viewed("PUBLIC", "null").default_branch, None);
        assert_eq!(viewed("PUBLIC", r#"{"name":""}"#).default_branch, None);
    }

    /// A node whose `gh` answers each call by `answer`: `None` is a call
    /// refused with `refusal`, GitHub's 404 unless a test names another. The
    /// calls asked are kept.
    type Answer = Box<dyn Fn(&[&str]) -> Option<String> + Send + Sync>;

    struct Answering {
        answer: Answer,
        refusal: (GithubFailureCategory, &'static str),
        asked: Mutex<Vec<Vec<String>>>,
    }

    impl Answering {
        fn new(answer: impl Fn(&[&str]) -> Option<String> + Send + Sync + 'static) -> Self {
            Self::refusing(
                (
                    GithubFailureCategory::NetworkOrRateLimit,
                    "HTTP 404: Not Found",
                ),
                answer,
            )
        }

        fn refusing(
            refusal: (GithubFailureCategory, &'static str),
            answer: impl Fn(&[&str]) -> Option<String> + Send + Sync + 'static,
        ) -> Self {
            Self {
                answer: Box::new(answer),
                refusal,
                asked: Mutex::default(),
            }
        }

        fn asked(&self) -> Vec<Vec<String>> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl NodeLink for Answering {
        fn call(
            &self,
            call: Call,
            _timeout: Duration,
        ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
            let Call::Gh { args, .. } = call else {
                panic!("only gh is asked");
            };
            self.asked.lock().unwrap().push(args.clone());
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let answer = match (self.answer)(&words) {
                Some(stdout) => GhAnswer::Output { stdout },
                None => GhAnswer::Failed {
                    category: self.refusal.0,
                    reason: self.refusal.1.to_owned(),
                },
            };
            Ok(serde_json::to_value(answer).unwrap().into())
        }
    }

    /// Whether the base branch takes a direct push: an unprotected branch is
    /// judged by its rulesets alone; a protected one whose protection asks
    /// for a pull request takes none, and its rulesets are not asked; a
    /// protection that allows a push still has its rulesets judge; an answer
    /// GitHub did not give, or one Hide cannot read, leaves the question open
    /// as a code.
    #[test]
    fn a_base_branch_takes_a_push_only_where_its_protection_and_its_rules_both_allow_one() {
        type Reads = (
            Option<&'static str>,
            Option<&'static str>,
            Option<&'static str>,
        );
        let judge = |(protected, protection, rules): Reads| {
            let node = Answering::new(move |words| match words {
                ["repo", "view", "--json", "nameWithOwner"] => {
                    Some(r#"{"nameWithOwner":"acme/app"}"#.to_owned())
                }
                ["api", "--jq", _, endpoint] if endpoint.ends_with("/protection") => {
                    protection.map(str::to_owned)
                }
                ["api", "--jq", _, endpoint] if endpoint.contains("/rules/branches/") => {
                    rules.map(str::to_owned)
                }
                ["api", "--jq", _, endpoint] if endpoint.contains("/branches/") => {
                    protected.map(str::to_owned)
                }
                other => panic!("not a base push read: {other:?}"),
            });
            let verdict = base_push(&node, Path::new("/repo"), "main");
            let asked_rules = node.asked.lock().unwrap().iter().any(|args| {
                args.last()
                    .is_some_and(|endpoint| endpoint.contains("/rules/"))
            });
            (verdict, asked_rules)
        };
        let push = Some("push");
        let pr_only = Some("pr_only");
        assert_eq!(judge((Some("false"), None, push)), (Ok(true), true));
        assert_eq!(judge((Some("false"), None, pr_only)), (Ok(false), true));
        assert_eq!(judge((Some("true"), pr_only, push)), (Ok(false), false));
        assert_eq!(judge((Some("true"), push, push)), (Ok(true), true));
        assert_eq!(judge((Some("true"), push, pr_only)), (Ok(false), true));
        assert_eq!(
            judge((Some("true"), None, push)).0,
            Err("branch_push_unread".to_owned()),
            "the protection of a repository the account does not administer"
        );
        assert_eq!(
            judge((Some("maybe"), None, push)).0,
            Err("branch_push_unreadable".to_owned())
        );
        assert_eq!(
            judge((Some("false"), None, Some("later"))).0,
            Err("branch_push_unreadable".to_owned())
        );
        let unnamed = Answering::new(|_| None);
        assert_eq!(
            base_push(&unnamed, Path::new("/repo"), "main"),
            Err("branch_push_repository_unread".to_owned())
        );
    }

    /// A pull request's standing is GitHub's state for it; a state Hide does
    /// not know, or a view GitHub refused, is not a standing.
    #[test]
    fn a_pull_requests_standing_is_its_open_closed_or_merged_state() {
        let standing = |state: &'static str| {
            let node = Answering::new(move |words| match words {
                ["pr", "view", "7", "--json", fields] if *fields == OUTSIDE_PR_FIELDS => {
                    Some(format!(r#"{{"state":"{state}"}}"#))
                }
                other => panic!("not a standing read: {other:?}"),
            });
            let standing = pr_standing(&node, &Where::Repository("acme/app".to_owned()), 7);
            for asked in node.asked() {
                let words: Vec<&str> = asked.iter().map(String::as_str).collect();
                assert!(
                    hide_node_link::gh::allowed(&words),
                    "{words:?} is refused by the host"
                );
            }
            standing
        };
        assert_eq!(standing("OPEN"), Ok(Standing::Open));
        assert_eq!(standing("CLOSED"), Ok(Standing::Closed));
        assert_eq!(standing("MERGED"), Ok(Standing::Merged));
        assert!(standing("DRAFT").is_err());
        let refused = Answering::new(|_| None);
        assert_eq!(
            pr_standing(&refused, &Where::Repository("acme/app".to_owned()), 7),
            Err("HTTP 404: Not Found".to_owned())
        );
    }

    /// with-hide/hide#2254, found by the core-wait verifier: a CI wait on an
    /// open pull request older than the list's 200 newest reads it by number
    /// as the list would hold it, a failure with its checks' names and a pass
    /// as a pass; a settled one by its state alone; runs that cannot be read
    /// leave its checks unknown, never passed.
    #[test]
    fn a_pull_request_the_list_no_longer_holds_is_read_by_number_with_its_checks() {
        let read = |state: &'static str, conclusion: &'static str, runs: bool| {
            let node = Answering::new(move |words| {
                match words {
                ["pr", "view", "2254", "--json", fields] if *fields == WAIT_PR_FIELDS => {
                    Some(format!(
                        r#"{{"title":"t","number":2254,"headRefName":"old","headRefOid":"{}","isCrossRepository":false,"baseRefName":"main","state":"{state}","reviewDecision":"","isDraft":false,"url":"https://github.com/acme/app/pull/2254","mergedAt":null,"updatedAt":"2026-09-01T10:00:00Z","statusCheckRollup":[{}]}}"#,
                        head('a'),
                        run_job("verify", 7, "lint", "COMPLETED", &format!(r#""{conclusion}""#)),
                    ))
                }
                ["repo", "view", "--json", fields]
                    if *fields == hide_node_link::gh::REPOSITORY_FIELDS =>
                {
                    Some(r#"{"nameWithOwner":"acme/app","id":"R1","visibility":"PUBLIC","defaultBranchRef":{"name":"main"}}"#.to_owned())
                }
                ["api", "graphql", "-f", _] => runs.then(|| {
                    format!(
                        r#"{{"data":{{"repository":{{"c0":{{"checkSuites":{{"totalCount":1,"nodes":[{}]}}}}}}}}}}"#,
                        run_suite(
                            VERIFY,
                            7,
                            "pull_request",
                            "COMPLETED",
                            &format!(r#""{conclusion}""#),
                            "2026-09-01T10:00:00Z",
                        )
                    )
                }),
                other => panic!("not a read of #2254: {other:?}"),
            }
            });
            let read = pr_as_listed(&node, &Where::Repository("acme/app".to_owned()), 2254);
            // A node and a device's host run only what `allowed` names: a
            // read this fake answers but the host would refuse proves nothing.
            for asked in node.asked() {
                let words: Vec<&str> = asked.iter().map(String::as_str).collect();
                assert!(
                    hide_node_link::gh::allowed(&words),
                    "{words:?} is refused by the host"
                );
            }
            read.unwrap()
        };
        let ci = crate::waits::WaitTarget::Ci(2254);
        let judge = |pull: &PullRequestSnapshot| crate::waits::judge_listed(&ci, pull);
        assert_eq!(
            judge(&read("OPEN", "FAILURE", true)),
            Some(crate::waits::WaitOutcome::CiFailed {
                checks: vec!["lint".to_owned()]
            })
        );
        assert_eq!(
            judge(&read("OPEN", "SUCCESS", true)),
            Some(crate::waits::WaitOutcome::CiPassed)
        );
        assert_eq!(
            judge(&read("CLOSED", "FAILURE", true)),
            Some(crate::waits::WaitOutcome::ClosedUnmerged)
        );
        let unread = read("OPEN", "SUCCESS", false);
        assert_eq!(unread.checks, PullRequestChecks::Unknown);
        assert_eq!(judge(&unread), None);
    }

    /// A write from a card is its one command line; a merge GitHub says was
    /// already made counts as done, so asking again after a lost answer
    /// converges; a branch update first names its repository; any other
    /// failure is a code the card words, with GitHub's text kept for the log.
    #[test]
    fn a_card_write_is_its_one_command_and_a_merge_already_made_is_done() {
        let line = |words: &[&str]| {
            words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let head = "a".repeat(40);
        let checkout = CodeHosts::STANDARD
            .placement_of_checkout(Path::new("/repo"), CheckoutRemotes::Unknown)
            .place()
            .unwrap();
        let merge = |node: &Answering| {
            let unit = checkout.host();
            unit.merge().unwrap().merge(node, &checkout, 7, None, &head)
        };
        let update = |node: &Answering| {
            let unit = checkout.host();
            unit.update_branch()
                .unwrap()
                .update_branch(node, &checkout, 7, &head)
        };
        let refused = |text: &'static str| {
            Answering::refusing((GithubFailureCategory::NetworkOrRateLimit, text), |_| None)
        };

        let merged = Answering::new(|words| matches!(words, ["pr", "merge", ..]).then(String::new));
        assert_eq!(merge(&merged), Ok(()));
        assert_eq!(
            merged.asked(),
            vec![line(&["pr", "merge", "7", "--match-head-commit", &head])]
        );
        assert_eq!(
            merge(&refused("! Pull request acme/app#7 was already merged")),
            Ok(())
        );
        let blocked = "X Pull request acme/app#7 is not mergeable: the base branch policy prohibits the merge";
        assert_eq!(
            merge(&refused(blocked)),
            Err(crate::code_host::WriteFailure {
                reason: crate::model::PrWriteFailure::NotMergeable,
                detail: blocked.to_owned(),
                read_again: false,
            })
        );

        // GitHub's unit asks the core to read again exactly where it always
        // did: a moved head on any write, and a conflict a branch update
        // made; never after an unknown answer or another refusal.
        let read_again = |result: Result<(), crate::code_host::WriteFailure>| {
            let failure = result.unwrap_err();
            (failure.reason, failure.read_again)
        };
        assert_eq!(
            read_again(merge(&refused(
                "Head branch was modified. Review and try the merge again."
            ))),
            (crate::model::PrWriteFailure::HeadMoved, true)
        );
        assert_eq!(
            read_again(merge(&refused("Pull request has merge conflicts"))),
            (crate::model::PrWriteFailure::Conflict, false)
        );
        assert_eq!(
            read_again(merge(&refused("dial tcp: connection refused"))),
            (crate::model::PrWriteFailure::Unreachable, false)
        );

        let named = |words: &[&str]| {
            matches!(words, ["repo", "view", "--json", "nameWithOwner"])
                .then(|| r#"{"nameWithOwner":"acme/app"}"#.to_owned())
        };
        let updated = Answering::new(move |words| match words {
            ["api", "--method", "PUT", ..] => Some("{}".to_owned()),
            other => named(other),
        });
        assert_eq!(update(&updated), Ok(()));
        assert_eq!(
            updated.asked(),
            vec![
                line(&["repo", "view", "--json", "nameWithOwner"]),
                line(&[
                    "api",
                    "--method",
                    "PUT",
                    "repos/acme/app/pulls/7/update-branch",
                    "-f",
                    &format!("expected_head_sha={head}"),
                ]),
            ]
        );
        // A branch update is no merge: "already merged" is its failure.
        let late = Answering::refusing(
            (
                GithubFailureCategory::NetworkOrRateLimit,
                "Pull request is already merged",
            ),
            named,
        );
        assert_eq!(
            update(&late).unwrap_err().reason,
            crate::model::PrWriteFailure::Failed
        );
        let conflicted = Answering::refusing(
            (
                GithubFailureCategory::NetworkOrRateLimit,
                "merge conflict between base and head",
            ),
            named,
        );
        assert_eq!(
            read_again(update(&conflicted)),
            (crate::model::PrWriteFailure::Conflict, true)
        );
        // A repository `gh` cannot name takes no write.
        let unnamed = refused("HTTP 404: Not Found");
        assert_eq!(
            update(&unnamed).unwrap_err().reason,
            crate::model::PrWriteFailure::Failed
        );
        assert_eq!(unnamed.asked().len(), 1);
    }

    /// What the agent a pull request is handed to starts from, read in one
    /// `gh pr view`: its body, the checks that failed and each reviewer's
    /// standing request for changes; a read GitHub refused is its reason.
    #[test]
    fn handed_over_feedback_is_the_body_the_failed_checks_and_the_standing_change_requests() {
        let place = CodeHosts::STANDARD.place_of("acme/app").unwrap();
        let feedback = |node: &Answering| {
            let unit = place.host();
            unit.handover().unwrap().feedback(node, &place, 7)
        };
        let node = Answering::new(|words| {
            match words {
            ["pr", "view", "7", "--json", fields] if *fields == PR_FEEDBACK_FIELDS => Some(
                r#"{
                    "body": "Reads the remote primary.",
                    "statusCheckRollup": [
                        {"__typename":"CheckRun","name":"verify","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/acme/app/actions/runs/1"},
                        {"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"SUCCESS"}
                    ],
                    "reviews": [
                        {"author":{"login":"ana"},"state":"CHANGES_REQUESTED","body":"Split the reader."},
                        {"author":{"login":"bo"},"state":"APPROVED","body":""}
                    ]
                }"#
                .to_owned(),
            ),
            other => panic!("not a feedback read: {other:?}"),
        }
        });
        let read = feedback(&node).unwrap();
        assert_eq!(read.body, "Reads the remote primary.");
        assert_eq!(
            read.failed_checks,
            vec![crate::model::PrFailedCheck {
                name: Some("verify".into()),
                url: Some("https://github.com/acme/app/actions/runs/1".into()),
            }]
        );
        assert_eq!(
            read.change_requests,
            vec![crate::model::PrChangeRequest {
                author: Some("ana".into()),
                body: "Split the reader.".into(),
            }]
        );
        assert_eq!(node.asked().len(), 1);
        assert_eq!(
            feedback(&Answering::new(|_| None)).unwrap_err(),
            "HTTP 404: Not Found"
        );
    }

    /// A `gh` that is not installed, or not signed in, is named in the read's
    /// status by its category, and nothing is listed with it.
    #[test]
    fn a_gh_that_is_missing_or_signed_out_is_named_and_asked_for_no_list() {
        let place = CodeHosts::STANDARD.place_of("acme/project").unwrap();
        for (category, text) in [
            (GithubFailureCategory::NotInstalled, "gh: command not found"),
            (
                GithubFailureCategory::NotLoggedIn,
                "You are not logged into any GitHub hosts. To log in, run: gh auth login",
            ),
        ] {
            let node = Answering::refusing((category, text), |_| None);
            let due = DueRead {
                root: Path::new("/repo"),
                place: &place,
                root_path: "/repo",
                links: &[],
                generation: 1,
            };
            let project = read_root(
                &node,
                (&std::cell::OnceCell::new(), &RefusedProjects::default()),
                &due,
                &KnownChecks::default(),
                &mut UnresolvedLinks::new(),
            );
            assert_eq!(project.status.failure_category, Some(category));
            assert!(!project.status.available, "{category:?}");
            assert!(!project.pull_requests_read, "{category:?}");
            let listed = node
                .asked()
                .into_iter()
                .filter(|args| matches!(args.first().map(String::as_str), Some("pr" | "issue")))
                .collect::<Vec<_>>();
            assert_eq!(listed, Vec::<Vec<String>>::new(), "{category:?}");
        }
    }

    /// The server of a checkout `gh` read in place, row by row from the
    /// decided table of cases: the checkout's remotes as its node lists
    /// them, the servers `auth status` names, and the addresses one pass
    /// read.
    #[test]
    fn a_checkout_s_server_is_decided_as_the_table_of_cases_says() {
        const GITHUB: &str = "https://github.com/acme/app.git";
        const ENTERPRISE: &str = "https://ghe.example/acme/app.git";
        const ALIAS: &str = "git@work:acme/app.git";
        const UNLISTED: &[&str] = &["(not listed)"];
        let server = |remotes: &[&str], signed_in: &[&str], name: &str, addresses: &[&str]| {
            let listed: Vec<String> = remotes.iter().map(|remote| (*remote).to_owned()).collect();
            let read = if remotes == UNLISTED {
                CheckoutRemotes::Unknown
            } else {
                CheckoutRemotes::Addresses(&listed)
            };
            let Some(Place::Checkout {
                remotes,
                remotes_complete,
                ..
            }) = CodeHosts::STANDARD
                .placement_of_checkout(Path::new("/repo"), read)
                .place()
            else {
                panic!("{listed:?} is read in the checkout");
            };
            let signed_in: Vec<String> = signed_in
                .iter()
                .map(|server| (*server).to_owned())
                .collect();
            server_of_checkout((&remotes, remotes_complete), name, &signed_in, addresses)
        };
        let at = |server: &str| Some(server.to_owned());
        let pull = "https://ghe.example/acme/app/pull/7";
        // Remotes, the servers `auth status` names, `nameWithOwner`, the
        // pass's addresses, and the server.
        type Row<'a> = (
            &'a [&'a str],
            &'a [&'a str],
            &'a str,
            &'a [&'a str],
            Option<String>,
        );
        let rows: &[Row] = &[
            (&[GITHUB], &[], "acme/app", &[], at("github.com")),
            (
                &["git@github.com:me/app.git", GITHUB],
                &[],
                "acme/app",
                &[],
                at("github.com"),
            ),
            (
                &["git@github.com:old/name.git"],
                &[],
                "acme/app",
                &[],
                at("github.com"),
            ),
            (
                &[ENTERPRISE],
                &["ghe.example"],
                "acme/app",
                &[],
                at("ghe.example"),
            ),
            (
                &[ENTERPRISE],
                &["github.com", "ghe.example"],
                "acme/app",
                &[],
                at("ghe.example"),
            ),
            (&[ENTERPRISE], &[], "acme/app", &[], None),
            (&[ENTERPRISE], &[], "acme/app", &[pull], at("ghe.example")),
            (&[ALIAS], &["github.com"], "acme/app", &[], at("github.com")),
            (
                &[ALIAS],
                &["github.com", "ghe.example"],
                "acme/app",
                &[],
                None,
            ),
            (&[ALIAS], &[], "acme/app", &[], None),
            (&[GITHUB, ALIAS], &[], "acme/app", &[], None),
            (
                &[GITHUB, ALIAS],
                &["github.com", "ghe.example"],
                "acme/app",
                &[],
                None,
            ),
            (
                &[GITHUB, "git@work:other/thing.git"],
                &[],
                "acme/app",
                &[],
                at("github.com"),
            ),
            (
                &[
                    "https://github.com/old/name.git",
                    "http://ghe.example/acme/app.git",
                ],
                &[],
                "acme/app",
                &[],
                None,
            ),
            (
                &[GITHUB, ENTERPRISE],
                &["github.com", "ghe.example"],
                "acme/app",
                &[],
                None,
            ),
            (
                &[GITHUB, ENTERPRISE],
                &["github.com", "ghe.example"],
                "acme/app",
                &[pull],
                at("ghe.example"),
            ),
            // gitlab.com's unit reads its remote, so beside a GitHub one the
            // checkout's list is complete and the GitHub remote decides.
            (
                &[GITHUB, "git@gitlab.com:acme/app.git"],
                &[],
                "acme/app",
                &[],
                at("github.com"),
            ),
            (
                &[GITHUB, "git@gitlab.com:acme/app.git"],
                &["github.com"],
                "acme/app",
                &[],
                at("github.com"),
            ),
            (UNLISTED, &["github.com"], "acme/app", &[], at("github.com")),
            (UNLISTED, &[], "acme/app", &[], None),
            (
                &[GITHUB],
                &["github.com"],
                "acme/app",
                &["https://github.com/acme/app/pull/1", pull],
                None,
            ),
        ];
        for (remotes, signed_in, name, addresses, expected) in rows {
            assert_eq!(
                &server(remotes, signed_in, name, addresses),
                expected,
                "{remotes:?} signed in to {signed_in:?} with {addresses:?}"
            );
        }
        // With GitHub registered alone, nothing reads a gitlab.com remote, so
        // it is an unconfirmed host beside the GitHub one, as before
        // gitlab.com was registered.
        let listed = vec![GITHUB.to_owned(), "git@gitlab.com:acme/app.git".to_owned()];
        let Some(Place::Checkout {
            remotes,
            remotes_complete,
            ..
        }) = crate::code_host::tests::GITHUB_ONLY
            .placement_of_checkout(Path::new("/repo"), CheckoutRemotes::Addresses(&listed))
            .place()
        else {
            panic!("{listed:?} is read in the checkout");
        };
        assert_eq!(
            server_of_checkout((&remotes, remotes_complete), "acme/app", &[], &[]),
            None
        );
        // A remote no unit reads is an unconfirmed host that could carry the
        // repository's name: the remotes alone settle nothing beside it.
        let unread = "http://ghe.example/acme/app.git";
        assert_eq!(
            server(
                &["https://github.com/old/name.git", unread],
                &[],
                "acme/app",
                &[]
            ),
            None
        );
        assert_eq!(server(&[GITHUB, unread], &[], "acme/app", &[]), None);
        assert_eq!(
            server(&[GITHUB, unread], &[], "acme/app", &[pull]),
            at("ghe.example")
        );
        assert_eq!(
            server(&[GITHUB, unread], &["github.com"], "acme/app", &[]),
            at("github.com")
        );
        // An address of another repository whose name starts the same, and
        // two addresses that differ only in the port, are taken as written.
        assert_eq!(
            server(
                &[ALIAS],
                &[],
                "acme/app",
                &["https://github.com/acme/app-two/pull/1"]
            ),
            None
        );
        assert_eq!(
            server(
                &[GITHUB],
                &[],
                "acme/app",
                &[
                    "https://ghe.example/acme/app/pull/1",
                    "https://ghe.example:8443/acme/app/issues/2"
                ]
            ),
            None
        );
    }

    /// A checkout whose server is not known keeps every fact `gh` gave about
    /// its repository, read as read, and makes nothing that needs the server.
    #[test]
    fn a_checkout_whose_server_is_not_known_keeps_gh_s_facts_and_no_address() {
        let fake = Repository::new("gh version 2.76.2 (2025-07-30)\n", false);
        *fake.auth_status.lock().unwrap() = TWO_SERVERS;
        let alias = ["git@work:acme/project.git".to_owned()];
        let checkout = CodeHosts::STANDARD
            .placement_of_checkout(Path::new("/repo"), CheckoutRemotes::Addresses(&alias))
            .place()
            .unwrap();
        let project = fake.read_at(&checkout, &RefusedProjects::default());
        assert_eq!(project.identity_read, PartRead::Read);
        assert_eq!(project.read_outcome(), GithubReadOutcome::Read);
        assert_eq!(
            project.repository,
            Some(RepositoryIdentity {
                repository: None,
                name: "acme/project".to_owned(),
                id: Some("R1".to_owned()),
                public: Some(true),
                default_branch: Some("main".to_owned()),
                url: None,
            })
        );
        assert_eq!(project.default_branch(), Some("main"));
        assert_eq!(
            project.repository_id(),
            None,
            "the id alone could be another server's repository's: no key is made"
        );

        // A renamed repository's remote alone settles the server; beside a
        // remote no unit reads it does not.
        let renamed = ["https://github.com/old/name.git".to_owned()];
        let mixed = [
            renamed[0].clone(),
            "http://ghe.example/acme/project.git".to_owned(),
        ];
        for (remotes, server) in [(&renamed[..], Some("github.com")), (&mixed[..], None)] {
            let place = CodeHosts::STANDARD
                .placement_of_checkout(Path::new("/repo"), CheckoutRemotes::Addresses(remotes))
                .place()
                .unwrap();
            let project = fake.read_at(&place, &RefusedProjects::default());
            let identity = project.repository.unwrap();
            assert_eq!(
                identity
                    .repository
                    .as_ref()
                    .map(|repository| repository.authority.as_str()),
                server,
                "{remotes:?}"
            );
            assert_eq!(
                (identity.name.as_str(), identity.id.as_deref()),
                ("acme/project", Some("R1"))
            );
            assert_eq!(project.identity_read, PartRead::Read);
        }

        let named = fake.read_at(
            &CodeHosts::STANDARD.place_of("acme/project").unwrap(),
            &RefusedProjects::default(),
        );
        assert_eq!(
            named.repository.and_then(|identity| identity.repository),
            CodeHosts::STANDARD
                .repository("acme/project")
                .map(|(_, repository)| repository),
            "a place that names the repository keeps the server it carries"
        );
    }

    /// The identity read failing alone is named failed, so the clock asks
    /// again, while the lists it was read beside stand as read.
    #[test]
    fn a_failed_identity_read_alone_is_named_failed_and_the_lists_stand() {
        let repository = Repository {
            identity_fails: true,
            ..Repository::new("gh version 2.76.2 (2025-07-30)\n", false)
        };
        let project = repository.read();
        assert!(project.pull_requests_read);
        assert_eq!(project.status.failure_category, None);
        assert_eq!(project.issues_read, PartRead::Read);
        assert_eq!(project.identity_read, PartRead::Failed);
        assert_eq!(project.repository, None);
        assert_eq!(
            project.read_outcome(),
            crate::model::GithubReadOutcome::IssuesFailed
        );
        let read = Repository::new("gh version 2.76.2 (2025-07-30)\n", false).read();
        assert_eq!(read.identity_read, PartRead::Read);
        assert_eq!(read.read_outcome(), crate::model::GithubReadOutcome::Read);
    }

    #[test]
    fn a_failed_pull_request_list_keeps_the_issues_and_the_repository_read_beside_it() {
        let project = Repository::new("gh version 2.76.2 (2025-07-30)\n", true).read();
        assert!(!project.pull_requests_read);
        assert_eq!(
            project.read_outcome(),
            crate::model::GithubReadOutcome::Failed
        );
        assert!(project.status.unavailable_reason.is_some());
        assert_eq!(project.issues_read, PartRead::Read);
        assert_eq!(project.repository_id(), Some("R1"));
        assert_eq!(project.default_branch(), Some("main"));
    }

    /// A token without `read:project` is refused the issues' Projects
    /// fields on every read. The read succeeds without them, is logged as a
    /// success with the refusal as its warning and shows no failure, and the
    /// refusal is remembered: until the token changes no read asks for them.
    #[test]
    fn a_token_without_read_project_is_asked_for_projects_until_it_is_refused_and_after_it_changes()
    {
        let repository = Repository::new("gh version 2.76.2 (2025-07-30)\n", false);
        *repository.auth_status.lock().unwrap() = UNSCOPED;
        let refused = RefusedProjects::default();
        let asked_projects = || {
            repository
                .asked
                .lock()
                .unwrap()
                .iter()
                .filter(|args| {
                    args[0] == "issue" && args.iter().any(|a| a.contains("projectItems"))
                })
                .count()
        };
        let (first, records) = crate::diagnostics::capture(|| repository.read_with(&refused));
        assert!(first.pull_requests_read);
        assert_eq!(first.issues_read, PartRead::Read);
        assert_eq!(first.status.unavailable_reason, None);
        assert_eq!(first.status.failure_category, None);
        let outcome: Vec<_> = records
            .iter()
            .filter(|record| {
                matches!(
                    record["kind"].as_str(),
                    Some(
                        "pull_requests.ok"
                            | "pull_requests.empty"
                            | "pull_requests.failed"
                            | "pull_requests.no_remote"
                    )
                )
            })
            .collect();
        assert_eq!(outcome.len(), 1);
        assert_eq!(outcome[0]["kind"], "pull_requests.empty");
        assert!(
            outcome[0]["warning"]
                .as_str()
                .is_some_and(|warning| warning.contains("read:project")),
            "{outcome:?}"
        );
        // The open and the closed list are asked side by side.
        let refusals = asked_projects();
        assert!((1..=2).contains(&refusals), "{refusals}");

        for _ in 0..3 {
            let again = repository.read_with(&refused);
            assert_eq!(again.issues_read, PartRead::Read);
            assert_eq!(again.status.unavailable_reason, None);
        }
        assert_eq!(
            asked_projects(),
            refusals,
            "the same token is not asked again"
        );

        // `gh auth refresh -s read:project`
        *repository.auth_status.lock().unwrap() = SCOPED;
        repository.read_with(&refused);
        assert_eq!(asked_projects(), refusals + 2, "another token is asked");
        repository.read_with(&refused);
        assert_eq!(
            asked_projects(),
            refusals + 4,
            "and keeps being asked while it answers"
        );
    }

    /// A Projects read that failed for any reason but a refusal of the
    /// fields, such as the network, is asked again on the next read.
    #[test]
    fn a_projects_read_the_network_failed_is_asked_again() {
        let refused = RefusedProjects::default();
        let fields = ProjectFields {
            token: 1,
            refused: &refused,
        };
        for _ in 0..2 {
            let mut attempts = Vec::new();
            let (_, warning) = with_optional_projects(Some(&fields), |include_projects| {
                attempts.push(include_projects);
                if include_projects {
                    return Err(GhFailure::network(
                        "gh: Post \"https://api.github.com/graphql\": i/o timeout".into(),
                    ));
                }
                Ok(())
            })
            .unwrap();
            assert_eq!(attempts, [true, false]);
            assert!(warning.is_some_and(|warning| warning.contains("timeout")));
        }
        assert!(refused.lock().unwrap().is_none());
    }

    #[test]
    fn a_compare_says_contains_only_for_ahead_or_identical() {
        assert_eq!(parse_compare_status("ahead\n"), Ok(true));
        assert_eq!(parse_compare_status("identical"), Ok(true));
        assert_eq!(parse_compare_status("behind"), Ok(false));
        assert_eq!(parse_compare_status("diverged"), Ok(false));
        assert!(parse_compare_status("").is_err());
        let sha = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            parse_merge_commit(&format!("{sha}\n")),
            Ok(Some(sha.into()))
        );
        assert_eq!(parse_merge_commit("null\n"), Ok(None));
        assert!(parse_merge_commit("main").is_err());
    }

    /// A fixture `gh` answers at once; a one-second deadline read a loaded
    /// machine's slow shell start as a timeout, the network category.
    #[cfg(unix)]
    #[test]
    fn optional_project_permission_does_not_prevent_basic_issue_resolution() {
        let reference = crate::issues::IssueReference::parse("acme/project#42", None).unwrap();
        let mut attempts = Vec::new();
        let (issues, warning) = with_optional_projects(None, |include_projects| {
            attempts.push(include_projects);
            let query = issue_query(&[&reference], include_projects)?;
            if include_projects {
                assert!(query.contains("projectItems"));
                return Err(GhFailure::network("INSUFFICIENT_SCOPES: read:project".into()));
            }
            assert!(!query.contains("projectItems"));
            parse_linked_issues(r#"{"data":{"r0":{"issue":{"number":42,"title":"Task","url":"https://github.com/acme/project/issues/42","state":"OPEN","updatedAt":null}}}}"#)
        }).unwrap();
        assert_eq!(attempts, vec![true, false]);
        assert!(warning.is_some());
        assert_eq!(issues[0].reference, reference);
        assert!(issues[0].project_status.is_none());
    }

    fn label(name: &str, color: Option<&str>) -> crate::tasks::TaskLabel {
        crate::tasks::TaskLabel {
            name: name.into(),
            color: color.map(Into::into),
        }
    }

    #[test]
    fn the_issue_list_brings_each_issues_labels_to_its_task() {
        // What `gh issue list --json ...,labels,...` prints for a label (gh 2.76).
        let listed = r#"[{"number":7,"title":"Fix","url":"https://github.com/acme/app/issues/7","state":"OPEN","labels":[{"id":"LA_1","name":"bug","description":"","color":"d73a4a"},{"id":"LA_2","name":"odd","description":"","color":"red;x"}],"projectItems":[],"updatedAt":"2026-10-01T00:00:00Z"},{"number":8,"title":"Plain","url":"https://github.com/acme/app/issues/8","state":"OPEN","labels":[],"projectItems":[],"updatedAt":"2026-09-30T00:00:00Z"}]"#;
        for include_projects in [true, false] {
            let asked = Mutex::new(Vec::<String>::new());
            let issues = list_issues(
                &|arguments: &[&str]| {
                    let fields =
                        arguments[arguments.iter().position(|a| *a == "--json").unwrap() + 1];
                    asked.lock().unwrap().push(fields.to_owned());
                    Ok(if arguments[3] == "closed" {
                        "[]".to_owned()
                    } else {
                        listed.to_owned()
                    })
                },
                include_projects,
            )
            .expect("the list answers");
            let fields = asked.into_inner().unwrap();
            assert_eq!(
                fields.len(),
                2,
                "one open and one closed list, no read per issue"
            );
            assert!(
                fields[0].split(',').any(|field| field == "labels"),
                "the list asks for labels whether or not it asks for projects: {}",
                fields[0]
            );
            let tasks = crate::tasks::github_tasks(
                &crate::issues::ProjectIssuesSnapshot {
                    repository: Some("acme/app".into()),
                    issues,
                    ..Default::default()
                },
                None,
                &GithubStatusSnapshot::default(),
                false,
            )
            .tasks;
            assert_eq!(
                tasks[0].labels,
                vec![label("bug", Some("d73a4a")), label("odd", None)],
                "a colour that is not six hex digits is no colour"
            );
            assert!(tasks[1].labels.is_empty());
            let wire = serde_json::to_value(&tasks).unwrap();
            assert_eq!(
                wire[0]["labels"],
                serde_json::json!([{"name": "bug", "color": "d73a4a"}, {"name": "odd", "color": null}])
            );
            assert!(
                wire[1].get("labels").is_none(),
                "an issue with no label carries none on the wire"
            );
        }
    }

    /// What `gh api graphql` printed on 2026-10-14 (gh 2.76) for one issue
    /// that resolves, a repository that does not and an issue that does not:
    /// the unresolved aliases are `null` beside `NOT_FOUND` errors.
    #[test]
    fn a_linked_issue_that_does_not_resolve_leaves_the_others_read() {
        let partial = r#"{"data":{"r0":{"issue":{"number":12,"title":"Kept","url":"https://github.com/acme/app/issues/12","state":"OPEN","updatedAt":null}},"r1":null,"r2":{"issue":null}},"errors":[{"type":"NOT_FOUND","path":["r1"],"locations":[{"line":1,"column":118}],"message":"Could not resolve to a Repository with the name 'acme/override'."},{"type":"NOT_FOUND","path":["r2","issue"],"locations":[{"line":1,"column":255}],"message":"Could not resolve to an Issue with the number of 999999."}]}"#;
        let issues = parse_linked_issues(partial).expect("the resolved link is read");
        assert_eq!(
            issues
                .iter()
                .map(|issue| issue.reference.token())
                .collect::<Vec<_>>(),
            ["acme/app#12"]
        );
        // Any other error is no answer for the links it names.
        let refused = r#"{"data":{"r0":null},"errors":[{"type":"FORBIDDEN","path":["r0"],"message":"Resource not accessible"}]}"#;
        assert!(parse_linked_issues(refused).is_err());
    }

    #[test]
    fn a_linked_issue_read_by_number_carries_its_labels() {
        let reference = crate::issues::IssueReference::parse("acme/other#12", None).unwrap();
        for include_projects in [true, false] {
            let query = issue_query(&[&reference], include_projects).unwrap();
            assert!(
                query.contains("labels(first:100){nodes{name color}}"),
                "{query}"
            );
        }
        let issues = parse_linked_issues(r#"{"data":{"r0":{"issue":{"number":12,"title":"Elsewhere","url":"https://github.com/acme/other/issues/12","state":"CLOSED","updatedAt":null,"labels":{"nodes":[{"name":"blocked","color":"000000"}]}}},"r1":{"issue":{"number":13,"title":"Bare","url":"https://github.com/acme/other/issues/13","state":"OPEN","updatedAt":null}}}}"#).unwrap();
        let by_number = |number: u32| {
            issues
                .iter()
                .find(|issue| issue.reference.number == number)
                .expect("issue answered")
        };
        assert_eq!(by_number(12).labels, vec![label("blocked", Some("000000"))]);
        assert!(by_number(13).labels.is_empty());
    }

    #[test]
    fn an_issue_panel_read_keeps_a_real_comment_page_and_drops_a_colour_that_is_not_hex() {
        let comment = |n: u32| {
            format!(
                r#"{{"author":{{"login":"c{n}"}},"createdAt":"2026-09-2{n}T00:00:00Z","body":" note {n} "}}"#
            )
        };
        let comments: Vec<String> = (1..=5).map(comment).collect();
        let output = format!(
            r#"{{"data":{{"repository":{{"issue":{{"body":"본문","labels":{{"nodes":[{{"name":"bug","color":"d73a4a"}},{{"name":"odd","color":"red;x"}}]}},"author":{{"login":"example","name":""}},"assignees":{{"nodes":[{{"login":"a1"}}]}},"comments":{{"nodes":[{}],"totalCount":120,"pageInfo":{{"hasNextPage":true,"endCursor":"page-1"}}}},"createdAt":"2026-09-27T00:00:00Z"}}}}}}}}"#,
            comments.join(",")
        );
        let detail = parse_issue_detail(&output).unwrap();
        assert_eq!(detail.body, "본문");
        assert_eq!(
            detail
                .labels
                .iter()
                .map(|label| (label.name.as_str(), label.color.as_deref()))
                .collect::<Vec<_>>(),
            vec![("bug", Some("d73a4a")), ("odd", None)]
        );
        assert_eq!(detail.author.as_deref(), Some("example"));
        assert_eq!(detail.assignees, vec!["a1".to_owned()]);
        assert_eq!(
            detail.created_at_unix_ms,
            parse_rfc3339_ms("2026-09-27T00:00:00Z")
        );
        assert_eq!(detail.comment_count, Some(120));
        assert_eq!(detail.comments_cursor.as_deref(), Some("page-1"));
        assert!(detail.comments_has_more);
        assert_eq!(
            detail
                .comments
                .iter()
                .map(|comment| (comment.author.as_deref(), comment.body.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (Some("c1"), "note 1"),
                (Some("c2"), "note 2"),
                (Some("c3"), "note 3"),
                (Some("c4"), "note 4"),
                (Some("c5"), "note 5")
            ]
        );
        assert!(parse_issue_detail("{}").is_err(), "a body is required");
        for cursor in ["", "한글", &"x".repeat(1025)] {
            let mut malformed: serde_json::Value = serde_json::from_str(&output).unwrap();
            malformed["data"]["repository"]["issue"]["comments"]["pageInfo"]["endCursor"] =
                serde_json::json!(cursor);
            assert!(
                parse_issue_detail(&malformed.to_string()).is_err(),
                "an unusable next cursor must fail at the read"
            );
        }
    }

    #[test]
    fn a_closing_line_is_written_once_however_often_it_is_asked_for() {
        // `gh` over a body kept in memory: `pr view` prints it, `pr edit` replaces it.
        let body = std::cell::RefCell::new("Moves the reader off the lock.\n".to_owned());
        let gh = |arguments: &[&str]| -> Result<String, GhFailure> {
            match arguments {
                ["pr", "view", "12", "--json", "body"] => {
                    Ok(serde_json::json!({ "body": *body.borrow() }).to_string())
                }
                ["pr", "edit", "12", "--body", next] => {
                    *body.borrow_mut() = (*next).to_owned();
                    Ok("https://github.com/acme/app/pull/12".to_owned())
                }
                other => panic!("unexpected gh call {other:?}"),
            }
        };
        assert_eq!(write_closing_line_with(gh, 12, 7), Ok(true));
        assert_eq!(
            *body.borrow(),
            "Moves the reader off the lock.\n\nCloses #7"
        );
        // The retry finds the line and writes nothing (D-47, B14).
        assert_eq!(write_closing_line_with(gh, 12, 7), Ok(false));
        assert_eq!(
            *body.borrow(),
            "Moves the reader off the lock.\n\nCloses #7"
        );
    }

    #[test]
    fn a_body_closes_an_issue_only_by_a_closing_keyword_and_its_number() {
        assert!(closes_issue("Fixes #7.", 7));
        assert!(closes_issue("resolves: acme/app#7", 7));
        assert!(closes_issue(
            "closed https://github.com/acme/app/issues/7",
            7
        ));
        assert!(!closes_issue("Closes #70", 7));
        assert!(!closes_issue("See #7", 7));
        assert!(!closes_issue("Closes a/b/c#7", 7));
        assert_eq!(with_closing_line("  \n", 3), "Closes #3");
    }

    #[test]
    fn feedback_names_the_failed_checks_and_the_change_requests_still_standing() {
        let output = r#"{
            "body": "Reads the remote primary.",
            "statusCheckRollup": [
                {"__typename":"CheckRun","name":"verify","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/acme/app/actions/runs/1"},
                {"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"SUCCESS"},
                {"__typename":"StatusContext","context":"ci/legacy","state":"ERROR","targetUrl":"javascript:alert(1)"},
                {"__typename":"CheckRun","status":"COMPLETED","conclusion":"FAILURE"}
            ],
            "reviews": [
                {"author":{"login":"ana"},"state":"CHANGES_REQUESTED","body":"old ask"},
                {"author":{"login":"ana"},"state":"COMMENTED","body":"note"},
                {"author":{"login":"ana"},"state":"CHANGES_REQUESTED","body":" Split the reader. "},
                {"author":{"login":"bo"},"state":"CHANGES_REQUESTED","body":"rename"},
                {"author":{"login":"bo"},"state":"APPROVED","body":""}
            ]
        }"#;
        let feedback = parse_pr_feedback(output).unwrap();
        assert_eq!(feedback.body, "Reads the remote primary.");
        assert_eq!(
            feedback.failed_checks,
            vec![
                crate::model::PrFailedCheck {
                    name: Some("verify".into()),
                    url: Some("https://github.com/acme/app/actions/runs/1".into()),
                },
                crate::model::PrFailedCheck {
                    name: Some("ci/legacy".into()),
                    url: None,
                },
                // The page words a check GitHub gives no name.
                crate::model::PrFailedCheck {
                    name: None,
                    url: None,
                },
            ]
        );
        assert_eq!(
            feedback.change_requests,
            vec![crate::model::PrChangeRequest {
                author: Some("ana".into()),
                body: "Split the reader.".into(),
            }]
        );
        assert!(parse_pr_feedback("{}").is_err());
    }

    #[test]
    fn ci_rollup_never_reports_absent_pending_or_failed_checks_as_passing() {
        let decode = |json: &str| serde_json::from_str::<Vec<GhCheck>>(json).unwrap();
        assert_eq!(rollup_checks(None), PullRequestChecks::Unknown);
        assert_eq!(rollup_checks(Some(&[])), PullRequestChecks::None);
        assert_eq!(
            rollup_checks(Some(&decode(
                r#"[{"__typename":"CheckRun","status":"COMPLETED","conclusion":"SUCCESS"},{"__typename":"StatusContext","state":"SUCCESS"}]"#
            ))),
            PullRequestChecks::Passing
        );
        assert_eq!(
            rollup_checks(Some(&decode(
                r#"[{"__typename":"CheckRun","status":"QUEUED","conclusion":null}]"#
            ))),
            PullRequestChecks::Pending
        );
        assert_eq!(
            rollup_checks(Some(&decode(
                r#"[{"__typename":"CheckRun","status":"IN_PROGRESS"},{"__typename":"StatusContext","state":"ERROR"}]"#
            ))),
            PullRequestChecks::Failed
        );
        assert_eq!(
            rollup_checks(Some(&decode(
                r#"[{"__typename":"CheckRun","status":"COMPLETED","conclusion":"CANCELLED"}]"#
            ))),
            PullRequestChecks::Failed
        );
        assert_eq!(
            rollup_checks(Some(&decode(r#"[{"__typename":"FutureCheck"}]"#))),
            PullRequestChecks::Unknown
        );
    }

    #[test]
    fn a_listed_pull_request_carries_the_reference_githubs_unit_made_from_its_address() {
        let parsed = |url: &str| {
            let listed = listed(7, "b", "OPEN", None, false, "2026-09-01T10:00:00Z")
                .replace("https://example.invalid/7", url);
            parse_pull_requests(&format!("[{listed}]"))
                .unwrap()
                .remove(0)
                .reference
        };
        let reference = parsed("https://ghe.example.com:8443/Acme/App/pull/7").unwrap();
        assert_eq!(
            (
                reference.repository.authority.as_str(),
                reference.repository.path.as_str(),
                reference.number,
                reference.label.as_str(),
                reference.checks_url.as_str(),
            ),
            (
                "ghe.example.com:8443",
                "Acme/App",
                7,
                "#7",
                "https://ghe.example.com:8443/Acme/App/pull/7/checks",
            )
        );
        assert_eq!(parsed("https://example.invalid/7"), None);
    }

    fn listed(
        number: u32,
        branch: &str,
        state: &str,
        review: Option<&str>,
        draft: bool,
        updated: &str,
    ) -> String {
        format!(
            r#"{{"title":"Fixture PR","statusCheckRollup":[],"number":{number},"headRefName":"{branch}","baseRefName":"main","state":"{state}","reviewDecision":{review},"isDraft":{draft},"url":"https://example.invalid/{number}","mergedAt":null,"updatedAt":"{updated}"}}"#,
            review = review
                .map(|value| format!("\"{value}\""))
                .unwrap_or_else(|| "null".to_owned())
        )
    }

    #[test]
    fn every_state_and_review_combination_maps_to_its_badge() {
        assert_eq!(badge("MERGED", false, None), PullRequestBadge::Merged);
        assert_eq!(badge("CLOSED", false, None), PullRequestBadge::Closed);
        assert_eq!(badge("OPEN", false, None), PullRequestBadge::Open);
        for decision in [
            ReviewDecision::ReviewRequired,
            ReviewDecision::ChangesRequested,
            ReviewDecision::Approved,
        ] {
            assert_eq!(
                badge("OPEN", false, Some(decision)),
                PullRequestBadge::Review,
                "an open reviewed pull request is a review badge"
            );
            // A draft is not asking for review, whatever GitHub recorded.
            assert_eq!(badge("OPEN", true, Some(decision)), PullRequestBadge::Open);
        }
        // A merged pull request stays merged even if a review is recorded.
        assert_eq!(
            badge("MERGED", false, Some(ReviewDecision::Approved)),
            PullRequestBadge::Merged
        );
    }

    #[test]
    fn the_three_review_decisions_are_kept_apart_and_anything_else_is_none() {
        assert_eq!(
            review_decision(Some("REVIEW_REQUIRED")),
            Some(ReviewDecision::ReviewRequired)
        );
        assert_eq!(
            review_decision(Some("CHANGES_REQUESTED")),
            Some(ReviewDecision::ChangesRequested)
        );
        assert_eq!(
            review_decision(Some("APPROVED")),
            Some(ReviewDecision::Approved)
        );
        assert_eq!(review_decision(Some("")), None);
        assert_eq!(review_decision(None), None);
    }

    fn candidate(
        number: u32,
        branch: &str,
        badge: PullRequestBadge,
        head: Option<&str>,
        updated: u64,
    ) -> PullRequestSnapshot {
        let mut pull_request = parse_pull_requests(&format!(
            "[{}]",
            listed(number, branch, "OPEN", None, false, "2026-09-01T10:00:00Z")
        ))
        .expect("gh output parses")
        .remove(0);
        pull_request.badge = badge;
        pull_request.head_oid = head.map(str::to_owned);
        pull_request.updated_at_unix_ms = Some(updated);
        pull_request
    }

    fn picked(
        pull_requests: &[PullRequestSnapshot],
        branch: &str,
        head: Option<&str>,
    ) -> Option<u32> {
        pull_request_for_checkout(pull_requests, Some(branch), head)
            .map(|pull_request| pull_request.number)
    }

    #[test]
    fn a_listed_pull_request_keeps_its_head_commit_and_whether_it_came_from_a_fork() {
        let output = r#"[{"title":"t","number":7,"headRefName":"feature","headRefOid":"abc123","isCrossRepository":true,"baseRefName":"main","state":"OPEN","reviewDecision":"","isDraft":false,"url":"https://example.invalid/7","mergedAt":null,"updatedAt":"2026-09-01T10:00:00Z"},{"title":"t","number":8,"headRefName":"other","baseRefName":"main","state":"OPEN","reviewDecision":"","isDraft":false,"url":"https://example.invalid/8","mergedAt":null,"updatedAt":"2026-09-01T10:00:00Z"}]"#;
        let listed = parse_pull_requests(output).expect("gh output parses");
        assert_eq!(listed[0].head_oid.as_deref(), Some("abc123"));
        assert!(listed[0].cross_repository);
        assert_eq!(listed[1].head_oid, None);
        assert!(!listed[1].cross_repository);
    }

    #[test]
    fn every_pull_request_of_a_branch_is_kept_for_the_checkout_to_choose_from() {
        let output = format!(
            "[{},{}]",
            listed(9, "feature", "MERGED", None, false, "2026-09-03T10:00:00Z"),
            listed(4, "feature", "OPEN", None, false, "2026-09-01T10:00:00Z"),
        );
        let listed = parse_pull_requests(&output).expect("gh output parses");
        assert_eq!(
            listed.iter().map(|pr| pr.number).collect::<Vec<_>>(),
            vec![9, 4]
        );
    }

    #[test]
    fn an_open_pull_request_beats_a_merged_one_beats_a_closed_one_for_the_same_checkout() {
        let pull_requests = [
            candidate(1, "feature", PullRequestBadge::Closed, Some("head"), 90),
            candidate(2, "feature", PullRequestBadge::Merged, Some("head"), 80),
            candidate(3, "feature", PullRequestBadge::Open, Some("head"), 10),
        ];
        assert_eq!(picked(&pull_requests, "feature", Some("head")), Some(3));
        assert_eq!(
            picked(&pull_requests[..2], "feature", Some("head")),
            Some(2)
        );
        assert_eq!(
            picked(&pull_requests[..1], "feature", Some("head")),
            Some(1)
        );
    }

    #[test]
    fn among_equals_the_most_recently_updated_wins() {
        let pull_requests = [
            candidate(1, "feature", PullRequestBadge::Merged, Some("head"), 10),
            candidate(2, "feature", PullRequestBadge::Merged, Some("head"), 20),
            candidate(3, "feature", PullRequestBadge::Merged, Some("head"), 20),
        ];
        assert_eq!(picked(&pull_requests, "feature", Some("head")), Some(3));
        assert_eq!(
            picked(&pull_requests[..2], "feature", Some("head")),
            Some(2)
        );
    }

    #[test]
    fn an_old_merged_pull_request_does_not_follow_a_branch_name_used_again() {
        let pull_requests = [candidate(
            1,
            "feature",
            PullRequestBadge::Merged,
            Some("old-work"),
            10,
        )];
        assert_eq!(picked(&pull_requests, "feature", Some("new-work")), None);
        assert_eq!(picked(&pull_requests, "feature", Some("old-work")), Some(1));
    }

    #[test]
    fn a_settled_pull_request_needs_a_known_commit_on_both_sides() {
        let closed = candidate(1, "feature", PullRequestBadge::Closed, Some("head"), 10);
        let unread = candidate(2, "feature", PullRequestBadge::Merged, None, 10);
        assert_eq!(picked(std::slice::from_ref(&closed), "feature", None), None);
        assert_eq!(
            picked(std::slice::from_ref(&unread), "feature", Some("head")),
            None
        );
        assert_eq!(
            picked(std::slice::from_ref(&closed), "feature", Some("head")),
            Some(1)
        );
    }

    #[test]
    fn a_settled_pull_request_names_its_branch_as_well_as_its_commit() {
        // A fast-forward merge leaves main on the pull request's head commit;
        // a new branch cut from main there is not that pull request's work.
        let merged = [candidate(
            1,
            "old-feature",
            PullRequestBadge::Merged,
            Some("head"),
            10,
        )];
        assert_eq!(picked(&merged, "new-feature", Some("head")), None);
        assert_eq!(pull_request_for_checkout(&merged, None, Some("head")), None);
    }

    #[test]
    fn an_open_pull_request_belongs_by_branch_whatever_the_checkout_commit_is() {
        let pull_requests = [candidate(
            1,
            "feature",
            PullRequestBadge::Open,
            Some("pushed"),
            10,
        )];
        assert_eq!(
            picked(&pull_requests, "feature", Some("unpushed-commit")),
            Some(1)
        );
        assert_eq!(picked(&pull_requests, "feature", None), Some(1));
        assert_eq!(picked(&pull_requests, "other", Some("pushed")), None);
    }

    #[test]
    fn an_open_pull_request_from_a_fork_never_belongs_to_a_branch_of_the_same_name() {
        let mut from_fork = candidate(1, "main", PullRequestBadge::Open, Some("head"), 10);
        from_fork.cross_repository = true;
        assert_eq!(
            picked(std::slice::from_ref(&from_fork), "main", Some("head")),
            None
        );
        from_fork.cross_repository = false;
        assert_eq!(
            picked(std::slice::from_ref(&from_fork), "main", Some("head")),
            Some(1)
        );
    }

    #[test]
    fn a_settled_pull_request_from_a_fork_never_belongs_either() {
        // A fork's `main` merged by fast-forward leaves local main on its head.
        let mut from_fork = candidate(1, "main", PullRequestBadge::Merged, Some("head"), 10);
        from_fork.cross_repository = true;
        assert_eq!(
            picked(std::slice::from_ref(&from_fork), "main", Some("head")),
            None
        );
    }

    #[test]
    fn a_list_shows_the_newer_closed_pull_request_over_an_older_merged_one() {
        let pull_requests = [
            candidate(1, "alpha", PullRequestBadge::Merged, Some("a"), 10),
            candidate(2, "alpha", PullRequestBadge::Closed, Some("b"), 20),
        ];
        let numbers: Vec<u32> = preferred_per_branch(&pull_requests)
            .into_iter()
            .map(|pull_request| pull_request.number)
            .collect();
        assert_eq!(numbers, vec![2]);
    }

    #[test]
    fn each_branch_lists_its_preferred_pull_request_once() {
        let pull_requests = [
            candidate(1, "alpha", PullRequestBadge::Merged, Some("a"), 10),
            candidate(2, "alpha", PullRequestBadge::Open, Some("b"), 5),
            candidate(3, "beta", PullRequestBadge::Merged, Some("c"), 20),
        ];
        let numbers: Vec<u32> = preferred_per_branch(&pull_requests)
            .into_iter()
            .map(|pull_request| pull_request.number)
            .collect();
        assert_eq!(numbers, vec![2, 3]);
    }

    /// A response Hide cannot read is a stated failure, never an empty list
    /// that would present every branch as having no pull request.
    #[test]
    fn unreadable_output_is_a_reason_rather_than_no_pull_requests() {
        let failure = parse_pull_requests("{\"unexpected\":true}").expect_err("malformed");
        assert!(failure.contains("could not read"), "{failure}");
    }

    #[test]
    fn an_empty_list_is_a_real_answer() {
        assert_eq!(parse_pull_requests("[]").expect("empty list"), Vec::new());
    }

    /// A `gh` that answers the two lists from fixtures and records what it
    /// was asked, so the read can be judged by what it returns and asks for.
    struct TwoLists {
        every: Result<String, GhFailure>,
        open: Result<String, GhFailure>,
        /// The check suites every commit the runs query names carries.
        runs: String,
        asked: Mutex<Vec<Vec<String>>>,
    }

    impl TwoLists {
        fn new(every: &str, open: &str) -> Self {
            Self {
                every: Ok(every.to_owned()),
                open: Ok(open.to_owned()),
                runs: String::new(),
                asked: Mutex::default(),
            }
        }

        /// The same lists, with the open head's workflow runs as `suites`.
        fn with_runs(every: &str, open: &str, suites: &str) -> Self {
            Self {
                runs: suites.to_owned(),
                ..Self::new(every, open)
            }
        }

        fn run(&self, arguments: &[&str]) -> Result<String, GhFailure> {
            self.asked.lock().unwrap().push(
                arguments
                    .iter()
                    .map(|argument| (*argument).to_owned())
                    .collect(),
            );
            if arguments[..2] == ["api", "graphql"] {
                let commits = arguments[3].matches("object(oid:").count();
                let suites = self.runs.matches("\"status\"").count();
                let answer: Vec<String> = (0..commits)
                    .map(|index| {
                        format!(
                            r#""c{index}":{{"checkSuites":{{"totalCount":{suites},"nodes":[{}]}}}}"#,
                            self.runs
                        )
                    })
                    .collect();
                return Ok(format!(
                    r#"{{"data":{{"repository":{{{}}}}}}}"#,
                    answer.join(",")
                ));
            }
            let state = arguments[arguments.iter().position(|a| *a == "--state").unwrap() + 1];
            match state {
                "all" => self.every.clone(),
                "open" => self.open.clone(),
                other => panic!("unexpected state {other}"),
            }
        }

        /// The pull requests as a project's read takes them: the two lists,
        /// then the runs on the open heads.
        fn read(&self, known: &KnownChecks) -> Result<Vec<PullRequestSnapshot>, GhFailure> {
            let run = |arguments: &[&str]| self.run(arguments);
            let mut listed = list_pull_requests(&run, known)?;
            judge_head_runs(&run, Ok("acme/app"), &mut listed);
            Ok(listed.pull_requests)
        }
    }

    fn listed_at(number: u32, branch: &str, state: &str, head: &str) -> String {
        format!(
            r#"{{"title":"t","number":{number},"headRefName":"{branch}","headRefOid":"{head}","isCrossRepository":false,"baseRefName":"main","state":"{state}","reviewDecision":"","isDraft":false,"url":"https://example.invalid/{number}","mergedAt":null,"updatedAt":"2026-09-01T10:00:00Z"}}"#
        )
    }

    fn rollup(number: u32, conclusion: &str) -> String {
        format!(
            r#"{{"number":{number},"statusCheckRollup":[{{"__typename":"CheckRun","status":"COMPLETED","conclusion":"{conclusion}"}}]}}"#
        )
    }

    fn checks_of(pull_requests: &[PullRequestSnapshot], number: u32) -> PullRequestChecks {
        pull_requests
            .iter()
            .find(|pull_request| pull_request.number == number)
            .expect("pull request listed")
            .checks
    }

    #[test]
    fn open_pull_requests_take_their_checks_from_the_open_list_and_settled_ones_read_unknown() {
        let gh = TwoLists::new(
            &format!(
                "[{},{},{}]",
                listed_at(1, "a", "OPEN", &head('1')),
                listed_at(2, "b", "MERGED", "h2"),
                listed_at(3, "c", "CLOSED", "h3"),
            ),
            &format!("[{}]", rollup(1, "FAILURE")),
        );
        let read = gh.read(&KnownChecks::new()).expect("both lists answer");
        assert_eq!(checks_of(&read, 1), PullRequestChecks::Failed);
        assert_eq!(checks_of(&read, 2), PullRequestChecks::Unknown);
        assert_eq!(checks_of(&read, 3), PullRequestChecks::Unknown);
    }

    /// A job row of the open list's rollup, of GitHub Actions' `workflow`.
    fn job(workflow: &str, name: &str, status: &str, conclusion: &str) -> String {
        format!(
            r#"{{"__typename":"CheckRun","workflowName":"{workflow}","name":"{name}","status":"{status}","conclusion":{conclusion}}}"#
        )
    }

    /// A job row of the open list's rollup, of run `run` of `workflow`, with
    /// the address GitHub gives a job.
    fn run_job(workflow: &str, run: u64, name: &str, status: &str, conclusion: &str) -> String {
        format!(
            r#"{{"__typename":"CheckRun","workflowName":"{workflow}","name":"{name}","status":"{status}","conclusion":{conclusion},"detailsUrl":"https://github.com/acme/app/actions/runs/{run}/job/{run}0"}}"#
        )
    }

    /// One workflow run on the head, as its check suite says.
    fn suite(workflow: u64, event: &str, status: &str, conclusion: &str, updated: &str) -> String {
        run_suite(
            workflow,
            workflow * 1000,
            event,
            status,
            conclusion,
            updated,
        )
    }

    /// The same, for run `run`.
    fn run_suite(
        workflow: u64,
        run: u64,
        event: &str,
        status: &str,
        conclusion: &str,
        updated: &str,
    ) -> String {
        format!(
            r#"{{"status":"{status}","conclusion":{conclusion},"updatedAt":"{updated}","workflowRun":{{"databaseId":{run},"event":"{event}","workflow":{{"databaseId":{workflow}}}}}}}"#
        )
    }

    const DESIGN: u64 = 11;
    const VERIFY: u64 = 22;

    /// Reads one open pull request at `head('a')` whose rollup lists `jobs`
    /// and whose head carries the workflow runs `suites`.
    fn open_checks(jobs: &[String], suites: &[String]) -> PullRequestChecks {
        open_pull(jobs, suites).checks
    }

    fn open_pull(jobs: &[String], suites: &[String]) -> PullRequestSnapshot {
        let gh = TwoLists::with_runs(
            &format!("[{}]", listed_at(7, "feature", "OPEN", &head('a'))),
            &format!(
                r#"[{{"number":7,"statusCheckRollup":[{}]}}]"#,
                jobs.join(",")
            ),
            &suites.join(","),
        );
        gh.read(&KnownChecks::new())
            .expect("both lists answer")
            .into_iter()
            .find(|pull_request| pull_request.number == 7)
            .expect("pull request listed")
    }

    fn failed_names(pull_request: &PullRequestSnapshot) -> Vec<&str> {
        pull_request
            .work
            .failed_checks
            .iter()
            .filter_map(|check| check.name.as_deref())
            .collect()
    }

    /// with-hide/hide #2077's card at its merge: the cancelled run's jobs,
    /// its closing `verify` failed among them, are not counted beside the
    /// run that passed, so the card says what the mark says.
    #[test]
    fn the_card_counts_only_the_jobs_of_the_run_that_decides() {
        let design = run_job(
            "Design contract",
            1,
            "static-design",
            "COMPLETED",
            r#""SUCCESS""#,
        );
        let design_run = run_suite(
            DESIGN,
            1,
            "pull_request",
            "COMPLETED",
            r#""SUCCESS""#,
            "2026-11-04T15:14:14Z",
        );
        let cancelled = [
            run_job("verify", 100, "desktop e2e", "COMPLETED", r#""CANCELLED""#),
            run_job("verify", 100, "verify", "COMPLETED", r#""FAILURE""#),
        ];
        let cancelled_run = run_suite(
            VERIFY,
            100,
            "pull_request",
            "COMPLETED",
            r#""CANCELLED""#,
            "2026-11-04T16:41:23Z",
        );
        // A job whose address names no run is not shown to be the deciding
        // run's, so it is not counted either.
        let unplaced = job("verify", "verify", "COMPLETED", r#""FAILURE""#);
        let passed = open_pull(
            &[
                design.clone(),
                cancelled[0].clone(),
                cancelled[1].clone(),
                unplaced,
                run_job("verify", 200, "desktop e2e", "COMPLETED", r#""SUCCESS""#),
                run_job("verify", 200, "verify", "COMPLETED", r#""SUCCESS""#),
            ],
            &[
                design_run.clone(),
                cancelled_run.clone(),
                run_suite(
                    VERIFY,
                    200,
                    "pull_request",
                    "COMPLETED",
                    r#""SUCCESS""#,
                    "2026-11-04T18:31:38Z",
                ),
            ],
        );
        assert_eq!(passed.checks, PullRequestChecks::Passing);
        assert_eq!(
            passed.work.check_counts,
            Some(crate::model::PrCheckCounts {
                total: 3,
                passed: 3,
                ..Default::default()
            })
        );
        assert!(failed_names(&passed).is_empty());

        // While the replacement runs, its jobs are what the card counts.
        let running = open_pull(
            &[
                design.clone(),
                cancelled[0].clone(),
                cancelled[1].clone(),
                run_job("verify", 300, "desktop e2e", "IN_PROGRESS", "null"),
            ],
            &[
                design_run.clone(),
                cancelled_run.clone(),
                run_suite(
                    VERIFY,
                    300,
                    "pull_request",
                    "IN_PROGRESS",
                    "null",
                    "2026-11-04T16:42:00Z",
                ),
            ],
        );
        assert_eq!(running.checks, PullRequestChecks::Pending);
        assert_eq!(
            running.work.check_counts,
            Some(crate::model::PrCheckCounts {
                total: 2,
                passed: 1,
                running: 1,
                ..Default::default()
            })
        );
        assert!(failed_names(&running).is_empty());
        assert_eq!(running.work.running_checks, 1);

        // With no replacement, the cancelled run is what failed.
        let alone = open_pull(
            &[design, cancelled[0].clone(), cancelled[1].clone()],
            &[design_run, cancelled_run],
        );
        assert_eq!(alone.checks, PullRequestChecks::Failed);
        assert_eq!(failed_names(&alone), ["desktop e2e", "verify"]);
    }

    /// with-hide/hide #2077 at its merge: the first verify run was cancelled,
    /// its jobs and its closing `verify` job still listed beside the second
    /// run's, which passed on the same head.
    #[test]
    fn a_cancelled_run_does_not_fail_the_checks_when_a_later_run_on_the_head_passed() {
        let checks = open_checks(
            &[
                job(
                    "Design contract",
                    "static-design",
                    "COMPLETED",
                    r#""SUCCESS""#,
                ),
                job(
                    "verify",
                    "desktop e2e macos 1/2",
                    "COMPLETED",
                    r#""CANCELLED""#,
                ),
                job("verify", "verify", "COMPLETED", r#""FAILURE""#),
                job(
                    "verify",
                    "desktop e2e macos 1/2",
                    "COMPLETED",
                    r#""SUCCESS""#,
                ),
                job("verify", "verify", "COMPLETED", r#""SUCCESS""#),
            ],
            &[
                suite(
                    DESIGN,
                    "pull_request",
                    "COMPLETED",
                    r#""SUCCESS""#,
                    "2026-11-04T15:14:14Z",
                ),
                suite(
                    VERIFY,
                    "pull_request",
                    "COMPLETED",
                    r#""CANCELLED""#,
                    "2026-11-04T16:41:23Z",
                ),
                suite(
                    VERIFY,
                    "pull_request",
                    "COMPLETED",
                    r#""SUCCESS""#,
                    "2026-11-04T18:31:38Z",
                ),
            ],
        );
        assert_eq!(checks, PullRequestChecks::Passing);
    }

    #[test]
    fn a_cancelled_run_leaves_the_checks_pending_while_its_replacement_has_not_finished() {
        let cancelled = [
            job(
                "Design contract",
                "static-design",
                "COMPLETED",
                r#""SUCCESS""#,
            ),
            job("verify", "rust workspace", "COMPLETED", r#""CANCELLED""#),
            job("verify", "verify", "COMPLETED", r#""FAILURE""#),
        ];
        let before = [
            suite(
                DESIGN,
                "pull_request",
                "COMPLETED",
                r#""SUCCESS""#,
                "2026-11-04T21:16:00Z",
            ),
            suite(
                VERIFY,
                "pull_request",
                "COMPLETED",
                r#""CANCELLED""#,
                "2026-11-04T21:43:17Z",
            ),
        ];
        // Queued before its jobs exist: the rollup does not list it yet.
        let queued = suite(
            VERIFY,
            "pull_request",
            "QUEUED",
            "null",
            "2026-11-04T21:43:18Z",
        );
        assert_eq!(
            open_checks(&cancelled, &[before[0].clone(), before[1].clone(), queued]),
            PullRequestChecks::Pending
        );
        let mut running = cancelled.to_vec();
        running.push(job("verify", "rust workspace", "IN_PROGRESS", "null"));
        let started = suite(
            VERIFY,
            "pull_request",
            "IN_PROGRESS",
            "null",
            "2026-11-04T21:45:02Z",
        );
        assert_eq!(
            open_checks(&running, &[before[0].clone(), before[1].clone(), started]),
            PullRequestChecks::Pending
        );
    }

    /// The failure is the cancelled run's alone, which a mission's CI
    /// letter tells apart.
    #[test]
    fn a_cancelled_run_with_no_replacement_fails_the_checks() {
        let pull = open_pull(
            &[
                job(
                    "Design contract",
                    "static-design",
                    "COMPLETED",
                    r#""SUCCESS""#,
                ),
                job("verify", "rust workspace", "COMPLETED", r#""CANCELLED""#),
                job("verify", "verify", "COMPLETED", r#""FAILURE""#),
            ],
            &[
                suite(
                    DESIGN,
                    "pull_request",
                    "COMPLETED",
                    r#""SUCCESS""#,
                    "2026-11-04T21:16:00Z",
                ),
                suite(
                    VERIFY,
                    "pull_request",
                    "COMPLETED",
                    r#""CANCELLED""#,
                    "2026-11-04T21:43:17Z",
                ),
            ],
        );
        assert_eq!(
            (pull.checks, pull.work.checks_cancelled),
            (PullRequestChecks::Failed, true)
        );
    }

    /// A failure ranks first, so a workflow still running beside a failed
    /// one shows only on `checks_running`, which a mission's CI letter
    /// waits on; once it ends, both failures are named.
    #[test]
    fn a_failure_beside_a_workflow_still_running_is_not_the_end() {
        let design = run_job(
            "Design contract",
            1,
            "static-design",
            "COMPLETED",
            r#""FAILURE""#,
        );
        let design_run = run_suite(
            DESIGN,
            1,
            "pull_request",
            "COMPLETED",
            r#""FAILURE""#,
            "2026-11-05T08:31:00Z",
        );
        let running = open_pull(
            &[
                design.clone(),
                run_job("verify", 2, "rust workspace", "IN_PROGRESS", "null"),
            ],
            &[
                design_run.clone(),
                run_suite(
                    VERIFY,
                    2,
                    "pull_request",
                    "IN_PROGRESS",
                    "null",
                    "2026-11-05T08:32:00Z",
                ),
            ],
        );
        assert_eq!(
            (running.checks, running.work.checks_running),
            (PullRequestChecks::Failed, true)
        );
        let ended = open_pull(
            &[
                design,
                run_job("verify", 2, "rust workspace", "COMPLETED", r#""FAILURE""#),
            ],
            &[
                design_run,
                run_suite(
                    VERIFY,
                    2,
                    "pull_request",
                    "COMPLETED",
                    r#""FAILURE""#,
                    "2026-11-05T09:10:00Z",
                ),
            ],
        );
        assert_eq!(
            (ended.checks, ended.work.checks_running),
            (PullRequestChecks::Failed, false)
        );
        assert_eq!(failed_names(&ended), ["static-design", "rust workspace"]);
    }

    /// with-hide/hide#2080 review: without the runs nothing says a run is
    /// not queued on a head, so no open pull request reads passing or as
    /// having no checks, which would take a mission's ci line away.
    #[test]
    fn unread_runs_leave_every_open_pull_request_unknown() {
        let gh = TwoLists::new(
            &format!(
                "[{},{},{}]",
                listed_at(1, "a", "OPEN", &head('1')),
                listed_at(2, "b", "OPEN", &head('2')),
                listed_at(3, "c", "OPEN", &head('3'))
            ),
            &format!(
                r#"[{{"number":1,"statusCheckRollup":[{}]}},{},{{"number":3,"statusCheckRollup":[]}}]"#,
                job("verify", "verify", "COMPLETED", r#""SUCCESS""#),
                rollup(2, "SUCCESS")
            ),
        );
        let run = |arguments: &[&str]| {
            if arguments[1] == "graphql" {
                Err(GhFailure::network("offline".to_owned()))
            } else {
                gh.run(arguments)
            }
        };
        let mut listed = list_pull_requests(&run, &KnownChecks::new()).expect("both lists answer");
        judge_head_runs(&run, Ok("acme/app"), &mut listed);
        for number in 1..=3 {
            assert_eq!(
                checks_of(&listed.pull_requests, number),
                PullRequestChecks::Unknown,
                "pull request {number}"
            );
        }
    }

    /// with-hide/hide-private#394, PR #1910 at `e4789df09`: the first verify
    /// run was cancelled before it made a job and its replacement was queued,
    /// so the rollup held one finished check of another workflow.
    #[test]
    fn a_queued_run_with_no_jobs_yet_keeps_the_checks_pending() {
        let design = job(
            "Design contract",
            "static-design",
            "COMPLETED",
            r#""SUCCESS""#,
        );
        let design_run = suite(
            DESIGN,
            "pull_request",
            "COMPLETED",
            r#""SUCCESS""#,
            "2026-10-30T17:07:00Z",
        );
        let queued = suite(
            VERIFY,
            "pull_request",
            "QUEUED",
            "null",
            "2026-10-30T17:08:00Z",
        );
        assert_eq!(
            open_checks(
                std::slice::from_ref(&design),
                &[
                    design_run.clone(),
                    suite(
                        VERIFY,
                        "pull_request",
                        "COMPLETED",
                        r#""CANCELLED""#,
                        "2026-10-30T17:07:30Z"
                    ),
                    queued.clone(),
                ],
            ),
            PullRequestChecks::Pending
        );
        assert_eq!(
            open_checks(std::slice::from_ref(&design), &[design_run, queued]),
            PullRequestChecks::Pending,
            "only some of the head's runs have made jobs"
        );
    }

    #[test]
    fn a_settled_pull_request_keeps_the_checks_read_for_its_number_and_head_commit() {
        let gh = TwoLists::new(
            &format!(
                "[{},{}]",
                listed_at(2, "b", "MERGED", "h2"),
                listed_at(3, "c", "MERGED", "moved-on"),
            ),
            "[]",
        );
        let known: KnownChecks = [
            ((2, "h2".to_owned()), PullRequestChecks::Passing),
            ((3, "h3".to_owned()), PullRequestChecks::Failed),
        ]
        .into_iter()
        .collect();
        let read = gh.read(&known).expect("both lists answer");
        assert_eq!(checks_of(&read, 2), PullRequestChecks::Passing);
        assert_eq!(
            checks_of(&read, 3),
            PullRequestChecks::Unknown,
            "checks read at another head commit are not this commit's"
        );
    }

    fn settled_at(
        number: u32,
        head: &str,
        closed: &str,
        checks: PullRequestChecks,
    ) -> PullRequestSnapshot {
        let mut read = parse_pull_requests(&format!(
            r#"[{{"title":"t","number":{number},"headRefName":"b{number}","headRefOid":"{head}","isCrossRepository":false,"baseRefName":"main","state":"MERGED","reviewDecision":"","isDraft":false,"url":"https://example.invalid/{number}","mergedAt":"{closed}","closedAt":"{closed}","updatedAt":"{closed}"}}]"#
        ))
        .expect("a pull request");
        read[0].checks = checks;
        read.remove(0)
    }

    fn head(digit: char) -> String {
        std::iter::repeat_n(digit, 40).collect()
    }

    /// Answers a commit's check runs with `runs` and its status with `status`,
    /// and keeps every command asked.
    fn verdicts<'a>(
        runs: &'static str,
        status: &'static str,
        asked: &'a Mutex<Vec<String>>,
    ) -> impl Fn(&[&str]) -> Result<String, GhFailure> + Sync + 'a {
        verdicts_and_runs(runs, status, "", asked)
    }

    /// The same, with the commit's workflow runs as `suites`; the runs query
    /// is not counted among the reads asked.
    fn verdicts_and_runs<'a>(
        runs: &'static str,
        status: &'static str,
        suites: &'static str,
        asked: &'a Mutex<Vec<String>>,
    ) -> impl Fn(&[&str]) -> Result<String, GhFailure> + Sync + 'a {
        move |arguments: &[&str]| {
            if arguments[1] == "graphql" {
                return Ok(format!(
                    r#"{{"data":{{"repository":{{"c0":{{"checkSuites":{{"totalCount":{},"nodes":[{suites}]}}}}}}}}}}"#,
                    suites.matches("\"status\"").count()
                ));
            }
            let endpoint = arguments.last().expect("an endpoint").to_string();
            asked.lock().unwrap().push(endpoint.clone());
            if endpoint.ends_with("/status") {
                Ok(status.to_owned())
            } else {
                Ok(runs.to_owned())
            }
        }
    }

    fn at(value: &str) -> u64 {
        parse_rfc3339_ms(value).expect("a time")
    }

    #[test]
    fn a_rerun_that_passed_just_before_the_merge_is_read_after_it() {
        let asked = Mutex::default();
        let mut pulls = vec![
            settled_at(
                1840,
                &head('1'),
                "2026-10-29T17:27:55Z",
                PullRequestChecks::Pending,
            ),
            settled_at(
                1,
                &head('2'),
                "2026-10-29T17:00:00Z",
                PullRequestChecks::Failed,
            ),
            settled_at(
                2,
                &head('3'),
                "2026-10-29T17:27:00Z",
                PullRequestChecks::Passing,
            ),
        ];
        recheck_settled(
            &verdicts("passing", "none", &asked),
            "acme/app",
            &mut pulls,
            at("2026-10-29T17:28:30Z"),
        );
        assert_eq!(pulls[0].checks, PullRequestChecks::Passing);
        assert_eq!(
            pulls[1].checks,
            PullRequestChecks::Failed,
            "settled longer than the window ago"
        );
        assert_eq!(pulls[2].checks, PullRequestChecks::Passing);
        let mut asked = asked.into_inner().unwrap();
        asked.sort();
        assert_eq!(
            asked,
            [
                format!(
                    "repos/acme/app/commits/{}/check-runs?per_page=100",
                    head('1')
                ),
                format!("repos/acme/app/commits/{}/status", head('1')),
            ],
            "only the pull request settled inside the window with checks not passing is asked about"
        );
    }

    /// with-hide/hide #2077 merged while its line read failed: the recheck
    /// reads the cancelled run's jobs beside the replacement's that passed.
    #[test]
    fn a_settled_recheck_judges_actions_by_the_run_that_finished_last() {
        let asked = Mutex::default();
        let mut pulls = vec![settled_at(
            2077,
            &head('1'),
            "2026-11-04T18:32:44Z",
            PullRequestChecks::Failed,
        )];
        recheck_settled(
            &verdicts_and_runs(
                "none",
                "none",
                r#"{"status":"COMPLETED","conclusion":"CANCELLED","updatedAt":"2026-11-04T16:41:23Z","workflowRun":{"databaseId":100,"event":"pull_request","workflow":{"databaseId":22}}},{"status":"COMPLETED","conclusion":"SUCCESS","updatedAt":"2026-11-04T18:31:38Z","workflowRun":{"databaseId":200,"event":"pull_request","workflow":{"databaseId":22}}}"#,
                &asked,
            ),
            "acme/app",
            &mut pulls,
            at("2026-11-04T18:33:00Z"),
        );
        assert_eq!(pulls[0].checks, PullRequestChecks::Passing);
    }

    #[test]
    fn a_settled_recheck_that_says_nothing_keeps_the_remembered_checks() {
        let now = at("2026-10-29T17:28:30Z");
        let closed = "2026-10-29T17:27:55Z";
        let asked = Mutex::default();
        let mut pulls = vec![settled_at(1, &head('1'), closed, PullRequestChecks::Failed)];
        recheck_settled(
            &verdicts("none", "none", &asked),
            "acme/app",
            &mut pulls,
            now,
        );
        assert_eq!(pulls[0].checks, PullRequestChecks::Failed);
        let offline = |_: &[&str]| -> Result<String, GhFailure> {
            Err(GhFailure::network("offline".to_owned()))
        };
        recheck_settled(&offline, "acme/app", &mut pulls, now);
        assert_eq!(pulls[0].checks, PullRequestChecks::Failed);
    }

    #[test]
    fn a_read_rechecks_at_most_its_cap_of_settled_pull_requests_latest_first() {
        let asked = Mutex::default();
        let mut pulls: Vec<_> = (1..=SETTLED_RECHECK_LIMIT as u32 + 1)
            .map(|number| {
                let digit = char::from_digit(number, 10).expect("a digit");
                let closed = format!("2026-10-29T17:2{number}:00Z");
                settled_at(number, &head(digit), &closed, PullRequestChecks::Pending)
            })
            .collect();
        recheck_settled(
            &verdicts("failed", "none", &asked),
            "acme/app",
            &mut pulls,
            at("2026-10-29T17:30:00Z"),
        );
        assert_eq!(asked.lock().unwrap().len(), 2 * SETTLED_RECHECK_LIMIT);
        assert_eq!(
            pulls[0].checks,
            PullRequestChecks::Pending,
            "the oldest waits"
        );
        assert!(
            pulls[1..]
                .iter()
                .all(|pull| pull.checks == PullRequestChecks::Failed)
        );
    }

    #[test]
    fn an_open_pull_request_never_borrows_remembered_checks() {
        let gh = TwoLists::new(&format!("[{}]", listed_at(1, "a", "OPEN", "h1")), "[]");
        let known: KnownChecks = [((1, "h1".to_owned()), PullRequestChecks::Passing)]
            .into_iter()
            .collect();
        let read = gh.read(&known).expect("both lists answer");
        assert_eq!(checks_of(&read, 1), PullRequestChecks::Unknown);
    }

    #[test]
    fn what_was_read_is_kept_for_the_next_read_and_survives_a_failed_one() {
        let gh = TwoLists::new(
            &format!("[{}]", listed_at(1, "a", "OPEN", &head('1'))),
            &format!("[{}]", rollup(1, "SUCCESS")),
        );
        let read = gh.read(&KnownChecks::new()).expect("both lists answer");
        let answer = GithubProjectSnapshot {
            pull_requests: read,
            pull_requests_read: true,
            ..GithubProjectSnapshot::default()
        };
        let kept = carried_checks(&answer, KnownChecks::new());
        assert_eq!(kept.get(&(1, head('1'))), Some(&PullRequestChecks::Passing));
        let failed = GithubProjectSnapshot::default();
        assert_eq!(carried_checks(&failed, kept.clone()), kept);
    }

    #[test]
    fn the_two_lists_ask_for_what_each_is_for() {
        let gh = TwoLists::new("[]", "[]");
        gh.read(&KnownChecks::new()).expect("both lists answer");
        let asked = gh.asked.lock().unwrap();
        let fields = |state: &str| -> String {
            let call = asked
                .iter()
                .find(|call| call.iter().any(|argument| argument == state))
                .expect("the list was asked for");
            call[call.iter().position(|a| a == "--json").unwrap() + 1].clone()
        };
        assert_eq!(asked.len(), 2);
        assert!(
            !fields("all").contains("statusCheckRollup"),
            "settled pull requests' checks are not asked for"
        );
        assert!(
            fields("all").contains("headRefOid") && fields("all").contains("isCrossRepository")
        );
        assert_eq!(fields("open"), "number,statusCheckRollup");
    }

    #[test]
    fn either_list_failing_fails_the_read_instead_of_reading_as_no_pull_requests() {
        let mut gh = TwoLists::new("[]", "[]");
        gh.open = Err(GhFailure::network("open list down".to_owned()));
        let failure = gh.read(&KnownChecks::new()).expect_err("open list failed");
        assert_eq!(failure.reason, "open list down");

        let mut gh = TwoLists::new("[]", "[]");
        gh.every = Err(GhFailure::network("all list down".to_owned()));
        let failure = gh.read(&KnownChecks::new()).expect_err("all list failed");
        assert_eq!(failure.reason, "all list down");

        let gh = TwoLists::new("[]", "{\"unexpected\":true}");
        let failure = gh.read(&KnownChecks::new()).expect_err("unreadable checks");
        assert!(
            failure.reason.contains("could not read"),
            "{}",
            failure.reason
        );
    }

    /// The two reads have to overlap or the saving is gone: each waits for
    /// the other to have started, and a read that runs them one after the
    /// other gives up after the deadline instead of hanging.
    #[test]
    fn the_two_lists_are_asked_for_at_the_same_time() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let started = AtomicUsize::new(0);
        let run = |_: &[&str]| -> Result<String, GhFailure> {
            started.fetch_add(1, Ordering::SeqCst);
            let deadline = Instant::now() + Duration::from_secs(10);
            while started.load(Ordering::SeqCst) < 2 {
                if Instant::now() > deadline {
                    return Err(GhFailure::network(
                        "the other list was never asked".to_owned(),
                    ));
                }
                std::thread::yield_now();
            }
            Ok("[]".to_owned())
        };
        list_pull_requests(&run, &KnownChecks::new()).expect("both lists were in flight together");
    }

    #[test]
    fn merged_pull_request_proof_keeps_exact_head_and_base() {
        let proofs = parse_merged_pull_request_proofs(
            r#"[{"headRefOid":"branch-head","baseRefName":"main"},{"headRefOid":"other-head","baseRefName":"ci/platform-completion"}]"#,
        )
        .expect("merge proof parses");
        assert_eq!(
            proofs,
            vec![
                MergedHead {
                    head_oid: "branch-head".into(),
                    base_ref: "main".into(),
                },
                MergedHead {
                    head_oid: "other-head".into(),
                    base_ref: "ci/platform-completion".into(),
                },
            ]
        );
    }

    #[test]
    fn timestamps_convert_to_the_instant_the_card_counts_from() {
        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_ms("2026-09-03T04:15:00Z"),
            Some(1_788_408_900_000)
        );
        assert_eq!(parse_rfc3339_ms("not a timestamp"), None);
    }

    #[test]
    fn issue_dependencies_are_read_in_one_query_and_only_open_blockers_block() {
        let issue = |repository: &str, number| crate::issues::IssueSnapshot {
            reference: crate::issues::IssueReference {
                repository: repository.into(),
                number,
            },
            title: String::new(),
            url: String::new(),
            state: "OPEN".into(),
            project_status: None,
            updated_at_unix_ms: None,
            created_at_unix_ms: None,
            closed_at_unix_ms: None,
            blocked_by: Vec::new(),
            sub_issues: Default::default(),
            labels: Vec::new(),
            author: None,
            assignees: Vec::new(),
        };
        let query = dependency_query(&[
            issue("acme/app", 171),
            issue("acme/app", 172),
            issue("acme/other", 9),
        ])
        .unwrap();
        assert!(query.starts_with("query HideIssueDependencies {"));
        assert_eq!(query.matches(":repository(").count(), 2);
        assert!(query.contains("i171:issue(number:171)") && query.contains("i9:issue(number:9)"));
        assert!(query.contains("blockedBy(first:20)"));
        assert!(query.contains("subIssuesSummary{total completed} subIssues(first:100)"));
        assert!(hide_node_link::gh::allowed(&[
            "api",
            "graphql",
            "-f",
            &format!("query={query}")
        ]));

        let answer = serde_json::json!({"data": {
            "r0": {"nameWithOwner": "acme/app",
                "i171": {"number": 171, "blockedBy": {"nodes": [
                    {"number": 170, "state": "OPEN", "repository": {"nameWithOwner": "acme/app"}},
                    {"number": 160, "state": "CLOSED", "repository": {"nameWithOwner": "acme/app"}},
                ]}, "subIssuesSummary": {"total": 3, "completed": 1},
                "subIssues": {"nodes": [
                    {"number": 173, "title": "Done piece", "state": "CLOSED", "repository": {"nameWithOwner": "acme/app"}},
                    {"number": 174, "title": "Open piece", "state": "OPEN", "repository": {"nameWithOwner": "acme/app"}},
                    {"number": 5, "title": "Other repository", "state": "OPEN", "repository": {"nameWithOwner": "acme/other"}},
                ]}},
                "i172": {"number": 172, "blockedBy": {"nodes": [
                    {"number": 3, "state": "OPEN", "repository": {"nameWithOwner": "acme/other"}},
                ]}, "subIssuesSummary": {"total": 0, "completed": 0}, "subIssues": {"nodes": []}}},
            "r1": {"nameWithOwner": "acme/other", "i9": null},
        }});
        let dependencies = parse_dependencies(&answer.to_string()).unwrap();
        let reference = |value: &str| crate::issues::IssueReference::parse(value, None).unwrap();
        assert_eq!(
            dependencies[&reference("acme/app#171")].blocked_by,
            vec![reference("acme/app#170")]
        );
        assert_eq!(
            dependencies[&reference("acme/app#172")].blocked_by,
            vec![reference("acme/other#3")]
        );
        let sub_issues = &dependencies[&reference("acme/app#171")].sub_issues;
        assert_eq!((sub_issues.total, sub_issues.completed), (3, 1));
        assert_eq!(
            sub_issues
                .listed
                .iter()
                .map(|sub| (sub.reference.token(), sub.title.as_str(), sub.open))
                .collect::<Vec<_>>(),
            vec![
                ("acme/app#173".to_owned(), "Done piece", false),
                ("acme/app#174".to_owned(), "Open piece", true),
                ("acme/other#5".to_owned(), "Other repository", true),
            ]
        );
        assert_eq!(dependencies[&reference("acme/app#172")].sub_issues.total, 0);
        assert_eq!(
            dependencies.len(),
            2,
            "an issue GitHub could not return has no entry"
        );
    }

    #[test]
    fn an_issue_dependency_error_is_a_failure_not_an_empty_answer() {
        let errors =
            serde_json::json!({"errors": [{"message": "Field 'blockedBy' doesn't exist"}]});
        assert!(parse_dependencies(&errors.to_string()).is_err());
        assert!(parse_dependencies("not json").is_err());
        let no_counts = serde_json::json!({"data": {"r0": {"nameWithOwner": "acme/app",
            "i1": {"number": 1, "blockedBy": {"nodes": []}}}}});
        assert!(
            parse_dependencies(&no_counts.to_string()).is_err(),
            "an issue without sub-issue counts is a failure, not zero sub-issues"
        );
    }

    /// What `gh search prs` and `gh search issues` printed against cli/cli
    /// with `--json isDraft,number,repository,state,title,url` (gh 2.76), plus
    /// a hit from another repository, which a `repo:` qualifier in the query
    /// brings in.
    const SEARCH_PRS_OUTPUT: &str = r#"[{"isDraft":true,"number":10253,"repository":{"name":"cli","nameWithOwner":"cli/cli"},"state":"open","title":"Include headRepositoryId when creating a new PR","url":"https://github.com/cli/cli/pull/10253"},{"isDraft":false,"number":14054,"repository":{"name":"cli","nameWithOwner":"cli/cli"},"state":"closed","title":"fix: report actual error when auth status token check fails for non-401","url":"https://github.com/cli/cli/pull/14054"},{"isDraft":false,"number":13949,"repository":{"name":"cli","nameWithOwner":"cli/cli"},"state":"merged","title":"merged one","url":"https://github.com/cli/cli/pull/13949"},{"isDraft":false,"number":309,"repository":{"name":"go-gh","nameWithOwner":"cli/go-gh"},"state":"open","title":"elsewhere","url":"https://github.com/cli/go-gh/pull/309"}]"#;
    const SEARCH_ISSUES_OUTPUT: &str = r#"[{"number":14046,"repository":{"name":"cli","nameWithOwner":"cli/cli"},"state":"open","title":"Unable to use `gh pr view --web` when sandbox (Docker sbx) remote exists","url":"https://github.com/cli/cli/issues/14046"}]"#;

    #[test]
    fn search_hits_read_as_gh_prints_them_and_stay_inside_the_repository_asked() {
        use crate::model::PrState;
        let prs = parse_search(SEARCH_PRS_OUTPUT, SearchKind::Pr, &["cli/cli".to_owned()]).unwrap();
        assert_eq!(
            prs.iter()
                .map(|hit| (hit.kind, hit.number, hit.state.as_str(), hit.pr_state))
                .collect::<Vec<_>>(),
            vec![
                (SearchKind::Pr, 10253, "open", Some(PrState::Draft)),
                (SearchKind::Pr, 14054, "closed", Some(PrState::Closed)),
                (SearchKind::Pr, 13949, "merged", Some(PrState::Merged)),
            ],
            "the go-gh hit is another repository's"
        );
        assert_eq!(prs[0].repository, "cli/cli");
        assert_eq!(prs[0].url, "https://github.com/cli/cli/pull/10253");
        let issues = parse_search(
            SEARCH_ISSUES_OUTPUT,
            SearchKind::Issue,
            &["CLI/cli".to_owned()],
        )
        .unwrap();
        assert_eq!(issues.len(), 1, "GitHub names ignore case");
        assert_eq!(
            (issues[0].kind, issues[0].pr_state, issues[0].number),
            (SearchKind::Issue, None, 14046)
        );
        assert_eq!(
            parse_search("[]", SearchKind::Pr, &["cli/cli".to_owned()]).unwrap(),
            vec![]
        );
    }

    #[test]
    fn a_search_answer_hide_cannot_read_is_a_failure_not_an_empty_result() {
        for output in [
            "",
            "{}",
            "not json",
            r#"[{"number":1,"repository":{"nameWithOwner":"a/b"},"state":"open","title":"t"}]"#,
            r#"[{"number":1,"repository":{"nameWithOwner":"a/b"},"state":"draft","title":"t","url":"https://github.com/a/b/pull/1"}]"#,
            r#"[{"number":1,"repository":{"nameWithOwner":"a/b"},"state":"open","title":"t","url":"javascript:alert(1)"}]"#,
        ] {
            assert!(
                parse_search(output, SearchKind::Pr, &["a/b".to_owned()]).is_err(),
                "{output:?}"
            );
        }
    }

    fn hit_json(repository: &str, kind: &str, number: u32) -> String {
        let path = if kind == "pr" { "pull" } else { "issues" };
        format!(
            r#"{{"isDraft":false,"number":{number},"repository":{{"nameWithOwner":"{repository}"}},"state":"open","title":"t{number}","url":"https://github.com/{repository}/{path}/{number}"}}"#
        )
    }

    #[test]
    fn a_search_makes_one_call_per_kind_naming_every_repository_with_the_query_as_words() {
        let calls = std::cell::RefCell::new(Vec::new());
        let run = |arguments: &[&str]| {
            calls.borrow_mut().push(arguments.join(" "));
            let kind = if arguments[1] == "prs" { "pr" } else { "issue" };
            // Thirty hits a call: more than the cap, across both repositories.
            Ok(format!(
                "[{}]",
                (0..30)
                    .map(|n| hit_json(if n % 2 == 0 { "acme/a" } else { "acme/b" }, kind, 100 + n))
                    .collect::<Vec<_>>()
                    .join(",")
            ))
        };
        let repositories = vec!["acme/a".to_owned(), "acme/b".to_owned()];
        let found = search_with(run, &repositories, "reader  --limit").unwrap();
        assert_eq!(found.len(), 40);
        let kinds: Vec<_> = found.iter().map(|hit| hit.kind).collect();
        assert_eq!(kinds[..20], [SearchKind::Pr; 20][..], "pull requests first");
        assert_eq!(kinds[20..], [SearchKind::Issue; 20][..]);
        let calls = calls.into_inner();
        assert_eq!(
            calls,
            vec![
                "search prs --repo acme/a --repo acme/b --limit 20 --json isDraft,number,repository,state,title,url -- reader --limit",
                "search issues --repo acme/a --repo acme/b --limit 20 --json number,repository,state,title,url -- reader --limit",
            ],
            "two calls however many repositories, the query as separate words"
        );
        assert_eq!(search_with(|_| Ok("[]".into()), &[], "q").unwrap(), vec![]);
    }

    #[test]
    fn one_failed_search_call_fails_the_whole_search_and_names_the_call() {
        let run = |arguments: &[&str]| {
            if arguments[1] == "issues" {
                Err(GhFailure::network(
                    "HTTP 403: API rate limit exceeded".into(),
                ))
            } else {
                Ok("[]".to_owned())
            }
        };
        let repositories = vec!["acme/a".to_owned(), "acme/b".to_owned()];
        let error = search_with(run, &repositories, "q").unwrap_err();
        assert!(error.contains("gh search issues"), "{error}");
        assert!(error.contains("rate limit"), "{error}");
    }

    #[test]
    fn an_unread_project_is_resolved_by_the_search_and_an_unreadable_one_fails_it() {
        let target = |root: &str, repository: Option<&str>| SearchTarget {
            host: crate::code_host::CodeHosts::STANDARD
                .host("github")
                .unwrap(),
            root: root.into(),
            repository: repository.map(str::to_owned),
        };
        let run = |cwd: Option<&Path>, arguments: &[&str]| {
            assert_eq!(arguments, ["repo", "view", "--json", "nameWithOwner"]);
            match cwd.and_then(Path::to_str) {
                Some("/unread") => Ok(r#"{"nameWithOwner":"ACME/Known"}"#.to_owned()),
                Some("/new") => Ok(r#"{"nameWithOwner":"acme/new"}"#.to_owned()),
                Some("/gitlab") => Err(GhFailure {
                    category: GithubFailureCategory::NoGithubRemote,
                    reason: "none of the git remotes point to a known GitHub host".into(),
                }),
                _ => Err(GhFailure::network("HTTP 502".into())),
            }
        };
        // Resolved ones join the known ones once, ignoring case; a project with
        // no GitHub remote is not one to search.
        let found = resolve_repositories(
            run,
            &[
                target("/known", Some("acme/known")),
                target("/unread", None),
                target("/new", None),
                target("/gitlab", None),
            ],
        )
        .unwrap();
        assert_eq!(found, vec!["acme/known", "acme/new"]);
        assert!(
            resolve_repositories(run, &[target("/gitlab", None)])
                .unwrap()
                .is_empty()
        );
        // Any other failure fails the search: it cannot say it covered the project.
        let error = resolve_repositories(run, &[target("/new", None), target("/broken", None)])
            .unwrap_err();
        assert!(
            error.contains("/broken") && error.contains("502"),
            "{error}"
        );
    }

    const SAMPLE_LIST: &str = r#"[
      {"number":7,"title":"Add thing","headRefName":"thing","headRefOid":"0123456789abcdef0123456789abcdef01234567","baseRefName":"main","state":"OPEN","reviewDecision":"","isDraft":false,"url":"https://github.com/acme/app/pull/7","mergedAt":null,"updatedAt":"2026-10-14T01:00:00Z","createdAt":"2026-10-13T01:00:00Z","closedAt":null,"closingIssuesReferences":[],"isCrossRepository":false,
       "author":{"id":"x","is_bot":false,"login":"hoyeon","name":"H"},"mergeStateStatus":"BEHIND",
       "reviewRequests":[{"__typename":"User","login":"hoyeon"},{"__typename":"Team","name":"Core","slug":"core"},{"__typename":"Mannequin"}]},
      {"number":8,"title":"Bump","headRefName":"dependabot/x","baseRefName":"main","state":"OPEN","reviewDecision":"","isDraft":false,"url":"https://github.com/acme/app/pull/8","mergedAt":null,"updatedAt":null,"closingIssuesReferences":[],
       "author":{"is_bot":true,"login":"app/dependabot"},"mergeStateStatus":"SOMETHING_NEW","reviewRequests":[]},
      {"number":9,"title":"Old gh","headRefName":"old","baseRefName":"main","state":"OPEN","reviewDecision":"","isDraft":true,"url":"https://github.com/acme/app/pull/9","mergedAt":null,"updatedAt":null,"closingIssuesReferences":[]}
    ]"#;

    #[test]
    fn a_listed_pull_request_keeps_who_wrote_it_how_it_stands_and_whom_a_review_was_asked_of() {
        let pull_requests = parse_pull_requests(SAMPLE_LIST).unwrap();
        let first = &pull_requests[0].work;
        assert_eq!(first.author.as_deref(), Some("hoyeon"));
        assert!(!first.author_is_bot);
        assert_eq!(first.merge_state, MergeState::Behind);
        assert_eq!(
            first.review_requests,
            vec![
                ReviewRequest {
                    kind: ReviewRequestKind::User,
                    name: "hoyeon".into()
                },
                ReviewRequest {
                    kind: ReviewRequestKind::Team,
                    name: "core".into()
                },
            ],
            "a request of a kind Hide does not know is dropped, not guessed"
        );
        let bot = &pull_requests[1].work;
        assert!(bot.author_is_bot);
        assert_eq!(
            bot.merge_state,
            MergeState::Unknown,
            "a value Hide does not know keeps the place"
        );
        assert_eq!(pull_requests[2].work, PullRequestWork::default());
    }

    #[test]
    fn the_open_list_names_failed_checks_and_counts_running_ones() {
        let output = r#"[{"number":7,"statusCheckRollup":[
          {"__typename":"CheckRun","status":"COMPLETED","conclusion":"FAILURE","name":"unit","detailsUrl":"https://ci/1"},
          {"__typename":"CheckRun","status":"IN_PROGRESS","conclusion":null,"name":"e2e"},
          {"__typename":"StatusContext","state":"PENDING","context":"deploy"},
          {"__typename":"StatusContext","state":"ERROR","context":"lint"},
          {"__typename":"CheckRun","status":"COMPLETED","conclusion":"SUCCESS","name":"fmt"}]}]"#;
        let checks = parse_open_checks(output).unwrap();
        let seven = &checks[&7];
        assert_eq!(seven.rollup, PullRequestChecks::Failed);
        assert_eq!(
            seven
                .failed
                .iter()
                .map(|check| check.name.as_deref().unwrap_or_default())
                .collect::<Vec<_>>(),
            ["unit", "lint"]
        );
        assert_eq!(seven.pending, 2);
        assert_eq!(
            seven.counts,
            Some(crate::model::PrCheckCounts {
                total: 5,
                passed: 1,
                failed: 2,
                running: 2,
                ..Default::default()
            })
        );
    }

    #[test]
    fn check_counts_keep_waiting_skipped_and_unread_distinct_from_success() {
        let checks = parse_open_checks(
            r#"[
          {"number":1}, {"number":2,"statusCheckRollup":[]},
          {"number":3,"statusCheckRollup":[
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"SUCCESS"},
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"SKIPPED"},
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"NEUTRAL"},
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"TIMED_OUT"},
            {"__typename":"CheckRun","status":"IN_PROGRESS"},
            {"__typename":"CheckRun","status":"QUEUED"},
            {"__typename":"StatusContext","state":"EXPECTED"},
            {"__typename":"StatusContext","state":"PENDING"},
            {"__typename":"StatusContext","state":"SUCCESS"},
            {"__typename":"StatusContext","state":"ERROR"},
            {"__typename":"CheckRun","status":"COMPLETED","conclusion":"FUTURE_CONCLUSION"}
          ]}]
        "#,
        )
        .unwrap();
        assert_eq!(
            checks[&1].counts, None,
            "an omitted rollup is unread, not zero checks"
        );
        assert_eq!(
            checks[&2].counts,
            Some(crate::model::PrCheckCounts::default())
        );
        let counts = checks[&3].counts.as_ref().unwrap();
        assert_eq!(
            *counts,
            crate::model::PrCheckCounts {
                total: 11,
                passed: 2,
                failed: 2,
                running: 2,
                waiting: 2,
                skipped: 2,
                unknown: 1,
            }
        );
        let wire = serde_json::to_value(PullRequestWork {
            check_counts: Some(counts.clone()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(wire["check_counts"]["total"], 11);
        assert_eq!(wire["check_counts"]["passed"], 2);
        assert!(
            serde_json::to_value(PullRequestWork::default())
                .unwrap()
                .get("check_counts")
                .is_none()
        );
    }

    const ASKED: &str = r#"[{"number":7},{"number":8}]"#;
    const FACTS: &str = r#"{"data":{"repository":{"pullRequests":{"nodes":[
      {"number":7,"mergeQueueEntry":null,
       "timelineItems":{"nodes":[{"createdAt":"2026-10-13T20:00:00Z","requestedReviewer":{"slug":"core"}},{"createdAt":"2026-10-13T22:00:00Z","requestedReviewer":{"login":"lee"}},{"createdAt":"2026-10-14T01:00:00Z","requestedReviewer":{"login":"hoyeon"}}]},
       "latestOpinionatedReviews":{"totalCount":3,"nodes":[
         {"author":{"login":"kim"},"state":"APPROVED","submittedAt":"2026-10-14T02:15:00Z"},
         {"author":{"login":"lee"},"state":"CHANGES_REQUESTED","submittedAt":"2026-10-13T21:00:00Z"},
         {"author":{"login":"park"},"state":"DISMISSED","submittedAt":"2026-10-13T19:00:00Z"}]},
       "latestReviews":{"totalCount":5,"nodes":[
         {"author":{"login":"kim"},"state":"COMMENTED","submittedAt":"2026-10-14T03:00:00Z"},
         {"author":{"login":"choi"},"state":"COMMENTED","submittedAt":"2026-10-14T00:00:00Z"},
         {"author":{"login":"jung"},"state":"PENDING","submittedAt":null},
         {"author":null,"state":"APPROVED","submittedAt":"2026-10-14T00:00:00Z"}]},
       "baseRef":{"branchProtectionRule":{"requiredApprovingReviewCount":2}}},
      {"number":8,"mergeQueueEntry":{"position":3},"timelineItems":{"nodes":[]},
       "latestOpinionatedReviews":{"totalCount":0,"nodes":[]},"latestReviews":{"totalCount":0,"nodes":[]},
       "baseRef":{"branchProtectionRule":null}}]}}}}"#;

    /// What the base's rulesets ask for, as the approvals read prints it.
    const RULES_APPROVALS: &str = "1\n";

    /// A `gh` that answers the review search and the facts query, each unless
    /// named in `failing`.
    fn gh_answering(
        failing: &'static [ExtraQuery],
    ) -> impl Fn(&[&str]) -> Result<String, GhFailure> + Sync {
        move |arguments: &[&str]| match arguments {
            ["pr", "list", ..] if failing.contains(&ExtraQuery::ReviewRequests) => {
                Err(GhFailure::network("search rate limited".to_owned()))
            }
            ["pr", "list", ..] => Ok(ASKED.to_owned()),
            ["api", "graphql", "-f", query] if failing.contains(&ExtraQuery::MergeQueue) => {
                assert!(query.contains("HidePrFacts"));
                Err(GhFailure::network("graphql schema differs".to_owned()))
            }
            ["api", "graphql", "-f", query] => {
                assert!(query.contains("HidePrFacts"));
                Ok(FACTS.to_owned())
            }
            [
                "api",
                "--jq",
                hide_node_link::gh::REQUIRED_APPROVALS_JQ,
                endpoint,
            ] => {
                assert_eq!(*endpoint, "repos/acme/app/rules/branches/main");
                Ok(RULES_APPROVALS.to_owned())
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Pull request 7 (written by hoyeon; asked of hoyeon and of team core),
    /// 8 (a bot's; no request) and 9 (a draft; no request).
    fn sample_with_requests() -> Vec<PullRequestSnapshot> {
        let mut pull_requests = parse_pull_requests(SAMPLE_LIST).unwrap();
        pull_requests[1].work.review_requests.clear();
        pull_requests
    }

    #[test]
    fn extra_facts_tell_mine_direct_and_team_asks_and_the_queue_place() {
        let mut pull_requests = sample_with_requests();
        let unread = add_extra_facts(
            &gh_answering(&[]),
            Ok("acme/app".to_owned()),
            Some("hoyeon"),
            &mut pull_requests,
        );
        assert_eq!(unread, Vec::<ExtraQuery>::new());
        assert_eq!(pull_requests[0].work.mine, Some(true));
        assert_eq!(
            pull_requests[0].work.asked_of_me,
            crate::model::ReviewAsk::Direct
        );
        assert_eq!(
            pull_requests[0].work.queue,
            crate::model::MergeQueuePlace::NotQueued
        );
        assert_eq!(pull_requests[1].work.mine, Some(false));
        assert_eq!(
            pull_requests[1].work.asked_of_me,
            crate::model::ReviewAsk::Team,
            "found by the search without a request naming the login"
        );
        assert_eq!(
            pull_requests[1].work.queue,
            crate::model::MergeQueuePlace::At(3)
        );
        assert_eq!(
            pull_requests[0].work.review_requested_at_unix_ms,
            parse_rfc3339_ms("2026-10-14T01:00:00Z")
        );
        assert_eq!(pull_requests[1].work.review_requested_at_unix_ms, None);
        assert_eq!(
            pull_requests[2].work.asked_of_me,
            crate::model::ReviewAsk::None
        );
    }

    #[test]
    fn a_failed_account_leaves_mine_unknown_and_judges_what_it_can() {
        let mut pull_requests = sample_with_requests();
        let unread = add_extra_facts(
            &gh_answering(&[]),
            Ok("acme/app".to_owned()),
            None,
            &mut pull_requests,
        );
        assert_eq!(unread, vec![ExtraQuery::Account]);
        for pull_request in &pull_requests {
            assert_eq!(pull_request.work.mine, None, "#{}", pull_request.number);
        }
        // Without the account a request cannot be told direct from a team's.
        assert_eq!(
            pull_requests[0].work.asked_of_me,
            crate::model::ReviewAsk::Unknown
        );
        // The search finds 8 and nothing in its list could name the account.
        assert_eq!(
            pull_requests[1].work.asked_of_me,
            crate::model::ReviewAsk::Unknown
        );
        assert_eq!(
            pull_requests[2].work.asked_of_me,
            crate::model::ReviewAsk::None
        );
        assert_eq!(
            pull_requests[1].work.queue,
            crate::model::MergeQueuePlace::At(3)
        );
    }

    #[test]
    fn a_failed_review_search_leaves_team_asks_unknown_and_keeps_the_rest() {
        let mut pull_requests = sample_with_requests();
        let unread = add_extra_facts(
            &gh_answering(&[ExtraQuery::ReviewRequests]),
            Ok("acme/app".to_owned()),
            Some("hoyeon"),
            &mut pull_requests,
        );
        assert_eq!(unread, vec![ExtraQuery::ReviewRequests]);
        assert_eq!(pull_requests[0].work.mine, Some(true));
        assert_eq!(
            pull_requests[0].work.asked_of_me,
            crate::model::ReviewAsk::Direct,
            "the request list names the account without the search"
        );
        assert_eq!(
            pull_requests[1].work.asked_of_me,
            crate::model::ReviewAsk::None,
            "no request that could be the account or a team"
        );
        assert_eq!(
            pull_requests[0].work.queue,
            crate::model::MergeQueuePlace::NotQueued
        );
        assert_eq!(
            pull_requests[1].work.queue,
            crate::model::MergeQueuePlace::At(3)
        );
    }

    #[test]
    fn a_failed_queue_query_leaves_the_queue_unknown_and_keeps_the_rest() {
        let mut pull_requests = sample_with_requests();
        let unread = add_extra_facts(
            &gh_answering(&[ExtraQuery::MergeQueue]),
            Ok("acme/app".to_owned()),
            Some("hoyeon"),
            &mut pull_requests,
        );
        assert_eq!(unread, vec![ExtraQuery::MergeQueue, ExtraQuery::Reviews]);
        for pull_request in &pull_requests {
            assert_eq!(
                pull_request.work.queue,
                crate::model::MergeQueuePlace::Unknown,
                "#{}",
                pull_request.number
            );
            assert_eq!(pull_request.work.review_requested_at_unix_ms, None);
            // Unknown reviewers are drawn as nothing, never as nobody (B15).
            assert_eq!(pull_request.work.reviewers, None);
            assert_eq!(pull_request.work.required_approvals, None);
        }
        assert_eq!(pull_requests[0].work.mine, Some(true));
        assert_eq!(
            pull_requests[0].work.asked_of_me,
            crate::model::ReviewAsk::Direct
        );
        assert_eq!(
            pull_requests[1].work.asked_of_me,
            crate::model::ReviewAsk::Team
        );
    }

    #[test]
    fn a_repository_name_that_cannot_be_read_fails_only_the_queue_query() {
        let mut pull_requests = sample_with_requests();
        let unread = add_extra_facts(
            &gh_answering(&[]),
            Err(GhFailure::network("no repository".to_owned())),
            Some("hoyeon"),
            &mut pull_requests,
        );
        assert_eq!(unread, vec![ExtraQuery::MergeQueue, ExtraQuery::Reviews]);
        assert_eq!(
            pull_requests[1].work.asked_of_me,
            crate::model::ReviewAsk::Team
        );
    }

    #[test]
    fn all_three_failing_leave_every_judgment_unknown_and_the_list_whole() {
        let mut pull_requests = sample_with_requests();
        let unread = add_extra_facts(
            &gh_answering(&[ExtraQuery::ReviewRequests, ExtraQuery::MergeQueue]),
            Ok("acme/app".to_owned()),
            None,
            &mut pull_requests,
        );
        assert_eq!(
            unread,
            vec![
                ExtraQuery::Account,
                ExtraQuery::ReviewRequests,
                ExtraQuery::MergeQueue,
                ExtraQuery::Reviews
            ]
        );
        assert_eq!(pull_requests.len(), 3);
        for pull_request in &pull_requests {
            assert_eq!(pull_request.work.mine, None);
            assert_eq!(
                pull_request.work.queue,
                crate::model::MergeQueuePlace::Unknown
            );
        }
        assert_eq!(
            pull_requests[0].work.asked_of_me,
            crate::model::ReviewAsk::Unknown
        );
        assert_eq!(
            pull_requests[1].work.asked_of_me,
            crate::model::ReviewAsk::None,
            "a pull request nobody was asked to review was asked of nobody"
        );
    }

    #[test]
    fn the_request_list_and_the_search_settle_a_review_ask_in_every_combination() {
        use crate::model::ReviewAsk::{self, Direct, None as NotAsked, Team, Unknown};
        // (open, requests, account, found by the search, the answer)
        type Case = (
            bool,
            Vec<ReviewRequest>,
            Option<&'static str>,
            Option<bool>,
            ReviewAsk,
        );
        let user = |name: &str| ReviewRequest {
            kind: ReviewRequestKind::User,
            name: name.to_owned(),
        };
        let team = ReviewRequest {
            kind: ReviewRequestKind::Team,
            name: "core".to_owned(),
        };
        let table: Vec<Case> = vec![
            (false, vec![user("me")], Some("me"), Some(true), NotAsked),
            (true, vec![user("me")], Some("me"), Some(true), Direct),
            (true, vec![user("me")], Some("me"), None, Direct),
            (true, vec![user("me")], Some("me"), Some(false), Direct),
            (true, vec![team.clone()], Some("me"), Some(true), Team),
            (true, vec![team.clone()], Some("me"), Some(false), NotAsked),
            (true, vec![team.clone()], Some("me"), None, Unknown),
            (true, vec![user("ann")], Some("me"), None, NotAsked),
            (true, vec![], Some("me"), Some(true), Team),
            (true, vec![], Some("me"), None, NotAsked),
            (true, vec![user("me")], None, Some(true), Unknown),
            (true, vec![user("me")], None, Some(false), NotAsked),
            (true, vec![user("me")], None, None, Unknown),
            (true, vec![], None, None, NotAsked),
            (true, vec![], None, Some(true), Unknown),
        ];
        for (open, requests, account, found, expected) in table {
            assert_eq!(
                review_ask(open, &requests, account, found),
                expected,
                "open {open}, requests {requests:?}, account {account:?}, found {found:?}"
            );
        }
    }

    fn reviewer(login: &str, state: PrReviewerState, at: &str) -> PrReviewer {
        PrReviewer {
            login: login.to_owned(),
            team: false,
            state,
            at_unix_ms: parse_rfc3339_ms(at),
        }
    }

    /// Pull request 7: kim approved then commented, lee asked for changes
    /// and was asked again, park's review was dismissed, choi only
    /// commented, jung's review is a draft, and hoyeon and team core are
    /// still asked.
    #[test]
    fn each_reviewer_stands_where_their_latest_submitted_review_or_a_new_ask_puts_them() {
        use PrReviewerState::{Approved, Commented, Dismissed, Requested};
        let mut pull_requests = sample_with_requests();
        pull_requests[0].review = Some(ReviewDecision::ReviewRequired);
        pull_requests[0].work.review_requests.push(ReviewRequest {
            kind: ReviewRequestKind::User,
            name: "lee".to_owned(),
        });
        add_extra_facts(
            &gh_answering(&[]),
            Ok("acme/app".to_owned()),
            Some("hoyeon"),
            &mut pull_requests,
        );
        let work = &pull_requests[0].work;
        assert_eq!(
            work.reviewers.as_deref(),
            Some(
                &[
                    reviewer("kim", Approved, "2026-10-14T02:15:00Z"),
                    PrReviewer {
                        team: true,
                        ..reviewer("core", Requested, "2026-10-13T20:00:00Z")
                    },
                    reviewer("hoyeon", Requested, "2026-10-14T01:00:00Z"),
                    reviewer("lee", Requested, "2026-10-13T22:00:00Z"),
                    reviewer("choi", Commented, "2026-10-14T00:00:00Z"),
                    reviewer("park", Dismissed, "2026-10-13T19:00:00Z"),
                ][..]
            )
        );
        assert_eq!(work.reviewers_more, 1, "five latest reviews, four listed");
        // The classic protection asks for 2 and the rulesets for 1.
        assert_eq!(work.required_approvals, Some(2));
        // A pull request with no reviewers and no review decision.
        assert_eq!(pull_requests[1].work.reviewers, Some(Vec::new()));
        assert_eq!(pull_requests[1].work.required_approvals, None);
    }

    #[test]
    fn the_required_count_is_drawn_only_when_review_decides_and_a_rule_answered_one() {
        use ReviewDecision::{Approved, ChangesRequested, ReviewRequired};
        type Case = (Option<ReviewDecision>, [Option<u32>; 2], Option<u32>);
        let table: [Case; 9] = [
            (None, [Some(2), Some(1)], None),
            (None, [None, None], None),
            (Some(ReviewRequired), [Some(2), Some(1)], Some(2)),
            (Some(ReviewRequired), [None, Some(1)], Some(1)),
            (Some(Approved), [Some(1), None], Some(1)),
            (Some(ChangesRequested), [Some(0), Some(3)], Some(3)),
            (Some(ReviewRequired), [None, None], None),
            // A ruleset that asks for none while GitHub still decides by
            // review: the rule that asks is one this account cannot read.
            (Some(ReviewRequired), [None, Some(0)], None),
            (Some(ReviewRequired), [Some(0), Some(0)], None),
        ];
        for (decision, answers, expected) in table {
            assert_eq!(
                required_approvals(decision, answers),
                expected,
                "{decision:?} {answers:?}"
            );
        }
    }

    #[test]
    fn a_failed_ruleset_read_keeps_the_reviewers_and_leaves_the_count_unknown() {
        let mut pull_requests = sample_with_requests();
        pull_requests[0].review = Some(ReviewDecision::ReviewRequired);
        pull_requests[1].review = Some(ReviewDecision::ReviewRequired);
        let gh = gh_answering(&[]);
        let unread = add_extra_facts(
            &|arguments: &[&str]| match arguments {
                ["api", "--jq", ..] => Err(GhFailure::network("HTTP 403".to_owned())),
                other => gh(other),
            },
            Ok("acme/app".to_owned()),
            Some("hoyeon"),
            &mut pull_requests,
        );
        assert_eq!(
            unread,
            Vec::<ExtraQuery>::new(),
            "a log line, no warning (B11)"
        );
        // The classic rule asks for 2, but a ruleset may ask for more.
        assert_eq!(pull_requests[0].work.required_approvals, None);
        assert_eq!(pull_requests[1].work.required_approvals, None);
        assert!(pull_requests[0].work.reviewers.is_some());
        assert!(pull_requests[1].work.reviewers.is_some());
    }

    #[test]
    fn with_no_review_decision_no_ruleset_is_asked() {
        let mut pull_requests = sample_with_requests();
        let gh = gh_answering(&[]);
        let rules_reads = std::sync::atomic::AtomicUsize::new(0);
        let unread = add_extra_facts(
            &|arguments: &[&str]| {
                if matches!(arguments, ["api", "--jq", ..]) {
                    rules_reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                gh(arguments)
            },
            Ok("acme/app".to_owned()),
            Some("hoyeon"),
            &mut pull_requests,
        );
        assert_eq!(unread, Vec::<ExtraQuery>::new());
        assert_eq!(rules_reads.into_inner(), 0);
        assert!(
            pull_requests
                .iter()
                .all(|pr| pr.work.required_approvals.is_none())
        );
    }

    #[test]
    fn reviewers_past_the_cap_are_counted_not_listed() {
        let fact = PullRequestFacts {
            queue_position: None,
            review_requested_at: None,
            opinionated: Vec::new(),
            latest: Vec::new(),
            unlisted: 3,
            asked: HashMap::new(),
            classic_approvals: None,
        };
        let requests = (0..PR_REVIEWER_LIMIT + 2)
            .map(|index| ReviewRequest {
                kind: ReviewRequestKind::User,
                name: format!("r{index:02}"),
            })
            .collect::<Vec<_>>();
        let (listed, more) = reviewers(&requests, None, &fact);
        assert_eq!(listed.len(), PR_REVIEWER_LIMIT);
        assert_eq!(more, 5);
    }

    #[test]
    fn the_authors_own_reply_in_a_review_thread_is_not_a_reviewer() {
        let review = |login: &str, state| FactReview {
            login: login.to_owned(),
            state,
            at: Some(1),
        };
        let fact = PullRequestFacts {
            queue_position: None,
            review_requested_at: None,
            opinionated: vec![review("kim", PrReviewerState::Approved)],
            latest: vec![
                review("ann", PrReviewerState::Commented),
                review("kim", PrReviewerState::Commented),
            ],
            unlisted: 0,
            asked: HashMap::new(),
            classic_approvals: None,
        };
        let (listed, _) = reviewers(&[], Some("ann"), &fact);
        assert_eq!(
            listed,
            [PrReviewer {
                login: "kim".to_owned(),
                team: false,
                state: PrReviewerState::Approved,
                at_unix_ms: Some(1),
            }]
        );
        // Alone, the author's reply leaves no reviewer at all, so a
        // repository that does not require review draws no review block.
        let alone = PullRequestFacts {
            opinionated: Vec::new(),
            latest: vec![review("ann", PrReviewerState::Commented)],
            ..fact
        };
        assert_eq!(reviewers(&[], Some("ann"), &alone).0, []);
    }

    #[test]
    fn a_merge_queue_answer_hide_cannot_read_is_an_error_not_an_empty_queue() {
        assert!(parse_facts("not json").is_err());
        assert!(parse_facts(r#"{"data":{"repository":null}}"#).is_err());
    }
}
