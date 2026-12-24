//! What Desk's agent opens for the operator with `hide file open` and
//! `hide browser open`: the file, or the page, goes in front of the desk of
//! the thread whose seat asked (PRD desk-own-desk D-13, B35; operator
//! decision 2026-12-04), as a press in that thread opens it. Whether the desk
//! is drawn is the window's: a window showing that thread's desk shows it for
//! the open (`desk_view.opened`), and one on another screen or another thread
//! moves nothing. With no screen attached it lands behind the desk's tab in
//! front, as nobody sees it come, and the desk stays as folded as it was when
//! one is back. `hide diff open` is refused Desk: Desk's desk has no diff
//! tab, and the core reads a diff only for the checkout in front
//! (`changes_request`).
//!
//! A file, and an HTML file opened as its page (a `file:` address), is
//! checked as an agent's `file_open` is: it must sit inside a checkout Hide
//! shows on a connected machine, by whole path segments, and that checkout's
//! own host reads it there (`ActionSource::read`) before it opens, so a link
//! out of the checkout or a missing file is refused before anything moves;
//! the page then loads from that checkout on its machine. A page at any
//! other address loads on the core's machine, where Desk runs, as an address
//! the operator types on Desk's desk does. Either is Desk's agent's open for
//! the operator to look at, as its file is, and no agent drives it.
//!
//! A file outside every project Hide shows, on any machine, is a file of the
//! core's machine, where Desk runs: the desktop window there grants it, or
//! hided itself with no window open, as a pane agent's outside file is,
//! and the core receives the grant alone (`open_external`) and puts it on the
//! thread's desk as that outside file's tab.

use std::collections::VecDeque;

use crate::runtime::Runtime;
use crate::runtime::desk::views::PageRefused;
use crate::runtime::workspace_control::{DESK_REFUSAL, outside_file_refused, path_within};
use crate::view_layout::{ExternalFile, ExternalKind};
use crate::workspace_control::{
    Action, ActionMaterial, ActionPreparation, ActionResult, ActionSource, Context, Refusal,
};

/// The requests whose answers are kept; an older one asked again opens
/// the file again, which brings its tab in front as before.
const OPENS_ANSWERED: usize = 16;

/// The answers to the recent opens, each with the caller and the open that
/// made it.
#[derive(Default)]
pub(super) struct DeskOpens {
    answered: VecDeque<Answered>,
}

/// One open's answer, kept by the request that made it: Desk's agent on its
/// machine, in its grant, and what it opened.
struct Answered {
    device_id: String,
    grant: u64,
    action: Action,
    answer: ActionResult,
}

/// `hide diff open` from Desk: Desk's desk has no diff tab.
const DIFF_UNSUPPORTED: Refusal = Refusal {
    reason: "desk_diff_unsupported",
    next_action: "Desk's desk shows files, not diffs: open the changed file with hide file open <path>",
};

const OUTSIDE_PROJECTS: Refusal = Refusal {
    reason: "desk_file_outside_project",
    next_action: "Desk shows files of the projects Hide shows; give the path of a file inside one",
};

const AMBIGUOUS_DEVICE: Refusal = Refusal {
    reason: "desk_file_ambiguous_device",
    next_action: "Projects on two machines hold this path; ask the session that made the file to open it from its own pane",
};

const CHECKOUT_UNAVAILABLE: Refusal = Refusal {
    reason: "host_unavailable",
    next_action: "Reconnect the machine that holds the project and retry",
};

const INVALID_ADDRESS: Refusal = Refusal {
    reason: "invalid_address",
    next_action: "Use an http or https address, or the absolute path of an HTML file inside a project Hide shows",
};

/// A file Desk's desk did not take after its host read it.
const FILE_REFUSED: Refusal = Refusal {
    reason: "desk_open_refused",
    next_action: "Desk's desk could not take it (no room, or it could not be read); ask the operator to close a tab, then open it again",
};

/// A page Desk's desk did not take, by its own reason: Desk's agent reads
/// it here, and the operator's window shows nothing for it, since the
/// operator did not ask (design principle 13); the core's log has it. A full
/// desk is no reason: the tab looked at longest ago leaves to make room.
fn page_refused(refused: PageRefused) -> Refusal {
    Refusal {
        reason: refused.reason,
        next_action: "Desk's desk did not take the page; tell the operator it was refused and why",
    }
}

