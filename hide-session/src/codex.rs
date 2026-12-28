//! Codex's sessions: one JSONL file each (a rollout), by the day it began,
//! `~/.codex/sessions/<year>/<month>/<day>/rollout-<time>-<session id>.jsonl`.

use crate::store::Store;

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
};
