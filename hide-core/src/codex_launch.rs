//! `--no-daemon` on every Codex Hide starts or resumes (PRD overview-request-view D-20).
//!
//! A Codex attached to the shared app-server daemon runs its hooks in the
//! daemon's environment, so the engine never learns that pane's session and Hide
//! cannot read it (openai/codex#48500). Every start and resume Hide makes — a
//! new agent, a start from an issue or PR, a reopen, a fork, a wake (live or
//! dormant), an app-restart restore and a `based_on = "codex"` copy — goes
//! through the engine's single argv assembly (`engine::own::agents::start_argv`),
//! which takes the machine's answer here and puts the flag first. Whether the
//! machine's shared server is on does not matter to the flag: the kit no longer
//! turns the server off by itself (PRD settings-cleanup D-14), only the
//! operator's own request does, and a machine where it was turned off earlier
//! keeps it off.
//!
//! An older Codex has no daemon and refuses the flag, so the flag goes only
//! where the machine's kit read a Codex that has the daemon setting; a
//! machine whose kit has not answered yet refuses a start with
//! [`CAPABILITY_UNKNOWN`]. When a start's cached answer is not already
//! [`CodexDaemon::Present`] (unread, or an earlier read saw an older Codex
//! that may since have been updated while Hide stayed running),
//! [`resolve_on_node`] reads `KitAction::Status` on the pane's node first so
//! an updated Codex gets `--no-daemon` while a confirmed older Codex keeps
//! starting without it.
//!
//! A transition path: it goes away once openai/codex#48500 runs a daemon's
//! hooks in each window's environment.

use std::time::Duration;

use crate::model::KitSnapshot;

pub(crate) const NO_DAEMON: &str = "--no-daemon";

/// How long [`resolve_on_node`] waits for a read-only kit status pass: covers
/// Codex's `features list` and `daemon version` reads (each bounded by
/// `hide_ai::CODEX_START_TIMEOUT`) plus the rest of the status read.
const CAPABILITY_REFRESH_TIMEOUT: Duration = Duration::from_secs(70);

/// The refusal of a Codex start on a machine whose kit has not read its
/// Codex: a stable code, worded for the operator where it is shown (the
/// CLI's next action in `hided`, the screen's in the web shell's catalog).
pub(crate) const CAPABILITY_UNKNOWN: &str = "codex_capability_unknown";

/// What a machine's kit last read about its Codex's shared daemon.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum CodexDaemon {
    /// No answer, no Codex there, or a failed capability read.
    #[default]
    Unknown,
    /// The actual binary was read and has no shared daemon setting.
    Unsupported,
    /// That Codex has the shared daemon and the `--no-daemon` flag.
    Present,
}

impl CodexDaemon {
    /// The machine's answer from its kit's last report.
    pub(crate) fn from_kit(kit: &KitSnapshot) -> Self {
        if kit.unavailable.is_some() {
            return Self::Unknown;
        }
        Self::from_option(kit.codex_daemon)
    }

    /// The machine's answer from one live `KitReport`.
    pub(crate) fn from_report(report: &hide_kit::KitReport) -> Self {
        if report.refused.is_some() {
            return Self::Unknown;
        }
        Self::from_option(report.codex_daemon)
    }

    fn from_option(codex_daemon: Option<bool>) -> Self {
        match codex_daemon {
            Some(true) => Self::Present,
            Some(false) => Self::Unsupported,
            None => Self::Unknown,
        }
    }
}

/// Whether a start of `kind` (including a `based_on = "codex"` copy) needs
/// the machine's kit answer first: only a start this module may put the flag
/// on does.
pub(crate) fn needs_kit_answer(kind: &str) -> bool {
    hide_agent_adapter::adapter(kind).and_then(|row| row.start)
        == Some(hide_agent_adapter::LaunchDialect::Codex)
}

/// Refreshes `kind`'s Codex capability from `node` when `known` is not already
/// [`CodexDaemon::Present`] — both when the kit has not answered yet
/// (`Unknown`, e.g. app-restart restore) and when an earlier read saw an older
/// Codex (`Unsupported`) that may since have been upgraded while Hide stayed
/// running.
///
/// Non-Codex kinds and an already-`Present` answer return immediately with no
/// node call. A confirmed older Codex (`Some(false)`) stays `Unsupported` so
/// it is not broken; an unreadable Codex (`None` or a refused report) becomes
/// `Unknown` so the start refuses rather than dropping `--no-daemon`.
pub(crate) fn resolve_on_node(
    node: Option<&dyn crate::node_access::NodeLink>,
    kind: &str,
    known: CodexDaemon,
) -> CodexDaemon {
    if !needs_kit_answer(kind) || known == CodexDaemon::Present {
        return known;
    }
    let Some(node) = node else {
        return known;
    };
    let call = hide_node_link::protocol::Call::Kit {
        action: hide_node_link::protocol::KitAction::Status,
        cli_dir: crate::kit::LOCAL_CLI_DIR.to_owned(),
        retirement_projects: Vec::new(),
    };
    match crate::node_access::call_as::<hide_kit::KitReport>(node, call, CAPABILITY_REFRESH_TIMEOUT)
    {
        Ok(report) => CodexDaemon::from_report(&report),
        Err(_) => known,
    }
}

