//! What `hided` tells the desktop host about its screen requests
//! (mission-156 takeover): where each was asked, how its thread's question
//! settled, and which questions went with a host that quit.
//!
//! A host call blocks, so none runs on the core's owner thread or on the
//! `hide app` request that opened the request: one thread owns every note,
//! in the order they came, and tries a note again every second until the
//! host answers it or the host that holds its request no longer runs here,
//! when the host's questions go with it (review S6). It keeps one note per
//! request, the newest, an answer never giving way to a late note of where
//! the request was asked, and drops none: at most `MAX_ASKED` notes of where
//! a request was asked wait, past which a new request is refused and its
//! question taken down, while an answer, one per request asked, is always
//! taken (review O5). A host that answers that it does not hold a request it was told
//! was asked ended it, so that question goes too (review S5). A withdrawal
//! reads which hosts run when it runs, and takes only questions asked
//! before that read, so a host that registered meanwhile keeps its own
//! (review S7). A host that lets its requests go while it runs on, as Ask
//! with a hotkey turned off does, names them (`EndedAsks`), and their
//! questions go the same way.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Weak};
use std::time::Duration;

use hide_core::recover::Resident;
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
/// Notes of where a request was asked that may wait at once, far past what
/// running hosts hold (four requests each); past it a new request is
/// refused rather than any note dropped (review O5). An answer is never
/// refused: there is at most one for each request asked.
pub const MAX_ASKED: usize = 64;

enum Job {
    Note { id: String, body: Value },
    Withdraw,
    Ended(Vec<String>),
}

/// The screen requests a running desktop host let go of by itself.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndedAsks {
    pub owner_pid: i32,
    pub ids: Vec<String>,
}

impl EndedAsks {
    /// The host's own requests among them: it ends no other host's.
    fn own(&self) -> Vec<String> {
        self.ids
            .iter()
            .filter(|id| host_of(id) == Some(self.owner_pid))
            .cloned()
            .collect()
    }
}

/// The one owner of the notes to the desktop host.
pub struct ScreenNotes {
    jobs: Option<Sender<Job>>,
    /// Notes of where a request was asked, handed in and not yet delivered or replaced.
    asked: Arc<AtomicUsize>,
    /// A withdrawal waits to run: the next registration or release adds none.
    withdrawing: Arc<AtomicBool>,
}

impl ScreenNotes {
    /// Starts the notes' thread. It holds the core weakly, so it ends with
    /// the daemon once every sender is gone.
    pub fn start(control: Arc<BrowserControl>, core: Weak<CoreHandle>) -> Arc<Self> {
        let (jobs, taken) = std::sync::mpsc::channel();
        let asked = Arc::new(AtomicUsize::new(0));
        let withdrawing = Arc::new(AtomicBool::new(false));
        let counts = (Arc::clone(&asked), Arc::clone(&withdrawing));
        // Kept outside the run, so the notes still waiting survive a panic.
        let mut waiting = VecDeque::new();
        let spawned = Resident::spawn("screen-notes", move || {
            run(&taken, &control, &core, &counts, &mut waiting);
        });
        if spawned.is_err() {
            hide_core::diagnostic!(json!({
                "component": "ask_act",
                "kind": "app.screen_notes_unavailable",
            }));
        }
        Arc::new(Self {
            jobs: spawned.ok().map(|_| jobs),
            asked,
            withdrawing,
        })
    }

