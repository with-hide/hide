//! One outside bot connection's encrypted relay session (mission-157).
//!
//! Reached only from `relay::serve` on `Road::Relay` when the first decrypted
//! Noise application message carries `client_kind: "bot"`. Never reachable over
//! the Tailscale direct door (`Road::Direct`), and never reaches the phone
//! command set (`phone.rs`) or any core command outside `hide bot` talk.
//!
//! Each session takes one `BotClientMessage`, runs at most one authentication
//! attempt and one command through the same `hide-core` / `desk_talk` code path
//! local `hide bot` uses, answers with one `BotServerMessage`, and closes.
//! Diagnostics record no credentials, codes, post text, bot names or rooms.

use std::sync::Arc;
use std::time::{Duration, Instant};

use hide_core::DeskThreadCommand;
use hide_core::access::{Call, Mode, Need, admit, key_hash};
use hide_core::workspace_control::access_caller_id;
use hide_relay_protocol::Error;
use hide_relay_protocol::bot::{
    BotCall, BotClientMessage, BotRefusal, BotServerMessage, RELAY_WAIT_MAX_MS,
};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::{BotSlotError, Mobile, phone};

/// The most a bot session holds its relay seat after its final answer while
/// the outside peer reads it and leaves. The outside command closes as soon
/// as it has the answer, and the relay's `PeerLeft` ends this session at once
/// (`send_and_drain`); this is only the cap for a peer that never leaves,
/// after which `relay::serve` sends `ClientMessage::Close`, which preempts
/// frames the peer has not read (`hide-relay/src/server.rs`).
const ANSWER_CLOSE_GRACE: Duration = Duration::from_secs(3);
/// The same cap for a refusal, shorter so an unadmitted peer cannot hold one
/// of the room's four seats.
const REFUSAL_CLOSE_GRACE: Duration = Duration::from_secs(1);

fn diagnostic(connection: u64, kind: &str, reason: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_bot_relay",
        "kind": kind,
        "connection": connection,
        "reason": reason,
    }));
}

async fn send_message(
    socket: &mut phone::Socket,
    connection: u64,
    message: &BotServerMessage,
) -> bool {
    let text = match message.encode() {
        Ok(text) => text,
        Err(Error::SizeLimit) => {
            diagnostic(connection, "bot_relay.answer_too_large", "size_limit");
            let fallback = BotServerMessage::Error {
                code: "too_large".to_owned(),
                message: "The answer exceeds the relay message size limit; read fewer items with --before or --after."
                    .to_owned(),
            };
            match fallback.encode() {
                Ok(text) => text,
                Err(_) => return false,
            }
        }
        Err(error) => {
            diagnostic(connection, "bot_relay.encode_failed", &error.to_string());
            return false;
        }
    };
    if !socket.send_encrypted_text(&text).await {
        diagnostic(connection, "bot_relay.send_failed", "send_failed");
        return false;
    }
    true
}

/// Sends one final `BotServerMessage`, then waits for the peer to leave: the
/// relay's `PeerLeft` drops this session's inbound queue (or aborts its task),
/// so `recv` returns as soon as the outside command has read the answer and
/// closed. A frame from the peer instead also ends the wait, since a one-shot
/// session takes nothing after its request. `grace` only caps a peer that
/// never leaves.
async fn send_and_drain(
    socket: &mut phone::Socket,
    connection: u64,
    message: &BotServerMessage,
    grace: Duration,
) {
    if send_message(socket, connection, message).await {
        let _ = tokio::time::timeout(grace, socket.recv()).await;
    }
}

fn refused(reason: BotRefusal) -> BotServerMessage {
    BotServerMessage::Refused { reason }
}

fn error_message(raw_code: &str) -> BotServerMessage {
    let base = hide_core::coordination::split_refusal(raw_code)
        .0
        .split_once(':')
        .map_or(
            hide_core::coordination::split_refusal(raw_code).0,
            |(head, _)| head,
        );
    if matches!(
        base,
        "access_revoked" | "access_reapprove" | "access_bot_deleted"
    ) {
        return refused(BotRefusal::Unauthorized);
    }
    let code = if !base.is_empty()
        && base.len() <= 64
        && base
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        base.to_owned()
    } else {
        "access_unavailable".to_owned()
    };
    let next = crate::desk_talk::next_action(raw_code);
    let mut message: String = next.chars().filter(|ch| !ch.is_control()).collect();
    if message.len() > 1024 {
        let mut end = 1024;
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        message.truncate(end);
    }
    if message.trim().is_empty() {
        message = "Retry; the reason is in Hide's diagnostic log".to_owned();
    }
    BotServerMessage::Error { code, message }
}

