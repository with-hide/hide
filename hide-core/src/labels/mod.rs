//! Agent labels, made by the core (PRD labels-in-hided).
//!
//! What each agent pane is doing (the session's goal, one line for its turn,
//! how the turn ended) used to come from a separate plugin through
//! pane tokens. The core now makes them itself: each engine's
//! session-sync coordinator owns a [`worker::LabelWorker`], the
//! core owns one [`analyzer::LabelAnalyzer`] for all of them, and
//! [`store::LabelStore`] keeps `labels.json` beside the daemon's state.
//! `docs/status-model.md` owns how labels reach the screen.

pub(crate) mod analysis;
pub(crate) mod analyzer;
mod context_label;
pub(crate) mod facts;
pub(crate) mod generator;
mod import;
pub(crate) mod input;
pub(crate) mod overlay;
pub(crate) mod record;
mod session_watch;
pub(crate) mod store;
pub(crate) mod worker;

#[cfg(test)]
pub(crate) mod tests;

/// The store key of a device's or linked node's records, which stay in
/// memory (`store`).
pub(crate) fn device_target(device: &str) -> String {
    format!("device:{device}")
}

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use hide_node_link::protocol::Call;
use hide_session::label_transcript::{LabelTranscript, LabelTranscriptRequest};

use crate::node_access::{LinkError, NodeLink, call_as};
use crate::runtime::Runtime;
use analyzer::LabelAnalyzer;
use generator::LockPlace;
use store::LabelStore;
use worker::{LabelWorker, ReadFailure, TranscriptSource, Wake, WorkerConfig};

/// A device read waits at most this long for its helper.
const DEVICE_READ_TIMEOUT: Duration = Duration::from_secs(15);

/// What every coordinator's worker shares: the store and the analyzer.
pub(crate) struct LabelServices {
    pub(crate) ledger: Arc<Mutex<Option<crate::links::worker::LinkClient>>>,
    pub(crate) suggestions: worker::SuggestionsHandle,
    pub(crate) store: Arc<LabelStore>,
    pub(crate) analyzer: Arc<LabelAnalyzer>,
    /// How the agent Hide AI runs on stood at the analyzer's last job.
    pub(crate) standing: Arc<crate::ai::AiStanding>,
    /// The operator's submits the runtime records for every worker.
    pub(crate) input: Arc<input::OperatorInput>,
    /// Wakes this Mac's worker, for news that reaches the runtime rather
    /// than its coordinator (new pull request creation times).
    local_wake: Mutex<Option<Wake>>,
    home: Option<PathBuf>,
}

impl LabelServices {
    /// Opens the store beside `state_dir` and starts the analyzer, which
    /// reads the operator's provider choice from the runtime before each
    /// analysis, or from the saved file while the runtime has not read it
    /// yet, so no conversation goes to a provider the operator did not
    /// choose.
    pub(crate) fn start(
        state_dir: Option<&Path>,
        home: Option<PathBuf>,
        runtime: Weak<Mutex<Runtime>>,
        node: &crate::node::NodeId,
        machines: crate::ai::AiMachines,
        gate: Arc<hide_ai::UsageLimits>,
        usage: Arc<dyn hide_ai::AiUsageSink>,
    ) -> Result<Self, String> {
        let store = Arc::new(LabelStore::open(state_dir, home.as_deref(), node.as_str()));
        let settings_home = home.clone();
        let standing = Arc::new(crate::ai::AiStanding::default());
        let analyzer = LabelAnalyzer::spawn(
            Box::new(move || analysis_settings(&runtime, settings_home.as_deref())),
            Arc::clone(&standing),
            machines,
            gate,
            usage,
        )?;
        Ok(Self {
            ledger: Arc::default(),
            suggestions: Arc::default(),
            store,
            analyzer: Arc::new(analyzer),
            standing,
            input: Arc::new(input::OperatorInput::new(node.as_str())),
            local_wake: Mutex::new(None),
            home,
        })
    }

