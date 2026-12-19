//! A machine's pane holders as the core's own engine asks them, through
//! that machine's node link (PRD engine-bundle-3-core-owns D-22).
//!
//! [`LinkPanes`] is the one [`PaneHolders`] the engine of any machine holds:
//! the core's own node answers it in the daemon's process and a device's
//! node at the far end of its link, with the same requests
//! ([`Call::Pane`], [`Call::PaneWatch`]), so whoever asks a machine's panes
//! picks the machine by its node and nothing else. Every request blocks
//! until the node answers or its bound passes, so none is made under the
//! runtime lock.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::holders::{
    HolderError, HolderIntent, HolderProcess, HolderProcesses, HolderProof, HolderRecovery,
    HolderRenewal, HolderRequest, HolderReservation, HolderScroll, HolderStart, PaneCall,
    PaneEnded, PaneFactsSink, PaneHolders, PaneInput, PaneRead, PaneText, PaneWatchReport,
    ScreenRules, StyledRead,
};
use crate::link::{LinkAnswer, LinkError, NodeLink};
use crate::protocol::{Call, ShellLaunch};

/// How long a start may take on the node: its holder says it is ready
/// within ten seconds, and a start that finds an earlier one ending waits
/// for that end.
const START_WAIT: Duration = Duration::from_secs(40);
/// How long a pane's end may take on its node, this machine's or a
/// device's: a holder's close is bounded at 20 s, and a tree that ignores
/// it is ended by its pids after that.
pub const END_WAIT: Duration = Duration::from_secs(50);
/// How long a renewal may take: the earlier holder's end, then the new
/// holder's start.
const RENEW_WAIT: Duration = Duration::from_secs(90);
/// How long an ask, an input or new rules may take.
pub const ASK_WAIT: Duration = Duration::from_secs(15);
/// What a letter may take beyond its gap.
const LETTER_WAIT: Duration = Duration::from_secs(15);
/// How long one pane watch call is held open before it is opened again, so
/// no deadline overflows; each new watch is told every pane's facts.
const WATCH_SPAN: Duration = Duration::from_secs(24 * 60 * 60);
/// How long a watch that could not be opened waits before it tries again.
const WATCH_RETRY: Duration = Duration::from_secs(1);

/// A machine's holders, reached by its node `link`.
pub struct LinkPanes {
    inner: Arc<Inner>,
}

/// Where the holders' own records go: the diagnostic log of the process
/// that holds them.
pub type Diagnose = Arc<dyn Fn(serde_json::Value) + Send + Sync>;

struct Inner {
    link: Arc<dyn NodeLink>,
    diagnose: Diagnose,
    sinks: Mutex<Sinks>,
    requests: Mutex<(u64, u64)>,
    /// Raised when the engine lets go of these holders: the watch answers
    /// its next report with false and ends, and a watch waiting to open
    /// again is woken by `stop` and ends.
    stopped: Mutex<bool>,
    stop: Condvar,
}

#[derive(Default)]
struct Sinks {
    facts: Option<PaneFactsSink>,
    ends: Option<PaneEnded>,
    /// Whether the watch thread was started.
    watching: bool,
}

impl LinkPanes {
    /// The holders of the machine whose node `link` reaches; what goes
    /// wrong with following them goes to `diagnose`.
    pub fn new(link: Arc<dyn NodeLink>, diagnose: Diagnose) -> Self {
        Self {
            inner: Arc::new(Inner {
                link,
                diagnose,
                sinks: Mutex::default(),
                requests: Mutex::default(),
                stopped: Mutex::new(false),
                stop: Condvar::new(),
            }),
        }
    }

    fn ask(&self, call: PaneCall, wait: Duration) -> Result<serde_json::Value, HolderError> {
        let answer = self
            .inner
            .link
            .call(Call::Pane { call }, wait)
            .map_err(link_failure)?;
        let answer: crate::holders::PaneAnswer = decode(answer)?;
        answer
    }

    fn done(&self, call: PaneCall, wait: Duration) -> Result<(), HolderError> {
        self.ask(call, wait).map(drop)
    }

    fn answer<T: serde::de::DeserializeOwned>(
        &self,
        call: PaneCall,
        wait: Duration,
    ) -> Result<T, HolderError> {
        let value = self.ask(call, wait)?;
        serde_json::from_value(value).map_err(|error| HolderError::Unreachable {
            message: format!("the node answered a pane request in an unexpected shape: {error}"),
        })
    }

