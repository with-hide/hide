//! A Hide Bot's agent at work in a room of its own (docs/adr/0073), held as
//! hided holds one, through `hide-desk`: `bot_start` starts one and gives it
//! a prompt, `bot_over` in the next node takes the room over and reads what
//! was said in it since the prompt, `bot_reply` waits for the turn's end and
//! `bot_end` ends the room.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Instant;

use hide_desk::adapter::Launch;
use hide_desk::host::{Host, House, Joined};
use hide_desk::rpc::{Incoming, Message, Sink};
use hide_desk::session;
use hide_holder_protocol::room::Side;
use hide_kit::panes::rooms::Rooms;
use hide_node::terminal::holder::Holders;
use serde_json::{Value, json};

use crate::{Options, text, wait_limit};

/// The prompt's id and its reply's tag, which every node knows.
const PROMPT: u64 = 1_900;

pub struct Bots {
    rooms: Arc<Rooms>,
    held: Mutex<Option<Held>>,
}

struct Held {
    host: Host,
    heard: mpsc::Receiver<Incoming>,
    /// The reply as far as it was heard since the prompt.
    said: String,
    /// How many prompts the room holds.
    prompts: usize,
}

impl Bots {
    pub fn open(options: &Options) -> Result<Self, String> {
        let sink = |event| eprintln!("{event}");
        Ok(Self {
            rooms: Rooms::open(&options.home, &options.state, sink)?.into(),
            held: Mutex::new(None),
        })
    }

    pub fn answer(&self, op: &str, request: &Value) -> Result<Value, String> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if op == "bot_start" {
            let bot = held.insert(self.start(request)?);
            return self.told(bot);
        }
        if op == "bot_over" {
            let bot = held.insert(self.over()?);
            return self.told(bot);
        }
        let bot = held.as_mut().ok_or("this node holds no bot")?;
        match op {
            "bot_reply" => {
                let deadline = Instant::now() + wait_limit(request);
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    let heard = bot.heard.recv_timeout(left);
                    match heard.map_err(|_| format!("the turn never ended: {:?}", bot.said))? {
                        Incoming::Notification { params, .. } => bot.said.push_str(&said(&params)),
                        Incoming::Reply { result, .. } => {
                            result.map_err(|error| format!("the turn failed: {error}"))?;
                            return self.told(bot);
                        }
                        other => return Err(format!("the bot sent {other:?}")),
                    }
                }
            }
            "bot_end" => {
                let bot = held.take().ok_or("this node holds no bot")?;
                bot.host.end()?;
                Ok(json!({"rooms": self.rooms.find()?.len()}))
            }
            _ => Err(format!("unknown op {op}")),
        }
    }

    fn start(&self, request: &Value) -> Result<Held, String> {
        let program = request["program"]
            .as_array()
            .ok_or("`program` is required")?;
        let mut words = program.iter().filter_map(Value::as_str);
        let cwd = PathBuf::from(text(request, "cwd")?);
        let launch = Launch {
            program: words.next().ok_or("`program` is empty")?.into(),
            args: words.map(Into::into).collect(),
            env: Vec::new(),
            cwd: cwd.clone(),
        };
        let house = House {
            rooms: Arc::clone(&self.rooms),
            holder: Holders::local_source()?,
        };
        let (sink, heard) = sink();
        let host = Host::start(&house, &launch, "the lane's bot".to_owned(), sink)?;
        let connection = Arc::clone(host.connection());
        let opened = session::open(&connection, &cwd, None);
        let opened = opened.map_err(|error| format!("no session: {error:?}"))?;
        session::prompt(&connection, &opened.session_id, "work", PROMPT, PROMPT)
            .map_err(|error| format!("the prompt was not sent: {error}"))?;
        Ok(Held {
            host,
            heard,
            said: String::new(),
            prompts: 1,
        })
    }

    fn over(&self) -> Result<Held, String> {
        let found = self.rooms.find()?;
        let [room] = found.as_slice() else {
            return Err(format!("{} rooms were found and not one", found.len()));
        };
        if !room.lives {
            return Err(format!("the bot's room ended: {:?}", room.record.end));
        }
        let joined = Joined::join(&self.rooms, room.record.clone())
            .map_err(|error| format!("not taken over: {error}"))?;
        let (mut reply, mut prompts, mut next) = (String::new(), 0, joined.welcome.from);
        let mut host = Host::take_over(Arc::clone(&self.rooms), joined);
        while let Some(old) = host.old()? {
            if old.number < next {
                return Err(format!("line {} came after line {next}", old.number));
            }
            next = old.number + 1;
            match (old.side, old.message) {
                (Side::Hided, Message::Request { method, .. }) if method == session::PROMPT => {
                    prompts += 1;
                }
                (Side::Program, Message::Notification { params, .. }) => {
                    reply.push_str(&said(&params));
                }
                _ => {}
            }
        }
        let connection = Arc::clone(host.connection());
        connection
            .reply_to(PROMPT, PROMPT)
            .map_err(|error| format!("the turn's end cannot be waited for: {error}"))?;
        let (sink, heard) = sink();
        host.follow(sink)
            .map_err(|error| format!("the bot cannot be heard: {error}"))?;
        Ok(Held {
            host,
            heard,
            said: reply,
            prompts,
        })
    }

    /// The bot's processes and what it said.
    fn told(&self, bot: &Held) -> Result<Value, String> {
        let found = self.rooms.find()?;
        let room = found.iter().find(|one| one.record.room == bot.host.room());
        let record = &room.ok_or("the bot's room has no record")?.record;
        Ok(json!({
            "holder": record.holder,
            "program": record.program,
            "said": bot.said,
            "prompts": bot.prompts,
        }))
    }
}

fn sink() -> (Sink, mpsc::Receiver<Incoming>) {
    let (sender, heard) = mpsc::channel();
    let sink: Sink = Arc::new(move |_, incoming| {
        let _ = sender.send(incoming);
    });
    (sink, heard)
}

/// The words of an update that carries some.
fn said(params: &Value) -> String {
    let words = &params["update"]["content"]["text"];
    words.as_str().unwrap_or_default().to_owned()
}