    /// The worker for this machine's engine, whose folder is `scope`, reading
    /// conversations through the core's own node and asking in `language`.
    pub(crate) fn local_worker(
        &self,
        scope: &Path,
        node: Arc<dyn NodeLink>,
        wake: Wake,
        language: hide_ai::OutputLanguage,
        engine: crate::engine::SharedEngine,
    ) -> Result<Option<LabelWorker>, String> {
        if self.home.is_none() {
            return Ok(None);
        }
        *self
            .local_wake
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(Arc::clone(&wake));
        LabelWorker::spawn(
            WorkerConfig {
                target: self.store.node().to_owned(),
                lock: LockPlace {
                    node: own_channel(&node),
                    scope: Some(scope.display().to_string()),
                },
                input: Arc::clone(&self.input),
                ledger: Arc::clone(&self.ledger),
                suggestions: Arc::clone(&self.suggestions),
                language,
                start_delay: worker::START_DELAY,
                watch_sessions: true,
            },
            Arc::clone(&self.store),
            Arc::clone(&self.analyzer),
            Arc::new(NodeTranscripts::new(own_channel(&node)).with_engine(engine)),
            wake,
        )
        .map(Some)
    }

    /// Wakes this Mac's worker, which takes the runtime's news on its wake.
    pub(crate) fn wake_local(&self) {
        let wake = self
            .local_wake
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    /// The worker for a device's engine, reading through its helper
    /// and asking in the core's `language`, not the device's.
    pub(crate) fn device_worker(
        &self,
        device_id: &str,
        runtime: Weak<Mutex<Runtime>>,
        wake: Wake,
        language: hide_ai::OutputLanguage,
        engine: crate::engine::SharedEngine,
    ) -> Result<LabelWorker, String> {
        LabelWorker::spawn(
            WorkerConfig {
                target: device_target(device_id),
                // Only this core opens the device's engine, so there is no
                // other daemon to meet.
                lock: LockPlace {
                    node: device_channel(device_id, runtime.clone()),
                    scope: None,
                },
                input: Arc::clone(&self.input),
                ledger: Arc::clone(&self.ledger),
                suggestions: Arc::clone(&self.suggestions),
                language,
                start_delay: worker::START_DELAY,
                watch_sessions: true,
            },
            Arc::clone(&self.store),
            Arc::clone(&self.analyzer),
            Arc::new(NodeTranscripts::new(device_channel(device_id, runtime)).with_engine(engine)),
            wake,
        )
    }
}

/// The provider choice an analysis runs with: the runtime's once it has read
/// the settings, the saved file before then, and the defaults only when no
/// choice was saved or the file cannot be read, which is logged.
pub(crate) fn analysis_settings(
    runtime: &Weak<Mutex<Runtime>>,
    home: Option<&Path>,
) -> hide_ai::AiSettings {
    let loaded = runtime.upgrade().and_then(|runtime| {
        runtime
            .lock()
            .ok()
            .and_then(|guard| guard.label_ai_settings())
    });
    if let Some(settings) = loaded {
        return settings;
    }
    let Some(home) = home else {
        return hide_ai::AiSettings::default();
    };
    hide_ai::settings::load(home).unwrap_or_else(|error| {
        crate::diagnostic!(serde_json::json!({
            "component": "labels",
            "kind": "settings.unreadable",
            "message": error.to_string(),
        }));
        hide_ai::AiSettings::default()
    })
}

/// The device helper's channel when it has one, or the stable reason it does
/// not (no connection yet, a helper still starting).
pub(crate) type ChannelSource =
    Box<dyn Fn() -> Result<Arc<dyn NodeLink>, &'static str> + Send + Sync>;

/// A node's conversations, read on its machine and brought here in memory
/// only (PRD D-03); nothing of them is stored. The core's own node answers in
/// process, a device's through its helper.
pub(crate) struct NodeTranscripts {
    channel: ChannelSource,
    engine: Option<crate::engine::SharedEngine>,
}

impl NodeTranscripts {
    pub(crate) fn new(channel: ChannelSource) -> Self {
        Self {
            channel,
            engine: None,
        }
    }

