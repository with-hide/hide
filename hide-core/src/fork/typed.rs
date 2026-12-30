//! A fork of an agent that has no option to open a conversation as a new one,
//! only a command of its own typed into the one resumed (`[launch]
//! fork_typed`): Antigravity's `/fork`, and Hermes's `/resume` and `/branch`.

use std::thread;
use std::time::{Duration, Instant};

use crate::agent_state::agent_turn::{Screen, screen_at_rest, screen_holds_prompt};
use crate::engine::Engine;
use crate::fork::{ForkRequest, forkable};
use crate::live::{CONTROL_WAIT, failed};

/// How long the agent gets to come up in the fork's pane, and then to make
/// the new conversation.
pub(super) const FORK_WAIT: Duration = Duration::from_secs(30);
pub(super) const FORK_POLL: Duration = Duration::from_millis(250);
/// Backspaces sent before each read of the agent's composer while it is
/// cleared for the command, and the most sent in all: a read says whether the
/// composer is empty, not how much it holds, and the stray answer it clears is
/// a few characters (`27;1$y`).
const ERASE_BATCH: usize = 8;
const ERASE_LIMIT: usize = 64;
/// The clearing's own bound, counted from its start: the waits before it
/// may have spent the fork's opening wait on a slow start, the case the
/// stray answer comes with.
const CLEAR_WAIT: Duration = Duration::from_secs(10);

/// Whether a fresh look finds the agent in `pane_id` at rest, ready for what
/// is typed: `idle`, or `done`, a rest after work, as the engine's start wait
/// reads both. An agent redrawing the resumed conversation can read working
/// for a moment as it starts, which leaves its rest `done`.
fn at_rest(engine: &dyn Engine, pane_id: &str) -> Result<bool, String> {
    look(engine, pane_id).map(|screen| screen_at_rest(&screen))
}

fn look(engine: &dyn Engine, pane_id: &str) -> Result<Screen, String> {
    engine
        .pane_agent_status(CONTROL_WAIT, pane_id)
        .map_err(failed("pane.get"))
}

/// The conversation the agent in `pane_id` last told Hide it shows.
fn reported(engine: &dyn Engine, pane_id: &str) -> Result<Option<String>, String> {
    engine
        .pane_session(CONTROL_WAIT, pane_id)
        .map(|(_, session)| session.map(|session| session.value))
        .map_err(failed("pane.get"))
}

/// Asks `found` until it answers, `deadline` at the latest.
#[allow(clippy::disallowed_methods)] // a production wait, not test code: polls the engine, bounded by a deadline
fn poll<T>(
    deadline: Instant,
    late: impl FnOnce() -> String,
    mut found: impl FnMut() -> Result<Option<T>, String>,
) -> Result<T, String> {
    loop {
        if let Some(found) = found()? {
            return Ok(found);
        }
        if Instant::now() >= deadline {
            return Err(late());
        }
        thread::sleep(FORK_POLL);
    }
}

/// Types the commands into the fork's pane, each once its agent rests, and
/// leaves the pane with the new conversation. The pane was opened on the
/// source conversation, or on none where the first command takes it there.
///
/// Which conversation that is, an agent that tells Hide what its pane shows
/// says itself (`[launch] resume_reports_session`), here too: the last command
/// waits until it named the source, and the fork is the next one it names.
/// agy names none before its next prompt, so its fork is found in its own
/// index ([`super::antigravity`]) and told to the engine from here.
///
/// A question the agent asks before its chat is the person's: `asks` lets
/// them type into the pane while it stands and holds their keys again after,
/// and the wait for the chat begins again. It ends with the pane.
///
/// A failure leaves the source conversation as it was, and the caller closes
/// the pane.
#[allow(clippy::disallowed_methods)] // a production wait, not test code: a question stands until the person answers it or its pane ends
pub(super) fn fork_typed(
    engine: &dyn Engine,
    node: &dyn crate::node_access::NodeLink,
    request: &ForkRequest,
    pane_id: &str,
    asks: &dyn Fn(&str, bool) -> Result<(), String>,
) -> Result<(), String> {
    let row = forkable(&request.agent).ok_or("this agent has no fork")?;
    let Some(start) = row.start else {
        return Err("this agent has no fork".into());
    };
    let commands = start.fork_commands(&request.session_id);
    let Some((command, opening)) = commands.split_last() else {
        return Ok(());
    };
    let (agent, tells) = (row.label, start.resume_reports_session);
    let shows = |wanted: Option<&String>| {
        let mut asked = false;
        loop {
            let asking = poll(
                Instant::now() + FORK_WAIT,
                || format!("{agent} did not open the conversation to fork in time"),
                || {
                    let screen = look(engine, pane_id)?;
                    if screen_holds_prompt(&screen) {
                        return Ok(Some(true));
                    }
                    if std::mem::take(&mut asked) {
                        asks(pane_id, false)?;
                    }
                    let opened = screen_at_rest(&screen)
                        && (!tells
                            || reported(engine, pane_id)?
                                .is_some_and(|now| wanted.is_none_or(|wanted| now == *wanted)));
                    Ok(opened.then_some(false))
                },
            )?;
            if !asking {
                return Ok::<(), String>(());
            }
            if !asked {
                crate::diagnostic!(serde_json::json!({
                    "component": "pane_fork",
                    "kind": "fork.waits_for_answer",
                    "pane_id": pane_id,
                    "agent": row.engine_kind,
                }));
                asks(pane_id, true)?;
                asked = true;
            }
            thread::sleep(FORK_POLL);
        }
    };
    for open in opening {
        // An id with a blank in it would be more than the one word.
        if !hide_agent_adapter::definition::is_typable_word(&request.session_id)
            || request.session_id.contains(char::is_whitespace)
        {
            return Err(format!("{agent}'s conversation has no id to type"));
        }
        // Its chat is up once it named the empty conversation it opened with.
        shows(None)?;
        type_command(engine, row, open, pane_id)?;
    }
    shows(Some(&request.session_id))?;
    let index = (!tells)
        .then(|| super::antigravity::Index::before(node, request))
        .transpose()?;
    type_command(engine, row, command, pane_id)?;
    let deadline = Instant::now() + FORK_WAIT;
    let forked = poll(
        deadline,
        || format!("{agent}'s {command} made no new conversation"),
        || match &index {
            Some(index) => index.forked(deadline),
            None => Ok(reported(engine, pane_id)?.filter(|now| *now != request.session_id)),
        },
    )?;
    if tells {
        return Ok(());
    }
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
        });
    engine
        .report_agent_session(CONTROL_WAIT, pane_id, &request.agent, &forked, seq)
        .map_err(failed("pane.report_agent_session"))
}

