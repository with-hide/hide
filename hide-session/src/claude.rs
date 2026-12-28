//! Claude Code's sessions: one JSONL file each, in a folder named after the
//! checkout, `~/.claude/projects/<folder>/<session id>.jsonl`, with its
//! subagents' files in a folder beside it.

use crate::store::Store;

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
};
