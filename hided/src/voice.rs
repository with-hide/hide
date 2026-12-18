//! Dictation for this machine's windows (`hide_voice`,
//! `contracts/hided-ws.schema.json` `voice`).
//!
//! A window streams its microphone here and gets text back phrase by
//! phrase. The transcription runs on this machine's engine thread, never on
//! the socket's task and never under the core's lock, and the core never
//! hears of it. [`Dictation`] is the daemon's one service; each connection
//! that dictates holds a [`Connection`], which owns that connection's
//! session, so the connection's end cancels it and frees what it held.
//! Another machine's view of this one sends none of these kinds (its class
//! is `OwnWindow`): the daemon of the machine that shows the view serves
//! them on its own (`remote_screen::join_view`), so the computer whose
//! window has the microphone is the one that transcribes.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hide_voice::{Event, Failure, ModelState, StartRefusal, Voice};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

/// The client event kinds this module answers.
pub(crate) const KINDS: [&str; 5] = [
    "voice_model_read",
    "voice_model_download",
    "voice_start",
    "voice_stop",
    "voice_cancel",
];

/// The `type` of an audio frame's header.
const AUDIO: &str = "voice_audio";

/// The longest session id a window may choose.
const MAX_SESSION_ID: usize = 64;

/// How many of a session's results may wait for its connection to send
/// them; the engine waits for room past it, so a slow socket slows the
/// engine rather than piling results up.
const WAITING_RESULTS: usize = 32;

/// The daemon's dictation service and where its model stands.
pub struct Dictation {
    voice: Voice,
    model: watch::Sender<ModelState>,
}

impl Dictation {
    /// The service with its model in `hide_kit::layout::voice_models` under
    /// `home`.
    /// A test's own model file (`HIDE_TEST_VOICE_MODEL`, with its size)
    /// takes the pinned model's place, ready as it is.
    pub fn new(home: &Path, test_model: Option<(PathBuf, u64)>) -> Arc<Self> {
        let (model, _) = watch::channel(ModelState::Missing);
        let told = model.clone();
        let voice = match test_model {
            Some((path, size)) => Voice::over(hide_voice::ModelStore::fixed(path, size)),
            None => Voice::new(hide_kit::layout::voice_models(home), move |state| {
                log_model(state);
                told.send_replace(state);
            }),
        };
        Self::around(voice, model)
    }

    /// The service over `voice`, whose model's listener tells `model`.
    fn around(voice: Voice, model: watch::Sender<ModelState>) -> Arc<Self> {
        model.send_replace(voice.models().state());
        Arc::new(Self { voice, model })
    }

    /// A connection's dictation, whose frames it sends itself.
    pub fn connection(self: &Arc<Self>) -> Connection {
        let (results_tx, results) = mpsc::channel(WAITING_RESULTS);
        Connection {
            dictation: Arc::clone(self),
            results_tx,
            results,
            session: None,
            ended: None,
            model: None,
        }
    }

    fn model_frame(&self) -> String {
        model_frame(*self.model.borrow(), self.voice.models().spec().size)
    }
}

/// One connection's dictation: its session while it runs, the session that
/// just ended, whose late audio and stop are dropped, and whether it
/// follows the model's state.
pub struct Connection {
    dictation: Arc<Dictation>,
    results_tx: mpsc::Sender<(String, Event)>,
    results: mpsc::Receiver<(String, Event)>,
    session: Option<(String, hide_voice::Session)>,
    ended: Option<String>,
    model: Option<watch::Receiver<ModelState>>,
}

