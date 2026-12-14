//! What `hided` tells the desktop host about its screen requests
//! (mission-156 takeover): where each was asked, how its thread's question
//! settled, and which questions went with a host that quit.
//!
//! A host call blocks, so none runs on the core's owner thread or on the
//! `hide app` request that opened the request: one thread owns every note,
//! in the order they came, and tries a note again every second until the
//! host answers it or the host that holds its request no longer runs here,
//! when the host's questions go with it (review S6). It keeps one note per
//! request, the newest (an answer takes the place of where it was asked),
//! so what waits is bounded by the requests the running hosts hold (at most
//! four each, `MAX_ASKING` in the host): nothing a host still holds is
//! dropped. A host that answers that it does not hold a request it was told
//! was asked ended it, so that question goes too (review S5). A withdrawal
//! reads which hosts run when it runs, and takes only questions asked
//! before that read, so a host that registered meanwhile keeps its own
//! (review S7).

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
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

enum Job {
    Note { id: String, body: Value },
    Withdraw,
}

/// The one owner of the notes to the desktop host.
pub struct ScreenNotes {
    jobs: Option<Sender<Job>>,
}

impl ScreenNotes {
    /// Starts the notes' thread. It holds the core weakly, so it ends with
    /// the daemon once every sender is gone.
    pub fn start(control: Arc<BrowserControl>, core: Weak<CoreHandle>) -> Arc<Self> {
        let (jobs, taken) = std::sync::mpsc::channel();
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
        if !self
            .jobs
            .as_ref()
            .is_some_and(|jobs| jobs.send(job).is_ok())
        {
            hide_core::diagnostic!(json!({
                "component": "ask_act",
                "kind": "app.screen_note_unsent",
                "request": id,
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
        let Some(core) = core.upgrade() else { return };
        match job {
            Ok(Job::Note { id, body }) => {
                waiting.retain(|(held, _)| *held != id);
                waiting.push_back((id, body));
            }
            Ok(Job::Withdraw) => {
                let before = hide_core::links::now_ms();
                core.desk_withdraw_screen_asks(control.owner_marks(), before);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let owners = control.owners();
        waiting.retain(|(id, body)| {
            if !host_of(id).is_some_and(|pid| owners.contains(&pid)) {
                // Its host went; the withdrawal its release asked for takes its question.
                lost(id, "host_gone");
                return false;
            }
            match control.host_call(SCREEN_PATH, body, NOTE_TIMEOUT, NOTE_ANSWER_BYTES) {
                Err(_) => true,
                Ok(answer) => {
                    // The host no longer holds a request it was told was asked, or the
                    // thread could not be asked: no question of it may wait.
                    if body.get("asked").is_some()
                        && (answer["known"] != true || body["asked"] == "failed")
                    {
                        core.desk_withdraw_screen_ask(id.clone());
                    }
                    false
                }
            }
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
