//! Dictation on this machine: a window's microphone stream in, text out,
//! phrase by phrase, with Whisper (whisper.cpp through whisper-rs) running
//! in this process. Audio stays in memory and is dropped once transcribed.
//!
//! [`Voice`] is the machine's one dictation service: the model on disk
//! ([`model`]), the engine thread that transcribes ([`engine`]), and the
//! one [`Session`] that may run at a time. A session belongs to whoever
//! started it: dropping it cancels it, so a closed connection ends its
//! session and frees what it held.

mod engine;
pub mod model;
#[doc(hidden)]
pub mod sample;
mod vad;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub use engine::{
    AUDIO_STALL, EngineFailed, Event, Failure, IDLE_UNLOAD, Loader, Sink, TEST_IDLE_MS_VARIABLE,
    Transcriber, Whisper, cpu_supported, language,
};
pub use model::{DICTATION, DownloadFailure, ModelSpec, ModelState, ModelStore};
pub use vad::{MAX_PHRASE_MS, PHRASE_PAUSE_MS, RATE, UTTERANCE_PAUSE_MS};

use engine::{Clock, Job, Run, Shared, Slot, SystemClock, lock};

/**
 * What the engine notes for the daemon's log, never what was said: the backend and device whisper.cpp started on, as
 * its own load lines name them ("using Metal backend", "found device: …"), when the model loaded or unloaded after
 * idling, and each phrase the pauses cut, by its length and the number of words it read as. A phrase of no words, or
 * no phrase at all, is how a window that hears only noise or a tone shows in the log.
 */
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// whisper.cpp's lines about its backend and device while the model loaded, at most a few, each cut short.
    Backend { lines: Vec<String> },
    /// The model finished loading (SHA-256 verification and backend initialization), in milliseconds.
    ModelLoaded { load_ms: u32 },
    /// The model was dropped after `idle_ms` without a session or warm-up to release its memory.
    ModelUnloaded { idle_ms: u64 },
    /// One phrase of session `session`: its audio's length, word count, pure
    /// transcription duration (`transcribe_ms`), and elapsed time from when
    /// the phrase left the segmenter until it was handed to the sink (`wait_ms`).
    Phrase {
        session: u64,
        millis: u32,
        words: usize,
        transcribe_ms: u32,
        wait_ms: u32,
    },
}

static REPORT: std::sync::OnceLock<Box<dyn Fn(Note) + Send + Sync>> = std::sync::OnceLock::new();

/// Where the engine's notes go: the daemon's log. Set once per process; a second call changes nothing.
pub fn report_to(report: impl Fn(Note) + Send + Sync + 'static) {
    let _ = REPORT.set(Box::new(report));
}

pub(crate) fn note(note: Note) {
    if let Some(report) = REPORT.get() {
        report(note);
    }
}
use vad::{Heard as Segment, Segmenter};

/// The most audio one session takes: two minutes. At the cap the session
/// transcribes what it heard and ends with [`Event::Final`] `capped`.
pub const MAX_RECORDING_MS: usize = 120_000;
const MAX_SAMPLES: usize = MAX_RECORDING_MS * RATE / 1000;
/// The most bytes one audio chunk may carry: two seconds.
pub const MAX_CHUNK_BYTES: usize = 64 * 1024;

/// Why a session was not started.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartRefusal {
    /// Another session runs on this machine.
    Busy,
    /// The model is not downloaded.
    ModelMissing,
    /// This processor lacks what the engine needs ([`cpu_supported`]).
    CpuUnsupported,
    /// The engine's thread could not be started.
    EngineUnavailable,
}

/// What a session did with a chunk of audio.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Heard {
    /// It is listening for more.
    Listening,
    /// It reached [`MAX_RECORDING_MS`] and ended; more audio is dropped.
    Capped,
}

/// Why a session could not take a chunk of audio.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioError {
    /// Not 16-bit samples, or past [`MAX_CHUNK_BYTES`]; the session goes on.
    Invalid,
    /// The engine is gone (it ended on a failure): the session is over.
    EngineGone,
}

