//! Dictation for this machine's windows (`hide_voice`,
//! `contracts/hided-ws.schema.json` `voice`).
//!
//! A window streams its microphone here and gets text back phrase by
//! phrase. The transcription runs on this machine's engine thread, never on
//! the socket's task and never under the core's lock, and the core hears
//! only that words came out ([`Used`]), never them. [`Dictation`] is the daemon's one service; each connection
//! that dictates holds a [`Connection`], which owns that connection's
//! session, so the connection's end cancels it and frees what it held.
//! Another machine's view of this one sends none of these kinds (its class
//! is `OwnWindow`): the daemon of the machine that shows the view serves
//! them on its own (`remote_screen::join_view`), so the computer whose
//! window has the microphone is the one that transcribes. A phone's sound
//! comes in its own session's messages (`mobile::dictation`), over the same
//! [`Connection`].

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use hide_voice::{Event, Failure, ModelState, StartRefusal, Voice};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

/// The client event kinds this module answers.
pub(crate) const KINDS: [&str; 7] = [
    "voice_model_read",
    "voice_model_warm",
    "voice_model_download",
    "voice_model_download_cancel",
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

/// What the daemon calls when a session's words came out as text: it tells
/// the core voice was used (`hide_feature_used:voice`), nothing of the words.
pub type Used = Box<dyn Fn() + Send + Sync>;

/// The daemon's dictation service and where its model stands.
pub struct Dictation {
    voice: Voice,
    model: watch::Sender<ModelState>,
    used: Used,
}

impl Dictation {
    /// The service with its model in `hide_kit::layout::voice_models` under
    /// `home`.
    /// A test's own model file (`HIDE_TEST_VOICE_MODEL`, with its size)
    /// takes the pinned model's place, ready as it is.
    pub fn new(home: &Path, test_model: Option<(PathBuf, u64)>, used: Used) -> Arc<Self> {
        // The engine's notes, never what was said: the backend it started on,
        // model load/unload lifecycle, and each phrase's audio length, word count and latency.
        hide_voice::report_to(|note| hide_core::diagnostic!(note_record(note)));
        let (model, _) = watch::channel(ModelState::Missing);
        let told = model.clone();
        let listener = move |state| {
            log_model(state);
            told.send_replace(state);
        };
        let voice = match test_model {
            Some((path, size)) => {
                // The SHA-256 pin is off: said once, for whoever reads why a
                // daemon dictated with another model.
                hide_core::diagnostic!(json!({
                    "component": "voice", "kind": "voice.test_model",
                    "path": path.display().to_string(), "size": size,
                }));
                Voice::over(hide_voice::ModelStore::fixed(path, size, listener))
            }
            None => Voice::new(hide_kit::layout::voice_models(home), listener),
        };
        Self::around(voice, model, used)
    }

    /// The service over `voice`, whose model's listener tells `model`.
    fn around(voice: Voice, model: watch::Sender<ModelState>, used: Used) -> Arc<Self> {
        model.send_replace(voice.models().state());
        Arc::new(Self { voice, model, used })
    }

    /// A connection's dictation, whose frames it sends itself.
    pub fn connection(self: &Arc<Self>) -> Connection {
        let (results_tx, results) = mpsc::channel(WAITING_RESULTS);
        Connection {
            dictation: Arc::clone(self),
            results_tx,
            results,
            held: None,
            starts: 0,
            ended: None,
            model: None,
        }
    }

    fn model_frame(&self) -> String {
        model_frame(*self.model.borrow(), self.voice.models().spec().size)
    }
}

/// One connection's dictation: its session until that session's last
/// frame, the session that just ended, whose late audio and stop are
/// dropped, and whether it follows the model's state.
pub struct Connection {
    dictation: Arc<Dictation>,
    results_tx: mpsc::Sender<(u64, Event)>,
    results: mpsc::Receiver<(u64, Event)>,
    held: Option<Held>,
    /// The sessions this connection started, which number each one's
    /// results: a result of a session it let go is dropped, whatever id
    /// the window gave it.
    starts: u64,
    ended: Option<String>,
    model: Option<watch::Receiver<ModelState>>,
}

/// The session a connection holds, from its start to its last frame.
struct Held {
    number: u64,
    id: String,
    session: hide_voice::Session,
    /// When `voice_stop` arrived, for logging stop-to-final latency.
    stopped_at: Option<Instant>,
}

impl Connection {
    /// Answers a voice event of `kind`; what to send this connection now.
    pub fn event(&mut self, kind: &str, payload: &Value) -> Vec<String> {
        match kind {
            "voice_model_read" | "voice_model_download" | "voice_model_download_cancel" => {
                // A processor the engine cannot run on gets no model to
                // download.
                if !self.dictation.voice.runs_here() {
                    return vec![error_frame(None, Reason::CpuUnsupported)];
                }
                self.follow_model();
                if kind == "voice_model_download" {
                    self.dictation.voice.models().download();
                } else if kind == "voice_model_download_cancel" {
                    self.dictation.voice.models().stop_download();
                }
                vec![self.dictation.model_frame()]
            }
            "voice_model_warm" => {
                // Silent best-effort pre-load on composer focus; the engine skips
                // missing models, unsupported CPUs, active sessions and duplicates.
                self.dictation.voice.warm();
                Vec::new()
            }
            "voice_start" => self.start(payload).err().into_iter().collect(),
            "voice_stop" | "voice_cancel" => {
                let Ok(SessionPayload { session }) = SessionPayload::deserialize(payload) else {
                    return vec![error_frame(None, Reason::InvalidRequest)];
                };
                if !valid_id(&session) {
                    return vec![error_frame(None, Reason::InvalidRequest)];
                }
                if !self.held.as_ref().is_some_and(|held| held.id == session) {
                    if self.ended.as_deref() == Some(session.as_str()) {
                        return Vec::new();
                    }
                    return vec![error_frame(Some(&session), Reason::UnknownSession)];
                }
                if kind == "voice_cancel" {
                    // Its results still on their way are dropped with it.
                    self.let_go();
                    log_ended(&session, "cancelled", None);
                    return Vec::new();
                }
                let stopped = self.held.as_mut().map(|held| {
                    held.stopped_at.get_or_insert_with(Instant::now);
                    held.session.stop()
                });
                match stopped {
                    Some(Err(hide_voice::AudioError::EngineGone)) => self.engine_gone(&session),
                    _ => Vec::new(),
                }
            }
            _ => vec![error_frame(None, Reason::InvalidRequest)],
        }
    }

    /// Takes a binary frame when it is a session's audio, answering what to
    /// send; `None` when it is not this module's.
    pub fn audio(&mut self, header: &Value, bytes: &[u8]) -> Option<Vec<String>> {
        if header.get("type").and_then(Value::as_str) != Some(AUDIO) {
            return None;
        }
        let Some(session) = header.get("session").and_then(Value::as_str) else {
            return Some(vec![error_frame(None, Reason::InvalidRequest)]);
        };
        let Some(held) = self.held.as_mut().filter(|held| held.id == session) else {
            if self.ended.as_deref() == Some(session) {
                return Some(Vec::new());
            }
            return Some(vec![error_frame(Some(session), Reason::UnknownSession)]);
        };
        // Audio sent before the window read of its stop or its cap is
        // dropped by the session itself.
        Some(match held.session.audio(bytes) {
            Ok(_) => Vec::new(),
            Err(hide_voice::AudioError::Invalid) => {
                vec![error_frame(Some(session), Reason::InvalidRequest)]
            }
            Err(hide_voice::AudioError::EngineGone) => self.engine_gone(session),
        })
    }

    /// The next frame this connection's dictation has to send: a result of
    /// its session, or a change of the model's state once it follows it.
    /// Safe to drop before it finishes, as a `select!` branch.
    pub async fn next(&mut self) -> String {
        loop {
            tokio::select! {
                Some((number, event)) = self.results.recv() => {
                    if let Some(frame) = self.result(number, event) {
                        return frame;
                    }
                }
                state = changed(&mut self.model) => {
                    return model_frame(state, self.dictation.voice.models().spec().size);
                }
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

    /// Lets this connection's session go, which cancels it unless its last
    /// event came.
    fn let_go(&mut self) {
        if let Some(held) = self.held.take() {
            self.ended = Some(held.id);
        }
    }

    /// The engine ended on a failure the session learned of by sending to
    /// it: the session is over.
    fn engine_gone(&mut self, session: &str) -> Vec<String> {
        self.let_go();
        log_ended(session, Reason::TranscribeFailed.as_str(), None);
        vec![error_frame(Some(session), Reason::TranscribeFailed)]
    }

    fn start(&mut self, payload: &Value) -> Result<(), String> {
        let start = StartPayload::deserialize(payload)
            .map_err(|_| error_frame(None, Reason::InvalidRequest))?;
        if !valid_id(&start.session) {
            return Err(error_frame(None, Reason::InvalidRequest));
        }
        let language = match start.language.as_deref() {
            None => None,
            Some(code) => Some(
                hide_voice::language(code)
                    .ok_or_else(|| error_frame(Some(&start.session), Reason::InvalidRequest))?,
            ),
        };
        if self.held.is_some() {
            return Err(error_frame(Some(&start.session), Reason::Busy));
        }
        self.starts += 1;
        let number = self.starts;
        let results = self.results_tx.clone();
        // The engine's thread waits here for room, never a socket's task.
        let sink = Box::new(move |event| results.blocking_send((number, event)).is_ok());
        match self.dictation.voice.start(language, sink) {
            Ok(session) => {
                hide_core::diagnostic!(json!({
                    "component": "voice", "kind": "voice.started",
                    "session": start.session, "language": language,
                }));
                self.held = Some(Held {
                    number,
                    id: start.session,
                    session,
                    stopped_at: None,
                });
                Ok(())
            }
            Err(refusal) => {
                let reason = Reason::refused(refusal);
                hide_core::diagnostic!(json!({
                    "component": "voice", "kind": "voice.start_refused",
                    "session": start.session, "reason": reason.as_str(),
                }));
                Err(error_frame(Some(&start.session), reason))
            }
        }
    }

    /// A result as the frame that says it, for the session this connection
    /// holds; `None` for a session it let go. A last event lets the session
    /// go.
    fn result(&mut self, number: u64, event: Event) -> Option<String> {
        let held = self.held.as_ref().filter(|held| held.number == number)?;
        let session = held.id.clone();
        let stop_ms = held
            .stopped_at
            .map(|at| at.elapsed().as_millis().min(u64::MAX as u128) as u64);
        if matches!(event, Event::Final { .. } | Event::Failed(_)) {
            self.let_go();
        }
        Some(match event {
            Event::Phrase {
                index,
                text,
                start_ms,
                end_ms,
            } => frame(
                "voice_phrase",
                json!({"session": session, "index": index, "text": text, "start_ms": start_ms, "end_ms": end_ms}),
            ),
            Event::UtteranceEnd => frame("voice_utterance_end", json!({"session": session})),
            Event::Final { text, capped } => {
                log_ended(&session, if capped { "capped" } else { "stopped" }, stop_ms);
                if !text.trim().is_empty() {
                    (self.dictation.used)();
                }
                frame(
                    "voice_final",
                    json!({"session": session, "text": text, "capped": capped}),
                )
            }
            Event::Failed(failure) => {
                let reason = Reason::failed(failure);
                log_ended(&session, reason.as_str(), None);
                error_frame(Some(&session), reason)
            }
        })
    }
}

/// Why a voice event failed, as `voiceError.reason` names it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Reason {
    Busy,
    ModelMissing,
    ModelFailed,
    CpuUnsupported,
    InvalidRequest,
    UnknownSession,
    TranscribeFailed,
    AudioStalled,
}

impl Reason {
    #[cfg(test)]
    const ALL: [Self; 8] = [
        Self::Busy,
        Self::ModelMissing,
        Self::ModelFailed,
        Self::CpuUnsupported,
        Self::InvalidRequest,
        Self::UnknownSession,
        Self::TranscribeFailed,
        Self::AudioStalled,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::ModelMissing => "model_missing",
            Self::ModelFailed => "model_failed",
            Self::CpuUnsupported => "cpu_unsupported",
            Self::InvalidRequest => "invalid_request",
            Self::UnknownSession => "unknown_session",
            Self::TranscribeFailed => "transcribe_failed",
            Self::AudioStalled => "audio_stalled",
        }
    }

    fn refused(refusal: StartRefusal) -> Self {
        match refusal {
            StartRefusal::Busy => Self::Busy,
            StartRefusal::ModelMissing => Self::ModelMissing,
            StartRefusal::CpuUnsupported => Self::CpuUnsupported,
            StartRefusal::EngineUnavailable => Self::ModelFailed,
        }
    }

    fn failed(failure: Failure) -> Self {
        match failure {
            Failure::ModelFailed => Self::ModelFailed,
            Failure::TranscribeFailed => Self::TranscribeFailed,
            Failure::AudioStalled => Self::AudioStalled,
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

fn error_frame(session: Option<&str>, reason: Reason) -> String {
    frame(
        "voice_error",
        json!({"session": session, "reason": reason.as_str()}),
    )
}

fn model_frame(state: ModelState, size: u64) -> String {
    let (name, percent, reason) = match state {
        ModelState::Missing => ("missing", None, None),
        ModelState::Downloading { percent } => ("downloading", Some(percent), None),
        ModelState::Ready => ("ready", None, None),
        ModelState::Loading => ("loading", None, None),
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
        ModelState::Downloading { .. } | ModelState::Loading => return,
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

/// Formats an engine [`hide_voice::Note`] for the diagnostic log, never containing spoken words.
fn note_record(note: hide_voice::Note) -> Value {
    match note {
        hide_voice::Note::Backend { lines } => json!({
            "component": "voice", "kind": "voice.backend", "lines": lines,
        }),
        hide_voice::Note::ModelLoaded { load_ms } => json!({
            "component": "voice", "kind": "voice.model_loaded", "load_ms": load_ms,
        }),
        hide_voice::Note::ModelLoadFailed { load_ms } => json!({
            "component": "voice", "kind": "voice.model_load_failed", "load_ms": load_ms,
        }),
        hide_voice::Note::ModelUnloaded { idle_ms } => json!({
            "component": "voice", "kind": "voice.model_unloaded", "idle_ms": idle_ms,
        }),
        hide_voice::Note::Phrase {
            session,
            millis,
            words,
            transcribe_ms,
            wait_ms,
        } => json!({
            "component": "voice", "kind": "voice.phrase", "engine_session": session,
            "millis": millis, "words": words,
            "transcribe_ms": transcribe_ms, "wait_ms": wait_ms,
        }),
    }
}

/// Formats a session's end for the diagnostic log, by its id, why, and stop-to-final latency when stopped; never what was said.
fn ended_record(session: &str, how: &str, stop_ms: Option<u64>) -> Value {
    json!({
        "component": "voice", "kind": "voice.ended", "session": session, "how": how,
        "stop_ms": stop_ms,
    })
}

/// A session's end, by its id, why, and stop-to-final latency when stopped; never what was said.
fn log_ended(session: &str, how: &str, stop_ms: Option<u64>) {
    hide_core::diagnostic!(ended_record(session, how, stop_ms));
}

#[cfg(test)]
pub(crate) mod tests;
