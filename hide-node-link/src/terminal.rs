//! The terminal path between a screen, the core and the node that runs a
//! pane (PRD core-host-node-terminal).
//!
//! A node owns its panes' terminal attaches and their bytes: keys from the
//! screen reach the node's writer and a frame from the pane reaches the screen
//! without passing the core. The core decides which panes attach and keeps
//! the facts it projects; it says so with [`TerminalControl`] and hears what
//! happened as [`TerminalReport`]. Neither carries a key or a frame's bytes,
//! except the few writes the core itself makes (a pasted attachment's
//! paths). A screen's wheel and pointer events are controls too, but reach
//! the node from the screen, beside the core, as its keys do.
//!
//! Pane ids here are the node's own: a device's node knows its panes by its
//! the engine's ids, and the screen side scopes them to the device.

use std::sync::Arc;

/// What a pointer event did and with which button
/// ([`TerminalControl::Mouse`]), as the pane's holder takes them.
pub use hide_holder_protocol::{MouseAction, MouseButton};
use serde::{Deserialize, Serialize};

/// Panes one node keeps attached at once (D-18). A pane wanted past it is
/// refused as unavailable and tried again when it is next shown.
pub const MAX_ATTACHED_PANES: usize = 64;
/// Key bytes one pane may have on their way to a device before that pane's
/// flow is ended (D-18).
pub const MAX_UNSENT_KEY_BYTES: usize = 256 * 1024;
/// Frame watches ([`TerminalControl::WatchFrame`]) a node keeps: the core
/// waits on at most this many operations at once, so past it the oldest
/// watch belongs to an operation the core has already closed.
pub const MAX_FRAME_WATCHES: usize = 64;
/// The longest pane or creation id a screen may name to a node. A device
/// pane's id, `remote:<device>:pane:<the device's id>`, is the longest, with a
/// device id of at most 256 bytes; the node's pane caps count entries, so
/// this bounds their bytes too.
pub const MAX_PANE_ID_BYTES: usize = 512;
/// Output bytes one pane may have on their way to one reader (a screen, or
/// the link up from a device) before they are dropped and the pane is drawn
/// again from a full frame once the reader has caught up (D-16).
pub const MAX_UNSENT_OUTPUT_BYTES: usize = 1024 * 1024;
/// The longest terminal line a device link carries either way. A full frame
/// of a dense, coloured screen on a large display stays well under it once
/// base64 has grown it by a third; a longer line ends the link rather than
/// this process's memory, since a device's node is another machine's
/// program.
pub const MAX_TERMINAL_LINE_BYTES: usize = 8 * 1024 * 1024;
/// Recent output kept for a screen that attaches again: the first of these
/// two bounds to be reached (D-16).
pub const RETAINED_CHUNKS: usize = 512;
pub const RETAINED_BYTES: usize = 2 * 1024 * 1024;
/// Keys held for a pane or a creation that cannot take them yet, per holder
/// (PRD instant-pane-topology D-11).
pub const INPUT_HOLD_LIMIT_BYTES: usize = 64 * 1024;
/// The oldest held key a pane is given, in milliseconds.
pub const HELD_INPUT_MAX_AGE_MS: u64 = 3_000;
/// Creation requests whose keys are held at once.
pub const INPUT_REQUEST_LIMIT: usize = 8;
/// Keys typed while a paste's files are prepared, held behind the paste.
pub const MAX_ATTACHMENT_INPUT_BYTES: usize = 64 * 1024;

