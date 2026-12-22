//! What a screen does in a terminal goes on while the core is busy: its
//! wheel, pointer and keys reach the pane's node and the pane's output
//! reaches the screen with nothing of the core answering.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hide_node::terminal::OutputSink as _;
use hide_node_link::terminal::{
    GridSize, KeyTarget, ScreenInput, TerminalControl, TerminalNode, TerminalRoutes as _,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::http::header::ORIGIN;

/// A hang guard: everything here arrives at once when nothing waits for the
/// core.
const WITHIN: Duration = Duration::from_secs(10);
const PANE: &str = "remote:mini:pane:w1:p1";

/// What a screen's events became at the pane's node, in order.
#[derive(Debug, PartialEq)]
enum Reached {
    Wheel(i32),
    Pointer,
    Keys(Vec<u8>),
}

struct Node(UnboundedSender<Reached>);

impl TerminalNode for Node {
    fn control(&self, control: TerminalControl) {
        let reached = match control {
            TerminalControl::Scroll { lines, .. } => Reached::Wheel(lines),
            TerminalControl::Mouse { .. } => Reached::Pointer,
            _ => return,
        };
        let _ = self.0.send(reached);
    }
    fn type_into(&self, _: KeyTarget, input: ScreenInput, _: u64) {
        if let ScreenInput::Keys(bytes) = input {
            let _ = self.0.send(Reached::Keys(bytes));
        }
    }
    fn view(&self, _: &str, _: GridSize, _: bool) {}
    fn redraw(&self, _: &str) {}
}

async fn next(reached: &mut UnboundedReceiver<Reached>, waited: &str) -> Reached {
    tokio::time::timeout(WITHIN, reached.recv())
        .await
        .unwrap_or_else(|_| panic!("{waited} waited for the core"))
        .unwrap()
}

/// The core's owner thread is held for the whole of the exchange, with a
/// change the window has to read from it, as when agents work: the wheel, a
/// click and a key still reach the pane's node, in the order they were sent,
/// and what the pane prints still reaches the window.
#[tokio::test(flavor = "multi_thread")]
async fn a_wheel_reaches_its_pane_and_output_goes_on_while_the_core_is_busy() {
    let directory = tempfile::tempdir().unwrap();
    let running = crate::start_daemon(crate::env::env_at(directory.path()))
        .await
        .expect("start daemon");
    let core = Arc::clone(&running.core);
    let (reaches, mut reached) = unbounded_channel();
    core.terminals
        .install_device("mini", Arc::new(Node(reaches)));
    let mut request = format!("ws://127.0.0.1:{}/ws", running.port)
        .into_client_request()
        .unwrap();
    let origin = format!("http://127.0.0.1:{}", running.port);
    request
        .headers_mut()
        .insert(ORIGIN, origin.parse().unwrap());
    let (mut screen, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let hello =
        json!({"token": running.token, "schema_version": 2, "client_kind": "web"}).to_string();
    screen.send(Message::Text(hello.into())).await.unwrap();
    // The window's loop runs once its first snapshot came.
    wait_for(&mut screen, |frame| frame["type"] == "snapshot").await;

    let busy = {
        let core = Arc::clone(&core);
        tokio::task::spawn_blocking(move || core.hold_owner())
            .await
            .unwrap()
    };
    // The window's read of the change is under way before the wheel turns: a
    // pane's output comes through on the same loop.
    core.outputs.output(PANE, b"before", true);
    wait_for(&mut screen, |frame| draws(frame, b"before")).await;

    let events = [
        json!({"kind": "terminal_scroll", "payload": {"pane_id": PANE, "direction": "up", "lines": 3}}),
        json!({"kind": "terminal_mouse", "payload": {"pane_id": PANE, "action": "press", "button": "left", "column": 1, "row": 1}}),
        json!({"kind": "key", "payload": {"pane_id": PANE, "bytes_base64": "eA=="}}),
        json!({"kind": "terminal_scroll", "payload": {"pane_id": PANE, "direction": "down", "lines": 2}}),
    ];
    for mut event in events {
        event["schema_version"] = json!(2);
        screen
            .send(Message::Text(event.to_string().into()))
            .await
            .unwrap();
    }
    assert_eq!(next(&mut reached, "the wheel").await, Reached::Wheel(3));
    assert_eq!(next(&mut reached, "the click").await, Reached::Pointer);
    assert_eq!(
        next(&mut reached, "the key").await,
        Reached::Keys(b"x".to_vec())
    );
    assert_eq!(
        next(&mut reached, "the wheel back").await,
        Reached::Wheel(-2)
    );
    core.outputs.output(PANE, b"after", false);
    wait_for(&mut screen, |frame| draws(frame, b"after")).await;

    drop(busy);
    // The change the window was told of comes once the core answers.
    wait_for(&mut screen, |frame| frame["type"] == "delta").await;
    running.stop();
}

/// Whether `frame` carries `bytes` for the pane.
fn draws(frame: &Value, bytes: &[u8]) -> bool {
    let data = hide_node_link::terminal::encode_base64(bytes);
    frame["type"] == "terminal" && frame.to_string().contains(&data)
}

async fn wait_for<S>(screen: &mut S, wanted: impl Fn(&Value) -> bool)
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    tokio::time::timeout(WITHIN, async {
        loop {
            let Message::Text(text) = screen.next().await.unwrap().unwrap() else {
                continue;
            };
            if wanted(&serde_json::from_str(&text).unwrap()) {
                return;
            }
        }
    })
    .await
    .expect("a frame the window waits for");
}
