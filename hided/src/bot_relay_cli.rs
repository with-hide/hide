//! Outside `hide bot` relay client (mission-157).
//!
//! Each command opens one WebSocket to Hide's relay (`env.relay_url`), joins
//! the Mac's room as a phone-shaped peer (`phone {version: 1, room}`), runs the
//! Noise NK initiator handshake against the Mac's static X25519 key, sends one
//! encrypted `BotClientMessage`, receives one encrypted `BotServerMessage`, and
//! closes. Never retries on a failed or tampered Noise session, and never puts
//! credentials, codes or keys into error strings.
//!
//! What a failure says a caller to do is one of: the Mac's Hide is off
//! (`hide_offline`), the relay or the network let go (`relay_unreachable`
//! before the request went, `relay_answer_lost` after), the relay's
//! certificate is not trusted here (`relay_certificate_untrusted`), no seat or turn now
//! (`relay_busy`), the Mac no longer has the invite's key
//! (`bot_invite_stale`), or the two ends do not read each other
//! (`relay_version_mismatch`).

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hide_relay_protocol::admission::{ClientMessage, Refusal, ServerMessage};
use hide_relay_protocol::bot::{BotCall, BotClientMessage, BotRefusal, BotServerMessage};
use hide_relay_protocol::frame::MAX_FRAME;
use hide_relay_protocol::noise::Session;
use serde_json::Value;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::mobile::relay::CERTIFICATE_UNTRUSTED;

const CONNECT_DEADLINE: Duration = Duration::from_secs(10);
const IO_DEADLINE: Duration = Duration::from_secs(10);
const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(10);
const ANSWER_DEADLINE: Duration = Duration::from_secs(30);
/// Covers the Mac's 30-second `RELAY_WAIT_MAX_MS` bound plus round-trip margin.
const WAIT_ANSWER_DEADLINE: Duration = Duration::from_secs(45);
/// Keeps NATs and relay idle timers alive while `read --wait` is open.
const PING_INTERVAL: Duration = Duration::from_secs(15);

/// The relay's close reason when the other end ended this session
/// (`hide-relay/src/server.rs`).
const PEER_CLOSED: &str = "peer_closed";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelayTarget {
    pub room: String,
    pub noise_key: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelayRefusal {
    pub code: String,
    pub message: String,
    /// False when the relay or network failed before any encrypted application
    /// message was sent to the Mac.
    pub reached_mac: bool,
}

impl RelayRefusal {
    fn offline(reached_mac: bool) -> Self {
        Self {
            code: "hide_offline".to_owned(),
            message: crate::access::next_action("hide_offline")
                .unwrap_or("Hide is off on that computer; send again once it is on.")
                .to_owned(),
            reached_mac,
        }
    }

    /// The relay or the network failed. Past the request itself, the Mac may
    /// have run the command and only its answer was lost, which a post's
    /// `--intent` makes safe to repeat.
    fn lost(reached_mac: bool) -> Self {
        Self::known(
            if reached_mac {
                "relay_answer_lost"
            } else {
                "relay_unreachable"
            },
            reached_mac,
        )
    }

    fn known(code: &str, reached_mac: bool) -> Self {
        let message = crate::access::next_action(code)
            .unwrap_or_else(|| crate::cli::request_next_action(code))
            .to_owned();
        Self {
            code: code.to_owned(),
            message,
            reached_mac,
        }
    }

    fn custom(code: &str, message: &str, reached_mac: bool) -> Self {
        Self {
            code: code.to_owned(),
            message: message.to_owned(),
            reached_mac,
        }
    }
}

/// Runs one `BotClientMessage` over `relay_url` against `target`.
pub fn exchange(
    relay_url: &str,
    target: &RelayTarget,
    request: &BotClientMessage,
) -> Result<Value, RelayRefusal> {
    let encoded = request.encode().map_err(|error| {
        let code = match error {
            hide_relay_protocol::Error::SizeLimit => "message_size",
            _ => "invalid_request",
        };
        RelayRefusal::custom(code, "The request does not fit the relay contract.", false)
    })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| RelayRefusal::lost(false))?;
    let is_join = matches!(request, BotClientMessage::Join { .. });
    let answer_budget = match request {
        BotClientMessage::Call {
            call: BotCall::Read { wait: true, .. },
            ..
        } => WAIT_ANSWER_DEADLINE,
        _ => ANSWER_DEADLINE,
    };
    runtime.block_on(exchange_async(
        relay_url,
        target,
        encoded,
        is_join,
        answer_budget,
    ))
}