impl Connection {
    /// Answers a voice event of `kind`; what to send this connection now.
    pub fn event(&mut self, kind: &str, payload: &Value) -> Vec<String> {
        match kind {
            "voice_model_read" => {
                self.follow_model();
                vec![self.dictation.model_frame()]
            }
            "voice_model_download" => {
                self.follow_model();
                self.dictation.voice.models().download();
                vec![self.dictation.model_frame()]
            }
            "voice_start" => self.start(payload).err().into_iter().collect(),
            "voice_stop" | "voice_cancel" => {
                let Ok(SessionPayload { session }) = SessionPayload::deserialize(payload) else {
                    return vec![error_frame(None, "invalid_request")];
                };
                if !valid_id(&session) {
                    return vec![error_frame(None, "invalid_request")];
                }
                match self.session.take() {
                    Some((id, running)) if id == session => {
                        if kind == "voice_stop" {
                            running.stop();
                        } else {
                            running.cancel();
                            log_ended(&id, "cancelled");
                        }
                        self.ended = Some(id);
                        Vec::new()
                    }
                    other => {
                        self.session = other;
                        if self.ended.as_deref() == Some(session.as_str()) {
                            Vec::new()
                        } else {
                            vec![error_frame(Some(&session), "unknown_session")]
                        }
                    }
                }
            }
            _ => vec![error_frame(None, "invalid_request")],
        }
    }

    /// Takes a binary frame when it is a session's audio, answering what to
    /// send; `None` when it is not this module's.
    pub fn audio(&mut self, header: &Value, bytes: &[u8]) -> Option<Vec<String>> {
        if header.get("type").and_then(Value::as_str) != Some(AUDIO) {
            return None;
        }
        let Some(session) = header.get("session").and_then(Value::as_str) else {
            return Some(vec![error_frame(None, "invalid_request")]);
        };
        let Some((id, running)) = self.session.as_mut().filter(|(id, _)| id == session) else {
            if self.ended.as_deref() == Some(session) {
                return Some(Vec::new());
            }
            return Some(vec![error_frame(Some(session), "unknown_session")]);
        };
        match running.audio(bytes) {
            Ok(hide_voice::Heard::Listening) => Some(Vec::new()),
            Ok(hide_voice::Heard::Capped) => {
                // Its final follows from the engine; this connection keeps
                // nothing of it but its id, for its late audio.
                let id = id.clone();
                self.session = None;
                self.ended = Some(id);
                Some(Vec::new())
            }
            Err(hide_voice::InvalidAudio) => {
                Some(vec![error_frame(Some(session), "invalid_request")])
            }
        }
    }

    /// The next frame this connection's dictation has to send: a result of
    /// its session, or a change of the model's state once it follows it.
    /// Safe to drop before it finishes, as a `select!` branch.
    pub async fn next(&mut self) -> String {
        tokio::select! {
            Some((session, event)) = self.results.recv() => self.result(&session, event),
            state = changed(&mut self.model) => {
                model_frame(state, self.dictation.voice.models().spec().size)
            }
        }
    }

    fn follow_model(&mut self) {
        if self.model.is_none() {
            let mut model = self.dictation.model.subscribe();
            model.mark_unchanged();
            self.model = Some(model);
        }
    }

    fn start(&mut self, payload: &Value) -> Result<(), String> {
        let start =
            StartPayload::deserialize(payload).map_err(|_| error_frame(None, "invalid_request"))?;
        if !valid_id(&start.session) {
            return Err(error_frame(None, "invalid_request"));
        }
        let language = match start.language.as_deref() {
            None => None,
            Some(code) => Some(
                hide_voice::language(code)
                    .ok_or_else(|| error_frame(Some(&start.session), "invalid_request"))?,
            ),
        };
        if self.session.is_some() {
            return Err(error_frame(Some(&start.session), "busy"));
        }
        let results = self.results_tx.clone();
        let id = start.session.clone();
        // The engine's thread waits here for room, never a socket's task.
        let sink = Box::new(move |event| results.blocking_send((id.clone(), event)).is_ok());
        match self.dictation.voice.start(language, sink) {
            Ok(running) => {
                hide_core::diagnostic!(json!({
                    "component": "voice", "kind": "voice.started",
                    "session": start.session, "language": language,
                }));
                self.session = Some((start.session, running));
                Ok(())
            }
            Err(refusal) => {
                let reason = match refusal {
                    StartRefusal::Busy => "busy",
                    StartRefusal::ModelMissing => "model_missing",
                    StartRefusal::CpuUnsupported => "cpu_unsupported",
                    StartRefusal::EngineUnavailable => "model_failed",
                };
                hide_core::diagnostic!(json!({
                    "component": "voice", "kind": "voice.start_refused",
                    "session": start.session, "reason": reason,
                }));
                Err(error_frame(Some(&start.session), reason))
            }
        }
    }

