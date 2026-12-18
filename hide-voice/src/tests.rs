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
    let models = ModelStore::new(dir.path().to_owned(), spec, |_| {});
    let loads = Arc::new(AtomicUsize::new(0));
    let alive = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(Mutex::new(None));
    let (dropped_tx, dropped) = mpsc::channel();
    let loader: Loader = {
        let (loads, alive, gate) = (Arc::clone(&loads), Arc::clone(&alive), Arc::clone(&gate));
        Box::new(move || {
            loads.fetch_add(1, Ordering::SeqCst);
            if load_fails {
                return Err(EngineFailed);
            }
            alive.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Fake {
                count: 0,
                gate: Arc::clone(&gate),
                alive: Arc::clone(&alive),
                dropped: dropped_tx.clone(),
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
    }
}

fn rig() -> Rig {
    rig_with(Duration::from_secs(60), true, true, false)
}

fn events_sink() -> (Sink, Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
    (Box::new(move |event| tx.send(event).is_ok()), rx)
}

/// `ms` of a voice: a tone with a syllable gap every 400 ms.
fn speech(ms: usize) -> Vec<u8> {
    (0..ms * RATE / 1000)
        .flat_map(|i| {
            let t = i as f32 / RATE as f32;
            let loud = if (4_800..6_080).contains(&(i % 6_400)) {
                0.001
            } else {
                0.2
            };
            (((t * 220.0 * std::f32::consts::TAU).sin() * loud * 32_767.0) as i16).to_le_bytes()
        })
        .collect()
}

fn hush(ms: usize) -> Vec<u8> {
    (0..ms * RATE / 1000)
        .flat_map(|i| (if i % 2 == 0 { 30_i16 } else { -30 }).to_le_bytes())
        .collect()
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

fn phrase(index: u32, text: &str) -> Event {
    Event::Phrase {
        index,
        text: text.to_owned(),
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
    assert_eq!(next(&events), phrase(0, "phrase 1 1500"));
    send(&mut session, &speech(800));
    session.stop();
    // The phrase under way at the stop is transcribed with what was heard.
    assert_eq!(next(&events), phrase(1, "phrase 2 1100"));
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
    assert_eq!(next(&events), phrase(0, "phrase 1 800"));
    assert_eq!(next(&events), Event::UtteranceEnd);
    // The session goes on listening.
    send(&mut session, &speech(600));
    send(&mut session, &hush(600));
    assert_eq!(next(&events), phrase(1, "phrase 2 1100"));
}

#[test]
fn one_session_runs_per_machine_until_the_engine_is_done_with_it() {
    let rig = rig();
    let (sink, _events) = events_sink();
    let session = rig.voice.start(None, sink).unwrap();
    let (other, _) = events_sink();
    assert_eq!(rig.voice.start(None, other).err(), Some(StartRefusal::Busy));
    session.stop();
    let (_next, _) = start_when_free(&rig.voice);
}

#[test]
fn a_cancel_stops_the_phrase_under_way_sends_nothing_more_and_frees_the_machine() {
    let rig = rig();
    let (release, gate) = mpsc::channel();
    let (entered_tx, entered) = mpsc::channel();
    *rig.gate.lock().unwrap() = Some(Gate {
        entered: entered_tx,
        release: gate,
    });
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
    assert_eq!(next(&events), phrase(0, "phrase 1 700"));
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
    assert_eq!(session.audio(&[1, 2, 3]), Err(InvalidAudio));
    assert_eq!(
        session.audio(&vec![0; MAX_CHUNK_BYTES + 2]),
        Err(InvalidAudio)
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
        session.stop();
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
    session.stop();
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
        session.stop();
        assert!(matches!(next(&events), Event::Phrase { .. }));
        assert!(matches!(next(&events), Event::Final { .. }));
    }
}

#[test]
fn the_service_s_end_drops_the_model_before_it_returns() {
    let rig = rig();
    let (mut session, events) = start_when_free(&rig.voice);
    send(&mut session, &speech(600));
    session.stop();
    assert!(matches!(next(&events), Event::Phrase { .. }));
    assert_eq!(rig.alive.load(Ordering::SeqCst), 1);
    let Rig { voice, alive, .. } = rig;
    drop(voice);
    assert_eq!(alive.load(Ordering::SeqCst), 0);
}
