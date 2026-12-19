//! A real recording through real Whisper, phrase by phrase.
//!
//! Ignored by default: it downloads a pinned model once, and a test that
//! needs the network must never fail CI at random (docs/testing/flaky.md).
//! The verify checker runs it on the Mac mini, with the model cached in the
//! folder `HIDE_TEST_VOICE_MODELS` names:
//!
//! ```sh
//! HIDE_TEST_VOICE_MODELS=~/.cache/hide-voice-test \
//!   bash scripts/verify-cargo.sh test-scoped -p hide-voice --test it -- --ignored --nocapture
//! ```
//!
//! `HIDE_TEST_VOICE_SPEC=dictation` runs it with the model dictation ships
//! with instead of the small one.

use hide_voice::{
    Event, ModelSpec, ModelState, ModelStore, RATE, Voice, cpu_supported, whisper_loader,
};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Whisper small, quantized: small enough to cache, and the smallest that
/// still writes Korean as Korean.
const SMALL: ModelSpec = ModelSpec {
    file: "ggml-small-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
    sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    size: 190_085_487,
};

/// "오늘 pull request 리뷰를 끝냈어요." and, after a 1.3 s pause,
/// "다음은 Windows build를 확인할게요.", spoken by a Korean voice at
/// 16 kHz: two phrases and the end of an utterance between them.
const RECORDING: &[u8] = include_bytes!("../fixtures/korean-english.wav");

/// A single continuous ~13 s Korean phrase (180 ms breaths, under
/// `PHRASE_PAUSE_MS`) ending with "...팀에 공유할 예정입니다.": protects
/// against encoder context truncation or decoding settings that cause Whisper
/// to repeat the final clause on long phrases.
const LONG_PHRASE: &[u8] = include_bytes!("../fixtures/long-phrase.wav");

fn models() -> PathBuf {
    std::env::var_os("HIDE_TEST_VOICE_MODELS")
        .map(PathBuf::from)
        .expect("HIDE_TEST_VOICE_MODELS names the folder the test model is cached in")
}

/// The model, downloaded into the cache the first time.
fn ready(spec: ModelSpec) -> std::sync::Arc<ModelStore> {
    let (told, states) = mpsc::channel();
    let told = std::sync::Mutex::new(told);
    let store = ModelStore::new(models(), spec, move |state| {
        let _ = told.lock().unwrap().send(state);
    });
    if store.download() != ModelState::Ready {
        loop {
            match states.recv_timeout(Duration::from_secs(30 * 60)) {
                Ok(ModelState::Ready) => break,
                Ok(ModelState::Failed(failure)) => panic!("the download failed: {failure:?}"),
                Ok(_) => {}
                Err(_) => panic!("the model took too long"),
            }
        }
    }
    store
}

/// The samples of a 16 kHz mono 16-bit WAV file, as its bytes.
fn pcm(wav: &[u8]) -> &[u8] {
    assert_eq!(&wav[..4], b"RIFF");
    let mut at = 12;
    while at + 8 <= wav.len() {
        let size = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
        if &wav[at..at + 4] == b"fmt " {
            let format = &wav[at + 8..];
            assert_eq!(u16::from_le_bytes([format[2], format[3]]), 1, "mono");
            let rate = u32::from_le_bytes(format[4..8].try_into().unwrap());
            assert_eq!(rate as usize, RATE);
        }
        if &wav[at..at + 4] == b"data" {
            return &wav[at + 8..at + 8 + size];
        }
        at += 8 + size + size % 2;
    }
    panic!("no data chunk");
}

/// What dictating `wav` in `language` comes out as, sent in real
/// time's 100 ms chunks but as fast as the engine takes them.
fn dictate_wav(voice: &Voice, wav: &[u8], language: Option<&'static str>) -> Vec<Event> {
    let (tx, events) = mpsc::channel();
    let mut session = voice
        .start(language, Box::new(move |event| tx.send(event).is_ok()))
        .expect("a session");
    let started = Instant::now();
    for chunk in pcm(wav).chunks(RATE / 10 * 2) {
        session.audio(chunk).unwrap();
    }
    session.stop().unwrap();
    let mut seen = Vec::new();
    loop {
        let event = events
            .recv_timeout(Duration::from_secs(120))
            .expect("an event");
        println!("{:>6} ms {event:?}", started.elapsed().as_millis());
        let last = matches!(event, Event::Final { .. } | Event::Failed(_));
        seen.push(event);
        if last {
            return seen;
        }
    }
}

fn dictate(voice: &Voice, language: Option<&'static str>) -> Vec<Event> {
    dictate_wav(voice, RECORDING, language)
}

