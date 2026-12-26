//! The Overview's `모아보기` in the runtime (`crate::dashboard` holds the list
//! and its rules, `docs/ui-behavior/dashboard.md` what the operator gets).
//!
//! Nothing here polls. The list is fed from what the core already holds:
//! - the HTML agents opened, from the Views, each time the browser inventory
//!   is built again;
//! - the web servers that run, from each machine's reading of its ports;
//! - the pictures, from the one stills worker (`mission_stills.rs`), when a
//!   window draws a page anyway.
//!
//! A page opened whole is the View that shows it, wherever that View stands.
//! With no such View the page is *held*: a browser View on no desk and no
//! shelf, keyed to its project's checkout, so it has that checkout's storage
//! and file boundary, and a later open of the same page in the project takes
//! that very View onto a desk without a load. A page of no project is held
//! under [`NO_PROJECT_PATH`]. Held Views are this process's alone: they are
//! stored nowhere, listed to no agent and count in no pane's Views.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::time::Duration;

use hide_node_link::cleanup::PathState;
use hide_node_link::protocol::Call;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Runtime;
use super::workspace_view::{AreaIntent, WorkspaceKey};
use crate::dashboard::{
    Dashboard, DashboardError, Group, SeenPage, SeenServer, Target, shown_address,
};
use crate::dashboard_command::{
    DashboardCommand, DashboardLine, DashboardListed, DashboardRemoved, Prepared, Work,
};
use crate::latest_file::{LatestFile, Written};
use crate::missions::PageStill;
use crate::model::{
    BrowserAreaScopeRow, BrowserViewInventoryRow, DashboardAnswer, DashboardPageKind,
    DashboardPageRow, DashboardPageState, DashboardView, ListeningPortSnapshot, WebPage,
};
use crate::view_layout::{Display, DisplayKind, ExternalFile, ExternalKind, Layout, file_of_page};
use crate::workspace_control::{ActionMaterial, ActionSource, Refusal, checkout_caller_id};
use crate::workspace_views::Place;

/// The area a held View stands in, as the inventory names it.
pub(super) const HELD_AREA: &str = "held";
/// The checkout a held page of no project is keyed under: no folder is
/// spelled so, and no checkout is registered under it.
pub(super) const NO_PROJECT_PATH: &str = "hide:dashboard";
/// The most pages held at once, as many as the desktop app keeps live; the
/// one opened longest ago closes for another.
const HELD_PAGES: usize = 12;
/// The answers kept for the windows that asked.
const ANSWERS_KEPT: usize = 16;
/// How long a machine may take to say which files are still there.
const LOOK_WAIT: Duration = Duration::from_secs(10);
/// The saves whose let-go pictures are still waited for, while the disk
/// refuses them; the oldest is given up past it.
const LETTING_GO_KEPT: usize = 64;

/// A page held for `모아보기` alone.
#[derive(Debug)]
struct Held {
    key: WorkspaceKey,
    /// The page of the list it was opened for.
    page: String,
    display: Display,
}

/// What a View shows, as a page of the list compares it.
fn shown_as(display: &Display) -> (Option<&str>, Option<&str>) {
    (
        display.url.as_deref(),
        display.external.as_ref().map(|file| file.grant.as_str()),
    )
}

#[derive(Default)]
pub(super) struct DashboardState {
    pub(super) book: Dashboard,
    store: Option<LatestFile<Dashboard>>,
    /// Raised at every change of what the window draws.
    edit: u64,
    /// The browser inventory's revision the Views were last read at.
    views_read: Option<u64>,
    held: Vec<Held>,
    held_next: u64,
    /// The View each page was last opened in, by the page's id. A page that
    /// moved on by itself, as one that sends to a sign-in does, no longer
    /// has the address it was opened at, and is that same View.
    opened: HashMap<String, (WorkspaceKey, String)>,
    /// The pages whose file was not there at the last look, by id.
    missing: BTreeSet<String>,
    /// The machines being asked whether the files are there.
    looking: HashSet<String>,
    answers: VecDeque<DashboardAnswer>,
    /// Pictures the list let go of whose save has not reached the disk: the
    /// file may still name them, so they stay until it no longer does.
    letting_go: VecDeque<(Written, BTreeSet<String>)>,
    /// The picture names last handed to the stills worker.
    names_told: Option<BTreeSet<String>>,
}

impl DashboardState {
    /// The pictures the list keeps, and those its file may still name, when
    /// they moved since the last look.
    pub(super) fn take_still_names(&mut self) -> Option<BTreeSet<String>> {
        self.letting_go
            .retain(|(written, _)| written.wait(Duration::ZERO).is_err());
        let mut names = self.book.still_names();
        for (_, gone) in &self.letting_go {
            names.extend(gone.iter().cloned());
        }
        if self.names_told.as_ref() == Some(&names) {
            return None;
        }
        self.names_told = Some(names.clone());
        Some(names)
    }
}

