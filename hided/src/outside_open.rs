//! An agent's `hide file open` or `hide browser open` of a file outside every
//! registered checkout (PRD outside-path-in-hide, extended to agents), Hide
//! Bot's agent's included. The core never holds such a path (AGENTS.md), so
//! hided, which has it from the agent's own command, hands it to the desktop
//! window on this machine, which grants it as it grants a file the operator
//! clicks, or with none open and a phone paired to see it grants it itself
//! (`OutsideFiles::grant`), and the core receives the grant alone in an
//! `open_external` action from the same caller. That action then takes the same prepare and commit
//! as any open, so its tab is recorded with its opener and waits for the
//! operator as theirs do; Desk's lands on its thread's desk.
//!
//! The path passes through here and is never logged. Once the core opened the
//! View as an agent's, where the file lies is kept in `outside_files.rs`, which
//! reads it for the screens that are not that window.

use std::path::PathBuf;
use std::sync::Arc;

use hide_core::workspace_control::{Action, ExternalKind};
use serde::Deserialize;
use serde_json::Value;

use crate::boundary::Boundary;
use crate::browser_control::{BrowserControl, Failure};
use crate::outside_files::{NotGranted, Opening as Here, OutsideFiles};

/// The file a caller's open names outside every registered checkout of this
/// machine, in its wire spelling, and whether it asks for a page; None for
/// any other action, and for a path written under a checkout, which the core
/// opens or refuses as before. A pane agent's path is its own machine's;
/// Desk's agent (`desk`) works across every connected machine, so a path
/// written under another machine's checkout is that machine's, and the core
/// places it there. The roots follow the core only while a window is open,
/// so a path no root holds brings them current (`catch_up`) once before it
/// is called outside.
pub(crate) fn outside_target(
    action: &Action,
    boundary: &Boundary,
    desk: bool,
    catch_up: impl FnOnce() -> bool,
) -> Option<(String, bool)> {
    let (path, page) = match action {
        // An HTML file opens as its page unless the caller asked for its
        // source, as a checkout's does (`view_layout::page_of_file`).
        Action::OpenFile { path, source } => {
            let path = hide_platform::path::to_wire(std::path::Path::new(path)).ok()?;
            let page = hide_core::page_of_file(&path, *source).is_some();
            (path, page)
        }
        // A page's own new target, bound to its area, is a gateway's and
        // never an outside file.
        Action::OpenBrowser {
            url,
            area_id: None,
            new_target: false,
        } => (hide_platform::path::from_file_url(url)?.0, true),
        _ => return None,
    };
    let held = || {
        boundary.written_under_root(&path) || (desk && boundary.written_under_device_root(&path))
    };
    if held() || (catch_up() && held()) {
        return None;
    }
    Some((path, page))
}

#[derive(Deserialize)]
struct Granted {
    id: String,
    name: String,
    kind: ExternalKind,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    Grant { grant: Granted },
    Refused { refused: String },
}

/// A granted file: the action that opens it, and who holds where it lies.
pub(crate) struct Opening {
    pub action: Action,
    pub place: Place,
}

pub(crate) enum Place {
    /// The window granted it: its grant, where it lies and its viewer, for
    /// `OutsideFiles::hold` once it opened; none for a path that did not
    /// resolve.
    Window(Option<(String, PathBuf, ExternalKind)>),
    /// hided granted it and holds the place already, kept through the open
    /// by this; and the grant it forgot to make room, whose tab is to close.
    Here(
        #[allow(dead_code, reason = "held for its drop")] Here,
        Option<String>,
    ),
}

const NO_WINDOW: Failure = (
    "outside_file_no_window",
    "Open the Hide desktop app on this computer and retry",
);

/// The `open_external` action for `path`, granted by this machine's desktop
/// window, or by hided itself when none is attached (`window`) and a paired
/// phone can see it (`phone`), or the refusal its caller acts on.
pub(crate) fn grant(
    control: &BrowserControl,
    files: &Arc<OutsideFiles>,
    path: &str,
    page: bool,
    window: impl Fn() -> bool,
    phone: impl FnOnce() -> bool,
) -> Result<Opening, Failure> {
    if !window() {
        if !phone() {
            return Err(NO_WINDOW);
        }
        match files.grant(path, page, window) {
            Ok(granted) => {
                return Ok(Opening {
                    action: Action::OpenExternal {
                        grant: granted.grant,
                        name: granted.name,
                        kind: granted.kind,
                    },
                    place: Place::Here(granted.opening, granted.forgot),
                });
            }
            Err(NotGranted::Because(reason)) => return Err(refusal(reason)),
            Err(NotGranted::WindowCame) => {}
        }
    }
    grant_in_window(control, path, page)
}

/// The grant of this machine's window. The links of `path` are
/// resolved here first (`/tmp` is one on macOS), so the file the window
/// judges is the one whose place is kept; a path that does not resolve goes
/// as it is written, for the window to say why.
fn grant_in_window(control: &BrowserControl, path: &str, page: bool) -> Result<Opening, Failure> {
    let real = hide_platform::path::from_wire(path)
        .ok()
        .and_then(|native| hide_platform::fs::identity::canonical(native).ok());
    let physical = real
        .as_deref()
        .and_then(|real| hide_platform::path::to_wire(real).ok());
    let answer: Value = control.external_open(physical.as_deref().unwrap_or(path), page)?;
    match serde_json::from_value::<Answer>(answer) {
        Ok(Answer::Grant { grant }) => Ok(Opening {
            place: Place::Window(real.map(|real| (grant.id.clone(), real, grant.kind))),
            action: Action::OpenExternal {
                grant: grant.id,
                name: grant.name,
                kind: grant.kind,
            },
        }),
        Ok(Answer::Refused { refused }) => Err(refusal(&refused)),
        Err(_) => Err(refusal("")),
    }
}

