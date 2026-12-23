//! The issues a mission node names (with-hide/hide#3466): what a plan writes
//! in a node's `issues`, where each one is placed, and how the map names
//! and opens it.
//!
//! A plan writes an issue as a number or `#12` of the mission project's own
//! repository, as `group/repo#12` of another repository on the project's
//! host and server, or as an issue's address on any server a registered
//! host reads. The core keeps the project's own issues as numbers
//! (`NodePlan::issues`, the field every build reads and the overlap check
//! compares) and another repository's apart (`NodePlan::other_issues`), and
//! only a host's unit makes an issue's label and page
//! (`code_host::issue`), so no other code spells either.

#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::code_host::{CodeHosts, Host, RepositoryRef};

/// An issue as a plan writes it in a node's `issues`: a number of the
/// project's own repository, or a text (`#12`, `group/repo#12`, an issue's
/// address).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum WrittenIssue {
    Number(u32),
    Text(String),
}

/// An issue in another repository than the mission project's, as its
/// host's unit placed it.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct OtherIssue {
    pub repository: RepositoryRef,
    pub number: u32,
}

/// The repository a mission's project names, as its host's read named it:
/// where a bare `#12` is, and the host and server `group/repo#12` is on.
#[derive(Clone, Copy)]
pub(crate) struct Home<'a> {
    pub host: Host,
    pub repository: &'a RepositoryRef,
}

/// `written` in the one form a plan is admitted in without its project
/// (`workflow::plan`): a number of the project's own repository, or another
/// repository's issue address, made by that repository's host; `None` for
/// a text no registered host reads, or a `group/repo#12` while the
/// project's repository is not known.
pub(crate) fn admissible(
    written: &WrittenIssue,
    home: Option<Home<'_>>,
    hosts: CodeHosts,
) -> Option<WrittenIssue> {
    let text = match written {
        WrittenIssue::Number(number) => return (*number > 0).then_some(written.clone()),
        WrittenIssue::Text(text) => text.trim(),
    };
    let (host, repository, number) = if text.contains("://") {
        hosts.issue_at(text)?
    } else {
        let (path, digits) = text.rsplit_once('#').unwrap_or(("", text));
        let number = positive(digits)?;
        if path.is_empty() {
            return Some(WrittenIssue::Number(number));
        }
        let home = home?;
        let written = RepositoryRef {
            host: home.host.key().to_owned(),
            authority: home.repository.authority.clone(),
            path: path.to_owned(),
        };
        // The unit reads back the name it would store, so a path its host
        // does not name a repository by (GitHub's `owner/name` alone, which
        // `group/sub/repo` would read as another server's) is refused.
        let repository = home
            .host
            .repository(&home.host.stored_name(&written))
            .filter(|read| {
                read.authority == written.authority
                    && home.host.repository_key(read) == home.host.repository_key(&written)
            })?;
        (home.host, repository, number)
    };
    let own = home.is_some_and(|home| {
        home.host.key() == host.key()
            && home.host.repository_key(home.repository) == host.repository_key(&repository)
    });
    Some(if own {
        WrittenIssue::Number(number)
    } else {
        WrittenIssue::Text(host.issue_url(&repository, number))
    })
}

/// A plan node's admissible issues taken apart: the project's own numbers
/// and another repository's issues, each once, in the order written; `None`
/// when one of them is not admissible ([`admissible`]).
pub(crate) fn placed(
    written: &[WrittenIssue],
    hosts: CodeHosts,
) -> Option<(Vec<u32>, Vec<OtherIssue>)> {
    let mut own = Vec::new();
    let mut other = Vec::new();
    for issue in written {
        match issue {
            WrittenIssue::Number(number) if *number > 0 => {
                if !own.contains(number) {
                    own.push(*number);
                }
            }
            WrittenIssue::Number(_) => return None,
            WrittenIssue::Text(address) => {
                let (_, repository, number) = hosts.issue_at(address.trim())?;
                let issue = OtherIssue { repository, number };
                if !other.contains(&issue) {
                    other.push(issue);
                }
            }
        }
    }
    Some((own, other))
}

fn positive(digits: &str) -> Option<u32> {
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| digits.parse::<u32>().ok())
        .flatten()
        .filter(|number| *number > 0)
}