fn selected_spec() -> ModelSpec {
    match std::env::var("HIDE_TEST_VOICE_SPEC").as_deref() {
        Ok("dictation") => hide_voice::DICTATION,
        _ => SMALL,
    }
}

/// Serializes the ignored real-model tests in this binary so two Whisper
/// engines never fight over the same CPU cores on a four-core CI runner.
static REAL_ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
#[ignore = "downloads a pinned model once; run on the Mac mini (see the module's notes)"]
fn a_korean_recording_with_english_words_comes_out_phrase_by_phrase() {
    let _serial = REAL_ENGINE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    assert!(cpu_supported());
    let store = ready(selected_spec());
    let voice = Voice::with(std::sync::Arc::clone(&store), whisper_loader(store), true);
    // The language hint and per-phrase auto-detection both read the same words
    // cleanly; auto-detection reuses its single encoder pass so it matches the
    // hint's speed within a few milliseconds.
    for language in [Some("ko"), None] {
        println!("language {language:?}");
        let events = dictate(&voice, language);
        let [
            Event::Phrase {
                index: 0,
                text: first,
                ..
            },
            Event::UtteranceEnd,
            Event::Phrase {
                index: 1,
                text: second,
                ..
            },
            Event::Final {
                text,
                capped: false,
            },
        ] = events.as_slice()
        else {
            panic!("two phrases with the end of an utterance between: {events:#?}");
        };
        assert_eq!(text, &format!("{first} {second}"));
        // Korean written as Korean, and each phrase's own words in it.
        assert!(first.contains("리뷰") && first.contains("오늘"), "{first}");
        assert!(
            second.contains("빌드") && second.contains("확인"),
            "{second}"
        );
    }
}

#[test]
#[ignore = "downloads a pinned model once; run on the Mac mini (see the module's notes)"]
fn a_long_single_phrase_does_not_repeat_its_final_clause() {
    let _serial = REAL_ENGINE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    assert!(cpu_supported());
    let store = ready(selected_spec());
    let voice = Voice::with(std::sync::Arc::clone(&store), whisper_loader(store), true);
    let events = dictate_wav(&voice, LONG_PHRASE, None);
    let [
        Event::Phrase {
            index: 0,
            text: phrase,
            start_ms,
            end_ms,
        },
        Event::Final {
            text,
            capped: false,
        },
    ] = events.as_slice()
    else {
        panic!("one continuous long phrase without splits: {events:#?}");
    };
    assert_eq!(text, phrase);
    assert!(
        end_ms - start_ms >= 10_000,
        "expected a single phrase >= 10 s, got {start_ms}..{end_ms} ms"
    );
    assert!(
        phrase.contains("오늘") && phrase.contains("테스트"),
        "{phrase}"
    );
    // The final clause ("...공유할 예정입니다.") must appear once, never repeated.
    assert_eq!(
        phrase.matches("예정").count(),
        1,
        "final clause repeated or missing: {phrase}"
    );
    assert_eq!(
        phrase.matches("공유").count(),
        1,
        "final clause repeated or missing: {phrase}"
    );
}

/// A stand-in engine, for the recording's split alone.
struct Numbered(u32);

impl hide_voice::Transcriber for Numbered {
    fn transcribe(
        &mut self,
        _samples: &[f32],
        _language: Option<&'static str>,
        _abort: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<String, hide_voice::EngineFailed> {
        self.0 += 1;
        Ok(format!("phrase {}", self.0))
    }
}

/// The real recording through the real phrase detector, on every system
/// and with no model: a person's two sentences with a 1.3 s pause between
/// them are two phrases and the end of an utterance.
#[test]
fn a_spoken_recording_splits_where_its_speaker_paused() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("stand-in.bin");
    std::fs::write(&file, b"no model").unwrap();
    let voice = Voice::with(
        ModelStore::fixed(file, 8, |_| {}),
        Box::new(|| Ok(Box::new(Numbered(0)) as Box<dyn hide_voice::Transcriber>)),
        true,
    );
    let events = dictate(&voice, Some("ko"));
    let [
        Event::Phrase {
            index: 0,
            text: first,
            start_ms: first_start,
            end_ms: first_end,
        },
        Event::UtteranceEnd,
        Event::Phrase {
            index: 1,
            text: second,
            start_ms: second_start,
            end_ms: second_end,
        },
        Event::Final {
            text: whole,
            capped: false,
        },
    ] = events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert_eq!(
        (first.as_str(), second.as_str(), whole.as_str()),
        ("phrase 1", "phrase 2", "phrase 1 phrase 2")
    );
    // Each phrase's span says when it was said: the second starts after
    // the pause, less the 200 ms kept after the first and the 300 ms
    // before the second.
    assert!(first_start < first_end && first_end < second_start && second_start < second_end);
    assert!(second_start - first_end >= 500, "{events:?}");
}
