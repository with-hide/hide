//! The engine thread: the one place a phrase is transcribed, never on a
//! caller's thread and never under the core's lock.
//!
//! The thread starts with a machine's first session and owns the loaded
//! model. It takes a session's phrases in order and tells the session's
//! sink each result. Once loaded, the model stays in memory while the
//! daemon runs so a press after any pause starts immediately without
//! waiting for a reload; a person who never dictates loads nothing, and
//! the model drops cleanly when the service or process ends.

use std::ffi::{CStr, c_char, c_uint, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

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
    /// Drop the model and end, before the process exits.
    Quit,
}

/// A session as the engine sees it.
pub(crate) struct Run {
    pub session: u64,
    pub language: Option<&'static str>,
    pub cancelled: Arc<AtomicBool>,
    pub sink: Sink,
    /// When the session started, and when its last audio came, in
    /// milliseconds after that (`Session::audio`).
    pub started: Instant,
    pub heard_at: Arc<AtomicU64>,
}

/// The engine thread a service runs, while it runs.
pub(crate) struct Engine {
    /// Its own number, so an engine that ended late never clears its
    /// successor's place.
    pub id: u64,
    pub jobs: Sender<Job>,
    /// Answers once the thread has ended and dropped its model.
    pub ended: Receiver<()>,
}

/// What the engine shares with the sessions that feed it.
pub(crate) struct Slot {
    pub engine: Option<Engine>,
    /// The session this machine runs and its cancel flag, until the engine
    /// is done with it.
    pub live: Option<(u64, Arc<AtomicBool>)>,
    pub next: u64,
    pub engines: u64,
}

/// The slot and the signal that the machine's session ended.
pub(crate) struct Shared {
    pub slot: Mutex<Slot>,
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
    pub id: u64,
    pub jobs: Receiver<Job>,
    pub loader: Arc<Loader>,
    pub stall: Duration,
    /// Told when the model is being loaded, so a window can say so.
    pub models: Arc<crate::model::ModelStore>,
}

/// The engine thread's body: runs until [`Job::Quit`] (service drop or
/// process exit), keeping the loaded model in memory across idle pauses.
pub(crate) fn run(body: Body) {
    let Body {
        shared,
        id: _,
        jobs,
        loader,
        stall,
        models,
    } = body;
    let mut model: Option<Box<dyn Transcriber>> = None;
    let mut current: Option<(Run, Vec<String>)> = None;
    loop {
        let job = if current.is_some() {
            match jobs.recv_timeout(TICK.min(stall)) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some((run, texts)) = current.as_mut() {
                        let quiet = run.started.elapsed().saturating_sub(Duration::from_millis(
                            run.heard_at.load(Ordering::Acquire),
                        ));
                        let over = run.started.elapsed()
                            > Duration::from_millis(crate::MAX_RECORDING_MS as u64)
                                + RECORDING_GRACE;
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
                        }
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match jobs.recv() {
                Ok(job) => job,
                Err(_) => return,
            }
        };
        match job {
            Job::Begin(begun) => {
                if model.is_none() {
                    models.loading();
                    let load_started = Instant::now();
                    let loaded = loader();
                    let load_ms = load_started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                    models.loaded();
                    match loaded {
                        Ok(loaded) => {
                            model = Some(loaded);
                            stop_at_exit();
                            crate::note(crate::Note::ModelLoaded { load_ms });
                        }
                        Err(EngineFailed) => {
                            let mut begun = begun;
                            end(&shared, begun.session);
                            (begun.sink)(Event::Failed(Failure::ModelFailed));
                            continue;
                        }
                    }
                }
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
                let model = model.as_mut().expect("a begun run has a model");
                let transcribe_started = Instant::now();
                let read = model.transcribe(&samples, run.language, &run.cancelled);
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
                }
            }
            Job::UtteranceEnd { session } => {
                if let Some((run, _)) = current.as_mut().filter(|(run, _)| run.session == session)
                    && !run.cancelled.load(Ordering::Acquire)
                    && !(run.sink)(Event::UtteranceEnd)
                {
                    current = None;
                    end(&shared, session);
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
                }
            }
            Job::Cancel { session } => {
                if take(&mut current, session).is_some() {
                    end(&shared, session);
                }
            }
            Job::Quit => return,
        }
    }
}