    fn with_engine(mut self, engine: crate::engine::SharedEngine) -> Self {
        self.engine = Some(engine);
        self
    }
}

/// The core's own node, which is always there.
fn own_channel(node: &Arc<dyn NodeLink>) -> ChannelSource {
    let node = Arc::clone(node);
    Box::new(move || Ok(Arc::clone(&node)))
}

/// The registered device's helper, taken under a brief runtime lock; the
/// call itself runs outside it.
fn device_channel(device_id: &str, runtime: Weak<Mutex<Runtime>>) -> ChannelSource {
    let device_id = device_id.to_owned();
    Box::new(move || {
        let runtime = runtime.upgrade().ok_or("runtime_gone")?;
        let mut guard = runtime.lock().map_err(|_| "runtime_poisoned")?;
        guard
            .node_link(&device_id)
            .map_err(|_| "device_helper_not_ready")
    })
}

impl TranscriptSource for NodeTranscripts {
    fn resolve(
        &self,
        pane: &str,
        agent: hide_session::Agent,
    ) -> Result<Option<(String, String)>, ReadFailure> {
        let engine = self
            .engine
            .as_ref()
            .ok_or_else(|| ReadFailure::Unavailable("session_process_unavailable".into()))?;
        engine
            .resumed_session(
                crate::engine::Wait::Small(Duration::from_secs(1)),
                pane,
                agent,
            )
            .map_err(|error| match error {
                crate::engine::EngineError::Request(detail)
                | crate::engine::EngineError::Answer(detail) => ReadFailure::Refused(detail),
                _ => ReadFailure::Unavailable("session_process_unavailable".into()),
            })
    }

    fn node(&self) -> Result<Arc<dyn NodeLink>, String> {
        (self.channel)().map_err(str::to_owned)
    }

    fn read(&self, request: &LabelTranscriptRequest) -> Result<LabelTranscript, ReadFailure> {
        let channel =
            (self.channel)().map_err(|reason| ReadFailure::Unavailable(reason.to_owned()))?;
        call_as::<LabelTranscript>(
            channel.as_ref(),
            Call::LabelTranscript {
                request: Box::new(request.clone()),
            },
            DEVICE_READ_TIMEOUT,
        )
        .map_err(|error| match error {
            LinkError::NotConnected(_) => {
                ReadFailure::Unavailable("device_helper_not_connected".to_owned())
            }
            LinkError::Busy => ReadFailure::Unavailable("device_helper_busy".to_owned()),
            LinkError::Unknown(_) => ReadFailure::Unavailable("device_helper_unknown".to_owned()),
            // A helper older than protocol 12 does not know the call; the
            // device's kit status already offers the reinstall (B15).
            LinkError::Refused(error)
                if error.code == hide_node_link::ErrorCode::InvalidRequest =>
            {
                ReadFailure::Refused("device_helper_unsupported".to_owned())
            }
            LinkError::Refused(error) if error.code == hide_node_link::ErrorCode::Busy => {
                ReadFailure::Pending(error.message)
            }
            LinkError::Refused(error) => ReadFailure::Refused(error.message),
        })
    }
}

/// Hide AI's read of one Hide Bot reply: the turn end's one line, which
/// the thread's row shows as the reply's summary (D-30), and whether the
/// reply ends on a question for the operator (D-11, D-29).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeskReplyRead {
    /// Only the first batch also judges the reply's row.
    pub(crate) verdict: Option<(String, bool)>,
    pub(crate) relayed: Vec<(String, u64)>,
}

pub(crate) struct DeskReplyQuestion {
    pub(crate) key: (String, u64),
    pub(crate) name: String,
    pub(crate) text: String,
}

/// Each reply gets one judgment, and every handed question fits across its batches.
const DESK_RELAY_BATCH: usize =
    crate::links::ledger::TURN_MISSED_LIMIT - crate::links::ledger::NEW_MISSED_LIMIT;

