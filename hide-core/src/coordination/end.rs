//! `hide agent end <id> [--keep-pane]`: ends a registration and, unless the
//! caller keeps the pane, closes the pane its agent ran in.
//!
//! Closing the pane ends its holder, which ends the shell, the agent and
//! everything under them (`hide_platform::process::Session`), so an ended
//! agent leaves no process and no holder behind (with-hide/hide#2181). The
//! registration ends first, as it always did, so a close that fails leaves
//! the same state the end alone left before, and the same command closes it
//! again. The pane is closed only while it is still the registration's: it
//! runs the terminal the registration recorded and shows no other agent's
//! conversation. The agent's conversation is kept in the session archive,
//! where 이어가기 resumes it (`Runtime::archive_ended`).
//!
//! A start that has not registered is ended by the spawn id its refusal
//! names (`error.spawn.id`), under the start line: the wait that owed its
//! registration ends first, so the start holds no place under a cap once
//! the answer comes (with-hide/hide#2636), then its pane is closed while it
//! is still the start's. A start that registered meanwhile is ended as its
//! agent.
//!
//! The close is the engine's own, on the agent's machine, as a spawn closes
//! the panes of its unstarted attempts: it enters no Reopen Closed, and a
//! tab it empties leaves the screen as one the engine closed. The
//! conversation is archived, and the archive on disk, before the close: a
//! daemon that dies at any moment of an end finds it again. A conversation
//! the disk refuses closes nothing, and one whose pane is still there after
//! a close that failed is taken back.

use super::executor::{RecordedPane, close_pane, context, mutate, recorded_pane, registrations};
use super::{AgentRecord, Mutation, SpawnRecord, agent_view};
use crate::delivery::answer::{AgentEnd, ConversationEnd, PaneEnd, SpawnEnd};
use crate::delivery::{
    Actor,
    worker::{Authority, Client},
};
use crate::latest_file::DISK_WAIT;
use crate::recover::lock;
use crate::runtime::session_archive::EndPlan;
use crate::session_archive::AdmitRefusal;
use serde_json::{Value, json};

/// Ends registration `id` for `actor`, and closes its pane unless
/// `keep_pane`; `id` may name a start instead, by its spawn id
/// ([`end_start`]).
pub(super) fn end(
    client: &Client,
    authority: &Authority,
    actor: &Actor,
    id: String,
    asserted: Option<String>,
    keep_pane: bool,
) -> Result<Value, String> {
    let (ledger, _) = registrations(client)?;
    let id = match ledger.spawns.iter().find(|spawn| spawn.id == id) {
        Some(spawn) => match &spawn.child {
            // A start that registered meanwhile ends as its agent.
            Some(child) => child.clone(),
            None => {
                return end_start(client, authority, actor, spawn.clone(), asserted, keep_pane);
            }
        },
        None => id,
    };
    mutate(
        client,
        authority,
        actor,
        Mutation::End {
            id: id.clone(),
            actor: asserted,
        },
    )?;
    let (ledger, sleeping) = registrations(client)?;
    let record = ledger
        .agents
        .iter()
        .find(|record| record.id == id)
        .ok_or("agent_unavailable")?;
    let (pane, conversation) = if keep_pane {
        (PaneEnd::Kept, ConversationEnd::None)
    } else {
        close(client, record)?
    };
    Ok(json!(AgentEnd {
        agent: agent_view(record, &ledger, &sleeping, actor.pane_reader()),
        pane,
        conversation,
    }))
}