/// The machine's dictation service.
pub struct Voice {
    models: Arc<ModelStore>,
    shared: Arc<Shared>,
    loader: Arc<Loader>,
    clock: Arc<dyn Clock>,
    idle: Duration,
    stall: Duration,
    cpu: bool,
}

impl Voice {
    /// The service with the dictation model kept in `dir`, telling
    /// `listener` every change of the model's state.
    pub fn new(dir: PathBuf, listener: impl Fn(ModelState) + Send + Sync + 'static) -> Self {
        Self::over(ModelStore::new(dir, DICTATION, listener))
    }

    /// The service with the dictation model `models` keeps, Whisper
    /// transcribing: [`Voice::new`]'s, or a test's own file
    /// ([`ModelStore::fixed`]).
    pub fn over(models: Arc<ModelStore>) -> Self {
        let loader = whisper_loader(Arc::clone(&models));
        Self::with(models, loader, cpu_supported())
    }

    /// The service over `models`, transcribing with what `loader` loads and
    /// dropping the loaded model after [`IDLE_UNLOAD`] without a session or
    /// warm-up.
    pub fn with(models: Arc<ModelStore>, loader: Loader, cpu: bool) -> Self {
        Self::with_clock(models, loader, cpu, Arc::new(SystemClock))
    }

    pub(crate) fn with_clock(
        models: Arc<ModelStore>,
        loader: Loader,
        cpu: bool,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let shared = Arc::new(Shared {
            slot: Mutex::new(Slot {
                engine_id: None,
                ended: None,
                jobs: VecDeque::new(),
                warm_queued: false,
                warm_at: None,
                quitting: false,
                live: None,
                next: 0,
                engines: 0,
                #[cfg(test)]
                parked: false,
                #[cfg(test)]
                wait_cycles: 0,
            }),
            wake: Condvar::new(),
            freed: Condvar::new(),
        });
        let weak = Arc::downgrade(&shared);
        clock.on_advance(Box::new(move || {
            if let Some(shared) = weak.upgrade() {
                let _slot = lock(&shared);
                shared.wake.notify_all();
            }
        }));
        if let Ok(mut slots) = engine::SLOTS.lock() {
            slots.retain(|slot| slot.strong_count() > 0);
            slots.push(Arc::downgrade(&shared));
        }
        Self {
            models,
            shared,
            loader: Arc::new(loader),
            clock,
            idle: IDLE_UNLOAD,
            stall: AUDIO_STALL,
            cpu,
        }
    }

    /// The same service, unloading the model after `idle` without a session or
    /// warm-up in place of [`IDLE_UNLOAD`].
    pub fn unloading_after(mut self, idle: Duration) -> Self {
        self.idle = idle;
        self
    }

    /// The same service, ending a session after `stall` without audio in
    /// place of [`AUDIO_STALL`].
    pub fn stalling_after(mut self, stall: Duration) -> Self {
        self.stall = stall;
        self
    }

    pub fn models(&self) -> &Arc<ModelStore> {
        &self.models
    }

    /// Whether this machine's processor runs the engine ([`cpu_supported`]).
    pub fn runs_here(&self) -> bool {
        self.cpu
    }

    /// Loads the speech model ahead of a press when it is downloaded on disk
    /// and not yet loaded, or restarts the idle unload clock when it is
    /// already loaded.
    ///
    /// Does nothing when the processor is unsupported, the model is not
    /// present on disk (never triggers a download), a session is already
    /// running, or a warm-up is already queued (repeated calls converge to one
    /// load and refresh the idle clock).
    pub fn warm(&self) {
        if !self.cpu {
            return;
        }
        if !matches!(self.models.state(), ModelState::Ready | ModelState::Loading) {
            return;
        }
        let mut slot = lock(&self.shared);
        if slot.quitting || slot.live.is_some() {
            return;
        }
        let now = self.clock.now();
        slot.warm_at = Some(now);
        if slot.warm_queued {
            return;
        }
        if self.ensure_engine(&mut slot).is_err() {
            slot.warm_at = None;
            return;
        }
        slot.warm_queued = true;
        slot.jobs.push_back(Job::Warm);
        self.shared.wake.notify_all();
    }

