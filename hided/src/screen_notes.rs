//! What `hided` tells the desktop host about its screen requests
//! (mission-156 takeover): where each was asked, how its thread's question
//! settled, and which questions went with a host that quit.
//!
//! A host call blocks, so none runs on the core's owner thread or on the
//! `hide app` request that opened the request: one thread owns every note,
//! in the order they came, and tries a note again until the host answers it
//! or the host that holds its request no longer runs here (review S6). A
//! withdrawal reads which hosts run when it runs, never when it was asked
//! for, so a host that registered meanwhile keeps its questions (review S7).
//! At most `MAX_WAITING` notes wait for a host; past it the oldest is
//! dropped and logged (review O5).

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::{Value, json};

use crate::browser_control::BrowserControl;
use crate::core::CoreHandle;

/// The desktop host's path for a screen request's news
/// (`desktop/src/main/ask/physical/`, `SCREEN_PATH`).
const SCREEN_PATH: &str = "/app-screen";
/// The host answers a note at once; the wait only bounds a stuck window.
const NOTE_TIMEOUT: Duration = Duration::from_secs(5);
const NOTE_ANSWER_BYTES: u64 = 1024;
/// How often notes a host did not answer are tried again.
const RETRY_EVERY: Duration = Duration::from_secs(1);
/// Notes waiting for a host that did not answer.
const MAX_WAITING: usize = 32;
/// Jobs handed in and not yet taken by the thread.
const MAX_QUEUED: usize = 64;

enum Job {
    Note { id: String, body: Value },
    Withdraw,
}

/// The one owner of the notes to the desktop host; cloning shares it.
pub struct ScreenNotes {
    jobs: Option<SyncSender<Job>>,
}

impl ScreenNotes {
    /// Starts the notes' thread. It holds the core weakly, so it ends with
    /// the daemon once every sender is gone.
    pub fn start(control: Arc<BrowserControl>, core: Weak<CoreHandle>) -> Arc<Self> {
        let (jobs, taken) = std::sync::mpsc::sync_channel(MAX_QUEUED);
        let spawned = std::thread::Builder::new()
            .name("screen-notes".into())
            .spawn(move || run(&taken, &control, &core));
        if spawned.is_err() {
            hide_core::diagnostic!(json!({
                "component": "ask_act",
                "kind": "app.screen_notes_unavailable",
            }));
        }
        Arc::new(Self {
            jobs: spawned.ok().map(|_| jobs),
        })
    }

    /// Request `id` was asked on its thread (`thread`), in the mini alone
    /// (`mini`), or could not be asked at all (`failed`).
    pub fn asked(&self, id: &str, asked: &str) {
        self.hand(Job::Note {
            id: id.to_owned(),
            body: json!({"id": id, "asked": asked}),
        });
    }

    /// How a screen question settled (`Core::on_screen_answer`): the host
    /// runs the step on an allow and drops it otherwise; a request it no
    /// longer holds reaches the thread's conversation as expired.
    pub fn answer(&self, answer: &hide_core::ScreenAnswer) {
        self.hand(Job::Note {
            id: answer.id.clone(),
            body: json!({"id": answer.id, "thread": answer.thread, "answer": {"allow": answer.allow, "how": answer.how}}),
        });
    }

    /// A desktop host registered or released: questions whose host
    /// instance no longer runs here leave Needs You and the phone.
    pub fn withdraw(&self) {
        self.hand(Job::Withdraw);
    }

    fn hand(&self, job: Job) {
        let id = match &job {
            Job::Note { id, .. } => Some(id.clone()),
            Job::Withdraw => None,
        };
        let handed = self.jobs.as_ref().map(|jobs| jobs.try_send(job));
        if !matches!(handed, Some(Ok(()))) {
            hide_core::diagnostic!(json!({
                "component": "ask_act",
                "kind": "app.screen_note_dropped",
                "request": id,
                "full": matches!(handed, Some(Err(TrySendError::Full(_)))),
            }));
        }
    }
}

fn run(taken: &Receiver<Job>, control: &BrowserControl, core: &Weak<CoreHandle>) {
    let mut waiting: VecDeque<(String, Value)> = VecDeque::new();
    loop {
        let job = if waiting.is_empty() {
            taken.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            taken.recv_timeout(RETRY_EVERY)
        };
        match job {
            Ok(Job::Note { id, body }) => {
                if waiting.len() >= MAX_WAITING
                    && let Some((oldest, _)) = waiting.pop_front()
                {
                    lost(&oldest, "full");
                }
                waiting.push_back((id, body));
            }
            Ok(Job::Withdraw) => {
                let Some(core) = core.upgrade() else { return };
                core.desk_withdraw_screen_asks(control.owner_marks());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let owners = control.owners();
        waiting.retain(|(id, body)| {
            if !host_of(id).is_some_and(|pid| owners.contains(&pid)) {
                lost(id, "host_gone");
                return false;
            }
            control
                .host_call(SCREEN_PATH, body, NOTE_TIMEOUT, NOTE_ANSWER_BYTES)
                .is_err()
        });
    }
}

/// The process id a request id names (`s-<pid>-…`, `Takeover` in the host).
fn host_of(id: &str) -> Option<i32> {
    id.strip_prefix("s-")?.split_once('-')?.0.parse().ok()
}

fn lost(id: &str, why: &str) {
    hide_core::diagnostic!(json!({
        "component": "ask_act",
        "kind": "app.screen_note_lost",
        "request": id,
        "why": why,
    }));
}

#[cfg(test)]
mod tests {
    use super::host_of;

    #[test]
    fn a_request_names_the_host_process_that_holds_it() {
        assert_eq!(host_of("s-41-mxq1"), Some(41));
        assert_eq!(host_of("p-1"), None);
        assert_eq!(host_of("s-x-1"), None);
    }
}
