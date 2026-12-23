use std::sync::mpsc::{Receiver, channel};

use hide_host::serve::Terminals;
use hide_node_link::terminal::GridSize;

use super::super::tests::{FakeAttacher, Opened, WAIT};
use super::*;

const SIZE: GridSize = GridSize { rows: 24, cols: 80 };

fn up(line: &[u8]) -> TerminalUp {
    serde_json::from_slice::<TerminalLine<TerminalUp>>(line)
        .unwrap()
        .terminal
}

fn down(control: TerminalControl) -> Vec<u8> {
    line_of(TerminalDown::Control { control }).unwrap()
}

fn key_line(pane: &str, bytes: &[u8]) -> Vec<u8> {
    line_of(TerminalDown::Key {
        target: KeyTarget::Pane(pane.to_owned()),
        data: encode_base64(bytes),
        typed_at_unix_ms: 1,
        paste: false,
    })
    .unwrap()
}

#[test]
fn reports_go_up_first_and_panes_take_turns() {
    let uplink = Uplink::default();
    for index in 0..50 {
        uplink.push_output("w1:p1", format!("flood {index}").as_bytes(), false);
    }
    uplink.push_output("w1:p2", b"quiet", false);
    uplink.push_report(TerminalReport::FrameShown {
        pane: "w1:p2".into(),
        at_unix_ms: 1,
    });
    let (first, _) = uplink.next().unwrap();
    assert!(matches!(up(&first.unwrap()), TerminalUp::Report { .. }));
    let mut panes = Vec::new();
    for _ in 0..3 {
        let (line, _) = uplink.next().unwrap();
        let TerminalUp::Output(output) = up(&line.unwrap()) else {
            panic!("output");
        };
        panes.push(output.pane);
    }
    assert_eq!(panes, ["w1:p1", "w1:p2", "w1:p1"]);
}

/// A link that stopped taking lines past the device's unsent reports
/// loses no pane's state: a later report takes the place of the waiting one
/// about its pane, so the core still hears each pane's last word.
#[test]
fn a_device_past_its_unsent_reports_keeps_each_panes_last_state() {
    let uplink = Arc::new(Uplink::default());
    let reports = UplinkReports(Arc::clone(&uplink));
    for at in 0..2 * MAX_UNSENT_REPORT_LINES as u64 {
        reports.report(TerminalReport::Input {
            pane: "w1:p1".into(),
            at_unix_ms: at,
            submitted: false,
            focus: false,
        });
    }
    let state = PaneTerminalState {
        state: "controlling".into(),
        generation: 3,
        attempt: 1,
        message: None,
        exit_category: None,
        retry_decision: "none".into(),
        last_attempt_at_unix_ms: None,
    };
    reports.report(TerminalReport::State {
        pane: "w1:p2".into(),
        state: state.clone(),
    });
    let mut last_key = None;
    let mut states = Vec::new();
    while let (Some(line), _) = uplink.next().unwrap() {
        match up(&line) {
            TerminalUp::Report {
                report: TerminalReport::Input { at_unix_ms, .. },
            } => last_key = Some(at_unix_ms),
            TerminalUp::Report {
                report: TerminalReport::State { pane, state },
            } => states.push((pane, state)),
            _ => {}
        }
        if lock(&uplink.state).reports.is_empty() {
            break;
        }
    }
    assert_eq!(states, [("w1:p2".to_owned(), state)]);
    assert_eq!(last_key, Some(2 * MAX_UNSENT_REPORT_LINES as u64 - 1));
}

/// B4: while the core has no screen of its own drawing a node's panes, the
/// node's pane output never goes up the link; once one does, each pane that
/// had output is drawn again whole, and nothing of what was withheld follows.
#[test]
fn a_withheld_panes_output_stays_off_the_link_until_the_core_draws_it_whole() {
    let uplink = Uplink::default();
    uplink.withhold(true);
    uplink.push_output("w1:p1", b"typed on this machine", false);
    uplink.push_output("w1:p1", b"\x1bcwhole while withheld", true);
    uplink.withhold(false);
    let (line, redraws) = uplink.next().unwrap();
    assert!(line.is_none(), "withheld output went up the link");
    assert_eq!(redraws, ["w1:p1"]);
    // Only the full frame the redraw brings goes up, never the withheld tail.
    uplink.push_output("w1:p1", b"late", false);
    uplink.push_output("w1:p1", b"\x1bcredrawn", true);
    let (line, _) = uplink.next().unwrap();
    let TerminalUp::Output(output) = up(&line.unwrap()) else {
        panic!("output");
    };
    assert!(output.full);
    assert_eq!(decode_base64(&output.data).unwrap(), b"\x1bcredrawn");
}

#[test]
fn a_pane_past_its_unsent_output_loses_it_and_is_drawn_again_from_a_full_frame() {
    let uplink = Uplink::default();
    uplink.push_output("w1:p2", b"neighbour", false);
    let chunk = vec![b'x'; 64 * 1024];
    for _ in 0..20 {
        uplink.push_output("w1:p1", &chunk, false);
    }
    // The flooding pane's queue is gone and it is asked to draw again; its
    // neighbour's output is untouched.
    let (line, redraws) = uplink.next().unwrap();
    assert_eq!(redraws, ["w1:p1"]);
    let TerminalUp::Output(output) = up(&line.unwrap()) else {
        panic!("output");
    };
    assert_eq!(output.pane, "w1:p2");
    // Until the full frame, nothing of the dropped pane goes up.
    uplink.push_output("w1:p1", b"tail", false);
    uplink.push_output("w1:p1", b"\x1bcwhole", true);
    let (line, redraws) = uplink.next().unwrap();
    assert!(redraws.is_empty());
    let TerminalUp::Output(output) = up(&line.unwrap()) else {
        panic!("output");
    };
    assert!(output.full);
    assert_eq!(decode_base64(&output.data).unwrap(), b"\x1bcwhole");
    let state = lock(&uplink.state);
    assert!(
        state
            .panes
            .values()
            .all(|pane| pane.bytes <= MAX_UNSENT_OUTPUT_BYTES)
    );
}

/// A device's diagnostic reaches this machine's log with its plain fields
/// only, cut to size, and the device it came from.
#[test]
fn a_devices_diagnostic_keeps_its_plain_fields_cut_to_size() {
    let mut record = serde_json::Map::new();
    record.insert("kind".into(), json!("terminal.output_overflow"));
    record.insert("bytes".into(), json!(42));
    record.insert("message".into(), json!("m".repeat(10_000)));
    record.insert("nested".into(), json!({"a": [1, 2, 3]}));
    record.insert("n".repeat(100), json!(1));
    record.insert("device".into(), json!("someone-else"));
    for index in 0..100 {
        record.insert(format!("field{index:03}"), json!(index));
    }
    let kept = device_record("mini", serde_json::Value::Object(record));
    let kept = kept.as_object().unwrap();
    assert_eq!(kept["kind"], "terminal.output_overflow");
    assert_eq!(kept["bytes"], 42);
    assert_eq!(kept["device"], "mini");
    assert_eq!(kept["message"].as_str().unwrap().len(), DEVICE_RECORD_TEXT);
    assert!(!kept.contains_key("nested"));
    assert!(kept.len() <= DEVICE_RECORD_FIELDS + 4);
    assert!(kept["fields_left_out"].as_u64().unwrap() > 0);
    assert_eq!(
        device_record("mini", json!("not a record")),
        json!({"fields_left_out": 1, "device": "mini"})
    );
}

/// A device node whose service runs over the fake attacher, as
/// [`NodeTerminals::start_holders`] starts it over the node's holders.
fn node() -> (NodeTerminals, Receiver<Opened>) {
    let (opened_tx, opened) = channel();
    let attacher = FakeAttacher {
        opened: Mutex::new(opened_tx),
        refuse: Mutex::new(None),
        holds_release: Default::default(),
    };
    let node = NodeTerminals::new(hide_host::kit::Installation::default());
    node.start_service(Box::new(attacher)).unwrap();
    (node, opened)
}

fn attach(node: &NodeTerminals, opened: &Receiver<Opened>, pane: &str) -> Opened {
    node.line(
        down(TerminalControl::Attach {
            pane: pane.into(),
            size: Some(SIZE),
            manual: false,
        })
        .trim_ascii_end(),
    );
    opened.recv_timeout(WAIT).expect("the pane attached")
}

/// What a resident node's tap was handed, in order.
#[derive(Default)]
struct TapSeen(Mutex<Vec<(String, Vec<u8>)>>);

impl OutputSink for TapSeen {
    fn key_refused(
        &self,
        _pane: &str,
        _kind: &'static str,
        _senders: crate::terminal::KeySenders,
    ) -> bool {
        true
    }

