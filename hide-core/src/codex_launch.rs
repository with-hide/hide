//! `--no-daemon` on every Codex CLI start and resume Hide makes (PRD
//! overview-request-view D-20).
//!
//! A Codex CLI attached to the shared app-server daemon runs its hooks in the
//! daemon's environment, so the engine never learns that pane's session and Hide
//! cannot read it (openai/codex#48500). Every start and resume Hide makes (a
//! new agent, a start from an issue or PR, a reopen, a fork, a live or dormant
//! wake, an app-restart restore, and a `based_on = "codex"` copy) goes through
//! the engine's single argv assembly (`engine::own::agents::start_argv`), which
//! takes the machine's answer here and puts the flag first. Whether the
//! machine's shared server is on does not matter to the flag: the kit no longer
//! turns the server off by itself (PRD settings-cleanup D-14), only the
//! operator's own request does, and a machine where it was turned off earlier
//! keeps it off.
//!
//! An older Codex CLI has no daemon and refuses the flag, so the flag goes only
//! where the machine's kit read a binary that has the daemon setting; a machine
//! whose kit has not answered yet refuses a start with [`CAPABILITY_UNKNOWN`].
//! The machine's kit worker (`KitPump` or `DeviceKitWorker`) is the sole reader
//! of that capability and stores it in `Runtime::kit_states`: when a start sees
//! `Unknown`, or an `Unsupported` reading older than
//! [`UNSUPPORTED_RECHECK_INTERVAL`], [`refresh_on_machine`] queues a read-only
//! status pass on that worker so an upgraded Codex CLI gets `--no-daemon` while
//! a confirmed older one keeps starting without it and without paying a status
//! read on every start.
//!
//! A transition path: it goes away once openai/codex#48500 runs a daemon's
//! hooks in each window's environment.

use std::sync::{Mutex, Weak};
use std::time::{Duration, Instant};

use crate::model::KitSnapshot;
use crate::recover::lock;
use crate::runtime::Runtime;

pub(crate) const NO_DAEMON: &str = "--no-daemon";

/// How long a confirmed older Codex CLI (`CodexDaemon::Unsupported`) is reused
/// before a Codex start asks that machine's kit worker for a fresh status read.
/// An older binary can be upgraded while Hide stays open, and 60 s avoids
/// running a full kit status pass on every rapid letter wake while still
/// picking up an upgrade within a minute.
pub(crate) const UNSUPPORTED_RECHECK_INTERVAL: Duration = Duration::from_secs(60);

/// How long a start waits for the machine's kit worker to finish the status
/// read it asked for (matches `coordination::executor::HOOK_READ_WAIT`). Past
/// this bound, `Unknown` stays `Unknown` (refused) and a confirmed
/// `Unsupported` falls back to `Unsupported` while the kit finishes in the
/// background.
pub(crate) const CAPABILITY_READ_WAIT: Duration = Duration::from_secs(10);

const CAPABILITY_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// The refusal of a Codex start on a machine whose kit has not read its
/// Codex CLI: a stable code, worded for the operator where it is shown (the
/// CLI's next action in `hided`, the screen's in the web shell's catalog).
pub(crate) const CAPABILITY_UNKNOWN: &str = "codex_capability_unknown";

/// What a machine's kit last read about its Codex CLI's shared daemon.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum CodexDaemon {
    /// No answer, no Codex CLI there, or a failed capability read.
    #[default]
    Unknown,
    /// The actual binary was read and has no shared daemon setting.
    Unsupported,
    /// That Codex CLI has the shared daemon and the `--no-daemon` flag.
    Present,
}

impl CodexDaemon {
    /// The machine's answer from its kit's last report.
    pub(crate) fn from_kit(kit: &KitSnapshot) -> Self {
        if kit.unavailable.is_some() {
            return Self::Unknown;
        }
        match kit.codex_daemon {
            Some(true) => Self::Present,
            Some(false) => Self::Unsupported,
            None => Self::Unknown,
        }
    }
}

