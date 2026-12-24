//! Dictation over a running daemon's socket, with no model on the machine:
//! how a window's voice events and audio frames are routed, and that a
//! connection that is no window is refused them.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::handshake::{connect, test_env};

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A socket that said it is `client_kind` (none for a tool).
async fn open(port: u16, token: &str, client_kind: Option<&str>) -> Socket {
    let mut socket = connect(port, None).await;
    let mut hello = json!({"token": token, "schema_version": 2});
    if let Some(kind) = client_kind {
        hello["client_kind"] = json!(kind);
    }
    socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .unwrap();
    socket
}

fn event(kind: &str, payload: Value) -> Message {
    Message::Text(
        json!({"schema_version": 2, "kind": kind, "payload": payload})
            .to_string()
            .into(),
    )
}

/// A binary frame as a window frames one: header length, header, bytes.
fn binary(header: Value, bytes: &[u8]) -> Message {
    let header = header.to_string();
    let mut frame = (header.len() as u32).to_be_bytes().to_vec();
    frame.extend_from_slice(header.as_bytes());
    frame.extend_from_slice(bytes);
    Message::Binary(frame.into())
}

/// The next text frame of type `kind`, the others read past.
async fn frame_of(socket: &mut Socket, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let Some(Ok(Message::Text(text))) = socket.next().await else {
                continue;
            };
            let frame: Value = serde_json::from_str(&text).unwrap();
            if frame["type"] == kind {
                return frame;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {kind} frame"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_s_voice_events_and_audio_reach_dictation_and_attachments_still_reach_theirs() {
    let (_dir, env) = test_env(true);
    let running = hided::start_daemon(env).await.expect("start daemon");
    let mut window = open(running.port, &running.token, Some("web")).await;
    window
        .send(event("voice_model_read", json!({})))
        .await
        .unwrap();
    let model = frame_of(&mut window, "voice_model").await;
    if hide_voice::cpu_supported() {
        assert_eq!(model["payload"]["state"], "missing");
        assert_eq!(model["payload"]["size_bytes"], hide_voice::DICTATION.size);
    }
    window
        .send(event("voice_model_warm", json!({})))
        .await
        .unwrap();
    window
        .send(event("voice_start", json!({"session": "s"})))
        .await
        .unwrap();
    let refused = frame_of(&mut window, "voice_error").await;
    let expected = if hide_voice::cpu_supported() {
        "model_missing"
    } else {
        "cpu_unsupported"
    };
    assert_eq!(
        refused["payload"],
        json!({"session": "s", "reason": expected})
    );
    // An audio frame goes to dictation, which holds no such session.
    window
        .send(binary(
            json!({"type": "voice_audio", "session": "s"}),
            &[0, 0],
        ))
        .await
        .unwrap();
    let unknown = frame_of(&mut window, "voice_error").await;
    assert_eq!(
        unknown["payload"],
        json!({"session": "s", "reason": "unknown_session"})
    );
    // An attachment's frame after it still reaches the attachments.
    window
        .send(binary(
            json!({"request_id": "r1", "offset": 0, "eof": true}),
            &[1],
        ))
        .await
        .unwrap();
    let attachment = frame_of(&mut window, "attachment_refused").await;
    assert_eq!(attachment["payload"]["request_id"], "r1");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_is_no_window_is_refused_dictation() {
    let (_dir, env) = test_env(true);
    let running = hided::start_daemon(env).await.expect("start daemon");
    let mut tool = open(running.port, &running.token, None).await;
    for kind in ["voice_model_read", "voice_model_warm", "voice_start"] {
        tool.send(event(kind, json!({"session": "s"})))
            .await
            .unwrap();
        let refused = frame_of(&mut tool, "refused").await;
        assert_eq!(
            refused["payload"],
            json!({"kind": kind, "reason": "not_here"})
        );
    }
}