    fn output(&self, pane: &str, bytes: &[u8], _full: bool) {
        lock(&self.0).push((pane.to_owned(), bytes.to_vec()));
    }
    fn forget(&self, _pane: &str) {}
    fn clipboard(&self, _pane: &str, _text: &[u8]) {}
}

impl TapSeen {
    fn saw(&self, pane: &str, bytes: &[u8]) -> bool {
        lock(&self.0)
            .iter()
            .any(|(seen, data)| seen == pane && data.ends_with(bytes))
    }
}

/// PRD device-connect-iroh D-77 (5): a guest's node keeps a session on
/// every pane for the host's tap, so its core's attach and release only say
/// whether the pane goes up the link.
#[test]
fn a_resident_nodes_pane_goes_up_only_while_its_core_has_it_attached() {
    let (opened_tx, opened) = channel();
    let tap = Arc::new(TapSeen::default());
    let node = NodeTerminals::resident(
        Arc::clone(&tap) as Arc<dyn OutputSink>,
        ResidentFolders {
            state_dir: std::path::PathBuf::new(),
            holders_home: std::path::PathBuf::new(),
        },
        hide_host::kit::Installation::default(),
    );
    node.start_service(Box::new(FakeAttacher {
        opened: Mutex::new(opened_tx),
        refuse: Mutex::new(None),
        holds_release: Default::default(),
    }))
    .unwrap();
    // The node's own session, as its tap takes one on a pane that runs. A
    // pane's holder attaches at its own size; this attacher has none, so
    // the size is given here.
    TerminalNode::control(
        &node,
        TerminalControl::Attach {
            pane: "w1:p1".into(),
            size: Some(SIZE),
            manual: false,
        },
    );
    let pane = opened.recv_timeout(WAIT).expect("the node attached");
    pane.frame(SIZE, true, b"\x1bcfor the host");
    wait_for(|| tap.saw("w1:p1", b"for the host"));
    assert!(
        lock(&node.uplink.state).panes.is_empty(),
        "a pane the core never attached went up the link"
    );

    // No link took a line yet, so nothing the node reported waits for one:
    // a node that runs on with its guest away keeps nothing for a core
    // that is not there, and its diagnostics go to its host's log.
    {
        let state = lock(&node.uplink.state);
        assert!(state.stopped && state.reports.is_empty() && state.diagnostics.is_empty());
    }

    // The guest's core links and attaches it: the pane is drawn whole for
    // it too.
    node.relink();
    node.line(
        down(TerminalControl::Attach {
            pane: "w1:p1".into(),
            size: Some(SIZE),
            manual: false,
        })
        .trim_ascii_end(),
    );
    pane.frame(SIZE, true, b"\x1bcfor both");
    let went_up = loop {
        if let TerminalUp::Output(output) = up(&node.next_up().unwrap()) {
            break output;
        }
    };
    assert_eq!(went_up.pane, "w1:p1");
    assert!(went_up.full);
    assert!(tap.saw("w1:p1", b"for both"));

    // The core releases it: nothing more goes up, and the session stays,
    // so the host's screen still draws the pane and types into it.
    node.line(
        down(TerminalControl::Release {
            pane: "w1:p1".into(),
            message: String::new(),
        })
        .trim_ascii_end(),
    );
    pane.frame(SIZE, false, b"after the release");
    wait_for(|| tap.saw("w1:p1", b"after the release"));
    assert!(lock(&node.uplink.state).panes.is_empty());
    TerminalNode::type_into(
        &node,
        KeyTarget::Pane("w1:p1".into()),
        ScreenInput::Keys(b"typed".to_vec()),
        1,
    );
    assert_eq!(pane.next_input(), b"typed");
}