/// The kind Codex's panes and starts are named by.
pub(crate) const KIND: &str = hide_agent_adapter::AgentId::Codex.adapter().engine_kind;

/// Whether a pane of `runtime` runs in the shared server Codex keeps, whose
/// environment is not the pane's (`daemon_on`, as the machine's kit read it).
pub(crate) fn shares_server(runtime: hide_agent_hooks::AgentRuntime, daemon_on: bool) -> bool {
    runtime == hide_agent_hooks::AgentRuntime::Codex && daemon_on
}

/// Whether a start of `kind` (including a `based_on = "codex"` copy) needs
/// the machine's kit answer first: only a start this module may put the flag
/// on does.
pub(crate) fn needs_kit_answer(kind: &str) -> bool {
    hide_agent_adapter::adapter(kind)
        .is_some_and(|row| row.key == hide_agent_adapter::AgentId::Codex)
}

/// Whether cached capability `known`, last confirmed at `checked_at`, should
/// be re-checked at `now`: `Present` never re-checks, `Unknown` always does,
/// and `Unsupported` re-checks once [`UNSUPPORTED_RECHECK_INTERVAL`] has
/// elapsed since `checked_at`.
pub(crate) fn needs_recheck(known: CodexDaemon, checked_at: Option<Instant>, now: Instant) -> bool {
    match known {
        CodexDaemon::Present => false,
        CodexDaemon::Unknown => true,
        CodexDaemon::Unsupported => checked_at
            .is_none_or(|at| now.saturating_duration_since(at) >= UNSUPPORTED_RECHECK_INTERVAL),
    }
}

/// Refreshes `kind`'s Codex capability through `machine`'s sole kit worker
/// (`KitPump` or `DeviceKitWorker`) when `known` is `Unknown` or an
/// `Unsupported` reading older than [`UNSUPPORTED_RECHECK_INTERVAL`].
///
/// Non-Codex kinds and an already-`Present` answer return immediately without
/// taking the runtime lock. When the worker answers within
/// [`CAPABILITY_READ_WAIT`], `Runtime::kit_states` (and Settings / `OwnEngine`)
/// is updated once and the fresh answer is returned; if the wait expires first,
/// `Unknown` stays `Unknown` and `Unsupported` falls back to `Unsupported`.
#[allow(clippy::disallowed_methods)] // a production wait bounded by CAPABILITY_READ_WAIT, matching coordination::executor::check_hook
pub(crate) fn refresh_on_machine(
    runtime: &Weak<Mutex<Runtime>>,
    machine: &str,
    kind: &str,
    known: CodexDaemon,
) -> CodexDaemon {
    refresh_on_machine_within(runtime, machine, kind, known, CAPABILITY_READ_WAIT)
}

/// [`refresh_on_machine`] for the machine `pane_id` belongs to.
pub(crate) fn refresh_for_pane(
    runtime: &Weak<Mutex<Runtime>>,
    pane_id: &str,
    kind: &str,
    known: CodexDaemon,
) -> CodexDaemon {
    if !needs_kit_answer(kind) || known == CodexDaemon::Present {
        return known;
    }
    let machine = match crate::address::pane_device(pane_id) {
        Some(device) => device.to_owned(),
        None => {
            let Some(runtime_arc) = runtime.upgrade() else {
                return known;
            };
            let guard = lock(&runtime_arc);
            guard.node().as_str().to_owned()
        }
    };
    refresh_on_machine(runtime, &machine, kind, known)
}

/// [`refresh_on_machine`] for this machine's own node.
pub(crate) fn refresh_local(
    runtime: &Weak<Mutex<Runtime>>,
    kind: &str,
    known: CodexDaemon,
) -> CodexDaemon {
    if !needs_kit_answer(kind) || known == CodexDaemon::Present {
        return known;
    }
    let Some(runtime_arc) = runtime.upgrade() else {
        return known;
    };
    let machine = lock(&runtime_arc).node().as_str().to_owned();
    drop(runtime_arc);
    refresh_on_machine(runtime, &machine, kind, known)
}

