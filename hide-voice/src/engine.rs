//! The engine thread: the one place a phrase is transcribed, never on a
//! caller's thread and never under the core's lock.
//!
//! The thread starts with a machine's first warm-up or session and owns the
//! loaded model. It takes a session's phrases in order and tells the session's
//! sink each result. Once loaded, the model stays in memory across sessions and
//! warm-ups until [`IDLE_UNLOAD`] elapses without either, when the engine drops
//! it outside the slot lock to release its memory (Metal and CPU buffers alike)
//! and parks with zero CPU until the next warm-up or session reloads it. A
//! person who never downloads or uses dictation loads nothing, and the model
//! drops cleanly when the service or process ends.

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_uint, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long the loaded speech model stays in memory with no active session or
/// warm-up before the engine drops it to release its memory.
///
/// - **What it counts**: monotonic idle time since the last session ended, or
///   since the last warm-up finished or refreshed an already-loaded model.
/// - **What is in use**: an active dictation or talk session, and an in-flight
///   model load, are never unloaded while running.
/// - **At expiration**: the engine drops the loaded [`Transcriber`] outside
///   the slot lock (releasing model and GPU buffers) and emits
///   [`crate::Note::ModelUnloaded`]; the next warm-up or session reloads it
///   cleanly, and a session starting during unload waits for the drop before
///   reloading while taking audio without loss.
///
/// 45 minutes covers a typical coding and agent turn (5–30 minutes) without
/// churning the 574 MB model load, while returning the footprint after a
/// meeting, break, or shift away from dictation.
pub const IDLE_UNLOAD: Duration = Duration::from_secs(45 * 60);

/// Test-only environment variable (`hided::env`, read only under a fixture
/// HOME) that overrides [`IDLE_UNLOAD`] in milliseconds for isolated
/// candidates measuring model unload without waiting 45 minutes.
pub const TEST_IDLE_MS_VARIABLE: &str = "HIDE_TEST_VOICE_IDLE_MS";

/// Monotonic time source for engine deadlines ([`IDLE_UNLOAD`],
/// [`AUDIO_STALL`], `RECORDING_GRACE`). Production uses [`SystemClock`]; unit
/// tests inject a fake clock whose advance wakes the engine deterministically
/// without sleeping.
pub(crate) trait Clock: Send + Sync {
    fn now(&self) -> Instant;

    /// Waits on `condvar` until `deadline` or a notification, returning the
    /// re-acquired slot guard. Callers always re-check `self.now() >= deadline`.
    fn wait_until<'a>(
        &self,
        condvar: &Condvar,
        guard: MutexGuard<'a, Slot>,
        deadline: Instant,
    ) -> MutexGuard<'a, Slot>;

    /// Registers a callback invoked when a test clock advances, waking the
    /// parked engine immediately. No-op on [`SystemClock`].
    fn on_advance(&self, _wake: Box<dyn Fn() + Send + Sync>) {}
}

/// The system monotonic clock.
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wait_until<'a>(
        &self,
        condvar: &Condvar,
        guard: MutexGuard<'a, Slot>,
        deadline: Instant,
    ) -> MutexGuard<'a, Slot> {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return guard;
        };
        let (guard, _) = condvar
            .wait_timeout(guard, remaining)
            .unwrap_or_else(|poison| poison.into_inner());
        guard
    }
}

/// What a session's sink is told, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// One phrase's text, `index` counting the session's phrases from 0, and
    /// its audio's span in milliseconds of the session's audio from its
    /// first sample, which says when it was said however late the text
    /// comes (a processor without a GPU writes one several seconds late).
    Phrase {
        index: u32,
        text: String,
        start_ms: u32,
        end_ms: u32,
    },
    /// The person stopped talking for a while after speech.
    UtteranceEnd,
    /// The session ended by a stop or the cap: every phrase's text joined.
    Final { text: String, capped: bool },
    /// The session ended on a failure.
    Failed(Failure),
}