/// A resident node's screen sink that records each key refusal it is
/// offered and keeps them from the core.
#[derive(Default)]
struct RefusalsSeen(Mutex<Vec<(String, &'static str)>>);

impl OutputSink for RefusalsSeen {
    fn output(&self, _pane: &str, _bytes: &[u8], _full: bool) {}
    fn forget(&self, _pane: &str) {}
    fn clipboard(&self, _pane: &str, _text: &[u8]) {}
    fn key_refused(
        &self,
        pane: &str,
        kind: &'static str,
        _senders: crate::terminal::KeySenders,
    ) -> bool {
        lock(&self.0).push((pane.to_owned(), kind));
        false
    }
}

/// A key a pane's hold refuses (here: the pane released before it
/// attached) reaches the node's own screen sink with no core linked (the
/// guest away), so the host that typed it hears it; the sink kept it from
/// the core, so nothing waits to go up. No time decides who is told.
#[test]
fn a_key_refusal_reaches_a_resident_nodes_screen_with_no_core_linked() {
    let (opened_tx, _opened) = channel();
    let seen = Arc::new(RefusalsSeen::default());
    let node = NodeTerminals::resident(
        Arc::clone(&seen) as Arc<dyn OutputSink>,
        ResidentFolders {
            state_dir: std::path::PathBuf::new(),
            holders_home: std::path::PathBuf::new(),
        },
        hide_host::kit::Installation::default(),
    );
    node.start_service(Box::new(FakeAttacher {
        opened: Mutex::new(opened_tx),
        refuse: Mutex::new(None),
        holds_release: Default::default(),
    }))
    .unwrap();
    // Asked to attach with no size and none from this attacher, the pane
    // waits for one, holding the host's key.
    TerminalNode::control(
        &node,
        TerminalControl::Attach {
            pane: "w1:p1".into(),
            size: None,
            manual: false,
        },
    );
    TerminalNode::type_into(
        &node,
        KeyTarget::Pane("w1:p1".into()),
        ScreenInput::Keys(b"ls\r".to_vec()),
        1,
    );
    TerminalNode::control(
        &node,
        TerminalControl::Release {
            pane: "w1:p1".into(),
            message: "hidden".into(),
        },
    );
    wait_for(|| {
        lock(&seen.0)
            .iter()
            .any(|(pane, kind)| pane == "w1:p1" && *kind == "terminal.input_discarded")
    });
    assert!(lock(&node.uplink.state).reports.is_empty());
}

/// PRD device-connect-iroh B10, D-74: a screen on the host's tap sizes a
/// guest's pane itself, so the program draws at the host's grid and its
/// frames reach the host; sizing only the view left the program at the
/// guest's grid and every frame refused as the wrong size.
#[test]
fn a_host_screens_size_resizes_a_guests_pane_so_its_frames_reach_the_host() {
    let (opened_tx, opened) = channel();
    let tap = Arc::new(TapSeen::default());
    let node = NodeTerminals::resident(
        Arc::clone(&tap) as Arc<dyn OutputSink>,
        ResidentFolders {
            state_dir: std::path::PathBuf::new(),
            holders_home: std::path::PathBuf::new(),
        },
        hide_host::kit::Installation::default(),
    );
    node.start_service(Box::new(FakeAttacher {
        opened: Mutex::new(opened_tx),
        refuse: Mutex::new(None),
        holds_release: Default::default(),
    }))
    .unwrap();
    TerminalNode::control(
        &node,
        TerminalControl::Attach {
            pane: "w1:p1".into(),
            size: Some(SIZE),
            manual: false,
        },
    );
    let pane = opened.recv_timeout(WAIT).expect("the node attached");
    pane.frame(SIZE, true, b"\x1bcat the guest's grid");
    wait_for(|| tap.saw("w1:p1", b"at the guest's grid"));

    let host = GridSize {
        rows: 40,
        cols: 120,
    };
    node.size_from_tap("w1:p1", host);
    // The program is told the host's grid: the lines before it (the
    // attach's own size) say the guest's.
    loop {
        let line = pane.next_line();
        if line["type"] == "terminal.resize" && line["rows"] == 40 && line["cols"] == 120 {
            break;
        }
    }
    pane.frame(host, true, b"\x1bcat the host's grid");
    wait_for(|| tap.saw("w1:p1", b"at the host's grid"));
}

/// D-18, B18: one pane flooding its output holds neither another pane's
/// keys nor its frames.
#[test]
fn a_flooding_pane_holds_back_neither_another_panes_keys_nor_its_frames() {
    let (node, opened) = node();
    let flooding = attach(&node, &opened, "w1:p1");
    let quiet = attach(&node, &opened, "w1:p2");
    flooding.frame(SIZE, true, b"start");
    quiet.frame(SIZE, true, b"start");
    // Nobody reads the link: the flooding pane's output piles up past its
    // cap while the other pane's keys still reach its writer.
    for _ in 0..40 {
        flooding.frame(SIZE, false, &[b'y'; 48 * 1024]);
    }
    // The frames reach the link's queue on the pane's own reader thread; a
    // read begun before they pass the cap makes room for the rest of the
    // flood, and the echo's place among it is the scheduler's.
    wait_for(|| {
        lock(&node.uplink.state)
            .panes
            .get("w1:p1")
            .is_some_and(|pane| pane.dropping)
    });
    node.line(key_line("w1:p2", b"typed").trim_ascii_end());
    assert_eq!(quiet.next_input(), b"typed");
    quiet.frame(SIZE, false, b"echo");
    // The flood past the cap was dropped, so the quiet pane's echo goes up
    // once the reader comes back with nothing of the flood ahead of it.
    let mut seen = Vec::new();
    let deadline = std::time::Instant::now() + WAIT;
    while std::time::Instant::now() < deadline {
        let line = node.next_up().unwrap();
        if let TerminalUp::Output(output) = up(&line) {
            let echo =
                output.pane == "w1:p2" && decode_base64(&output.data).unwrap().ends_with(b"echo");
            seen.push(output.pane);
            if echo {
                break;
            }
        }
    }
    let flood_lines_before_echo = seen.iter().filter(|pane| *pane == "w1:p1").count();
    assert!(
        seen.last().is_some_and(|pane| pane == "w1:p2"),
        "the quiet pane's echo went up: {seen:?}"
    );
    assert_eq!(
        flood_lines_before_echo, 0,
        "the echo waited behind {flood_lines_before_echo} flood lines"
    );
    node.stop();
    assert!(node.next_up().is_none());
}

/// A link that takes lines when the test lets it.
#[derive(Default)]
struct GatedLink {
    open: Mutex<bool>,
    opened: Condvar,
    written: Mutex<Vec<Vec<u8>>>,
    /// Told each time the link takes a line.
    wrote: Condvar,
    fail: Mutex<Option<LineRefused>>,
    /// Lines answered busy before the link takes one.
    busy: Mutex<usize>,
    /// Why the writer ended the link, once it has.
    ended: Mutex<Option<String>>,
}

impl GatedLink {
    fn release(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }

    fn lines(&self) -> Vec<TerminalDown> {
        let written = self.written.lock().unwrap().clone();
        written.iter().map(|line| parse_down(line)).collect()
    }

    /// Sleeps until the lines the link took answer `done`, and returns them.
    /// The writer takes `written` for every line, so the wait holds it only
    /// to copy the lines it has not read and parses each once outside it: a
    /// poll that parsed every line under it again and again kept a Linux
    /// writer from it past the wait (with-hide/hide-private#164). `done`
    /// runs for every line taken, so it reads the last line, not them all.
    fn wait_for_lines(&self, mut done: impl FnMut(&[TerminalDown]) -> bool) -> Vec<TerminalDown> {
        let deadline = std::time::Instant::now() + WAIT;
        let mut lines = Vec::new();
        let mut written = self.written.lock().unwrap();
        loop {
            let fresh = written[lines.len()..].to_vec();
            drop(written);
            lines.extend(fresh.iter().map(|line| parse_down(line)));
            if done(&lines) {
                return lines;
            }
            written = self.written.lock().unwrap();
            while written.len() == lines.len() {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                assert!(!left.is_zero(), "timed out waiting for the link's lines");
                written = self.wrote.wait_timeout(written, left).unwrap().0;
            }
        }
    }
}

/// Whether the last line the link took is `pane`'s key line of `bytes`.
fn ends_with_key(lines: &[TerminalDown], pane: &str, bytes: &[u8]) -> bool {
    matches!(
        lines.last(),
        Some(TerminalDown::Key { target: KeyTarget::Pane(owner), data, .. })
            if owner == pane && decode_base64(data).unwrap() == bytes
    )
}

fn parse_down(line: &[u8]) -> TerminalDown {
    serde_json::from_slice::<TerminalLine<TerminalDown>>(line)
        .unwrap()
        .terminal
}

impl LineLink for GatedLink {
    fn send_line(&self, line: &[u8]) -> Result<(), LineRefused> {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
        if let Some(refused) = self.fail.lock().unwrap().clone() {
            return Err(refused);
        }
        let mut busy = self.busy.lock().unwrap();
        if *busy > 0 {
            *busy -= 1;
            return Err(LineRefused::Busy);
        }
        self.written.lock().unwrap().push(line.to_vec());
        self.wrote.notify_all();
        Ok(())
    }

    fn end(&self, reason: &str) {
        *self.ended.lock().unwrap() = Some(reason.to_owned());
    }
}

/// A device, pane, the bytes, and whether they draw the whole screen.
type HeardOutput = (String, String, Vec<u8>, bool);

#[derive(Default)]
struct Heard {
    output: Mutex<Vec<HeardOutput>>,
    copied: Mutex<Vec<(String, String, Vec<u8>)>>,
    reports: Mutex<Vec<(String, TerminalReport)>>,
}

impl DeviceSink for Heard {
    fn output(&self, device: &str, pane: &str, bytes: &[u8], full: bool) {
        self.output
            .lock()
            .unwrap()
            .push((device.into(), pane.into(), bytes.to_vec(), full));
    }

    fn clipboard(&self, device: &str, pane: &str, text: &[u8]) {
        self.copied
            .lock()
            .unwrap()
            .push((device.into(), pane.into(), text.to_vec()));
    }

    fn report(&self, device: &str, report: TerminalReport) {
        self.reports.lock().unwrap().push((device.into(), report));
    }

    fn keys_refused(&self, device: &str, refusal: KeyRefusal) {
        let pane = refusal.pane().to_owned();
        self.reports
            .lock()
            .unwrap()
            .extend(refusal.reports(pane).map(|report| (device.into(), report)));
    }
}

/// A screen's keys for `pane`, as [`TerminalNode::type_into`] takes them.
fn type_keys(node: &DeviceTerminals, pane: String, bytes: Vec<u8>, at: u64) {
    node.type_into(KeyTarget::Pane(pane), ScreenInput::Keys(bytes), at);
}

fn proxy() -> (DeviceTerminals, Arc<GatedLink>, Arc<Heard>) {
    let link = Arc::new(GatedLink::default());
    let heard = Arc::new(Heard::default());
    let proxy = DeviceTerminals::start(
        "mini",
        Arc::clone(&link) as Arc<dyn LineLink>,
        Arc::clone(&heard) as Arc<dyn DeviceSink>,
    )
    .unwrap();
    (proxy, link, heard)
}

fn wait_for(mut done: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + WAIT;
    while !done() {
        assert!(std::time::Instant::now() < deadline, "timed out");
        std::thread::yield_now();
    }
}

fn controlling() -> PaneTerminalState {
    PaneTerminalState {
        state: "controlling".into(),
        generation: 4,
        attempt: 1,
        message: None,
        exit_category: None,
        retry_decision: "none".into(),
        last_attempt_at_unix_ms: None,
    }
}

#[test]
fn a_pane_past_its_unsent_keys_reads_ended_while_other_panes_keys_go_on() {
    let (proxy, link, heard) = proxy();
    let inbound = proxy.inbound();
    proxy.control(TerminalControl::Attach {
        pane: "w1:p1".into(),
        size: Some(SIZE),
        manual: false,
    });
    inbound(
        &line_of(TerminalUp::Report {
            report: TerminalReport::State {
                pane: "w1:p1".into(),
                state: controlling(),
            },
        })
        .unwrap(),
    );
    // The link takes nothing: 256 KiB of one pane's keys fill its flow.
    let chunk = vec![b'k'; 16 * 1024];
    let mut taken = 0;
    while heard
        .reports
        .lock()
        .unwrap()
        .iter()
        .all(|(_, report)| !matches!(report, TerminalReport::Error { .. }))
    {
        type_keys(&proxy, "w1:p1".into(), chunk.clone(), 1);
        taken += 1;
        assert!(taken < 64, "the cap was never reached");
    }
    let reports = heard.reports.lock().unwrap().clone();
    let ended = reports
        .iter()
        .rev()
        .find_map(|(_, report)| match report {
            TerminalReport::State { pane, state } if pane == "w1:p1" => Some(state.clone()),
            _ => None,
        })
        .expect("the pane reads ended");
    assert_eq!(ended.state, "ended");
    assert_eq!(ended.generation, 4);
    // Refused once; later keys add nothing and send nothing.
    type_keys(&proxy, "w1:p1".into(), b"late".to_vec(), 1);
    assert_eq!(heard.reports.lock().unwrap().len(), reports.len());
    // The device's own word on the pane waits until it is attached again.
    inbound(
        &line_of(TerminalUp::Report {
            report: TerminalReport::State {
                pane: "w1:p1".into(),
                state: controlling(),
            },
        })
        .unwrap(),
    );
    assert_eq!(heard.reports.lock().unwrap().len(), reports.len());
    // Another pane's keys still go.
    type_keys(&proxy, "w1:p2".into(), b"other".to_vec(), 1);
    link.release();
    let lines = link.wait_for_lines(|lines| ends_with_key(lines, "w1:p2", b"other"));
    // The keys it took before the cap were written, in order, before it.
    let first_keys = lines
        .iter()
        .filter(|line| matches!(line, TerminalDown::Key { .. }))
        .take_while(|line| {
            matches!(line, TerminalDown::Key { target: KeyTarget::Pane(pane), .. } if pane == "w1:p1")
        })
        .count();
    assert_eq!(first_keys, taken - 1);
    // Attaching again lets keys through.
    proxy.control(TerminalControl::Attach {
        pane: "w1:p1".into(),
        size: None,
        manual: true,
    });
    type_keys(&proxy, "w1:p1".into(), b"again".to_vec(), 1);
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"again"));
}