/// Ends start `spawn`, which has not registered, for `actor`. It holds the
/// start line while it does (`executor::StartLine`), so no run of a start
/// adds a wait or a child under it, and a run that holds the line now
/// answers it `spawn_busy`. It decides first, in one transaction
/// (`Mutation::EndStart`): a start the core registered meanwhile is ended
/// as its agent, which keeps its conversation before its pane closes;
/// otherwise the wait that owed its registration ends, so no later agent
/// list binds it and the start holds no place under a cap once this
/// answers. Only then is its pane closed, unless `keep_pane`, while it still
/// runs the terminal the start recorded and no other conversation
/// (`executor::close_spawn_pane`, by whether that wait still owed it). Asked
/// again it answers the same way, its pane gone by then.
fn end_start(
    client: &Client,
    authority: &Authority,
    actor: &Actor,
    spawn: SpawnRecord,
    asserted: Option<String>,
    keep_pane: bool,
) -> Result<Value, String> {
    let (ledger, _) = registrations(client)?;
    super::may_end(
        &ledger,
        actor,
        None,
        Some(&spawn.parent),
        asserted.as_deref(),
    )?;
    let line = super::executor::StartLine::take()?;
    let decided = mutate(
        client,
        authority,
        actor,
        Mutation::EndStart {
            id: spawn.id.clone(),
            actor: asserted.clone(),
        },
    )?;
    let ended: SpawnRecord =
        serde_json::from_value(decided["spawn"].clone()).map_err(|_| "spawn_unavailable")?;
    if let Some(child) = ended.child {
        drop(line);
        return end(client, authority, actor, child, asserted, keep_pane);
    }
    let owed = decided["owed"].as_bool() == Some(true);
    let (ledger, _) = registrations(client)?;
    let pane = if keep_pane {
        PaneEnd::Kept
    } else {
        close_start_pane(client, &ledger, &ended, owed)?
    };
    drop(line);
    let runtime = client.runtime.upgrade().ok_or("delivery_unavailable")?;
    let node = lock(&runtime).node().as_str().to_owned();
    crate::diagnostic!(json!({
        "component": "coordination", "kind": "spawn.ended", "spawn": ended.id,
        "pane": json!(pane),
    }));
    Ok(json!(SpawnEnd {
        spawn: super::executor::spawn_ref(&ended, &ledger, &node, actor.pane_reader()),
        pane,
    }))
}

/// Closes the pane start `spawn` made while it is still the start's, on
/// the start's machine; a pane that runs another terminal or another
/// conversation now, or that the start never recorded one for, is left open.
fn close_start_pane(
    client: &Client,
    ledger: &crate::delivery::ledger::Ledger,
    spawn: &SpawnRecord,
    owed: bool,
) -> Result<PaneEnd, String> {
    let machine = super::spawn_machine(ledger, spawn).ok_or("machine_unavailable")?;
    let engine = context(client, machine)
        .map_err(|reason| {
            if spawn.machine.is_some() {
                "machine_unavailable".to_owned()
            } else {
                reason
            }
        })?
        .engine;
    let outcome = super::executor::close_spawn_pane(engine.as_ref(), spawn, owed);
    crate::diagnostic!(json!({
        "component": "coordination", "kind": "spawn.end_pane", "spawn": spawn.id,
        "machine": machine, "pane_id": spawn.pane, "outcome": outcome,
    }));
    match outcome {
        Ok("closed") => Ok(PaneEnd::Closed),
        // Its pane closed before, or its id names another terminal now.
        Ok("none" | "gone" | "replaced") => Ok(PaneEnd::Gone),
        // A conversation started in the start's shell after it.
        Ok("other_agent") => Ok(PaneEnd::OtherAgent),
        Ok(_) => Ok(PaneEnd::Left),
        Err(_) => Err("pane_close_failed".to_owned()),
    }
}

