//! JSON-RPC 2.0 with an agent in its room (docs/adr/0073), one JSON value per
//! line, as ACP v1 frames it.
//!
//! The room numbers every line of either side, and the number of the line a
//! message came in goes with it to the sink. The reader thread answers the
//! requests this side sent, either to a caller waiting on
//! [`Connection::call`] or as an [`Incoming::Reply`] carrying the tag
//! [`Connection::send`] was given, and hands every request and notification
//! the agent sends to the sink. Writes come from the connection's owner and
//! from a thread it starts to wait for one answer; the writer's lock keeps
//! each message whole.
//!
//! A connection that takes a room over goes on where the earlier one was. Its
//! own requests take ids no earlier one of that room used: each request was a
//! line of the room, so the ids start at the number of the room's next line.
//! The two calls a later connection must know by themselves, a prompt and a
//! message given to a running turn, name their id ([`Connection::send_as`],
//! [`Connection::call_as`]), far above any count of lines.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hide_holder_protocol::room::{FromRoom, Side, ToRoom, read_from_room, write_to_room};
use serde_json::{Value, json};

/// Requests this side may have unanswered at once. Desk sends one prompt and
/// a few control requests at a time.
pub const MAX_PENDING: usize = 16;

/// A JSON-RPC error the agent answered with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    /// What the agent adds to it, such as which refusal it is.
    pub data: Option<Value>,
}

/// Why a request got no result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CallError {
    /// The agent answered with an error.
    Rejected(RpcError),
    /// No answer came within the deadline; the request may still run.
    Unanswered,
    /// The stream ended, or could not be written.
    Closed(String),
    /// [`MAX_PENDING`] requests are already out.
    Busy,
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(error) => write!(f, "rejected {}: {}", error.code, error.message),
            Self::Unanswered => f.write_str("unanswered"),
            Self::Closed(why) => write!(f, "closed: {why}"),
            Self::Busy => f.write_str("busy"),
        }
    }
}

/// What the agent sent that no caller is waiting for.
#[derive(Debug)]
pub enum Incoming {
    Notification {
        method: String,
        params: Value,
    },
    /// A request the agent waits on; [`Connection::respond`] answers it.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    /// The answer to a request sent with [`Connection::send`].
    Reply {
        tag: u64,
        result: Result<Value, CallError>,
    },
    /// The stream ended; nothing more comes.
    Closed {
        why: String,
    },
}

/// Takes each message with the number of the line it came in.
pub type Sink = Arc<dyn Fn(u64, Incoming) + Send + Sync>;

/// One message of either side, as a line of the room holds it.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
        params: Value,
    },
    Response {
        id: Value,
        result: Result<Value, RpcError>,
    },
}

impl Message {
    /// The message `line` holds; none for a line that is not JSON-RPC (an
    /// adapter's stray print), which is not part of the protocol.
    pub fn read(line: &[u8]) -> Option<Self> {
        let Ok(Value::Object(mut message)) = serde_json::from_slice::<Value>(line) else {
            return None;
        };
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let id = message.remove("id").filter(|id| !id.is_null());
        Some(match (method, id) {
            (Some(method), Some(id)) => Self::Request {
                id,
                method,
                params: message.remove("params").unwrap_or(Value::Null),
            },
            (Some(method), None) => Self::Notification {
                method,
                params: message.remove("params").unwrap_or(Value::Null),
            },
            (None, Some(id)) => Self::Response {
                id,
                result: match message.remove("error") {
                    Some(error) => Err(RpcError {
                        code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                        message: error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        data: error.get("data").cloned(),
                    }),
                    None => Ok(message.remove("result").unwrap_or(Value::Null)),
                },
            },
            (None, None) => return None,
        })
    }
}

enum Waiter {
    Call(mpsc::Sender<Result<Value, CallError>>),
    Tagged(u64),
}

struct Shared {
    pending: Mutex<HashMap<u64, Waiter>>,
    closed: Mutex<Option<String>>,
    /// The number of the next line to be read.
    next_line: AtomicU64,
}

/// A request of this side whose answer is still to come
/// ([`Connection::call_as`], [`Connection::answer_to`]).
pub struct Awaited {
    id: u64,
    answer: mpsc::Receiver<Result<Value, CallError>>,
}