    /// Starts the one thread that follows the node's panes, the first time
    /// the engine asks to be told of them.
    fn watch(&self, set: impl FnOnce(&mut Sinks)) {
        let start = {
            let mut sinks = self
                .inner
                .sinks
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            set(&mut sinks);
            !std::mem::replace(&mut sinks.watching, true)
        };
        if !start {
            return;
        }
        let inner = Arc::clone(&self.inner);
        let spawned = std::thread::Builder::new()
            .name("hide-pane-watch".to_owned())
            .spawn(move || inner.follow());
        if let Err(error) = spawned {
            // Without the watch no pane's facts or end reach the engine; the
            // panes still run and answer every other request.
            (self.inner.diagnose)(serde_json::json!({
                "component": "pane_watch",
                "kind": "pane_watch.unstarted",
                "error": error.to_string(),
            }));
        }
    }
}

impl Drop for LinkPanes {
    fn drop(&mut self) {
        *self
            .inner
            .stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = true;
        self.inner.stop.notify_all();
    }
}

impl Inner {
    fn stopped(&self) -> bool {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Holds a pane watch open on the node until the engine lets go or the
    /// link ends, opening it again when it ends any other way.
    fn follow(&self) {
        while !self.stopped() && self.link.closed_reason().is_none() {
            let mut undecoded = None;
            let ended = self
                .link
                .call_with_progress(Call::PaneWatch, WATCH_SPAN, &mut |report| {
                    if self.stopped() {
                        return false;
                    }
                    match serde_json::from_value::<PaneWatchReport>(report) {
                        Ok(report) => {
                            self.tell(report);
                            true
                        }
                        Err(error) => {
                            undecoded = Some(error.to_string());
                            false
                        }
                    }
                });
            if self.stopped() {
                return;
            }
            // A node that refuses the watch refuses it for as long as its
            // link lasts (it runs no holders), so asking again would only
            // repeat the refusal; the next link's engine asks anew.
            if let (None, Err(LinkError::Refused(error))) = (&undecoded, &ended) {
                (self.diagnose)(serde_json::json!({
                    "component": "pane_watch",
                    "kind": "pane_watch.refused",
                    "code": error.code.as_str(),
                    "reason": error.message,
                }));
                return;
            }
            let reason = match (undecoded, ended) {
                (Some(error), _) => format!("a report in an unexpected shape: {error}"),
                (None, Ok(_)) => "the node ended the watch".to_owned(),
                (None, Err(error)) => error.to_string(),
            };
            (self.diagnose)(serde_json::json!({
                "component": "pane_watch",
                "kind": "pane_watch.ended",
                "reason": reason,
            }));
            let stopped = self.stopped.lock().unwrap_or_else(PoisonError::into_inner);
            let (stopped, _) = self
                .stop
                .wait_timeout_while(stopped, WATCH_RETRY, |stopped| !*stopped)
                .unwrap_or_else(PoisonError::into_inner);
            if *stopped {
                return;
            }
        }
    }

    fn tell(&self, report: PaneWatchReport) {
        let (facts, ends) = {
            let sinks = self.sinks.lock().unwrap_or_else(PoisonError::into_inner);
            (sinks.facts.clone(), sinks.ends.clone())
        };
        match report {
            PaneWatchReport::Facts { pane, facts: told } => {
                if let Some(facts) = facts {
                    facts(&pane, &told);
                }
            }
            PaneWatchReport::Ended { pane } => {
                if let Some(ends) = ends {
                    ends(&pane);
                }
            }
            PaneWatchReport::Quiet => {}
        }
    }
}

impl PaneHolders for LinkPanes {
    fn request(&self) -> Result<HolderRequest, HolderError> {
        let mut issued = self
            .inner
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if issued.0 == 0 {
            return Err(HolderError::Refused {
                code: "pane_owner_unavailable".to_owned(),
                message: "pane recovery has not established its owner".to_owned(),
            });
        }
        issued.1 = issued
            .1
            .checked_add(1)
            .ok_or_else(|| HolderError::Refused {
                code: "pane_requests_exhausted".to_owned(),
                message: "pane request numbers are exhausted".to_owned(),
            })?;
        Ok(HolderRequest {
            owner: issued.0,
            number: issued.1,
        })
    }