/// Serves one Noise session whose first decrypted message named `client_kind: "bot"`.
/// Always returns after queuing at most one `BotServerMessage` and waiting
/// for the peer to leave (`send_and_drain`), so the routing close that
/// `relay::serve` sends behind it never cuts off the answer.
pub(super) async fn serve_socket(
    mut socket: phone::Socket,
    first_text: String,
    mobile: Arc<Mobile>,
    connection: u64,
) {
    let request = match BotClientMessage::decode(&first_text) {
        Ok(request) => request,
        Err(error) => {
            diagnostic(connection, "bot_relay.invalid_request", &error.to_string());
            send_and_drain(
                &mut socket,
                connection,
                &refused(BotRefusal::InvalidRequest),
                REFUSAL_CLOSE_GRACE,
            )
            .await;
            return;
        }
    };

    match request {
        BotClientMessage::Join { code, key } => {
            handle_join(&mut socket, &mobile, connection, code, key).await;
        }
        BotClientMessage::Call { key, call } => {
            handle_call(&mut socket, &mobile, connection, key, call).await;
        }
    }
}

async fn handle_join(
    socket: &mut phone::Socket,
    mobile: &Arc<Mobile>,
    connection: u64,
    code: String,
    key: String,
) {
    let now = Instant::now();
    if !mobile.bot_join_allowed(now) {
        diagnostic(connection, "bot_relay.join_rate_limited", "rate_limit");
        send_and_drain(
            socket,
            connection,
            &refused(BotRefusal::Unauthorized),
            REFUSAL_CLOSE_GRACE,
        )
        .await;
        return;
    }
    let key_sha256 = key_hash(&key);
    drop(key);
    let core = Arc::clone(&mobile.config.core);
    let joined = tokio::task::spawn_blocking(move || {
        core.access(Call::Join {
            code,
            key_sha256,
            program: None,
        })
    })
    .await;
    match joined {
        Ok(Ok(value))
            if value.get("state").and_then(Value::as_str) == Some("connected")
                && value.is_object()
                && matches!(
                    serde_json::from_value::<Mode>(value["mode"].clone()),
                    Ok(Mode::Bot { .. })
                ) =>
        {
            send_and_drain(
                socket,
                connection,
                &BotServerMessage::Answer { value },
                ANSWER_CLOSE_GRACE,
            )
            .await;
        }
        _ => {
            mobile.record_bot_join_failure(Instant::now());
            diagnostic(connection, "bot_relay.join_refused", "unauthorized");
            send_and_drain(
                socket,
                connection,
                &refused(BotRefusal::Unauthorized),
                REFUSAL_CLOSE_GRACE,
            )
            .await;
        }
    }
}

