//! A phone's dictation on this computer (docs/ui-behavior/voice-input.md,
//! On the phone): the phone sends the microphone's sound inside its
//! encrypted session, and the engine a window dictates with turns it into
//! text. A phone connection holds a [`Connection`] as a window's does, so
//! its session is the machine's one session, is refused `busy` beside
//! another's, and ends with the connection.
//!
//! A phone message is JSON text of at most [`super::phone::MAX_FRAME`], so
//! the sound travels as base64 in `voice_audio` frames of at most [`CHUNK`]
//! bytes of 16 kHz mono 16-bit little-endian samples:
//!
//! - `voice_model_warm` loads the model if it is downloaded, with no answer;
//! - `voice_start {session}` begins one, answered `voice_started {session}`;
//! - `voice_audio {session, seq, data}` is answered `voice_taken {session,
//!   seq}` once the engine has it;
//! - `voice_stop {session}` asks for the last words, `voice_cancel
//!   {session}` drops the session.
//!
//! What the engine writes comes as `voice_phrase` and, last, `voice_final`,
//! and any refusal or failure as `voice_error {session, reason}`: a
//! window's frames (`contracts/hided-ws.schema.json`, `voice`) with their
//! payload's fields beside `type`, as every phone frame has them. The phone
//! keeps at most [`WINDOW`] `voice_audio` frames unanswered, so a link that
//! stalled and came back sends what it held without filling the frames
//! hided takes from a phone at once (`relay::INBOUND_QUEUE`), an upload
//! beside it included.
//!
//! A phone downloads no model: a computer without one refuses the start
//! (`model_missing`), and the phone's own words stand.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::voice::Connection;

/// The sound one `voice_audio` carries at most: 375 ms, in whole samples
/// and whole three-byte groups of base64.
pub const CHUNK: usize = 12_000;
/// The `voice_audio` frames a phone keeps out that hided has not answered.
pub const WINDOW: usize = 2;
/// What a `voice_audio` frame holds beside its base64.
const CHUNK_FRAME_EXTRA: usize = 192;

const _: () = assert!(CHUNK.is_multiple_of(6));
const _: () = assert!(CHUNK / 3 * 4 + CHUNK_FRAME_EXTRA <= super::phone::MAX_FRAME);
const _: () = assert!(CHUNK <= hide_voice::MAX_CHUNK_BYTES);
const _: () = assert!(WINDOW + super::uploads::WINDOW < super::relay::INBOUND_QUEUE);

/// Whether a phone message of `kind` is dictation's.
pub fn takes(kind: &str) -> bool {
    matches!(
        kind,
        "voice_model_warm" | "voice_start" | "voice_audio" | "voice_stop" | "voice_cancel"
    )
}

/// One dictation message of a phone, and what to send it now.
pub fn handle(voice: &mut Connection, kind: &str, message: &Value) -> Vec<Value> {
    let session = &message["session"];
    match kind {
        "voice_audio" => audio(voice, session, message),
        "voice_start" => {
            // The language is the engine's to hear, as it is for a window.
            let refused = voice.event(kind, &json!({"session": session, "language": null}));
            if refused.is_empty() {
                vec![json!({"type": "voice_started", "session": session})]
            } else {
                refused.iter().filter_map(|text| frame(text)).collect()
            }
        }
        _ => voice
            .event(kind, &json!({"session": session}))
            .iter()
            .filter_map(|text| frame(text))
            .collect(),
    }
}

fn audio(voice: &mut Connection, session: &Value, message: &Value) -> Vec<Value> {
    let invalid =
        || vec![json!({"type": "voice_error", "session": session, "reason": "invalid_request"})];
    let (Some(seq), Some(data)) = (message["seq"].as_u64(), message["data"].as_str()) else {
        return invalid();
    };
    let Ok(bytes) = STANDARD.decode(data) else {
        return invalid();
    };
    if bytes.len() > CHUNK {
        return invalid();
    }
    let header = json!({"type": "voice_audio", "session": session});
    let refused = voice.audio(&header, &bytes).unwrap_or_default();
    if refused.is_empty() {
        vec![json!({"type": "voice_taken", "session": session, "seq": seq})]
    } else {
        refused.iter().filter_map(|text| frame(text)).collect()
    }
}

