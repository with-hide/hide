//! Who is told when the node refuses keys: its panes take keys from two
//! sides, the host's window through the tap and the guest's core through
//! the link, and a refusal goes to each side that may have a key in what
//! was refused (with-hide/hide issue 2710).
//!
//! A side is marked for a pane when it types into it, with no time: a key a
//! hold refuses is older than the hold age by definition, and a key told as
//! unconfirmed is told at the pane's next connection, so no window measured
//! from the refusal could find its typist. A refusal goes to every marked
//! side; with no mark the guest's core hears it, as before marks existed.
//! A notice clears no mark, since the node never says a key arrived and a
//! later refusal may be of a key typed before the first: the marks stay
//! while the pane lives and leave with it (the tap's live list) or by the
//! cap. A side that typed into the pane and whose keys all arrived hears
//! the other side's refusals there too: the accepted cost of never leaving
//! a typist untold.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use hide_host::serve::Terminals;
use hide_node::terminal::device::NodeTerminals;
use hide_node_link::terminal::{KeyTarget, TerminalControl, TerminalDown, TerminalLine};

use super::lock;
use super::tap::TapHub;

/// Panes whose marks are kept. Past it the pane typed into least recently
/// leaves, and a refusal for it later goes to the guest's core alone, as a
/// pane nobody marked does.
const TYPIST_PANES: usize = 256;

/// A guest's keys sent against a creation before its pane is named, kept
/// until the creation names it; past it the oldest leaves.
const TYPIST_REQUESTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// The host's window, through the tap.
    Host,
    /// The guest's core, through the link.
    Guest,
}

/// Which sides typed into each pane while it lives.
#[derive(Default)]
pub(super) struct Typists(Mutex<Marks>);

#[derive(Default)]
struct Marks {
    panes: HashMap<String, PaneMarks>,
    /// Creations the guest's core typed against before their pane existed.
    requests: VecDeque<String>,
    typed: u64,
}

struct PaneMarks {
    sides: [bool; 2],
    /// When it was typed into last, by the count of keys marked.
    last: u64,
}

/// The sides a refusal goes to.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Told {
    pub(super) host: bool,
    pub(super) guest: bool,
}

impl Typists {
    pub(super) fn typed(&self, pane: &str, side: Side) {
        let mut marks = lock(&self.0);
        marks.typed += 1;
        let last = marks.typed;
        if !marks.panes.contains_key(pane) && marks.panes.len() >= TYPIST_PANES {
            let oldest = marks
                .panes
                .iter()
                .min_by_key(|(_, pane)| pane.last)
                .map(|(name, _)| name.clone());
            if let Some(oldest) = oldest {
                marks.panes.remove(&oldest);
            }
        }
        let entry = marks.panes.entry(pane.to_owned()).or_insert(PaneMarks {
            sides: [false; 2],
            last,
        });
        entry.sides[side as usize] = true;
        entry.last = last;
    }

    /// The guest's core typed against a creation whose pane is not named
    /// yet.
    fn requested(&self, request: &str) {
        let mut marks = lock(&self.0);
        if marks.requests.iter().any(|known| known == request) {
            return;
        }
        if marks.requests.len() >= TYPIST_REQUESTS {
            marks.requests.pop_front();
        }
        marks.requests.push_back(request.to_owned());
    }

    /// A creation named its pane: the guest's keys sent against it were
    /// typed into that pane.
    fn request_named(&self, request: &str, pane: &str) {
        let known = {
            let mut marks = lock(&self.0);
            let at = marks.requests.iter().position(|known| known == request);
            at.and_then(|at| marks.requests.remove(at)).is_some()
        };
        if known {
            self.typed(pane, Side::Guest);
        }
    }

    /// The pane ended: its marks go.
    pub(super) fn forget(&self, pane: &str) {
        lock(&self.0).panes.remove(pane);
    }

    /// The sides a refusal for `pane` goes to: each marked side, and the
    /// guest's core when the host is not marked. The marks stay.
    pub(super) fn refused(&self, pane: &str) -> Told {
        let sides = lock(&self.0)
            .panes
            .get(pane)
            .map_or([false; 2], |marks| marks.sides);
        let host = sides[Side::Host as usize];
        Told {
            host,
            guest: sides[Side::Guest as usize] || !host,
        }
    }
}

/// The node's terminals as the guest's link serves them, the guest's keys
/// marked on their way in; refusals are routed by the tap's
/// [`hide_node::terminal::OutputSink::key_refused`], with or without this
/// link.
pub(super) struct GuestTerminals {
    pub(super) node: Arc<NodeTerminals>,
    pub(super) hub: Arc<TapHub>,
}

impl Terminals for GuestTerminals {
    fn installation(&self) -> &hide_host::kit::Installation {
        self.node.installation()
    }

    fn start_holders(&self) -> Result<Arc<dyn hide_node_link::holders::PaneHolders>, String> {
        self.node.start_holders()
    }

    fn line(&self, line: &[u8]) {
        match typed_by_guest(line) {
            Some(Typed::Pane(pane)) => self.hub.typists.typed(&pane, Side::Guest),
            Some(Typed::Request(request)) => self.hub.typists.requested(&request),
            Some(Typed::Named { request, pane }) => self.hub.typists.request_named(&request, &pane),
            None => {}
        }
        self.node.line(line);
    }

    fn next_up(&self) -> Option<Vec<u8>> {
        self.node.next_up()
    }

