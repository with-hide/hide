//! A call counted under no model whose record names one: an earlier build did
//! not read the name agy writes beside the tokens (with-hide/hide#4735). Its
//! file, read again, moves the call and its share of the day to the name.
use super::*;

/// Whether `next` is the `counted` call with the name it lacked; the call and
/// its day then hold the name, and the day's sum is what it was. Without room
/// for the named model's row the call stays as it was counted.
pub(super) fn take_name(
    tx: &rusqlite::Transaction<'_>,
    counted: &Counted<'_>,
    next: &Event,
) -> Result<bool, &'static str> {
    let Counted {
        device,
        node,
        agent,
        day,
        call,
    } = *counted;
    if call.model != UNNAMED_MODEL {
        return Ok(false);
    }
    let named = Event {
        model: next.model.clone(),
        ..call.clone()
    };
    if !same_accounting(&named, next) || !add_to_day(tx, device, agent, day, &named)? {
        return Ok(false);
    }
    let mut unnamed =
        day_totals(tx, device, agent, day, UNNAMED_MODEL)?.ok_or("usage_total_inconsistent")?;
    unnamed.remove(call)?;
    if unnamed.calls == 0 {
        tx.execute(
            "DELETE FROM daily WHERE device=?1 AND agent=?2 AND day=?3 AND model=?4",
            params![device, agent, day, UNNAMED_MODEL],
        )
        .map_err(failed)?;
    } else {
        write_day_totals(tx, device, agent, day, UNNAMED_MODEL, &unnamed)?;
    }
    tx.execute(
        "UPDATE calls SET model=?4 WHERE node=?1 AND agent=?2 AND key=?3",
        params![node, agent, key_bytes(&call.key)?, named.model],
    )
    .map_err(failed)?;
    Ok(true)
}