/// What `모아보기` asks, one intent an event.
#[derive(Debug, Deserialize)]
#[serde(tag = "call", rename_all = "snake_case")]
pub(super) enum DashboardEvent {
    /// Open the page whole: the answer names the View that shows it.
    Open {
        id: String,
        request_id: String,
    },
    /// Open the page as a View in its project and go there.
    View {
        id: String,
    },
    /// The page open whole goes to `url` where it stands.
    Go {
        workspace: super::view_areas::ViewWorkspace,
        display_id: String,
        url: String,
    },
    Pin {
        id: String,
        on: bool,
    },
    Rename {
        id: String,
        name: String,
    },
    Remove {
        id: String,
    },
    /// Add an address or an HTML file and pin it, or point the pinned page
    /// `replace` at it.
    Add {
        device_id: String,
        #[serde(flatten)]
        what: AddedPage,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        replace: Option<String>,
        request_id: String,
    },
    /// The tab came on screen: whether each page's file is there is asked
    /// once, on the machine that holds it.
    Look {
        device_id: String,
    },
}

/// A page as it is added: its address, a checkout's file by its `file:`
/// address, or a file outside every checkout by the desktop app's grant.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum AddedPage {
    Url { url: String },
    Outside { grant: String, file_name: String },
}

impl DashboardEvent {
    pub(super) const KINDS: [&'static str; 8] = [
        "dashboard_open",
        "dashboard_view",
        "dashboard_go",
        "dashboard_pin",
        "dashboard_rename",
        "dashboard_remove",
        "dashboard_add",
        "dashboard_look",
    ];

    pub(super) fn decode(kind: &str, payload: Value) -> Option<Self> {
        let call = kind.strip_prefix("dashboard_")?;
        let Value::Object(mut payload) = payload else {
            return None;
        };
        payload.insert("call".into(), Value::String(call.into()));
        serde_json::from_value(Value::Object(payload)).ok()
    }
}

/// `external_page_state`: an outside HTML page as the window draws it. It
/// carries no address, which only that window knows; its picture waits for
/// it as a web page's does for `browser_state`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExternalPageStatePayload {
    pub(super) workspace: super::view_areas::ViewWorkspace,
    pub(super) display_id: String,
    pub(super) load: u64,
    pub(super) loading: bool,
    pub(super) failed: bool,
    pub(super) shown: bool,
    #[serde(default)]
    pub(super) loads: Option<u64>,
}

/// An add whose file, if it names one, is still to be read on its machine,
/// off the runtime's lock.
pub struct AddAsk {
    device_id: String,
    checkout: Option<String>,
    what: AddedPage,
    name: Option<String>,
    replace: Option<String>,
    source: Option<ActionSource>,
}

impl AddAsk {
    /// Reads the file the add names, if any. Never under the lock.
    pub fn read(&mut self) -> Result<Option<ActionMaterial>, Refusal> {
        self.source.take().map(ActionSource::read).transpose()
    }
}

fn dashboard_line(row: &DashboardPageRow) -> DashboardLine {
    let word = |value: Value| value.as_str().unwrap_or_default().to_owned();
    DashboardLine {
        id: row.id.clone(),
        name: row.name.clone().or_else(|| row.title.clone()),
        label: row.label.clone(),
        kind: word(json!(row.kind)),
        group: word(json!(row.group)),
        state: word(json!(row.state)),
        checkout_path: row.checkout_path.clone(),
    }
}

fn refusal(error: DashboardError) -> Refusal {
    Refusal {
        reason: error.code(),
        next_action: match error {
            DashboardError::PinLimit => {
                "Take a page off the dashboard with hide dashboard remove <id> and retry"
            }
            DashboardError::Address => "Use an http or https address, or the path of an HTML file",
            DashboardError::NotHtml => "Choose an HTML file, or the address of a web page",
            DashboardError::Unknown => "Run hide dashboard list and choose a listed page",
        },
    }
}

const DEVICE_AWAY: Refusal = Refusal {
    reason: "device_not_connected",
    next_action: "Reconnect the device in Hide and retry",
};
const FILE_AWAY: Refusal = Refusal {
    reason: "outside_checkout",
    next_action: "Choose an HTML file of a project of this device",
};
const PROJECT_GONE: Refusal = Refusal {
    reason: "project_gone",
    next_action: "The page's project is not open in Hide; open the project and retry",
};

impl Runtime {
    pub(crate) fn install_dashboard(&mut self, store: LatestFile<Dashboard>, book: Dashboard) {
        self.dashboard.book = book;
        self.dashboard.store = Some(store);
        self.publish_dashboard();
    }

    /// The list moved: held to its caps, saved, and drawn again.
    fn dashboard_changed(&mut self) {
        let state = &mut self.dashboard;
        let (pages, pictures) = state.book.hold_caps();
        if pages > 0 || pictures > 0 {
            crate::diagnostic!(json!({
                "component": "dashboard", "kind": "dashboard.capped",
                "pages": pages, "pictures": pictures,
            }));
        }
        let kept = state.book.still_names();
        let gone: BTreeSet<String> = state
            .names_told
            .iter()
            .flatten()
            .filter(|name| !kept.contains(*name))
            .cloned()
            .collect();
        if let Some(store) = &state.store {
            let written = store.save_written(state.book.clone());
            if !gone.is_empty() {
                state.letting_go.push_back((written, gone));
                if state.letting_go.len() > LETTING_GO_KEPT {
                    state.letting_go.pop_front();
                }
            }
        }
        self.publish_dashboard();
    }

