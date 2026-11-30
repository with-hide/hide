//! Who is told when the node refuses keys: its panes take keys from two
//! sides, the host's window through the tap and the guest's core through
//! the link, and a refusal goes to each side that may have a key in what
//! was refused (with-hide/hide issue 2710).
//!
//! A side may have a key there when it typed into the pane within the
//! oldest key a pane is given (`HELD_INPUT_MAX_AGE_MS`): a key older than
//! that is never among what a refusal names, so a side that typed an hour
//! ago is not told. When both typed within it both are told, one perhaps for
//! a key that arrived; a typist never told is the defect this removes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hide_host::serve::Terminals;
use hide_node::terminal::KEYS_NOT_SENT;
use hide_node::terminal::device::NodeTerminals;
use hide_node_link::terminal::{
    HELD_INPUT_MAX_AGE_MS, KeyTarget, TerminalDown, TerminalLine, TerminalReport, TerminalUp,
};
use serde_json::json;

use super::tap::TapHub;
use super::{lock, record};

/// Panes whose typists are remembered. Past it, panes whose typing is all
/// older than the hold age are forgotten first; a pane that still finds no
/// room is not remembered, and a refusal for it, with no known typist,
/// goes to the log.
const TYPIST_PANES: usize = 256;

const IN_DOUBT: Duration = Duration::from_millis(HELD_INPUT_MAX_AGE_MS);

/// What every kind of [`KEYS_NOT_SENT`] starts with: an up line without it
/// is passed on unparsed. A filter only; the decision is the parsed kind
/// against the list, and a test holds every kind of the list to start with
/// it.
const KEY_REFUSAL_MARK: &[u8] = b"terminal.input_";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// The host's window, through the tap.
    Host,
    /// The guest's core, through the link.
    Guest,
}

/// When each side last typed into each pane.
#[derive(Default)]
pub(super) struct Typists(Mutex<HashMap<String, [Option<Instant>; 2]>>);

/// The sides a refusal goes to.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Told {
    pub(super) host: bool,
    pub(super) guest: bool,
}

impl Typists {
    pub(super) fn typed(&self, pane: &str, side: Side, now: Instant) {
        let mut panes = lock(&self.0);
        if !panes.contains_key(pane) && panes.len() >= TYPIST_PANES {
            panes.retain(|_, sides| {
                sides
                    .iter()
                    .flatten()
                    .any(|at| now.saturating_duration_since(*at) < IN_DOUBT)
            });
            if panes.len() >= TYPIST_PANES {
                return;
            }
        }
        panes.entry(pane.to_owned()).or_default()[side as usize] = Some(now);
    }

    /// The sides that typed into `pane` within the hold age.
    pub(super) fn told(&self, pane: &str, now: Instant) -> Told {
        let panes = lock(&self.0);
        let recent = |side: Side| {
            panes
                .get(pane)
                .and_then(|sides| sides[side as usize])
                .is_some_and(|at| now.saturating_duration_since(at) < IN_DOUBT)
        };
        Told {
            host: recent(Side::Host),
            guest: recent(Side::Guest),
        }
    }
}

/// The node's terminals as the guest's link serves them: the guest's keys
/// noted on their way in, and each key refusal on its way up sent to the
/// sides that typed (the host's through the tap).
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
        if let Some(pane) = key_pane(line) {
            self.hub.typists.typed(&pane, Side::Guest, Instant::now());
        }
        self.node.line(line);
    }

    fn next_up(&self) -> Option<Vec<u8>> {
        loop {
            let line = self.node.next_up()?;
            let Some((pane, kind)) = key_refusal(&line) else {
                return Some(line);
            };
            let told = self.hub.typists.told(&pane, Instant::now());
            if told.host {
                self.hub.refused_to_host(&pane, kind);
            }
            if told.guest {
                return Some(line);
            }
            if told == Told::default() {
                // No side typed into the pane within the hold age, or the
                // pane is past what the map remembers.
                record(
                    "guest_node.refusal_untold",
                    json!({"pane": pane, "refusal": kind}),
                );
            }
        }
    }

    fn stop(&self) {
        self.node.stop();
    }
}

/// The pane a guest's key line types into; only a key line is parsed.
fn key_pane(line: &[u8]) -> Option<String> {
    if !contains(line, br#""kind":"key""#) {
        return None;
    }
    match serde_json::from_slice::<TerminalLine<TerminalDown>>(line)
        .ok()?
        .terminal
    {
        TerminalDown::Key {
            target: KeyTarget::Pane(pane),
            ..
        } => Some(pane),
        _ => None,
    }
}

