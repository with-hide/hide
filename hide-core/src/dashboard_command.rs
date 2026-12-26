//! `hide dashboard`: an agent, or a person at a terminal, puts a page on the
//! Overview's 모아보기, lists what is there and takes one off
//! (`docs/ui-behavior/dashboard.md`). An add pins the page, as the window's
//! own does, and the same page added twice is one.
//!
//! The runtime plans an add under its lock and hands it back; the daemon
//! reads the file it names off the owner thread with [`Prepared::run`].

use std::sync::{Mutex, Weak};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::handle::ChangeNotifier;
use crate::recover::lock;
use crate::runtime::Runtime;
use crate::runtime::dashboard::AddAsk;
pub use crate::runtime::dashboard::AddedPage;
use crate::schema::answer_schema;
use crate::workspace_control::Refusal;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum DashboardCommand {
    Add {
        #[serde(flatten)]
        what: AddedPage,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    List,
    Remove {
        id: String,
    },
}

/// One page as the commands answer it.
#[derive(Serialize, JsonSchema)]
pub struct DashboardLine {
    /// What `hide dashboard remove` names it by.
    pub id: String,
    /// The name its tile shows, when it was given one or its page says one.
    pub name: Option<String>,
    /// Its file's name, or its address without a sign-in or a query.
    pub label: String,
    /// `file`, `address`, or `outside` for a file of no project.
    pub kind: String,
    /// Where it stands: `pinned`, `server` for a web server that runs, or
    /// `made` for a page an agent made.
    pub group: String,
    /// `on` or `off` for a page of a web server Hide saw, `missing` for a
    /// file that is gone, else `plain`.
    pub state: String,
    /// The project checkout it is a page of.
    pub checkout_path: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct DashboardAdded {
    pub page: DashboardLine,
}

#[derive(Serialize, JsonSchema)]
pub struct DashboardListed {
    /// The pages of the caller's device, in the order they are drawn.
    pub pages: Vec<DashboardLine>,
}

#[derive(Serialize, JsonSchema)]
pub struct DashboardRemoved {
    /// The page taken off. Its file and its server are as they were.
    pub id: String,
}

/// The schemas of the answers, for the CLI contract.
pub fn answer_schemas() -> Vec<(&'static str, Value)> {
    vec![
        ("dashboard_page", answer_schema::<DashboardAdded>()),
        ("dashboard_list", answer_schema::<DashboardListed>()),
        ("dashboard_removed", answer_schema::<DashboardRemoved>()),
    ]
}

/// What a `hide dashboard` command can refuse.
pub const REFUSALS: &[&str] = &[
    "invalid_address",
    "not_html",
    "html_unavailable",
    "outside_checkout",
    "path_outside_checkout",
    "outside_file_on_device",
    "device_not_connected",
    "project_gone",
    "pin_limit",
    "page_unknown",
    "dashboard_unavailable",
];

pub const UNAVAILABLE: Refusal = Refusal {
    reason: "dashboard_unavailable",
    next_action: "Reconnect Hide and retry",
};

/// A command planned under the lock: its answer, or the add still to read.
pub struct Prepared {
    pub(crate) work: Work,
    pub(crate) runtime: Weak<Mutex<Runtime>>,
    pub(crate) notifier: ChangeNotifier,
}

pub(crate) enum Work {
    Ready(Value),
    Add(Box<AddAsk>),
}

impl Prepared {
    /// Reads the file an add names and makes the add. Never on the owner
    /// thread or under the lock.
    pub fn run(self) -> Result<Value, Refusal> {
        let mut ask = match self.work {
            Work::Ready(answer) => return Ok(answer),
            Work::Add(ask) => ask,
        };
        let material = ask.read()?;
        let runtime = self.runtime.upgrade().ok_or(UNAVAILABLE)?;
        let answer = {
            let mut runtime = lock(&runtime);
            let id = runtime.commit_dashboard_add(*ask, material)?;
            runtime
                .dashboard_line(&id)
                .map(|page| DashboardAdded { page })
        };
        self.notifier.notify();
        answer
            .map(|answer| serde_json::to_value(answer).expect("a page serializes"))
            .ok_or(UNAVAILABLE)
    }
}