    fn publish_dashboard(&mut self) {
        self.dashboard.edit += 1;
        let state = &self.dashboard;
        let rows = state
            .book
            .listed()
            .into_iter()
            .filter_map(|(group, page)| {
                let id = page.id();
                let missing = state.missing.contains(&id);
                // A page of an agent's whose file is gone has nothing to open
                // and nothing to say; it is back when its file is.
                if missing && group == Group::Made {
                    return None;
                }
                let (kind, label, grant) = match &page.target {
                    Target::File { path, .. } => (
                        DashboardPageKind::File,
                        path.rsplit('/').next().unwrap_or(path).to_owned(),
                        None,
                    ),
                    Target::Address { url, .. } => {
                        (DashboardPageKind::Address, shown_address(url), None)
                    }
                    Target::Outside { grant, name, .. } => (
                        DashboardPageKind::Outside,
                        name.clone(),
                        Some(grant.clone()),
                    ),
                };
                Some(DashboardPageRow {
                    device_id: page.device_id.clone(),
                    checkout_path: page.target.checkout().map(str::to_owned),
                    kind,
                    group,
                    name: page.name.clone(),
                    title: page.title.clone(),
                    label,
                    grant,
                    served: page.served,
                    state: if missing {
                        DashboardPageState::Missing
                    } else if !page.served {
                        DashboardPageState::Plain
                    } else if state.book.is_on(page) {
                        DashboardPageState::On
                    } else {
                        DashboardPageState::Off
                    },
                    at_unix_ms: page.at_unix_ms,
                    stopped_unix_ms: page.stopped_unix_ms,
                    still: page.still.as_ref().map(|still| still.name.clone()),
                    stays: state.book.group_unpinned(page).is_some(),
                    id,
                })
            })
            .collect();
        self.snapshot.dashboard.pages = rows;
        self.snapshot.dashboard.answers = state.answers.iter().cloned().collect();
        self.snapshot.dashboard_revision = Some(state.edit);
    }

    fn answer_dashboard(
        &mut self,
        request_id: String,
        outcome: Result<(String, Option<DashboardView>), Refusal>,
    ) {
        let answer = match outcome {
            Ok((id, view)) => DashboardAnswer {
                request_id,
                reason: None,
                id: Some(id),
                view,
            },
            Err(refusal) => DashboardAnswer {
                request_id,
                reason: Some(refusal.reason.to_owned()),
                id: None,
                view: None,
            },
        };
        let answers = &mut self.dashboard.answers;
        answers.push_back(answer);
        if answers.len() > ANSWERS_KEPT {
            answers.pop_front();
        }
        self.publish_dashboard();
    }

    pub(super) fn dashboard_event(&mut self, event: DashboardEvent) -> bool {
        let now = super::unix_milliseconds();
        let outcome = match event {
            DashboardEvent::Open { id, request_id } => {
                let outcome = self
                    .dashboard_view_of(&id, true)
                    .map(|(key, display_id)| DashboardView {
                        device_id: key.0,
                        path: key.1,
                        display_id,
                    })
                    .map(|view| (id, Some(view)));
                self.answer_dashboard(request_id, outcome);
                return true;
            }
            DashboardEvent::View { id } => return self.show_dashboard_view(&id),
            DashboardEvent::Go {
                workspace,
                display_id,
                url,
            } => {
                let key = (workspace.device_id, workspace.path);
                return self.go_held_page(&key, &display_id, url);
            }
            DashboardEvent::Pin { id, on } => self.dashboard.book.pin(&id, on),
            DashboardEvent::Rename { id, name } => self.dashboard.book.rename(&id, &name),
            DashboardEvent::Remove { id } => self.remove_dashboard_page(&id, now).map(|()| false),
            DashboardEvent::Look { device_id } => return self.look_dashboard_files(&device_id),
            DashboardEvent::Add {
                device_id,
                what,
                name,
                replace,
                request_id,
            } => {
                return self.add_from_window(&device_id, what, name, replace, request_id);
            }
        };
        match outcome {
            Ok(changed) => {
                if changed {
                    self.dashboard_changed();
                }
                true
            }
            // A page that left the list meanwhile, or a pin past the cap,
            // which the window says from its own count.
            Err(error) => {
                self.set_error(
                    match error {
                        DashboardError::PinLimit => "dashboard.pin_limit",
                        _ => "dashboard.refused",
                    },
                    refusal(error).next_action,
                    false,
                );
                true
            }
        }
    }

    /// Takes the page off the list and closes the View held for it alone; a
    /// View of it in its project stays, as its file and its server do.
    pub(super) fn remove_dashboard_page(
        &mut self,
        id: &str,
        now: u64,
    ) -> Result<(), DashboardError> {
        self.dashboard.book.remove(id, now)?;
        self.dashboard.missing.remove(id);
        self.close_held_page(id);
        self.dashboard_changed();
        Ok(())
    }

    /// The View held for the page alone closes, and where it was opened is
    /// forgotten.
    fn close_held_page(&mut self, id: &str) {
        self.dashboard.opened.remove(id);
        let before = self.dashboard.held.len();
        self.dashboard.held.retain(|held| held.page != id);
        if self.dashboard.held.len() != before {
            self.held_changed();
        }
    }