/// What the agent reads for the refusal `reason`, the window's or hided's.
fn refusal(reason: &str) -> Failure {
    match reason {
        "file_missing" => ("file_missing", "Check the path and retry"),
        "file_unavailable" => (
            "file_unavailable",
            "Check that the file is readable, then retry",
        ),
        "unsupported_kind" => (
            "unsupported_kind",
            "Open an HTML page, an image, a PDF, a video or a text file; Hide shows no folder, audio or program",
        ),
        "not_html" => ("not_html", "Use hide file open for a file that is not HTML"),
        // Rare since a tab not seen longest falls asleep for a new one; the
        // window shows the operator the same refusal.
        "outside_files_full" => (
            "outside_files_full",
            "Hide shows the operator that too many outside files are open; retry once they close an outside file's tab",
        ),
        // A folder macOS keeps from hided, which the app may read.
        "outside_file_no_window" => NO_WINDOW,
        "invalid_path" => ("invalid_path", "Use an absolute path and retry"),
        _ => (
            "browser_control_unavailable",
            "Reconnect the Hide desktop app and retry",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A boundary with one registered checkout, `home/repo`.
    fn rooted() -> (tempfile::TempDir, Boundary, String) {
        let home = tempfile::tempdir().unwrap();
        let repo = home.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let boundary = Boundary::new(home.path()).unwrap();
        boundary.set_roots(vec![crate::boundary::Root {
            workspace_id: "w".into(),
            checkout_id: "c".into(),
            path: repo.clone(),
        }]);
        let repo = hide_platform::path::to_wire(&repo).unwrap();
        (home, boundary, repo)
    }

    #[test]
    fn only_an_open_written_outside_every_checkout_goes_to_the_window() {
        let (_home, boundary, repo) = rooted();
        let outside = format!("{}/scratch/r.png", repo.trim_end_matches("/repo"));
        let file = |path: &str| Action::OpenFile {
            path: path.into(),
            source: false,
        };
        let page = |path: &str, area_id: Option<&str>| Action::OpenBrowser {
            url: hide_platform::path::to_file_url(path, ""),
            area_id: area_id.map(str::to_owned),
            new_target: false,
        };
        let target = |action: &Action| outside_target(action, &boundary, false, || false);
        assert_eq!(target(&file(&outside)), Some((outside.clone(), false)));
        assert_eq!(target(&page(&outside, None)), Some((outside.clone(), true)));
        // A checkout's own file, even one that is not there, stays the core's.
        assert_eq!(target(&file(&format!("{repo}/gone.png"))), None);
        assert_eq!(target(&page(&format!("{repo}/a.html"), None)), None);
        // A page's own target, a web address and a diff are never outside files.
        assert_eq!(target(&page(&outside, Some("a1"))), None);
        let web = Action::OpenBrowser {
            url: "https://example.test/".into(),
            area_id: None,
            new_target: false,
        };
        assert_eq!(target(&web), None);
        assert_eq!(
            target(&Action::OpenDiff {
                path: outside.clone()
            }),
            None
        );
        // The roots are brought current before a path is called outside.
        let mut caught_up = false;
        assert!(
            outside_target(&file(&outside), &boundary, false, || {
                caught_up = true;
                true
            })
            .is_some()
        );
        assert!(caught_up);
    }

    /// Desk's agent works across every connected machine: a path written
    /// under another machine's checkout is that machine's, which the core
    /// places there, while a pane agent's is its own machine's. A path outside
    /// every machine's checkouts goes to this machine's window for both.
    #[test]
    fn desks_path_under_another_machines_checkout_stays_the_cores() {
        let (_home, boundary, repo) = rooted();
        let home = repo.trim_end_matches("/repo").to_owned();
        boundary.set_device_roots(vec![crate::boundary::DeviceRoot {
            device_id: "laptop".into(),
            path: format!("{home}/far/proj"),
        }]);
        let file = |path: &str| Action::OpenFile {
            path: path.into(),
            source: false,
        };
        let on_device = format!("{home}/far/proj/out/r.html");
        assert_eq!(
            outside_target(&file(&on_device), &boundary, false, || false),
            Some((on_device.clone(), true)),
            "a pane agent's path is its own machine's"
        );
        assert_eq!(
            outside_target(&file(&on_device), &boundary, true, || false),
            None
        );
        // A sibling whose name only starts with the device's root is outside it.
        let sibling = format!("{home}/far/project/r.html");
        assert_eq!(
            outside_target(&file(&sibling), &boundary, true, || false),
            Some((sibling, true))
        );
        let outside = format!("{home}/scratch/r.png");
        assert_eq!(
            outside_target(&file(&outside), &boundary, true, || false),
            Some((outside, false))
        );
        assert_eq!(
            outside_target(&file(&format!("{repo}/a.html")), &boundary, true, || false),
            None,
            "this machine's checkout stays the core's"
        );
    }

    #[test]
    fn a_window_answer_becomes_a_grant_or_a_named_refusal() {
        let granted: Answer = serde_json::from_value(serde_json::json!({
            "grant": {"id": "a".repeat(32), "name": "r.png", "kind": "image"}
        }))
        .unwrap();
        assert!(matches!(granted, Answer::Grant { grant } if grant.kind == ExternalKind::Image));
        for reason in [
            "file_missing",
            "file_unavailable",
            "unsupported_kind",
            "not_html",
            "outside_files_full",
            "outside_file_no_window",
        ] {
            assert_eq!(refusal(reason).0, reason);
        }
        assert_eq!(refusal("something new").0, "browser_control_unavailable");
    }
}
