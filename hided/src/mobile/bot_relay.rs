//! One outside bot connection's encrypted relay session (mission-157).
//!
//! Reached only from `relay::serve` on `Road::Relay` when the first decrypted
//! Noise application message carries `client_kind: "bot"`. Never reachable over
//! the Tailscale direct door (`Road::Direct`), and never reaches the phone
//! command set (`phone.rs`) or any core command outside `hide bot` talk.
//!
//! Each session takes one `BotClientMessage`, has its key judged once by the
//! core on the relay road (`Call::Status` with `KeyRoad::Relay`) and
//! runs one command through the one talk entry both roads use
//! (`desk_talk::talk`), answers with one `BotServerMessage`, and closes.
//! Diagnostics record no credentials, codes, post text, bot names or rooms.

use std::sync::Arc;
use std::time::{Duration, Instant};

use hide_core::DeskThreadCommand;
use hide_core::access::{Call, KeyRoad, Mode, Need, admit, key_hash};
use hide_core::workspace_control::access_caller_id;
use hide_relay_protocol::Error;
use hide_relay_protocol::bot::{
    BotCall, BotClientMessage, BotRefusal, BotServerMessage, MAX_ERROR_MESSAGE_BYTES,
    valid_error_code,
};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::{BotSlotError, Mobile, phone};
use crate::desk_talk::{Road, talk};

/// Bot sessions at once over the relay, every connection together. A room
/// has four peer seats (`MAX_PHONES_PER_ROOM`, `hide-relay/src/limits.rs`)
/// and the phones need theirs: two leave an iPhone and an Android, or two
/// phones, their seats.
pub(super) const MAX_SESSIONS: usize = 2;
/// Bot sessions at once of one connection: below [`MAX_SESSIONS`], so no one
/// key takes every bot seat and another tool always gets in. A connection's
/// commands run one after another, as a command line's do; a second one
/// beside its own `read --wait` is told busy and runs once that wait ends,
/// at most `RELAY_WAIT_MAX_MS` later.
pub(super) const MAX_CONNECTION_SESSIONS: usize = 1;

/// The most a bot session holds its relay seat after its final answer while
/// the outside peer reads it and leaves. The outside command closes as soon
/// as it has the answer, and the relay's `PeerLeft` ends this session at once;
/// this is only the cap for a peer that never leaves, after which
/// `relay::serve` sends `ClientMessage::Close`, which preempts frames the
/// peer has not read (`hide-relay/src/server.rs`).
const ANSWER_CLOSE_GRACE: Duration = Duration::from_secs(3);
/// The same cap for a refusal, shorter so an unadmitted peer cannot hold one
/// of the room's four seats.
const REFUSAL_CLOSE_GRACE: Duration = Duration::from_secs(1);

/// Refused keys and codes that get a diagnostic line of their own in one
/// window; past it they are only counted, so a flood from outside never
/// fills the log. It refuses nothing: a live code is judged by the core
/// whatever came before it, and a 128-bit code that lives ten minutes needs
/// no guess limit.
const REFUSALS_LOGGED: u32 = 30;
const REFUSAL_WINDOW: Duration = Duration::from_secs(60);

/// The refusals of the relay door since its window began.
#[derive(Debug, Default)]
pub(super) struct RefusalWindow {
    began: Option<Instant>,
    count: u32,
}

impl RefusalWindow {
    /// Counts one refusal; the line to log for it, if it gets one: the
    /// window's first ones, each, then one that says the rest are counted.
    fn count(&mut self, now: Instant) -> Option<&'static str> {
        if self
            .began
            .is_none_or(|began| now.saturating_duration_since(began) >= REFUSAL_WINDOW)
        {
            *self = Self {
                began: Some(now),
                count: 0,
            };
        }
        self.count = self.count.saturating_add(1);
        match self.count {
            count if count <= REFUSALS_LOGGED => Some("unauthorized"),
            count if count == REFUSALS_LOGGED + 1 => Some("more_counted_only"),
            _ => None,
        }
    }
}

