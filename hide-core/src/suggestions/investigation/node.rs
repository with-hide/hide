//! The read tools on the node that holds the Project (PRD hide-ai-suggestions
//! B7, B21): a file's lines through `Call::Bytes`, a session's events through
//! the session readers, a search and a history through the fixed
//! `GitCommand::Grep` and `GitCommand::Log`, and a failed CI job's log
//! through the node's `gh`. Each is a call the investigation's worker makes,
//! never under the runtime lock and never on the session-sync thread, and
//! each failure is a code, never a path or a message.

use std::sync::Arc;
use std::time::Duration;

use hide_node_link::git::GitCommand;
use hide_node_link::protocol::Call;
use hide_node_link::{ErrorCode, LinkError, NodeLink};
use hide_session::{Agent, ConversationEvent, ProjectSession};

use crate::session_excerpt::{EVENT_CHARS, Extent, Located, ReadFailure, SESSION_TIMEOUT, cut};

use super::super::ledger::SessionRef;
use super::super::policy;
use super::reads::{Excerpt, ReadRefused, ReadTools, SearchHit, SessionWindow};
use crate::code_host::{HostFailure, Place};
use crate::node::NodeId;

const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a candidate's node is given to name the Project that holds it.
const IDENTITY_TIMEOUT: Duration = Duration::from_secs(5);

/// The read tools of one Project's checkout.
pub struct NodeReads {
    node: Arc<dyn NodeLink>,
    /// The checkout the reads run in, as the node spells it.
    root: String,
    project: hide_project::ProjectIdentity,
    /// Where the Project's code host reads its repository, when it is known.
    github: Option<Place>,
    /// The Project's sessions, read once a run.
    sessions: Option<Vec<ProjectSession>>,
}

impl NodeReads {
    pub(crate) fn new(
        node: Arc<dyn NodeLink>,
        root: String,
        project: hide_project::ProjectIdentity,
        github: Option<Place>,
    ) -> Self {
        Self {
            node,
            root,
            project,
            github,
            sessions: None,
        }
    }

    fn sessions(&mut self) -> Result<&[ProjectSession], ReadRefused> {
        if self.sessions.is_none() {
            let page = hide_node_link::readers::project_sessions(
                &*self.node,
                self.project.clone(),
                SESSION_TIMEOUT,
            )
            .map_err(refused)?;
            self.sessions = Some(page.rows);
        }
        Ok(self.sessions.as_deref().unwrap_or_default())
    }

    fn git(&self, command: GitCommand) -> Result<String, ReadRefused> {
        hide_node_link::call_as::<String>(
            &*self.node,
            Call::Git {
                root: self.root.clone(),
                command,
            },
            READ_TIMEOUT,
        )
        .map_err(refused)
    }
}

/// A folder the Project may be checked out in, with the node that holds it
/// and where `gh` reads its repository.
pub(crate) struct Checkout {
    pub node: NodeId,
    pub link: Arc<dyn NodeLink>,
    pub root: String,
    pub github: Option<Place>,
}

/// The read tools of one Project, whose checkout is found the first time a
/// read needs it: each candidate's node names the Project that holds it,
/// starting with the folder that is the Project's own root, and the first
/// that names this Project is read. A Project no candidate names refuses
/// every read as `project_unreachable`.
pub(crate) struct ProjectReads {
    project_id: String,
    candidates: Vec<Checkout>,
    found: Option<Result<NodeReads, ReadRefused>>,
}

impl ProjectReads {
    pub(crate) fn new(project_id: String, candidates: Vec<Checkout>) -> Self {
        Self {
            project_id,
            candidates,
            found: None,
        }
    }

    fn reads(&mut self) -> Result<&mut NodeReads, ReadRefused> {
        if self.found.is_none() {
            self.found = Some(self.locate());
        }
        match self.found.as_mut() {
            Some(Ok(reads)) => Ok(reads),
            Some(Err(refused)) => Err(refused.clone()),
            None => Err(ReadRefused::Unavailable("project_unreachable".into())),
        }
    }

    fn locate(&mut self) -> Result<NodeReads, ReadRefused> {
        let mut candidates = std::mem::take(&mut self.candidates);
        // A Project's id is its node and root, so the folder that is its
        // root is asked first and usually alone.
        candidates.sort_by_key(|checkout| {
            hide_project::project_id(checkout.node.as_str(), std::path::Path::new(&checkout.root))
                != self.project_id
        });
        for checkout in candidates {
            let Ok(identity) = crate::memory_hook::project_identity(
                checkout.link.as_ref(),
                &checkout.node,
                &checkout.root,
                IDENTITY_TIMEOUT,
            ) else {
                continue;
            };
            if identity.id == self.project_id {
                return Ok(NodeReads::new(
                    checkout.link,
                    checkout.root,
                    identity,
                    checkout.github,
                ));
            }
        }
        Err(ReadRefused::Unavailable("project_unreachable".into()))
    }
}

impl ReadTools for ProjectReads {
    fn session(
        &mut self,
        session: &SessionRef,
        window: SessionWindow,
    ) -> Result<Excerpt, ReadRefused> {
        self.reads()?.session(session, window)
    }