/// Why a session ended without its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The model could not be loaded.
    ModelFailed,
    /// The engine could not transcribe a phrase.
    TranscribeFailed,
    /// No audio came for [`AUDIO_STALL`].
    AudioStalled,
}

/// Where a session's events go. Answers false once no one reads them, which
/// ends the session as a cancel would.
pub type Sink = Box<dyn FnMut(Event) -> bool + Send>;

/// Turns one phrase into text.
pub trait Transcriber {
    /// The phrase's text, or `Err` when it could not be read. `abort` turns
    /// true when the session was cancelled; an engine that can stops then.
    fn transcribe(
        &mut self,
        samples: &[f32],
        language: Option<&'static str>,
        abort: &Arc<AtomicBool>,
    ) -> Result<String, EngineFailed>;
}

/// The engine could not load its model or read a phrase; what whisper.cpp
/// said is not kept, since it names nothing a caller acts on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EngineFailed;

/// Loads the model a [`Transcriber`] runs.
pub type Loader = Box<dyn Fn() -> Result<Box<dyn Transcriber>, EngineFailed> + Send + Sync>;

/// A message to the engine thread.
pub(crate) enum Job {
    /// Load the model ahead of a press, or restart the idle clock if loaded.
    Warm,
    Begin(Run),
    Phrase {
        session: u64,
        phrase: crate::vad::Phrase,
        enqueued: Instant,
    },
    UtteranceEnd {
        session: u64,
    },
    Finish {
        session: u64,
        capped: bool,
    },
    Cancel {
        session: u64,
    },
}

/// A session as the engine sees it.
pub(crate) struct Run {
    pub session: u64,
    pub language: Option<&'static str>,
    pub cancelled: Arc<AtomicBool>,
    pub sink: Sink,
    /// When the session started on the engine's clock, and when its last audio
    /// came in milliseconds after that (`Session::audio`).
    pub started: Instant,
    pub heard_at: Arc<AtomicU64>,
}

/// What the engine shares with the sessions and warm-ups that feed it.
pub(crate) struct Slot {
    /// The running engine thread's id, if one is alive.
    pub engine_id: Option<u64>,
    /// Answers once the current thread has ended and dropped its model.
    pub ended: Option<Receiver<()>>,
    /// Queued work for the engine thread, in FIFO order.
    pub jobs: VecDeque<Job>,
    /// Whether a [`Job::Warm`] is already queued, coalescing repeated focus
    /// changes into one load or idle-clock refresh.
    pub warm_queued: bool,
    /// Clock time of the latest coalesced warm-up request.
    pub warm_at: Option<Instant>,
    /// Set by [`stop`] so the engine drops its model and exits immediately.
    pub quitting: bool,
    /// The session this machine runs and its cancel flag, until the engine
    /// is done with it.
    pub live: Option<(u64, Arc<AtomicBool>)>,
    pub next: u64,
    pub engines: u64,
    #[cfg(test)]
    pub parked: bool,
    #[cfg(test)]
    pub wait_cycles: u64,
}

/// The slot, the engine's wakeup signal, and the signal that a session ended.
pub(crate) struct Shared {
    pub slot: Mutex<Slot>,
    pub wake: Condvar,
    pub freed: Condvar,
}

pub(crate) fn lock(shared: &Shared) -> MutexGuard<'_, Slot> {
    shared
        .slot
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// How long a session may go without audio before the engine ends it: a
/// window whose microphone stalled, or that hung, would otherwise hold the
/// machine's one session, and the model, until its socket closes.
pub const AUDIO_STALL: Duration = Duration::from_secs(15);
/// How long past [`crate::MAX_RECORDING_MS`] of time a session may run:
/// the cap counts samples, and this bounds it by the clock as well.
const RECORDING_GRACE: Duration = Duration::from_secs(30);
/// How often the engine looks at the clock while a session runs.
const TICK: Duration = Duration::from_secs(1);