#[allow(clippy::disallowed_methods)] // a production wait bounded by `wait`, matching coordination::executor::check_hook
fn refresh_on_machine_within(
    runtime: &Weak<Mutex<Runtime>>,
    machine: &str,
    kind: &str,
    known: CodexDaemon,
    wait: Duration,
) -> CodexDaemon {
    if !needs_kit_answer(kind) || known == CodexDaemon::Present {
        return known;
    }
    let Some(runtime) = runtime.upgrade() else {
        return known;
    };
    let started = Instant::now();
    let (asked, fallback) = {
        let mut locked = lock(&runtime);
        let current = locked.codex_daemon(machine);
        if current == CodexDaemon::Present {
            return CodexDaemon::Present;
        }
        if !locked.needs_codex_recheck(machine, current, started) {
            return current;
        }
        match locked.ask_start_read(machine) {
            Ok(asked) => (asked, current),
            Err(_) => return current,
        }
    };
    let deadline = started + wait;
    loop {
        {
            let locked = lock(&runtime);
            if locked.start_pass_answered(machine, asked) {
                return locked.codex_daemon(machine);
            }
            if !locked.kit_reachable(machine) {
                return fallback;
            }
        }
        if Instant::now() >= deadline {
            return fallback;
        }
        std::thread::sleep(CAPABILITY_POLL_INTERVAL);
    }
}