    fn ci_log(&mut self, pr: u32, check: &str) -> Result<Excerpt, ReadRefused> {
        self.reads()?.ci_log(pr, check)
    }

    fn file(&mut self, path: &str, from_line: u32, lines: u32) -> Result<Excerpt, ReadRefused> {
        self.reads()?.file(path, from_line, lines)
    }

    fn search(&mut self, text: &str, path: Option<&str>) -> Result<Vec<SearchHit>, ReadRefused> {
        self.reads()?.search(text, path)
    }

    fn git_log(&mut self, path: Option<&str>, count: u32) -> Result<Excerpt, ReadRefused> {
        self.reads()?.git_log(path, count)
    }
}

fn refused(error: LinkError) -> ReadRefused {
    match &error {
        LinkError::Refused(host) if host.code == ErrorCode::NotFound => ReadRefused::NotFound,
        _ => ReadRefused::Unavailable(crate::node_access::link_failure_code(&error)),
    }
}

fn shown(index: usize, event: &ConversationEvent) -> String {
    format!(
        "#{index} {} ({}): {}",
        event.role,
        event.kind.as_str(),
        cut(&event.text, EVENT_CHARS)
    )
}

impl ReadTools for NodeReads {
    fn session(
        &mut self,
        session: &SessionRef,
        window: SessionWindow,
    ) -> Result<Excerpt, ReadRefused> {
        // A Hide Bot thread's record rests on its record line alone: the
        // thread's words are the desk's, which no node reads (PRD
        // bot-thread-analysis, Risks: a thread's evidence is thinner).
        if session.agent == crate::links::ledger::THREAD_AGENT {
            return Err(ReadRefused::Unavailable("thread_words_not_read".into()));
        }
        let agent = Agent::from_kind(&session.agent)
            .ok_or_else(|| ReadRefused::Unavailable("session_agent_unknown".into()))?;
        let found = self
            .sessions()?
            .iter()
            .find(|known| known.agent == agent && known.id == session.id)
            .cloned()
            .ok_or(ReadRefused::NotFound)?;
        let scope = hide_session::SessionReadScope {
            id: found.id.clone(),
            cwd: found.checkout_path.to_string_lossy().into_owned(),
        };
        let located = Located {
            agent,
            path: found.locator.to_string_lossy().into_owned(),
            scope,
        };
        let events =
            crate::session_excerpt::read(&*self.node, &located, window, Extent::Window, &shown)
                .map_err(|failure| match failure {
                    ReadFailure::Link(error) => refused(error),
                    ReadFailure::Deadline => ReadRefused::Unavailable("link.unknown".into()),
                })?;
        if !events.reached {
            // The session is there; the asked window lies past the reader's
            // byte bound.
            return Err(ReadRefused::Unavailable("session_read_bound".into()));
        }
        let first = events.kept.first().ok_or(ReadRefused::NotFound)?.0;
        let last = events.kept.last().ok_or(ReadRefused::NotFound)?.0;
        let of = if events.complete {
            format!("of {}", events.seen)
        } else {
            "of more".to_owned()
        };
        Ok(Excerpt {
            text: events
                .kept
                .into_iter()
                .map(|(_, line)| line)
                .collect::<Vec<_>>()
                .join("\n"),
            truncated: false,
            span: Some(format!("events {first}-{last} {of}")),
        })
    }

    fn ci_log(&mut self, pr: u32, check: &str) -> Result<Excerpt, ReadRefused> {
        use crate::model::GithubFailureCategory as Category;
        let unavailable = |error: HostFailure| {
            ReadRefused::Unavailable(
                match error.category {
                    Category::NotInstalled => "github_not_installed",
                    Category::Outdated => "github_outdated",
                    Category::NotLoggedIn => "github_not_logged_in",
                    Category::NoGithubRemote => "github_no_remote",
                    Category::NetworkOrRateLimit => "github_unreachable",
                }
                .into(),
            )
        };
        let github = self
            .github
            .as_ref()
            .ok_or_else(|| ReadRefused::Unavailable("github_repository_unknown".into()))?;
        let feedback = github
            .host()
            .handover()
            .ok_or_else(|| ReadRefused::Unavailable("github_unreadable".into()))?
            .feedback(&*self.node, github, pr)
            .map_err(|_| ReadRefused::Unavailable("github_unreadable".into()))?;
        let url = feedback
            .failed_checks
            .into_iter()
            .find(|failed| {
                failed
                    .name
                    .as_deref()
                    .and_then(super::super::ledger::normalize_tag)
                    == super::super::ledger::normalize_tag(check)
            })
            .ok_or(ReadRefused::NotFound)?
            .url
            .ok_or_else(|| ReadRefused::Unavailable("check_has_no_page".into()))?;
        let logs = github
            .host()
            .failed_log()
            .ok_or_else(|| ReadRefused::Unavailable("check_not_on_github_actions".into()))?;
        let job = logs
            .job_of(&url)
            .ok_or_else(|| ReadRefused::Unavailable("check_not_on_github_actions".into()))?;
        let log = logs
            .failed_log(&*self.node, github, job)
            .map_err(unavailable)?;
        let lines: Vec<&str> = log.text.lines().collect();
        let start = lines.len().saturating_sub(policy::CI_LOG_LINES);
        Ok(Excerpt {
            text: lines[start..]
                .iter()
                .map(|line| cut(line, policy::READ_LINE_CHARS))
                .collect::<Vec<_>>()
                .join("\n"),
            truncated: start > 0 || log.cut,
            span: Some(format!(
                "last {} lines of the failed steps",
                lines.len() - start
            )),
        })
    }