    fn retire(&self, request: HolderRequest) -> Result<(), HolderError> {
        self.done(PaneCall::Retire { request }, ASK_WAIT)
    }

    fn reserve(
        &self,
        start: &HolderStart,
        previous: Option<u64>,
        request: HolderRequest,
    ) -> Result<HolderReservation, HolderError> {
        self.answer(
            PaneCall::Reserve {
                start: start.clone(),
                previous,
                request,
            },
            ASK_WAIT,
        )
    }

    fn start_reserved(
        &self,
        start: &HolderStart,
        reserved: HolderReservation,
        request: HolderRequest,
    ) -> Result<(), HolderError> {
        self.done(
            PaneCall::StartReserved {
                start: start.clone(),
                reserved,
                request,
            },
            START_WAIT,
        )
    }

    fn cancel(&self, intent: &HolderIntent, request: HolderRequest) -> Result<(), HolderError> {
        self.done(
            PaneCall::Cancel {
                intent: intent.clone(),
                request,
            },
            END_WAIT,
        )
    }

    fn renew(
        &self,
        start: &HolderStart,
        request: HolderRequest,
    ) -> Result<HolderRenewal, HolderError> {
        self.answer(
            PaneCall::Renew {
                start: start.clone(),
                request,
            },
            RENEW_WAIT,
        )
    }

    fn shell_launch(&self) -> Option<ShellLaunch> {
        // The trait answers no failure here: a node that cannot say how its
        // shells start is told apart in the log, and the start goes on as
        // for a shell with no integration.
        match self.answer::<Option<ShellLaunch>>(PaneCall::ShellLaunch, ASK_WAIT) {
            Ok(launch) => launch,
            Err(error) => {
                (self.inner.diagnose)(serde_json::json!({
                    "component": "pane_holders",
                    "kind": "pane_holders.shell_launch_unread",
                    "error": format!("{error:?}"),
                }));
                None
            }
        }
    }

    fn terminate(&self, pane: &str) -> Result<Option<u64>, HolderError> {
        self.answer(
            PaneCall::Terminate {
                pane: pane.to_owned(),
            },
            END_WAIT,
        )
    }

    fn read(&self, pane: &str, lines: u16) -> Result<(String, bool), HolderError> {
        let text: PaneText = self.answer(
            PaneCall::Read {
                pane: pane.to_owned(),
                lines,
                screen_within_ms: None,
            },
            ASK_WAIT,
        )?;
        Ok((text.text, text.truncated))
    }

    fn read_with_screen(
        &self,
        pane: &str,
        lines: u16,
        within: Duration,
    ) -> Result<PaneRead, HolderError> {
        let within = within.min(ASK_WAIT);
        self.answer(
            PaneCall::Read {
                pane: pane.to_owned(),
                lines,
                screen_within_ms: Some(within.as_millis() as u64),
            },
            within,
        )
    }

    fn read_styled(&self, pane: &str, read: StyledRead) -> Result<(String, bool), HolderError> {
        let text: PaneText = self.answer(
            PaneCall::ReadStyled {
                pane: pane.to_owned(),
                read,
            },
            ASK_WAIT,
        )?;
        Ok((text.text, text.truncated))
    }

    fn read_visible(&self, pane: &str) -> Result<String, HolderError> {
        let text: PaneText = self.answer(
            PaneCall::ReadVisible {
                pane: pane.to_owned(),
            },
            ASK_WAIT,
        )?;
        Ok(text.text)
    }

    fn scroll(&self, pane: &str, to: Option<u64>) -> Result<HolderScroll, HolderError> {
        self.answer(
            PaneCall::Scroll {
                pane: pane.to_owned(),
                to,
            },
            ASK_WAIT,
        )
    }

    fn processes(&self, pane: &str, within: Duration) -> Result<HolderProcesses, HolderError> {
        self.answer(
            PaneCall::Processes {
                pane: pane.to_owned(),
            },
            within.min(ASK_WAIT),
        )
    }

    fn process(
        &self,
        pane: &str,
        pid: u32,
        within: Duration,
    ) -> Result<Option<HolderProcess>, HolderError> {
        self.answer(
            PaneCall::Process {
                pane: pane.to_owned(),
                pid,
            },
            within.min(ASK_WAIT),
        )
    }