async fn exchange_async(
    relay_url: &str,
    target: &RelayTarget,
    encoded_request: String,
    is_join: bool,
    answer_budget: Duration,
) -> Result<Value, RelayRefusal> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    let mut socket = tokio::time::timeout(CONNECT_DEADLINE, crate::wss::connect(relay_url, config))
        .await
        .map_err(|_| RelayRefusal::lost(false))?
        .map_err(|error| {
            if hide_tls::certificate_refused(&error) {
                RelayRefusal::known(CERTIFICATE_UNTRUSTED, false)
            } else {
                RelayRefusal::lost(false)
            }
        })?;

    // 1. Join the Mac's room as a phone-shaped peer (D6).
    let join_text = ClientMessage::Phone {
        version: 1,
        room: target.room.clone(),
    }
    .encode()
    .map_err(|_| {
        RelayRefusal::custom(
            "access_key_unreadable",
            "Saved relay room is invalid.",
            false,
        )
    })?;
    tokio::time::timeout(IO_DEADLINE, socket.send(Message::Text(join_text.into())))
        .await
        .map_err(|_| RelayRefusal::lost(false))?
        .map_err(|_| RelayRefusal::lost(false))?;

    let join_deadline = Instant::now() + IO_DEADLINE;
    let connection = loop {
        let next = tokio::time::timeout_at(join_deadline, socket.next())
            .await
            .map_err(|_| RelayRefusal::lost(false))?;
        match next {
            Some(Ok(Message::Text(text))) => match ServerMessage::decode(&text) {
                Ok(ServerMessage::Joined { connection, .. }) => break connection,
                Ok(ServerMessage::Refused { reason }) => {
                    return Err(map_relay_refusal(reason, false));
                }
                _ => {
                    return Err(RelayRefusal::known("relay_version_mismatch", false));
                }
            },
            Some(Ok(Message::Ping(payload))) => {
                let _ = tokio::time::timeout_at(join_deadline, socket.send(Message::Pong(payload)))
                    .await;
            }
            Some(Ok(Message::Pong(_))) => {}
            _ => {
                return Err(RelayRefusal::lost(false));
            }
        }
    };

    // 2. Noise NK initiator handshake authenticated by the Mac's static key.
    let mut session = Session::initiator(&target.noise_key, connection).map_err(|_| {
        RelayRefusal::custom(
            "access_key_unreadable",
            "Saved Noise key is invalid.",
            false,
        )
    })?;
    let handshake_out = session
        .write_handshake()
        .map_err(|_| RelayRefusal::lost(false))?;
    let handshake_deadline = Instant::now() + HANDSHAKE_DEADLINE;
    tokio::time::timeout_at(
        handshake_deadline,
        socket.send(Message::Binary(handshake_out.into())),
    )
    .await
    .map_err(|_| RelayRefusal::lost(false))?
    .map_err(|_| RelayRefusal::lost(false))?;

    loop {
        let next = tokio::time::timeout_at(handshake_deadline, socket.next())
            .await
            .map_err(|_| RelayRefusal::lost(false))?;
        match next {
            Some(Ok(Message::Binary(bytes))) => {
                if session.read_handshake(&bytes).is_err() {
                    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
                    return Err(RelayRefusal::known("bot_invite_stale", false));
                }
                break;
            }
            Some(Ok(Message::Text(text))) => match ServerMessage::decode(&text) {
                Ok(ServerMessage::Refused { reason }) => {
                    return Err(map_relay_refusal(reason, false));
                }
                Ok(ServerMessage::PeerLeft { .. }) => return Err(RelayRefusal::offline(false)),
                _ => {
                    return Err(RelayRefusal::known("relay_version_mismatch", false));
                }
            },
            Some(Ok(Message::Ping(payload))) => {
                let _ = tokio::time::timeout_at(
                    handshake_deadline,
                    socket.send(Message::Pong(payload)),
                )
                .await;
            }
            Some(Ok(Message::Pong(_))) => {}
            // The Mac itself ended the session before its handshake answer:
            // it cannot read a handshake made for another Noise key.
            Some(Ok(Message::Close(Some(frame)))) if frame.reason.as_str() == PEER_CLOSED => {
                return Err(RelayRefusal::known("bot_invite_stale", false));
            }
            // The relay or the network let go of this socket; that says
            // nothing about whether Hide runs.
            _ => return Err(RelayRefusal::lost(false)),
        }
    }

    // 3. Encrypt and send the single BotClientMessage.
    let frames = session
        .send_message(encoded_request.as_bytes())
        .map_err(|_| RelayRefusal::lost(false))?;
    let send_deadline = Instant::now() + IO_DEADLINE;
    for frame in frames {
        tokio::time::timeout_at(send_deadline, socket.send(Message::Binary(frame.into())))
            .await
            .map_err(|_| RelayRefusal::lost(true))?
            .map_err(|_| RelayRefusal::lost(true))?;
    }

    // 4. Wait for one complete encrypted BotServerMessage, keeping the socket alive.
    let clock = Instant::now();
    let answer_deadline = clock + answer_budget;
    let mut ping = tokio::time::interval(PING_INTERVAL);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Consume the immediate first tick so the first ping fires after PING_INTERVAL.
    ping.tick().await;
    let mut chunk_tick = tokio::time::interval(Duration::from_secs(1));
    chunk_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    chunk_tick.tick().await;

    let reply_bytes = loop {
        let now = Instant::now();
        if now >= answer_deadline {
            let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
            return Err(RelayRefusal::lost(true));
        }
        tokio::select! {
            incoming = tokio::time::timeout_at(answer_deadline, socket.next()) => {
                let Ok(incoming) = incoming else {
                    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
                    return Err(RelayRefusal::lost(true));
                };
                match incoming {
                    Some(Ok(Message::Binary(bytes))) => {
                        let elapsed = clock.elapsed().as_millis() as u64;
                        match session.recv_message(&bytes, elapsed) {
                            Ok(Some(plaintext)) => break plaintext,
                            Ok(None) => {}
                            Err(_) => {
                                // Never retry on cipher/tamper/replay failure; close immediately.
                                let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
                                return Err(RelayRefusal::lost(true));
                            }
                        }
                    }
                    Some(Ok(Message::Text(text))) => match ServerMessage::decode(&text) {
                        Ok(ServerMessage::Refused { reason }) => {
                            return Err(map_relay_refusal(reason, true));
                        }
                        Ok(ServerMessage::PeerLeft { .. }) => {
                            return Err(RelayRefusal::offline(true));
                        }
                        _ => {
                            return Err(RelayRefusal::known("relay_version_mismatch", true));
                        }
                    },
                    Some(Ok(Message::Ping(payload))) => {
                        let _ = tokio::time::timeout(IO_DEADLINE, socket.send(Message::Pong(payload))).await;
                    }
                    Some(Ok(Message::Pong(_))) => {}
                    _ => {
                        return Err(RelayRefusal::lost(true));
                    }
                }
            }
            _ = ping.tick() => {
                if tokio::time::timeout(IO_DEADLINE, socket.send(Message::Ping(Default::default())))
                    .await
                    .is_err()
                {
                    return Err(RelayRefusal::lost(true));
                }
            }
            _ = chunk_tick.tick() => {
                let elapsed = clock.elapsed().as_millis() as u64;
                if session.check_timeout(elapsed).is_err() {
                    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
                    return Err(RelayRefusal::lost(true));
                }
            }
        }
    };

    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
    let text = String::from_utf8(reply_bytes)
        .map_err(|_| RelayRefusal::known("relay_version_mismatch", true))?;
    let server = BotServerMessage::decode(&text)
        .map_err(|_| RelayRefusal::known("relay_version_mismatch", true))?;
    match server {
        BotServerMessage::Answer { value } => Ok(value),
        BotServerMessage::Error { code, message } => Err(RelayRefusal {
            code,
            message,
            reached_mac: true,
        }),
        BotServerMessage::Refused {
            reason: BotRefusal::Unauthorized,
        } => {
            let code = if is_join {
                "access_code_invalid"
            } else {
                "access_revoked"
            };
            Err(RelayRefusal::known(code, true))
        }
        BotServerMessage::Refused {
            reason: BotRefusal::Busy,
        } => Err(RelayRefusal::known("relay_busy", true)),
        BotServerMessage::Refused {
            reason: BotRefusal::InvalidRequest,
        } => Err(RelayRefusal::known("relay_version_mismatch", true)),
    }
}

/// The relay's own refusal as the outside command's: the Mac is not there,
/// the relay has no seat or turn for it now, or it cannot be served at all.
fn map_relay_refusal(reason: Refusal, reached_mac: bool) -> RelayRefusal {
    match reason {
        Refusal::DeviceOffline => RelayRefusal::offline(reached_mac),
        Refusal::RoomLimit
        | Refusal::ConnectionLimit
        | Refusal::DailyLimit
        | Refusal::RateLimit => RelayRefusal::known("relay_busy", reached_mac),
        Refusal::UnsupportedVersion => RelayRefusal::known("relay_version_mismatch", reached_mac),
        _ => RelayRefusal::lost(reached_mac),
    }
}