    /// Request `id` was asked on its thread (`thread`), in the mini alone
    /// (`mini`), or could not be asked at all (`failed`). False, logged,
    /// when `MAX_ASKED` such notes already wait: the caller takes the
    /// request's question down and tells its agent it could not be asked.
    pub fn asked(&self, id: &str, asked: &str) -> bool {
        if !admit(&self.asked) {
            hide_core::diagnostic!(json!({
                "component": "ask_act",
                "kind": "app.screen_asked_refused",
                "request": id,
            }));
            return false;
        }
        self.hand(Job::Note {
            id: id.to_owned(),
            body: json!({"id": id, "asked": asked}),
        })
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
    /// instance no longer runs here leave Needs You and the phone. One
    /// withdrawal waits at a time; it reads the hosts when it runs.
    pub fn withdraw(&self) {
        if !self.withdrawing.swap(true, Ordering::SeqCst) {
            self.hand(Job::Withdraw);
        }
    }

    /// A running host let its own requests go: their questions leave Needs
    /// You and the phone, as ones it says it no longer holds do.
    pub fn ended(&self, asks: &EndedAsks) {
        let ids = asks.own();
        if !ids.is_empty() {
            self.hand(Job::Ended(ids));
        }
    }

    fn hand(&self, job: Job) -> bool {
        let id = match &job {
            Job::Note { id, .. } => Some(id.clone()),
            Job::Withdraw | Job::Ended(_) => None,
        };
        let handed = self
            .jobs
            .as_ref()
            .is_some_and(|jobs| jobs.send(job).is_ok());
        if !handed {
            hide_core::diagnostic!(json!({
                "component": "ask_act",
                "kind": "app.screen_note_unsent",
                "request": id,
            }));
        }
        handed
    }
}

fn run(
    taken: &Receiver<Job>,
    control: &BrowserControl,
    core: &Weak<CoreHandle>,
    (asked, withdrawing): &(Arc<AtomicUsize>, Arc<AtomicBool>),
    waiting: &mut VecDeque<(String, Value)>,
) {
    let asked_left = |body: &Value| {
        if body.get("asked").is_some() {
            asked.fetch_sub(1, Ordering::SeqCst);
        }
    };
    loop {
        let job = if waiting.is_empty() {
            taken.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            taken.recv_timeout(RETRY_EVERY)
        };
        let Some(core) = core.upgrade() else { return };
        match job {
            Ok(Job::Note { id, body }) => {
                if let Some(gone) = keep(waiting, id, body) {
                    asked_left(&gone);
                }
            }
            Ok(Job::Withdraw) => {
                withdrawing.store(false, Ordering::SeqCst);
                let before = hide_core::links::now_ms();
                core.desk_withdraw_screen_asks(control.owner_marks(), before);
            }
            Ok(Job::Ended(ids)) => {
                for id in ids {
                    core.desk_withdraw_screen_ask(id);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let owners = control.owners();
        for _ in 0..waiting.len() {
            let Some((id, body)) = waiting.pop_front() else {
                break;
            };
            // Uncounted while it is out of the line: a panic below gives this
            // one note up, and its place with it.
            asked_left(&body);
            let done = if !host_of(&id).is_some_and(|pid| owners.contains(&pid)) {
                // Its host went; the withdrawal its release asked for takes its question.
                lost(&id, "host_gone");
                true
            } else {
                match control.host_call(SCREEN_PATH, &body, NOTE_TIMEOUT, NOTE_ANSWER_BYTES) {
                    Err(_) => false,
                    Ok(answer) => {
                        // The host no longer holds a request it was told was asked, or the
                        // thread could not be asked: no question of it may wait.
                        if body.get("asked").is_some()
                            && (answer["known"] != true || body["asked"] == "failed")
                        {
                            core.desk_withdraw_screen_ask(id.clone());
                        }
                        true
                    }
                }
            };
            if !done {
                if body.get("asked").is_some() {
                    asked.fetch_add(1, Ordering::SeqCst);
                }
                waiting.push_back((id, body));
            }
        }
    }
}

/// Takes one more note of where a request was asked, unless `MAX_ASKED` wait.
fn admit(held: &AtomicUsize) -> bool {
    held.try_update(Ordering::SeqCst, Ordering::SeqCst, |now| {
        (now < MAX_ASKED).then_some(now + 1)
    })
    .is_ok()
}

/// Keeps one note per request, the newest, except that where a request was
/// asked never takes the place of how it was answered, which the host needs
/// to end it (review S6: the answer can come before the note of where it was
/// asked). Nothing is dropped: the note it leaves out or replaces is
/// returned, so its count can go.
fn keep(waiting: &mut VecDeque<(String, Value)>, id: String, body: Value) -> Option<Value> {
    let answer = |body: &Value| body.get("answer").is_some();
    if let Some(at) = waiting.iter().position(|(held, _)| *held == id) {
        if answer(&waiting[at].1) && !answer(&body) {
            return Some(body);
        }
        let (_, gone) = waiting.remove(at)?;
        waiting.push_back((id, body));
        return Some(gone);
    }
    waiting.push_back((id, body));
    None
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
    use super::{EndedAsks, MAX_ASKED, admit, host_of, keep};
    use serde_json::json;
    use std::collections::VecDeque;

    /// Review S6: an answer that has not reached the host yet is never
    /// replaced by the late note of where its request was asked, and a newer
    /// answer still takes an older one's place; review O5: nothing kept is
    /// dropped, and the note left out or replaced is handed back to count.
    #[test]
    fn an_answer_outlives_a_late_note_of_where_it_was_asked() {
        let mut waiting = VecDeque::new();
        let asked = json!({"id": "s-1-a", "asked": "thread"});
        assert_eq!(keep(&mut waiting, "s-1-a".into(), asked.clone()), None);
        let answer = json!({"id": "s-1-a", "answer": {"allow": true}});
        assert_eq!(
            keep(&mut waiting, "s-1-a".into(), answer),
            Some(asked.clone())
        );
        assert_eq!(
            keep(&mut waiting, "s-1-a".into(), asked.clone()),
            Some(asked)
        );
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].1["answer"]["allow"], true);
        let newer = json!({"id": "s-1-a", "answer": {"allow": false}});
        assert!(keep(&mut waiting, "s-1-a".into(), newer).is_some());
        assert_eq!(waiting[0].1["answer"]["allow"], false);
    }

    /// Review O5: past `MAX_ASKED` notes of where a request was asked, a new
    /// one is refused (its request with it), and one leaving makes room.
    #[test]
    fn a_full_line_refuses_a_new_request_not_an_answer() {
        let held = std::sync::atomic::AtomicUsize::new(0);
        assert!((0..MAX_ASKED).all(|_| admit(&held)));
        assert!(!admit(&held));
        held.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        assert!(admit(&held));
    }

    #[test]
    fn a_host_ends_only_its_own_requests() {
        let asks = EndedAsks {
            owner_pid: 41,
            ids: ["s-41-a", "s-4-b", "p-1", "s-41-c"]
                .map(str::to_owned)
                .into(),
        };
        assert_eq!(asks.own(), ["s-41-a", "s-41-c"]);
    }

    #[test]
    fn a_request_names_the_host_process_that_holds_it() {
        assert_eq!(host_of("s-41-mxq1"), Some(41));
        assert_eq!(host_of("p-1"), None);
        assert_eq!(host_of("s-x-1"), None);
    }
}