/// Types `command` into the agent's emptied composer.
fn type_command(
    engine: &dyn Engine,
    row: &hide_agent_adapter::AgentAdapter,
    command: &str,
    pane_id: &str,
) -> Result<(), String> {
    clear_composer(engine, row, command, pane_id, Instant::now() + CLEAR_WAIT)?;
    // The read of what is there already may have waited on the agent writing
    // it, and the composer's clearing on the agent redrawing: the command is
    // typed only into a pane still at rest, never into a turn that began since.
    if !at_rest(engine, pane_id)? {
        return Err(format!(
            "{} started working before {command} could be typed",
            row.label
        ));
    }
    engine
        .submit_text(CONTROL_WAIT, pane_id, command)
        .map_err(failed("pane.send_input"))
}

/// Empties the agent's composer in the fork's pane before `command` is typed.
/// The engine's terminal answers the mode query agy sends as it starts, and
/// part of that answer can stay in the composer as text (`27;1$y`, #1529);
/// typed behind it, `/fork` is a prompt and not the command. The pane is the
/// one this fork opened, so what its composer holds is erased, each erase
/// judged by the screen with the agent's composer declaration, the one
/// delivery reads a held letter's composer by (`docs/delivery.md`, Reading the
/// composer). A screen with no composer as declared is no prompt of the
/// agent's (an editor agy opened on a stray key, a question): nothing is
/// typed and the fork fails. An agent that told Hide which conversation its
/// pane shows has its chat up, so there it is read again: Hermes draws no
/// empty prompt while a command of its own runs, as `/resume` does. A screen
/// the declaration cannot otherwise confirm empty (a cut screen, or text that
/// outlasts the erase, as a hint a later agy draws might) is typed into as
/// before and logged. Bounded by `deadline` and `ERASE_LIMIT`.
#[allow(clippy::disallowed_methods)] // a production wait, not test code: the agent redraws between erases
fn clear_composer(
    engine: &dyn Engine,
    row: &hide_agent_adapter::AgentAdapter,
    command: &str,
    pane_id: &str,
    deadline: Instant,
) -> Result<(), String> {
    use hide_agent_adapter::composer::Verdict;
    let agent = row.label;
    let composer = row
        .composer
        .supported()
        .ok_or_else(|| format!("{agent} declares no composer to read before {command}"))?;
    let mut sent = 0;
    let unconfirmed = |reason: &str, sent: usize| {
        crate::diagnostic!(serde_json::json!({
            "component": "pane_fork",
            "kind": "fork.composer_unconfirmed",
            "pane_id": pane_id,
            "agent": row.engine_kind,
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
            Verdict::NotFound
                if row.start.is_some_and(|start| start.resume_reports_session)
                    && Instant::now() < deadline =>
            {
                thread::sleep(FORK_POLL);
            }
            // No composer on the screen is a pane that is not the agent's
            // prompt (an editor agy opened on a stray key, a question), and
            // what is typed into it is not a command: nothing is typed.
            Verdict::NotFound => {
                let _ = unconfirmed("not_found", sent);
                return Err(format!(
                    "{agent}'s composer was not on the screen, so {command} was not typed"
                ));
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
