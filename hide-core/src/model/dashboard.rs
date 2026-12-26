//! The Overview's 모아보기 as a window draws it (`crate::dashboard`).
//!
//! An address can carry a secret in its query, so a row shows an address
//! without it ([`crate::dashboard::shown_address`]); the whole one is in the
//! browser inventory alone, once the page is open.

#[cfg(test)]
use schemars::JsonSchema;
use serde::Serialize;

pub use crate::dashboard::Group as DashboardGroup;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "Dashboard"))]
pub struct DashboardSnapshot {
    /// Every listed page, the pinned first in their order, then the servers
    /// that run and the pages agents made, newest first.
    pub pages: Vec<DashboardPageRow>,
    /// The latest answers to what windows asked, oldest first.
    pub answers: Vec<DashboardAnswer>,
}

impl DashboardSnapshot {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.answers.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DashboardPageKind {
    /// An HTML file of a project.
    File,
    /// A web address.
    Address,
    /// An HTML file outside every project.
    Outside,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DashboardPageState {
    /// There is nothing to say of it.
    Plain,
    /// Its web server runs.
    On,
    /// Its web server does not run.
    Off,
    /// Its file is gone.
    Missing,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DashboardPage"))]
pub struct DashboardPageRow {
    pub id: String,
    pub device_id: String,
    /// The project checkout it is a page of; absent for one of no project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkout_path: Option<String>,
    pub kind: DashboardPageKind,
    pub group: DashboardGroup,
    /// The name it was given, and the title its page says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its file's name, or its address as it may be shown.
    pub label: String,
    /// An outside file's grant, which the window that holds it opens it by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grant: Option<String>,
    /// A web server was seen at its address.
    pub served: bool,
    pub state: DashboardPageState,
    pub at_unix_ms: u64,
    /// When its server stopped, if Hide saw it stop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_unix_ms: Option<u64>,
    /// Its picture's name (`requestStillBytes` in the shell).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub still: Option<String>,
    /// It stays on the list once its pin is taken away.
    pub stays: bool,
}

/// The View that shows a page.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DashboardView {
    pub device_id: String,
    pub path: String,
    pub display_id: String,
}

/// What became of one ask that named itself.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct DashboardAnswer {
    pub request_id: String,
    /// Why nothing was done, as a code the shell has words for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// An open's View.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<DashboardView>,
}
