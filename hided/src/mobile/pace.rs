//! The pace of what one phone connection is sent
//! (`docs/relay-protocol/routing.md`, Who paces what).
//!
//! The relay holds at most `MAX_QUEUED_FRAMES` envelopes for a phone and
//! refuses the phone at the next one (`outbound_queue`). hided hands the relay
//! a phone's messages far faster than a phone's link takes them, so every
//! message to a phone passes this one ledger of its connection, which keeps
//! what is out to the phone, counted in relay envelopes, under that: the
//! phone's confirmations make room, never a timer.
//!
//! A phone whose first frame says `acks` confirms every message it receives
//! by their count (`{type: "ack", received}`), and the connection's `hello`
//! says this computer reads them: every message then waits until at most
//! [`WINDOW`] envelopes are out. A phone of an older bundle confirms only the
//! chunks of a View (`look_ack`), so for it only a View's frames wait, at
//! most [`LOOK_FRAMES`] of them, and everything else goes at once as it did
//! before; that is the transition path for bundles that never ack, and it
//! goes when `PHONE_PROTOCOL` is next raised.
//!
//! The socket loop (`phone.rs`) asks the ledger before it encrypts each
//! message ([`Pace::take`]) and holds what has no room yet; a View's transfer
//! is one connection-wide transfer at a time ([`Pace::begin`]) whose frames
//! reach the loop through [`Pace::send`].

use std::collections::VecDeque;

use hide_core::agent_state::phone::FRAME_LIMIT;
use hide_relay_protocol::{frame::MAX_QUEUED_FRAMES, noise::CHUNK_DATA};
use serde_json::Value;
use tokio::sync::{mpsc, watch};

/// The relay envelopes a phone that confirms every message may have out:
/// the relay's eight less one for the one message that leaves without
/// waiting, the `refused` that ends a connection, so a phone that fell behind
/// is never refused by the relay over it.
pub const WINDOW: usize = MAX_QUEUED_FRAMES - 1;
/// The envelopes a phone may leave unconfirmed: it says `ack` at the next one
/// (`ACK_AT` in `web/src/mobile/acks.ts`), never by a clock, so that however
/// long its own link stalls no more than two `ack`s are on their way.
pub const UNCONFIRMED: usize = 2;
// The largest message fits beside what the phone leaves unconfirmed, so every
// message can go once what is out drains.
const _: () = assert!(UNCONFIRMED + envelopes(FRAME_LIMIT) <= WINDOW);
const _: () = assert!(WINDOW / (UNCONFIRMED + 1) == 2);

/// The relay frames of View content an older phone may have out that it has
/// not confirmed: the socket's eight less the relay frames of the largest
/// frame the phone is sent (`FRAME_LIMIT`, five), since for that phone every
/// other message goes at once, so a list or a conversation page of any size
/// still fits beside a transfer.
/// That holds while the phone opens one View at a time. A View opened before
/// the last one's chunk 0 was confirmed adds that transfer's head and chunk 0
/// (`Ledger::may_send`): one such reopen leaves three frames, about 196 KiB,
/// for the rest, and only a phone that opens three Views in a row without
/// receiving anything can fill the queue
/// (`docs/adr/0059-mobile-companion/files-and-input.md`).
pub const LOOK_FRAMES: u64 = (MAX_QUEUED_FRAMES - envelopes(FRAME_LIMIT)) as u64;
// A head and a chunk 0 must fit, or a View could never start.
const _: () = assert!(LOOK_FRAMES >= 2);

/// The relay envelopes a message of `len` bytes leaves as
/// (`Session::send_message`): one per `CHUNK_DATA` bytes, and one for an
/// empty message.
pub const fn envelopes(len: usize) -> usize {
    if len == 0 {
        1
    } else {
        len.div_ceil(CHUNK_DATA)
    }
}

