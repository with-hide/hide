//! The changed lines of one file of a pull request, read when the operator
//! opens it (`CodeHost::changed_file`).
//!
//! GitHub answers a pull request's files a page at a time and names no head
//! for the page. Each file's address does, except a removed one's, so the
//! head is read from there, and asked for only when every file is removed.
//! It leaves `patch` out of a binary file and out of one past its diff
//! limits (500 KB or 20,000 lines of one file, 1 MB of all). A file past its
//! own limit still counts its changed lines; one past the limit of all
//! counts none, as a binary does, and only the card's count tells the two
//! apart (`ChangedFile::counted`).

use hide_node_link::gh::{is_commit, pr_file_arguments, pr_head_arguments};
use serde::Deserialize;

use super::{Where, gh_at};
use crate::code_host::{ChangedFile, ChangedFileFailure, ChangedLines};
use crate::model::ChangedFileStatus;
use crate::node_access::NodeLink;

/// The name git gives a file with nothing in it.
const EMPTY_BLOB: &str = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";

/// What `pr_file_arguments`' filter prints.
#[derive(Deserialize)]
struct Page {
    head: Option<String>,
    full: bool,
    file: Option<File>,
}

#[derive(Deserialize)]
struct File {
    status: String,
    previous_filename: Option<String>,
    /// The file's blob.
    sha: Option<String>,
    /// Its added and removed lines together.
    changes: u64,
    patch: Option<String>,
}

pub(super) fn read(
    node: &dyn NodeLink,
    repository: &str,
    number: u32,
    head: &str,
    path: &str,
) -> Result<ChangedFile, ChangedFileFailure> {
    let unread = ChangedFileFailure::Unread;
    let ask = |arguments: Option<Vec<String>>| {
        let arguments = arguments
            .ok_or_else(|| unread("the pull request's file cannot be named to gh".to_owned()))?;
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        gh_at(node, &Where::Repository(repository.to_owned()), &arguments)
            .map_err(|failure| unread(failure.reason))
    };
    let page: Page = serde_json::from_str(&ask(pr_file_arguments(repository, number, path))?)
        .map_err(|error| unread(format!("gh returned a file Hide could not read: {error}")))?;
    let at = match page.head.filter(|head| is_commit(head)) {
        Some(at) => at,
        None => ask(pr_head_arguments(repository, number))?
            .trim()
            .to_owned(),
    };
    if !is_commit(&at) {
        return Err(unread("gh returned no head commit".to_owned()));
    }
    if !at.eq_ignore_ascii_case(head) {
        return Err(ChangedFileFailure::HeadMoved);
    }
    match page.file {
        Some(file) => Ok(changed(file)),
        None if page.full => Err(ChangedFileFailure::PastReach),
        None => Err(ChangedFileFailure::Gone),
    }
}