async fn handle_call(
    socket: &mut phone::Socket,
    mobile: &Arc<Mobile>,
    connection: u64,
    key: String,
    call: BotCall,
) {
    let key_sha256 = key_hash(&key);
    drop(key);
    let core = Arc::clone(&mobile.config.core);
    let prove_hash = key_sha256.clone();
    let proved = tokio::task::spawn_blocking(move || {
        core.access(Call::Prove {
            key_sha256: prove_hash,
        })
    })
    .await;
    let Ok(Ok(proved)) = proved else {
        diagnostic(connection, "bot_relay.auth_refused", "unauthorized");
        send_and_drain(
            socket,
            connection,
            &refused(BotRefusal::Unauthorized),
            REFUSAL_CLOSE_GRACE,
        )
        .await;
        return;
    };
    // Reject legacy converted ("operator") keys and anything without a standing Mode::Bot.
    if proved.get("state").is_some() {
        diagnostic(connection, "bot_relay.auth_refused", "non_bot_key");
        send_and_drain(
            socket,
            connection,
            &refused(BotRefusal::Unauthorized),
            REFUSAL_CLOSE_GRACE,
        )
        .await;
        return;
    }
    let Some(id) = proved
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
    else {
        send_and_drain(
            socket,
            connection,
            &refused(BotRefusal::Unauthorized),
            REFUSAL_CLOSE_GRACE,
        )
        .await;
        return;
    };
    let Ok(mode) = serde_json::from_value::<Mode>(proved["mode"].clone()) else {
        send_and_drain(
            socket,
            connection,
            &refused(BotRefusal::Unauthorized),
            REFUSAL_CLOSE_GRACE,
        )
        .await;
        return;
    };
    if admit(&mode, Need::Talk).is_err() {
        send_and_drain(
            socket,
            connection,
            &refused(BotRefusal::Unauthorized),
            REFUSAL_CLOSE_GRACE,
        )
        .await;
        return;
    }

    let (guard, mut revoked) = match mobile.register_bot(connection, id.clone()) {
        Ok(registered) => registered,
        Err(BotSlotError::Unauthorized) => {
            send_and_drain(
                socket,
                connection,
                &refused(BotRefusal::Unauthorized),
                REFUSAL_CLOSE_GRACE,
            )
            .await;
            return;
        }
        Err(BotSlotError::Busy) => {
            diagnostic(connection, "bot_relay.busy", "session_limit");
            send_and_drain(
                socket,
                connection,
                &refused(BotRefusal::Busy),
                REFUSAL_CLOSE_GRACE,
            )
            .await;
            return;
        }
    };

    match call {
        BotCall::Status {} => {
            if *revoked.borrow() {
                drop(guard);
                send_and_drain(
                    socket,
                    connection,
                    &refused(BotRefusal::Unauthorized),
                    REFUSAL_CLOSE_GRACE,
                )
                .await;
                return;
            }
            let value = json!({
                "state": "connected",
                "id": id,
                "name": proved["name"],
                "mode": proved["mode"],
            });
            drop(guard);
            send_and_drain(
                socket,
                connection,
                &BotServerMessage::Answer { value },
                ANSWER_CLOSE_GRACE,
            )
            .await;
        }
        BotCall::Leave {} => {
            let core = Arc::clone(&mobile.config.core);
            let answer =
                tokio::task::spawn_blocking(move || core.access(Call::Leave { key_sha256 })).await;
            let reply = match answer {
                Ok(Ok(value)) if value.is_object() => BotServerMessage::Answer { value },
                Ok(Err(code)) => error_message(&code),
                _ => error_message("access_unavailable"),
            };
            drop(guard);
            send_and_drain(socket, connection, &reply, ANSWER_CLOSE_GRACE).await;
        }
        talk_call => {
            let (left_tx, left_rx) = watch::channel(false);
            struct SignalOnDrop(watch::Sender<bool>);
            impl Drop for SignalOnDrop {
                fn drop(&mut self) {
                    let _ = self.0.send(true);
                }
            }
            let _signal = SignalOnDrop(left_tx.clone());

            let core = Arc::clone(&mobile.config.core);
            let attachments = Arc::clone(&mobile.config.attachments);
            let desk_calls = Arc::clone(&mobile.config.desk_calls);
            let desk_talk = Arc::clone(&mobile.config.desk_talk);
            let check_id = id.clone();
            let mut task = tokio::task::spawn_blocking(move || -> Result<Value, String> {
                // Re-verify standing, check Hide Bot is on, and record last use.
                core.access(Call::Check {
                    id: check_id.clone(),
                })?;
                let caller = access_caller_id(&check_id, None);
                let device = core.node().as_str().to_owned();
                match talk_call {
                    BotCall::List { bot: None, .. } => {
                        core.desk_thread_command(&device, &caller, DeskThreadCommand::Bots {})
                    }
                    BotCall::List {
                        bot: Some(bot),
                        limit,
                    } => {
                        let mut value = core.desk_thread_command(
                            &device,
                            &caller,
                            DeskThreadCommand::List {
                                bot: Some(bot),
                                limit,
                            },
                        )?;
                        crate::desk_talk::scrub_list_paths(&mut value);
                        Ok(value)
                    }
                    BotCall::Send { bot, body, intent } => crate::desk_talk::send(
                        &core,
                        &attachments,
                        &desk_calls,
                        &caller,
                        DeskThreadCommand::Send {
                            bot: Some(bot),
                            text: body,
                            files: Vec::new(),
                            intent: Some(intent),
                            from: None,
                        },
                    ),
                    BotCall::Reply {
                        thread,
                        body,
                        intent,
                    } => crate::desk_talk::send(
                        &core,
                        &attachments,
                        &desk_calls,
                        &caller,
                        DeskThreadCommand::Reply {
                            thread,
                            text: body,
                            files: Vec::new(),
                            intent: Some(intent),
                            from: None,
                        },
                    ),
                    BotCall::Read {
                        thread,
                        after,
                        before,
                        wait,
                    } => crate::desk_talk::read_remote(
                        &core,
                        &desk_talk.waits,
                        (&device, &caller),
                        DeskThreadCommand::Read {
                            thread,
                            after,
                            before,
                            device: None,
                            wait,
                        },
                        left_rx,
                        Duration::from_millis(RELAY_WAIT_MAX_MS),
                    ),
                    BotCall::Status {} | BotCall::Leave {} => unreachable!(),
                }
            });

            let outcome = tokio::select! {
                biased;
                res = &mut task => Some(res),
                _ = revoked.wait_for(|is_revoked| *is_revoked) => {
                    let _ = left_tx.send(true);
                    None
                }
                _ = socket.recv() => {
                    // Peer closed or sent an illegal extra frame on a one-shot bot session.
                    let _ = left_tx.send(true);
                    return;
                }
            };

            let (reply, grace) = match outcome {
                None => (refused(BotRefusal::Unauthorized), REFUSAL_CLOSE_GRACE),
                Some(_) if *revoked.borrow() => {
                    (refused(BotRefusal::Unauthorized), REFUSAL_CLOSE_GRACE)
                }
                Some(Ok(Ok(value))) if value.is_object() => {
                    (BotServerMessage::Answer { value }, ANSWER_CLOSE_GRACE)
                }
                Some(Ok(Err(code))) => (error_message(&code), ANSWER_CLOSE_GRACE),
                Some(_) => (error_message("access_unavailable"), ANSWER_CLOSE_GRACE),
            };
            drop(guard);
            send_and_drain(socket, connection, &reply, grace).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revoked_and_deleted_errors_collapse_to_uniform_unauthorized_refusal() {
        for code in [
            "access_revoked",
            "access_reapprove",
            "access_bot_deleted",
            "access_revoked:extra",
        ] {
            assert_eq!(
                error_message(code),
                BotServerMessage::Refused {
                    reason: BotRefusal::Unauthorized
                },
                "{code}"
            );
        }
    }

    #[test]
    fn operational_errors_encode_as_valid_bot_server_errors() {
        for code in [
            "access_bot_off",
            "access_bot_talk_only",
            "access_in_flight",
            "thread_not_found",
            "item_not_found",
            "desk_queued_full",
        ] {
            let message = error_message(code);
            let encoded = message.encode().expect("valid wire error");
            let decoded = BotServerMessage::decode(&encoded).expect("round-trip");
            assert_eq!(decoded, message);
            match decoded {
                BotServerMessage::Error {
                    code: wire_code,
                    message,
                } => {
                    assert_eq!(wire_code, code);
                    assert!(!message.trim().is_empty());
                }
                other => panic!("expected error for {code}, got {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn relay_needed_follows_bot_demand_without_opening_the_direct_door() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile_from(dir.path(), &gate, false, Arc::default());
        assert!(!mobile.wanted());
        assert!(!mobile.relay_needed());

        // Creating a bot invite turns on relay demand without enabling the direct door.
        let code = crate::access::fresh_code().unwrap();
        let id = crate::access::fresh_id().unwrap();
        mobile
            .config
            .core
            .access(Call::Invite {
                id: id.clone(),
                code: code.clone(),
                name: "remote".into(),
                mode: Mode::Bot { bot: "hide".into() },
            })
            .unwrap();
        assert!(mobile.relay_needed());
        assert!(!mobile.wanted());

        // Joining turns it into a standing bot connection; session caps and revoke work.
        let key = "a".repeat(64);
        mobile
            .config
            .core
            .access(Call::Join {
                code,
                key_sha256: key_hash(&key),
                program: None,
            })
            .unwrap();
        assert!(mobile.relay_needed());
        assert!(!mobile.wanted());

        let (g1, mut r1) = mobile.register_bot(1, id.clone()).expect("first slot");
        let (g2, mut r2) = mobile.register_bot(2, id.clone()).expect("second slot");
        assert!(matches!(
            mobile.register_bot(3, id.clone()),
            Err(BotSlotError::Busy)
        ));
        assert!(matches!(
            mobile.register_bot(4, "0000000000000099".into()),
            Err(BotSlotError::Unauthorized)
        ));

        // Revoking via Leave drops relay demand and signals open sessions immediately.
        mobile
            .config
            .core
            .access(Call::Leave {
                key_sha256: key_hash(&key),
            })
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), r1.wait_for(|v| *v))
            .await
            .expect("revoked r1")
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), r2.wait_for(|v| *v))
            .await
            .expect("revoked r2")
            .unwrap();
        drop((g1, g2));
        assert!(!mobile.relay_needed());
        mobile.shutdown().await;
    }

    #[tokio::test]
    async fn failed_join_rate_window_caps_at_thirty_and_resets_after_a_minute() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile_from(dir.path(), &gate, false, Arc::default());
        let start = Instant::now();
        for _ in 0..hide_relay_protocol::bot::MAX_FAILED_JOINS_PER_MINUTE {
            assert!(mobile.bot_join_allowed(start));
            mobile.record_bot_join_failure(start);
        }
        assert!(!mobile.bot_join_allowed(start + Duration::from_secs(30)));
        assert!(mobile.bot_join_allowed(start + Duration::from_secs(60)));
        mobile.shutdown().await;
    }
}