/// What Desk's agent asks to show the operator.
enum Shown<'a> {
    /// `hide file open`: the file, in the app's file view.
    File(&'a str),
    /// `hide browser open` of an HTML file (a `file:` address): its page,
    /// with the address's query or fragment.
    FilePage(String, &'a str),
    /// `hide browser open` of any other address: its page.
    Address(&'a str),
    /// A file outside every project, which the window on the core's machine
    /// granted: an HTML file as its page, any other in its viewer.
    Outside(ExternalFile),
}

impl Shown<'_> {
    /// The file a checkout's host reads before it opens; an address and an
    /// outside file, which the window read, have none.
    fn path(&self) -> Option<&str> {
        match self {
            Self::File(path) => Some(*path),
            Self::FilePage(path, _) => Some(path.as_str()),
            Self::Address(_) | Self::Outside(_) => None,
        }
    }

    /// Whether the open is a page, whose answer names its display and load.
    fn page(&self) -> bool {
        match self {
            Self::File(_) => false,
            Self::FilePage(..) | Self::Address(_) => true,
            Self::Outside(file) => file.kind == ExternalKind::Html,
        }
    }
}

/// What `action` shows, or the refusal for any other Workspace action. A
/// page's own new target or area is a window gateway's, never Desk's.
fn shown_of(action: &Action) -> Result<Shown<'_>, Refusal> {
    match action {
        // An HTML file opens as its page unless the agent asked for its
        // source, as every open of it does (`view_layout::page_of_file`).
        Action::OpenFile { path, source } => {
            Ok(match crate::view_layout::page_of_file(path, *source) {
                Some(_) => Shown::FilePage(path.clone(), ""),
                None => Shown::File(path),
            })
        }
        Action::OpenBrowser {
            url,
            area_id: None,
            new_target: false,
        } => {
            if !crate::view_layout::browser_address(url) {
                return Err(INVALID_ADDRESS);
            }
            if !hide_platform::path::is_file_url(url) {
                return Ok(Shown::Address(url));
            }
            hide_platform::path::from_file_url(url)
                .map(|(path, suffix)| Shown::FilePage(path, suffix))
                .ok_or(INVALID_ADDRESS)
        }
        Action::OpenExternal { grant, name, kind } => ExternalFile::admitted(grant, name, *kind)
            .map(Shown::Outside)
            .map_err(|_| outside_file_refused()),
        Action::OpenDiff { .. } => Err(DIFF_UNSUPPORTED),
        _ => Err(DESK_REFUSAL),
    }
}

/// The checkout that holds `path`: the deepest registered one on its
/// machine, and the one machine whose projects hold it.
struct Target {
    device_id: String,
    workspace_id: String,
    checkout_id: String,
    root: String,
}

impl Runtime {
    /// The checkout of a connected machine whose folder holds `path`, the
    /// deepest on each machine. A path two machines' projects hold is
    /// refused rather than read as either: the same folder on two machines
    /// is two files. A path only a machine that is not connected holds is
    /// that machine's, refused until it is back: hided leaves a path under
    /// any machine's project to the core, so it is never this one's outside
    /// file.
    fn desk_open_target(&self, path: &str) -> Result<Target, Refusal> {
        if !hide_platform::path::is_wire_absolute(path) {
            return Err(Refusal {
                reason: "invalid_path",
                next_action: "Give the file's absolute path and retry",
            });
        }
        let mut found: Vec<Target> = Vec::new();
        let mut held_offline = false;
        for workspace in self.catalog_workspaces() {
            let connected = self.workspace_connected(&workspace.device_id);
            for checkout in &workspace.checkouts {
                let root = checkout.path.trim_end_matches('/');
                if root.is_empty() || !path_within(path, root) {
                    continue;
                }
                if !connected {
                    held_offline = true;
                    continue;
                }
                match found
                    .iter_mut()
                    .find(|target| target.device_id == workspace.device_id)
                {
                    Some(best) if best.root.trim_end_matches('/').len() >= root.len() => {}
                    Some(best) => {
                        best.workspace_id.clone_from(&workspace.id);
                        best.checkout_id.clone_from(&checkout.id);
                        best.root.clone_from(&checkout.path);
                    }
                    None => found.push(Target {
                        device_id: workspace.device_id.clone(),
                        workspace_id: workspace.id.clone(),
                        checkout_id: checkout.id.clone(),
                        root: checkout.path.clone(),
                    }),
                }
            }
        }
        match found.len() {
            0 if held_offline => Err(CHECKOUT_UNAVAILABLE),
            0 => Err(OUTSIDE_PROJECTS),
            1 => Ok(found.remove(0)),
            _ => Err(AMBIGUOUS_DEVICE),
        }
    }