/// What the core decides about a node's pane terminal.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TerminalControl {
    /// Attach the pane, in control when the pane's holder allows it. A pane with no
    /// size waits for [`TerminalControl::Resize`]. `manual` is an operator's
    /// Reconnect: it starts again from a first attempt.
    Attach {
        pane: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<GridSize>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        manual: bool,
    },
    /// The pane's tab left the attach window: end its session and keep only
    /// that it was released, with the core's words for why.
    Release { pane: String, message: String },
    /// The engine no longer has the pane: forget everything about it.
    Forget { pane: String },
    /// Hide asked the engine to close the pane (`closing`), or that close ended.
    /// A session that ends while its pane closes is not a failure, and keys
    /// for it are refused.
    Closing { pane: String, closing: bool },
    /// The PTY size the core settled for the pane: the grid its view fits
    /// in the rectangle drawn for it, confirmed by the engine or not, since the
    /// controller alone sizes the PTY (PRD grid-ahead-of-herdr D-02).
    Resize { pane: String, size: GridSize },
    /// The panes of the tabs on screen. A failed attach is retried on its
    /// own only while its pane is shown.
    Shown { panes: Vec<String> },
    /// The pane the core's keyboard is in, or none of this node's: a screen
    /// key into any other pane moves the keyboard there, however the
    /// keyboard left it (B1).
    Focus {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
    },
    /// A wheel of signed lines, up positive, from a screen or from the core's
    /// find moving to a match. One for a pane whose session is not open yet
    /// is held by its node, joined with those before it, and written when the
    /// session opens, in order with the keys held there.
    Scroll {
        pane: String,
        lines: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        column: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        row: Option<u16>,
        #[serde(default)]
        modifiers: u8,
    },
    /// A pointer event over a pane's zero-based cell, which the pane's holder
    /// reports in the program's mouse mode or drops when the program tracks
    /// none. A pane with no open session, or one closing, drops it: a pointer
    /// event is a gesture of the moment, never kept for later.
    Mouse {
        pane: String,
        action: MouseAction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        button: Option<MouseButton>,
        column: u16,
        row: u16,
        #[serde(default)]
        modifiers: u8,
        /// The cell under the pointer when a held button dragged it past
        /// the grid's edge (`hide_holder_protocol::Mouse::outside`); a node
        /// built before it ignores it and reports the nearest cell.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outside: Option<(i32, i32)>,
    },
    /// The agent in the pane sleeps: keys for it are dropped until it wakes.
    Asleep { pane: String, asleep: bool },
    /// A creation the screen sends keys against before the engine names its pane.
    RequestOpen { request: String, fork: bool },
    /// The pane exists but its creation is still starting. All clients' keys
    /// for it join this request's queue on the pane's node.
    RequestHold { request: String, pane: String },
    /// The engine's answer for the creation named its pane.
    RequestResolve { request: String, pane: String },
    /// The creation made no pane the keys may follow.
    RequestDiscard { request: String, reason: String },
    /// A paste is being prepared for the pane: keys for it wait behind it.
    AttachmentHold { pane: String, intent: String },
    /// The paste is being cancelled: keys for the pane are refused until it
    /// is released.
    AttachmentRefuse { intent: String },
    /// The paste is ready: paste each shell-quoted path to the session of
    /// `generation`, a space after each, then write the keys held behind
    /// them. The pane's holder wraps each path in bracketed paste only when
    /// the program turned that mode on, which only it can know.
    AttachmentDeliver {
        intent: String,
        generation: u64,
        paths: Vec<String>,
    },
    /// The paste ended without being written: drop the keys held behind it.
    AttachmentRelease { intent: String },
    /// Report when the pane's next frame reaches the screen. A node keeps
    /// at most [`MAX_FRAME_WATCHES`] of them, apart from its panes.
    WatchFrame { pane: String },
    /// Whether the core has a screen of its own that draws this node's
    /// panes, for a node that draws them on its own screens (PRD
    /// core-host-node-remote-core D-06): while it has none, the node's pane
    /// output stays on the node, and when one arrives every pane it holds
    /// is sent again whole.
    Mirror { on: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct GridSize {
    pub rows: u16,
    pub cols: u16,
}

/// The attach state of one pane, as the screen shows it. Field values are
/// the ones `TerminalPaneSnapshot` has always carried.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PaneTerminalState {
    pub state: String,
    pub generation: u64,
    pub attempt: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_category: Option<String>,
    pub retry_decision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_attempt_at_unix_ms: Option<u64>,
}