/// Every key line of `lines`, as (pane, bytes, typed at).
fn key_lines(lines: &[TerminalDown]) -> Vec<(String, Vec<u8>, u64)> {
    lines
        .iter()
        .filter_map(|line| match line {
            TerminalDown::Key {
                target: KeyTarget::Pane(pane),
                data,
                typed_at_unix_ms,
                paste: false,
            } => Some((
                pane.clone(),
                decode_base64(data).unwrap(),
                *typed_at_unix_ms,
            )),
            _ => None,
        })
        .collect()
}

/// Holds the writer on a first control line, so everything after it waits.
fn stall(proxy: &DeviceTerminals) {
    proxy.control(TerminalControl::Release {
        pane: "w9:p9".into(),
        message: "stall".into(),
    });
}

/// The cap counts keys, not the frames they travel in (D-18, B18): with the
/// link stalled a pane takes 256 KiB of one-byte keys, the next byte
/// refuses only that pane, another pane's keys still go, and once the link
/// drains every key taken arrives, in order.
#[test]
fn a_stalled_link_takes_256_kib_of_one_byte_keys_and_refuses_only_the_next() {
    let (proxy, link, heard) = proxy();
    stall(&proxy);
    let typed: Vec<u8> = (0..MAX_UNSENT_KEY_BYTES)
        .map(|index| b'a' + (index % 26) as u8)
        .collect();
    for (index, key) in typed.iter().enumerate() {
        type_keys(&proxy, "w1:p1".into(), vec![*key], index as u64);
    }
    assert!(
        heard.reports.lock().unwrap().is_empty(),
        "no key was refused"
    );
    type_keys(&proxy, "w1:p1".into(), b"z".to_vec(), u64::MAX);
    let refused: Vec<String> = heard
        .reports
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(_, report)| match report {
            TerminalReport::Error { pane, kind, .. } => Some(format!("{pane} {kind}")),
            _ => None,
        })
        .collect();
    assert_eq!(refused, ["w1:p1 terminal.device_input_overflow"]);
    type_keys(&proxy, "w1:p2".into(), b"other".to_vec(), 1);
    link.release();
    let arrived = |lines: &[TerminalDown], pane: &str| -> Vec<u8> {
        key_lines(lines)
            .into_iter()
            .filter(|(owner, _, _)| owner == pane)
            .flat_map(|(_, bytes, _)| bytes)
            .collect()
    };
    let all = link.wait_for_lines(|lines| ends_with_key(lines, "w1:p2", b"other"));
    assert_eq!(arrived(&all, "w1:p1"), typed);
    // Runs are bounded: 256 KiB went down in 16 KiB lines.
    let lines = key_lines(&all);
    assert!(lines.iter().all(|(_, bytes, _)| bytes.len() <= 16 * 1024));
    assert_eq!(lines.len(), MAX_UNSENT_KEY_BYTES / (16 * 1024) + 1);
}

/// A run of waiting keys never crosses a pane, a control line, an Enter or
/// an escape, so the node's submit rule reads the chunks it would have
/// read; a merged run carries its last key's time.
#[test]
fn a_waiting_run_of_keys_stops_at_a_pane_a_control_an_enter_and_an_escape() {
    let (proxy, link, _heard) = proxy();
    stall(&proxy);
    let key =
        |pane: &str, bytes: &[u8], at: u64| type_keys(&proxy, pane.into(), bytes.to_vec(), at);
    key("w1:p1", b"a", 1);
    key("w1:p1", b"b", 2);
    key("w1:p1", b"\r", 3);
    key("w1:p1", b"c", 4);
    key("w1:p2", b"x", 5);
    key("w1:p1", b"d", 6);
    proxy.control(TerminalControl::Attach {
        pane: "w1:p3".into(),
        size: None,
        manual: false,
    });
    key("w1:p1", b"e", 7);
    key("w1:p1", b"\x1b", 8);
    key("w1:p1", b"\r", 9);
    key("w1:p1", b"f", 10);
    key("w1:p1", b"g", 11);
    link.release();
    let all = link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"fg"));
    let lines: Vec<(String, Vec<u8>, u64)> = key_lines(&all);
    let expected: Vec<(String, Vec<u8>, u64)> = [
        ("w1:p1", &b"ab"[..], 2),
        ("w1:p1", b"\r", 3),
        ("w1:p1", b"c", 4),
        ("w1:p2", b"x", 5),
        ("w1:p1", b"d", 6),
        ("w1:p1", b"e", 7),
        ("w1:p1", b"\x1b", 8),
        ("w1:p1", b"\r", 9),
        ("w1:p1", b"fg", 11),
    ]
    .into_iter()
    .map(|(pane, bytes, at)| (pane.to_owned(), bytes.to_vec(), at))
    .collect();
    assert_eq!(lines, expected);
    // The control went down between `d` and `e`.
    let control = all
        .iter()
        .position(|line| {
            matches!(
                line,
                TerminalDown::Control {
                    control: TerminalControl::Attach { .. }
                }
            )
        })
        .unwrap();
    let d = all
        .iter()
        .position(|line| matches!(line, TerminalDown::Key { data, .. } if decode_base64(data).unwrap() == b"d"))
        .unwrap();
    assert_eq!(control, d + 1);
}