    fn stop(&self) {
        self.node.stop();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Typed {
    Pane(String),
    Request(String),
    /// A creation the guest typed against named its pane.
    Named {
        request: String,
        pane: String,
    },
}

/// What a guest's down line says about who typed where; only a key line or
/// a creation's naming of its pane is parsed.
fn typed_by_guest(line: &[u8]) -> Option<Typed> {
    if !contains(line, br#""kind":"key""#)
        && !contains(line, b"request_hold")
        && !contains(line, b"request_resolve")
    {
        return None;
    }
    match serde_json::from_slice::<TerminalLine<TerminalDown>>(line)
        .ok()?
        .terminal
    {
        TerminalDown::Key {
            target: KeyTarget::Pane(pane),
            ..
        } => Some(Typed::Pane(pane)),
        TerminalDown::Key {
            target: KeyTarget::Request(request),
            ..
        } => Some(Typed::Request(request)),
        TerminalDown::Control {
            control:
                TerminalControl::RequestHold { request, pane }
                | TerminalControl::RequestResolve { request, pane },
        } => Some(Typed::Named { request, pane }),
        _ => None,
    }
}

fn contains(line: &[u8], needle: &[u8]) -> bool {
    line.windows(needle.len()).any(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(host: bool, guest: bool) -> Told {
        Told { host, guest }
    }

    /// The order a review raised: the host's key held, then the guest's
    /// key, then the host's hold ends in a refusal: both are told, however
    /// long the hold waited.
    #[test]
    fn a_refusal_goes_to_every_side_that_has_typed_into_the_pane() {
        let typists = Typists::default();
        typists.typed("w1:p1", Side::Host);
        typists.typed("w1:p1", Side::Guest);
        assert_eq!(typists.refused("w1:p1"), told(true, true));
    }

    /// Two host keys held, the first refused and told, the second refused
    /// later: the host is told again, since a notice clears no mark; the
    /// marks leave with the pane.
    #[test]
    fn a_later_refusal_on_the_same_pane_is_told_again() {
        let typists = Typists::default();
        typists.typed("w1:p1", Side::Host);
        typists.typed("w1:p1", Side::Host);
        assert_eq!(typists.refused("w1:p1"), told(true, false));
        assert_eq!(typists.refused("w1:p1"), told(true, false));
        typists.forget("w1:p1");
        assert_eq!(typists.refused("w1:p1"), told(false, true));
    }

    /// The host alone typed: only the host is told; a pane nobody marked is
    /// the guest's core's, as before marks existed.
    #[test]
    fn a_refusal_of_the_hosts_keys_alone_goes_to_the_host_alone() {
        let typists = Typists::default();
        typists.typed("w1:p1", Side::Host);
        assert_eq!(typists.refused("w1:p1"), told(true, false));
        assert_eq!(typists.refused("w9:p9"), told(false, true));
    }

    /// A guest's key sent against a creation marks the pane the creation
    /// names, so a refusal there reaches the guest even when the host typed
    /// into it too.
    #[test]
    fn a_guests_key_for_a_creation_marks_the_pane_it_names() {
        let typists = Typists::default();
        let key = serde_json::to_vec(&TerminalLine {
            terminal: TerminalDown::Key {
                target: KeyTarget::Request("r1".into()),
                data: "bHM=".into(),
                typed_at_unix_ms: 1,
                paste: false,
            },
        })
        .unwrap();
        let named = serde_json::to_vec(&TerminalLine {
            terminal: TerminalDown::Control {
                control: TerminalControl::RequestResolve {
                    request: "r1".into(),
                    pane: "w1:p7".into(),
                },
            },
        })
        .unwrap();
        assert_eq!(typed_by_guest(&key), Some(Typed::Request("r1".into())));
        typists.requested("r1");
        typists.typed("w1:p7", Side::Host);
        let Some(Typed::Named { request, pane }) = typed_by_guest(&named) else {
            panic!("the creation's naming was not read");
        };
        typists.request_named(&request, &pane);
        assert_eq!(typists.refused("w1:p7"), told(true, true));
    }

    /// The map counts panes. Past the cap, the pane typed into least
    /// recently leaves, and a refusal for it later goes to the guest's core
    /// alone; the pane just typed into is always kept.
    #[test]
    fn past_the_cap_the_pane_typed_into_least_recently_leaves() {
        let typists = Typists::default();
        for pane in 0..TYPIST_PANES {
            typists.typed(&format!("w1:p{pane}"), Side::Host);
        }
        typists.typed("w2:p1", Side::Host);
        assert_eq!(lock(&typists.0).panes.len(), TYPIST_PANES);
        assert_eq!(typists.refused("w1:p0"), told(false, true));
        assert_eq!(typists.refused("w2:p1"), told(true, false));
        assert_eq!(typists.refused("w1:p1"), told(true, false));
        assert_eq!(lock(&typists.0).panes.len(), TYPIST_PANES);
    }

    /// Only key lines and a creation's naming are read; any other line
    /// passes unread.
    #[test]
    fn only_key_lines_and_a_creations_naming_are_read() {
        let key = serde_json::to_vec(&TerminalLine {
            terminal: TerminalDown::Key {
                target: KeyTarget::Pane("w1:p1".into()),
                data: "bHM=".into(),
                typed_at_unix_ms: 1,
                paste: false,
            },
        })
        .unwrap();
        assert_eq!(typed_by_guest(&key), Some(Typed::Pane("w1:p1".into())));
        let release = serde_json::to_vec(&TerminalLine {
            terminal: TerminalDown::Control {
                control: TerminalControl::Release {
                    pane: "w1:p1".into(),
                    message: String::new(),
                },
            },
        })
        .unwrap();
        assert_eq!(typed_by_guest(&release), None);
    }
}
