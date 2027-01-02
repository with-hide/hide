//! What this machine's windows showed with nobody there (operator decision
//! 2026-12-31).
//!
//! What ends in front is read as it comes, since a window shows it. Whether
//! someone sits there is the desktop host's to say (`computer_use`, summed
//! by hided over every host of this machine: ten minutes with no input, a
//! lock or a sleep). While nobody does, this machine's windows look at
//! nothing (`LookInputs::own_looks`), so what ends then is news. What ended
//! before that and after the last input was read by an empty chair: that
//! read is taken back, and the row stands and rings as if it had never been
//! in front. A host that cannot tell an idle computer says someone is there,
//! and so does a machine with no host, as before.

use super::*;
use crate::agent_state::ReadRecordChange;
use crate::desk::thread_store::ReadState;
use crate::model::PaneReadRecord;

/// The reads one pane or thread keeps, newest last. An input confirms every
/// one before it, and few turns end between two inputs, so past it the
/// oldest goes and stays read.
const MAX_KEPT: usize = 8;

/// A read a window's look made, until an input or the computer's leaving
/// settles it.
#[derive(Debug)]
struct Kept<T> {
    at_unix_ms: u64,
    /// What stood before it.
    before: T,
}

/// Each pane's and each thread's reads since the computer was last in use.
#[derive(Debug, Default)]
pub(super) struct UnseenReads {
    panes: BTreeMap<String, Vec<Kept<Option<PaneReadRecord>>>>,
    threads: BTreeMap<u64, Vec<Kept<ReadState>>>,
    /// What the computer's going or coming back says of them, until the
    /// selection it came in completes.
    settles: Option<Settles>,
}

/// What becomes of the reads kept so far.
#[derive(Debug)]
enum Settles {
    /// Someone made them, or nobody can say.
    Seen,
    /// Nobody made the ones since this input.
    Unseen { input: u64 },
}

impl UnseenReads {
    /// A phone looks at `panes` and `threads`, whose reads are its too.
    pub(super) fn seen(&mut self, panes: &BTreeSet<String>, threads: &BTreeSet<u64>) {
        self.panes.retain(|pane, _| !panes.contains(pane));
        self.threads.retain(|thread, _| !threads.contains(thread));
    }
}

fn keep<T>(kept: &mut Vec<Kept<T>>, before: T) {
    if kept.len() == MAX_KEPT {
        kept.remove(0);
    }
    kept.push(Kept {
        at_unix_ms: crate::links::now_ms(),
        before,
    });
}

/// The reads of `kept` made after `input`, by what stood before each.
fn since_input<T>(kept: Vec<Kept<T>>, input: u64) -> impl Iterator<Item = T> {
    kept.into_iter()
        .filter(move |read| read.at_unix_ms > input)
        .map(|read| read.before)
}

impl Runtime {
    /// Whether someone sits at this machine now, as its desktop hosts say,
    /// and when they last saw an input. Outside a selection this is one by
    /// itself and reads at once; answers whether that moved a row.
    pub(in crate::runtime) fn set_computer_use(
        &mut self,
        in_use: bool,
        last_input_unix_ms: Option<u64>,
    ) -> bool {
        if self.look.away != in_use {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "look.computer_use", "in_use": in_use,
        }));
        // Coming back is an input: it sees what the windows show now.
        let settles = match last_input_unix_ms.filter(|_| !in_use) {
            Some(input) => Settles::Unseen { input },
            None => Settles::Seen,
        };
        self.change_look(|runtime| {
            runtime.look.away = !in_use;
            runtime.look.unseen.settles = Some(settles);
        })
        .1
    }

    /// Settles the reads kept before the computer was left or taken up again,
    /// once the rows were read with the look that leaves
    /// (`Runtime::follow_operator_look`): read back any earlier, a row still
    /// looked at would be read again at once. Whether that moved a row.
    pub(super) fn settle_unseen(&mut self) -> bool {
        match self.look.unseen.settles.take() {
            None => false,
            Some(Settles::Seen) => {
                self.look.unseen = UnseenReads::default();
                false
            }
            Some(Settles::Unseen { input }) => self.take_back_unseen(input),
        }
    }

    /// Keeps what stood before each read among `changes` that this
    /// machine's windows alone made.
    pub(in crate::runtime) fn keep_unseen_reads(&mut self, changes: &[ReadRecordChange]) {
        for change in changes {
            if let Some(before) = &change.before
                && self.windows_alone_look_at(&change.pane_id)
            {
                let kept = self.look.unseen.panes.entry(change.pane_id.clone());
                keep(kept.or_default(), before.0.clone());
            }
        }
    }

    /// Whether `pane` is looked at now, and by no more than this machine's
    /// windows: neither by a phone nor in another machine's view.
    fn windows_alone_look_at(&self, pane: &str) -> bool {
        if self.look.phones.contains(pane)
            || self.look.chosen != LookScreen::Own && !self.look.shown_there.contains(pane)
        {
            return false;
        }
        self.read_look.holds(pane) || self.reading_look().holds(pane)
    }

    /// The same for thread `thread`, read where thread `shown` shows: itself,
    /// or the room that holds its bot's answer.
    pub(in crate::runtime) fn keep_unseen_thread_read(
        &mut self,
        thread: u64,
        shown: u64,
        before: ReadState,
    ) {
        if self.look.shown_threads.contains(&shown)
            && self.look.views.is_empty()
            && !self.look.phone_threads.contains(&shown)
        {
            keep(self.look.unseen.threads.entry(thread).or_default(), before);
        }
    }

    /// Takes back each read an empty chair made since `input`.
    fn take_back_unseen(&mut self, input: u64) -> bool {
        let UnseenReads { panes, threads, .. } = std::mem::take(&mut self.look.unseen);
        let mut taken = Vec::new();
        for (pane, kept) in panes {
            let Some(before) = since_input(kept, input).next() else {
                continue;
            };
            let stands = self
                .session_rows()
                .find(|row| row.pane_id == pane)
                .map(crate::agent_state::agent_turn::stands_since);
            let records = &mut self.snapshot.ui_state.pane_read_records;
            // A row that stands elsewhere than where it was read went on.
            let read = records.get(&pane).map(|record| record.turn_since);
            if stands.is_none() || stands != read {
                continue;
            }
            match before {
                Some(before) => records.insert(pane.clone(), before),
                None => records.remove(&pane),
            };
            taken.push(pane);
        }
        let threads = threads.into_iter().filter_map(|(thread, kept)| {
            let mut reads: Vec<ReadState> = since_input(kept, input).collect();
            let last = reads.last()?.clone();
            Some((thread, (reads.swap_remove(0), last)))
        });
        let unread = self.desk_threads_unread(threads.collect());
        if taken.is_empty() && unread.is_empty() {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "look.unseen",
            "panes": taken, "threads": unread,
        }));
        if !taken.is_empty() {
            self.persist_ui_state();
            self.refresh_read_state_everywhere();
        }
        true
    }
}
