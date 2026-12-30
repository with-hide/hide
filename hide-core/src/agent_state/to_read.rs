//! When a stopped turn is the operator's to read (읽을 것), and the mark it
//! wears: the one rule a session's row (`axes`, `tally`) and a Hide Bot
//! thread's row (`runtime::desk::threads`) follow, a thread read as a
//! session whose children are the sessions it started. Each says what it
//! knows of its turn as a [`StoppedTurn`]; neither decides anything more.
//! `docs/status-model/quiet-row-and-sources.md`, A quiet row that waits.

use super::tally::RowMark;
use crate::labels::analysis::LabelEnd;

/// How the label read a stopped turn that nothing proven will wake: finished,
/// or with work left, which a wait the session cannot prove is running is too
/// (status-marks D-17). `None` without a label (summaries off, a failed or
/// pending analysis) and for an end that says neither.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StopVerdict {
    Finished,
    Unfinished,
}

impl StopVerdict {
    pub(crate) fn of(end: LabelEnd) -> Option<Self> {
        match end {
            LabelEnd::Done => Some(Self::Finished),
            LabelEnd::Unfinished | LabelEnd::Waiting => Some(Self::Unfinished),
            _ => None,
        }
    }
}

/// A stopped turn, as far as whether the operator has it to read.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct StoppedTurn {
    /// The operator has not read it.
    pub(crate) unread: bool,
    pub(crate) verdict: Option<StopVerdict>,
    /// How the answer to the operator's own request ended, while they have
    /// not read it: this turn's, or one's before it. A turn a child's report,
    /// or anything else Hide hands an agent, woke it for answers no one the
    /// operator has to read (operator decision 2026-12-13).
    pub(crate) answer: Option<StopVerdict>,
}

impl StoppedTurn {
    /// The mark it wears as a turn to read, `None` while it is none.
    /// `over_work` says work of its own still moves, its children or its
    /// subagents: only a finished answer to the operator stands over that,
    /// and everything else waits with it until it ends.
    pub(crate) fn to_read(self, over_work: bool) -> Option<RowMark> {
        if over_work {
            (self.answer == Some(StopVerdict::Finished)).then_some(RowMark::Done)
        } else {
            self.unread.then(|| RowMark::to_read(self.verdict))
        }
    }
}

impl RowMark {
    /// A turn to read is green only when the label read it as finished; the
    /// plain dot is work left, a wait nothing proves, or a stop nobody judged.
    pub(crate) fn to_read(verdict: Option<StopVerdict>) -> Self {
        match verdict {
            Some(StopVerdict::Finished) => Self::Done,
            Some(StopVerdict::Unfinished) | None => Self::Unread,
        }
    }
}