/// What a node tells the core about its panes' terminals.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "report", rename_all = "snake_case")]
pub enum TerminalReport {
    /// A side-channel writer may now write, or its queued input was refused.
    InputPermit {
        ticket: u64,
        outcome: Result<(), InputPermitError>,
    },
    /// The pane's attach state changed.
    State {
        pane: String,
        #[serde(flatten)]
        state: PaneTerminalState,
    },
    /// The frame a [`TerminalControl::WatchFrame`] waited for.
    FrameShown { pane: String, at_unix_ms: u64 },
    /// The operator typed into the pane. `at_unix_ms` is when the last key
    /// this report covers was typed; `submitted` is whether an Enter was
    /// among them; `focus` is a key from the screen, which moves the
    /// keyboard to the pane.
    Input {
        pane: String,
        at_unix_ms: u64,
        submitted: bool,
        focus: bool,
    },
    /// Something the screen shows went wrong (`status.last_error`).
    Error {
        pane: String,
        kind: String,
        message: String,
    },
    /// A note for the core's diagnostic list.
    Note {
        pane: String,
        kind: String,
        message: String,
    },
    /// Keys held for a creation were discarded at the node (its cap).
    RequestDiscarded { request: String, reason: String },
    /// A key could not join the paste's held input.
    AttachmentInput {
        intent: String,
        outcome: AttachmentInputOutcome,
        bytes: usize,
    },
    /// The paste was written (`written`), or the session could not take it.
    AttachmentDelivered { intent: String, written: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentInputOutcome {
    /// The held input reached its cap.
    Limit,
    /// The paste is being cancelled.
    Cancelling,
}

/// Where a screen's key goes: a pane, or a creation whose pane the engine has not
/// named yet.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyTarget {
    Pane(String),
    Request(String),
}

/// What travels down a device link for its terminals, one JSON line
/// [`TerminalLine`] that takes no call slot.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TerminalDown {
    Control {
        control: TerminalControl,
    },
    InputPermit {
        ticket: u64,
        pane: String,
        bytes: usize,
    },
    Key {
        target: KeyTarget,
        data: String,
        typed_at_unix_ms: u64,
        /// The text was pasted: the pane's holder wraps it for the program's
        /// paste mode when it writes it ([`TerminalNode::type_into`]).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        paste: bool,
    },
    View {
        pane: String,
        size: GridSize,
        new_view: bool,
    },
    Redraw {
        pane: String,
    },
}

/// What travels up a device link from its terminals, one JSON line
/// [`TerminalLine`] beside the link's answers and events.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TerminalUp {
    Output(TerminalOutput),
    /// The pane is gone: a node that drew it from a core's relay forgets
    /// what it kept of it (PRD core-host-node-remote-core D-20).
    Forget {
        pane: String,
    },
    Report {
        report: TerminalReport,
    },
    /// What a pane's program wrote to the clipboard, once, for the screen
    /// that looks at the pane: never kept for one that connects later.
    Clipboard(TerminalClipboard),
    /// A diagnostic record the device's terminal service wrote; the core's
    /// side files it with the device it came from, since a device's own log
    /// reaches no one.
    Diagnostic {
        record: serde_json::Value,
    },
}

/// Bytes as every terminal line and control carries them: base64.
pub fn encode_base64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The bytes a terminal line or control carries as base64.
pub fn decode_base64(value: &str) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(value)
        .map_err(|error| format!("base64 payload could not be decoded: {error}"))
}

/// One terminal line on a device link, either way: `{"terminal": …}`.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct TerminalLine<T> {
    pub terminal: T,
}

/// The prefix every terminal line starts with, so a link's reader can tell
/// one from an answer without parsing it.
pub const TERMINAL_LINE_PREFIX: &[u8] = b"{\"terminal\":";