/// with-hide/hide issue 2952: a screen's paste for a device's pane goes down as a
/// key line of its own marked `paste`, so the device's node hands its holder
/// a paste; keys typed around it never join it, and an older line with no
/// mark reads as keys.
#[test]
fn a_paste_goes_down_as_a_line_of_its_own_marked_paste() {
    let (proxy, link, _heard) = proxy();
    stall(&proxy);
    let pane = || KeyTarget::Pane("w1:p1".into());
    proxy.type_into(pane(), ScreenInput::Keys(b"a".to_vec()), 1);
    proxy.type_into(pane(), ScreenInput::Keys(b"b".to_vec()), 2);
    proxy.type_into(pane(), ScreenInput::Paste(b"x\ry".to_vec()), 3);
    proxy.type_into(pane(), ScreenInput::Keys(b"c".to_vec()), 4);
    proxy.type_into(pane(), ScreenInput::Keys(b"d".to_vec()), 5);
    link.release();
    let all = link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"cd"));
    let sent: Vec<(Vec<u8>, bool)> = all
        .iter()
        .filter_map(|line| match line {
            TerminalDown::Key { data, paste, .. } => Some((decode_base64(data).unwrap(), *paste)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sent,
        [
            (b"ab".to_vec(), false),
            (b"x\ry".to_vec(), true),
            (b"cd".to_vec(), false),
        ]
    );
    let older: TerminalLine<TerminalDown> = serde_json::from_str(
        r#"{"terminal":{"kind":"key","target":{"pane":"w1:p1"},"data":"YQ==","typed_at_unix_ms":1}}"#,
    )
    .unwrap();
    assert!(matches!(
        older.terminal,
        TerminalDown::Key { paste: false, .. }
    ));
    let keys = String::from_utf8(key_line("w1:p1", b"a")).unwrap();
    assert!(
        !keys.contains("paste"),
        "a key line carries no mark: {keys}"
    );
}

/// The device's node hands a key line marked `paste` to its pane's holder
/// as a paste, and one with no mark as keys.
#[test]
fn a_device_node_hands_a_marked_line_to_its_holder_as_a_paste() {
    let (node, opened) = node();
    let pane = attach(&node, &opened, "w1:p1");
    let pasted = line_of(TerminalDown::Key {
        target: KeyTarget::Pane("w1:p1".into()),
        data: encode_base64(b"one\rtwo"),
        typed_at_unix_ms: 1,
        paste: true,
    })
    .unwrap();
    node.line(pasted.trim_ascii_end());
    node.line(key_line("w1:p1", b"k").trim_ascii_end());
    assert_eq!(pane.next_write(), ("paste", b"one\rtwo".to_vec()));
    assert_eq!(pane.next_write(), ("input", b"k".to_vec()));
}

/// A screen's wheels and keys over a device's pane go down its link in the
/// order they were sent, and the device's node keeps a wheel turned before the
/// pane's session is open as this machine's node does: joined, and written in
/// its place among the keys once the session opens.
#[test]
fn a_wheel_over_a_devices_pane_before_its_attach_is_written_when_it_opens() {
    let (proxy, link, _heard) = proxy();
    link.release();
    let wheel = |lines| {
        proxy.control(TerminalControl::Scroll {
            pane: "w1:p1".into(),
            lines,
            column: Some(1),
            row: Some(1),
            modifiers: 0,
        })
    };
    proxy.control(TerminalControl::Attach {
        pane: "w1:p1".into(),
        size: None,
        manual: false,
    });
    wheel(3);
    wheel(2);
    type_keys(&proxy, "w1:p1".into(), b"k".to_vec(), 1);
    proxy.control(TerminalControl::Resize {
        pane: "w1:p1".into(),
        size: SIZE,
    });
    link.wait_for_lines(|lines| {
        matches!(
            lines.last(),
            Some(TerminalDown::Control {
                control: TerminalControl::Resize { .. }
            })
        )
    });
    let (node, opened) = node();
    for line in link.written.lock().unwrap().iter() {
        node.line(line.trim_ascii_end());
    }
    let pane = opened.recv_timeout(WAIT).expect("the pane attached");
    let first = loop {
        let line = pane.next_line();
        if line["type"] != "terminal.resize" {
            break line;
        }
    };
    assert_eq!(
        (&first["type"], &first["lines"]),
        (&json!("terminal.scroll"), &json!(5))
    );
    assert_eq!(pane.next_input(), b"k");
}

/// The controls, views and redraws waiting for a device's link are capped
/// (principle 15): with the link stalled, views past the count stop the
/// queue growing, drop what waited, refuse later keys with a reason, and
/// end the link once its writer is free, as a link that ends does (D-19).
#[test]
fn a_stalled_link_past_what_may_wait_is_ended_rather_than_grown() {
    let (views, link, heard) = proxy();
    stall(&views);
    // The writer holds the stalling line before the flood starts, so the
    // line on its way is that one.
    wait_for(|| lock(&views.shared.state).lines.is_empty());
    let mut most = 0;
    for _ in 0..MAX_WAITING_LINES + 100 {
        views.view("w1:p1", SIZE, false);
        // The line already on its way counts until the link takes it.
        most = most.max(lock(&views.shared.state).waiting_lines);
    }
    assert_eq!(most, MAX_WAITING_LINES);
    assert!(
        lock(&views.shared.state).lines.is_empty(),
        "what waited was dropped"
    );
    type_keys(&views, "w1:p1".into(), b"late".to_vec(), 1);
    let refused = |heard: &Heard| {
        heard
            .reports
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, report)| {
                matches!(report, TerminalReport::Error { kind, .. } if kind == "terminal.device_disconnected")
            })
            .count()
    };
    assert_eq!(refused(&heard), 1);
    link.release();
    wait_for(|| link.ended.lock().unwrap().is_some());
    assert_eq!(
        link.lines().len(),
        1,
        "only the line already on its way was written"
    );
}

/// Keys bind to their pane's caps first (B18): with the link stalled, 64
/// panes each just under their unsent bytes never end the link, a 65th
/// pane and a pane past its waiting runs are refused alone, and every key
/// taken arrives once the link drains.
#[test]
fn every_panes_keys_at_their_caps_end_no_link_and_refuse_only_their_pane() {
    let (proxy, link, heard) = proxy();
    stall(&proxy);
    let keys = vec![b'k'; MAX_UNSENT_KEY_BYTES - MAX_PANE_KEY_LINES];
    for pane in 0..MAX_KEY_PANES {
        type_keys(&proxy, format!("w1:p{pane}"), keys.clone(), 1);
    }
    let runs = lock(&proxy.shared.state).keys["w1:p0"].lines;
    let enters = MAX_PANE_KEY_LINES - runs;
    for _ in 0..enters {
        type_keys(&proxy, "w1:p0".into(), b"\r".to_vec(), 1);
    }
    assert!(
        heard.reports.lock().unwrap().is_empty(),
        "no key was refused"
    );
    type_keys(&proxy, "w1:p0".into(), b"\r".to_vec(), 1);
    type_keys(&proxy, "w9:p9".into(), b"x".to_vec(), 1);
    type_keys(&proxy, "w1:p1".into(), b"\r".to_vec(), 1);
    let refused: Vec<String> = heard
        .reports
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(_, report)| match report {
            TerminalReport::Error { pane, kind, .. } => Some(format!("{pane} {kind}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        refused,
        [
            "w1:p0 terminal.device_input_overflow",
            "w9:p9 terminal.device_input_overflow"
        ]
    );
    {
        let state = lock(&proxy.shared.state);
        assert!(
            state.failed.is_none() && !state.end_link,
            "the link goes on"
        );
    }
    link.release();
    let arrived = |lines: &[TerminalDown], pane: &str| -> usize {
        lines
            .iter()
            .filter_map(|line| match line {
                TerminalDown::Key {
                    target: KeyTarget::Pane(owner),
                    data,
                    ..
                } if owner == pane => Some(decode_base64(data).unwrap().len()),
                _ => None,
            })
            .sum()
    };
    // `w1:p1`'s Enter went into the line last, behind `w1:p0`'s.
    let lines = link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"\r"));
    assert_eq!(arrived(&lines, "w1:p1"), keys.len() + 1);
    assert_eq!(arrived(&lines, "w1:p0"), keys.len() + enters);
    for pane in 2..MAX_KEY_PANES {
        assert_eq!(
            arrived(&lines, &format!("w1:p{pane}")),
            keys.len(),
            "w1:p{pane}"
        );
    }
    assert!(link.ended.lock().unwrap().is_none());
}

#[test]
fn a_failed_link_refuses_keys_once_per_pane_and_never_keeps_them() {
    let (proxy, link, heard) = proxy();
    *link.fail.lock().unwrap() = Some(LineRefused::Ended("the link closed".into()));
    type_keys(&proxy, "w1:p1".into(), b"lost".to_vec(), 1);
    type_keys(&proxy, "w1:p1".into(), b"queued".to_vec(), 1);
    link.release();
    wait_for(|| lock(&proxy.shared.state).failed.is_some());
    assert!(lock(&proxy.shared.state).lines.is_empty());
    type_keys(&proxy, "w1:p1".into(), b"after".to_vec(), 1);
    type_keys(&proxy, "w1:p1".into(), b"after".to_vec(), 1);
    let errors = heard
        .reports
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, report)| {
            matches!(report, TerminalReport::Error { kind, .. } if kind == "terminal.device_disconnected")
        })
        .count();
    assert_eq!(errors, 1);
    assert!(link.lines().is_empty());
}

fn errors_of(heard: &Heard, wanted: &str) -> Vec<String> {
    heard
        .reports
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(_, report)| match report {
            TerminalReport::Error { pane, kind, .. } if kind == wanted => Some(pane.clone()),
            _ => None,
        })
        .collect()
}

/// A link that ends tells each pane whose keys it wrote after the last line
/// it heard from the device that they may not have arrived, and no pane
/// whose keys a line heard after them followed.
#[test]
fn keys_a_link_wrote_after_the_last_line_it_heard_are_told_when_it_ends() {
    let (proxy, link, heard) = proxy();
    let inbound = proxy.inbound();
    link.release();
    type_keys(&proxy, "w1:p1".into(), b"ls\r".to_vec(), 1);
    // Written, and set unheard by the writer after it: a line handled in
    // between would leave the key unheard, as the next test has it.
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"ls\r"));
    wait_for(|| lock(&proxy.shared.state).unheard.contains_key("w1:p1"));
    inbound(
        &line_of(TerminalUp::Report {
            report: TerminalReport::State {
                pane: "w1:p1".into(),
                state: controlling(),
            },
        })
        .unwrap(),
    );
    type_keys(&proxy, "w1:p2".into(), b"pwd\r".to_vec(), 2);
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p2", b"pwd\r"));
    *link.fail.lock().unwrap() = Some(LineRefused::Ended("the link closed".into()));
    type_keys(&proxy, "w1:p3".into(), b"make\r".to_vec(), 3);
    wait_for(|| !errors_of(&heard, "terminal.input_unconfirmed").is_empty());
    assert_eq!(errors_of(&heard, "terminal.input_unconfirmed"), ["w1:p2"]);
    assert!(
        errors_of(&heard, "terminal.input_discarded").is_empty(),
        "keys never written on a link that failed are the pane's disconnected state's to show"
    );
}