/// One phone connection's ledger, for its whole life, shared by the socket
/// loop and every View transfer it runs.
pub struct Pace {
    ledger: watch::Sender<Ledger>,
    /// Held while a View frame is numbered and handed to the socket loop, so
    /// View frames reach it in the order they are numbered.
    sending: tokio::sync::Mutex<()>,
}

struct Ledger {
    /// The phone confirms every message (`ack`); else only View chunks.
    every: bool,
    /// Messages the socket sent on this connection, `paired` and `hello`
    /// included: what an `ack` counts.
    messages: u64,
    /// Each message out that the phone has not confirmed, oldest first: its
    /// number and its relay envelopes. Only a phone that confirms every
    /// message has any.
    out: VecDeque<(u64, usize)>,
    /// The relay envelopes of `out`.
    envelopes: usize,
    /// View frames numbered on this connection, for an older phone.
    view_sent: u64,
    /// Every View frame numbered below this has left the relay's queue.
    view_drained: u64,
    /// The one transfer that may send; an earlier one stops at its next frame.
    current: Option<Current>,
}

struct Current {
    request_id: String,
    /// The number of its chunk 0, once sent.
    first_chunk: u64,
    chunks_sent: u64,
    /// Whether the phone confirmed any of its chunks.
    confirmed: bool,
}

/// Which frame of a transfer is to be sent.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Part {
    Head,
    Chunk,
    End,
}

impl Ledger {
    /// Whether `request_id` may send its next View frame now; `None` once a
    /// later transfer took its place. A phone that confirms every message
    /// paces the frame in the socket loop, with every other message.
    fn may_send(&self, request_id: &str) -> Option<bool> {
        let current = self
            .current
            .as_ref()
            .filter(|current| current.request_id == request_id)?;
        if self.every {
            return Some(true);
        }
        // Only a confirmed chunk of this transfer proves that what earlier
        // ones left in the queue is gone (the relay keeps a socket's frames in
        // order), so its head and chunk 0, or its end when it has none, go
        // whatever is still out: holding them back could wait forever.
        let opening = !current.confirmed && current.chunks_sent == 0;
        Some(opening || self.view_sent - self.view_drained < LOOK_FRAMES)
    }

    /// Numbers the next View frame of `request_id`; false once it is not
    /// current.
    fn record(&mut self, request_id: &str, part: Part) -> bool {
        let number = self.view_sent;
        let Some(current) = self
            .current
            .as_mut()
            .filter(|current| current.request_id == request_id)
        else {
            return false;
        };
        if part == Part::Chunk {
            if current.chunks_sent == 0 {
                current.first_chunk = number;
            }
            current.chunks_sent += 1;
        }
        self.view_sent += 1;
        true
    }
}

impl Default for Pace {
    /// The ledger of an older phone, which confirms only View chunks.
    fn default() -> Self {
        Self::new(false)
    }
}

impl Pace {
    /// The ledger of a connection whose phone confirms every message
    /// (`every`) or only View chunks.
    pub fn new(every: bool) -> Self {
        let ledger = Ledger {
            every,
            messages: 0,
            out: VecDeque::new(),
            envelopes: 0,
            view_sent: 0,
            view_drained: 0,
            current: None,
        };
        Self {
            ledger: watch::channel(ledger).0,
            sending: tokio::sync::Mutex::new(()),
        }
    }

    /// Whether the phone confirms every message, which its `hello` tells it.
    pub fn confirms_every(&self) -> bool {
        self.ledger.borrow().every
    }

    /// Counts a message of `envelopes` relay envelopes as out when the phone
    /// has room for it, which the socket loop then sends; false while it has
    /// none. An older phone always has room.
    pub fn take(&self, envelopes: usize) -> bool {
        let mut taken = false;
        // Nothing waits on this part of the ledger, so no one is woken.
        self.ledger.send_if_modified(|ledger| {
            if ledger.every && ledger.envelopes + envelopes > WINDOW {
                return false;
            }
            ledger.messages += 1;
            if ledger.every {
                ledger.out.push_back((ledger.messages, envelopes));
                ledger.envelopes += envelopes;
            }
            taken = true;
            false
        });
        taken
    }