    /// Starts this machine's one session, in `language` (from [`language`])
    /// or detected per phrase, telling `sink` what it hears.
    pub fn start(
        &self,
        language: Option<&'static str>,
        sink: Sink,
    ) -> Result<Session, StartRefusal> {
        if !self.cpu {
            return Err(StartRefusal::CpuUnsupported);
        }
        if !matches!(self.models.state(), ModelState::Ready | ModelState::Loading) {
            return Err(StartRefusal::ModelMissing);
        }
        let mut slot = lock(&self.shared);
        if slot.quitting {
            return Err(StartRefusal::EngineUnavailable);
        }
        if slot.live.is_some() {
            return Err(StartRefusal::Busy);
        }
        let engine_id = self.ensure_engine(&mut slot)?;
        let session = slot.next;
        slot.next += 1;
        let cancelled = Arc::new(AtomicBool::new(false));
        let started = self.clock.now();
        let heard_at = Arc::new(AtomicU64::new(0));
        slot.jobs.push_back(Job::Begin(Run {
            session,
            language,
            cancelled: Arc::clone(&cancelled),
            sink,
            started,
            heard_at: Arc::clone(&heard_at),
        }));
        slot.live = Some((session, Arc::clone(&cancelled)));
        self.shared.wake.notify_all();
        Ok(Session {
            session,
            engine_id,
            shared: Arc::clone(&self.shared),
            clock: Arc::clone(&self.clock),
            cancelled,
            segmenter: Some(Segmenter::default()),
            heard: 0,
            started,
            heard_at,
        })
    }

    /// Waits until no session runs on this machine, at most `within`, and
    /// says whether it is free: a cancel or a closed connection frees it
    /// once the engine let the session go, which takes it a moment.
    pub fn wait_free(&self, within: Duration) -> bool {
        let slot = lock(&self.shared);
        let (slot, _) = self
            .shared
            .freed
            .wait_timeout_while(slot, within, |slot| slot.live.is_some())
            .unwrap_or_else(|poison| poison.into_inner());
        slot.live.is_none()
    }

    fn ensure_engine(&self, slot: &mut Slot) -> Result<u64, StartRefusal> {
        if let Some(id) = slot.engine_id {
            return Ok(id);
        }
        slot.engines += 1;
        let id = slot.engines;
        let (ended_tx, ended) = mpsc::channel();
        let body = engine::Body {
            shared: Arc::clone(&self.shared),
            loader: Arc::clone(&self.loader),
            clock: Arc::clone(&self.clock),
            idle: self.idle,
            stall: self.stall,
            models: Arc::clone(&self.models),
        };
        std::thread::Builder::new()
            .name("voice-engine".to_owned())
            .spawn(move || {
                let _clear = ClearOnExit {
                    shared: Arc::clone(&body.shared),
                    id,
                    ended: ended_tx,
                };
                engine::run(body);
            })
            .map_err(|_| StartRefusal::EngineUnavailable)?;
        slot.engine_id = Some(id);
        slot.ended = Some(ended);
        Ok(id)
    }
}

impl Drop for Voice {
    /// The engine ends with its service and drops the model it loaded.
    fn drop(&mut self) {
        engine::stop(&self.shared, Duration::from_secs(5));
    }
}

/// Frees the machine's session and engine when the engine thread ends on a
/// panic, so dictation is never left busy for good; an engine that ended on
/// its own already gave its place up, and one whose place a later engine
/// took clears nothing.
struct ClearOnExit {
    shared: Arc<Shared>,
    id: u64,
    ended: Sender<()>,
}

impl Drop for ClearOnExit {
    fn drop(&mut self) {
        let mut slot = lock(&self.shared);
        if slot.engine_id == Some(self.id) {
            slot.engine_id = None;
            slot.ended = None;
            slot.jobs.clear();
            slot.warm_queued = false;
            slot.warm_at = None;
            slot.quitting = false;
            slot.live = None;
            #[cfg(test)]
            {
                slot.parked = false;
            }
        }
        drop(slot);
        self.shared.freed.notify_all();
        // The model was dropped with the engine's body, before this.
        let _ = self.ended.send(());
    }
}