    /// The answer to an open: a file's names the open (`desk-open-<n>`), a
    /// page's its display and load, which `hide browser open` prints.
    fn desk_open_result(&self, request_id: &str, page: Option<(String, u64)>) -> ActionResult {
        let (view_id, load) = match page {
            Some((display, load)) => (display, Some(load)),
            None => (format!("desk-open-{}", self.desk.views_opened), None),
        };
        ActionResult {
            context: crate::desk::desk_context(self.node.as_str()),
            request_id: request_id.to_owned(),
            changed: true,
            view_id,
            area_id: None,
            load,
        }
    }

    /// The read that checks Desk's open on its checkout's host, nothing for
    /// an address, or the answer an open with the same request id already
    /// has.
    pub(in crate::runtime) fn desk_prepare_open(
        &mut self,
        device_id: &str,
        grant: u64,
        expected: &Context,
        request_id: &str,
        action: &Action,
    ) -> Result<ActionPreparation, Refusal> {
        self.desk_open_caller(device_id, grant, expected)?;
        let shown = shown_of(action)?;
        if let Some(answer) = self.desk_open_by_request(device_id, grant, request_id, action) {
            return Ok(ActionPreparation::Cached(answer));
        }
        let Some(path) = shown.path() else {
            return Ok(ActionPreparation::Ready);
        };
        let target = self.desk_open_target(path)?;
        let local = target.device_id == self.node.as_str();
        let (root, channel) = self
            .document_source(&target.workspace_id, &target.checkout_id)
            .map_err(|_| CHECKOUT_UNAVAILABLE)?;
        let checkout = (target.workspace_id, target.checkout_id);
        Ok(ActionPreparation::Read(match shown {
            Shown::File(_) => {
                ActionSource::file(root, checkout, channel, path.to_owned(), false, local)
            }
            _ => ActionSource::browser(root, checkout, channel, path.to_owned(), local),
        }))
    }

    /// Opens Desk's file or page in front of Desk's desk once its host has
    /// read the file, if any. The same request id asked again answers the
    /// open already made.
    /// The turn under way in the seat holding `grant` carries `file` on its
    /// reply, once, the newest [`crate::model::DESK_REPLY_FILES`] kept (PRD
    /// external-connections B15); an open outside a turn carries nothing.
    fn desk_turn_carries(&mut self, grant: u64, file: crate::model::DeskReplyFile) {
        let Some(thread) = self
            .desk
            .seats
            .granted(grant)
            .and_then(|seat| self.desk_seat_thread(seat))
        else {
            return;
        };
        let carried = self.desk_turn_keep(thread, |kept| {
            kept.files.retain(|kept| *kept != file);
            kept.files.push(file);
            if kept.files.len() > crate::model::DESK_REPLY_FILES {
                kept.files.remove(0);
            }
        });
        if carried {
            self.desk.threads.save_body(thread);
        }
    }