pub(crate) fn desk_reply_jobs(
    language: hide_ai::OutputLanguage,
    thread: u64,
    reply_item: u64,
    operator: &str,
    reply: &str,
    questions: &[DeskReplyQuestion],
    done: impl Fn(Option<DeskReplyRead>) + Send + Clone + 'static,
) -> Vec<analyzer::AnalysisJob> {
    // A reply with no child questions still needs its own verdict.
    questions
        .is_empty()
        .then_some(&questions[..0])
        .into_iter()
        .chain(questions.chunks(DESK_RELAY_BATCH))
        .enumerate()
        .map(move |(batch, questions)| {
            desk_reply_job(
                language,
                thread,
                reply_item,
                operator,
                reply,
                questions,
                batch,
                done.clone(),
            )
        })
        .collect()
}

/// The Hide AI ask about Hide Bot's reply (PRD hide-bot-threads D-11, D-29,
/// D-30): the turn-end judgment of a root session, over the operator's
/// message and the reply. Each batch reports the questions it identified,
/// and the first also supplies the thread row's verdict.
#[allow(clippy::too_many_arguments)]
fn desk_reply_job(
    language: hide_ai::OutputLanguage,
    thread: u64,
    reply_item: u64,
    operator: &str,
    reply: &str,
    questions: &[DeskReplyQuestion],
    batch: usize,
    done: impl FnOnce(Option<DeskReplyRead>) + Send + 'static,
) -> analyzer::AnalysisJob {
    use hide_session::label_transcript::{LabelEvent, LabelEventKind};
    let event = |kind, text: &str| LabelEvent {
        kind,
        at_unix_ms: 0,
        text: text.to_owned(),
        offset: 0,
        images: 0,
        sender: None,
    };
    let events = [
        event(LabelEventKind::Human, operator),
        event(LabelEventKind::Assistant, reply),
    ];
    let mut context = format!(
        "{}{}",
        context_label::session_role(false),
        analysis::analysis_context(
            &events,
            &|event| event.kind == LabelEventKind::Human,
            &[],
            0
        )
    );
    let answer = analysis::turn_answer(&events);
    let mut question_keys = Vec::with_capacity(questions.len());
    if !questions.is_empty() {
        let open: Vec<_> = questions
            .iter()
            .enumerate()
            .map(|(id, question)| {
                question_keys.push(question.key.clone());
                serde_json::json!({"id": format!("child-{id}"), "kind": "ask", "text": format!("{}: {}", question.name, question.text)})
            })
            .collect();
        context.push_str(&analysis::redact(&format!(
            "\n<open-missed>{}</open-missed>",
            serde_json::Value::Array(open)
        )));
        // The summary needs the end of the reply. A relayed question can be
        // anywhere in it. Use the same masked reply we check the quotes against,
        // bounded by the Desk reply limit before it reaches the analyzer.
        context.push_str("\n<complete-reply>");
        context.push_str(&answer);
        context.push_str("</complete-reply>");
    }
    let mut request = context_label::request(
        analysis::AnalysisPhase::TurnEnd,
        language,
        &format!("desk/{thread}"),
        format!("desk-{thread}-{reply_item}-{batch}"),
        &context,
    );
    if !question_keys.is_empty() {
        request.system.push_str(" The open questions are from child sessions. For each whose decision or question the assistant actually put to the operator anywhere in <complete-reply>, set same_as to that child's question ID, addressed_to to operator, and quote the exact words that convey that question. A progress report, a reference to the child, or a generic mention of questions does not convey a specific question. Keep distinct child questions distinct.");
    }
    analyzer::AnalysisJob {
        phase: analysis::AnalysisPhase::TurnEnd,
        request,
        done: Box::new(move |result| {
            done(result.ok().map(|(_, analysis)| {
                let mut relayed: Vec<_> = analysis
                    .work
                    .iter()
                    .flat_map(|work| work.relayed_questions(&answer))
                    .filter_map(|id| id.strip_prefix("child-")?.parse::<usize>().ok())
                    .filter_map(|at| question_keys.get(at).cloned())
                    .collect();
                relayed.sort_unstable();
                relayed.dedup();
                DeskReplyRead {
                    verdict: (batch == 0)
                        .then_some((analysis.line, analysis.end == analysis::LabelEnd::Question)),
                    relayed,
                }
            }))
        }),
    }
}