/// Closes the pane `record` ran in while it is still the registration's,
/// and keeps the conversation that ran there. The engine reads the pane
/// from its topology; the save of the conversation and the pane's close on its
/// node take at most `END_ANSWER_WAIT`, which the CLI's wait for an end covers.
fn close(client: &Client, record: &AgentRecord) -> Result<(PaneEnd, ConversationEnd), String> {
    let machine = record.actor.device_id.as_str();
    let on_device = crate::address::pane_device(&record.actor.pane_id).is_some();
    let engine = context(client, machine)
        .map_err(|reason| {
            if on_device {
                "machine_unavailable".to_owned()
            } else {
                reason
            }
        })?
        .engine;
    let pane = record.pane.as_str();
    let recorded = record.terminal_id.as_deref();
    let logged = |outcome: &str, reason: Option<&str>| {
        crate::diagnostic!(json!({
            "component": "coordination", "kind": "agent.end_pane", "agent_id": record.id,
            "machine": machine, "pane_id": pane, "outcome": outcome, "reason": reason,
        }));
    };
    let terminal = match recorded_pane(engine.as_ref(), recorded, pane) {
        Ok(RecordedPane::Gone) => {
            logged("gone", None);
            return Ok((PaneEnd::Gone, ConversationEnd::None));
        }
        Ok(RecordedPane::Replaced) => {
            logged("gone", Some("pane_replaced"));
            return Ok((PaneEnd::Gone, ConversationEnd::None));
        }
        Ok(terminal) => terminal,
        Err(error) => return Err(close_failed(record, &error.to_string())),
    };
    let runtime = client.runtime.upgrade().ok_or("delivery_unavailable")?;
    // The agent's conversation runs on in its own background session, which
    // the pane may be showing to the operator: the pane is left as it is,
    // and the answer says why (with-hide/hide#4066).
    if lock(&runtime).in_background(&record.actor) {
        logged("left", Some("in_background"));
        return Ok((PaneEnd::Background, ConversationEnd::None));
    }
    let plan = lock(&runtime).end_pane_plan(&record.actor.pane_id, record.actor.session.as_deref());
    let keep = match plan {
        EndPlan::OtherAgent => {
            logged("left", Some("other_conversation"));
            return Ok((PaneEnd::OtherAgent, ConversationEnd::None));
        }
        // Hide cannot tell whose conversation runs in the pane now: leave it
        // open and answer `pane_close_failed` rather than `runtime: ended`, so
        // the caller knows the process did not stop and can run end again.
        EndPlan::Unknown => {
            logged("left", Some("conversation_unknown"));
            return Err(close_failed(record, "conversation_unknown"));
        }
        // A registration from before terminals were recorded owns its pane
        // only while the pane shows its conversation.
        EndPlan::Shell if terminal == RecordedPane::Unrecorded => {
            logged("left", Some("pane_identity_unrecorded"));
            return Ok((PaneEnd::Left, ConversationEnd::None));
        }
        EndPlan::Shell => Err("no_agent"),
        EndPlan::Own(keep) => keep.map_err(|why| why.code()),
    };
    // Kept before the close (`Runtime::archive_ended`).
    let admit = |ended| -> Result<_, AdmitRefusal> {
        let mut runtime = lock(&runtime);
        let kept = runtime.archive_ended(ended)?;
        Ok((kept, runtime.state_saved()))
    };
    let kept = match keep {
        Err(reason) => Err((ConversationEnd::None, reason)),
        Ok(ended) => admit(*ended).map_err(|refusal| {
            let (conversation, reason, fault) = match refusal {
                AdmitRefusal::Full => (ConversationEnd::ArchiveFull, "archive_full", None),
                AdmitRefusal::Fault(fault) => {
                    (ConversationEnd::None, "archive_refused", Some(fault))
                }
            };
            crate::diagnostic!(json!({
                "component": "coordination", "kind": "agent.end_not_archived",
                "agent_id": record.id, "pane_id": pane, "reason": reason, "fault": fault,
            }));
            (conversation, reason)
        }),
    };
    // The engine forgets a closed pane in a file and on a thread of its own,
    // so the close waits until the disk holds the conversation.
    let kept = match kept {
        Ok((kept, saved)) if saved.recv_timeout(DISK_WAIT) == Ok(true) => Ok(kept),
        Ok((kept, _)) => {
            if let Some(id) = &kept {
                lock(&runtime).withdraw_ended(id);
            }
            return Err(close_failed(
                record,
                "its conversation could not be saved, so its pane was not closed",
            ));
        }
        Err(refusal) => Err(refusal),
    };
    if let Err(detail) = close_pane(engine.as_ref(), pane) {
        match recorded_pane(engine.as_ref(), recorded, pane) {
            // The close failed after the pane left (its release): it closed.
            Ok(RecordedPane::Gone | RecordedPane::Replaced) => crate::diagnostic!(json!({
                "component": "coordination", "kind": "agent.end_pane_failed",
                "agent_id": record.id, "machine": machine, "pane_id": pane,
                "detail": detail, "pane_left": true,
            })),
            // The pane runs on with its conversation, which is not archived.
            Ok(RecordedPane::Same | RecordedPane::Unrecorded) => {
                if let Ok(Some(id)) = &kept {
                    lock(&runtime).withdraw_ended(id);
                }
                return Err(close_failed(record, &detail));
            }
            // Unknown: a kept record waits for the pane to leave.
            Err(_) => return Err(close_failed(record, &detail)),
        }
    }
    let (conversation, reason) = match kept {
        Ok(_) => (ConversationEnd::Archived, None),
        Err((conversation, reason)) => (conversation, Some(reason)),
    };
    logged("closed", reason);
    Ok((PaneEnd::Closed, conversation))
}

/// The refusal for a pane that was not closed: the registration has ended,
/// and the same command closes the pane once what refused it has passed.
fn close_failed(record: &AgentRecord, detail: &str) -> String {
    crate::diagnostic!(json!({
        "component": "coordination", "kind": "agent.end_pane_failed",
        "agent_id": record.id, "machine": record.actor.device_id, "pane_id": record.pane,
        "detail": detail,
    }));
    "pane_close_failed".to_owned()
}