    pub(in crate::runtime) fn desk_commit_open(
        &mut self,
        device_id: &str,
        grant: u64,
        expected: &Context,
        request_id: &str,
        action: &Action,
        material: Result<Option<ActionMaterial>, Refusal>,
    ) -> Result<ActionResult, Refusal> {
        self.desk_open_caller(device_id, grant, expected)?;
        let shown = shown_of(action)?;
        if let Some(answer) = self.desk_open_by_request(device_id, grant, request_id, action) {
            return answer;
        }
        let material = material?;
        // The catalog may have moved while the host read the file.
        let read = match shown.path() {
            Some(path) => Some((
                self.desk_open_target(path)?,
                material.ok_or(CHECKOUT_UNAVAILABLE)?,
            )),
            None => None,
        };
        if !self.desk_views_on() {
            return Err(Refusal {
                reason: "desk_off",
                next_action: "Desk is switched off; the operator turns it on in Settings",
            });
        }
        let device = read.as_ref().map(|(target, _)| target.device_id.clone());
        let worked_in = read.as_ref().map(|(target, _)| target.workspace_id.clone());
        // A file its reply carries, read where it is (PRD external-connections
        // B15).
        let carried = match (&shown, &read) {
            (Shown::File(_), Some((target, material))) => Some(crate::model::DeskReplyFile {
                device: target.device_id.clone(),
                root: target.root.clone(),
                path: material.path.clone(),
            }),
            _ => None,
        };
        // It lands on the desk of the thread whose seat asked, the room's
        // when no thread sits there (operator decision 2026-12-04). A refusal
        // is the agent's to read, and neither counts as an open nor stands
        // for this request, so asking again once there is room opens.
        let thread = self.desk_grant_thread(grant);
        let slot = crate::desk::DeskSlot::of_thread(thread);
        let key = self.desk_key(slot);
        let kept = (!self.ui_attached).then(|| self.keep_front(&key));
        let view = match (&shown, read) {
            (Shown::File(_), Some((target, material))) => self
                .desk_open_read_file(&key, &target.workspace_id, &target.checkout_id, material)
                .ok_or(FILE_REFUSED),
            // The page of the file its host read, by its real path in the
            // checkout, loading from that checkout on its machine.
            (Shown::FilePage(_, suffix), Some((target, material))) => self
                .desk_place_file_page(
                    key.clone(),
                    &target.workspace_id,
                    &target.checkout_id,
                    Some(&target.device_id),
                    &material.path,
                    suffix,
                )
                .map_err(page_refused),
            (Shown::Address(url), _) => self
                .desk_place_page(key.clone(), url, None)
                .map_err(page_refused),
            (Shown::Outside(file), _) => self
                .desk_place_outside(&key, file.clone())
                .map_err(|_| FILE_REFUSED),
            // A file's open always has its host's read (`Shown::path`).
            (_, None) => Err(CHECKOUT_UNAVAILABLE),
        };
        if let Some(kept) = kept {
            self.restore_front(kept);
        }
        let view = view?;
        // The View it landed in is Desk's agent's open, for the operator to
        // look at (한눈에), as a pane agent's open marks its View.
        let opener = self.desk_opener(thread);
        self.stamp_view_opener(&key, &view, Some(opener));
        if matches!(shown, Shown::Outside(_)) {
            self.mark_outside_agent_opened(&key, &view);
        }
        self.mark_view_unseen(&key, &view);
        // The thread worked in the project whose checkout holds the file or
        // page its bot opened, recorded once; an address names no project
        // (operator decision 2026-12-04).
        if let (Some(thread), Some(project)) = (thread, worked_in.as_deref()) {
            self.desk_thread_worked_in(thread, project);
        }
        if let Some(file) = carried {
            self.desk_turn_carries(grant, file);
        }
        self.note_desk_agent_open(slot);
        let page = shown.page().then(|| {
            let load = self
                .desk_views_at(&key)
                .and_then(|layout| layout.display(&view))
                .map_or(0, |display| display.load);
            (view, load)
        });
        let answer = self.desk_open_result(request_id, page);
        let answered = &mut self.desk.opens.answered;
        if answered.len() >= OPENS_ANSWERED {
            answered.pop_front();
        }
        answered.push_back(Answered {
            device_id: device_id.to_owned(),
            grant,
            action: action.clone(),
            answer: answer.clone(),
        });
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.open",
            "open": self.desk.views_opened,
            "page": shown.page(),
            "outside": matches!(shown, Shown::Outside(_)),
            "device": device,
        }));
        Ok(answer)
    }

    fn desk_open_caller(
        &self,
        device_id: &str,
        grant: u64,
        expected: &Context,
    ) -> Result<(), Refusal> {
        let (context, _) = self.desk_authority(device_id, grant).map_err(|_| Refusal {
            reason: "desk_not_running",
            next_action: "Desk's agent is not running; the operator starts it in Desk",
        })?;
        if context != *expected {
            return Err(DESK_REFUSAL);
        }
        Ok(())
    }

    /// The answer the same caller's open with `request_id` already has, or
    /// its refusal when that request opened something else, as a pane's
    /// action with a reused request id is refused.
    fn desk_open_by_request(
        &self,
        device_id: &str,
        grant: u64,
        request_id: &str,
        action: &Action,
    ) -> Option<Result<ActionResult, Refusal>> {
        let kept = self.desk.opens.answered.iter().find(|kept| {
            kept.device_id == device_id
                && kept.grant == grant
                && kept.answer.request_id == request_id
        })?;
        Some(if kept.action == *action {
            Ok(kept.answer.clone())
        } else {
            Err(Refusal {
                reason: "request_id_reused",
                next_action: "Use a new request ID for a different action",
            })
        })
    }
}
