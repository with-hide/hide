//! `hide checkout remove` through the built command and a real daemon, with
//! no window open: nothing watches the repository then, so what the command
//! answers for is the core's last read of it unless it reads again.

use super::Terminal;
use super::host_env;
use super::remote_view::{changed_project, in_checkout};
use std::path::Path;

fn git(folder: &Path, args: &[&str]) {
    let ran = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

/// A reviewer's day: the checkout of a review is removed, made again at the
/// same path for the next round and removed again. The second answer used to
/// be the first one's, with the folder left where it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_checkout_made_again_at_a_removed_path_is_removed_again() {
    let root = crate::fixtures::fixture_root("cr");
    let env = host_env(root.path());
    let project = changed_project(&env);
    let _running = hided::start_daemon(env).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let review = project.with_file_name("review");
    let path = review.to_str().unwrap();

    for round in ["first", "second", "third, on another commit"] {
        git(&project, &["worktree", "add", "-q", "--detach", path]);
        if round.starts_with("third") {
            git(&review, &["commit", "-q", "--allow-empty", "-m", "a try"]);
        }
        let ran = in_checkout(&host, &project, &["checkout", "remove", path]);
        assert!(ran.ok, "{round}: {}", ran.text());
        assert!(!review.exists(), "{round}: {}", ran.text());
    }
    // Asked once more with nothing made, the answer is the last one's.
    let again = in_checkout(&host, &project, &["checkout", "remove", path]);
    assert!(again.ok, "{}", again.text());
}