    /// `hide dashboard`: a list and a remove answer at once, an add once its
    /// file was read off the lock (`dashboard_command::Prepared::run`).
    pub(crate) fn prepare_dashboard_command(
        &mut self,
        context: &crate::workspace_control::Context,
        command: DashboardCommand,
    ) -> Result<Prepared, Refusal> {
        let worker = self
            .worker_context
            .clone()
            .ok_or(crate::dashboard_command::UNAVAILABLE)?;
        let answer = |value| Work::Ready(value);
        let work = match command {
            DashboardCommand::List => {
                let pages = self
                    .snapshot
                    .dashboard
                    .pages
                    .iter()
                    .filter(|row| row.device_id == context.device_id)
                    .map(dashboard_line)
                    .collect();
                answer(serde_json::to_value(DashboardListed { pages }).expect("a list serializes"))
            }
            DashboardCommand::Remove { id } => {
                self.remove_dashboard_page(&id, super::unix_milliseconds())
                    .map_err(refusal)?;
                worker.notifier.notify();
                answer(serde_json::to_value(DashboardRemoved { id }).expect("an id serializes"))
            }
            DashboardCommand::Add { what, name } => {
                Work::Add(Box::new(self.prepare_dashboard_add(
                    &context.device_id,
                    Some(context.checkout_path.clone()),
                    what,
                    name,
                    None,
                )?))
            }
        };
        Ok(Prepared {
            work,
            runtime: worker.runtime,
            notifier: worker.notifier,
        })
    }

    pub(crate) fn dashboard_line(&self, id: &str) -> Option<DashboardLine> {
        self.snapshot
            .dashboard
            .pages
            .iter()
            .find(|row| row.id == id)
            .map(dashboard_line)
    }

    // --- what feeds the list --------------------------------------------------

    /// Reads the pages the Views show, once a revision of the browser
    /// inventory: an agent's HTML joins the list however it was opened, and
    /// each listed page takes its newest title.
    pub(super) fn see_dashboard_views(&mut self) {
        let revision = self.snapshot.browser_views_revision;
        if revision.is_none() || self.dashboard.views_read == revision {
            return;
        }
        self.dashboard.views_read = revision;
        let desk_origin = |key: &WorkspaceKey, display: &Display| match &display.origin {
            Some(origin) => Some(origin.key()),
            None if self.is_desk_key(key) => None,
            None => Some(key.clone()),
        };
        let held = self
            .dashboard
            .held
            .iter()
            .map(|held| (held.key.clone(), &held.display));
        let mut seen = Vec::new();
        for (key, display) in self.every_view().chain(held) {
            let target = match display.kind {
                DisplayKind::Browser => {
                    let Some(url) = display.url.as_deref() else {
                        continue;
                    };
                    match file_of_page(url) {
                        Some(path) => {
                            let Some(key) = desk_origin(&key, display) else {
                                continue;
                            };
                            let (_, checkout) = self.display_source_key(&key, &path);
                            Target::File { checkout, path }
                        }
                        None => Target::Address {
                            url: url.to_owned(),
                            checkout: None,
                        },
                    }
                }
                DisplayKind::External => match &display.external {
                    Some(file) if file.kind == ExternalKind::Html && file.agent_opened => {
                        Target::Outside {
                            grant: file.grant.clone(),
                            name: file.name.clone(),
                            checkout: desk_origin(&key, display).map(|key| key.1),
                        }
                    }
                    _ => continue,
                },
                DisplayKind::File | DisplayKind::Diff | DisplayKind::Card => continue,
            };
            let device_id = desk_origin(&key, display).map_or(key.0, |key| key.0);
            seen.push(SeenPage {
                device_id,
                title: display.title.clone(),
                agent_opened_unix_ms: display
                    .agent_opened_unix_ms
                    .filter(|_| !matches!(target, Target::Address { .. })),
                target,
            });
        }
        if self.dashboard.book.see_pages(seen) {
            self.dashboard_changed();
        }
    }

    /// The project folders of a machine, which its listeners are placed by.
    pub(crate) fn dashboard_folders(&self, target: Option<&str>) -> Vec<String> {
        let device = target.unwrap_or(self.node.as_str());
        self.catalog_workspaces()
            .filter(|workspace| workspace.device_id == device)
            .flat_map(|workspace| &workspace.checkouts)
            .map(|checkout| checkout.path.clone())
            .collect()
    }

    /// The web servers among the listeners of `device_id`, each in the
    /// deepest checkout its folder is in. Whether what is drawn moved.
    pub(super) fn see_dashboard_servers(
        &mut self,
        device_id: &str,
        listeners: &[ListeningPortSnapshot],
    ) -> bool {
        let folders = self.dashboard_folders(Some(device_id));
        let mut servers: Vec<SeenServer> = Vec::new();
        for listener in listeners {
            let Some(web) = listener.web else { continue };
            let Some(checkout) = folders
                .iter()
                .filter(|folder| Path::new(&listener.cwd).starts_with(folder.as_str()))
                .max_by_key(|folder| folder.len())
            else {
                continue;
            };
            let server = SeenServer {
                checkout: checkout.clone(),
                host: listener.host.clone(),
                port: listener.port,
                https: web == WebPage::Https,
            };
            // One server often listens on both loopback addresses.
            if !servers
                .iter()
                .any(|known| known.checkout == server.checkout && known.url() == server.url())
            {
                servers.push(server);
            }
        }
        let now = super::unix_milliseconds();
        let changed = self.dashboard.book.see_servers(device_id, &servers, now);
        if changed {
            self.dashboard_changed();
        }
        changed
    }

    /// The machine's last reading of its ports, read again for a page just
    /// added, which may be one that listens already.
    fn see_dashboard_servers_again(&mut self, device_id: &str) {
        let listeners = if device_id == self.node.as_str() {
            self.listening_ports.entries.clone()
        } else {
            self.device_ports
                .get(device_id)
                .cloned()
                .unwrap_or_default()
        };
        self.see_dashboard_servers(device_id, &listeners);
    }