/// An issue as the map and the phone draw a node's issue line: its label as
/// its host writes it, the path of its repository when that is not the
/// project's, and its page, which none has while Hide has not read the
/// project's repository.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionIssue"))]
pub struct NodeIssue {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A node's issues as the map draws them, the project's own first: each
/// made by the unit of the host of its repository, and a number of a
/// project whose repository Hide has not read labelled as a reference from
/// before hosts and given no page.
pub(crate) fn node_issues(
    own: &[u32],
    other: &[OtherIssue],
    home: Option<Home<'_>>,
    hosts: CodeHosts,
) -> Vec<NodeIssue> {
    let owned = own.iter().map(|&number| match home {
        Some(home) => {
            let issue = crate::code_host::issue(home.host.unit(), home.repository.clone(), number);
            NodeIssue {
                label: issue.label,
                repository: None,
                url: Some(issue.url),
            }
        }
        None => NodeIssue {
            label: hosts.before_hosts().issue_label(number),
            repository: None,
            url: None,
        },
    });
    let others = other.iter().map(|issue| match hosts.of(&issue.repository) {
        Some(host) => {
            let made = crate::code_host::issue(host.unit(), issue.repository.clone(), issue.number);
            NodeIssue {
                label: made.label,
                repository: Some(issue.repository.path.clone()),
                url: Some(made.url),
            }
        }
        None => NodeIssue {
            label: hosts.before_hosts().issue_label(issue.number),
            repository: Some(issue.repository.path.clone()),
            url: None,
        },
    });
    owned.chain(others).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTS: CodeHosts = CodeHosts::STANDARD;

    fn home(stored: &str) -> (Host, RepositoryRef) {
        HOSTS.repository(stored).unwrap()
    }

    fn text(value: &str) -> WrittenIssue {
        WrittenIssue::Text(value.to_owned())
    }

    fn admitted(written: WrittenIssue, at: Option<&(Host, RepositoryRef)>) -> Option<WrittenIssue> {
        admissible(
            &written,
            at.map(|(host, repository)| Home {
                host: *host,
                repository,
            }),
            HOSTS,
        )
    }

    #[test]
    fn a_number_or_hash_number_is_the_projects_own_issue_with_or_without_its_repository() {
        let github = home("acme/app");
        for written in [
            WrittenIssue::Number(12),
            text("12"),
            text("#12"),
            text(" #12 "),
        ] {
            assert_eq!(
                admitted(written.clone(), Some(&github)),
                Some(WrittenIssue::Number(12))
            );
            assert_eq!(admitted(written, None), Some(WrittenIssue::Number(12)));
        }
        for refused in [
            WrittenIssue::Number(0),
            text("#0"),
            text("#"),
            text("#12a"),
            text("issue 12"),
            text(""),
        ] {
            assert_eq!(
                admitted(refused.clone(), Some(&github)),
                None,
                "{refused:?}"
            );
        }
    }

    #[test]
    fn another_repository_is_placed_on_the_projects_host_and_server() {
        let github = home("acme/app");
        assert_eq!(
            admitted(text("with-hide/ui#12"), Some(&github)),
            Some(text("https://github.com/with-hide/ui/issues/12"))
        );
        // The project's own repository written in full is its own number,
        // in any letter case its host folds.
        assert_eq!(
            admitted(text("Acme/App#12"), Some(&github)),
            Some(WrittenIssue::Number(12))
        );
        // GitHub names a repository by owner and name alone.
        assert_eq!(admitted(text("group/sub/repo#12"), Some(&github)), None);
        let enterprise = home("ghe.example.com/acme/app");
        assert_eq!(
            admitted(text("tools/ci#3"), Some(&enterprise)),
            Some(text("https://ghe.example.com/tools/ci/issues/3"))
        );
        let gitlab = home("gitlab.com/acme/billing");
        assert_eq!(
            admitted(text("acme/platform/api#7"), Some(&gitlab)),
            Some(text("https://gitlab.com/acme/platform/api/-/issues/7"))
        );
        // Without the project's repository there is no host to place it on.
        assert_eq!(admitted(text("with-hide/ui#12"), None), None);
    }

    #[test]
    fn an_address_is_placed_by_the_host_that_reads_it_and_one_none_reads_is_refused() {
        let github = home("acme/app");
        assert_eq!(
            admitted(
                text("https://gitlab.com/acme/billing/-/issues/7"),
                Some(&github)
            ),
            Some(text("https://gitlab.com/acme/billing/-/issues/7"))
        );
        assert_eq!(
            admitted(
                text("https://github.com/acme/app/issues/12#issuecomment-1"),
                Some(&github)
            ),
            Some(WrittenIssue::Number(12))
        );
        assert_eq!(
            admitted(
                text("https://git.acme.dev/acme/app/-/issues/3"),
                Some(&github)
            ),
            None
        );
        assert_eq!(
            admitted(text("https://github.com/acme/app/pull/12"), Some(&github)),
            None
        );
    }

    #[test]
    fn placed_issues_keep_their_order_once_each_and_refuse_an_unplaced_text() {
        let written = [
            WrittenIssue::Number(12),
            text("https://github.com/with-hide/ui/issues/4"),
            WrittenIssue::Number(9),
            WrittenIssue::Number(12),
            text("https://github.com/with-hide/ui/issues/4"),
        ];
        let (own, other) = placed(&written, HOSTS).unwrap();
        assert_eq!(own, vec![12, 9]);
        assert_eq!(
            other
                .iter()
                .map(|issue| (issue.repository.path.as_str(), issue.number))
                .collect::<Vec<_>>(),
            vec![("with-hide/ui", 4)]
        );
        assert_eq!(
            placed(&[text("#12")], HOSTS),
            None,
            "a text the runtime did not place"
        );
        assert_eq!(placed(&[WrittenIssue::Number(0)], HOSTS), None);
    }

    #[test]
    fn the_map_names_each_issue_by_its_hosts_unit_and_links_only_what_it_can_place() {
        let gitlab = home("gitlab.com/acme/billing");
        let other = OtherIssue {
            repository: HOSTS.repository("with-hide/ui").unwrap().1,
            number: 4,
        };
        let drawn = node_issues(
            &[7],
            std::slice::from_ref(&other),
            Some(Home {
                host: gitlab.0,
                repository: &gitlab.1,
            }),
            HOSTS,
        );
        assert_eq!(
            drawn,
            vec![
                NodeIssue {
                    label: "#7".into(),
                    repository: None,
                    url: Some("https://gitlab.com/acme/billing/-/issues/7".into()),
                },
                NodeIssue {
                    label: "#4".into(),
                    repository: Some("with-hide/ui".into()),
                    url: Some("https://github.com/with-hide/ui/issues/4".into()),
                },
            ]
        );
        assert_eq!(
            node_issues(&[7], &[], None, HOSTS),
            vec![NodeIssue {
                label: "#7".into(),
                repository: None,
                url: None,
            }]
        );
    }
}
