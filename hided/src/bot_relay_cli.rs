//! Outside `hide bot` relay client (mission-157).
//!
//! Each command opens one WebSocket to Hide's relay (`env.relay_url`), joins
//! the Mac's room as a phone-shaped peer (`phone {version: 1, room}`), runs the
//! Noise NK initiator handshake against the Mac's static X25519 key, sends one
//! encrypted `BotClientMessage`, receives one encrypted `BotServerMessage`, and
//! closes. Never retries on a failed or tampered Noise session, and never puts
//! credentials, codes or keys into error strings.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hide_relay_protocol::admission::{ClientMessage, Refusal, ServerMessage};
use hide_relay_protocol::bot::{BotCall, BotClientMessage, BotRefusal, BotServerMessage};
use hide_relay_protocol::frame::MAX_FRAME;
use hide_relay_protocol::noise::Session;
use serde_json::Value;
use tokio::time::Instant;
use tokio_tungstenite::connect_async_with_config;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

const CONNECT_DEADLINE: Duration = Duration::from_secs(10);
const IO_DEADLINE: Duration = Duration::from_secs(10);
const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(10);
const ANSWER_DEADLINE: Duration = Duration::from_secs(30);
/// Covers the Mac's 30-second `RELAY_WAIT_MAX_MS` bound plus round-trip margin.
const WAIT_ANSWER_DEADLINE: Duration = Duration::from_secs(45);
/// Keeps NATs and relay idle timers alive while `read --wait` is open.
const PING_INTERVAL: Duration = Duration::from_secs(15);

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
        .map_err(|_| {
            RelayRefusal::custom(
                "access_unavailable",
                "Could not start the local network runtime.",
                false,
            )
        })?;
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
    let (mut socket, _) = tokio::time::timeout(
        CONNECT_DEADLINE,
        connect_async_with_config(relay_url, Some(config), true),
    )
    .await
    .map_err(|_| {
        RelayRefusal::custom(
            "access_unavailable",
            "Could not reach Hide's relay in time; check the network and try again.",
            false,
        )
    })?
    .map_err(|_| {
        RelayRefusal::custom(
            "access_unavailable",
            "Could not reach Hide's relay; check the network and try again.",
            false,
        )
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
        .map_err(|_| {
            RelayRefusal::custom(
                "access_unavailable",
                "Timed out joining Hide's relay.",
                false,
            )
        })?
        .map_err(|_| {
            RelayRefusal::custom(
                "access_unavailable",
                "Relay connection closed early.",
                false,
            )
        })?;

    let join_deadline = Instant::now() + IO_DEADLINE;
    let connection = loop {
        let next = tokio::time::timeout_at(join_deadline, socket.next())
            .await
            .map_err(|_| {
                RelayRefusal::custom(
                    "access_unavailable",
                    "Timed out waiting for Hide's relay to answer.",
                    false,
                )
            })?;
        match next {
            Some(Ok(Message::Text(text))) => match ServerMessage::decode(&text) {
                Ok(ServerMessage::Joined { connection, .. }) => break connection,
                Ok(ServerMessage::Refused { reason }) => {
                    return Err(map_relay_refusal(reason, false));
                }
                _ => {
                    return Err(RelayRefusal::custom(
                        "access_unavailable",
                        "Unexpected answer from Hide's relay.",
                        false,
                    ));
                }
            },
            Some(Ok(Message::Ping(payload))) => {
                let _ = tokio::time::timeout_at(join_deadline, socket.send(Message::Pong(payload)))
                    .await;
            }
            Some(Ok(Message::Pong(_))) => {}
            _ => {
                return Err(RelayRefusal::custom(
                    "access_unavailable",
                    "Hide's relay closed the connection before joining.",
                    false,
                ));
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
    let handshake_out = session.write_handshake().map_err(|_| {
        RelayRefusal::custom(
            "access_unavailable",
            "Could not start the encrypted session.",
            false,
        )
    })?;
    let handshake_deadline = Instant::now() + HANDSHAKE_DEADLINE;
    tokio::time::timeout_at(
        handshake_deadline,
        socket.send(Message::Binary(handshake_out.into())),
    )
    .await
    .map_err(|_| {
        RelayRefusal::custom(
            "access_unavailable",
            "Timed out starting the encrypted session.",
            false,
        )
    })?
    .map_err(|_| {
        RelayRefusal::custom(
            "access_unavailable",
            "Relay connection closed during handshake.",
            false,
        )
    })?;

    loop {
        let next = tokio::time::timeout_at(handshake_deadline, socket.next())
            .await
            .map_err(|_| {
                RelayRefusal::custom(
                    "access_unavailable",
                    "Timed out waiting for Hide's encrypted handshake.",
                    false,
                )
            })?;
        match next {
            Some(Ok(Message::Binary(bytes))) => {
                if session.read_handshake(&bytes).is_err() {
                    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
                    return Err(RelayRefusal::custom(
                        "access_unavailable",
                        "Could not verify the encrypted session with Hide; check the invite code or key.",
                        false,
                    ));
                }
                break;
            }
            Some(Ok(Message::Text(text))) => match ServerMessage::decode(&text) {
                Ok(ServerMessage::Refused { reason }) => {
                    return Err(map_relay_refusal(reason, false));
                }
                Ok(ServerMessage::PeerLeft { .. }) => return Err(RelayRefusal::offline(false)),
                _ => {
                    return Err(RelayRefusal::custom(
                        "access_unavailable",
                        "Unexpected relay control message during handshake.",
                        false,
                    ));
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
            _ => return Err(RelayRefusal::offline(false)),
        }
    }

    // 3. Encrypt and send the single BotClientMessage.
    let frames = session
        .send_message(encoded_request.as_bytes())
        .map_err(|_| {
            RelayRefusal::custom(
                "access_unavailable",
                "Could not encrypt the relay request.",
                false,
            )
        })?;
    let send_deadline = Instant::now() + IO_DEADLINE;
    for frame in frames {
        tokio::time::timeout_at(send_deadline, socket.send(Message::Binary(frame.into())))
            .await
            .map_err(|_| {
                RelayRefusal::custom(
                    "access_unavailable",
                    "Timed out sending the request through Hide's relay.",
                    true,
                )
            })?
            .map_err(|_| {
                RelayRefusal::custom(
                    "access_unavailable",
                    "Relay connection closed while sending the request.",
                    true,
                )
            })?;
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
            return Err(RelayRefusal::custom(
                "access_unavailable",
                "Timed out waiting for Hide to answer over the relay.",
                true,
            ));
        }
        tokio::select! {
            incoming = tokio::time::timeout_at(answer_deadline, socket.next()) => {
                let Ok(incoming) = incoming else {
                    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
                    return Err(RelayRefusal::custom(
                        "access_unavailable",
                        "Timed out waiting for Hide to answer over the relay.",
                        true,
                    ));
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
                                return Err(RelayRefusal::custom(
                                    "access_unavailable",
                                    "The encrypted relay session failed; try again.",
                                    true,
                                ));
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
                            return Err(RelayRefusal::custom(
                                "access_unavailable",
                                "Unexpected control message from Hide's relay.",
                                true,
                            ));
                        }
                    },
                    Some(Ok(Message::Ping(payload))) => {
                        let _ = tokio::time::timeout(IO_DEADLINE, socket.send(Message::Pong(payload))).await;
                    }
                    Some(Ok(Message::Pong(_))) => {}
                    _ => {
                        return Err(RelayRefusal::custom(
                            "access_unavailable",
                            "Relay connection closed before Hide answered.",
                            true,
                        ));
                    }
                }
            }
            _ = ping.tick() => {
                if tokio::time::timeout(IO_DEADLINE, socket.send(Message::Ping(Default::default())))
                    .await
                    .is_err()
                {
                    return Err(RelayRefusal::custom(
                        "access_unavailable",
                        "Lost connection to Hide's relay while waiting.",
                        true,
                    ));
                }
            }
            _ = chunk_tick.tick() => {
                let elapsed = clock.elapsed().as_millis() as u64;
                if session.check_timeout(elapsed).is_err() {
                    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
                    return Err(RelayRefusal::custom(
                        "access_unavailable",
                        "Incomplete encrypted answer timed out.",
                        true,
                    ));
                }
            }
        }
    };

    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
    let text = String::from_utf8(reply_bytes).map_err(|_| {
        RelayRefusal::custom(
            "access_unavailable",
            "Hide returned an unreadable relay answer.",
            true,
        )
    })?;
    let server = BotServerMessage::decode(&text).map_err(|_| {
        RelayRefusal::custom(
            "access_unavailable",
            "Hide returned an invalid relay answer.",
            true,
        )
    })?;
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
        } => Err(RelayRefusal::known("access_in_flight", true)),
        BotServerMessage::Refused {
            reason: BotRefusal::InvalidRequest,
        } => Err(RelayRefusal::custom(
            "invalid_request",
            "Hide rejected the relay request as invalid.",
            true,
        )),
    }
}

fn map_relay_refusal(reason: Refusal, reached_mac: bool) -> RelayRefusal {
    match reason {
        Refusal::DeviceOffline => RelayRefusal::offline(reached_mac),
        Refusal::RoomLimit | Refusal::ConnectionLimit => RelayRefusal::custom(
            "access_in_flight",
            "Hide's relay room is full; try again shortly.",
            reached_mac,
        ),
        Refusal::DailyLimit | Refusal::RateLimit => RelayRefusal::custom(
            "access_unavailable",
            "Hide's relay rate or daily limit was reached; try again later.",
            reached_mac,
        ),
        _ => RelayRefusal::custom(
            "access_unavailable",
            "Hide's relay refused the connection; try again.",
            reached_mac,
        ),
    }
}