/// What the engine thread is given to run.
pub(crate) struct Body {
    pub shared: Arc<Shared>,
    pub loader: Arc<Loader>,
    pub clock: Arc<dyn Clock>,
    pub idle: Duration,
    pub stall: Duration,
    /// Told when the model is being loaded, so a window can say so.
    pub models: Arc<crate::model::ModelStore>,
}

enum Next {
    Quit,
    Job(Job, Option<Instant>),
    SessionTick,
    IdleTimeout,
}

fn load_model(
    loader: &Loader,
    models: &crate::model::ModelStore,
) -> Result<Box<dyn Transcriber>, EngineFailed> {
    models.loading();
    let load_started = Instant::now();
    let loaded = loader();
    let load_ms = load_started.elapsed().as_millis().min(u32::MAX as u128) as u32;
    models.loaded();
    match loaded {
        Ok(loaded) => {
            stop_at_exit();
            crate::note(crate::Note::ModelLoaded { load_ms });
            Ok(loaded)
        }
        Err(EngineFailed) => Err(EngineFailed),
    }
}

/// The engine thread's body: runs until [`stop`] (service drop or process
/// exit), keeping the loaded model in memory across sessions and warm-ups and
/// dropping it outside the slot lock after `idle` without either.
pub(crate) fn run(body: Body) {
    let Body {
        shared,
        loader,
        clock,
        idle,
        stall,
        models,
    } = body;
    let mut model: Option<Box<dyn Transcriber>> = None;
    let mut current: Option<(Run, Vec<String>)> = None;
    let mut idle_since: Option<Instant> = None;
    let mut idle_until: Option<Instant> = None;
    let arm_idle = |model: &Option<Box<dyn Transcriber>>,
                    idle_since: &mut Option<Instant>,
                    idle_until: &mut Option<Instant>| {
        if model.is_some() {
            let now = clock.now();
            *idle_since = Some(now);
            *idle_until = Some(now + idle);
        }
    };
    loop {
        let session_deadline = current.is_some().then(|| clock.now() + TICK.min(stall));
        let next = {
            let mut slot = lock(&shared);
            loop {
                if slot.quitting {
                    break Next::Quit;
                }
                if let Some(job) = slot.jobs.pop_front() {
                    let warm_at = if matches!(job, Job::Warm) {
                        slot.warm_queued = false;
                        slot.warm_at.take()
                    } else {
                        None
                    };
                    break Next::Job(job, warm_at);
                }
                if let Some(deadline) = session_deadline {
                    if clock.now() >= deadline {
                        break Next::SessionTick;
                    }
                    slot = clock.wait_until(&shared.wake, slot, deadline);
                } else if let Some(deadline) = idle_until {
                    if clock.now() >= deadline && slot.live.is_none() {
                        break Next::IdleTimeout;
                    }
                    #[cfg(test)]
                    {
                        slot.parked = true;
                        slot.wait_cycles += 1;
                        shared.freed.notify_all();
                    }
                    slot = clock.wait_until(&shared.wake, slot, deadline);
                    #[cfg(test)]
                    {
                        slot.parked = false;
                    }
                } else {
                    #[cfg(test)]
                    {
                        slot.parked = true;
                        slot.wait_cycles += 1;
                        shared.freed.notify_all();
                    }
                    slot = shared
                        .wake
                        .wait(slot)
                        .unwrap_or_else(|poison| poison.into_inner());
                    #[cfg(test)]
                    {
                        slot.parked = false;
                    }
                }
            }
        };
        let (job, warm_at) = match next {
            Next::Quit => return,
            Next::SessionTick => {
                if let Some((run, texts)) = current.as_mut() {
                    let elapsed = clock.now().saturating_duration_since(run.started);
                    let quiet = elapsed.saturating_sub(Duration::from_millis(
                        run.heard_at.load(Ordering::Acquire),
                    ));
                    let over = elapsed
                        > Duration::from_millis(crate::MAX_RECORDING_MS as u64) + RECORDING_GRACE;
                    if quiet >= stall || over {
                        run.cancelled.store(true, Ordering::Release);
                        let session = run.session;
                        let event = if over {
                            Event::Final {
                                text: texts.join(" "),
                                capped: true,
                            }
                        } else {
                            Event::Failed(Failure::AudioStalled)
                        };
                        end(&shared, session);
                        (run.sink)(event);
                        current = None;
                        arm_idle(&model, &mut idle_since, &mut idle_until);
                    }
                }
                continue;
            }
            Next::IdleTimeout => {
                let idle_ms = idle_since
                    .map_or(idle, |since| clock.now().saturating_duration_since(since))
                    .as_millis()
                    .min(u64::MAX as u128) as u64;
                // Drop outside the slot lock: a session or warm-up starting
                // during unload queues immediately without blocking, takes
                // audio all the while, and runs right after the drop finishes.
                drop(model.take());
                idle_since = None;
                idle_until = None;
                crate::note(crate::Note::ModelUnloaded { idle_ms });
                continue;
            }
            Next::Job(job, warm_at) => (job, warm_at),
        };
        match job {
            Job::Warm => {
                if current.is_some() {
                    continue;
                }
                if model.is_none() {
                    if let Ok(loaded) = load_model(&loader, &models) {
                        model = Some(loaded);
                        arm_idle(&model, &mut idle_since, &mut idle_until);
                    }
                } else {
                    let base = warm_at.unwrap_or_else(|| clock.now());
                    idle_since = Some(idle_since.map_or(base, |old| old.max(base)));
                    idle_until = Some(idle_until.map_or(base + idle, |old| old.max(base + idle)));
                }
            }
            Job::Begin(begun) => {
                if begun.cancelled.load(Ordering::Acquire) {
                    end(&shared, begun.session);
                    if idle_until.is_none() {
                        arm_idle(&model, &mut idle_since, &mut idle_until);
                    }
                    continue;
                }
                if model.is_none() {
                    match load_model(&loader, &models) {
                        Ok(loaded) => model = Some(loaded),
                        Err(EngineFailed) => {
                            let mut begun = begun;
                            end(&shared, begun.session);
                            (begun.sink)(Event::Failed(Failure::ModelFailed));
                            continue;
                        }
                    }
                }
                idle_since = None;
                idle_until = None;
                current = Some((begun, Vec::new()));
            }
            Job::Phrase {
                session,
                phrase,
                enqueued,
            } => {
                let Some((run, texts)) = current.as_mut().filter(|(run, _)| run.session == session)
                else {
                    continue;
                };
                if run.cancelled.load(Ordering::Acquire) {
                    continue;
                }
                let ms = |samples: usize| (samples * 1000 / crate::vad::RATE) as u32;
                let start_ms = ms(phrase.start);
                let end_ms = ms(phrase.start + phrase.samples.len());
                let samples: Vec<f32> = phrase
                    .samples
                    .iter()
                    .map(|&sample| f32::from(sample) / 32_768.0)
                    .collect();
                let model_ref = model.as_mut().expect("a begun run has a model");
                let transcribe_started = Instant::now();
                let read = model_ref.transcribe(&samples, run.language, &run.cancelled);
                let transcribe_ms = transcribe_started
                    .elapsed()
                    .as_millis()
                    .min(u32::MAX as u128) as u32;
                let words = read
                    .as_ref()
                    .map_or(0, |text| text.split_whitespace().count());
                // The phrase's audio is dropped here, once transcribed.
                drop((samples, phrase));
                let ended = match read {
                    _ if run.cancelled.load(Ordering::Acquire) => false,
                    Ok(text) if text.is_empty() => false,
                    Ok(text) => {
                        let index = texts.len() as u32;
                        texts.push(text.clone());
                        !(run.sink)(Event::Phrase {
                            index,
                            text,
                            start_ms,
                            end_ms,
                        })
                    }
                    Err(EngineFailed) => {
                        // Free the machine before saying so, so a window
                        // that starts again on the news is not refused.
                        end(&shared, session);
                        (run.sink)(Event::Failed(Failure::TranscribeFailed));
                        true
                    }
                };
                let wait_ms = enqueued.elapsed().as_millis().min(u32::MAX as u128) as u32;
                crate::note(crate::Note::Phrase {
                    session,
                    millis: end_ms - start_ms,
                    words,
                    transcribe_ms,
                    wait_ms,
                });
                if ended {
                    current = None;
                    end(&shared, session);
                    arm_idle(&model, &mut idle_since, &mut idle_until);
                }
            }
            Job::UtteranceEnd { session } => {
                if let Some((run, _)) = current.as_mut().filter(|(run, _)| run.session == session)
                    && !run.cancelled.load(Ordering::Acquire)
                    && !(run.sink)(Event::UtteranceEnd)
                {
                    current = None;
                    end(&shared, session);
                    arm_idle(&model, &mut idle_since, &mut idle_until);
                }
            }
            Job::Finish { session, capped } => {
                if let Some((mut run, texts)) = take(&mut current, session) {
                    end(&shared, session);
                    if !run.cancelled.load(Ordering::Acquire) {
                        (run.sink)(Event::Final {
                            text: texts.join(" "),
                            capped,
                        });
                    }
                    arm_idle(&model, &mut idle_since, &mut idle_until);
                }
            }
            Job::Cancel { session } => {
                if take(&mut current, session).is_some() {
                    end(&shared, session);
                    arm_idle(&model, &mut idle_since, &mut idle_until);
                }
            }
        }
    }
}

