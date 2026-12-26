//! agy's own way of making a fork: it has no option that opens a conversation
//! as a new one, only a command typed into the one resumed.

use std::thread;
use std::time::{Duration, Instant};

use crate::engine::Engine;
use crate::fork::ForkRequest;
use crate::fork::worker::read_past_writes;
use crate::live::{CONTROL_WAIT, failed};

/// How long agy gets to come up in the fork's pane, and then to write the
/// conversation its `/fork` made.
const FORK_WAIT: Duration = Duration::from_secs(30);
const FORK_POLL: Duration = Duration::from_millis(250);
/// Backspaces sent before each read of agy's composer while it is cleared
/// for `/fork`, and the most sent in all: a read says whether the composer
/// is empty, not how much it holds, and the stray answer it clears is a few
/// characters (`27;1$y`).
const ERASE_BATCH: usize = 8;
const ERASE_LIMIT: usize = 64;
/// The clearing's own bound, counted from its start: the waits before it
/// may have spent the fork's opening wait on a slow start, the case the
/// stray answer comes with.
const CLEAR_WAIT: Duration = Duration::from_secs(10);

/// Whether `kind` is the agent whose fork is made here: its `[launch] fork`
/// only resumes the conversation.
pub(super) fn forks(kind: &str) -> bool {
    hide_agent_adapter::builtin_adapter(kind)
        .is_some_and(|row| row.key == hide_agent_adapter::AgentId::Antigravity)
}

/// Whether an agent's status reads it at rest, ready for what is typed:
/// `idle`, or `done`, a rest after work, as the engine's start wait reads both.
/// agy redrawing the resumed conversation
/// can read working for a moment as it starts, which leaves its rest `done`.
fn at_rest(status: &crate::agent_state::agent_turn::Screen) -> bool {
    crate::agent_state::agent_turn::screen_at_rest(status)
}

/// agy forks only through its `/fork` command (agy 1.4.0, PRD
/// antigravity-first-class D-07). The fork's pane resumed the source
/// conversation; this types `/fork` once the engine reads agy at rest there
/// ([`at_rest`]), finds
/// the conversation `/fork` made in agy's index on the pane's node, and
/// reports it to the engine, which would keep the source's id until the next
/// prompt. Everything the fork assumes of agy's screen is in this function;
/// a failure leaves the source conversation as it was and the caller closes
/// the pane.
#[allow(clippy::disallowed_methods)] // a production wait, not test code: polls the engine and agy's index, bounded by a deadline
pub(super) fn fork_typed(
    engine: &dyn Engine,
    node: &dyn crate::node_access::NodeLink,
    request: &ForkRequest,
    pane_id: &str,
) -> Result<(), String> {
    let cwd = request
        .cwd
        .as_deref()
        .ok_or("Session fork has no confirmed checkout")?;
    let deadline = Instant::now() + FORK_WAIT;
    while !at_rest(
        &engine
            .pane_agent_status(CONTROL_WAIT, pane_id)
            .map_err(failed("pane.get"))?,
    ) {
        if Instant::now() >= deadline {
            return Err("agy did not open the conversation to fork in time".into());
        }
        thread::sleep(FORK_POLL);
    }
    // What the checkout holds before /fork, read on the pane's node, so the
    // fork is the row that was not there: no clock is compared, and the
    // source may move on while agy writes it.
    let mark: hide_node_link::protocol::AntigravityForkMark = read_past_writes(
        node,
        || hide_node_link::protocol::Call::AntigravityForkMark {
            source: request.session_id.clone(),
            cwd: cwd.to_owned(),
        },
        Duration::from_secs(5),
        Instant::now() + FORK_WAIT,
    )
    .map_err(|error| format!("agy's conversation to fork could not be read: {error}"))?;
    clear_composer(engine, pane_id, Instant::now() + CLEAR_WAIT)?;
    // The mark's read may have waited on agy writing its index, and the
    // composer's clearing on agy redrawing: `/fork` is typed only into a pane
    // still at rest, never into a turn that began since.
    if !at_rest(
        &engine
            .pane_agent_status(CONTROL_WAIT, pane_id)
            .map_err(failed("pane.get"))?,
    ) {
        return Err("agy started working before /fork could be typed".into());
    }
    engine
        .submit_text(CONTROL_WAIT, pane_id, "/fork")
        .map_err(failed("pane.send_input"))?;
    let deadline = Instant::now() + FORK_WAIT;
    let forked = loop {
        let found: Option<String> = read_past_writes(
            node,
            || hide_node_link::protocol::Call::AntigravityFork {
                source: request.session_id.clone(),
                cwd: cwd.to_owned(),
                mark: mark.clone(),
            },
            Duration::from_secs(5),
            deadline,
        )
        .map_err(|error| format!("agy's fork could not be confirmed: {error}"))?;
        if let Some(id) = found {
            break id;
        }
        if Instant::now() >= deadline {
            return Err("agy's /fork made no new conversation".into());
        }
        thread::sleep(FORK_POLL);
    };
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
        });
    engine
        .report_agent_session(CONTROL_WAIT, pane_id, &request.agent, &forked, seq)
        .map_err(failed("pane.report_agent_session"))
}