    /// Asks the machine once whether the pages' files are there, on a worker.
    /// Nothing is drawn before it answers.
    fn look_dashboard_files(&mut self, device_id: &str) -> bool {
        let files: Vec<(String, String)> = self
            .dashboard
            .book
            .listed()
            .into_iter()
            .filter(|(_, page)| page.device_id == device_id)
            .filter_map(|(_, page)| match &page.target {
                Target::File { path, .. } => Some((page.id(), path.clone())),
                _ => None,
            })
            .collect();
        if files.is_empty() || !self.dashboard.looking.insert(device_id.to_owned()) {
            return false;
        }
        let device = device_id.to_owned();
        let done = |runtime: &mut Runtime, device: &str| {
            runtime.dashboard.looking.remove(device);
        };
        let (Ok(link), Some(context)) = (self.node_link(device_id), self.worker_context.clone())
        else {
            done(self, &device);
            return false;
        };
        let spawned = std::thread::Builder::new()
            .name("hide-dashboard-look".into())
            .spawn(move || {
                let call = Call::RealPaths {
                    paths: files.iter().map(|(_, path)| path.clone()).collect(),
                };
                let states =
                    crate::node_access::call_as::<Vec<PathState>>(link.as_ref(), call, LOOK_WAIT);
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let mut runtime = crate::recover::lock(&runtime);
                runtime.dashboard.looking.remove(&device);
                // A machine that did not answer said nothing of its files.
                let changed =
                    states.is_ok_and(|states| runtime.dashboard_files_looked(&files, &states));
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if spawned.is_err() {
            done(self, device_id);
        }
        false
    }

    fn dashboard_files_looked(&mut self, files: &[(String, String)], states: &[PathState]) -> bool {
        let before = self.dashboard.missing.clone();
        for ((id, _), state) in files.iter().zip(states) {
            if matches!(state, PathState::Missing) {
                self.dashboard.missing.insert(id.clone());
            } else {
                self.dashboard.missing.remove(id);
            }
        }
        let changed = self.dashboard.missing != before;
        if changed {
            self.publish_dashboard();
        }
        changed
    }

    /// The page of the list View `display_id` of `key` draws, whose picture
    /// is wanted: the page itself, else the one it was opened for and has
    /// moved on from inside its server, else that server's front page.
    pub(super) fn dashboard_page_shown(
        &self,
        key: &WorkspaceKey,
        display_id: &str,
    ) -> Option<String> {
        let display = self.view_display(key, display_id)?;
        let device = match &display.origin {
            Some(origin) => origin.device_id.as_str(),
            None => key.0.as_str(),
        };
        let shown = shown_as(display);
        let state = &self.dashboard;
        let opened_here = |id: &str| {
            state
                .opened
                .get(id)
                .is_some_and(|(opened, view)| opened == key && view == display_id)
        };
        state
            .book
            .listed()
            .into_iter()
            .map(|(_, page)| page)
            .filter(|page| page.device_id == device && page.target.still_in(shown.0, shown.1))
            .filter_map(|page| {
                let front = shown.0.is_some_and(|url| page.target.fronts(url));
                let rank = if page.target.shown_by(shown.0, shown.1) && !front {
                    0
                } else if opened_here(&page.id()) {
                    1
                } else if front {
                    2
                } else {
                    return None;
                };
                Some((rank, page.id()))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, id)| id)
    }

    pub(super) fn keep_dashboard_still(
        &mut self,
        id: &str,
        still: PageStill,
    ) -> Result<(), &'static str> {
        self.dashboard
            .book
            .keep_still(id, still)
            .map_err(|_| "still_link_gone")?;
        self.dashboard_changed();
        Ok(())
    }

    /// A page just listed that a window draws already has its picture taken
    /// now, since no load of it is coming to ask for one.
    fn ask_dashboard_still(&mut self, id: &str) {
        let Some(page) = self.dashboard.book.get(id) else {
            return;
        };
        if page.still.is_some() {
            return;
        }
        let shown: Vec<(WorkspaceKey, String)> = self
            .browser_pages
            .iter()
            .filter(|(_, page)| {
                page.present && page.shown && !page.loading && page.failure.is_none()
            })
            .map(|((device, path, display), _)| ((device.clone(), path.clone()), display.clone()))
            .filter(|(key, display)| self.dashboard_page_shown(key, display).as_deref() == Some(id))
            .take(1)
            .collect();
        for (key, display) in shown {
            self.ask_page_stills(&key, &display);
        }
    }

    // --- opening a page -------------------------------------------------------

    /// The View that shows the page, the one looked at last when several do;
    /// with none, one held for it. `desks` admits a View on a bot's desk.
    fn dashboard_view_of(
        &mut self,
        id: &str,
        desks: bool,
    ) -> Result<(WorkspaceKey, String), Refusal> {
        let page = self
            .dashboard
            .book
            .get(id)
            .cloned()
            .ok_or_else(|| refusal(DashboardError::Unknown))?;
        if !self.workspace_connected(&page.device_id) {
            return Err(DEVICE_AWAY);
        }
        let has = |display: &Display| {
            let (url, grant) = shown_as(display);
            page.target.still_in(url, grant)
        };
        if let Some((key, view)) = self.dashboard.opened.get(id).cloned()
            && (desks || !self.is_desk_key(&key))
            && self.view_display(&key, &view).is_some_and(has)
        {
            return Ok((key, view));
        }
        let shows = |display: &Display| {
            let (url, grant) = shown_as(display);
            page.target.shown_by(url, grant)
        };
        // A View of a checkout Hide no longer shows has no page to draw.
        let drawn: HashSet<WorkspaceKey> = self
            .snapshot
            .browser_views
            .iter()
            .map(|row| (row.device_id.clone(), row.path.clone()))
            .collect();
        let found = self
            .every_view()
            .filter(|(key, display)| {
                let device = match &display.origin {
                    Some(origin) => &origin.device_id,
                    None => &key.0,
                };
                *device == page.device_id
                    && drawn.contains(key)
                    && (desks || !self.is_desk_key(key))
                    && shows(display)
            })
            .max_by_key(|(_, display)| display.last_focused_unix_ms)
            .map(|(key, display)| (key, display.id.clone()));
        let view = match found {
            Some(found) => found,
            None => self.hold_dashboard_page(id, &page.device_id, &page.target)?,
        };
        self.dashboard.opened.insert(id.to_owned(), view.clone());
        Ok(view)
    }

    /// The page held for `id`, made when it is not. One held already is left
    /// where the operator went in it.
    fn hold_dashboard_page(
        &mut self,
        id: &str,
        device_id: &str,
        target: &Target,
    ) -> Result<(WorkspaceKey, String), Refusal> {
        let known = target
            .checkout()
            .filter(|checkout| self.checkout_ids(device_id, checkout).is_some());
        let path = match (target, known) {
            (_, Some(checkout)) => checkout.to_owned(),
            // A file loads inside its checkout or not at all.
            (Target::File { .. }, None) => return Err(PROJECT_GONE),
            (Target::Address { .. } | Target::Outside { .. }, None) => NO_PROJECT_PATH.to_owned(),
        };
        let key = (device_id.to_owned(), path);
        let url = match target {
            Target::File { path, .. } => Some(hide_platform::path::to_file_url(path, "")),
            Target::Address { url, .. } => Some(url.clone()),
            Target::Outside { .. } => None,
        };
        if let Some(at) = self
            .dashboard
            .held
            .iter()
            .position(|held| held.page == id && held.key == key)
        {
            // Opened last, so it is the last to close.
            let held = self.dashboard.held.remove(at);
            let display_id = held.display.id.clone();
            self.dashboard.held.push(held);
            return Ok((key, display_id));
        }
        let load = self.next_browser_load();
        // Only the display's own fields are taken from the tree that makes
        // it; its id is this list's, which no checkout's count mints.
        let mut scratch = Layout::default();
        let mut display = match (target, url) {
            (Target::Outside { grant, name, .. }, _) => {
                let mut file = ExternalFile::admitted(grant, name, ExternalKind::Html)
                    .map_err(|_| refusal(DashboardError::Address))?;
                file.agent_opened = true;
                scratch.new_external_display(file, load)
            }
            (_, url) => scratch.new_browser_display(&url.unwrap_or_default(), load),
        };
        self.dashboard.held_next += 1;
        display.id = format!("held-{}", self.dashboard.held_next);
        let display_id = display.id.clone();
        self.dashboard.held.push(Held {
            key: key.clone(),
            page: id.to_owned(),
            display,
        });
        if self.dashboard.held.len() > HELD_PAGES {
            let closed = self.dashboard.held.remove(0);
            self.dashboard.opened.remove(&closed.page);
        }
        self.held_changed();
        Ok((key, display_id))
    }

    /// Loads `url` in the page open whole, held or a View's.
    fn go_held_page(&mut self, key: &WorkspaceKey, display_id: &str, url: String) -> bool {
        if !crate::view_layout::browser_address(&url) || hide_platform::path::is_file_url(&url) {
            return false;
        }
        let Some(at) = self
            .dashboard
            .held
            .iter()
            .position(|held| held.key == *key && held.display.id == display_id)
        else {
            return self.navigate_browser(key, display_id, url);
        };
        let load = self.next_browser_load();
        let display = &mut self.dashboard.held[at].display;
        display.url = Some(url);
        display.title = None;
        display.load = load;
        self.held_changed();
        true
    }

    /// The browser inventory follows a change of the held pages as it does a
    /// change of a layout.
    fn held_changed(&mut self) {
        if let Some(store) = self.workspace_views.as_mut() {
            store.generation += 1;
        }
    }

    /// Opens the page as a View on the desk its project shows, and goes there.
    fn show_dashboard_view(&mut self, id: &str) -> bool {
        let outcome = self
            .dashboard_view_of(id, false)
            .and_then(|(key, display)| {
                let (workspace_id, checkout_id) =
                    self.checkout_ids(&key.0, &key.1).ok_or(PROJECT_GONE)?;
                Ok((key, display, workspace_id, checkout_id))
            });
        let (key, display_id, workspace_id, checkout_id) = match outcome {
            Ok(found) => found,
            Err(refusal) => {
                self.set_error("dashboard.view_refused", refusal.next_action, false);
                return true;
            }
        };
        let context = crate::workspace_control::Context {
            device_id: key.0.clone(),
            workspace_id,
            checkout_id,
            checkout_path: key.1.clone(),
        };
        let place = self.front_place(&key);
        self.place_held_view(&key, &place, |display| display.id == display_id);
        self.bring_view_to(&key, &display_id, &place);
        let focused = self.change_view_layout(&key, &place, |layout, stamp| {
            layout.focus(&display_id, stamp)?;
            if let Some(display) = layout.display_mut(&display_id) {
                display.operator = true;
            }
            Ok(((), true))
        });
        if let Err(error) = focused {
            self.set_error(error.kind(), error.message(), false);
            return true;
        }
        self.apply_area_intent_to(&key, AreaIntent::Documents);
        let caller = checkout_caller_id("dashboard", &key.1);
        let request = format!("dashboard-{}", super::unix_milliseconds());
        self.reveal_workspace_control(&context, &key, &request, &caller);
        true
    }

    /// Takes the held page of `key` that `shows` matches onto `place`, the
    /// same page with nothing loaded again, and says which View it is. With no
    /// room there it stays held.
    pub(super) fn place_held_view(
        &mut self,
        key: &WorkspaceKey,
        place: &Place,
        shows: impl Fn(&Display) -> bool,
    ) -> Option<String> {
        let at = self
            .dashboard
            .held
            .iter()
            .position(|held| held.key == *key && shows(&held.display))?;
        if !self.make_view_room(key, place) {
            return None;
        }
        let area = self.tree_area(key, place);
        let display = self.dashboard.held[at].display.clone();
        let id = display.id.clone();
        self.change_view_layout(key, place, |layout, stamp| {
            layout.insert(&area, display, stamp)?;
            Ok(((), true))
        })
        .ok()?;
        self.dashboard.held.remove(at);
        self.held_changed();
        Some(id)
    }

    /// The held View `id` of `key`.
    pub(super) fn held_view(&self, key: &WorkspaceKey, id: &str) -> Option<&Display> {
        self.dashboard
            .held
            .iter()
            .find(|held| held.key == *key && held.display.id == id)
            .map(|held| &held.display)
    }

    /// Every held View's key and id.
    pub(super) fn held_views(&self) -> impl Iterator<Item = (&WorkspaceKey, &str)> {
        self.dashboard
            .held
            .iter()
            .map(|held| (&held.key, held.display.id.as_str()))
    }

    /// A held page says where it is and its title. Whether it was one.
    pub(super) fn held_view_moved(
        &mut self,
        key: &WorkspaceKey,
        id: &str,
        url: &str,
        title: Option<&str>,
    ) -> bool {
        let Some(held) = self
            .dashboard
            .held
            .iter_mut()
            .find(|held| held.key == *key && held.display.id == id)
        else {
            return false;
        };
        held.display.url = Some(url.to_owned());
        held.display.title = title.map(str::to_owned);
        self.held_changed();
        true
    }

    /// Whether `key`'s held pages may be drawn now: its machine is connected
    /// and Hide shows the checkout, or the page is of no project.
    fn held_drawn(&self, key: &WorkspaceKey) -> bool {
        self.workspace_connected(&key.0)
            && (key.1 == NO_PROJECT_PATH || self.checkout_ids(&key.0, &key.1).is_some())
    }

    /// The held pages for the browser inventory, each with the area it may be
    /// pictured in.
    pub(super) fn held_inventory(
        &self,
    ) -> (Vec<BrowserViewInventoryRow>, Vec<BrowserAreaScopeRow>) {
        let mut rows = Vec::new();
        let mut scopes: Vec<BrowserAreaScopeRow> = Vec::new();
        for held in &self.dashboard.held {
            if !self.held_drawn(&held.key) {
                continue;
            }
            let (device_id, path) = held.key.clone();
            if !scopes
                .iter()
                .any(|scope| scope.device_id == device_id && scope.path == path)
            {
                scopes.push(BrowserAreaScopeRow {
                    device_id: device_id.clone(),
                    path: path.clone(),
                    area_id: HELD_AREA.to_owned(),
                    incarnation: 0,
                });
            }
            rows.push(BrowserViewInventoryRow {
                device_id,
                path,
                area_id: HELD_AREA.to_owned(),
                view_id: held.display.id.clone(),
                tray: None,
                url: held.display.url.clone(),
                load: held.display.load,
            });
        }
        (rows, scopes)
    }

    /// The outside files the list and its held pages stand on, which the
    /// desktop app keeps for them.
    pub(super) fn dashboard_grants(&self) -> impl Iterator<Item = String> + '_ {
        self.dashboard.book.grants().map(str::to_owned).chain(
            self.dashboard
                .held
                .iter()
                .filter_map(|held| held.display.external.as_ref())
                .map(|file| file.grant.clone()),
        )
    }