/// Ends the engine of `shared`, if one runs, stopping the phrase under way,
/// and waits up to `within` for it to drop its model.
pub(crate) fn stop(shared: &Shared, within: Duration) {
    let ended = {
        let mut slot = lock(shared);
        if let Some((_, cancelled)) = &slot.live {
            cancelled.store(true, Ordering::Release);
        }
        slot.quitting = true;
        slot.jobs.clear();
        slot.warm_queued = false;
        slot.warm_at = None;
        shared.wake.notify_all();
        slot.ended.take()
    };
    if let Some(ended) = ended {
        let _ = ended.recv_timeout(within);
    }
}

/// Every service's slot, for the exit below.
pub(crate) static SLOTS: Mutex<Vec<std::sync::Weak<Shared>>> = Mutex::new(Vec::new());

/// Has the process's exit end every engine first. whisper.cpp's Metal
/// backend frees its device in a C++ destructor at exit and stops the
/// process (SIGABRT) when a model's buffers are still held then; a function
/// given to `atexit` after the first model loaded runs before that
/// destructor, which the device's first use registered. A daemon that
/// exits by any road, `std::process::exit` included, so ends cleanly.
fn stop_at_exit() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        extern "C" fn at_exit() {
            let slots: Vec<_> = SLOTS
                .lock()
                .map(|slots| slots.iter().filter_map(std::sync::Weak::upgrade).collect())
                .unwrap_or_default();
            for slot in slots {
                stop(&slot, Duration::from_secs(2));
            }
        }
        #[cfg(unix)]
        // SAFETY: `at_exit` is a plain function that stays valid for the
        // whole process.
        unsafe {
            libc::atexit(at_exit);
        }
        #[cfg(not(unix))]
        let _ = at_exit;
    });
}