fn diagnostic(connection: u64, kind: &str, reason: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_bot_relay",
        "kind": kind,
        "connection": connection,
        "reason": reason,
    }));
}

/// A key or code the core does not let in, logged within the window's cap.
fn refuse(mobile: &Mobile, connection: u64, kind: &str) -> BotServerMessage {
    let line = mobile
        .bot_refusals
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .count(Instant::now());
    if let Some(reason) = line {
        diagnostic(connection, kind, reason);
    }
    refused(BotRefusal::Unauthorized)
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
                message: "The answer is larger than the relay limit; read with --after or --before"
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

fn refused(reason: BotRefusal) -> BotServerMessage {
    BotServerMessage::Refused { reason }
}

/// The wire's error for a refusal the core or the talk gave: its code
/// without detail, and what to do about it. A key that ended while its
/// command ran is refused as a key that never was one.
fn error_message(raw_code: &str) -> BotServerMessage {
    let code = hide_core::coordination::split_refusal(raw_code).0;
    let code = code.split_once(':').map_or(code, |(head, _)| head);
    if matches!(
        code,
        "access_revoked" | "access_reapprove" | "access_bot_deleted"
    ) {
        return refused(BotRefusal::Unauthorized);
    }
    let code = if valid_error_code(code) {
        code
    } else {
        "access_unavailable"
    };
    let mut message: String = crate::desk_talk::next_action(raw_code)
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    message.truncate(message.floor_char_boundary(MAX_ERROR_MESSAGE_BYTES));
    if message.trim().is_empty() {
        message = "Retry; the reason is in Hide's diagnostic log".to_owned();
    }
    BotServerMessage::Error {
        code: code.to_owned(),
        message,
    }
}

/// The connection of a `Status` or `Join` answer that stands with a bot it
/// may talk with: its id. The core knows here only a key that joined by the
/// relay; every other one, and an ended one, is no bot connection.
fn standing(answer: &Value) -> Option<String> {
    let mode: Mode = serde_json::from_value(answer["mode"].clone()).ok()?;
    (answer["state"] == "connected" && admit(&mode, Need::Talk).is_ok())
        .then(|| answer["id"].as_str().filter(|id| !id.is_empty()))
        .flatten()
        .map(str::to_owned)
}

/// Serves one Noise session whose first decrypted message named
/// `client_kind: "bot"`: at most one answer, then the wait for the peer to
/// leave. The relay's `PeerLeft` drops this session's inbound queue (or
/// aborts its task), so `recv` returns as soon as the outside command has
/// read the answer and closed, and the routing close `relay::serve` sends
/// behind it never cuts the answer off; the grace only caps a peer that
/// never leaves. A frame from the peer instead ends the wait too, since a
/// one-shot session takes nothing after its request.
pub(super) async fn serve_socket(
    mut socket: phone::Socket,
    first_text: String,
    mobile: Arc<Mobile>,
    connection: u64,
) {
    let answer = match BotClientMessage::decode(&first_text) {
        Ok(BotClientMessage::Join { code, key }) => {
            Some(join(&mobile, connection, code, &key).await)
        }
        Ok(BotClientMessage::Call { key, call }) => {
            run(&mut socket, &mobile, connection, &key, call).await
        }
        Err(error) => {
            diagnostic(connection, "bot_relay.invalid_request", &error.to_string());
            Some(refused(BotRefusal::InvalidRequest))
        }
    };
    // The peer left while its command ran: nobody is there to answer.
    let Some(answer) = answer else { return };
    let grace = match answer {
        BotServerMessage::Refused { .. } => REFUSAL_CLOSE_GRACE,
        _ => ANSWER_CLOSE_GRACE,
    };
    if send_message(&mut socket, connection, &answer).await {
        let _ = tokio::time::timeout(grace, socket.recv()).await;
    }
}

/// `hide bot join` through the relay: the core judges the code, whatever
/// this door refused before it.
async fn join(mobile: &Arc<Mobile>, connection: u64, code: String, key: &str) -> BotServerMessage {
    let key_sha256 = key_hash(key);
    let core = Arc::clone(&mobile.config.core);
    let joined = tokio::task::spawn_blocking(move || {
        core.access(Call::Join {
            code,
            key_sha256,
            road: KeyRoad::Relay,
            program: None,
        })
    })
    .await;
    match joined {
        Ok(Ok(value)) if standing(&value).is_some() => BotServerMessage::Answer { value },
        _ => refuse(mobile, connection, "bot_relay.join_refused"),
    }
}

/// One `hide bot` command of a key: none when the peer left before its answer.
async fn run(
    socket: &mut phone::Socket,
    mobile: &Arc<Mobile>,
    connection: u64,
    key: &str,
    call: BotCall,
) -> Option<BotServerMessage> {
    let key_sha256 = key_hash(key);
    let core = Arc::clone(&mobile.config.core);
    let asked = key_sha256.clone();
    let status = tokio::task::spawn_blocking(move || {
        core.access(Call::Status {
            key_sha256: asked,
            road: KeyRoad::Relay,
        })
    })
    .await;
    let status = match status {
        Ok(Ok(status)) => status,
        _ => return Some(refuse(mobile, connection, "bot_relay.auth_refused")),
    };
    let Some(id) = standing(&status) else {
        return Some(refuse(mobile, connection, "bot_relay.auth_refused"));
    };
    let (seat, revoked) = match mobile.register_bot(connection, id.clone()) {
        Ok(registered) => registered,
        Err(BotSlotError::Unauthorized) => {
            return Some(refuse(mobile, connection, "bot_relay.auth_refused"));
        }
        Err(BotSlotError::Busy) => {
            diagnostic(connection, "bot_relay.busy", "session_limit");
            return Some(refused(BotRefusal::Busy));
        }
    };
    let command = match call {
        BotCall::Status {} => return Some(BotServerMessage::Answer { value: status }),
        BotCall::Leave {} => {
            let core = Arc::clone(&mobile.config.core);
            let left = tokio::task::spawn_blocking(move || {
                core.access(Call::Leave {
                    key_sha256,
                    road: KeyRoad::Relay,
                })
            })
            .await;
            return Some(match left {
                Ok(Ok(value)) if value.is_object() => BotServerMessage::Answer { value },
                Ok(Err(code)) => error_message(&code),
                _ => error_message("access_unavailable"),
            });
        }
        BotCall::List { bot: None, .. } => DeskThreadCommand::Bots {},
        BotCall::List { bot, limit } => DeskThreadCommand::List { bot, limit },
        BotCall::Send { bot, body, intent } => DeskThreadCommand::Send {
            bot: Some(bot),
            text: body,
            files: Vec::new(),
            intent: Some(intent),
            from: None,
        },
        BotCall::Reply {
            thread,
            body,
            intent,
        } => DeskThreadCommand::Reply {
            thread,
            text: body,
            files: Vec::new(),
            intent: Some(intent),
            from: None,
        },
        BotCall::Read {
            thread,
            after,
            before,
            wait,
        } => DeskThreadCommand::Read {
            thread,
            after,
            before,
            device: None,
            wait,
        },
    };
    // The wait's caller is here while this session holds the sender: gone,
    // the wait ends (`desk_talk::read_waiting`).
    let (here, left) = watch::channel(false);
    let core = Arc::clone(&mobile.config.core);
    let attachments = Arc::clone(&mobile.config.attachments);
    let keyed = Arc::clone(&mobile.config.desk_calls);
    let desk_talk = Arc::clone(&mobile.config.desk_talk);
    let work = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        // The seat counts the work, not the peer: a send whose peer left is
        // still running, and keeps its place until it is done.
        let _seat = seat;
        // The key stands, Hide Bot is on, and its last use is recorded.
        core.access(Call::Check { id: id.clone() })?;
        let device = core.node().as_str().to_owned();
        talk(
            &core,
            (&attachments, &keyed, &desk_talk),
            (&device, &access_caller_id(&id, None)),
            command,
            Road::Relay { left },
        )
    });
    let ended = ended(work, revoked, async {
        let _ = socket.recv().await;
    })
    .await;
    drop(here);
    Some(match ended {
        Ended::PeerLeft => return None,
        // A connection ended while its command ran gets nothing of its
        // answer (끊기 closes its open sessions), whatever it already did.
        Ended::Revoked => refused(BotRefusal::Unauthorized),
        Ended::Work(Ok(Ok(value))) if value.is_object() => BotServerMessage::Answer { value },
        Ended::Work(Ok(Err(code))) => error_message(&code),
        Ended::Work(_) => error_message("access_unavailable"),
    })
}