    /// The desktop app no longer knows some outside files: their pages leave
    /// the list, and a pinned one says its file is gone.
    pub(super) fn drop_dashboard_grants(&mut self, keep: &dyn Fn(&str) -> bool) -> bool {
        let before = self.dashboard.held.len();
        self.dashboard.held.retain(|held| {
            held.display
                .external
                .as_ref()
                .is_none_or(|file| keep(&file.grant))
        });
        if self.dashboard.held.len() != before {
            self.held_changed();
        }
        let gone: Vec<String> = self
            .dashboard
            .book
            .pages()
            .iter()
            .filter(|page| {
                matches!(&page.target, Target::Outside { grant, .. }
                    if page.pinned.is_some() && !keep(grant))
            })
            .map(|page| page.id())
            .collect();
        let mut moved = false;
        for id in gone {
            moved |= self.dashboard.missing.insert(id);
        }
        if self.dashboard.book.forget_grants(|grant| !keep(grant)) {
            self.dashboard_changed();
            return true;
        }
        if moved {
            self.publish_dashboard();
        }
        moved
    }

    pub(super) fn forget_dashboard_device(&mut self, device_id: &str) {
        self.dashboard.held.retain(|held| held.key.0 != device_id);
        self.held_changed();
        if self.dashboard.book.forget_device(device_id) {
            self.dashboard_changed();
        }
    }

