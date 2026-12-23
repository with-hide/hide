//! What this core does with an event of its node on another machine (PRD
//! device-connect-iroh D-54, D-66, B12).
//!
//! The node keeps what a pane sent while this core was away and sends it
//! once this core names its place ([`crate::peer_dial`]); each event is
//! recorded durably and acknowledged before it comes here
//! (`hide_peer::inbox`). An event is a letter a pane's agent sent: it is
//! run as the command that agent would have run had this core been there,
//! and the letter's intent makes a second run the same letter.
//!
//! The node proved the terminal the letter was written in, and which agent
//! that is, is this core's knowledge (`Runtime::prepare_kept_letter`): the
//! letter is applied as that agent whether or not its pane still runs. One
//! nobody can take now comes back to its sender with why
//! (`hide_core::delivery::worker::KeptLetter`), and one the core's store
//! cannot write waits for as long as that lasts. A letter is given up only
//! when its sender is one this core never knew, whom nothing can tell.
//!
//! A pane's end and an agent's completion are not events of this build:
//! they reach the core as the node's state when its link is read again,
//! which is already the same however often it is read.

use std::sync::Arc;
use std::time::Duration;

use hide_core::delivery::worker::KeptLetter;
use hide_peer::inbox::Applied;
use hide_peer::protocol::event::Event;
use serde::Deserialize;

use crate::core::CoreHandle;

/// How long a recorded event waits for what the core may still learn: the
/// host's panes read again, for a letter of an agent the core registered
/// nowhere, or room for its recipient. A store that cannot be written is
/// waited for without an end.
pub const PANES_WITHIN: Duration = Duration::from_secs(60);
/// How often the core is asked again meanwhile.
pub const LOOK_AGAIN: Duration = Duration::from_millis(250);
/// How long the core has to take one letter.
const LETTER_WITHIN: Duration = Duration::from_secs(5);

/// What takes the events of this core's node on the machine `device`.
pub trait Events: Send + Sync {
    /// Applies one event. An event the core cannot apply yet is answered
    /// [`Applied::Later`] and tried again; `last` says its wait for what
    /// the core may still learn is over.
    fn apply(&self, device: &str, event: &Event, last: bool) -> Applied;
}

/// A letter as the node kept it (`crate::guest_node::away`).
#[derive(Deserialize)]
struct Letter {
    /// The pane that sent it, as the node names it.
    pane: String,
    /// The terminal the node proved its sender ran in.
    terminal: String,
    command: hide_core::delivery::Command,
}

pub struct Letters {
    core: Arc<CoreHandle>,
}

impl Letters {
    pub fn new(core: Arc<CoreHandle>) -> Self {
        Self { core }
    }

    /// Runs `letter` as its sender's own command, or says why it waits.
    fn send(&self, device: &str, letter: &Letter, last: bool) -> Result<(), String> {
        self.core
            .prepare_kept_letter(
                device,
                &letter.pane,
                &letter.terminal,
                letter.command.clone(),
            )?
            .run(LETTER_WITHIN, last)
            .map(drop)
    }
}

impl Events for Letters {
    fn apply(&self, device: &str, event: &Event, last: bool) -> Applied {
        if event.kind != "letter" {
            return Applied::Unappliable(format!("this build applies no {} event", event.kind));
        }
        let letter: Letter = match serde_json::from_value(event.body.clone()) {
            Ok(letter) => letter,
            Err(error) => return Applied::Unappliable(format!("unreadable letter: {error}")),
        };
        match self.send(device, &letter, last) {
            Ok(()) => Applied::Done,
            Err(code) if KeptLetter::waits(&code) || (code == "sender_unknown" && !last) => {
                Applied::Later
            }
            Err(code) => Applied::Unappliable(code),
        }
    }
}

#[cfg(test)]
mod tests {
    use hide_core::delivery::ledger::{Ledger, State};
    use hide_core::delivery::store;
    use serde_json::json;

    use super::*;

    /// A core whose ledger knows one agent, registered in terminal
    /// `terminal-1` on the machine `host`; its actor's session is the SHA-256
    /// of `native-1`, as the ledger checks.
    fn core(directory: &std::path::Path) -> (Letters, std::path::PathBuf) {
        let state = directory.join("state");
        hide_platform::fs::private::create_dir_all(&state).unwrap();
        let path = hide_kit::layout::delivery_store(&state);
        let ledger: Ledger = serde_json::from_value(json!({
            "version": 1, "next_id": 2, "letters": [], "watches": [],
            "agents": [{
                "id": "agent-1", "name": "worker", "machine": "host",
                "host_scope": "host", "native_machine": "host",
                "session": "native-1", "instance": "terminal-1",
                "pane": "remote:host:pane:w1:p1", "parent": null, "origin": null,
                "project": null, "terminal_id": "terminal-1", "ended": false,
                "actor": {
                    "pane_id": "remote:host:pane:w1:p1", "name": "worker",
                    "kind": "claude", "device_id": "host",
                    "session": "863db981267f9f83e6904972043eac07d0d5f0bac845d45c8995cb3505e14b30",
                },
            }],
        }))
        .unwrap();
        store::save(&path, &ledger).unwrap();
        let core = Arc::new(CoreHandle::bare(&state));
        (Letters::new(core), path)
    }

    fn letter(terminal: &str) -> Event {
        serde_json::from_value(json!({
            "v": 1, "outbox": "box", "seq": 1, "kind": "letter", "key": "w1:p1/done",
            "at_unix_ms": 7,
            "body": {"pane": "w1:p1", "terminal": terminal, "command": {
                "op": "send", "target": "nobody", "intent": "done", "body": "done",
                "kind": "report",
            }},
        }))
        .unwrap()
    }

    /// Every letter this machine's node answered `queued` ends for its
    /// sender: one nobody can take is done once it came back in the ledger,
    /// and only one whose sender the core never knew is given up, after its
    /// wait.
    #[test]
    fn a_queued_letter_is_given_up_only_when_the_core_never_knew_its_sender() {
        let directory = tempfile::tempdir().unwrap();
        let (letters, path) = core(directory.path());
        let known = letter("terminal-1");
        assert!(matches!(
            letters.apply("host", &known, false),
            Applied::Done
        ));
        let kept = store::load(&path).unwrap().letters;
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].state, State::NoRecipient);
        assert_eq!(kept[0].sender.name, "worker");

        let stranger = letter("terminal-9");
        assert!(matches!(
            letters.apply("host", &stranger, false),
            Applied::Later
        ));
        assert!(matches!(
            letters.apply("host", &stranger, true),
            Applied::Unappliable(_)
        ));
    }

    /// The core's own store failing says nothing of the letter: it was
    /// dropped after a minute of that, and waits now for as long as it lasts.
    #[test]
    fn a_queued_letter_waits_while_the_cores_store_cannot_be_read() {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("state");
        hide_platform::fs::private::create_dir_all(&state).unwrap();
        let path = hide_kit::layout::delivery_store(&state);
        std::fs::write(&path, b"not a store").unwrap();
        let letters = Letters::new(Arc::new(CoreHandle::bare(&state)));
        for last in [false, true] {
            assert!(matches!(
                letters.apply("host", &letter("terminal-1"), last),
                Applied::Later
            ));
        }
    }
}