/// A window's frame as a phone reads one: its payload's fields beside its
/// `type`. `None` for one a phone has no use for: the end of an utterance,
/// which only a window's talk mode hears.
pub fn frame(text: &str) -> Option<Value> {
    let read: Value = serde_json::from_str(text).ok()?;
    let kind = read["type"].as_str()?;
    if !matches!(kind, "voice_phrase" | "voice_final" | "voice_error") {
        return None;
    }
    let mut flat = read["payload"].as_object()?.clone();
    flat.insert("type".to_owned(), json!(kind));
    Some(Value::Object(flat))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::voice::tests::{dictation, speech};

    const SESSION: &str = "01234567-0123-4123-8123-0123456789ab";

    fn say(voice: &mut Connection, kind: &str) -> Vec<Value> {
        handle(voice, kind, &json!({"type": kind, "session": SESSION}))
    }

    fn sound(voice: &mut Connection, seq: u64, bytes: &[u8]) -> Vec<Value> {
        handle(
            voice,
            "voice_audio",
            &json!({"type": "voice_audio", "session": SESSION, "seq": seq, "data": STANDARD.encode(bytes)}),
        )
    }

    fn error(reason: &str) -> Value {
        json!({"type": "voice_error", "session": SESSION, "reason": reason})
    }

    /// Every frame until the session's last, as a phone reads them.
    async fn until_final(voice: &mut Connection) -> Vec<Value> {
        let mut read = Vec::new();
        loop {
            let text = tokio::time::timeout(Duration::from_secs(10), voice.next())
                .await
                .expect("a frame");
            let Some(frame) = frame(&text) else { continue };
            let last = frame["type"] != "voice_phrase";
            read.push(frame);
            if last {
                return read;
            }
        }
    }

    /// A phone's sound is confirmed chunk by chunk and comes back as the
    /// engine's words, ending with the whole text.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_phones_sound_comes_back_as_the_engines_words() {
        let (service, _dir) = dictation(true);
        let mut voice = service.connection();
        assert_eq!(
            say(&mut voice, "voice_start"),
            [json!({"type": "voice_started", "session": SESSION})]
        );
        for (seq, chunk) in speech(1_000).chunks(CHUNK).enumerate() {
            assert_eq!(
                sound(&mut voice, seq as u64, chunk),
                [json!({"type": "voice_taken", "session": SESSION, "seq": seq})]
            );
        }
        assert_eq!(say(&mut voice, "voice_stop"), [] as [Value; 0]);
        let frames = until_final(&mut voice).await;
        let last = frames.last().unwrap();
        assert_eq!(last["type"], "voice_final", "{frames:?}");
        assert_eq!(last["session"], SESSION);
        assert_eq!(last["text"], "말 1 words");
        assert_eq!(last["capped"], false);
    }

    /// A computer with no model, and one another window is dictating to,
    /// refuse the start with the reason, so the phone keeps its own words.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_start_that_cannot_run_says_why() {
        let (service, _dir) = dictation(false);
        assert_eq!(
            say(&mut service.connection(), "voice_start"),
            [error("model_missing")]
        );
        let (service, _dir) = dictation(true);
        let mut window = service.connection();
        assert_eq!(say(&mut window, "voice_start").len(), 1);
        let mut voice = service.connection();
        assert_eq!(say(&mut voice, "voice_start"), [error("busy")]);
        // The window's session goes with its connection.
        drop(window);
        assert_eq!(say(&mut voice, "voice_start")[0]["type"], "voice_started");
    }

    /// A chunk that is no sound is refused and never reaches the engine.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_chunk_that_is_no_sound_is_refused() {
        let (service, _dir) = dictation(true);
        let mut voice = service.connection();
        assert_eq!(sound(&mut voice, 0, &[0; 4]), [error("unknown_session")]);
        say(&mut voice, "voice_start");
        assert_eq!(
            sound(&mut voice, 0, &vec![0; CHUNK + 2]),
            [error("invalid_request")]
        );
        let not_base64 = json!({"session": SESSION, "seq": 0, "data": "*"});
        assert_eq!(
            handle(&mut voice, "voice_audio", &not_base64),
            [error("invalid_request")]
        );
    }
}