    fn proof(&self, pane: &str) -> Result<HolderProof, HolderError> {
        self.answer(
            PaneCall::Proof {
                pane: pane.to_owned(),
            },
            ASK_WAIT,
        )
    }

    fn input(&self, pane: &str, input: PaneInput) -> Result<(), HolderError> {
        self.done(
            PaneCall::Input {
                pane: pane.to_owned(),
                input,
            },
            ASK_WAIT,
        )
    }

    fn sleeper_input(&self, pane: &str, input: PaneInput) -> Result<(), HolderError> {
        self.done(
            PaneCall::SleeperInput {
                pane: pane.to_owned(),
                input,
            },
            ASK_WAIT,
        )
    }

    fn letter(
        &self,
        pane: &str,
        text: Vec<PaneInput>,
        submit: PaneInput,
        gap: Duration,
    ) -> Result<(), HolderError> {
        self.done(
            PaneCall::Letter {
                pane: pane.to_owned(),
                text,
                submit,
                gap_ms: u64::try_from(gap.as_millis()).unwrap_or(u64::MAX),
            },
            gap.saturating_add(LETTER_WAIT),
        )
    }

    fn recovered(&self, timeout: Duration) -> Result<HolderRecovery, HolderError> {
        let recovery: HolderRecovery = self.answer(
            PaneCall::Recovered {
                timeout_ms: u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX),
            },
            timeout.saturating_add(ASK_WAIT),
        )?;
        let mut issued = self
            .inner
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if recovery.owner == 0 || (issued.0 != 0 && issued.0 != recovery.owner) {
            return Err(HolderError::Unreachable {
                message: "the recovered pane owner changed on this link".to_owned(),
            });
        }
        issued.0 = recovery.owner;
        // The owner may have numbered for an earlier link already; a number
        // it took is never issued again.
        issued.1 = issued.1.max(recovery.last_request);
        Ok(recovery)
    }

    fn watch_ends(&self, ended: PaneEnded) {
        self.watch(|sinks| sinks.ends = Some(ended));
    }

    fn watch_facts(&self, sink: PaneFactsSink) {
        self.watch(|sinks| sinks.facts = Some(sink));
    }

    fn set_rules(&self, pane: &str, rules: Option<ScreenRules>) -> Result<(), HolderError> {
        self.done(
            PaneCall::SetRules {
                pane: pane.to_owned(),
                rules,
            },
            ASK_WAIT,
        )
    }
}

/// A link that did not carry a pane request, in the holders' words: the
/// node refused it under its own code, or could not be reached.
fn link_failure(error: LinkError) -> HolderError {
    match error {
        LinkError::Refused(error) => HolderError::Refused {
            code: error.code.as_str().to_owned(),
            message: error.message,
        },
        LinkError::NotConnected(message) => HolderError::Refused {
            code: "node_not_connected".to_owned(),
            message,
        },
        LinkError::Busy => HolderError::Refused {
            code: "node_busy".to_owned(),
            message: LinkError::Busy.to_string(),
        },
        error => HolderError::Unreachable {
            message: error.to_string(),
        },
    }
}