    /// A result of `session` as the frame that says it; an ended session is
    /// let go.
    fn result(&mut self, session: &str, event: Event) -> String {
        let ends = matches!(event, Event::Final { .. } | Event::Failed(_));
        if ends {
            if self.session.as_ref().is_some_and(|(id, _)| id == session) {
                self.session = None;
            }
            self.ended = Some(session.to_owned());
        }
        match event {
            Event::Phrase { index, text } => frame(
                "voice_phrase",
                json!({"session": session, "index": index, "text": text}),
            ),
            Event::UtteranceEnd => frame("voice_utterance_end", json!({"session": session})),
            Event::Final { text, capped } => {
                log_ended(session, if capped { "capped" } else { "stopped" });
                frame(
                    "voice_final",
                    json!({"session": session, "text": text, "capped": capped}),
                )
            }
            Event::Failed(failure) => {
                let reason = match failure {
                    Failure::ModelFailed => "model_failed",
                    Failure::TranscribeFailed => "transcribe_failed",
                };
                log_ended(session, reason);
                error_frame(Some(session), reason)
            }
        }
    }
}

/// The model's next state once `model` follows it; never, while it does not.
async fn changed(model: &mut Option<watch::Receiver<ModelState>>) -> ModelState {
    if let Some(model) = model
        && model.changed().await.is_ok()
    {
        return *model.borrow_and_update();
    }
    std::future::pending().await
}

/// A text frame a desktop's view of another machine sent, answered here
/// when it is dictation (`remote_screen::join_view`); `None` for any other,
/// which goes on to the host. Only a frame that names a voice kind is
/// parsed, so the view's other frames pass untouched.
pub(crate) fn text_here(connection: &mut Connection, text: &str) -> Option<Vec<String>> {
    if !text.contains("\"voice_") {
        return None;
    }
    let event: Value = serde_json::from_str(text).ok()?;
    let kind = event.get("kind")?.as_str()?;
    KINDS
        .contains(&kind)
        .then(|| connection.event(kind, &event["payload"]))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartPayload {
    session: String,
    #[serde(default)]
    language: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionPayload {
    session: String,
}

fn valid_id(session: &str) -> bool {
    !session.is_empty() && session.len() <= MAX_SESSION_ID
}

fn frame(kind: &str, payload: Value) -> String {
    json!({"type": kind, "payload": payload}).to_string()
}

fn error_frame(session: Option<&str>, reason: &str) -> String {
    frame("voice_error", json!({"session": session, "reason": reason}))
}

fn model_frame(state: ModelState, size: u64) -> String {
    let (name, percent, reason) = match state {
        ModelState::Missing => ("missing", None, None),
        ModelState::Downloading { percent } => ("downloading", Some(percent), None),
        ModelState::Ready => ("ready", None, None),
        ModelState::Failed(failure) => ("failed", None, Some(failure.as_str())),
    };
    frame(
        "voice_model",
        json!({"state": name, "percent": percent, "reason": reason, "size_bytes": size}),
    )
}

/// A change of the model's state worth a line: a download's start, its
/// end and why it failed; never each percent.
fn log_model(state: ModelState) {
    let kind = match state {
        ModelState::Downloading { percent: 0 } => "voice.model_downloading",
        ModelState::Downloading { .. } => return,
        ModelState::Ready => "voice.model_ready",
        ModelState::Missing => "voice.model_missing",
        ModelState::Failed(_) => "voice.model_failed",
    };
    let reason = match state {
        ModelState::Failed(failure) => Some(failure.as_str()),
        _ => None::<&str>,
    };
    hide_core::diagnostic!(json!({"component": "voice", "kind": kind, "reason": reason}));
}

/// A session's end, by its id and why; never what was said.
fn log_ended(session: &str, how: &str) {
    hide_core::diagnostic!(json!({
        "component": "voice", "kind": "voice.ended", "session": session, "how": how,
    }));
}

#[cfg(test)]
mod tests;