/// `args` for a start of `kind`, with `--no-daemon` first for a Codex CLI that
/// has the daemon, once (the caller may already carry it).
pub(crate) fn start_arguments(
    kind: &str,
    daemon: CodexDaemon,
    args: Vec<String>,
) -> Result<Vec<String>, String> {
    if !needs_kit_answer(kind) {
        return Ok(args);
    }
    match daemon {
        CodexDaemon::Unknown => Err(CAPABILITY_UNKNOWN.to_owned()),
        CodexDaemon::Unsupported => Ok(args),
        CodexDaemon::Present
            if args
                .iter()
                .take_while(|arg| arg.as_str() != "--")
                .any(|arg| arg == NO_DAEMON) =>
        {
            Ok(args)
        }
        CodexDaemon::Present => Ok(std::iter::once(NO_DAEMON.to_owned()).chain(args).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kit(codex_daemon: Option<bool>) -> KitSnapshot {
        KitSnapshot {
            codex_daemon,
            ..KitSnapshot::default()
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn a_codex_with_the_daemon_starts_without_it_on_every_kind_of_start() {
        let present = CodexDaemon::from_kit(&kit(Some(true)));
        assert_eq!(
            start_arguments("codex", present, strings(&["resume", "abc"])),
            Ok(strings(&["--no-daemon", "resume", "abc"]))
        );
        assert_eq!(
            start_arguments("codex", present, strings(&["--", "fix the bug"])),
            Ok(strings(&["--no-daemon", "--", "fix the bug"]))
        );
        assert_eq!(
            start_arguments("codex", present, Vec::new()),
            Ok(strings(&["--no-daemon"]))
        );
        // Never twice.
        assert_eq!(
            start_arguments("codex", present, strings(&["--no-daemon"])),
            Ok(strings(&["--no-daemon"]))
        );
    }

    #[test]
    fn only_a_confirmed_older_codex_gets_no_flag() {
        let mut older = kit(Some(false));
        assert_eq!(
            start_arguments(
                "codex",
                CodexDaemon::from_kit(&older),
                strings(&["resume", "a"])
            ),
            Ok(strings(&["resume", "a"]))
        );
        older.codex_daemon = Some(true);
        assert_eq!(
            start_arguments("codex", CodexDaemon::from_kit(&older), vec![]),
            Ok(strings(&["--no-daemon"]))
        );
        assert_eq!(
            start_arguments("claude", CodexDaemon::Unknown, strings(&["--resume", "a"])),
            Ok(strings(&["--resume", "a"]))
        );
    }

    #[test]
    fn an_unread_capability_or_an_unavailable_kit_refuses_the_common_start_boundary() {
        let mut unavailable = kit(Some(true));
        unavailable.unavailable = Some(crate::model::KitUnavailable::Standalone);
        for kit in [kit(None), unavailable, KitSnapshot::default()] {
            for args in [vec![], strings(&["resume", "a"]), strings(&["--no-daemon"])] {
                let error =
                    start_arguments("codex", CodexDaemon::from_kit(&kit), args).unwrap_err();
                assert_eq!(error, CAPABILITY_UNKNOWN);
            }
        }
    }

    #[test]
    fn a_prompt_that_mentions_the_flag_is_not_a_process_flag() {
        assert_eq!(
            start_arguments(
                "codex",
                CodexDaemon::Present,
                strings(&["--", "--no-daemon"])
            ),
            Ok(strings(&["--no-daemon", "--", "--no-daemon"]))
        );
    }

    #[test]
    fn a_based_on_codex_copy_follows_the_same_daemon_rule() {
        let _tables = crate::test_tables::own();
        let catalog = hide_agent_adapter::definition::Catalog::read(vec![
            hide_agent_adapter::definition::UserFile::Text {
                name: "mycodex.toml".to_owned(),
                text: concat!(
                    "schema = 1\n",
                    "id = \"mycodex\"\n",
                    "name = \"My Codex\"\n",
                    "based_on = \"codex\"\n",
                    "executables = [\"mycodex\"]\n",
                )
                .to_owned(),
            },
            hide_agent_adapter::definition::UserFile::Text {
                name: "myclaude.toml".to_owned(),
                text: concat!(
                    "schema = 1\n",
                    "id = \"myclaude\"\n",
                    "name = \"My Claude\"\n",
                    "based_on = \"claude-code\"\n",
                    "executables = [\"myclaude\"]\n",
                )
                .to_owned(),
            },
        ]);
        hide_agent_adapter::replace_copies(&catalog.definitions);

        assert!(needs_kit_answer("mycodex"));
        assert!(!needs_kit_answer("myclaude"));
        assert_eq!(
            start_arguments("mycodex", CodexDaemon::Present, strings(&["resume", "abc"])),
            Ok(strings(&["--no-daemon", "resume", "abc"]))
        );
        assert_eq!(
            start_arguments(
                "mycodex",
                CodexDaemon::Unsupported,
                strings(&["resume", "abc"])
            ),
            Ok(strings(&["resume", "abc"]))
        );
        assert_eq!(
            start_arguments("mycodex", CodexDaemon::Unknown, strings(&["resume", "abc"])),
            Err(CAPABILITY_UNKNOWN.to_owned())
        );
        assert_eq!(
            start_arguments(
                "myclaude",
                CodexDaemon::Unknown,
                strings(&["--resume", "abc"])
            ),
            Ok(strings(&["--resume", "abc"]))
        );
    }

    #[test]
    fn needs_recheck_honors_the_unsupported_ttl_boundary() {
        let checked = Instant::now();
        assert!(!needs_recheck(CodexDaemon::Present, None, checked));
        assert!(needs_recheck(CodexDaemon::Unknown, Some(checked), checked));
        assert!(needs_recheck(CodexDaemon::Unsupported, None, checked));
        assert!(
            !needs_recheck(
                CodexDaemon::Unsupported,
                Some(checked),
                checked + UNSUPPORTED_RECHECK_INTERVAL - Duration::from_secs(1),
            ),
            "within TTL an older Codex reuses its confirmed Unsupported reading"
        );
        assert!(
            needs_recheck(
                CodexDaemon::Unsupported,
                Some(checked),
                checked + UNSUPPORTED_RECHECK_INTERVAL,
            ),
            "at the TTL boundary an older Codex is re-checked for an upgrade"
        );
    }

    #[test]
    fn refresh_on_machine_uses_the_kit_worker_respects_ttl_and_falls_back_on_timeout() {
        use std::sync::{Arc, Condvar};

        let make_report = |codex_daemon: Option<bool>| -> hide_kit::KitReport {
            serde_json::from_value(serde_json::json!({
                "components": [],
                "codex_daemon": codex_daemon,
            }))
            .unwrap()
        };

        let runtime = Arc::new(Mutex::new(crate::runtime::tests::runtime()));
        {
            let mut locked = runtime.lock().unwrap();
            locked.set_local_kit_running(true);
            locked.ingest_kit_report(crate::node::TEST_NODE, &make_report(Some(false)));
        }

        // Within the 60 s TTL, a confirmed older Codex queues no status job.
        assert_eq!(
            refresh_on_machine_within(
                &Arc::downgrade(&runtime),
                crate::node::TEST_NODE,
                "codex",
                CodexDaemon::Unsupported,
                Duration::from_millis(200),
            ),
            CodexDaemon::Unsupported
        );
        assert!(
            runtime
                .lock()
                .unwrap()
                .take_local_kit_job(Instant::now())
                .is_none(),
            "within TTL no KitJob::Status is queued"
        );

        // Once the TTL elapses, a timeout falls back to confirmed Unsupported
        // instead of breaking an older Codex on a slow read.
        let stale = Instant::now() - UNSUPPORTED_RECHECK_INTERVAL - Duration::from_secs(1);
        runtime
            .lock()
            .unwrap()
            .set_codex_capability_checked_at(crate::node::TEST_NODE, stale);
        assert_eq!(
            refresh_on_machine_within(
                &Arc::downgrade(&runtime),
                crate::node::TEST_NODE,
                "codex",
                CodexDaemon::Unsupported,
                Duration::from_millis(50),
            ),
            CodexDaemon::Unsupported
        );
        // Drain that queued job and answer it with an upgraded Codex (Some(true)).
        let job = runtime.lock().unwrap().take_local_kit_job(Instant::now());
        assert_eq!(job, Some(crate::runtime::KitJob::Status));

        // Reset to stale Unsupported and drive a kit worker answering Some(true)
        // on a background thread (ordered by a condvar, no fixed delay).
        {
            let mut locked = runtime.lock().unwrap();
            locked.ingest_kit_report(crate::node::TEST_NODE, &make_report(Some(false)));
            locked.set_codex_capability_checked_at(crate::node::TEST_NODE, stale);
        }
        let runtime_worker = Arc::clone(&runtime);
        let answered = Arc::new((Mutex::new(false), Condvar::new()));
        let answered_worker = Arc::clone(&answered);
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let took = runtime_worker
                    .lock()
                    .unwrap()
                    .take_local_kit_job(Instant::now());
                if took == Some(crate::runtime::KitJob::Status) {
                    runtime_worker
                        .lock()
                        .unwrap()
                        .ingest_kit_report(crate::node::TEST_NODE, &make_report(Some(true)));
                    *answered_worker.0.lock().unwrap() = true;
                    answered_worker.1.notify_all();
                    return;
                }
                assert!(Instant::now() < deadline, "kit job was never queued");
                std::thread::yield_now();
            }
        });
        let refreshed = refresh_on_machine_within(
            &Arc::downgrade(&runtime),
            crate::node::TEST_NODE,
            "codex",
            CodexDaemon::Unsupported,
            Duration::from_secs(5),
        );
        worker.join().unwrap();
        assert!(*answered.0.lock().unwrap());
        assert_eq!(refreshed, CodexDaemon::Present);
        assert_eq!(
            runtime.lock().unwrap().codex_daemon(crate::node::TEST_NODE),
            CodexDaemon::Present,
            "kit_states is updated by the sole owner"
        );
        assert_eq!(
            start_arguments("codex", refreshed, strings(&["resume", "abc"])),
            Ok(strings(&["--no-daemon", "resume", "abc"]))
        );
    }
}
