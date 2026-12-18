//! The engine thread: the one place a phrase is transcribed, never on a
//! caller's thread and never under the core's lock.
//!
//! The thread starts with a machine's first session and owns the loaded
//! model. It takes a session's phrases in order and tells the session's
//! sink each result. It drops the model and ends once [`IDLE_UNLOAD`]
//! passed with no session, so a person who dictates every few minutes waits
//! for the load once while memory is not held for a feature no one uses.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// How long the model stays loaded after the last session ended.
pub const IDLE_UNLOAD: Duration = Duration::from_secs(5 * 60);

/// What a session's sink is told, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// One phrase's text, `index` counting the session's phrases from 0.
    Phrase { index: u32, text: String },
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
    ) -> Result<String, ()>;
}

/// Loads the model a [`Transcriber`] runs.
pub type Loader = Box<dyn Fn() -> Result<Box<dyn Transcriber>, ()> + Send + Sync>;

/// A message to the engine thread.
pub(crate) enum Job {
    Begin(Run),
    Phrase { session: u64, samples: Vec<i16> },
    UtteranceEnd { session: u64 },
    Finish { session: u64, capped: bool },
    Cancel { session: u64 },
}

/// A session as the engine sees it.
pub(crate) struct Run {
    pub session: u64,
    pub language: Option<&'static str>,
    pub cancelled: Arc<AtomicBool>,
    pub sink: Sink,
}

/// What the engine shares with the sessions that feed it.
pub(crate) struct Slot {
    /// The engine thread's queue, while it runs.
    pub engine: Option<std::sync::mpsc::Sender<Job>>,
    /// The session this machine runs, until the engine is done with it.
    pub live: Option<u64>,
    pub next: u64,
}

pub(crate) fn lock(slot: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The engine thread's body: runs until it has been idle with no session
/// for `idle`, then drops the model it loaded.
pub(crate) fn run(slot: Arc<Mutex<Slot>>, jobs: Receiver<Job>, loader: Arc<Loader>, idle: Duration) {
    let mut model: Option<Box<dyn Transcriber>> = None;
    let mut current: Option<(Run, Vec<String>)> = None;
    loop {
        let job = match jobs.recv_timeout(idle) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => {
                let mut slot = lock(&slot);
                // A session's start sends its first job under this lock, so
                // a session that began before it is seen here.
                if slot.live.is_none() && current.is_none() {
                    slot.engine = None;
                    return;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match job {
            Job::Begin(begun) => {
                if model.is_none() {
                    match loader() {
                        Ok(loaded) => model = Some(loaded),
                        Err(()) => {
                            let mut begun = begun;
                            end(&slot, begun.session);
                            (begun.sink)(Event::Failed(Failure::ModelFailed));
                            continue;
                        }
                    }
                }
                current = Some((begun, Vec::new()));
            }
            Job::Phrase { session, samples } => {
                let Some((run, texts)) = current.as_mut().filter(|(run, _)| run.session == session)
                else {
                    continue;
                };
                if run.cancelled.load(Ordering::Acquire) {
                    continue;
                }
                let samples: Vec<f32> = samples
                    .iter()
                    .map(|&sample| f32::from(sample) / 32_768.0)
                    .collect();
                let model = model.as_mut().expect("a begun run has a model");
                let read = model.transcribe(&samples, run.language, &run.cancelled);
                // The phrase's audio is dropped here, once transcribed.
                drop(samples);
                let ended = match read {
                    _ if run.cancelled.load(Ordering::Acquire) => false,
                    Ok(text) if text.is_empty() => false,
                    Ok(text) => {
                        let index = texts.len() as u32;
                        texts.push(text.clone());
                        !(run.sink)(Event::Phrase { index, text })
                    }
                    Err(()) => {
                        // Free the machine before saying so, so a window
                        // that starts again on the news is not refused.
                        end(&slot, session);
                        (run.sink)(Event::Failed(Failure::TranscribeFailed));
                        true
                    }
                };
                if ended {
                    current = None;
                    end(&slot, session);
                }
            }
            Job::UtteranceEnd { session } => {
                if let Some((run, _)) = current.as_mut().filter(|(run, _)| run.session == session)
                    && !run.cancelled.load(Ordering::Acquire)
                    && !(run.sink)(Event::UtteranceEnd)
                {
                    current = None;
                    end(&slot, session);
                }
            }
            Job::Finish { session, capped } => {
                if let Some((mut run, texts)) = take(&mut current, session) {
                    end(&slot, session);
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
                    end(&slot, session);
                }
            }
        }
    }
}

fn take(current: &mut Option<(Run, Vec<String>)>, session: u64) -> Option<(Run, Vec<String>)> {
    if current.as_ref().is_some_and(|(run, _)| run.session == session) {
        current.take()
    } else {
        None
    }
}

/// Frees the machine's one session once the engine is done with it.
fn end(slot: &Mutex<Slot>, session: u64) {
    let mut slot = lock(slot);
    if slot.live == Some(session) {
        slot.live = None;
    }
}

/// Whether this processor runs the speech engine: the x86-64 build asks
/// for AVX2, FMA and F16C (`GGML_NATIVE=OFF`, docs/build/voice.md), which
/// a processor older than about 2013 lacks and would crash on.
pub fn cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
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
    params: Vec<(Option<&'static str>, whisper_rs::FullParams<'static, 'static>)>,
    threads: i32,
}

impl Whisper {
    /// Loads the model at `path`: Metal on macOS, the processor elsewhere.
    pub fn load(path: &Path) -> Result<Self, ()> {
        let context = whisper_rs::WhisperContext::new_with_params(
            path,
            whisper_rs::WhisperContextParameters::default(),
        )
        .map_err(|_| ())?;
        let state = context.create_state().map_err(|_| ())?;
        let threads = std::thread::available_parallelism()
            .map_or(4, |count| count.get().min(8)) as i32;
        Ok(Self {
            state,
            params: Vec::new(),
            threads,
        })
    }

    fn params(&mut self, language: Option<&'static str>) -> whisper_rs::FullParams<'static, 'static> {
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
    ) -> Result<String, ()> {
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
        self.state.full(params, samples).map_err(|_| ())?;
        let mut text = String::new();
        for segment in self.state.as_iter() {
            if segment.no_speech_probability() > NO_SPEECH {
                continue;
            }
            text.push_str(&segment.to_str_lossy().map_err(|_| ())?);
        }
        Ok(text.trim().to_owned())
    }
}

/// A segment Whisper finds this likely to hold no speech is left out: it is
/// what it writes for a breath or a noise ("Thank you.").
const NO_SPEECH: f32 = 0.6;