/// Ends the engine of `shared`, if one runs, stopping the phrase under way,
/// and waits up to `within` for it to drop its model.
pub(crate) fn stop(shared: &Shared, within: Duration) {
    let engine = {
        let mut slot = lock(shared);
        if let Some((_, cancelled)) = &slot.live {
            cancelled.store(true, Ordering::Release);
        }
        slot.engine.take()
    };
    if let Some(engine) = engine {
        let _ = engine.jobs.send(Job::Quit);
        let _ = engine.ended.recv_timeout(within);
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
    max_audio_ctx: i32,
}

/// Samples per Whisper encoder audio frame: 2 mel frames of 10 ms at 16 kHz.
const AUDIO_CTX_SAMPLES: usize = crate::vad::RATE / 50;
/// Alignment matching whisper.cpp's flash-attention KV cache padding
/// (`GGML_PAD(n_ctx, 256)` in `whisper_build_graph_encoder` and
/// `whisper_build_graph_cross`), which leaves `[n_ctx .. n_ctx_pad)` unmasked
/// across calls. Rounding to 256 keeps `n_ctx == n_ctx_pad` on every call.
const AUDIO_CTX_STEP: usize = 256;
/// Trailing silence frames (~5.12 s) kept after the phrase inside the encoder
/// window: Whisper large-v3-turbo's 4-layer decoder needs this silence runway
/// to stop cleanly instead of repeating the final clause.
const AUDIO_CTX_MARGIN: usize = 256;
/// Smallest encoder window (10.24 s, ~3x smaller than Whisper's 30 s default).
const AUDIO_CTX_MIN: usize = 512;
/// Largest 256-aligned window under Whisper's 1500-frame (30 s) default.
const AUDIO_CTX_MAX_ALIGNED: usize = 1280;

/// Encoder context width for a phrase of `samples` 16 kHz samples, or `0` to
/// use the model's full 30-second window.
pub(crate) fn audio_ctx_for(samples: usize, max_audio_ctx: i32) -> i32 {
    let needed = samples.div_ceil(AUDIO_CTX_SAMPLES);
    if needed > AUDIO_CTX_MAX_ALIGNED || max_audio_ctx < AUDIO_CTX_MIN as i32 {
        return 0;
    }
    let with_margin = needed.saturating_add(AUDIO_CTX_MARGIN);
    let aligned = with_margin
        .div_ceil(AUDIO_CTX_STEP)
        .saturating_mul(AUDIO_CTX_STEP)
        .clamp(AUDIO_CTX_MIN, AUDIO_CTX_MAX_ALIGNED);
    if aligned > max_audio_ctx as usize {
        0
    } else {
        aligned as i32
    }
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
        let max_audio_ctx = context.n_audio_ctx();
        let state = context.create_state().map_err(|_| EngineFailed)?;
        let threads =
            std::thread::available_parallelism().map_or(4, |count| count.get().min(8)) as i32;
        Ok(Self {
            state,
            params: Vec::new(),
            threads,
            max_audio_ctx,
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
        // Keep timestamps enabled with shortened `audio_ctx`: Whisper
        // large-v3-turbo uses timestamp tokens to emit EOT cleanly at the end
        // of speech instead of repeating the final clause.
        params.set_single_segment(false);
        params.set_no_timestamps(false);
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
        let audio_cs = (samples.len() * 100 / crate::vad::RATE) as i64;
        let mut params = self.params(language);
        params.set_audio_ctx(audio_ctx_for(samples.len(), self.max_audio_ctx));
        // SAFETY: `abort` outlives this call, and with it the decode.
        unsafe { params.set_abort_callback_user_data(Arc::as_ptr(abort) as *mut c_void) };
        self.state.full(params, samples).map_err(|_| EngineFailed)?;
        let mut text = String::new();
        for segment in self.state.as_iter() {
            if segment.no_speech_probability() > NO_SPEECH {
                continue;
            }
            let start = segment.start_timestamp();
            let end = segment.end_timestamp();
            // Skip hallucinations emitted past the end of the audio or with
            // zero duration at a silence tail.
            if start >= audio_cs.max(1) || (end > 0 && end <= start) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_ctx_sizes_to_phrase_with_aligned_floor_and_margin() {
        let secs = |s: usize| s * crate::vad::RATE;
        // Short phrases up to 5.12 s share the 512-frame (10.24 s) floor.
        assert_eq!(audio_ctx_for(0, 1500), 512);
        assert_eq!(audio_ctx_for(secs(1), 1500), 512);
        assert_eq!(audio_ctx_for(secs(3), 1500), 512);
        assert_eq!(audio_ctx_for(256 * AUDIO_CTX_SAMPLES, 1500), 512);
        // Past 5.12 s steps up in 256-frame multiples to keep >= 5.12 s runway.
        assert_eq!(audio_ctx_for(256 * AUDIO_CTX_SAMPLES + 1, 1500), 768);
        assert_eq!(audio_ctx_for(secs(10), 1500), 768);
        assert_eq!(audio_ctx_for(secs(11), 1500), 1024);
        assert_eq!(audio_ctx_for(secs(16), 1500), 1280);
        // Phrases up to MAX_PHRASE_MS (25 s) stay aligned at 1280 (25.6 s) so
        // Metal flash attention never falls back to unaligned 1500 (`n_ctx_pad = 1536`).
        assert_eq!(audio_ctx_for(secs(21), 1500), 1280);
        assert_eq!(audio_ctx_for(secs(25), 1500), 1280);
        // Past 25.6 s falls back to Whisper's default 30 s window (0).
        assert_eq!(audio_ctx_for(secs(26), 1500), 0);
        // Never requests more than the loaded model supports.
        assert_eq!(audio_ctx_for(secs(2), 256), 0);
    }
}