fn changed(file: File) -> ChangedFile {
    let status = match file.status.as_str() {
        "added" | "copied" => ChangedFileStatus::Added,
        "removed" => ChangedFileStatus::Deleted,
        "renamed" => ChangedFileStatus::Renamed,
        _ => ChangedFileStatus::Modified,
    };
    let unchanged = status == ChangedFileStatus::Renamed
        || file.status == "changed"
        || file.sha.as_deref() == Some(EMPTY_BLOB);
    let lines = match file.patch {
        Some(patch) => ChangedLines::hunks(patch),
        None if file.changes > 0 => ChangedLines::LeftOut,
        None if unchanged => ChangedLines::hunks(String::new()),
        None => ChangedLines::Binary,
    };
    ChangedFile {
        status,
        previous: file
            .previous_filename
            .filter(|_| status == ChangedFileStatus::Renamed),
        // GitHub's answer does not say; the card judged it by the
        // repository's attributes.
        generated: false,
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_node_link::gh::{GhAnswer, allowed};
    use hide_node_link::protocol::Call;
    use std::sync::Mutex;

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    /// A node that answers the file's page and, asked for it, the head.
    struct Node {
        page: String,
        head: Option<&'static str>,
        asked: Mutex<usize>,
        /// The server every line has to name; none for github.com.
        server: Option<&'static str>,
    }

    impl NodeLink for Node {
        fn call(
            &self,
            call: Call,
            _timeout: std::time::Duration,
        ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
            let Call::Gh { args, .. } = call else {
                panic!("only gh is asked");
            };
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            assert!(allowed(&words), "a line the node runs: {words:?}");
            *self.asked.lock().unwrap() += 1;
            let named = words
                .windows(2)
                .find(|pair| pair[0] == "--hostname")
                .map(|pair| pair[1]);
            assert_eq!(named, self.server);
            let stdout = if words.last().unwrap().contains("/files?") {
                self.page.clone()
            } else {
                self.head.expect("the head is not asked for").to_owned()
            };
            Ok(serde_json::to_value(GhAnswer::Output { stdout })
                .unwrap()
                .into())
        }
    }

    fn asked(
        page: serde_json::Value,
        head: Option<&'static str>,
    ) -> Result<ChangedFile, ChangedFileFailure> {
        let node = Node {
            page: page.to_string(),
            head,
            asked: Mutex::new(0),
            server: None,
        };
        let read = read(&node, "acme/app", 12, HEAD, "src/a.rs");
        assert_eq!(*node.asked.lock().unwrap(), 1 + usize::from(head.is_some()));
        read
    }

    fn file(file: serde_json::Value) -> ChangedFile {
        asked(
            serde_json::json!({"head": HEAD, "full": false, "file": file}),
            None,
        )
        .unwrap()
    }

    /// The shapes are GitHub's own answers for with-hide/hide #4481, #4498,
    /// #4460 and #4482, read on 2026-12-25.
    #[test]
    fn a_files_lines_and_each_reason_there_are_none_are_told_apart() {
        let modified = file(serde_json::json!({
            "status": "modified", "previous_filename": null, "sha": "4a840bf", "changes": 2,
            "patch": "@@ -1 +1 @@\n-a\n+b",
        }));
        assert_eq!(modified.status, ChangedFileStatus::Modified);
        assert_eq!(
            modified.lines,
            ChangedLines::Hunks {
                text: "@@ -1 +1 @@\n-a\n+b".to_owned(),
                cut: false
            }
        );
        let renamed = file(serde_json::json!({
            "status": "renamed", "previous_filename": "src/old.rs", "sha": "ddd2445", "changes": 0,
            "patch": null,
        }));
        assert_eq!(
            (renamed.status, renamed.previous.as_deref()),
            (ChangedFileStatus::Renamed, Some("src/old.rs"))
        );
        let none = ChangedLines::Hunks {
            text: String::new(),
            cut: false,
        };
        assert_eq!(renamed.lines, none);
        let empty = file(serde_json::json!({
            "status": "added", "previous_filename": null, "sha": EMPTY_BLOB, "changes": 0, "patch": null,
        }));
        assert_eq!(
            (empty.status, empty.lines),
            (ChangedFileStatus::Added, none)
        );
        let binary = file(serde_json::json!({
            "status": "added", "previous_filename": null, "sha": "1e3b21b", "changes": 0, "patch": null,
        }));
        assert_eq!(binary.lines, ChangedLines::Binary);
        let large = file(serde_json::json!({
            "status": "modified", "previous_filename": null, "sha": "72090b5", "changes": 45624,
            "patch": null,
        }));
        assert_eq!(large.lines, ChangedLines::LeftOut);
    }

    /// A repository of a GitHub Enterprise server is read on that server.
    #[test]
    fn a_file_of_another_server_is_asked_there() {
        use crate::code_host::CodeHost;
        let node = Node {
            page: serde_json::json!({"head": HEAD, "full": false, "file": null}).to_string(),
            head: None,
            asked: Mutex::new(0),
            server: Some("ghe.example.com"),
        };
        let github = &crate::github::host::GITHUB;
        let repository = github.repository("ghe.example.com/acme/app").unwrap();
        assert_eq!(
            github.changed_file(&node, &repository, 12, HEAD, "src/a.rs"),
            Err(ChangedFileFailure::Gone)
        );
    }

    /// A page of removed files names no head, so it is asked for.
    #[test]
    fn a_removed_file_alone_is_checked_against_the_pull_requests_own_head() {
        let page = serde_json::json!({"head": null, "full": false, "file": {
            "status": "removed", "previous_filename": null, "sha": "ec6517a", "changes": 1,
            "patch": "@@ -1 +0,0 @@\n-a",
        }});
        let read = asked(page.clone(), Some(HEAD)).unwrap();
        assert_eq!(read.status, ChangedFileStatus::Deleted);
        assert_eq!(
            asked(page, Some("89abcdef0123456789abcdef0123456789abcdef")),
            Err(ChangedFileFailure::HeadMoved)
        );
    }

    #[test]
    fn a_moved_head_a_file_no_longer_changed_and_one_past_the_page_are_told_apart() {
        let moved = "89abcdef0123456789abcdef0123456789abcdef";
        let page = |head: &str, full: bool| {
            asked(
                serde_json::json!({"head": head, "full": full, "file": null}),
                None,
            )
        };
        assert_eq!(page(moved, false), Err(ChangedFileFailure::HeadMoved));
        assert_eq!(page(HEAD, false), Err(ChangedFileFailure::Gone));
        assert_eq!(page(HEAD, true), Err(ChangedFileFailure::PastReach));
    }

    #[test]
    fn lines_past_the_cap_stop_at_a_whole_line_and_say_so() {
        use hide_node_link::git::DIFF_BYTES;
        let long = format!("@@ -0,0 +1 @@\n{}", "+한글 한 줄\n".repeat(DIFF_BYTES / 10));
        let ChangedLines::Hunks { text, cut } = ChangedLines::hunks(long) else {
            panic!("hunks stay hunks");
        };
        assert!(cut && text.len() <= DIFF_BYTES);
        assert!(text.ends_with("+한글 한 줄\n"), "a whole last line");
    }
}
