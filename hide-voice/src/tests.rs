//! A session's flow with a stand-in engine: what the caller of [`Voice`]
//! observes, without a model.

use super::*;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::Receiver;

/// A stand-in engine: each phrase reads as `phrase <n> <ms>`, its length in
/// milliseconds; it waits at `gate` while one is set, saying so, until
/// released or aborted.
struct Fake {
    count: usize,
    gate: Arc<Mutex<Option<Gate>>>,
    drop_gate: Arc<Mutex<Option<Gate>>>,
    alive: Arc<AtomicUsize>,
    unloaded: mpsc::Sender<()>,
    /// Set, a phrase panics the engine.
    panics: Arc<AtomicBool>,
}

struct Gate {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
}

/// Deterministic test clock: `Rig::advance` moves `now` and wakes the parked
/// engine thread under its slot lock without sleeping.
struct ManualClock {
    origin: Instant,
    elapsed_ns: AtomicU64,
}

impl ManualClock {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            origin: Instant::now(),
            elapsed_ns: AtomicU64::new(0),
        })
    }

    fn advance(&self, by: Duration) {
        let delta = u64::try_from(by.as_nanos()).expect("test duration fits in u64 ns");
        self.elapsed_ns.fetch_add(delta, Ordering::SeqCst);
    }
}

impl engine::Clock for ManualClock {
    fn now(&self) -> Instant {
        self.origin + Duration::from_nanos(self.elapsed_ns.load(Ordering::SeqCst))
    }
}

impl Transcriber for Fake {
    fn transcribe(
        &mut self,
        samples: &[f32],
        _language: Option<&'static str>,
        abort: &Arc<AtomicBool>,
    ) -> Result<String, EngineFailed> {
        assert!(
            !self.panics.load(Ordering::SeqCst),
            "the stand-in engine fails"
        );
        if let Some(gate) = self.gate.lock().unwrap().as_ref() {
            let _ = gate.entered.send(());
            // whisper.cpp asks its abort callback between steps; so does
            // this stand-in, every 10 ms.
            loop {
                if gate.release.recv_timeout(Duration::from_millis(10)).is_ok() {
                    break;
                }
                if abort.load(Ordering::Acquire) {
                    return Err(EngineFailed);
                }
            }
        }
        self.count += 1;
        Ok(format!(
            "phrase {} {}",
            self.count,
            samples.len() * 1000 / RATE
        ))
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        if let Some(gate) = self.drop_gate.lock().unwrap().take() {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
        }
        self.alive.fetch_sub(1, Ordering::SeqCst);
        let _ = self.unloaded.send(());
    }
}

struct Rig {
    voice: Voice,
    _dir: tempfile::TempDir,
    loads: Arc<AtomicUsize>,
    alive: Arc<AtomicUsize>,
    gate: Arc<Mutex<Option<Gate>>>,
    load_gate: Arc<Mutex<Option<Gate>>>,
    drop_gate: Arc<Mutex<Option<Gate>>>,
    load_fails: Arc<AtomicBool>,
    unloaded: Receiver<()>,
    panics: Arc<AtomicBool>,
    /// The most models alive at once.
    most: Arc<AtomicUsize>,
    /// Every change of the model's state.
    states: Receiver<ModelState>,
}

impl Rig {
    fn advance(&self, clock: &ManualClock, by: Duration) {
        clock.advance(by);
        let _slot = engine::lock(&self.voice.shared);
        self.voice.shared.wake.notify_all();
    }

    fn wait_cycles(&self) -> u64 {
        engine::lock(&self.voice.shared).wait_cycles
    }

    /// Waits until the engine has completed at least one more wait-loop check
    /// since `before` and is parked with no queued work.
    fn wait_parked_after(&self, before: u64) {
        let slot = engine::lock(&self.voice.shared);
        let (slot, _) = self
            .voice
            .shared
            .freed
            .wait_timeout_while(slot, Duration::from_secs(10), |slot| {
                !slot.parked || slot.wait_cycles <= before || !slot.jobs.is_empty()
            })
            .unwrap_or_else(|poison| poison.into_inner());
        assert!(
            slot.parked && slot.wait_cycles > before && slot.jobs.is_empty(),
            "engine did not settle idle (parked={}, cycles={}, before={}, queued={})",
            slot.parked,
            slot.wait_cycles,
            before,
            slot.jobs.len()
        );
    }
}