/// The pane and kind of a key refusal on its way up; only a line naming one
/// is parsed.
fn key_refusal(line: &[u8]) -> Option<(String, &'static str)> {
    if !contains(line, KEY_REFUSAL_MARK) {
        return None;
    }
    let TerminalUp::Report {
        report: TerminalReport::Error { pane, kind, .. },
    } = serde_json::from_slice::<TerminalLine<TerminalUp>>(line)
        .ok()?
        .terminal
    else {
        return None;
    };
    let known = KEYS_NOT_SENT.iter().find(|known| **known == kind)?;
    Some((pane, known))
}

fn contains(line: &[u8], needle: &[u8]) -> bool {
    line.windows(needle.len()).any(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The order a review raised: the host's key held, then the guest's
    /// key, then the host's hold ends in a refusal: the host is told, and the
    /// guest too, since both typed within the hold age.
    #[test]
    fn a_refusal_goes_to_each_side_that_typed_within_the_hold_age() {
        let typists = Typists::default();
        let start = Instant::now();
        typists.typed("w1:p1", Side::Host, start);
        typists.typed("w1:p1", Side::Guest, start + Duration::from_millis(100));
        let refused = start + Duration::from_millis(200);
        assert_eq!(
            typists.told("w1:p1", refused),
            Told {
                host: true,
                guest: true
            }
        );
        // Past the hold age of the host's key, only the guest's is left.
        let later = start + IN_DOUBT + Duration::from_millis(50);
        assert_eq!(
            typists.told("w1:p1", later),
            Told {
                host: false,
                guest: true
            }
        );
        assert_eq!(typists.told("w9:p9", refused), Told::default());
    }

    /// The host alone typed: only the host is told.
    #[test]
    fn a_refusal_of_the_hosts_keys_alone_goes_to_the_host_alone() {
        let typists = Typists::default();
        let now = Instant::now();
        typists.typed("w1:p1", Side::Host, now);
        assert_eq!(
            typists.told("w1:p1", now),
            Told {
                host: true,
                guest: false
            }
        );
    }

    /// Every kind of the one list passes the up lines' filter, so a kind
    /// added to the list is never passed on unread.
    #[test]
    fn every_key_refusal_kind_passes_the_filter() {
        for kind in KEYS_NOT_SENT {
            assert!(kind.as_bytes().starts_with(KEY_REFUSAL_MARK), "{kind}");
        }
    }

    /// The map counts panes. Past the cap, panes whose typing is all older
    /// than the hold age are forgotten first; a pane that still finds no
    /// room is not remembered, and a refusal for it is told to no side,
    /// which sends it to the log.
    #[test]
    fn the_typists_kept_stay_within_the_cap() {
        let typists = Typists::default();
        let start = Instant::now();
        for pane in 0..TYPIST_PANES {
            typists.typed(&format!("w1:p{pane}"), Side::Host, start);
        }
        typists.typed("w2:p1", Side::Host, start);
        assert_eq!(
            typists.told("w2:p1", start),
            Told::default(),
            "a pane the full map does not hold is told to no side: the log"
        );
        let later = start + IN_DOUBT;
        typists.typed("w2:p1", Side::Host, later);
        assert!(typists.told("w2:p1", later).host);
        assert!(lock(&typists.0).len() <= TYPIST_PANES);
    }

    /// Only key lines and key refusals are read; a key refusal names its
    /// pane and kind, and another error passes as it came.
    #[test]
    fn key_lines_and_key_refusals_are_read_from_the_link() {
        let key = serde_json::to_vec(&TerminalLine {
            terminal: TerminalDown::Key {
                target: KeyTarget::Pane("w1:p1".into()),
                data: "bHM=".into(),
                typed_at_unix_ms: 1,
                paste: false,
            },
        })
        .unwrap();
        assert_eq!(key_pane(&key).as_deref(), Some("w1:p1"));
        let refusal = |kind: &str| {
            serde_json::to_vec(&TerminalLine {
                terminal: TerminalUp::Report {
                    report: TerminalReport::Error {
                        pane: "w1:p1".into(),
                        kind: kind.into(),
                        message: "m".into(),
                    },
                },
            })
            .unwrap()
        };
        assert_eq!(
            key_refusal(&refusal("terminal.input_discarded")),
            Some(("w1:p1".to_owned(), "terminal.input_discarded"))
        );
        assert_eq!(
            key_refusal(&refusal("terminal.input_request_invalid")),
            None
        );
        assert_eq!(key_refusal(&refusal("terminal.write_failed")), None);
    }
}