fn decode<T: serde::de::DeserializeOwned>(answer: LinkAnswer) -> Result<T, HolderError> {
    let decoded = match answer {
        LinkAnswer::Parsed(value) => serde_json::from_value(value),
        LinkAnswer::Raw(raw) => serde_json::from_str(raw.get()),
    };
    decoded.map_err(|error| HolderError::Unreachable {
        message: format!("the node answered a pane request in an unexpected shape: {error}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BODY: &str = "❯ next";
    const BUDGET: Duration = Duration::from_secs(1);

    /// The read shape a node from before the optional field reads.
    #[derive(Debug, PartialEq, Eq, serde::Deserialize)]
    #[serde(tag = "ask", rename_all = "snake_case")]
    enum OldPaneCall {
        Read { pane: String, lines: u16 },
    }

    struct ReadLink {
        old_node: bool,
    }

    impl NodeLink for ReadLink {
        fn call(&self, call: Call, timeout: Duration) -> Result<LinkAnswer, LinkError> {
            let Call::Pane { call } = call else {
                panic!("expected a pane read");
            };
            let wire = serde_json::to_value(&call).unwrap();
            assert_eq!(
                serde_json::from_value::<OldPaneCall>(wire.clone()).unwrap(),
                OldPaneCall::Read {
                    pane: "p1".to_owned(),
                    lines: 10
                },
            );
            let answer = json!({"Ok": {"text": BODY, "truncated": false}});
            if timeout == ASK_WAIT {
                assert_eq!(wire, json!({"ask": "read", "pane": "p1", "lines": 10}));
                return Ok(answer.into());
            }
            assert_eq!(timeout, BUDGET);
            assert_eq!(wire["screen_within_ms"], 1000);
            if self.old_node {
                return Ok(answer.into());
            }
            Err(LinkError::Unknown(
                "fixture's styled read exceeded its deadline".to_owned(),
            ))
        }
    }

    #[test]
    fn a_pane_read_keeps_the_old_node_wire_and_passes_the_style_deadline() {
        let link = |old_node| LinkPanes::new(Arc::new(ReadLink { old_node }), Arc::new(drop));
        assert_eq!(
            link(true).read_with_screen("p1", 10, BUDGET).unwrap(),
            PaneRead {
                body: PaneText {
                    text: BODY.to_owned(),
                    truncated: false
                },
                screen: None
            },
        );
        let new = link(false);
        assert!(matches!(
            new.read_with_screen("p1", 10, BUDGET),
            Err(HolderError::Unreachable { .. })
        ));
        assert_eq!(new.read("p1", 10).unwrap(), (BODY.to_owned(), false));
    }

    /// A node's recovery answer, as written by its build.
    struct Recovered(serde_json::Value);

    impl NodeLink for Recovered {
        fn call(&self, call: Call, _: Duration) -> Result<LinkAnswer, LinkError> {
            match call {
                Call::Pane {
                    call: PaneCall::Recovered { .. },
                } => Ok(json!({ "Ok": self.0 }).into()),
                other => panic!("expected the recovery, got {other:?}"),
            }
        }
    }

    /// A link to a node whose owner already numbered for an earlier link
    /// numbers after what it took; an older node's answer, which names no
    /// number, is read and numbered from one, as before.
    #[test]
    fn a_link_numbers_its_requests_after_those_its_owner_took() {
        let link = |answer| LinkPanes::new(Arc::new(Recovered(answer)), Arc::new(drop));
        let lists = json!({ "closed": [], "ended": [], "present": [], "recoverable": [] });
        let mut answer = lists.clone();
        answer["owner"] = json!(7);
        answer["last_request"] = json!(5);
        let linked = link(answer);
        linked.recovered(BUDGET).unwrap();
        assert_eq!(
            linked.request().unwrap(),
            HolderRequest {
                owner: 7,
                number: 6
            }
        );
        let mut older = lists;
        older["owner"] = json!(7);
        let linked = link(older);
        assert_eq!(linked.recovered(BUDGET).unwrap().last_request, 0);
        assert_eq!(linked.request().unwrap().number, 1);
    }

    struct TerminateAnswer(serde_json::Value);

    impl NodeLink for TerminateAnswer {
        fn call(&self, call: Call, _: Duration) -> Result<LinkAnswer, LinkError> {
            match call {
                Call::Pane {
                    call: PaneCall::Terminate { .. },
                } => Ok(self.0.clone().into()),
                other => panic!("expected terminate, got {other:?}"),
            }
        }
    }

    /// A current node answers `PaneCall::Terminate` with the settled record's
    /// incarnation; an older node answers `null`, which decodes as `Ok(None)`
    /// (unknown incarnation) rather than `NoPane`.
    #[test]
    fn terminate_reads_settled_incarnation_and_keeps_older_null_wire() {
        let link = |answer| LinkPanes::new(Arc::new(TerminateAnswer(answer)), Arc::new(drop));
        assert_eq!(link(json!({ "Ok": 42 })).terminate("p1").unwrap(), Some(42));
        assert_eq!(link(json!({ "Ok": null })).terminate("p1").unwrap(), None);
        let no_pane = serde_json::to_value(Err::<Option<u64>, _>(HolderError::NoPane {
            message: "gone".to_owned(),
        }))
        .unwrap();
        assert!(matches!(
            link(no_pane).terminate("p1"),
            Err(HolderError::NoPane { .. })
        ));
    }
}