fn rig_with_clock(
    cpu: bool,
    model_on_disk: bool,
    load_fails: bool,
    clock: Arc<dyn engine::Clock>,
) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let spec = ModelSpec {
        file: "model.bin",
        url: "http://127.0.0.1:9/never",
        sha256: "unused",
        size: 4,
    };
    if model_on_disk {
        std::fs::write(dir.path().join("model.bin"), b"four").unwrap();
    }
    let (states_tx, states) = mpsc::channel();
    let states_tx = Mutex::new(states_tx);
    let models = ModelStore::new(dir.path().to_owned(), spec, move |state| {
        let _ = states_tx.lock().unwrap().send(state);
    });
    let loads = Arc::new(AtomicUsize::new(0));
    let alive = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(Mutex::new(None::<Gate>));
    let load_gate = Arc::new(Mutex::new(None::<Gate>));
    let drop_gate = Arc::new(Mutex::new(None::<Gate>));
    let load_fails = Arc::new(AtomicBool::new(load_fails));
    let (unloaded_tx, unloaded) = mpsc::channel();
    let panics = Arc::new(AtomicBool::new(false));
    let most = Arc::new(AtomicUsize::new(0));
    let loader: Loader = {
        let (loads, alive, gate, load_gate, drop_gate, load_fails, panics, most) = (
            Arc::clone(&loads),
            Arc::clone(&alive),
            Arc::clone(&gate),
            Arc::clone(&load_gate),
            Arc::clone(&drop_gate),
            Arc::clone(&load_fails),
            Arc::clone(&panics),
            Arc::clone(&most),
        );
        Box::new(move || {
            if let Some(gate) = load_gate.lock().unwrap().take() {
                let _ = gate.entered.send(());
                let _ = gate.release.recv();
            }
            loads.fetch_add(1, Ordering::SeqCst);
            if load_fails.load(Ordering::SeqCst) {
                return Err(EngineFailed);
            }
            let now = alive.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            Ok(Box::new(Fake {
                count: 0,
                gate: Arc::clone(&gate),
                drop_gate: Arc::clone(&drop_gate),
                alive: Arc::clone(&alive),
                unloaded: unloaded_tx.clone(),
                panics: Arc::clone(&panics),
            }) as Box<dyn Transcriber>)
        })
    };
    Rig {
        voice: Voice::with_clock(models, loader, cpu, clock),
        _dir: dir,
        loads,
        alive,
        gate,
        load_gate,
        drop_gate,
        load_fails,
        unloaded,
        panics,
        most,
        states,
    }
}

fn rig_with(cpu: bool, model_on_disk: bool, load_fails: bool) -> Rig {
    rig_with_clock(
        cpu,
        model_on_disk,
        load_fails,
        Arc::new(engine::SystemClock),
    )
}

fn rig() -> Rig {
    rig_with(true, true, false)
}

fn rig_clock() -> (Rig, Arc<ManualClock>) {
    let clock = ManualClock::new();
    let rig = rig_with_clock(
        true,
        true,
        false,
        Arc::clone(&clock) as Arc<dyn engine::Clock>,
    );
    (rig, clock)
}

/// A gate set in `place`, with the ends the test holds: what says the
/// engine reached it, and what releases it when dropped.
fn gate_in(place: &Mutex<Option<Gate>>) -> (Receiver<()>, mpsc::Sender<()>) {
    let (release, gate) = mpsc::channel();
    let (entered_tx, entered) = mpsc::channel();
    *place.lock().unwrap() = Some(Gate {
        entered: entered_tx,
        release: gate,
    });
    (entered, release)
}

fn events_sink() -> (Sink, Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
    (Box::new(move |event| tx.send(event).is_ok()), rx)
}