    fn file(&mut self, path: &str, from_line: u32, lines: u32) -> Result<Excerpt, ReadRefused> {
        let range = crate::node_access::read_bytes(
            &*self.node,
            &self.root,
            path,
            0,
            policy::FILE_SOURCE_BYTES,
        )
        .map_err(refused)?;
        let bytes = range
            .bytes()
            .map_err(|_| ReadRefused::Unavailable("file_unreadable".into()))?;
        if bytes.contains(&0) {
            return Err(ReadRefused::Unavailable("binary_file".into()));
        }
        let whole = range.total <= bytes.len() as u64;
        let text = String::from_utf8_lossy(&bytes);
        let all: Vec<&str> = text.lines().collect();
        let from = (from_line as usize).saturating_sub(1);
        let to = (from + lines as usize).min(all.len());
        if from >= all.len() {
            return Err(ReadRefused::Unavailable("past_the_end".into()));
        }
        let of = if whole {
            format!("of {}", all.len())
        } else {
            "of more".to_owned()
        };
        Ok(Excerpt {
            text: all[from..to]
                .iter()
                .enumerate()
                .map(|(at, line)| {
                    format!("{}| {}", from + at + 1, cut(line, policy::READ_LINE_CHARS))
                })
                .collect::<Vec<_>>()
                .join("\n"),
            truncated: to < all.len() || !whole,
            span: Some(format!("lines {}-{} {of}", from + 1, to)),
        })
    }

    fn search(&mut self, text: &str, path: Option<&str>) -> Result<Vec<SearchHit>, ReadRefused> {
        let found = self.git(GitCommand::Grep {
            text: text.to_owned(),
            path: path.map(str::to_owned),
        })?;
        Ok(found
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\0');
                Some(SearchHit {
                    path: parts.next()?.to_owned(),
                    line: parts.next()?.parse().ok()?,
                    text: parts.next()?.to_owned(),
                })
            })
            .take(policy::SEARCH_HITS)
            .collect())
    }

    fn git_log(&mut self, path: Option<&str>, count: u32) -> Result<Excerpt, ReadRefused> {
        let history = self.git(GitCommand::Log {
            path: path.map(str::to_owned),
            count,
        })?;
        let commits = history.lines().count();
        Ok(Excerpt {
            text: history,
            truncated: false,
            span: Some(format!("newest {commits}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(root: &std::path::Path, arguments: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    /// The reads against the core's own node and a real repository: a
    /// file's numbered lines, a search's hits, and the history of a path.
    #[test]
    fn the_reads_answer_from_the_projects_own_node() {
        let home = tempfile::tempdir().unwrap();
        let checkout = tempfile::tempdir().unwrap();
        let root = checkout.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.name", "Fixture"]);
        git(root, &["config", "user.email", "fixture@example.invalid"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(
            root.join("scripts/test.sh"),
            "#!/bin/sh\nset -e\ncargo test --workspace\n",
        )
        .unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "Add the test script"]);
        let wire = hide_platform::path::to_wire(root).unwrap();
        let mut reads = NodeReads::new(
            Arc::new(hide_node::Local::new(Some(home.path().to_path_buf()))),
            wire.clone(),
            hide_project::ProjectIdentity {
                id: "project".into(),
                root: root.to_path_buf(),
                checkout_root: root.to_path_buf(),
                device_id: "local".into(),
                kind: hide_project::ProjectKind::Git,
            },
            Some(Place::Checkout {
                host: crate::code_host::CodeHosts::STANDARD
                    .host("github")
                    .unwrap(),
                root: root.to_path_buf(),
                remotes: Vec::new(),
                remotes_complete: false,
            }),
        );

        let file = reads.file("scripts/test.sh", 2, 5).unwrap();
        assert_eq!(file.text, "2| set -e\n3| cargo test --workspace");
        assert_eq!(file.span.as_deref(), Some("lines 2-3 of 3"));
        assert_eq!(
            reads.file("scripts/missing.sh", 1, 5),
            Err(ReadRefused::NotFound)
        );

        let hits = reads.search("CARGO TEST", None).unwrap();
        assert_eq!(
            hits,
            [SearchHit {
                path: "scripts/test.sh".into(),
                line: 3,
                text: "cargo test --workspace".into(),
            }]
        );
        let history = reads.git_log(Some("scripts/test.sh"), 5).unwrap();
        assert!(
            history.text.ends_with("Add the test script"),
            "{}",
            history.text
        );
        assert_eq!(history.span.as_deref(), Some("newest 1"));
    }
}
