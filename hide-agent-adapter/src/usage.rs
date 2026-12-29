//! Complete usage declarations. Sources are added only with their readers.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const SHIPPED_USAGE_LAYER: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "support", content = "detail", rename_all = "snake_case")]
pub enum Support<S, A = Absence> {
    Supported(S),
    Unsupported(A),
}

impl<S: Copy, A: Copy> Support<S, A> {
    /// Presence and fallback queries also used by existing optional-capability callers.
    pub const fn is_some(self) -> bool {
        matches!(self, Self::Supported(_))
    }

    pub const fn supported(self) -> Option<S> {
        match self {
            Self::Supported(value) => Some(value),
            Self::Unsupported(_) => None,
        }
    }

    pub const fn or(self, fallback: Option<S>) -> Option<S> {
        match self {
            Self::Supported(value) => Some(value),
            Self::Unsupported(_) => fallback,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Absence {
    pub kind: AbsenceKind,
    pub reason: &'static str,
    pub would_change: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AbsenceKind {
    NoSuchData,
    Excluded,
    NotBuilt { layer: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitSource {
    /// Claude Code's account usage endpoint, read with Claude Code's own
    /// login, or `claude -p /usage` when that read fails.
    ClaudeUsage,
    CodexUsage,
    /// `agy -p "/usage" --output-format json`, which asks agy's server for
    /// its weekly and five-hour buckets without a model call.
    AntigravityUsage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    FiveHour,
    Weekly,
    Monthly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Always,
    PlanDependent,
}

impl LimitSource {
    pub const ALL: [Self; 3] = [Self::ClaudeUsage, Self::CodexUsage, Self::AntigravityUsage];

    /// Every source answers a weekly window; a five-hour or monthly one
    /// exists only on the plans that have it: Claude's endpoint answers a
    /// null five-hour window, and `/usage` prints no `Current session` line,
    /// for a plan without one.
    pub const fn presence(self, window: WindowKind) -> Presence {
        match window {
            WindowKind::Weekly => Presence::Always,
            WindowKind::FiveHour | WindowKind::Monthly => Presence::PlanDependent,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenSource {
    ClaudeTranscript,
    CodexRollout,
    GrokUpdates,
    PiSession,
    OmpSession,
    GjcSession,
    /// The per-call token counts of agy's `transcript_full.jsonl`.
    AntigravityTranscript,
    /// The calls Hermes Agent's plugin hook tells Hide, which keeps them in
    /// files of its own (`hide_session::usage::kept`).
    HermesHook,
    /// The tokens each message of OpenCode's database carries.
    #[serde(rename = "opencode_messages")]
    OpenCodeMessages,
}
impl TokenSource {
    pub const fn format(self) -> crate::SessionFormat {
        match self {
            Self::ClaudeTranscript => crate::SessionFormat::Claude,
            Self::CodexRollout => crate::SessionFormat::Codex,
            Self::GrokUpdates => crate::SessionFormat::Grok,
            Self::PiSession => crate::SessionFormat::Pi,
            Self::OmpSession => crate::SessionFormat::Omp,
            Self::GjcSession => crate::SessionFormat::Gjc,
            Self::AntigravityTranscript => crate::SessionFormat::Antigravity,
            Self::HermesHook => crate::SessionFormat::Hermes,
            Self::OpenCodeMessages => crate::SessionFormat::OpenCode,
        }
    }

    /// Whether the records write one call several times as it grows: Claude
    /// Code's transcript writes successive views of one message, each with the
    /// call's tokens so far.
    pub const fn repeats_calls(self) -> bool {
        matches!(self, Self::ClaudeTranscript)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CostBasis {
    Recorded,
    PublicTable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelFrom {
    UsageRecord,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributionFrom {
    UsageRecord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct UsageDeclaration {
    pub limits: LimitDeclaration,
    pub tokens: Support<TokenSource>,
    pub cost: Support<CostBasis>,
    pub models: Support<ModelFrom>,
    pub attribution: Attribution,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LimitDeclaration {
    pub five_hour: Support<LimitSource>,
    pub weekly: Support<LimitSource>,
    pub scoped: Support<LimitSource>,
    pub monthly: Support<LimitSource>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Attribution {
    pub session: Support<AttributionFrom>,
    pub project: Support<AttributionFrom>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", content = "source", rename_all = "snake_case")]
pub enum UsageSource {
    Limit(LimitSource),
    Tokens(TokenSource),
    Cost(CostBasis),
    Models(ModelFrom),
    Attribution(AttributionFrom),
}

impl<S: Copy> Support<S> {
    fn map(self, source: impl FnOnce(S) -> UsageSource) -> Support<UsageSource> {
        match self {
            Self::Supported(value) => Support::Supported(source(value)),
            Self::Unsupported(absence) => Support::Unsupported(absence),
        }
    }
}

impl UsageDeclaration {
    /// Exhaustive destructuring makes every added capability join the
    /// exporter, scheduler and contract validation in the same change.
    pub fn cells(self) -> [(&'static str, Support<UsageSource>); 9] {
        let Self {
            limits,
            tokens,
            cost,
            models,
            attribution,
        } = self;
        let LimitDeclaration {
            five_hour,
            weekly,
            scoped,
            monthly,
        } = limits;
        let Attribution { session, project } = attribution;
        [
            ("five_hour", five_hour.map(UsageSource::Limit)),
            ("weekly", weekly.map(UsageSource::Limit)),
            ("scoped", scoped.map(UsageSource::Limit)),
            ("monthly", monthly.map(UsageSource::Limit)),
            ("tokens", tokens.map(UsageSource::Tokens)),
            ("cost", cost.map(UsageSource::Cost)),
            ("models", models.map(UsageSource::Models)),
            ("session", session.map(UsageSource::Attribution)),
            ("project", project.map(UsageSource::Attribution)),
        ]
    }

    pub fn limit_sources(self) -> impl Iterator<Item = LimitSource> {
        LimitSource::ALL.into_iter().filter(move |source| {
            self.cells()
                .into_iter()
                .any(|(_, cell)| cell == Support::Supported(UsageSource::Limit(*source)))
        })
    }

    pub const fn window(self, kind: WindowKind) -> Support<LimitSource> {
        match kind {
            WindowKind::FiveHour => self.limits.five_hour,
            WindowKind::Weekly => self.limits.weekly,
            WindowKind::Monthly => self.limits.monthly,
        }
    }
}

pub const fn absent<S>(
    kind: AbsenceKind,
    reason: &'static str,
    would_change: &'static str,
) -> Support<S> {
    Support::Unsupported(Absence {
        kind,
        reason,
        would_change,
    })
}

pub const fn not_built<S>(layer: u8) -> Support<S> {
    absent(
        AbsenceKind::NotBuilt { layer },
        "The usage reader is not built yet.",
        "Ship the declared usage layer and its reader.",
    )
}

/// The documentation table shares the exhaustive coverage walk with JSON.
pub fn coverage_markdown() -> String {
    let mut out = String::from(
        "| Agent | 5h | Weekly | Scoped | Monthly | Tokens | Cost | Models | Session | Project |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for row in crate::ADAPTERS {
        out.push_str(&format!("| {} |", row.label));
        for (_, cell) in row.usage.cells() {
            let value = match cell {
                Support::Supported(_) => "Supported".into(),
                Support::Unsupported(absence) => match absence.kind {
                    AbsenceKind::NoSuchData => "No such data".into(),
                    AbsenceKind::Excluded => "Excluded".into(),
                    AbsenceKind::NotBuilt { layer } => format!("Not built (L{layer})"),
                },
            };
            out.push_str(&format!(" {value} |"));
        }
        out.push('\n');
    }
    out
}