/// One pane's output as it leaves a node.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct TerminalOutput {
    pub pane: String,
    /// Base64 of the bytes the screen writes.
    pub data: String,
    /// The bytes draw the whole screen (they start with a reset).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full: bool,
}

/// What one pane's program wrote to the clipboard (OSC 52), as it leaves a
/// node.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct TerminalClipboard {
    pub pane: String,
    /// Base64 of the text, at most [`hide_holder_protocol::MAX_CLIPBOARD`]
    /// bytes.
    pub data: String,
}

impl TerminalClipboard {
    pub fn new(pane: &str, text: &[u8]) -> Self {
        Self {
            pane: pane.to_owned(),
            data: encode_base64(text),
        }
    }

    /// The text, or why it is refused: a line from another machine's node
    /// is held to the bound a holder keeps.
    pub fn text(&self) -> Result<Vec<u8>, String> {
        let most = hide_holder_protocol::MAX_CLIPBOARD;
        if self.data.len() > most.div_ceil(3) * 4 {
            return Err(format!("a clipboard write past {most} bytes"));
        }
        let text = decode_base64(&self.data)?;
        if text.len() > most {
            return Err(format!("a clipboard write past {most} bytes"));
        }
        Ok(text)
    }
}

/// A side-channel input's permission, not acknowledgment that bytes were written.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputPermitError {
    Discarded,
    Unavailable,
    Asleep,
    Limit,
}

pub type InputPermitReply = Box<dyn FnOnce(Result<(), InputPermitError>) + Send>;

/// How long a node holds an input permit that waits behind its creation
/// holder, and so how long its caller waits for the answer.
pub const INPUT_PERMIT_MAX_WAIT: std::time::Duration = std::time::Duration::from_secs(35);

/// Asks `terminals` for room for `bytes` of input to `pane` and waits for
/// the answer; one that does not come within [`INPUT_PERMIT_MAX_WAIT`] is
/// `Unavailable`.
pub fn wait_for_input_permit(
    terminals: &dyn TerminalNode,
    pane: &str,
    bytes: usize,
) -> Result<(), InputPermitError> {
    let (reply, result) = std::sync::mpsc::channel();
    terminals.input_permit(
        pane,
        bytes,
        Box::new(move |outcome| {
            let _ = reply.send(outcome);
        }),
    );
    result
        .recv_timeout(INPUT_PERMIT_MAX_WAIT)
        .unwrap_or(Err(InputPermitError::Unavailable))
}

/// A node's terminals, as a screen and the core reach them. Every method
/// returns at once: work that waits runs on the node's own threads.
pub trait TerminalNode: Send + Sync {
    fn control(&self, control: TerminalControl);

    /// Waits behind this node's creation holder without attaching or focusing.
    /// The caller writes only after success, and acknowledges after its write.
    /// Implementations invoke the callback once, including on shutdown.
    fn input_permit(&self, _pane: &str, _bytes: usize, reply: InputPermitReply) {
        reply(Err(InputPermitError::Unavailable));
    }

    /// What a screen typed into a pane at `typed_at_unix_ms`: keys, or text
    /// it pasted. A paste goes to the pane's holder as a paste, which the
    /// holder wraps in bracketed paste only when the program turned that mode
    /// on: a screen draws from fragments that never carry the mode, so it
    /// cannot know (with-hide/hide issue 2952). Input the node cannot take is
    /// reported, never written elsewhere.
    fn type_into(&self, target: KeyTarget, input: ScreenInput, typed_at_unix_ms: u64);

    /// Hands `text` to the node of a guest's `pane` on this machine to type
    /// as a prompt for its `agent` (the agent's kind, empty when none is
    /// known), then Enter once the prompt's gap has passed, as one
    /// submission ([`crate::prompt`]): a `hide pane send` with text and
    /// Enter into a pane no engine of this machine's core holds. False when
    /// nothing here took it: only a guest's tap does, since a pane of an
    /// engine is typed into through it.
    fn type_prompt(&self, _pane: &str, _agent: &str, _text: Vec<u8>) -> bool {
        false
    }