fn take(current: &mut Option<(Run, Vec<String>)>, session: u64) -> Option<(Run, Vec<String>)> {
    if current
        .as_ref()
        .is_some_and(|(run, _)| run.session == session)
    {
        current.take()
    } else {
        None
    }
}

/// Frees the machine's one session once the engine is done with it.
fn end(shared: &Shared, session: u64) {
    let mut slot = lock(shared);
    if slot.live.as_ref().is_some_and(|(live, _)| *live == session) {
        slot.live = None;
        shared.freed.notify_all();
    }
}

/// Whether this processor runs the speech engine: the x86-64 build asks
/// for SSE4.2, AVX, AVX2, BMI2, FMA and F16C (`scripts/verify-cargo.sh`,
/// docs/build/voice.md), which a processor older than about 2013 lacks and
/// would crash on.
pub fn cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("sse4.2")
            && std::arch::is_x86_feature_detected!("avx")
            && std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("bmi2")
            && std::arch::is_x86_feature_detected!("fma")
            && std::arch::is_x86_feature_detected!("f16c")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        true
    }
}

/// The language code Whisper knows by `code`, as the static string it
/// names it by; `None` for one it does not know.
pub fn language(code: &str) -> Option<&'static str> {
    let short = (2..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase());
    short
        .then(|| whisper_rs::get_lang_id(code))
        .flatten()
        .and_then(whisper_rs::get_lang_str)
}