/// A line the device sent while a key was still on its way down does not
/// clear that key: the key is set unheard once written, after the line was
/// handled, and is told when the link ends.
#[test]
fn a_line_heard_while_a_key_is_on_its_way_leaves_that_key_unheard() {
    let (proxy, link, heard) = proxy();
    let inbound = proxy.inbound();
    link.release();
    type_keys(&proxy, "w1:p1".into(), b"ls\r".to_vec(), 1);
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"ls\r"));
    *link.open.lock().unwrap() = false;
    type_keys(&proxy, "w1:p2".into(), b"pwd\r".to_vec(), 2);
    // The writer took the key and waits on the link with it.
    wait_for(|| {
        let state = lock(&proxy.shared.state);
        state.lines.is_empty() && state.keys.contains_key("w1:p2")
    });
    inbound(
        &line_of(TerminalUp::Report {
            report: TerminalReport::State {
                pane: "w1:p1".into(),
                state: controlling(),
            },
        })
        .unwrap(),
    );
    link.release();
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p2", b"pwd\r"));
    *link.fail.lock().unwrap() = Some(LineRefused::Ended("the link closed".into()));
    type_keys(&proxy, "w1:p3".into(), b"make\r".to_vec(), 3);
    wait_for(|| !errors_of(&heard, "terminal.input_unconfirmed").is_empty());
    assert_eq!(errors_of(&heard, "terminal.input_unconfirmed"), ["w1:p2"]);
}

/// A heard line clears only the keys written before it was read, in a
/// review's order: the reader looks, the writer writes a key, the reader
/// clears what it saw; and two keys written at once are two numbers.
#[test]
fn a_key_written_after_a_line_was_read_stays_unheard() {
    let flight = crate::terminal::flight::Flight::default();
    let mut unheard = HashMap::new();
    unheard.insert("w1:p1", flight.wrote());
    let seen = flight.read().unwrap();
    unheard.insert("w1:p2", flight.wrote());
    flight.heard(seen);
    unheard.retain(|_, last| flight.unheard(*last));
    assert_eq!(
        unheard.keys().copied().collect::<HashSet<_>>(),
        HashSet::from(["w1:p2"])
    );
    unheard.clear();
    unheard.insert("w1:p1", flight.wrote());
    let seen = flight.read().unwrap();
    unheard.insert("w1:p2", flight.wrote());
    flight.heard(seen);
    unheard.retain(|_, last| flight.unheard(*last));
    assert_eq!(
        unheard.keys().copied().collect::<HashSet<_>>(),
        HashSet::from(["w1:p2"])
    );
}

/// A link the writer ends because it fell behind tells the panes whose keys
/// it wrote unheard before it stalled, as a link that failed does.
#[test]
fn a_stalled_link_tells_the_keys_it_wrote_unheard() {
    let (proxy, link, heard) = proxy();
    link.release();
    type_keys(&proxy, "w1:p1".into(), b"ls\r".to_vec(), 1);
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"ls\r"));
    *link.open.lock().unwrap() = false;
    stall(&proxy);
    wait_for(|| lock(&proxy.shared.state).lines.is_empty());
    for _ in 0..MAX_WAITING_LINES + 1 {
        proxy.view("w1:p1", SIZE, false);
    }
    assert!(lock(&proxy.shared.state).end_link, "the link stalled");
    link.release();
    wait_for(|| link.ended.lock().unwrap().is_some());
    wait_for(|| !errors_of(&heard, "terminal.input_unconfirmed").is_empty());
    assert_eq!(errors_of(&heard, "terminal.input_unconfirmed"), ["w1:p1"]);
}

/// A link that stops with keys still waiting refuses them to whoever typed
/// them, and tells the keys it wrote unheard, since the pane may read no
/// end at all: a new link may already be on its way.
#[test]
fn a_link_that_stops_with_keys_waiting_refuses_them() {
    let (proxy, link, heard) = proxy();
    link.release();
    type_keys(&proxy, "w1:p1".into(), b"ls\r".to_vec(), 1);
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"ls\r"));
    *link.open.lock().unwrap() = false;
    type_keys(&proxy, "w1:p2".into(), b"one".to_vec(), 2);
    // The writer took "one" and waits on the link with it.
    wait_for(|| {
        let state = lock(&proxy.shared.state);
        state.lines.is_empty() && state.keys.contains_key("w1:p2")
    });
    type_keys(&proxy, "w1:p2".into(), b"two\r".to_vec(), 3);
    wait_for(|| !lock(&proxy.shared.state).lines.is_empty());
    let shared = Arc::clone(&proxy.shared);
    drop(proxy);
    link.release();
    // The writer was in the middle of "one" when the link stopped: it was
    // written, unheard, and "two" never was.
    wait_for(|| errors_of(&heard, "terminal.input_unconfirmed").len() == 2);
    assert_eq!(errors_of(&heard, "terminal.input_discarded"), ["w1:p2"]);
    let mut unheard = errors_of(&heard, "terminal.input_unconfirmed");
    unheard.sort();
    assert_eq!(unheard, ["w1:p1", "w1:p2"]);
    drop(shared);
}

/// Keys to more panes than a report-once set remembers are all refused,
/// the panes past it are told once between them, and the set stays bounded
/// whatever pane ids the keys name; a forgotten pane leaves it.
#[test]
fn a_failed_link_tells_a_bounded_set_of_panes() {
    let (proxy, link, heard) = proxy();
    *link.fail.lock().unwrap() = Some(LineRefused::Ended("the link closed".into()));
    type_keys(&proxy, "w1:p1".into(), b"lost".to_vec(), 1);
    link.release();
    wait_for(|| lock(&proxy.shared.state).failed.is_some());
    for pane in 0..REMEMBERED_PANES + 100 {
        type_keys(&proxy, format!("w9:p{pane}"), b"k".to_vec(), 1);
    }
    let errors = heard
        .reports
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, report)| {
            matches!(report, TerminalReport::Error { kind, .. } if kind == "terminal.device_disconnected")
        })
        .count();
    assert_eq!(errors, REMEMBERED_PANES + 1);
    assert_eq!(
        lock(&proxy.shared.state).told_failed.len(),
        REMEMBERED_PANES + 1
    );
    proxy.control(TerminalControl::Forget {
        pane: "w9:p0".into(),
    });
    assert_eq!(
        lock(&proxy.shared.state).told_failed.len(),
        REMEMBERED_PANES
    );
    assert!(link.lines().is_empty());
}

/// A device's error about its own pane is its word, not the operator's
/// refusal: it reaches the core as a note, never as the last error.
#[test]
fn a_devices_error_reaches_the_core_as_a_note() {
    let (proxy, _link, heard) = proxy();
    let inbound = proxy.inbound();
    inbound(
        &line_of(TerminalUp::Report {
            report: TerminalReport::Error {
                pane: "w1:p1".into(),
                kind: "remote.control.close_status_unknown".into(),
                message: "chosen by the device".into(),
            },
        })
        .unwrap(),
    );
    let reports = heard.reports.lock().unwrap();
    assert!(matches!(
        reports.as_slice(),
        [(device, TerminalReport::Note { pane, kind, .. })]
            if device == "mini" && pane == "w1:p1" && kind == "remote.control.close_status_unknown"
    ));
}

/// A device's refusal of the operator's keys reaches the screen as this
/// node's own would, an error, one a window per pane and kind with the rest
/// counted; another kind of the device's errors stays a note.
#[test]
fn a_devices_key_refusal_reaches_the_screen_once_a_window() {
    let (proxy, _link, heard) = proxy();
    let inbound = proxy.inbound();
    let error = |kind: &str| {
        line_of(TerminalUp::Report {
            report: TerminalReport::Error {
                pane: "w1:p1".into(),
                kind: kind.into(),
                message: "chosen by the device".into(),
            },
        })
        .unwrap()
    };
    for kind in [
        "terminal.input_discarded",
        "terminal.input_discarded",
        "terminal.input_overflow",
        "terminal.input_unconfirmed",
        "terminal.write_failed",
    ] {
        inbound(&error(kind));
    }
    assert_eq!(errors_of(&heard, "terminal.input_discarded"), ["w1:p1"]);
    assert_eq!(errors_of(&heard, "terminal.input_overflow"), ["w1:p1"]);
    assert_eq!(errors_of(&heard, "terminal.input_unconfirmed"), ["w1:p1"]);
    assert!(errors_of(&heard, "terminal.write_failed").is_empty());
    assert!(
        heard
            .reports
            .lock()
            .unwrap()
            .iter()
            .any(|(_, report)| matches!(
                report,
                TerminalReport::Note { kind, .. } if kind == "terminal.write_failed"
            ))
    );
    let counted = lock(&proxy.shared.state).refusals.close();
    assert_eq!(counted.len(), 1);
    assert_eq!(
        (counted[0].kind, counted[0].count),
        ("terminal.input_discarded", 1)
    );
}