    /// The grid the screen draws the pane at; `new_view` is a view that has
    /// nothing drawn yet and needs a full frame.
    fn view(&self, pane: &str, size: GridSize, new_view: bool);

    /// A reader lost the pane's output: draw it again from a full frame.
    fn redraw(&self, pane: &str);
}

/// What a screen typed into a pane ([`TerminalNode::type_into`]): keys
/// already encoded, or pasted text, its line breaks carriage returns as a
/// terminal sends them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScreenInput {
    Keys(Vec<u8>),
    Paste(Vec<u8>),
}

impl ScreenInput {
    /// Its bytes, which a cap counts.
    pub fn len(&self) -> usize {
        match self {
            Self::Keys(bytes) | Self::Paste(bytes) => bytes.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Where a node's reports go: the core, for this machine's node, or the
/// device link, for a device's. A node reports under its own lock, so a
/// sink must take the report at once and never call the node back.
pub trait ReportSink: Send + Sync {
    fn report(&self, report: TerminalReport);
}

/// Every node's terminals behind one [`TerminalNode`], as the core and the
/// screen reach them: this machine's panes by their own ids, a device's by
/// the ids the core scopes to it ([`crate::address::PaneAddress`]).
pub trait TerminalRoutes: TerminalNode {
    /// The device's node took its link: its panes' terminals go there.
    fn install_device(&self, device: &str, node: Arc<dyn TerminalNode>);
    /// The device's link ended or the device was removed: its panes have no
    /// terminal until a link is installed again.
    fn remove_device(&self, device: &str);
    /// The device's link is up but carries no terminals, for `reason` (its
    /// node speaks an older protocol, or its terminal service did not
    /// start): its panes say so until a link with terminals is installed.
    fn terminals_unstarted(&self, device: &str, reason: &str);
    /// The core moved the keyboard, or the operator chose where it is: no key
    /// typed before now says where it is any more. Called under the core's
    /// lock, and a screen sends its next key only once its move was taken, so
    /// a key [`TerminalRoutes::typed_since_move`] answers for is a later one.
    fn keyboard_moved(&self);
    /// Whether the last key a screen typed since the keyboard last moved
    /// went to `pane`. A node's word that a key moved the keyboard
    /// ([`TerminalReport::Input`]) can reach the core after a later move, so
    /// this, not when the word arrives, says which of the two came last.
    fn typed_since_move(&self, pane: &str) -> bool;
}

impl TerminalReport {
    /// The pane the report is about, for the reports that name one.
    pub fn pane_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::State { pane, .. }
            | Self::FrameShown { pane, .. }
            | Self::Input { pane, .. }
            | Self::Error { pane, .. }
            | Self::Note { pane, .. } => Some(pane),
            Self::InputPermit { .. }
            | Self::RequestDiscarded { .. }
            | Self::AttachmentInput { .. }
            | Self::AttachmentDelivered { .. } => None,
        }
    }

    /// Whether the two reports are about the same subject: a pane's state,
    /// shown frame or keys, one kind of a pane's error or note,
    /// a creation's discard, or a paste's refused input or result. Of two
    /// waiting about one subject, the later says what its reader still
    /// needs ([`TerminalReport::superseded_by`]); a queue past its cap keeps
    /// one, so it loses no state and grows only by new subjects.
    pub fn same_subject(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::InputPermit { ticket: a, .. }, Self::InputPermit { ticket: b, .. }) => a == b,
            (Self::State { pane: a, .. }, Self::State { pane: b, .. })
            | (Self::FrameShown { pane: a, .. }, Self::FrameShown { pane: b, .. })
            | (Self::Input { pane: a, .. }, Self::Input { pane: b, .. })
            | (
                Self::RequestDiscarded { request: a, .. },
                Self::RequestDiscarded { request: b, .. },
            )
            | (Self::AttachmentInput { intent: a, .. }, Self::AttachmentInput { intent: b, .. })
            | (
                Self::AttachmentDelivered { intent: a, .. },
                Self::AttachmentDelivered { intent: b, .. },
            ) => a == b,
            (
                Self::Error {
                    pane: a, kind: k, ..
                },
                Self::Error {
                    pane: b, kind: l, ..
                },
            )
            | (
                Self::Note {
                    pane: a, kind: k, ..
                },
                Self::Note {
                    pane: b, kind: l, ..
                },
            ) => a == b && k == l,
            _ => false,
        }
    }

    /// `later`, about this report's subject, in its place, and whether it
    /// waits where this one did rather than where `later` arrived. Keys fold
    /// in what the earlier ones said (a submit, a focus move) and keep the
    /// earlier place unless the later key moves the keyboard, so the
    /// keyboard still ends in the pane typed into last; a refused paste's
    /// bytes add up; every other report's latest word is the state, applied
    /// after what arrived before it.
    pub fn superseded_by(self, later: Self) -> (Self, bool) {
        match (self, later) {
            (
                Self::Input {
                    submitted: submitted_before,
                    focus: focus_before,
                    ..
                },
                Self::Input {
                    pane,
                    at_unix_ms,
                    submitted,
                    focus,
                },
            ) => (
                Self::Input {
                    pane,
                    at_unix_ms,
                    submitted: submitted || submitted_before,
                    focus: focus || focus_before,
                },
                !focus,
            ),
            (
                Self::AttachmentInput {
                    bytes: bytes_before,
                    ..
                },
                Self::AttachmentInput {
                    intent,
                    outcome,
                    bytes,
                },
            ) => (
                Self::AttachmentInput {
                    intent,
                    outcome,
                    bytes: bytes.saturating_add(bytes_before),
                },
                false,
            ),
            (_, later) => (later, false),
        }
    }
}