fn speech(ms: usize) -> Vec<u8> {
    crate::sample::pcm(&crate::sample::speech(ms))
}

fn hush(ms: usize) -> Vec<u8> {
    crate::sample::pcm(&crate::sample::hush(ms))
}

/// Sends `pcm` as a window does, about 100 ms a chunk.
fn send(session: &mut Session, pcm: &[u8]) -> Heard {
    let mut heard = Heard::Listening;
    for chunk in pcm.chunks(3_200) {
        heard = session.audio(chunk).unwrap();
    }
    heard
}

fn next(events: &Receiver<Event>) -> Event {
    events
        .recv_timeout(Duration::from_secs(10))
        .expect("an event")
}

/// A phrase's event, with its audio's span in the session in milliseconds.
fn phrase(index: u32, text: &str, (start_ms, end_ms): (u32, u32)) -> Event {
    Event::Phrase {
        index,
        text: text.to_owned(),
        start_ms,
        end_ms,
    }
}

/// Starts a session once the machine is free.
fn start_when_free(voice: &Voice) -> (Session, Receiver<Event>) {
    assert!(voice.wait_free(Duration::from_secs(10)), "still busy");
    let (sink, events) = events_sink();
    (voice.start(None, sink).expect("a free machine"), events)
}

#[test]
fn each_phrase_comes_out_as_its_pause_is_heard_and_stop_sends_the_joined_text() {
    let rig = rig();
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &hush(300));
    send(&mut session, &speech(1_000));
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
    send(&mut session, &hush(600));
    // 300 ms before the phrase, 200 ms after it.
    assert_eq!(next(&events), phrase(0, "phrase 1 1500", (0, 1_500)));
    send(&mut session, &speech(800));
    session.stop().unwrap();
    // The phrase under way at the stop is transcribed with what was heard.
    // Its span says when it was said: 300 ms before its first sound at 1.9 s.
    assert_eq!(next(&events), phrase(1, "phrase 2 1100", (1_600, 2_700)));
    assert_eq!(
        next(&events),
        Event::Final {
            text: "phrase 1 1500 phrase 2 1100".to_owned(),
            capped: false
        }
    );
    assert!(events.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn a_long_silence_after_speech_ends_the_utterance_after_its_phrase() {
    let rig = rig();
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    send(&mut session, &hush(UTTERANCE_PAUSE_MS + 100));
    assert_eq!(next(&events), phrase(0, "phrase 1 800", (0, 800)));
    assert_eq!(next(&events), Event::UtteranceEnd);
    // The session goes on listening.
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    assert_eq!(next(&events), phrase(1, "phrase 2 1100", (1_600, 2_700)));
}

#[test]
fn one_session_runs_per_machine_until_the_engine_is_done_with_it() {
    let rig = rig();
    let (sink, _events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    let (other, _) = events_sink();
    assert_eq!(rig.voice.start(None, other).err(), Some(StartRefusal::Busy));
    session.stop().unwrap();
    let (_next, _) = start_when_free(&rig.voice);
}

#[test]
fn a_cancel_stops_the_phrase_under_way_sends_nothing_more_and_frees_the_machine() {
    let rig = rig();
    let (entered, release) = gate_in(&rig.gate);
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    // The phrase is in the engine, waiting at the gate; the cancel aborts it.
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    session.cancel();
    let (_next, _) = start_when_free(&rig.voice);
    drop(release);
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn dropping_a_session_is_its_cancel() {
    let rig = rig();
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    drop(session);
    let (_next, _) = start_when_free(&rig.voice);
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn a_sink_no_one_reads_ends_the_session() {
    let rig = rig();
    let (sink, events) = events_sink();
    drop(events);
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    // The phrase found no reader: the engine ended the run on its own,
    // though its owner still holds the session.
    let (_next, _) = start_when_free(&rig.voice);
    drop(session);
}

#[test]
fn two_minutes_of_audio_end_the_session_with_what_was_heard() {
    let rig = rig();
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    // Two minutes less a phrase of quiet, then a phrase that runs past the
    // cap: the cap cuts it and the session ends.
    let quiet = hush(MAX_RECORDING_MS - 400);
    for chunk in quiet.chunks(MAX_CHUNK_BYTES) {
        assert_eq!(session.audio(chunk), Ok(Heard::Listening));
    }
    assert_eq!(send(&mut session, &speech(1_000)), Heard::Capped);
    assert_eq!(
        next(&events),
        phrase(
            0,
            "phrase 1 700",
            (MAX_RECORDING_MS as u32 - 700, MAX_RECORDING_MS as u32)
        )
    );
    assert_eq!(
        next(&events),
        Event::Final {
            text: "phrase 1 700".to_owned(),
            capped: true
        }
    );
    // What comes after the cap is dropped, and the machine is free.
    assert_eq!(session.audio(&speech(100)), Ok(Heard::Capped));
    let (_next, _) = start_when_free(&rig.voice);
}

#[test]
fn audio_that_is_not_whole_samples_or_too_long_is_refused() {
    let rig = rig();
    let (sink, _events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    assert_eq!(session.audio(&[1, 2, 3]), Err(AudioError::Invalid));
    assert_eq!(
        session.audio(&vec![0; MAX_CHUNK_BYTES + 2]),
        Err(AudioError::Invalid)
    );
    assert_eq!(session.audio(&[0; 4]), Ok(Heard::Listening));
}

#[test]
fn a_start_is_refused_without_the_model_or_on_a_processor_the_engine_cannot_run_on() {
    let missing = rig_with(true, false, false);
    let (sink, _) = events_sink();
    assert_eq!(
        missing.voice.start(None, sink).err(),
        Some(StartRefusal::ModelMissing)
    );
    let old = rig_with(false, true, false);
    let (sink, _) = events_sink();
    assert_eq!(
        old.voice.start(None, sink).err(),
        Some(StartRefusal::CpuUnsupported)
    );
    assert_eq!(
        missing.loads.load(Ordering::SeqCst) + old.loads.load(Ordering::SeqCst),
        0
    );
}

#[test]
fn a_model_that_cannot_load_fails_the_session_and_frees_the_machine() {
    let rig = rig_with(true, true, true);
    let (sink, events) = events_sink();
    let _session = rig.voice.start(None, sink).unwrap();
    assert_eq!(next(&events), Event::Failed(Failure::ModelFailed));
    let (_next, _) = start_when_free(&rig.voice);
}

#[test]
fn the_model_is_loaded_once_and_kept_across_sessions_until_the_service_ends() {
    let rig = rig();
    for _ in 0..3 {
        let (mut session, events) = start_when_free(&rig.voice);
        send(&mut session, &speech(600));
        session.stop().unwrap();
        assert!(matches!(next(&events), Event::Phrase { .. }));
        assert!(matches!(next(&events), Event::Final { .. }));
    }
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
    assert_eq!(rig.most.load(Ordering::SeqCst), 1);
    let Rig { voice, alive, .. } = rig;
    drop(voice);
    assert_eq!(alive.load(Ordering::SeqCst), 0);
}

#[test]
fn a_language_is_known_by_its_short_code_only() {
    assert_eq!(language("ko"), Some("ko"));
    assert_eq!(language("en"), Some("en"));
    assert_eq!(language("korean"), None);
    assert_eq!(language("zz"), None);
    assert_eq!(language("k\0"), None);
}

#[test]
fn a_window_told_its_session_ended_may_start_again_at_once() {
    let rig = rig();
    for _ in 0..20 {
        let (sink, events) = events_sink();
        let mut session = rig
            .voice
            .start(None, sink)
            .expect("free once the last ended");
        send(&mut session, &speech(300));
        session.stop().unwrap();
        assert!(matches!(next(&events), Event::Phrase { .. }));
        assert!(matches!(next(&events), Event::Final { .. }));
    }
}

#[test]
fn the_service_s_end_drops_the_model_before_it_returns() {
    let rig = rig();
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
    let Rig { voice, alive, .. } = rig;
    drop(voice);
    assert_eq!(alive.load(Ordering::SeqCst), 0);
}

#[test]
fn model_load_and_phrase_notes_report_latency() {
    let (notes_tx, notes) = mpsc::channel();
    report_to(move |note| {
        let _ = notes_tx.send(note);
    });
    let (mut rig, clock) = rig_clock();
    // Distinct idle duration so parallel tests sharing the process-wide
    // reporter cannot produce the same Note::ModelUnloaded idle_ms.
    const DISTINCT_IDLE: Duration = Duration::from_millis(77_777);
    rig.voice = rig.voice.unloading_after(DISTINCT_IDLE);
    // Exercise Note::ModelLoadFailed on a failing warm-up before the real load.
    rig.load_fails.store(true, Ordering::SeqCst);
    rig.voice.warm();
    rig.wait_parked_after(0);
    rig.load_fails.store(false, Ordering::SeqCst);
    let (entered, release) = gate_in(&rig.gate);
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    // 1400 ms of speech + 200 ms tail = 1600 ms, loud at its end (1400 % 400 = 200)
    // and distinct from every other unit test so parallel tests sharing the
    // process-wide reporter cannot match it.
    send(&mut session, &speech(1_400));
    send(&mut session, &hush(600));
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    // Wait until the monotonic clock advances at least 5 ms while the phrase
    // sits inside transcribe, without using thread::sleep.
    let spin = Instant::now();
    while spin.elapsed() < Duration::from_millis(5) {
        std::hint::spin_loop();
    }
    release.send(()).unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    let before_session_park = rig.wait_cycles();
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Final { .. }));
    rig.wait_parked_after(before_session_park);
    let before_unload = rig.wait_cycles();
    rig.advance(&clock, DISTINCT_IDLE);
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("model unloaded after idle");
    // Wait until the engine parked again so Note::ModelUnloaded has been emitted.
    rig.wait_parked_after(before_unload);
    let mut saw_load = false;
    let mut saw_load_failed = false;
    let mut saw_phrase = false;
    let mut saw_unload = false;
    while let Ok(note) = notes.try_recv() {
        match note {
            Note::ModelLoaded { .. } => saw_load = true,
            Note::ModelLoadFailed { .. } => saw_load_failed = true,
            Note::ModelUnloaded { idle_ms } if idle_ms == DISTINCT_IDLE.as_millis() as u64 => {
                saw_unload = true;
            }
            Note::Phrase {
                millis: 1_600,
                words,
                transcribe_ms,
                wait_ms,
                ..
            } => {
                assert_eq!(words, 3);
                assert!(transcribe_ms >= 1, "transcribe_ms={transcribe_ms}");
                assert!(
                    wait_ms >= transcribe_ms,
                    "wait_ms={wait_ms} < transcribe_ms={transcribe_ms}"
                );
                saw_phrase = true;
            }
            Note::ModelUnloaded { .. } | Note::Phrase { .. } | Note::Backend { .. } => {}
        }
    }
    assert!(saw_load_failed, "expected Note::ModelLoadFailed");
    assert!(saw_load, "expected Note::ModelLoaded");
    assert!(saw_phrase, "expected Note::Phrase for the 1600 ms phrase");
    assert!(saw_unload, "expected Note::ModelUnloaded");
}

#[test]
fn a_session_that_stops_sending_audio_is_ended_and_frees_the_machine() {
    let rig = rig();
    let rig = Rig {
        voice: rig.voice.stalling_after(Duration::from_millis(300)),
        ..rig
    };
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    assert!(matches!(next(&events), Event::Phrase { .. }));
    // The window sends nothing more and never stops.
    assert_eq!(next(&events), Event::Failed(Failure::AudioStalled));
    assert!(rig.voice.wait_free(Duration::from_secs(10)));
    drop(session);
}

#[test]
fn the_service_s_end_stops_a_phrase_under_way() {
    let rig = rig();
    let (entered, _release) = gate_in(&rig.gate);
    let (sink, _events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    let Rig { voice, alive, .. } = rig;
    // The gate is never released: only the abort ends the phrase.
    drop(voice);
    assert_eq!(alive.load(Ordering::SeqCst), 0);
    drop(session);
}

#[test]
fn a_cancel_after_a_stop_sends_no_final() {
    let rig = rig();
    let (entered, release) = gate_in(&rig.gate);
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    session.stop().unwrap();
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    session.cancel();
    assert!(rig.voice.wait_free(Duration::from_secs(10)));
    drop(release);
    assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn audio_for_an_engine_that_failed_says_the_session_is_over() {
    let rig = rig();
    rig.panics.store(true, Ordering::SeqCst);
    let (sink, _events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    // The engine failed on the phrase and gave the machine back.
    assert!(rig.voice.wait_free(Duration::from_secs(10)));
    let mut said = Ok(Heard::Listening);
    for chunk in [speech(600), hush(600)].concat().chunks(3_200) {
        said = session.audio(chunk);
        if said.is_err() {
            break;
        }
    }
    assert_eq!(said, Err(AudioError::EngineGone));
}

#[test]
fn the_first_session_says_the_model_is_loading_until_it_is_loaded_and_the_next_does_not() {
    let rig = rig();
    for _ in 0..2 {
        let (mut session, events) = start_when_free(&rig.voice);
        send(&mut session, &speech(300));
        session.stop().unwrap();
        assert!(matches!(next(&events), Event::Phrase { .. }));
        assert!(matches!(next(&events), Event::Final { .. }));
    }
    let states: Vec<ModelState> = rig.states.try_iter().collect();
    assert_eq!(states, [ModelState::Loading, ModelState::Ready]);
    assert_eq!(rig.voice.models().state(), ModelState::Ready);
}

#[test]
fn model_unloads_after_idle_timeout_and_restarts_clock_on_session() {
    let (rig, clock) = rig_clock();
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    rig.wait_parked_after(0);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    // One millisecond before the idle timeout: still loaded.
    let before = rig.wait_cycles();
    rig.advance(&clock, IDLE_UNLOAD - Duration::from_millis(1));
    rig.wait_parked_after(before);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    // A new session joins the loaded model and restarts the idle clock on end.
    let before = rig.wait_cycles();
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    rig.wait_parked_after(before);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    // Almost a full IDLE_UNLOAD after session 2: still loaded.
    let before = rig.wait_cycles();
    rig.advance(&clock, IDLE_UNLOAD - Duration::from_millis(1));
    rig.wait_parked_after(before);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    // Crossing IDLE_UNLOAD drops the model.
    rig.advance(&clock, Duration::from_millis(1));
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("model unloaded");
    assert_eq!(rig.alive.load(Ordering::SeqCst), 0);

    // Next session reloads cleanly with at most one model alive at a time.
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    assert_eq!(rig.loads.load(Ordering::SeqCst), 2);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
    assert_eq!(rig.most.load(Ordering::SeqCst), 1);
}

#[test]
fn warm_up_loads_once_converges_repeated_calls_restarts_idle_clock_and_skips_when_unavailable() {
    let missing = rig_with(true, false, false);
    missing.voice.warm();
    let old = rig_with(false, true, false);
    old.voice.warm();
    assert_eq!(
        missing.loads.load(Ordering::SeqCst) + old.loads.load(Ordering::SeqCst),
        0
    );

    let (rig, clock) = rig_clock();
    let (load_entered, load_release) = gate_in(&rig.load_gate);
    rig.voice.warm();
    load_entered
        .recv_timeout(Duration::from_secs(10))
        .expect("warm-up started loading");
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Loading
    );
    // Repeated focus warm-ups during load coalesce and never start a second load.
    for _ in 0..9 {
        rig.voice.warm();
    }
    drop(load_release);
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Ready
    );
    rig.wait_parked_after(0);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
    assert_eq!(rig.most.load(Ordering::SeqCst), 1);

    // A warm-up near the deadline restarts the idle clock without reloading.
    let before = rig.wait_cycles();
    rig.advance(&clock, IDLE_UNLOAD - Duration::from_secs(10));
    rig.wait_parked_after(before);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    let before = rig.wait_cycles();
    rig.voice.warm();
    rig.wait_parked_after(before);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);

    let before = rig.wait_cycles();
    rig.advance(&clock, IDLE_UNLOAD - Duration::from_secs(10));
    rig.wait_parked_after(before);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    // Ten seconds later the restarted clock expires and unloads the model.
    rig.advance(&clock, Duration::from_secs(10));
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("model unloaded after restarted idle clock");
    assert_eq!(rig.alive.load(Ordering::SeqCst), 0);

    // Warming up after unload reloads once; a press right after waits for no load.
    rig.voice.warm();
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Loading
    );
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Ready
    );
    assert_eq!(rig.loads.load(Ordering::SeqCst), 2);
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    assert_eq!(rig.loads.load(Ordering::SeqCst), 2);
}

#[test]
fn session_joins_in_flight_warm_up_without_second_load_and_loses_no_audio() {
    let (rig, _clock) = rig_clock();
    let (load_entered, load_release) = gate_in(&rig.load_gate);
    rig.voice.warm();
    load_entered
        .recv_timeout(Duration::from_secs(10))
        .expect("warm-up entered loader");
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Loading
    );

    // A session starts and takes audio while the warm-up load is still running.
    let (sink, events) = events_sink();
    let mut session = rig
        .voice
        .start(None, sink)
        .expect("start succeeds during loading");
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    send(&mut session, &speech(600));

    drop(load_release);
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Ready
    );
    assert_eq!(next(&events), phrase(0, "phrase 1 800", (0, 800)));
    session.stop().unwrap();
    assert_eq!(next(&events), phrase(1, "phrase 2 900", (900, 1_800)));
    assert_eq!(
        next(&events),
        Event::Final {
            text: "phrase 1 800 phrase 2 900".to_owned(),
            capped: false
        }
    );
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.most.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
}