/// A proxy with no writer, whose record window stays open for the test, so
/// the records its lines make are emitted on the test's thread and no
/// second can pass mid-flood.
fn held_proxy() -> (ProxyShared, Arc<Heard>) {
    let heard = Arc::new(Heard::default());
    let shared = ProxyShared {
        device: "mini".into(),
        link: 7,
        permits: Arc::default(),
        flight: Default::default(),
        state: Mutex::default(),
        ready: Condvar::new(),
        sink: Arc::clone(&heard) as Arc<dyn DeviceSink>,
        records: Mutex::new(RecordWindow::opened_at(
            Instant::now() + Duration::from_secs(3600),
        )),
    };
    (shared, heard)
}

fn kinds(records: &[serde_json::Value], kind: &str) -> Vec<serde_json::Value> {
    records
        .iter()
        .filter(|record| record["kind"] == kind)
        .cloned()
        .collect()
}

/// What a device's lines make this machine log is capped per second, so a
/// flood of unreadable lines writes at most the cap, and the rest are
/// counted in one record when the link's proxy ends.
#[test]
fn a_devices_unreadable_lines_write_at_most_the_record_cap() {
    let ((), records) = crate::diagnostics::capture(|| {
        let (shared, _heard) = held_proxy();
        for _ in 0..DEVICE_RECORDS_PER_WINDOW + 36 {
            shared.inbound(b"not a terminal line");
        }
        drop(shared);
    });
    assert_eq!(
        kinds(&records, "terminal.up_unreadable").len(),
        DEVICE_RECORDS_PER_WINDOW
    );
    let counted = kinds(&records, "terminal.device_records_unwritten");
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0]["count"], 36);
    assert_eq!(counted[0]["device"], "mini");
}

/// The cap is on bytes too: a device's largest diagnostics, every field cut
/// to its longest, write no more than the byte budget in one second.
#[test]
fn a_devices_largest_diagnostics_write_at_most_the_byte_budget() {
    let mut fields = serde_json::Map::new();
    for index in 0..DEVICE_RECORD_FIELDS {
        fields.insert(
            format!("field_{index}"),
            "x".repeat(DEVICE_RECORD_TEXT * 2).into(),
        );
    }
    let line = line_of(TerminalUp::Diagnostic {
        record: serde_json::Value::Object(fields),
    })
    .unwrap();
    let ((), records) = crate::diagnostics::capture(|| {
        let (shared, _heard) = held_proxy();
        for _ in 0..DEVICE_RECORDS_PER_WINDOW {
            shared.inbound(&line);
        }
        drop(shared);
    });
    let written: Vec<usize> = records
        .iter()
        .filter(|record| record["field_0"].is_string())
        .map(|record| record.to_string().len())
        .collect();
    assert_eq!(written.len(), 1);
    assert!(written.iter().sum::<usize>() <= DEVICE_RECORD_BYTES_PER_WINDOW);
    let counted = kinds(&records, "terminal.device_records_unwritten");
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0]["count"], DEVICE_RECORDS_PER_WINDOW - 1);
}

/// A device's notes and errors are log records too, so they count against
/// the same cap, while a pane's state still reaches the core past it.
#[test]
fn a_devices_notes_count_against_the_record_cap_and_its_states_do_not() {
    let (shared, heard) = held_proxy();
    let inbound = |line: &[u8]| shared.inbound(line);
    let error = line_of(TerminalUp::Report {
        report: TerminalReport::Error {
            pane: "w1:p1".into(),
            kind: "remote.control.close_status_unknown".into(),
            message: "chosen by the device".into(),
        },
    })
    .unwrap();
    for _ in 0..DEVICE_RECORDS_PER_WINDOW + 36 {
        inbound(&error);
    }
    inbound(
        &line_of(TerminalUp::Report {
            report: TerminalReport::State {
                pane: "w1:p1".into(),
                state: PaneTerminalState {
                    state: "live".into(),
                    generation: 1,
                    attempt: 1,
                    message: None,
                    exit_category: None,
                    retry_decision: "none".into(),
                    last_attempt_at_unix_ms: None,
                },
            },
        })
        .unwrap(),
    );
    let reports = heard.reports.lock().unwrap();
    let notes = reports
        .iter()
        .filter(|(_, report)| matches!(report, TerminalReport::Note { .. }))
        .count();
    assert_eq!(notes, DEVICE_RECORDS_PER_WINDOW);
    assert!(matches!(
        reports.last(),
        Some((_, TerminalReport::State { pane, .. })) if pane == "w1:p1"
    ));
}

/// A note is charged its line's size: one longer than the whole byte budget
/// never reaches the core and is counted, while a short one after it does.
#[test]
fn a_devices_note_past_the_byte_budget_is_counted_not_passed() {
    let note = |message: String| {
        line_of(TerminalUp::Report {
            report: TerminalReport::Note {
                pane: "w1:p1".into(),
                kind: "remote.control.close_status_unknown".into(),
                message,
            },
        })
        .unwrap()
    };
    let ((), records) = crate::diagnostics::capture(|| {
        let (shared, heard) = held_proxy();
        shared.inbound(&note("x".repeat(DEVICE_RECORD_BYTES_PER_WINDOW)));
        shared.inbound(&note("short".into()));
        let reports = heard.reports.lock().unwrap();
        assert!(matches!(
            reports.as_slice(),
            [(_, TerminalReport::Note { message, .. })] if message == "short"
        ));
        drop(reports);
        drop(shared);
    });
    let counted = kinds(&records, "terminal.device_records_unwritten");
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0]["count"], 1);
}

/// A window writes the cap, and what it did not write is counted once:
/// when the next window opens, or when the link's last holder lets go.
#[test]
fn a_record_window_counts_what_it_did_not_write_once() {
    let opened = Instant::now();
    let mut window = RecordWindow::opened_at(opened);
    let admitted = (0..DEVICE_RECORDS_PER_WINDOW + 36)
        .filter(|_| window.admit(opened, 100).0)
        .count();
    assert_eq!(admitted, DEVICE_RECORDS_PER_WINDOW);
    assert_eq!(
        window.admit(opened + DEVICE_RECORD_WINDOW, 100),
        (true, Some(36))
    );
    for _ in 0..DEVICE_RECORDS_PER_WINDOW + 5 {
        window.admit(opened + DEVICE_RECORD_WINDOW, 100);
    }
    assert_eq!(window.close(), Some(6));
    assert_eq!(window.close(), None);

    // Past the byte budget a record is counted even under the count cap,
    // and a smaller one that still fits is written.
    let later = opened + DEVICE_RECORD_WINDOW * 2;
    assert_eq!(
        window.admit(later, DEVICE_RECORD_BYTES_PER_WINDOW - 100),
        (true, None)
    );
    assert_eq!(window.admit(later, 101), (false, None));
    assert_eq!(window.admit(later, 100), (true, None));
    assert_eq!(window.close(), Some(1));
}

#[test]
fn output_from_the_device_reaches_the_hub_decoded_and_named_by_device() {
    let (proxy, _link, heard) = proxy();
    let inbound = proxy.inbound();
    inbound(
        &line_of(TerminalUp::Output(TerminalOutput {
            pane: "w1:p1".into(),
            data: encode_base64(b"\x1bcscreen"),
            full: true,
        }))
        .unwrap(),
    );
    assert_eq!(
        heard.output.lock().unwrap().as_slice(),
        [(
            "mini".to_owned(),
            "w1:p1".to_owned(),
            b"\x1bcscreen".to_vec(),
            true
        )]
    );
}

/// A link busy with another call past a line's wait sent nothing: the line
/// is written again, the keys behind it follow in order, and the pane is
/// not refused.
#[test]
fn a_busy_link_writes_the_line_again_and_refuses_nothing() {
    let (proxy, link, heard) = proxy();
    *link.busy.lock().unwrap() = 2;
    type_keys(&proxy, "w1:p1".into(), b"a".to_vec(), 1);
    type_keys(&proxy, "w1:p1".into(), b"\r".to_vec(), 2);
    type_keys(&proxy, "w1:p1".into(), b"b".to_vec(), 3);
    link.release();
    let lines = link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"b"));
    assert_eq!(
        key_lines(&lines),
        [
            ("w1:p1".to_owned(), b"a".to_vec(), 1),
            ("w1:p1".to_owned(), b"\r".to_vec(), 2),
            ("w1:p1".to_owned(), b"b".to_vec(), 3),
        ]
    );
    assert!(heard.reports.lock().unwrap().is_empty(), "nothing refused");
    type_keys(&proxy, "w1:p1".into(), b"c".to_vec(), 4);
    link.wait_for_lines(|lines| ends_with_key(lines, "w1:p1", b"c"));
}