pub struct Connection {
    writer: Mutex<Box<dyn Write + Send>>,
    shared: Arc<Shared>,
    next_id: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Connection {
    /// A connection that writes to a room, is sent its lines from `from` on,
    /// and joined it as its next new line had the number `next`. It hears
    /// nothing until [`Self::follow`].
    pub fn new(writer: impl Write + Send + 'static, from: u64, next: u64) -> Arc<Self> {
        Arc::new(Self {
            writer: Mutex::new(Box::new(writer)),
            shared: Arc::new(Shared {
                pending: Mutex::new(HashMap::new()),
                closed: Mutex::new(None),
                next_line: AtomicU64::new(from),
            }),
            next_id: AtomicU64::new(next),
        })
    }

    /// Starts reading `reader` on a thread of its own, which ends with the
    /// stream.
    pub fn follow(
        &self,
        reader: impl Read + Send + 'static,
        sink: Sink,
    ) -> std::io::Result<std::thread::JoinHandle<()>> {
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name("hide-desk-rpc".into())
            .spawn(move || read_loop(reader, &shared, &sink))
    }

    /// The number of the next line to be read: read just before a prompt goes
    /// out, it is the first its turn owns, since a `session/load` replays the
    /// whole conversation as lines that all land before the load answers.
    pub fn next_line(&self) -> u64 {
        self.shared.next_line.load(Ordering::SeqCst)
    }

    /// Whether every line before `line` was read.
    pub(crate) fn heard_all_before(&self, line: u64) -> bool {
        self.next_line() >= line
    }

    /// Line `line` was read.
    pub(crate) fn heard(&self, line: u64) {
        self.shared.next_line.store(line + 1, Ordering::SeqCst);
    }

    /// Lets the room forget every line through `line`.
    pub fn taken(&self, line: u64) -> Result<(), CallError> {
        self.put(&ToRoom::Taken(line))
    }

    fn own_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Sends `method` and waits for its answer until `timeout` passes.
    pub fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, CallError> {
        let awaited = self.call_as(self.own_id(), method, params)?;
        self.wait(&awaited, timeout)
    }

    /// Sends `method` under `id`, for [`Self::wait`].
    pub fn call_as(&self, id: u64, method: &str, params: Value) -> Result<Awaited, CallError> {
        let awaited = self.answer_to(id)?;
        self.request(id, method, params)?;
        Ok(awaited)
    }

    /// The answer to request `id`, which an earlier connection of this room
    /// sent.
    pub fn answer_to(&self, id: u64) -> Result<Awaited, CallError> {
        let (sender, answer) = mpsc::channel();
        self.register(id, Waiter::Call(sender))?;
        Ok(Awaited { id, answer })
    }

    pub fn wait(&self, awaited: &Awaited, timeout: Duration) -> Result<Value, CallError> {
        match awaited.answer.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                lock(&self.shared.pending).remove(&awaited.id);
                Err(CallError::Unanswered)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(self.closed_error()),
        }
    }

    /// Sends `method` without waiting: its answer reaches the sink as an
    /// [`Incoming::Reply`] with `tag`, or a closed reply when the stream
    /// ends first.
    pub fn send(&self, method: &str, params: Value, tag: u64) -> Result<(), CallError> {
        self.send_as(self.own_id(), method, params, tag)
    }

    /// [`Self::send`] under `id`.
    pub fn send_as(&self, id: u64, method: &str, params: Value, tag: u64) -> Result<(), CallError> {
        self.reply_to(id, tag)?;
        self.request(id, method, params)
    }

    /// Has the answer to request `id`, which an earlier connection of this
    /// room sent, reach the sink with `tag`.
    pub fn reply_to(&self, id: u64, tag: u64) -> Result<(), CallError> {
        self.register(id, Waiter::Tagged(tag))
    }