/// Empties agy's composer in the fork's pane before `/fork` is typed. The engine's
/// terminal answers the mode query agy sends as it starts, and part of that
/// answer can stay in the composer as text (`27;1$y`, #1529); typed behind
/// it, `/fork` is a prompt and not the command. The pane is the one this
/// fork opened, so what its composer holds is erased, each erase judged by
/// the screen with agy's composer declaration, the one delivery reads a
/// held letter's composer by (`docs/delivery.md`, Reading the composer).
/// A screen with no composer as declared is no agy prompt (an editor agy
/// opened on a stray key, a question): nothing is typed and the fork fails.
/// A screen the declaration cannot otherwise confirm empty (a cut screen, or
/// text that outlasts the erase, as a hint a later agy draws might) is typed
/// into as before and logged. Bounded by `deadline` and
/// `ERASE_LIMIT`.
#[allow(clippy::disallowed_methods)] // a production wait, not test code: agy redraws between erases
fn clear_composer(engine: &dyn Engine, pane_id: &str, deadline: Instant) -> Result<(), String> {
    use hide_agent_adapter::composer::Verdict;
    let composer = hide_agent_adapter::AgentId::Antigravity
        .adapter()
        .composer
        .supported()
        .ok_or("agy declares no composer to read before /fork")?;
    let mut sent = 0;
    let unconfirmed = |reason: &str, sent: usize| {
        crate::diagnostic!(serde_json::json!({
            "component": "pane_fork",
            "kind": "fork.composer_unconfirmed",
            "pane_id": pane_id,
            "agent": "agy",
            "reason": reason,
            "backspaces": sent,
        }));
        Ok(())
    };
    loop {
        let screen = engine
            .read_screen(CONTROL_WAIT, pane_id)
            .map_err(failed("pane.read"))?;
        // A cut screen may have lost the composer's rows.
        if screen.truncated {
            return unconfirmed("read_truncated", sent);
        }
        match composer.judge(&screen.text) {
            Verdict::Empty => return Ok(()),
            // No composer on the screen is a pane that is not agy's prompt
            // (an editor agy opened on a stray key, a question), and what is
            // typed into it is not a command: nothing is typed.
            Verdict::NotFound => {
                let _ = unconfirmed("not_found", sent);
                return Err("agy's composer was not on the screen, so /fork was not typed".into());
            }
            Verdict::Holds if sent >= ERASE_LIMIT || Instant::now() >= deadline => {
                return unconfirmed("not_empty", sent);
            }
            Verdict::Holds => {
                engine
                    .send_keys(CONTROL_WAIT, pane_id, &["backspace"; ERASE_BATCH])
                    .map_err(failed("pane.send_keys"))?;
                sent += ERASE_BATCH;
                thread::sleep(FORK_POLL);
            }
        }
    }
}