    // --- adding a page --------------------------------------------------------

    /// What an add needs read before it is made. `checkout` is the caller's,
    /// for an address an agent puts here.
    pub(crate) fn prepare_dashboard_add(
        &mut self,
        device_id: &str,
        checkout: Option<String>,
        what: AddedPage,
        name: Option<String>,
        replace: Option<String>,
    ) -> Result<AddAsk, Refusal> {
        if !self.workspace_connected(device_id) {
            return Err(DEVICE_AWAY);
        }
        // A bot's own room is no project of Hide's.
        let checkout = checkout.filter(|path| self.checkout_ids(device_id, path).is_some());
        let mut ask = AddAsk {
            device_id: device_id.to_owned(),
            checkout,
            what,
            name,
            replace,
            source: None,
        };
        let AddedPage::Url { url } = &ask.what else {
            return Ok(ask);
        };
        if !hide_platform::path::is_file_url(url) {
            return Ok(ask);
        }
        let (path, _) = hide_platform::path::from_file_url(url)
            .ok_or_else(|| refusal(DashboardError::Address))?;
        if !hide_platform::path::is_html_file(&path) {
            return Err(refusal(DashboardError::NotHtml));
        }
        let (workspace_id, checkout_id) = self
            .catalog_workspaces()
            .filter(|workspace| workspace.device_id == device_id)
            .flat_map(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .map(move |checkout| (workspace, checkout))
            })
            .filter(|(_, checkout)| super::workspace_control::path_within(&path, &checkout.path))
            .max_by_key(|(_, checkout)| checkout.path.len())
            .map(|(workspace, checkout)| (workspace.id.clone(), checkout.id.clone()))
            .ok_or(FILE_AWAY)?;
        let (root, channel) = self
            .document_source(&workspace_id, &checkout_id)
            .map_err(|_| DEVICE_AWAY)?;
        ask.source = Some(ActionSource::browser(
            root,
            (workspace_id, checkout_id),
            channel,
            path,
            device_id == self.node.as_str(),
        ));
        Ok(ask)
    }

    /// Makes the add once its file was read: the page is pinned, or `replace`
    /// is that page now. Its id.
    pub(crate) fn commit_dashboard_add(
        &mut self,
        ask: AddAsk,
        material: Option<ActionMaterial>,
    ) -> Result<String, Refusal> {
        let AddAsk {
            device_id,
            checkout,
            what,
            name,
            replace,
            ..
        } = ask;
        let target = match (what, material) {
            (_, Some(material)) => {
                // The read let go of the lock; the checkout may have gone.
                let (_, read_from) = self
                    .catalog_checkout(&material.checkout.0, &material.checkout.1)
                    .ok_or(PROJECT_GONE)?;
                Target::File {
                    checkout: read_from.path.clone(),
                    path: material.path,
                }
            }
            (AddedPage::Url { url }, None) => Target::Address { url, checkout },
            (AddedPage::Outside { grant, file_name }, None) => Target::Outside {
                grant,
                name: file_name,
                checkout,
            },
        };
        let now = super::unix_milliseconds();
        let id = match replace {
            Some(id) => {
                self.dashboard
                    .book
                    .point(&id, &device_id, target, now)
                    .map_err(refusal)?;
                self.dashboard.missing.remove(&id);
                self.close_held_page(&id);
                id
            }
            None => self
                .dashboard
                .book
                .add(&device_id, target, name.as_deref(), now)
                .map_err(refusal)?,
        };
        self.dashboard_changed();
        // An outside file's grant is named to the desktop app from now on.
        self.held_changed();
        self.see_dashboard_servers_again(&device_id);
        self.ask_dashboard_still(&id);
        Ok(id)
    }

    /// An add from a window: the file is read on a worker and the answer
    /// carries the request's own id.
    fn add_from_window(
        &mut self,
        device_id: &str,
        what: AddedPage,
        name: Option<String>,
        replace: Option<String>,
        request_id: String,
    ) -> bool {
        let mut ask = match self.prepare_dashboard_add(device_id, None, what, name, replace) {
            Ok(ask) => ask,
            Err(refusal) => {
                self.answer_dashboard(request_id, Err(refusal));
                return true;
            }
        };
        if ask.source.is_none() {
            let outcome = self.commit_dashboard_add(ask, None);
            self.answer_dashboard(request_id, outcome.map(|id| (id, None)));
            return true;
        }
        let Some(context) = self.worker_context.clone() else {
            return false;
        };
        let answered = request_id.clone();
        let spawned = std::thread::Builder::new()
            .name("hide-dashboard-add".into())
            .spawn(move || {
                let read = ask.read();
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let mut runtime = crate::recover::lock(&runtime);
                let outcome = read.and_then(|material| runtime.commit_dashboard_add(ask, material));
                runtime.answer_dashboard(answered, outcome.map(|id| (id, None)));
                drop(runtime);
                context.notifier.notify();
            });
        if spawned.is_err() {
            self.answer_dashboard(request_id, Err(DEVICE_AWAY));
        }
        true
    }
}