/// A frame larger than the unsent cap goes up whole when nothing of its pane
/// waits, so a pane whose full frame alone passes the cap draws, and no
/// redraw is asked for it again and again.
#[test]
fn a_frame_larger_than_the_cap_goes_up_whole_and_asks_no_redraw() {
    let uplink = Uplink::default();
    let frame = [b"\x1bc".to_vec(), vec![b'w'; 2 * 1024 * 1024]].concat();
    uplink.push_output("w1:p1", &frame, true);
    let (line, redraws) = uplink.next().unwrap();
    assert!(redraws.is_empty());
    let TerminalUp::Output(output) = up(&line.unwrap()) else {
        panic!("output");
    };
    assert_eq!(decode_base64(&output.data).unwrap(), frame);
    // A backlog that the next large chunk would push past the cap is the
    // one thing dropped: one redraw is asked, and its full frame goes up.
    uplink.push_output("w1:p1", b"small", false);
    uplink.push_output("w1:p1", &frame[2..], false);
    assert_eq!(uplink.next().unwrap(), (None, vec!["w1:p1".to_owned()]));
    uplink.push_output("w1:p1", &frame, true);
    let (line, redraws) = uplink.next().unwrap();
    assert!(redraws.is_empty(), "the redraw was asked once");
    let TerminalUp::Output(output) = up(&line.unwrap()) else {
        panic!("output");
    };
    assert!(output.full);
    assert_eq!(decode_base64(&output.data).unwrap(), frame);
}

#[test]
fn side_channel_permission_waits_for_the_device_and_ends_with_its_link() {
    let (proxy, link, heard) = proxy();
    link.release();
    let (reply, result) = channel();
    proxy.input_permit(
        "w1:p1",
        12,
        Box::new(move |outcome| {
            reply.send(outcome).unwrap();
        }),
    );
    let lines = link.wait_for_lines(|lines| !lines.is_empty());
    let TerminalDown::InputPermit {
        ticket,
        pane,
        bytes,
    } = &lines[0]
    else {
        panic!("permission request")
    };
    assert_eq!((pane.as_str(), *bytes), ("w1:p1", 12));
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    (proxy.inbound())(
        &line_of(TerminalUp::Report {
            report: TerminalReport::InputPermit {
                ticket: *ticket,
                outcome: Ok(()),
            },
        })
        .unwrap(),
    );
    assert_eq!(result.recv_timeout(WAIT).unwrap(), Ok(()));
    assert!(heard.reports.lock().unwrap().is_empty());
    let (reply, result) = channel();
    proxy.input_permit(
        "w1:p1",
        12,
        Box::new(move |outcome| {
            let _ = reply.send(outcome);
        }),
    );
    drop(proxy);
    assert_eq!(
        result.recv_timeout(WAIT).unwrap(),
        Err(hide_node_link::terminal::InputPermitError::Discarded)
    );
}

#[test]
fn pending_device_permissions_expire_without_new_input_and_end_with_the_link() {
    use hide_node_link::terminal::InputPermitError;
    for expire in [true, false] {
        let (proxy, link, _) = proxy();
        link.release();
        let (reply, result) = channel();
        proxy.input_permit(
            "w1:p1",
            12,
            Box::new(move |outcome| {
                let _ = reply.send(outcome);
            }),
        );
        link.wait_for_lines(|lines| !lines.is_empty());
        {
            let mut state = lock(&proxy.shared.state);
            if expire {
                // Advance the pending request's age, then wake the real
                // writer. No new input arrives to clean up this request.
                for (since, _) in state.permits.values_mut() {
                    *since = Instant::now() - super::super::permit::MAX_AGE;
                }
            } else {
                state.end_link = true;
                state.failed = Some("test link ended".into());
            }
        }
        proxy.shared.ready.notify_all();
        assert_eq!(
            result.recv_timeout(WAIT).unwrap(),
            Err(InputPermitError::Discarded)
        );
        assert!(lock(&proxy.shared.state).permits.is_empty());
        assert_eq!(
            proxy
                .shared
                .permits
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        if !expire {
            wait_for(|| link.ended.lock().unwrap().is_some());
        }
    }
}

/// with-hide/hide-private#659: a device's copies go up ahead of every pane's
/// waiting output, the latest of each pane in the order written, so a
/// hidden pane's copy never pushes out the shown one's; none is kept for
/// later: a link that stops drawing the node's panes, or a pane forgotten,
/// drops it.
#[test]
fn a_devices_copy_goes_up_once_ahead_of_output_and_only_the_latest() {
    let uplink = Uplink::default();
    uplink.push_output("w1:p1", b"waiting", false);
    uplink.push_clipboard("w1:p1", b"older");
    uplink.push_clipboard("w1:p2", b"hidden");
    uplink.push_clipboard("w1:p1", b"latest");
    let mut copies = Vec::new();
    for _ in 0..2 {
        let (line, _) = uplink.next().unwrap();
        let TerminalUp::Clipboard(copied) = up(&line.unwrap()) else {
            panic!("the copies go first");
        };
        copies.push((copied.pane.clone(), copied.text().unwrap()));
    }
    assert_eq!(
        copies,
        [
            ("w1:p2".to_owned(), b"hidden".to_vec()),
            ("w1:p1".to_owned(), b"latest".to_vec())
        ]
    );
    let (line, _) = uplink.next().unwrap();
    assert!(matches!(up(&line.unwrap()), TerminalUp::Output(_)));

    uplink.push_clipboard("w1:p1", b"forgotten");
    uplink.forget("w1:p1");
    uplink.push_clipboard("w1:p2", b"withheld");
    uplink.withhold(true);
    uplink.push_clipboard("w1:p2", b"while withheld");
    uplink.withhold(false);
    uplink.push_output("w1:p2", b"after", true);
    let (line, _) = uplink.next().unwrap();
    assert!(matches!(up(&line.unwrap()), TerminalUp::Output(_)));
}

/// The core takes a device's copy for its hub decoded and named by device,
/// and refuses one past the bound a holder keeps without ending the link.
#[test]
fn a_devices_copy_reaches_the_hub_and_one_past_the_bound_is_refused() {
    let ((), records) = crate::diagnostics::capture(|| {
        let (proxy, _link, heard) = proxy();
        let inbound = proxy.inbound();
        inbound(
            &line_of(TerminalUp::Clipboard(TerminalClipboard::new(
                "w1:p1", b"copied",
            )))
            .unwrap(),
        );
        let past = vec![b'x'; hide_holder_protocol::MAX_CLIPBOARD + 1];
        inbound(
            &line_of(TerminalUp::Clipboard(TerminalClipboard::new(
                "w1:p1", &past,
            )))
            .unwrap(),
        );
        inbound(
            &line_of(TerminalUp::Output(TerminalOutput {
                pane: "w1:p1".into(),
                data: encode_base64(b"after"),
                full: true,
            }))
            .unwrap(),
        );
        assert_eq!(
            heard.copied.lock().unwrap().as_slice(),
            [("mini".to_owned(), "w1:p1".to_owned(), b"copied".to_vec())]
        );
        assert_eq!(heard.output.lock().unwrap().len(), 1);
    });
    assert_eq!(kinds(&records, "terminal.clipboard_unreadable").len(), 1);
}

/// A core of the protocol before a device's copy reads its line as one of a
/// kind it does not know: it is logged, and the link and the pane's output
/// go on, as this build reads a later kind.
#[test]
fn a_line_of_a_kind_this_core_does_not_know_leaves_the_link_going() {
    let ((), records) = crate::diagnostics::capture(|| {
        let (proxy, _link, heard) = proxy();
        let inbound = proxy.inbound();
        inbound(br#"{"terminal":{"kind":"later_kind","pane":"w1:p1","data":"eA=="}}"#);
        inbound(
            &line_of(TerminalUp::Output(TerminalOutput {
                pane: "w1:p1".into(),
                data: encode_base64(b"after"),
                full: true,
            }))
            .unwrap(),
        );
        assert_eq!(heard.output.lock().unwrap().len(), 1);
    });
    assert_eq!(kinds(&records, "terminal.up_unreadable").len(), 1);
}