    /// The messages sent on this connection so far, as an `ack` counts them.
    pub fn messages(&self) -> u64 {
        self.ledger.borrow().messages
    }

    /// The phone has received `received` messages of this connection, and
    /// with them every envelope they left as. A count it already gave changes
    /// nothing; one past what was sent, or from a phone that never said it
    /// confirms, is refused with its reason.
    pub fn ack(&self, received: u64) -> Result<(), &'static str> {
        let mut answer = Ok(());
        self.ledger.send_if_modified(|ledger| {
            if !ledger.every {
                answer = Err("ack_unasked");
            } else if received > ledger.messages {
                answer = Err("ack_ahead");
            } else {
                while let Some(&(number, envelopes)) = ledger.out.front()
                    && number <= received
                {
                    ledger.out.pop_front();
                    ledger.envelopes -= envelopes;
                }
            }
            false
        });
        answer
    }

    /// Whether `frame` is a View frame of a transfer a later one replaced:
    /// the phone drops it, so the socket loop does not send it.
    pub fn stale(&self, frame: &Value) -> bool {
        let transfer = matches!(
            frame.get("type").and_then(Value::as_str),
            Some("look_head" | "look_chunk" | "look_end")
        );
        let ledger = self.ledger.borrow();
        transfer
            && ledger
                .current
                .as_ref()
                .map(|current| current.request_id.as_str())
                != frame.get("request_id").and_then(Value::as_str)
    }

    /// `request_id` becomes the one transfer that sends; the one before stops.
    pub fn begin(&self, request_id: &str) {
        self.ledger.send_modify(|ledger| {
            ledger.current = Some(Current {
                request_id: request_id.to_owned(),
                first_chunk: 0,
                chunks_sent: 0,
                confirmed: false,
            });
        });
    }

    /// The phone received chunk `seq` of `request_id`, and with it every View
    /// frame sent before it. A confirmation of another request, or of a chunk
    /// not sent, proves nothing and changes nothing.
    pub fn look_ack(&self, request_id: &str, seq: u64) {
        self.ledger.send_if_modified(|ledger| {
            let Some(current) = ledger
                .current
                .as_mut()
                .filter(|current| current.request_id == request_id && seq < current.chunks_sent)
            else {
                return false;
            };
            current.confirmed = true;
            let drained = current.first_chunk + seq + 1;
            let changed = drained > ledger.view_drained;
            ledger.view_drained = ledger.view_drained.max(drained);
            changed
        });
    }

    /// Hands one View frame of `request_id` to the socket loop once the
    /// ledger has room for it; false when a later transfer took its place or
    /// the socket is gone.
    pub async fn send(
        &self,
        request_id: &str,
        part: Part,
        frame: Value,
        frames: &mpsc::Sender<Value>,
    ) -> bool {
        let mut ledger = self.ledger.subscribe();
        let room = ledger
            .wait_for(|ledger| ledger.may_send(request_id) != Some(false))
            .await
            .map(|ledger| ledger.may_send(request_id).is_some());
        if !matches!(room, Ok(true)) {
            return false;
        }
        let _sending = self.sending.lock().await;
        let mut current = false;
        self.ledger
            .send_modify(|ledger| current = ledger.record(request_id, part));
        current && frames.send(frame).await.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_relay_protocol::noise::{NoiseKeypair, Session};

    /// The count the ledger charges a message is what the Noise session
    /// sends it as, at every size a phone frame can have.
    #[test]
    fn a_message_is_charged_the_envelopes_it_leaves_as() {
        let key = NoiseKeypair::generate().unwrap();
        let mut device = Session::responder(&key, 7).unwrap();
        let mut phone = Session::initiator(&key.public_key(), 7).unwrap();
        device
            .read_handshake(&phone.write_handshake().unwrap())
            .unwrap();
        phone
            .read_handshake(&device.write_handshake().unwrap())
            .unwrap();
        for len in [
            0,
            1,
            CHUNK_DATA - 1,
            CHUNK_DATA,
            CHUNK_DATA + 1,
            3 * CHUNK_DATA,
            FRAME_LIMIT,
        ] {
            let sent = device.send_message(&vec![b'x'; len]).unwrap();
            assert_eq!(sent.len(), envelopes(len), "{len} bytes");
        }
        // The phone counts them by the same size and confirms at the same one.
        let phone = include_str!("../../../web/src/mobile/acks.ts");
        assert!(phone.contains(&format!("CHUNK_DATA = {CHUNK_DATA};")));
        assert!(phone.contains(&format!("ACK_AT = {};", UNCONFIRMED + 1)));
    }

    /// A phone that confirms every message never has more than the window
    /// out, whatever the messages' sizes; its count makes room in order, a
    /// count already given or past what was sent makes none.
    #[test]
    fn a_phone_that_confirms_has_at_most_the_window_out() {
        let pace = Pace::new(true);
        // Seven one-envelope messages fill it.
        for _ in 0..WINDOW {
            assert!(pace.take(1));
        }
        assert!(!pace.take(1), "an envelope past the window");
        assert_eq!(pace.ack(WINDOW as u64 + 1), Err("ack_ahead"));
        assert!(!pace.take(1), "a count past what was sent made room");
        // Two read: a message of the largest size waits for five.
        assert_eq!(pace.ack(2), Ok(()));
        assert!(!pace.take(envelopes(FRAME_LIMIT)));
        assert!(pace.take(2));
        assert_eq!(pace.ack(2), Ok(()));
        assert!(!pace.take(1), "a count given again made room");
        // Everything read: the largest message goes, and fills five of seven.
        assert_eq!(pace.ack(WINDOW as u64 + 1), Ok(()));
        assert!(pace.take(envelopes(FRAME_LIMIT)));
        assert!(pace.take(2));
        assert!(!pace.take(1));
    }

    /// For a phone that confirms every message, a View's frames are not
    /// held by `look_ack`: the socket loop paces them with every other
    /// message. A transfer a later one replaced still stops at its next frame.
    #[tokio::test]
    async fn a_view_of_a_phone_that_confirms_waits_in_the_socket_loop_alone() {
        let pace = Pace::new(true);
        let (frames, mut handed) = mpsc::channel(64);
        pace.begin("r-1");
        let frame =
            |seq: u64| serde_json::json!({"type": "look_chunk", "request_id": "r-1", "seq": seq});
        for seq in 0..4 * LOOK_FRAMES {
            assert!(pace.send("r-1", Part::Chunk, frame(seq), &frames).await);
        }
        assert_eq!(handed.len() as u64, 4 * LOOK_FRAMES);
        pace.begin("r-2");
        assert!(!pace.send("r-1", Part::Chunk, frame(0), &frames).await);
        handed.close();
    }

    /// An older phone is never held back outside a View, and its stray
    /// `ack` is refused; a View frame of a replaced transfer is stale.
    #[test]
    fn an_older_phone_is_never_held_and_a_replaced_transfers_frames_are_stale() {
        let pace = Pace::default();
        assert!(!pace.confirms_every());
        for _ in 0..4 * MAX_QUEUED_FRAMES {
            assert!(pace.take(envelopes(FRAME_LIMIT)));
        }
        assert_eq!(pace.ack(1), Err("ack_unasked"));
        let chunk = |request_id: &str| serde_json::json!({"type": "look_chunk", "request_id": request_id, "seq": 0, "data": ""});
        pace.begin("r-1");
        assert!(!pace.stale(&chunk("r-1")));
        pace.begin("r-2");
        assert!(pace.stale(&chunk("r-1")));
        assert!(!pace.stale(&chunk("r-2")));
        // An answer is never stale, whichever request it answers.
        let answer =
            serde_json::json!({"type": "look_result", "request_id": "r-1", "state": "not_found"});
        assert!(!pace.stale(&answer));
    }
}