/// Whisper, through whisper.cpp.
pub struct Whisper {
    state: whisper_rs::WhisperState,
    /// The decoding settings per language, made once: whisper-rs keeps each
    /// language name it is given for good, so a new set per phrase would
    /// grow with every phrase.
    params: Vec<(
        Option<&'static str>,
        whisper_rs::FullParams<'static, 'static>,
    )>,
    threads: i32,
}

/// The most backend lines a load keeps, and the most characters of each.
const BACKEND_LINES: usize = 8;
const BACKEND_LINE_CHARS: usize = 160;

/// whisper.cpp's and ggml's log lines while a model loads, kept only when they
/// name the device, the backend in use or the GPU chosen; `None` outside a
/// load, when every line is dropped as whisper-rs's own quiet hook would.
static LOAD_LINES: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// Sets the engine's log hook once: quiet, but for a load's backend lines.
// The cast below changes nothing where bindgen types the level unsigned, and is
// what makes the hook fit on Windows, where it is signed.
#[cfg_attr(not(windows), allow(clippy::useless_transmute))]
pub(crate) fn quiet_logs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let heard: unsafe extern "C" fn(c_uint, *const c_char, *mut c_void) = heard;
    // SAFETY: `heard` neither panics nor unwinds, and takes no user data. The
    // level is a C enum, unsigned to bindgen on macOS and Linux and signed on
    // Windows: the same 32 bits either way, passed the same way, and unread.
    ONCE.call_once(|| unsafe {
        whisper_rs::set_log_callback(Some(std::mem::transmute(heard)), std::ptr::null_mut())
    });
}

/// whisper.cpp's log callback (`ggml_log_callback`).
unsafe extern "C" fn heard(_level: c_uint, text: *const c_char, _: *mut c_void) {
    if text.is_null() {
        return;
    }
    // SAFETY: whisper.cpp passes a NUL-terminated line, alive for this call.
    let line = unsafe { CStr::from_ptr(text) }.to_string_lossy();
    let Ok(mut kept) = LOAD_LINES.lock() else {
        return;
    };
    let Some(lines) = kept.as_mut() else {
        return;
    };
    // The device's name, the backend in use and the choice of GPU, not each of the device's features.
    let lower = line.to_ascii_lowercase();
    let names = ["gpu name", "backend", "gpu_device", "no gpu", "using cpu"];
    if lines.len() < BACKEND_LINES && names.iter().any(|name| lower.contains(name)) {
        lines.push(line.trim().chars().take(BACKEND_LINE_CHARS).collect());
    }
}

