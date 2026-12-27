//! The dictation wire as a window meets it: every frame checked against
//! `contracts/hided-ws.schema.json`, with a stand-in engine in place of a
//! model.

use super::*;
use hide_voice::{Loader, ModelSpec, ModelStore, Transcriber};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn schema() -> Value {
    serde_json::from_str(include_str!("../../../contracts/hided-ws.schema.json")).unwrap()
}

/// Checks `frame` against its `$def` and the server frame's types.
fn assert_frame(frame: &str, def: &str) -> Value {
    let schema = schema();
    let frame: Value = serde_json::from_str(frame).unwrap();
    let kinds = &schema["$defs"]["serverFrame"]["properties"]["type"]["enum"];
    assert!(
        kinds.as_array().unwrap().contains(&frame["type"]),
        "{} is not a server frame type",
        frame["type"]
    );
    assert_valid(&schema["$defs"][def], &frame["payload"], def);
    frame
}

fn assert_valid(def: &Value, instance: &Value, name: &str) {
    assert!(def.is_object(), "no $def {name}");
    let validator = jsonschema::validator_for(def).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(instance)
        .map(|error| format!("{} at {}", error, error.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{name}: {instance} {errors:?}");
}

fn assert_invalid(def: &str, instance: Value) {
    let schema = schema();
    let validator = jsonschema::validator_for(&schema["$defs"][def]).unwrap();
    assert!(!validator.is_valid(&instance), "{def} took {instance}");
}

/// A stand-in engine: each phrase reads as `말 <n> words`; while a gate is
/// set, its second phrase says it reached the gate and waits there until
/// the gate is released, so the first one's result is on its way by then.
struct Fake {
    count: usize,
    gate: Gate,
}

impl Transcriber for Fake {
    fn transcribe(
        &mut self,
        _samples: &[f32],
        _language: Option<&'static str>,
        _abort: &Arc<AtomicBool>,
    ) -> Result<String, hide_voice::EngineFailed> {
        let gated = if self.count == 1 {
            self.gate.lock().unwrap().take()
        } else {
            None
        };
        if let Some((entered, release)) = gated {
            let _ = entered.send(());
            let _ = release.recv();
        }
        self.count += 1;
        Ok(format!("말 {} words", self.count))
    }
}

/// Where the stand-in engine reached its gate, and what releases it.
type GateEnds = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
type Gate = Arc<std::sync::Mutex<Option<GateEnds>>>;

/// A dictation service whose model is in place when `ready`.
pub(crate) fn dictation(ready: bool) -> (Arc<Dictation>, tempfile::TempDir) {
    let (dictation, dir, _) = rig(ready, true);
    (dictation, dir)
}

/// A dictation service, its processor able to run the engine when `cpu`,
/// and the gate its stand-in engine waits at.
fn rig(ready: bool, cpu: bool) -> (Arc<Dictation>, tempfile::TempDir, Gate) {
    rig_using(ready, cpu, Box::new(|| ()))
}

/// [`rig`], telling `used` when a session's words came out.
fn rig_using(ready: bool, cpu: bool, used: Used) -> (Arc<Dictation>, tempfile::TempDir, Gate) {
    let dir = tempfile::tempdir().unwrap();
    if ready {
        std::fs::write(dir.path().join("model.bin"), b"four").unwrap();
    }
    let (model, _) = watch::channel(ModelState::Missing);
    let told = model.clone();
    let spec = ModelSpec {
        file: "model.bin",
        url: "http://127.0.0.1:9/never",
        sha256: "unused",
        size: 4,
    };
    let models = ModelStore::new(dir.path().to_owned(), spec, move |state| {
        told.send_replace(state);
    });
    let gate: Gate = Arc::default();
    let shared = Arc::clone(&gate);
    let loader: Loader = Box::new(move || {
        Ok(Box::new(Fake {
            count: 0,
            gate: Arc::clone(&shared),
        }) as Box<dyn Transcriber>)
    });
    let voice = Voice::with(models, loader, cpu);
    (Dictation::around(voice, model, used), dir, gate)
}

pub(crate) fn speech(ms: usize) -> Vec<u8> {
    hide_voice::sample::pcm(&hide_voice::sample::speech(ms))
}

fn hush(ms: usize) -> Vec<u8> {
    hide_voice::sample::pcm(&hide_voice::sample::hush(ms))
}

/// The header of a binary audio frame, as a window frames one.
fn audio_header(session: &str) -> Value {
    json!({"type": "voice_audio", "session": session})
}

/// Sends `pcm` as a window does, about 100 ms a frame; what came back.
fn send(connection: &mut Connection, session: &str, pcm: &[u8]) -> Vec<String> {
    let header = audio_header(session);
    assert_valid(
        &schema()["$defs"]["voiceAudioHeader"],
        &header,
        "voiceAudioHeader",
    );
    pcm.chunks(3_200)
        .flat_map(|chunk| connection.audio(&header, chunk).expect("a voice frame"))
        .collect()
}

async fn next(connection: &mut Connection) -> String {
    tokio::time::timeout(Duration::from_secs(10), connection.next())
        .await
        .expect("a frame")
}

/// The next frame that is not the model's state, whose states it keeps in
/// `models`.
async fn next_result(connection: &mut Connection, models: &mut Vec<String>) -> String {
    loop {
        let frame = next(connection).await;
        let read: Value = serde_json::from_str(&frame).unwrap();
        if read["type"] != "voice_model" {
            return frame;
        }
        assert_frame(&frame, "voiceModel");
        models.push(read["payload"]["state"].as_str().unwrap().to_owned());
    }
}

fn start(session: &str) -> Value {
    let payload = json!({"session": session, "language": "ko"});
    assert_valid(&schema()["$defs"]["voiceStart"], &payload, "voiceStart");
    payload
}

#[test]
fn the_contract_names_every_kind_and_frame_the_daemon_speaks() {
    let schema = schema();
    let overview = schema["$defs"]["voice"]["description"].as_str().unwrap();
    for kind in KINDS {
        assert!(
            overview.contains(&format!("`{kind}`")),
            "{kind} missing from voice"
        );
        assert_eq!(
            crate::server::event_class::class_of(kind),
            Some(crate::server::event_class::Class::OwnWindow),
            "{kind}"
        );
    }
    assert_eq!(
        schema["$defs"]["voiceAudioHeader"]["properties"]["type"]["const"],
        AUDIO
    );
    // The reasons the daemon sends are the ones the contract lists.
    for reason in Reason::ALL {
        assert_frame(&error_frame(Some("s"), reason), "voiceError");
    }
    let listed: Vec<&str> = schema["$defs"]["voiceError"]["properties"]["reason"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|reason| reason.as_str().unwrap())
        .collect();
    let sent: Vec<&str> = Reason::ALL.iter().map(|reason| reason.as_str()).collect();
    assert_eq!(listed, sent);
    for state in [
        ModelState::Missing,
        ModelState::Downloading { percent: 42 },
        ModelState::Ready,
        ModelState::Loading,
        ModelState::Failed(hide_voice::DownloadFailure::Network),
        ModelState::Failed(hide_voice::DownloadFailure::Checksum),
        ModelState::Failed(hide_voice::DownloadFailure::Disk),
    ] {
        assert_frame(
            &model_frame(state, hide_voice::DICTATION.size),
            "voiceModel",
        );
    }
    // The contract refuses what the daemon never sends.
    assert_invalid(
        "voiceError",
        json!({"session": null, "reason": "microphone_denied"}),
    );
    assert_invalid(
        "voiceModel",
        json!({"state": "ready", "percent": null, "reason": null}),
    );
    assert_invalid("voiceStart", json!({"session": "", "language": null}));
    assert_invalid("voiceStart", json!({"session": "s", "language": "Korean"}));
    assert_invalid("voiceSession", json!({"session": "s", "extra": 1}));
    assert_invalid(
        "voicePhrase",
        json!({"session": "s", "index": 0, "text": ""}),
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dictation_comes_back_phrase_by_phrase_then_whole() {
    let uses = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = Arc::clone(&uses);
    let (dictation, _dir, _) = rig_using(
        true,
        true,
        Box::new(move || {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }),
    );
    let mut window = dictation.connection();
    let mut models = Vec::new();
    let ready = assert_frame(
        &window.event("voice_model_read", &json!({}))[0],
        "voiceModel",
    );
    assert_eq!(ready["payload"]["state"], "ready");
    assert!(window.event("voice_start", &start("s1")).is_empty());
    assert!(send(&mut window, "s1", &speech(1_000)).is_empty());
    assert!(send(&mut window, "s1", &hush(1_400)).is_empty());
    let phrase = assert_frame(&next_result(&mut window, &mut models).await, "voicePhrase");
    assert_eq!(
        phrase["payload"],
        // Its span, from 0 to 200 ms after its last sound, says when it was said.
        json!({"session": "s1", "index": 0, "text": "말 1 words", "start_ms": 0, "end_ms": 1_200})
    );
    let end = assert_frame(
        &next_result(&mut window, &mut models).await,
        "voiceUtteranceEnd",
    );
    assert_eq!(end["payload"], json!({"session": "s1"}));
    assert!(send(&mut window, "s1", &speech(600)).is_empty());
    assert_valid(
        &schema()["$defs"]["voiceSession"],
        &json!({"session": "s1"}),
        "voiceSession",
    );
    assert!(
        window
            .event("voice_stop", &json!({"session": "s1"}))
            .is_empty()
    );
    let phrase = assert_frame(&next_result(&mut window, &mut models).await, "voicePhrase");
    assert_eq!(phrase["payload"]["index"], 1);
    let last = assert_frame(&next_result(&mut window, &mut models).await, "voiceFinal");
    assert_eq!(
        last["payload"],
        json!({"session": "s1", "text": "말 1 words 말 2 words", "capped": false})
    );
    // Words that came out tell the core voice was used (`hide_feature_used:voice`).
    assert_eq!(uses.load(std::sync::atomic::Ordering::SeqCst), 1);
    // A window that follows the model saw it load for the first session.
    assert!(
        models
            .iter()
            .all(|state| state == "loading" || state == "ready"),
        "{models:?}"
    );
    assert_eq!(*dictation.model.borrow(), ModelState::Ready);
    // Audio and a stop sent before the window read its final are dropped.
    assert!(send(&mut window, "s1", &speech(100)).is_empty());
    assert!(
        window
            .event("voice_stop", &json!({"session": "s1"}))
            .is_empty()
    );
    // A session that heard no words is no use of voice.
    assert!(window.event("voice_start", &start("s2")).is_empty());
    assert!(send(&mut window, "s2", &hush(600)).is_empty());
    assert!(
        window
            .event("voice_stop", &json!({"session": "s2"}))
            .is_empty()
    );
    let silent = assert_frame(&next_result(&mut window, &mut models).await, "voiceFinal");
    assert_eq!(silent["payload"]["text"], "");
    assert_eq!(uses.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_dictation_runs_per_machine_and_a_closed_connection_ends_its_own() {
    let (dictation, _dir) = dictation(true);
    let mut first = dictation.connection();
    let mut second = dictation.connection();
    assert!(first.event("voice_start", &start("a")).is_empty());
    let busy = assert_frame(&second.event("voice_start", &start("b"))[0], "voiceError");
    assert_eq!(busy["payload"], json!({"session": "b", "reason": "busy"}));
    let again = assert_frame(&first.event("voice_start", &start("c"))[0], "voiceError");
    assert_eq!(again["payload"]["reason"], "busy");
    // The first window closes: its session ends and the machine is free.
    drop(first);
    let free = tokio::task::block_in_place(|| dictation.voice.wait_free(Duration::from_secs(10)));
    assert!(free, "still busy");
    assert!(second.event("voice_start", &start("b")).is_empty());
    // A cancel ends it with nothing more sent.
    assert!(send(&mut second, "b", &speech(600)).is_empty());
    assert!(
        second
            .event("voice_cancel", &json!({"session": "b"}))
            .is_empty()
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(300), second.next())
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_without_the_model_says_so_and_a_download_is_followed() {
    let (dictation, _dir) = dictation(false);
    let mut window = dictation.connection();
    let missing =
        assert_frame(&window.event("voice_start", &start("s"))[0], "voiceError")["payload"].clone();
    assert_eq!(missing, json!({"session": "s", "reason": "model_missing"}));
    let state = assert_frame(
        &window.event("voice_model_read", &json!({}))[0],
        "voiceModel",
    );
    assert_eq!(state["payload"]["state"], "missing");
    // Its download (to a port nothing answers) is followed to its end.
    let asked = assert_frame(
        &window.event("voice_model_download", &json!({}))[0],
        "voiceModel",
    );
    assert_eq!(asked["payload"]["state"], "downloading");
    let failed = loop {
        let frame = assert_frame(&next(&mut window).await, "voiceModel");
        if frame["payload"]["state"] != "downloading" {
            break frame;
        }
    };
    assert_eq!(failed["payload"]["state"], "failed");
    assert_eq!(failed["payload"]["reason"], "network");
}

#[test]
fn what_the_contract_does_not_allow_is_refused_as_such() {
    let (dictation, _dir) = dictation(true);
    let mut window = dictation.connection();
    let reason = |frames: Vec<String>| {
        assert_frame(&frames[0], "voiceError")["payload"]["reason"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(
        reason(window.event("voice_start", &json!({}))),
        "invalid_request"
    );
    assert_eq!(
        reason(window.event("voice_start", &json!({"session": "s", "language": "xx"}))),
        "invalid_request"
    );
    assert_eq!(
        reason(window.event("voice_stop", &json!({"session": "nobody"}))),
        "unknown_session"
    );
    assert_eq!(
        reason(window.audio(&audio_header("nobody"), &[0, 0]).unwrap()),
        "unknown_session"
    );
    assert!(window.event("voice_start", &start("s")).is_empty());
    assert_eq!(
        reason(window.audio(&audio_header("s"), &[0, 0, 0]).unwrap()),
        "invalid_request"
    );
    // A binary frame of another kind is not dictation's.
    assert!(
        window
            .audio(&json!({"request_id": "r", "offset": 0, "eof": true}), &[1])
            .is_none()
    );
}

#[test]
fn a_test_s_own_model_reads_ready_and_is_never_downloaded() {
    let home = tempfile::tempdir().unwrap();
    let model = home.path().join("tiny.bin");
    std::fs::write(&model, b"ggml").unwrap();
    let dictation = Dictation::new(home.path(), Some((model, 4)), Box::new(|| ()));
    let mut window = dictation.connection();
    for kind in ["voice_model_read", "voice_model_download"] {
        let frame = assert_frame(&window.event(kind, &json!({}))[0], "voiceModel");
        assert_eq!(
            frame["payload"],
            json!({"state": "ready", "percent": null, "reason": null, "size_bytes": 4})
        );
    }
    assert!(!hide_kit::layout::voice_models(home.path()).exists());
}

#[test]
fn a_processor_the_engine_cannot_run_on_is_offered_no_model() {
    let (dictation, dir, _) = rig(false, false);
    let mut window = dictation.connection();
    for kind in ["voice_model_read", "voice_model_download"] {
        let refused = assert_frame(&window.event(kind, &json!({}))[0], "voiceError");
        assert_eq!(
            refused["payload"],
            json!({"session": null, "reason": "cpu_unsupported"})
        );
    }
    // Nothing was downloaded.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_session_sends_nothing_more_even_what_was_on_its_way() {
    let (dictation, _dir, gate) = rig(true, true);
    let (entered_tx, entered) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    *gate.lock().unwrap() = Some((entered_tx, released));
    let mut window = dictation.connection();
    assert!(window.event("voice_start", &start("s")).is_empty());
    for _ in 0..2 {
        assert!(send(&mut window, "s", &speech(600)).is_empty());
        assert!(send(&mut window, "s", &hush(600)).is_empty());
    }
    // The first phrase's text waits to be sent and the engine reads the
    // second when the window cancels.
    tokio::task::block_in_place(|| entered.recv_timeout(Duration::from_secs(10))).unwrap();
    assert!(
        window
            .event("voice_cancel", &json!({"session": "s"}))
            .is_empty()
    );
    drop(release);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), window.next())
            .await
            .is_err()
    );
    // A session that reuses the id gets only its own results.
    let free = tokio::task::block_in_place(|| dictation.voice.wait_free(Duration::from_secs(10)));
    assert!(free);
    assert!(window.event("voice_start", &start("s")).is_empty());
    assert!(send(&mut window, "s", &speech(600)).is_empty());
    assert!(send(&mut window, "s", &hush(600)).is_empty());
    let phrase = assert_frame(&next(&mut window).await, "voicePhrase");
    assert_eq!(phrase["payload"]["index"], 0);
}

#[test]
fn a_view_of_another_machine_answers_its_voice_frames_here_and_passes_the_rest_on() {
    let (dictation, _dir) = dictation(true);
    let mut view = dictation.connection();
    let read = json!({"schema_version": 2, "kind": "voice_model_read", "payload": {}});
    let answered = text_here(&mut view, &read.to_string()).expect("answered here");
    assert_eq!(
        assert_frame(&answered[0], "voiceModel")["payload"]["state"],
        "ready"
    );
    let warm = json!({"schema_version": 2, "kind": "voice_model_warm", "payload": {}});
    assert_eq!(
        text_here(&mut view, &warm.to_string()),
        Some(Vec::new()),
        "remote view warms this machine's engine without forwarding to the host"
    );
    // Another kind, even one whose text names a voice kind, goes on.
    let key = json!({"schema_version": 2, "kind": "key", "payload": {"text": "\"voice_start"}});
    assert!(text_here(&mut view, &key.to_string()).is_none());
    // So does an attachment's binary frame.
    assert!(
        view.audio(&json!({"request_id": "r", "offset": 0, "eof": true}), &[1])
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn voice_model_warm_loads_once_and_does_nothing_when_missing_or_unsupported() {
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("model.bin"), b"four").unwrap();
    let (model, _) = watch::channel(ModelState::Missing);
    let told = model.clone();
    let spec = ModelSpec {
        file: "model.bin",
        url: "http://127.0.0.1:9/never",
        sha256: "unused",
        size: 4,
    };
    let models = ModelStore::new(dir.path().to_owned(), spec, move |state| {
        told.send_replace(state);
    });
    let loads_for_loader = Arc::clone(&loads);
    let loader: Loader = Box::new(move || {
        loads_for_loader.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Box::new(Fake {
            count: 0,
            gate: Arc::default(),
        }) as Box<dyn Transcriber>)
    });
    let dictation = Dictation::around(Voice::with(models, loader, true), model, Box::new(|| ()));
    let mut window = dictation.connection();
    let ready = assert_frame(
        &window.event("voice_model_read", &json!({}))[0],
        "voiceModel",
    );
    assert_eq!(ready["payload"]["state"], "ready");
    assert!(window.event("voice_model_warm", &json!({})).is_empty());
    // Wait until the warm-up load transitions back to ready.
    let mut saw_ready = false;
    for _ in 0..2 {
        let frame = assert_frame(&next(&mut window).await, "voiceModel");
        if frame["payload"]["state"] == "ready" {
            saw_ready = true;
            break;
        }
    }
    assert!(saw_ready, "warm-up reaches ready");
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);

    // Pressing start right after uses the already-loaded model with no reload.
    assert!(window.event("voice_start", &start("s1")).is_empty());
    assert!(send(&mut window, "s1", &speech(600)).is_empty());
    assert!(
        window
            .event("voice_stop", &json!({"session": "s1"}))
            .is_empty()
    );
    let mut models_seen = Vec::new();
    let _phrase = assert_frame(
        &next_result(&mut window, &mut models_seen).await,
        "voicePhrase",
    );
    let _final = assert_frame(
        &next_result(&mut window, &mut models_seen).await,
        "voiceFinal",
    );
    assert!(
        models_seen.is_empty(),
        "no reload on start: {models_seen:?}"
    );
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);

    // Missing model or unsupported CPU: silent no-op (no error, no download).
    for (ready, cpu) in [(false, true), (true, false)] {
        let (dictation, dir, _) = rig(ready, cpu);
        let mut window = dictation.connection();
        assert!(window.event("voice_model_warm", &json!({})).is_empty());
        if !ready {
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }
}

#[test]
fn latency_diagnostic_records_carry_timings_and_never_spoken_words() {
    assert_eq!(
        note_record(hide_voice::Note::ModelLoaded { load_ms: 412 }),
        json!({"component": "voice", "kind": "voice.model_loaded", "load_ms": 412})
    );
    assert_eq!(
        note_record(hide_voice::Note::ModelLoadFailed { load_ms: 85 }),
        json!({"component": "voice", "kind": "voice.model_load_failed", "load_ms": 85})
    );
    assert_eq!(
        note_record(hide_voice::Note::ModelUnloaded { idle_ms: 2_700_000 }),
        json!({"component": "voice", "kind": "voice.model_unloaded", "idle_ms": 2_700_000})
    );
    assert_eq!(
        note_record(hide_voice::Note::Phrase {
            session: 3,
            millis: 2_800,
            words: 4,
            transcribe_ms: 165,
            wait_ms: 172,
        }),
        json!({
            "component": "voice",
            "kind": "voice.phrase",
            "engine_session": 3,
            "millis": 2_800,
            "words": 4,
            "transcribe_ms": 165,
            "wait_ms": 172,
        })
    );
    assert_eq!(
        ended_record("s1", "stopped", Some(180)),
        json!({"component": "voice", "kind": "voice.ended", "session": "s1", "how": "stopped", "stop_ms": 180})
    );
    assert_eq!(
        ended_record("s1", "cancelled", None),
        json!({"component": "voice", "kind": "voice.ended", "session": "s1", "how": "cancelled", "stop_ms": null})
    );
}