/// How a command's session ended.
#[derive(Debug, PartialEq)]
enum Ended<T> {
    Work(T),
    Revoked,
    PeerLeft,
}

/// The first of the command's work done, its connection ended and its peer
/// gone. The work holds the session's seat, and the seat holds the sender of
/// `revoked`: a closed channel is the work ending, not a disconnect, so only
/// a `true` in it is one, and the work's own answer is waited for.
async fn ended<T>(
    work: impl Future<Output = T>,
    mut revoked: watch::Receiver<bool>,
    peer_left: impl Future<Output = ()>,
) -> Ended<T> {
    tokio::pin!(work, peer_left);
    let first = tokio::select! {
        biased;
        done = &mut work => Ended::Work(done),
        Ok(_) = revoked.wait_for(|revoked| *revoked) => Ended::Revoked,
        () = &mut peer_left => Ended::PeerLeft,
    };
    match first {
        Ended::Work(_) if *revoked.borrow() => Ended::Revoked,
        first => first,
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
    async fn relay_socket_needed_follows_bot_demand_without_opening_the_direct_door() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile_from(dir.path(), &gate, false, Arc::default());
        assert!(!mobile.phone_roads_wanted());
        assert!(!mobile.relay_socket_needed());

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
        assert!(mobile.relay_socket_needed());
        assert!(!mobile.phone_roads_wanted());
        assert!(mobile.keep_alive(), "a live invite keeps Hide running");

        // Joining turns it into a standing bot connection; session caps and revoke work.
        let key = "a".repeat(64);
        mobile
            .config
            .core
            .access(Call::Join {
                code,
                key_sha256: key_hash(&key),
                road: KeyRoad::Relay,
                program: None,
            })
            .unwrap();
        assert!(mobile.relay_socket_needed());
        assert!(!mobile.phone_roads_wanted());

        let (g1, mut r1) = mobile.register_bot(1, id.clone()).expect("first slot");
        assert!(matches!(
            mobile.register_bot(2, id.clone()),
            Err(BotSlotError::Busy)
        ));
        assert!(matches!(
            mobile.register_bot(3, "0000000000000099".into()),
            Err(BotSlotError::Unauthorized)
        ));
        // A second connection gets in while the first holds all it may
        // (security O2); a third is told busy, so phones keep their seats.
        let others: Vec<String> = (0..2)
            .map(|n| {
                let code = crate::access::fresh_code().unwrap();
                let id = crate::access::fresh_id().unwrap();
                let core = &mobile.config.core;
                core.access(Call::Invite {
                    id: id.clone(),
                    code: code.clone(),
                    name: format!("other-{n}"),
                    mode: Mode::Bot { bot: "hide".into() },
                })
                .unwrap();
                core.access(Call::Join {
                    code,
                    key_sha256: key_hash(&format!("{n}").repeat(64)),
                    road: KeyRoad::Relay,
                    program: None,
                })
                .unwrap();
                id
            })
            .collect();
        let (g2, mut r2) = mobile
            .register_bot(4, others[0].clone())
            .expect("another connection's slot");
        assert!(matches!(
            mobile.register_bot(5, others[1].clone()),
            Err(BotSlotError::Busy)
        ));

        // Revoking via Leave drops relay demand and signals open sessions immediately.
        mobile
            .config
            .core
            .access(Call::Leave {
                key_sha256: key_hash(&key),
                road: KeyRoad::Relay,
            })
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), r1.wait_for(|v| *v))
            .await
            .expect("revoked r1")
            .unwrap();
        // Only the ended connection's session closes.
        assert!(!*r2.borrow_and_update());
        drop((g1, g2));
        assert!(
            mobile.relay_socket_needed(),
            "the other connections still stand"
        );
        assert!(
            mobile.keep_alive(),
            "a standing connection keeps Hide running"
        );
        for (n, _) in others.iter().enumerate() {
            mobile
                .config
                .core
                .access(Call::Leave {
                    key_sha256: key_hash(&format!("{n}").repeat(64)),
                    road: KeyRoad::Relay,
                })
                .unwrap();
        }
        assert!(!mobile.relay_socket_needed());
        assert!(!mobile.keep_alive(), "with none left Hide may go idle");
        mobile.shutdown().await;
    }

    /// A connection that joined on this computer cannot use the relay, so it
    /// opens no link; its program still needs Hide running.
    #[tokio::test]
    async fn a_connection_of_this_computer_keeps_hide_running_without_the_relay() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile_from(dir.path(), &gate, false, Arc::default());
        let core = &mobile.config.core;
        let code = crate::access::fresh_code().unwrap();
        let id = crate::access::fresh_id().unwrap();
        core.access(Call::Invite {
            id: id.clone(),
            code: code.clone(),
            name: "here".into(),
            mode: Mode::Bot { bot: "hide".into() },
        })
        .unwrap();
        assert!(mobile.relay_socket_needed(), "the invite may join by it");

        let key_sha256 = key_hash(&"a".repeat(64));
        core.access(Call::Join {
            code,
            key_sha256: key_sha256.clone(),
            road: KeyRoad::Local,
            program: None,
        })
        .unwrap();
        assert!(!mobile.relay_socket_needed());
        assert!(mobile.keep_alive());
        assert!(matches!(
            mobile.register_bot(1, id),
            Err(BotSlotError::Unauthorized)
        ));

        core.access(Call::Leave {
            key_sha256,
            road: KeyRoad::Local,
        })
        .unwrap();
        assert!(!mobile.keep_alive());
        mobile.shutdown().await;
    }

    /// The seat leaves with the work, a moment before the work's answer is
    /// there to read (review round 2, S2): that is no disconnect.
    #[tokio::test]
    async fn a_finished_command_is_answered_though_its_seat_left_first() {
        let (seat, revoked) = watch::channel(false);
        let work = async move {
            drop(seat);
            for _ in 0..8 {
                tokio::task::yield_now().await;
            }
            "posted"
        };
        assert_eq!(
            ended(work, revoked, std::future::pending()).await,
            Ended::Work("posted")
        );

        // A real disconnect ends it at once, and wins over an answer that
        // came with it.
        let (seat, revoked) = watch::channel(false);
        seat.send(true).unwrap();
        assert_eq!(
            ended(
                std::future::pending::<()>(),
                revoked.clone(),
                std::future::pending()
            )
            .await,
            Ended::Revoked
        );
        assert_eq!(
            ended(std::future::ready(()), revoked, std::future::pending()).await,
            Ended::Revoked
        );
    }

    /// A page cut to the phone's budget, with a wait's end beside it, always
    /// fits one answer, so a long thread is cut (`more`), never refused.
    #[test]
    fn the_longest_page_a_read_answers_fits_the_relay() {
        let longest = hide_core::agent_state::phone::LIST_BUDGET;
        let page = json!({
            "text": "a".repeat(longest - r#"{"text":""}"#.len()),
            "ended": hide_core::DeskWaitEnd::Disconnected,
        });
        assert!(BotServerMessage::Answer { value: page }.encode().is_ok());
    }

    #[test]
    fn refusals_past_the_windows_cap_are_counted_without_a_line_of_their_own() {
        let mut window = RefusalWindow::default();
        let start = Instant::now();
        for _ in 0..REFUSALS_LOGGED {
            assert_eq!(window.count(start), Some("unauthorized"));
        }
        assert_eq!(window.count(start), Some("more_counted_only"));
        assert_eq!(window.count(start + Duration::from_secs(59)), None);
        assert_eq!(window.count(start + REFUSAL_WINDOW), Some("unauthorized"));
    }
}