    fn request(&self, id: u64, method: &str, params: Value) -> Result<(), CallError> {
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .inspect_err(|_| {
                lock(&self.shared.pending).remove(&id);
            })
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<(), CallError> {
        self.write(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    /// Answers a request the agent sent.
    pub fn respond(&self, id: &Value, result: Value) -> Result<(), CallError> {
        self.write(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    /// Refuses a request the agent sent.
    pub fn respond_error(&self, id: &Value, code: i64, message: &str) -> Result<(), CallError> {
        self.write(
            &json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
        )
    }

    fn register(&self, id: u64, waiter: Waiter) -> Result<(), CallError> {
        if let Some(why) = lock(&self.shared.closed).clone() {
            return Err(CallError::Closed(why));
        }
        let mut pending = lock(&self.shared.pending);
        if pending.len() >= MAX_PENDING {
            return Err(CallError::Busy);
        }
        pending.insert(id, waiter);
        Ok(())
    }

    fn write(&self, message: &Value) -> Result<(), CallError> {
        let line = serde_json::to_vec(message)
            .map_err(|error| CallError::Closed(format!("encode: {error}")))?;
        self.put(&ToRoom::Line(line))
    }

    fn put(&self, message: &ToRoom) -> Result<(), CallError> {
        let mut writer = lock(&self.writer);
        write_to_room(&mut *writer, message)
            .and_then(|()| writer.flush())
            .map_err(|error| CallError::Closed(format!("write: {}", error.kind())))
    }

    fn closed_error(&self) -> CallError {
        CallError::Closed(
            lock(&self.shared.closed)
                .clone()
                .unwrap_or_else(|| "stream ended".into()),
        )
    }

    /// Whether the stream has ended.
    pub fn is_closed(&self) -> bool {
        lock(&self.shared.closed).is_some()
    }
}

fn read_loop(mut reader: impl Read, shared: &Shared, sink: &Sink) {
    let why = loop {
        let line = match read_from_room(&mut reader) {
            Ok(FromRoom::Line(line)) => line,
            // The agent is over, or this connection holds the room no more.
            Ok(FromRoom::Ended(closed) | FromRoom::Closed(closed)) => {
                break if closed.detail.is_empty() {
                    closed.reason.name().to_owned()
                } else {
                    closed.detail
                };
            }
            Ok(FromRoom::Welcome(_)) => break "read: a second welcome".to_owned(),
            Err(error) => break format!("read: {error}"),
        };
        shared.next_line.store(line.number + 1, Ordering::SeqCst);
        // The room sends this side's own lines back in their place.
        if line.side == Side::Hided {
            continue;
        }
        match Message::read(&line.bytes) {
            Some(Message::Request { id, method, params }) => {
                sink(line.number, Incoming::Request { id, method, params });
            }
            Some(Message::Notification { method, params }) => {
                sink(line.number, Incoming::Notification { method, params });
            }
            Some(Message::Response { id, result }) => {
                let Some(id) = id.as_u64() else { continue };
                let result = result.map_err(CallError::Rejected);
                match lock(&shared.pending).remove(&id) {
                    Some(Waiter::Call(sender)) => {
                        let _ = sender.send(result);
                    }
                    Some(Waiter::Tagged(tag)) => {
                        sink(line.number, Incoming::Reply { tag, result });
                    }
                    None => {}
                }
            }
            None => {}
        }
    };
    let next = shared.next_line.load(Ordering::SeqCst);
    *lock(&shared.closed) = Some(why.clone());
    let waiters: Vec<_> = lock(&shared.pending).drain().map(|(_, w)| w).collect();
    for waiter in waiters {
        let closed = Err(CallError::Closed(why.clone()));
        match waiter {
            Waiter::Call(sender) => {
                let _ = sender.send(closed);
            }
            Waiter::Tagged(tag) => sink(
                next,
                Incoming::Reply {
                    tag,
                    result: closed,
                },
            ),
        }
    }
    sink(next, Incoming::Closed { why });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use hide_holder_protocol::CloseReason;
    use hide_holder_protocol::room::{Line, closed, read_to_room, write_from_room};

    /// A stream of what the sender puts in, ending with it.
    pub(crate) struct Pipe(mpsc::Receiver<Vec<u8>>, Vec<u8>);

    impl Pipe {
        pub(crate) fn of(bytes: mpsc::Receiver<Vec<u8>>) -> Self {
            Self(bytes, Vec::new())
        }
    }

    impl Read for Pipe {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.1.is_empty() {
                match self.0.recv() {
                    Ok(bytes) => self.1 = bytes,
                    Err(_) => return Ok(0),
                }
            }
            let n = buf.len().min(self.1.len());
            buf[..n].copy_from_slice(&self.1[..n]);
            self.1.drain(..n);
            Ok(n)
        }
    }

    pub(crate) struct Written(pub(crate) mpsc::Sender<Vec<u8>>);

    impl Write for Written {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.send(buf.to_vec());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The room sends line `number` that `side` wrote.
    pub(crate) fn line(number: u64, side: Side, bytes: &[u8]) -> Vec<u8> {
        let mut frame = Vec::new();
        let bytes = bytes.to_vec();
        write_from_room(
            &mut frame,
            &FromRoom::Line(Line {
                number,
                side,
                bytes,
            }),
        )
        .unwrap();
        frame
    }

    /// The connection of a room whose next line is 41: its first request
    /// takes an id no line before it could have had, answers reach their
    /// caller, the agent's own messages reach the sink with their line's
    /// number, a line of this side's own that the room sends back reaches
    /// nobody, and the agent's end says why.
    #[test]
    fn answers_reach_their_caller_and_agent_requests_reach_the_sink_with_their_line() {
        let (to_us, ours) = mpsc::channel::<Vec<u8>>();
        let (written, sent) = mpsc::channel::<Vec<u8>>();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink_seen = seen.clone();
        let sink: Sink = Arc::new(move |number, incoming| {
            sink_seen
                .lock()
                .unwrap()
                .push(format!("{number} {incoming:?}"));
        });
        let connection = Connection::new(Written(written), 41, 41);
        let thread = connection.follow(Pipe::of(ours), sink).unwrap();
        let caller = {
            let connection = connection.clone();
            std::thread::spawn(move || {
                connection.call("initialize", json!({}), Duration::from_secs(30))
            })
        };
        let mut sent = Pipe::of(sent);
        let ToRoom::Line(asked) = read_to_room(&mut sent).unwrap() else {
            panic!("no request");
        };
        let asked_message: Value = serde_json::from_slice(&asked).unwrap();
        assert_eq!(asked_message["id"], 41);
        assert_eq!(connection.next_line(), 41);
        to_us.send(line(41, Side::Hided, &asked)).unwrap();
        to_us.send(line(42, Side::Program, b"not json")).unwrap();
        let answer = br#"{"jsonrpc":"2.0","id":41,"result":{"ok":true}}"#;
        to_us.send(line(43, Side::Program, answer)).unwrap();
        assert_eq!(caller.join().unwrap(), Ok(json!({"ok": true})));
        let ask = br#"{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{}}"#;
        to_us.send(line(44, Side::Program, ask)).unwrap();
        let mut ended = Vec::new();
        let why = closed(CloseReason::ProgramExited, "no more tokens");
        write_from_room(&mut ended, &FromRoom::Ended(why)).unwrap();
        to_us.send(ended).unwrap();
        thread.join().unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert!(
            seen[0].starts_with("44 ") && seen[0].contains("session/request_permission"),
            "{seen:?}"
        );
        assert_eq!(seen[1], "45 Closed { why: \"no more tokens\" }");
        assert_eq!(
            connection.call("x", json!({}), Duration::from_secs(1)),
            Err(CallError::Closed("no more tokens".into()))
        );
    }

    /// A connection that took the room over hears the answers to the calls
    /// the earlier one sent.
    #[test]
    fn an_answer_to_a_call_of_the_connection_before_finds_its_place() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink_seen = seen.clone();
        let sink: Sink = Arc::new(move |_, incoming| {
            if let Incoming::Reply { tag, result } = incoming {
                sink_seen.lock().unwrap().push((tag, result));
            }
        });
        let connection = Connection::new(std::io::sink(), 9, 9);
        connection.reply_to(1_900_000_000_000, 3).unwrap();
        let steer = connection.answer_to(4).unwrap();
        let mut lines = line(
            9,
            Side::Program,
            br#"{"jsonrpc":"2.0","id":4,"result":{"outcome":"injected"}}"#,
        );
        lines.extend(line(
            10,
            Side::Program,
            br#"{"jsonrpc":"2.0","id":1900000000000,"result":{"stopReason":"end_turn"}}"#,
        ));
        let thread = connection
            .follow(std::io::Cursor::new(lines), sink)
            .unwrap();
        assert_eq!(
            connection.wait(&steer, Duration::from_secs(30)),
            Ok(json!({"outcome": "injected"}))
        );
        thread.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [(3, Ok(json!({"stopReason": "end_turn"})))]
        );
    }
}