/// Loads Whisper from the model `models` keeps, checking its bytes first.
pub fn whisper_loader(models: Arc<ModelStore>) -> Loader {
    // whisper.cpp writes its progress to the process's stderr otherwise; the
    // engine's own hook keeps it quiet but for the backend lines of a load.
    engine::quiet_logs();
    Box::new(move || {
        let path = models.checked_path().map_err(|_| EngineFailed)?;
        Ok(Box::new(Whisper::load(&path)?) as Box<dyn Transcriber>)
    })
}

/// The one dictation running on this machine, held by whoever started it
/// until its last event: dropping it, even after a stop, cancels it.
pub struct Session {
    session: u64,
    engine_id: u64,
    shared: Arc<Shared>,
    clock: Arc<dyn Clock>,
    cancelled: Arc<AtomicBool>,
    /// `None` once it stopped listening (a stop or the cap).
    segmenter: Option<Segmenter>,
    heard: usize,
    started: Instant,
    heard_at: Arc<AtomicU64>,
}

impl Session {
    /// Takes the next audio: 16 kHz mono signed 16-bit little-endian
    /// samples. A phrase whose pause it hears goes to the engine at once.
    pub fn audio(&mut self, pcm: &[u8]) -> Result<Heard, AudioError> {
        if !pcm.len().is_multiple_of(2) || pcm.len() > MAX_CHUNK_BYTES {
            return Err(AudioError::Invalid);
        }
        let Some(segmenter) = self.segmenter.as_mut() else {
            return Ok(Heard::Capped);
        };
        self.heard_at.store(
            self.clock
                .now()
                .saturating_duration_since(self.started)
                .as_millis() as u64,
            Ordering::Release,
        );
        let room = MAX_SAMPLES - self.heard;
        let samples: Vec<i16> = pcm
            .as_chunks::<2>()
            .0
            .iter()
            .take(room)
            .map(|pair| i16::from_le_bytes(*pair))
            .collect();
        self.heard += samples.len();
        for heard in segmenter.feed(&samples) {
            let job = match heard {
                Segment::Phrase(phrase) => Job::Phrase {
                    session: self.session,
                    phrase,
                    enqueued: Instant::now(),
                },
                Segment::UtteranceEnd => Job::UtteranceEnd {
                    session: self.session,
                },
            };
            self.enqueue(job)?;
        }
        if self.heard < MAX_SAMPLES {
            return Ok(Heard::Listening);
        }
        self.finish(true)?;
        Ok(Heard::Capped)
    }

    /// Stops listening: what is left is transcribed, then the final text.
    /// The session stays its holder's until that final, and a cancel or a
    /// drop before it still stops it.
    pub fn stop(&mut self) -> Result<(), AudioError> {
        self.finish(false)
    }

    /// Whether it still takes audio.
    pub fn listening(&self) -> bool {
        self.segmenter.is_some()
    }

    /// Ends the session with nothing more sent, stopping a phrase under way.
    pub fn cancel(self) {}

    fn finish(&mut self, capped: bool) -> Result<(), AudioError> {
        let Some(segmenter) = self.segmenter.take() else {
            return Ok(());
        };
        if let Some(phrase) = segmenter.finish() {
            self.enqueue(Job::Phrase {
                session: self.session,
                phrase,
                enqueued: Instant::now(),
            })?;
        }
        self.enqueue(Job::Finish {
            session: self.session,
            capped,
        })
    }

    fn enqueue(&self, job: Job) -> Result<(), AudioError> {
        let mut slot = lock(&self.shared);
        if slot.engine_id != Some(self.engine_id) || slot.quitting {
            return Err(AudioError::EngineGone);
        }
        slot.jobs.push_back(job);
        self.shared.wake.notify_all();
        Ok(())
    }
}

impl Drop for Session {
    /// A session dropped before its last event is cancelled: the phrase
    /// under way stops, and nothing more of it is sent. After its last
    /// event this changes nothing, since the engine let it go.
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        let mut slot = lock(&self.shared);
        if slot.engine_id == Some(self.engine_id)
            && !slot.quitting
            && slot
                .live
                .as_ref()
                .is_some_and(|(live, _)| *live == self.session)
        {
            slot.jobs.push_back(Job::Cancel {
                session: self.session,
            });
            self.shared.wake.notify_all();
        }
    }
}

#[cfg(test)]
mod tests;