#[test]
fn session_starting_during_unload_waits_for_drop_reloads_and_loses_no_audio() {
    let (rig, clock) = rig_clock();
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    rig.wait_parked_after(0);

    let (drop_entered, drop_release) = gate_in(&rig.drop_gate);
    rig.advance(&clock, IDLE_UNLOAD);
    drop_entered
        .recv_timeout(Duration::from_secs(10))
        .expect("engine paused mid-unload");

    // Starting and recording during unload never blocks and loses no audio.
    let (sink, events) = events_sink();
    let mut session = rig
        .voice
        .start(None, sink)
        .expect("start succeeds during unload");
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    assert_eq!(
        rig.loads.load(Ordering::SeqCst),
        1,
        "reload waits until unload finishes"
    );

    drop(drop_release);
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("unload completed");
    assert_eq!(next(&events), phrase(0, "phrase 1 800", (0, 800)));
    session.stop().unwrap();
    assert_eq!(
        next(&events),
        Event::Final {
            text: "phrase 1 800".to_owned(),
            capped: false
        }
    );
    assert_eq!(rig.loads.load(Ordering::SeqCst), 2);
    assert_eq!(rig.most.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
}

#[test]
fn active_session_is_never_unloaded_while_running() {
    let (mut rig, clock) = rig_clock();
    rig.voice = rig
        .voice
        .unloading_after(Duration::from_secs(10))
        .stalling_after(Duration::from_secs(60));
    let (sink, events) = events_sink();
    let mut session = rig.voice.start(None, sink).unwrap();
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);

    // Advancing past the idle window while active keeps the model loaded.
    rig.advance(&clock, Duration::from_secs(15));
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Final { .. }));
    rig.wait_parked_after(0);

    // Once ended, the idle window applies and unloads the model.
    rig.advance(&clock, Duration::from_secs(10));
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("model unloaded once idle after session");
    assert_eq!(rig.alive.load(Ordering::SeqCst), 0);
}