impl Whisper {
    /// Loads the model at `path`: Metal on macOS, the processor elsewhere.
    /// The backend and device it started on are noted for the log.
    pub fn load(path: &Path) -> Result<Self, EngineFailed> {
        if let Ok(mut kept) = LOAD_LINES.lock() {
            *kept = Some(Vec::new());
        }
        let mut ctx_params = whisper_rs::WhisperContextParameters::default();
        // Flash attention speeds up Metal GPU attention (~15% faster on M4/M4 Pro)
        // while whisper.cpp's CPU f16 flash-attention kernel is ~2.3x slower than
        // CPU BLAS/SIMD matrix multiply at full context, so enable it on Metal only.
        ctx_params.flash_attn(cfg!(target_os = "macos"));
        let context = whisper_rs::WhisperContext::new_with_params(path, ctx_params);
        let lines = LOAD_LINES
            .lock()
            .ok()
            .and_then(|mut kept| kept.take())
            .unwrap_or_default();
        crate::note(crate::Note::Backend { lines });
        let context = context.map_err(|_| EngineFailed)?;
        let state = context.create_state().map_err(|_| EngineFailed)?;
        let threads =
            std::thread::available_parallelism().map_or(4, |count| count.get().min(8)) as i32;
        Ok(Self {
            state,
            params: Vec::new(),
            threads,
        })
    }

    fn params(
        &mut self,
        language: Option<&'static str>,
    ) -> whisper_rs::FullParams<'static, 'static> {
        if let Some((_, params)) = self.params.iter().find(|(known, _)| *known == language) {
            return params.clone();
        }
        let mut params =
            whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(language.unwrap_or("auto")));
        params.set_n_threads(self.threads);
        // Each phrase on its own: a phrase decoded with the one before as
        // its prompt repeats it after a mistake.
        params.set_no_context(true);
        // Keep Whisper's full 30-second encoder window (`audio_ctx = 0`):
        // truncating `audio_ctx` caused large-v3-turbo to repeat final clauses
        // on 4-15 s Korean phrases and degraded small-q5_1 loanwords.
        params.set_single_segment(true);
        params.set_no_timestamps(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        // SAFETY: `aborted` reads only the flag its user data names, which
        // `transcribe` sets on each copy before the copy is used and keeps
        // alive until `full` returns.
        unsafe { params.set_abort_callback(Some(aborted)) };
        self.params.push((language, params.clone()));
        params
    }
}

/// whisper.cpp's question whether to stop: the session's cancel flag.
unsafe extern "C" fn aborted(flag: *mut c_void) -> bool {
    // SAFETY: the user data is the `AtomicBool` `transcribe` passed, alive
    // for the whole decode (see `Whisper::params`).
    unsafe { (*(flag as *const AtomicBool)).load(Ordering::Acquire) }
}

impl Transcriber for Whisper {
    fn transcribe(
        &mut self,
        samples: &[f32],
        language: Option<&'static str>,
        abort: &Arc<AtomicBool>,
    ) -> Result<String, EngineFailed> {
        // whisper.cpp reads at least one second; a shorter phrase is padded
        // with silence rather than refused.
        let mut padded;
        let samples = if samples.len() < crate::vad::RATE {
            padded = samples.to_vec();
            padded.resize(crate::vad::RATE + crate::vad::RATE / 10, 0.0);
            &padded[..]
        } else {
            samples
        };
        let mut params = self.params(language);
        // SAFETY: `abort` outlives this call, and with it the decode.
        unsafe { params.set_abort_callback_user_data(Arc::as_ptr(abort) as *mut c_void) };
        self.state.full(params, samples).map_err(|_| EngineFailed)?;
        let mut text = String::new();
        for segment in self.state.as_iter() {
            if segment.no_speech_probability() > NO_SPEECH {
                continue;
            }
            text.push_str(&segment.to_str_lossy().map_err(|_| EngineFailed)?);
        }
        Ok(text.trim().to_owned())
    }
}

/// A segment Whisper finds this likely to hold no speech is left out: it is
/// what it writes for a breath or a noise ("Thank you.").
const NO_SPEECH: f32 = 0.6;