impl TerminalControl {
    /// The pane the control is about, for the controls that name one.
    pub fn pane_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Attach { pane, .. }
            | Self::Release { pane, .. }
            | Self::Forget { pane }
            | Self::Closing { pane, .. }
            | Self::Resize { pane, .. }
            | Self::Scroll { pane, .. }
            | Self::Mouse { pane, .. }
            | Self::Asleep { pane, .. }
            | Self::AttachmentHold { pane, .. }
            | Self::WatchFrame { pane } => Some(pane),
            Self::Shown { .. }
            | Self::Focus { .. }
            | Self::RequestOpen { .. }
            | Self::RequestHold { .. }
            | Self::RequestResolve { .. }
            | Self::RequestDiscard { .. }
            | Self::AttachmentRefuse { .. }
            | Self::AttachmentDeliver { .. }
            | Self::AttachmentRelease { .. }
            | Self::Mirror { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_line_names_its_operation_and_omits_absent_fields() {
        let line = serde_json::to_value(TerminalDown::Control {
            control: TerminalControl::Attach {
                pane: "w1:p1".into(),
                size: None,
                manual: false,
            },
        })
        .unwrap();
        assert_eq!(
            line,
            serde_json::json!({"kind": "control", "control": {"op": "attach", "pane": "w1:p1"}})
        );
    }

    #[test]
    fn a_state_report_flattens_the_pane_state() {
        let report = TerminalReport::State {
            pane: "w1:p1".into(),
            state: PaneTerminalState {
                state: "controlling".into(),
                generation: 3,
                attempt: 1,
                message: None,
                exit_category: None,
                retry_decision: "none".into(),
                last_attempt_at_unix_ms: None,
            },
        };
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["report"], "state");
        assert_eq!(value["state"], "controlling");
        assert_eq!(
            serde_json::from_value::<TerminalReport>(value).unwrap(),
            report
        );
    }
}
