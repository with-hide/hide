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
    alive: Arc<AtomicUsize>,
    dropped: mpsc::Sender<()>,
    /// Taken by the drop, which waits at it, as freeing a model takes time.
    drop_gate: Arc<Mutex<Option<Gate>>>,
    /// Set, a phrase panics the engine.
    panics: Arc<AtomicBool>,
}

struct Gate {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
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
        let _ = self.dropped.send(());
    }
}

struct Rig {
    voice: Voice,
    _dir: tempfile::TempDir,
    loads: Arc<AtomicUsize>,
    alive: Arc<AtomicUsize>,
    gate: Arc<Mutex<Option<Gate>>>,
    dropped: mpsc::Receiver<()>,
    drop_gate: Arc<Mutex<Option<Gate>>>,
    panics: Arc<AtomicBool>,
    /// The most models alive at once.
    most: Arc<AtomicUsize>,
    /// Every change of the model's state.
    states: Receiver<ModelState>,
}

fn rig_with(idle: Duration, cpu: bool, model_on_disk: bool, load_fails: bool) -> Rig {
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
    let gate = Arc::new(Mutex::new(None));
    let drop_gate = Arc::new(Mutex::new(None));
    let panics = Arc::new(AtomicBool::new(false));
    let most = Arc::new(AtomicUsize::new(0));
    let (dropped_tx, dropped) = mpsc::channel();
    let loader: Loader = {
        let (loads, alive, gate, drop_gate, panics, most) = (
            Arc::clone(&loads),
            Arc::clone(&alive),
            Arc::clone(&gate),
            Arc::clone(&drop_gate),
            Arc::clone(&panics),
            Arc::clone(&most),
        );
        Box::new(move || {
            loads.fetch_add(1, Ordering::SeqCst);
            if load_fails {
                return Err(EngineFailed);
            }
            let now = alive.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            Ok(Box::new(Fake {
                count: 0,
                gate: Arc::clone(&gate),
                alive: Arc::clone(&alive),
                dropped: dropped_tx.clone(),
                drop_gate: Arc::clone(&drop_gate),
                panics: Arc::clone(&panics),
            }) as Box<dyn Transcriber>)
        })
    };
    Rig {
        voice: Voice::with(models, loader, idle, cpu),
        _dir: dir,
        loads,
        alive,
        gate,
        dropped,
        drop_gate,
        panics,
        most,
        states,
    }
}

fn rig() -> Rig {
    rig_with(Duration::from_secs(60), true, true, false)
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
    let missing = rig_with(Duration::from_secs(60), true, false, false);
    let (sink, _) = events_sink();
    assert_eq!(
        missing.voice.start(None, sink).err(),
        Some(StartRefusal::ModelMissing)
    );
    let old = rig_with(Duration::from_secs(60), false, true, false);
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
    let rig = rig_with(Duration::from_secs(60), true, true, true);
    let (sink, events) = events_sink();
    let _session = rig.voice.start(None, sink).unwrap();
    assert_eq!(next(&events), Event::Failed(Failure::ModelFailed));
    let (_next, _) = start_when_free(&rig.voice);
}

#[test]
fn the_model_is_loaded_once_kept_across_sessions_and_dropped_when_idle() {
    let rig = rig_with(Duration::from_millis(300), true, true, false);
    for _ in 0..2 {
        let (mut session, events) = start_when_free(&rig.voice);
        send(&mut session, &speech(600));
        session.stop().unwrap();
        assert!(matches!(next(&events), Event::Phrase { .. }));
        assert!(matches!(next(&events), Event::Final { .. }));
    }
    assert_eq!(rig.loads.load(Ordering::SeqCst), 1);
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
    rig.dropped
        .recv_timeout(Duration::from_secs(10))
        .expect("dropped once idle");
    assert_eq!(rig.alive.load(Ordering::SeqCst), 0);
    // The next session loads it again.
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert_eq!(rig.loads.load(Ordering::SeqCst), 2);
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
fn a_start_while_the_idle_engine_frees_its_model_waits_and_one_model_lives_at_a_time() {
    let rig = rig_with(Duration::from_millis(100), true, true, false);
    let (dropping, release) = gate_in(&rig.drop_gate);
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(300));
    session.stop().unwrap();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert!(matches!(next(&events), Event::Final { .. }));
    drop(session);
    // The idle engine is freeing its model, which takes a while.
    dropping.recv_timeout(Duration::from_secs(10)).unwrap();
    std::thread::scope(|scope| {
        let (started_tx, started) = mpsc::channel();
        let voice = &rig.voice;
        let starting = scope.spawn(move || {
            let (sink, events) = events_sink();
            let session = voice.start(None, sink);
            let _ = started_tx.send(());
            (session, events)
        });
        // The start waits for the free rather than run beside it.
        assert!(started.recv_timeout(Duration::from_millis(300)).is_err());
        drop(release);
        let (first, events) = starting.join().unwrap();
        let mut first = first.expect("a free machine once the model is freed");
        let (other, _) = events_sink();
        assert_eq!(voice.start(None, other).err(), Some(StartRefusal::Busy));
        send(&mut first, &speech(300));
        first.stop().unwrap();
        assert!(matches!(next(&events), Event::Phrase { .. }));
        assert!(matches!(next(&events), Event::Final { .. }));
    });
    assert_eq!(rig.loads.load(Ordering::SeqCst), 2);
    assert_eq!(
        rig.most.load(Ordering::SeqCst),
        1,
        "never two models at once"
    );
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
