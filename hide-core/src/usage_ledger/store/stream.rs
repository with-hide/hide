//! Claude emits successive views of one message. Keep its field maxima,
//! never another call, and move its whole-call price band atomically.
use super::*;

/// What a later view of a stored call did to it.
pub(super) enum Merged {
    /// It held no new maximum: nothing was written.
    Same,
    /// The call and its day's totals now hold the new maxima.
    Rewrote,
}

/// `None` when `next` is not a later view of the `counted` call but another
/// call under the same key. It stays on the day it was counted on: changing
/// the machine's timezone must not move an already accounted call into
/// another rollup.
pub(super) fn merge(
    tx: &rusqlite::Transaction<'_>,
    counted: &Counted<'_>,
    next: &Event,
    frozen_at: u64,
) -> Result<Option<Merged>, &'static str> {
    let Counted {
        device,
        node,
        agent,
        day,
        call: old,
    } = *counted;
    if old.at_ms < frozen_at
        || old.model != next.model
        || old.recorded_cost_micro_usd.is_some()
        || next.recorded_cost_micro_usd.is_some()
        || old.incomplete
        || next.incomplete
    {
        return Ok(None);
    }
    let mut merged = old.clone();
    for (value, next) in [
        (&mut merged.tokens.input, next.tokens.input),
        (&mut merged.tokens.output, next.tokens.output),
        (&mut merged.tokens.cache_read, next.tokens.cache_read),
        (&mut merged.tokens.cache_write, next.tokens.cache_write),
        (
            &mut merged.tokens.cache_write_1h,
            next.tokens.cache_write_1h,
        ),
    ] {
        *value = (*value).max(next);
    }
    merged.tokens.reasoning = merged.tokens.reasoning.max(next.tokens.reasoning);
    validate(&merged)?;
    if merged == *old {
        return Ok(Some(Merged::Same));
    }
    let mut totals =
        day_totals(tx, device, agent, day, &old.model)?.ok_or("usage_total_inconsistent")?;
    totals.remove(old)?;
    totals.add(&merged)?;
    write_day_totals(tx, device, agent, day, &old.model, &totals)?;
    let tokens = &merged.tokens;
    tx.execute(
        "UPDATE calls SET input=?4,output=?5,cache_read=?6,cache_write=?7,cache_write_1h=?8,\
         reasoning=?9 WHERE node=?1 AND agent=?2 AND key=?3",
        params![
            node,
            agent,
            key_bytes(&old.key)?,
            tokens.input,
            tokens.output,
            tokens.cache_read,
            tokens.cache_write,
            tokens.cache_write_1h,
            tokens.reasoning
        ],
    )
    .map_err(failed)?;
    Ok(Some(Merged::Rewrote))
}