/// `args` for a start of `kind`, with `--no-daemon` first for a Codex that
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
    fn resolve_on_node_refreshes_unread_and_stale_capabilities_without_breaking_older_codex() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use hide_node_link::protocol::{Call, KitAction};

        struct KitAnswer {
            calls: AtomicUsize,
            answer: Result<serde_json::Value, &'static str>,
        }
        impl crate::node_access::NodeLink for KitAnswer {
            fn call(
                &self,
                call: Call,
                _timeout: Duration,
            ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
                match call {
                    Call::Kit {
                        action: KitAction::Status,
                        ..
                    } => {
                        self.calls.fetch_add(1, Ordering::SeqCst);
                        match &self.answer {
                            Ok(value) => Ok(value.clone().into()),
                            Err(reason) => {
                                Err(crate::node_access::LinkError::NotConnected((*reason).into()))
                            }
                        }
                    }
                    other => panic!("unexpected node call: {other:?}"),
                }
            }
        }

        let report = |codex_daemon: Option<bool>| {
            serde_json::json!({
                "components": [],
                "codex_daemon": codex_daemon,
            })
        };

        // Already-Present and non-Codex make zero node calls.
        let present_node = KitAnswer {
            calls: AtomicUsize::new(0),
            answer: Ok(report(Some(false))),
        };
        assert_eq!(
            resolve_on_node(Some(&present_node), "codex", CodexDaemon::Present),
            CodexDaemon::Present
        );
        assert_eq!(
            resolve_on_node(Some(&present_node), "claude", CodexDaemon::Unknown),
            CodexDaemon::Unknown
        );
        assert_eq!(present_node.calls.load(Ordering::SeqCst), 0);

        // Unread capability and stale Unsupported both upgrade to Present after Codex update.
        let upgraded = KitAnswer {
            calls: AtomicUsize::new(0),
            answer: Ok(report(Some(true))),
        };
        assert_eq!(
            resolve_on_node(Some(&upgraded), "codex", CodexDaemon::Unknown),
            CodexDaemon::Present
        );
        assert_eq!(
            resolve_on_node(Some(&upgraded), "codex", CodexDaemon::Unsupported),
            CodexDaemon::Present
        );
        assert_eq!(upgraded.calls.load(Ordering::SeqCst), 2);

        // Confirmed older Codex stays Unsupported so it is not given `--no-daemon`.
        let older = KitAnswer {
            calls: AtomicUsize::new(0),
            answer: Ok(report(Some(false))),
        };
        assert_eq!(
            resolve_on_node(Some(&older), "codex", CodexDaemon::Unsupported),
            CodexDaemon::Unsupported
        );
        assert_eq!(
            resolve_on_node(Some(&older), "codex", CodexDaemon::Unknown),
            CodexDaemon::Unsupported
        );
        assert_eq!(older.calls.load(Ordering::SeqCst), 2);

        // An unreadable Codex after an earlier Unsupported fails closed to Unknown.
        let unreadable = KitAnswer {
            calls: AtomicUsize::new(0),
            answer: Ok(report(None)),
        };
        assert_eq!(
            resolve_on_node(Some(&unreadable), "codex", CodexDaemon::Unsupported),
            CodexDaemon::Unknown
        );
        assert_eq!(
            resolve_on_node(Some(&unreadable), "codex", CodexDaemon::Unknown),
            CodexDaemon::Unknown
        );

        // An unreachable node keeps Unknown closed.
        let offline = KitAnswer {
            calls: AtomicUsize::new(0),
            answer: Err("offline"),
        };
        assert_eq!(
            resolve_on_node(Some(&offline), "codex", CodexDaemon::Unknown),
            CodexDaemon::Unknown
        );

        // A based_on = "codex" copy also refreshes stale Unsupported to Present.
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
        ]);
        hide_agent_adapter::replace_copies(&catalog.definitions);
        assert_eq!(
            resolve_on_node(Some(&upgraded), "mycodex", CodexDaemon::Unsupported),
            CodexDaemon::Present
        );
    }
}