#[test]
fn session_cancelled_during_unload_frees_machine_without_reloading() {
    let (rig, clock) = rig_clock();
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    rig.wait_parked_after(0);

    let (drop_entered, drop_release) = gate_in(&rig.drop_gate);
    rig.advance(&clock, IDLE_UNLOAD);
    drop_entered
        .recv_timeout(Duration::from_secs(10))
        .expect("engine paused mid-unload");

    let (sink, _events) = events_sink();
    let session = rig.voice.start(None, sink).unwrap();
    session.cancel();

    let before = rig.wait_cycles();
    drop(drop_release);
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("unload completed");
    assert!(rig.voice.wait_free(Duration::from_secs(10)));
    rig.wait_parked_after(before);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 0);
}

#[test]
fn failed_warm_up_does_not_retry_until_a_press_succeeds() {
    let (rig, clock) = rig_clock();
    rig.load_fails.store(true, Ordering::SeqCst);

    // First warm-up tries loading once and fails while the model file stays Ready.
    rig.voice.warm();
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Loading
    );
    assert_eq!(
        rig.states.recv_timeout(Duration::from_secs(10)).unwrap(),
        ModelState::Ready
    );
    rig.wait_parked_after(0);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 0);

    // Subsequent focus warm-ups do not retry the broken load.
    for _ in 0..5 {
        let before = rig.wait_cycles();
        rig.voice.warm();
        rig.wait_parked_after(before);
    }
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert!(rig.states.try_recv().is_err());

    // Even once loading would succeed, warm stays quiet until an explicit press runs.
    rig.load_fails.store(false, Ordering::SeqCst);
    let before = rig.wait_cycles();
    rig.voice.warm();
    rig.wait_parked_after(before);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);

    // A press loads, succeeds, and re-enables future warm-ups after an idle unload.
    let before = rig.wait_cycles();
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    rig.wait_parked_after(before);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 2);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    let before = rig.wait_cycles();
    rig.advance(&clock, IDLE_UNLOAD);
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("model unloaded");
    rig.wait_parked_after(before);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 0);

    let before = rig.wait_cycles();
    rig.voice.warm();
    rig.wait_parked_after(before);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 3);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);

    // A failed press also suppresses follow-up warm retries until a press succeeds.
    let before = rig.wait_cycles();
    rig.advance(&clock, IDLE_UNLOAD);
    rig.unloaded
        .recv_timeout(Duration::from_secs(10))
        .expect("model unloaded again");
    rig.wait_parked_after(before);
    rig.load_fails.store(true, Ordering::SeqCst);
    let before_press = rig.wait_cycles();
    let (sink, events) = events_sink();
    let failed = rig.voice.start(None, sink).unwrap();
    assert_eq!(next(&events), Event::Failed(Failure::ModelFailed));
    assert!(rig.voice.wait_free(Duration::from_secs(10)));
    drop(failed);
    rig.wait_parked_after(before_press);
    assert_eq!(rig.loads.load(Ordering::SeqCst), 4);
    for _ in 0..3 {
        let before = rig.wait_cycles();
        rig.voice.warm();
        rig.wait_parked_after(before);
    }
    assert_eq!(rig.loads.load(Ordering::SeqCst), 4);
}

/// The engine's C++ build puts only the folders that hold a library on the
/// library path every test binary of a run gets (`PATH` on Windows), never
/// its whole CMake tree, which made `PATH` too long for `cmd.exe` to start
/// `powershell.exe` in every other crate's tests
/// (vendor/whisper-rs-sys/PATCHES.md).
#[test]
fn the_engine_s_build_puts_few_folders_on_the_library_path() {
    let name = if cfg!(windows) {
        "PATH"
    } else if cfg!(target_os = "macos") {
        "DYLD_FALLBACK_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let value = std::env::var_os(name).unwrap_or_default();
    let folders: Vec<_> = std::env::split_paths(&value)
        .filter(|folder| folder.to_string_lossy().contains("whisper-rs-sys"))
        .collect();
    println!("{} whisper-rs-sys folders on {name}", folders.len());
    assert!(folders.len() <= 8, "{folders:#?}");
}
