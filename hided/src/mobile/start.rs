//! Starting an agent from the phone (PRD home-device-rail D-24, D-25).
//!
//! The start sheet reads a catalog built from the core's snapshot: every
//! device's checkouts as targets (none for a device with no project: the
//! sheet then says to add one on the computer), the agent kinds with the
//! models the provider catalog lists on each target's machine and in the
//! profile a start there runs with, the efforts each kind takes, and the
//! choice the last start remembered. A target travels as an id; the folder it names stays here in
//! `Catalog::routes` and never reaches the phone. `start_agent` resolves the
//! id, dispatches the same `agent_start_in_checkout` event the desktop sends
//! with `stay_behind`, so the desktop's screen does not follow it, and
//! answers with what the core's task slot or last error said about that
//! request id. Files the start names (`stages`) stand before its text as a
//! reply's do, put there by the reply's own step (`phone::attached_words`).

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

/// The agent kinds a phone may start; `terminal` is a desktop-only start.
pub const KINDS: [&str; hide_agent_adapter::START_KINDS.len()] = hide_agent_adapter::START_KINDS;
/// How long a start may wait for the core's creation receipt: longer than a
/// opening its tab on a slow device, so a slow start is not reported as lost
/// while it still runs.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(90);
/// How many start request ids per phone are remembered to refuse a repeat.
const REMEMBERED_STARTS: usize = 64;
/// How many answers the follower keeps for waiting requests.
const KEPT_ANSWERS: usize = 32;
/// The most targets one sheet lists.
///
/// It counts the checkouts the navigator lists, which the operator adds by
/// opening a project or a worktree. Past it the sheet keeps the most
/// recently used, by their project's last activity, in the order the sheet
/// lists them (this machine's, then each device's), and the frame's
/// `omitted` counts the rest; the start it offers is never refused.
const MAX_TARGETS: usize = 256;
const MAX_PROMPT_CHARS: usize = 4000;
const MAX_CHOICE_CHARS: usize = 128;
const MAX_TARGET_CHARS: usize = 512;
/// How often a repeated request waits again for the first one's answer.
const REPEAT_POLL: Duration = Duration::from_millis(100);

/// One place a start can go, as the phone sees it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Target {
    /// The checkout's id.
    pub id: String,
    pub device_id: String,
    /// The place on the device (`project · branch`, or a folder's name),
    /// which a phone bundle that predates `project` names the target by.
    pub place: String,
    /// The project's name alone, the sheet's project word.
    pub project: String,
    /// The project's id, which gathers its checkouts under one project.
    pub project_id: String,
    /// The checkout's branch, the sheet's branch word; `None` for a folder,
    /// whose project is its one place.
    pub branch: Option<String>,
    /// The project's main checkout, where choosing the project starts: the
    /// one the core marks primary, else the first it lists.
    pub main: bool,
    /// The device's name; `None` is the core's own machine, which the phone
    /// names in its language from the catalog's `core_platform`.
    pub device_label: Option<String>,
    pub connected: bool,
    /// Whether a start here takes files (`Request::stages`): a machine whose
    /// node dials this core takes files from its own screen alone. A computer
    /// whose starts take none sends no such field.
    pub files: bool,
    /// While its connected machine lists a profile of any agent, the profile a start of
    /// each kind here runs with, by the name the operator gave it; a kind
    /// left out runs in the agent's default account. `None` while the machine
    /// lists none, when the sheet shows no account's usage, as the desktop's
    /// start menu does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profiles: Option<BTreeMap<String, String>>,
}

/// Where a target id leads, kept on the Mac.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Route {
    /// `None` is this Mac.
    device_id: Option<String>,
    checkout_path: String,
}

/// What the start sheet reads; equal catalogs are not sent twice.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Catalog {
    targets: Vec<Target>,
    /// The core's machine's system as its device row says it (`macos
    /// aarch64`), from which the phone says This Mac, This PC or This
    /// computer in its own language.
    core_platform: Option<String>,
    kinds: Vec<Value>,
    /// Each agent's model lists on each target's machine (`agent_lists`), as
    /// the desktop's picker reads them; an older phone reads `kinds` alone.
    agents: Vec<Value>,
    remembered: Value,
    routes: HashMap<String, Route>,
    /// How many places past `MAX_TARGETS` were left out.
    omitted: usize,
}

fn str_of<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or("")
}

fn array_of(value: Option<&Value>) -> &[Value] {
    value
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

impl Catalog {
    /// Reports the cap when `self` first leaves places out after `before`
    /// did not: the catalog is built again on every snapshot change, and a
    /// steady over-cap list logs one line, not one per build.
    pub fn report_cap(&self, before: &Self) {
        if self.omitted > 0 && before.omitted == 0 {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "start.targets_capped", "cap": MAX_TARGETS,
                "omitted": self.omitted,
            }));
        }
    }

    /// The catalog of a merged `rest` section; `node` is the core's own
    /// machine.
    pub fn of(rest: &Value, node: &str) -> Self {
        let mut catalog = Self {
            remembered: rest
                .pointer("/ui_state/agent_start")
                .filter(|choice| choice.is_object())
                .cloned()
                .unwrap_or_else(|| json!({"kind": null, "models": {}})),
            ..Self::default()
        };
        let devices = array_of(rest.pointer("/navigator/devices"));
        catalog.core_platform = devices
            .iter()
            .find(|device| str_of(device, "id") == node)
            .and_then(|device| device.pointer("/host/platform"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let statuses = array_of(rest.pointer("/status/remote"));
        let local_workspaces: Vec<&Value> = array_of(rest.pointer("/navigator/workspaces"))
            .iter()
            .filter(|workspace| workspace.get("remote_target_id").is_none_or(Value::is_null))
            .collect();
        // When each target's project was last used, in target order.
        let mut used = Vec::new();
        catalog.add_device(node, None, true, true, &local_workspaces, &mut used);
        for device in devices {
            let id = str_of(device, "id");
            if id == node || id.is_empty() || str_of(device, "kind") != "remote" {
                continue;
            }
            if str_of(device, "state") == "disabled" {
                continue;
            }
            let status = statuses
                .iter()
                .find(|status| str_of(status, "target_id") == id);
            let connected = status.is_some_and(|status| str_of(status, "state") == "connected");
            let workspaces: Vec<&Value> = array_of(
                status
                    .and_then(|status| status.get("session"))
                    .and_then(|session| session.get("workspaces")),
            )
            .iter()
            .collect();
            let label = Some(str_of(device, "label"))
                .filter(|label| !label.is_empty())
                .unwrap_or(id);
            catalog.add_device(id, Some(label), false, connected, &workspaces, &mut used);
        }
        catalog.keep_recent(&used);
        for target in &mut catalog.targets {
            let device = devices
                .iter()
                .find(|device| str_of(device, "id") == target.device_id);
            target.files = device.is_none_or(|device| device["dials_in"] != true);
            // A machine that is not connected starts nothing, so it lists no
            // profile, as the desktop's start menu has it.
            if target.connected {
                target.profiles = profile_names(rest, device, &target.project_id);
            }
        }
        catalog.agents = agent_lists(rest, devices, node, &catalog.targets);
        for kind in KINDS {
            let adapter = hide_agent_adapter::adapter(kind);
            let provider = catalog.agents.iter().find(|row| {
                row["device_id"].is_null()
                    && adapter.is_some_and(|adapter| str_of(row, "agent") == adapter.id)
            });
            let models: Vec<&str> = array_of(provider.and_then(|provider| provider.get("models")))
                .iter()
                .filter_map(Value::as_str)
                .collect();
            // The provider's own reason for an empty list can carry a path
            // or stderr, which never reaches a phone; an empty list is all
            // the sheet needs to offer the CLI default alone.
            catalog.kinds.push(json!({
                "id": kind,
                "models": models,
                // The efforts a start of it takes, none for an agent that
                // takes no effort at its start.
                "efforts": adapter.map_or(&[][..], |adapter| adapter.efforts()),
            }));
        }
        // A copy the definition folder adds takes its base's efforts; its
        // models are its own profile's list (`agent_lists`).
        for copy in array_of(rest.pointer("/status/agent_definitions/copies")) {
            let id = str_of(copy, "id");
            if str_of(copy, "start") == "starts"
                && let Some(base) = hide_agent_adapter::adapter(str_of(copy, "based_on"))
            {
                catalog
                    .kinds
                    .push(json!({"id": id, "models": [], "efforts": base.efforts()}));
            }
        }
        catalog
    }

    /// Keeps the `MAX_TARGETS` targets whose project was used last, ties in
    /// target order, without moving them, and counts the rest in `omitted`.
    fn keep_recent(&mut self, used: &[u64]) {
        if self.targets.len() <= MAX_TARGETS {
            return;
        }
        let mut ranked = (0..self.targets.len()).collect::<Vec<_>>();
        ranked.sort_by_key(|&index| (Reverse(used[index]), index));
        let kept = ranked[..MAX_TARGETS]
            .iter()
            .copied()
            .collect::<HashSet<_>>();
        self.omitted = self.targets.len() - MAX_TARGETS;
        let mut index = 0;
        self.targets.retain(|target| {
            let keep = kept.contains(&index);
            index += 1;
            if !keep {
                self.routes.remove(&target.id);
            }
            keep
        });
    }

    fn add_device(
        &mut self,
        device_id: &str,
        device_label: Option<&str>,
        local: bool,
        connected: bool,
        workspaces: &[&Value],
        used: &mut Vec<u64>,
    ) {
        let route_device = (!local).then(|| device_id.to_owned());
        for workspace in workspaces
            .iter()
            .filter(|workspace| hide_core::agent_state::phone::listed_project(workspace))
        {
            let at = workspace
                .get("last_activity_unix_ms")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let checkouts: Vec<&Value> = array_of(workspace.get("checkouts"))
                .iter()
                .filter(|checkout| {
                    !str_of(checkout, "id").is_empty()
                        && !str_of(checkout, "path").is_empty()
                        && checkout.get("temporary").and_then(Value::as_bool) != Some(true)
                        && checkout.get("exists").and_then(Value::as_bool) != Some(false)
                })
                .collect();
            let folder = workspace.get("is_git").and_then(Value::as_bool) != Some(true)
                && checkouts.len() == 1;
            let main = checkouts
                .iter()
                .position(|checkout| {
                    checkout.get("is_primary").and_then(Value::as_bool) == Some(true)
                })
                .unwrap_or(0);
            let project = str_of(workspace, "label");
            for (index, checkout) in checkouts.into_iter().enumerate() {
                let id = str_of(checkout, "id");
                if self.routes.contains_key(id) {
                    continue;
                }
                let branch = (!folder).then(|| {
                    checkout
                        .get("branch")
                        .and_then(Value::as_str)
                        .filter(|branch| !branch.is_empty())
                        .unwrap_or_else(|| str_of(checkout, "label"))
                        .to_owned()
                });
                self.routes.insert(
                    id.to_owned(),
                    Route {
                        device_id: route_device.clone(),
                        checkout_path: str_of(checkout, "path").to_owned(),
                    },
                );
                self.targets.push(Target {
                    id: id.to_owned(),
                    device_id: device_id.to_owned(),
                    place: match &branch {
                        Some(branch) => format!("{project} · {branch}"),
                        None => project.to_owned(),
                    },
                    project: project.to_owned(),
                    project_id: str_of(workspace, "id").to_owned(),
                    branch,
                    main: index == main,
                    device_label: device_label.map(str::to_owned),
                    connected,
                    files: true,
                    profiles: None,
                });
                used.push(at);
            }
        }
    }

    /// The frame the phone's sheet reads.
    pub fn frame(&self) -> Value {
        json!({
            "type": "start_catalog",
            "targets": self.targets,
            "core_platform": self.core_platform,
            "kinds": self.kinds,
            "agents": self.agents,
            "remembered": self.remembered,
            "omitted": self.omitted,
        })
    }
}

/// What a phone draws an agent's model menu from: the fields of an agent's
/// row of `status.background_ai`, and of a profile's list on it.
const LIST_FIELDS: [&str; 4] = [
    "models",
    "model_labels",
    "cli_default_model",
    "model_efforts",
];

fn list_of(row: &Value) -> serde_json::Map<String, Value> {
    LIST_FIELDS
        .iter()
        .filter_map(|field| Some(((*field).to_owned(), row.get(field)?.clone())))
        .collect()
}

/// The model lists of each agent on the machines of `targets`, `device_id`
/// null for the core's own: the rows the desktop's picker reads
/// (`web/src/agentPicker.ts`, `catalogFor`), with the lists of the profiles a
/// start in one of `targets` runs with, each read at the profile's version
/// now and named by the operator's name for it, never by its id. A row's own
/// reason for an empty list can carry a path or stderr, so none is here.
fn agent_lists(rest: &Value, devices: &[Value], node: &str, targets: &[Target]) -> Vec<Value> {
    let rows = array_of(rest.pointer("/status/background_ai/providers"));
    rows.iter()
        .filter_map(|row| {
            let device = row.get("device_id").and_then(Value::as_str);
            let machine = device.unwrap_or(node);
            let there = targets.iter().filter(|target| target.device_id == machine);
            if device.is_some() && there.clone().next().is_none() {
                return None;
            }
            let adapter = hide_agent_adapter::adapter(str_of(row, "agent"))?;
            let kind = hide_agent_adapter::start_kind(adapter.engine_kind)?;
            let listed = devices
                .iter()
                .find(|device| str_of(device, "id") == machine)
                .and_then(|device| device.pointer("/kit/profiles/profiles"));
            // The profile a start of this agent takes there, and each copy's
            // own: a name no agent of its own is a copy's.
            let used: HashSet<&str> = there
                .filter_map(|target| target.profiles.as_ref())
                .flat_map(|profiles| {
                    profiles.iter().filter(|(of, _)| {
                        **of == kind || hide_agent_adapter::builtin_adapter(of).is_none()
                    })
                })
                .map(|(_, name)| name.as_str())
                .collect();
            let profiles: Vec<Value> = array_of(row.get("profile_models"))
                .iter()
                .filter_map(|read| {
                    let profile = array_of(listed).iter().find(|profile| {
                        profile["id"] == read["profile"] && profile["version"] == read["version"]
                    })?;
                    let name = str_of(profile, "name");
                    used.contains(name).then(|| {
                        let mut list = list_of(read);
                        list.insert("profile".to_owned(), json!(name));
                        Value::Object(list)
                    })
                })
                .collect();
            let mut list = list_of(row);
            list.insert("agent".to_owned(), json!(adapter.id));
            list.insert("device_id".to_owned(), json!(device));
            list.insert("state".to_owned(), json!(str_of(row, "state")));
            list.insert("profile_models".to_owned(), json!(profiles));
            Some(Value::Object(list))
        })
        .collect()
}

/// The profile a start of each kind in the project `workspace` runs with, by
/// name: the core's own choice (`status.start_profiles`), which such a start
/// takes since it names none, for that project on `device`. `None` while
/// `device` lists no profile. A copy `device` starts is listed with it, by its
/// own name: a machine that does not name it does not have it.
fn profile_names(
    rest: &Value,
    device: Option<&Value>,
    workspace: &str,
) -> Option<BTreeMap<String, String>> {
    let listed = array_of(device.and_then(|device| device.pointer("/kit/profiles/profiles")));
    if listed.is_empty() {
        return None;
    }
    let chosen = rest
        .pointer("/status/start_profiles")
        .and_then(|projects| projects.get(workspace))
        .filter(|project| {
            device.is_some_and(|device| str_of(project, "device_id") == str_of(device, "id"))
        })
        .and_then(|project| project.get("profiles"));
    let name = |kind: &'static str| {
        let agent = hide_agent_adapter::adapter(kind)?.id;
        let id = chosen?.get(agent)?.as_str()?;
        let profile = listed
            .iter()
            .find(|profile| str_of(profile, "id") == id && str_of(profile, "kind") == agent)?;
        Some((kind.to_owned(), str_of(profile, "name").to_owned()))
    };
    let copies = listed
        .iter()
        .filter(|profile| {
            hide_agent_adapter::builtin_adapter(str_of(profile, "kind")).is_none()
                && profile["startable"] == true
        })
        .map(|profile| {
            (
                str_of(profile, "kind").to_owned(),
                str_of(profile, "name").to_owned(),
            )
        });
    Some(KINDS.into_iter().filter_map(name).chain(copies).collect())
}

/// How the core answered one start request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Answer {
    Started { device_id: String, pane_id: String },
    Failed { reason: String },
}

/// The answers a snapshot carries: the task slot's finished agent start and
/// the last error, each with the request id it answers.
pub fn answers_of(rest: &Value, node: &str) -> Vec<(String, Answer)> {
    let mut answers = Vec::new();
    // An agent start, or a new worktree made with an agent in it (a pull
    // request handed over where no checkout holds its branch): both answer by
    // the request id they carry, with the pane the agent runs in.
    if let Some(operation) = rest.get("task_operation").filter(|op| op.is_object())
        && (str_of(operation, "kind") == "agent_start"
            || (str_of(operation, "kind") == "worktree_create"
                && !str_of(operation, "agent_kind").is_empty()))
    {
        let request_id = str_of(operation, "request_id");
        let answer = match (str_of(operation, "phase"), str_of(operation, "agent_phase")) {
            ("failed", _) => Some(Answer::Failed {
                reason: "start_failed".to_owned(),
            }),
            ("ready", "failed") => Some(Answer::Failed {
                reason: "agent_failed".to_owned(),
            }),
            ("ready", _) => Some(Answer::Started {
                device_id: Some(str_of(operation, "device_id"))
                    .filter(|device| !device.is_empty())
                    .unwrap_or(node)
                    .to_owned(),
                pane_id: str_of(operation, "pane_id").to_owned(),
            }),
            _ => None,
        };
        if let Some(answer) = answer.filter(|_| !request_id.is_empty()) {
            answers.push((request_id.to_owned(), answer));
        }
    }
    if let Some(error) = rest
        .pointer("/status/last_error")
        .filter(|error| error.is_object())
    {
        let request_id = str_of(error, "request_id");
        if !request_id.is_empty() {
            answers.push((
                request_id.to_owned(),
                Answer::Failed {
                    reason: str_of(error, "kind").to_owned(),
                },
            ));
        }
    }
    answers
}

/// Keeps the newest answers; true when `kept` changed.
pub fn record(kept: &mut Vec<(String, Answer)>, seen: Vec<(String, Answer)>) -> bool {
    let mut changed = false;
    for (request_id, answer) in seen {
        match kept.iter_mut().find(|(id, _)| *id == request_id) {
            Some((_, old)) if *old == answer => {}
            Some((_, old)) => {
                *old = answer;
                changed = true;
            }
            None => {
                if kept.len() >= KEPT_ANSWERS {
                    kept.remove(0);
                }
                kept.push((request_id, answer));
                changed = true;
            }
        }
    }
    changed
}

/// One start request, as the phone sent it.
pub struct Request<'a> {
    pub request_id: &'a str,
    pub text: &'a str,
    pub target: &'a str,
    pub kind: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    /// The files attached to it, by the stages the phone uploaded them under
    /// (`uploads`), whose paths the event's prompt gets as it is sent.
    pub stages: &'a [String],
}

/// A choice a phone's message may leave out: absent or null is the agent's
/// own default.
pub(super) fn chosen<'a>(message: &'a Value, field: &str) -> Result<Option<&'a str>, &'static str> {
    match message.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(named)) => Ok(Some(named)),
        Some(_) => Err("invalid_request"),
    }
}

/// Puts the model and effort a start names in its core event's payload, or
/// says which is no name a phone may send: empty, long or with a control
/// character. The core judges whether the agent takes it.
pub(super) fn put_choice(
    payload: &mut Value,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(), &'static str> {
    for (field, named, refused) in [
        ("model", model, "unknown_model"),
        ("effort", effort, "unknown_effort"),
    ] {
        let Some(named) = named else { continue };
        if named.is_empty()
            || named.chars().count() > MAX_CHOICE_CHARS
            || named.chars().any(char::is_control)
        {
            return Err(refused);
        }
        payload[field] = json!(named);
    }
    Ok(())
}

/// Why a first instruction of `text` with `files` files is not one a phone
/// may send; files alone are an instruction, as they are a reply.
pub(super) fn prompt_problem(text: &str, files: usize) -> Option<&'static str> {
    if text.trim().is_empty() && files == 0 {
        return Some("empty");
    }
    if text.chars().count() > MAX_PROMPT_CHARS {
        return Some("too_long");
    }
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Some("control_characters");
    }
    None
}

/// The core event for one request, or why it is not one.
fn event(request: &Request<'_>, catalog: &Catalog) -> Result<Value, &'static str> {
    if let Some(problem) = prompt_problem(request.text, request.stages.len()) {
        return Err(problem);
    }
    let kind = hide_agent_adapter::start_kind(request.kind).ok_or("unknown_kind")?;
    if request.target.chars().count() > MAX_TARGET_CHARS {
        return Err("unknown_target");
    }
    let Some(route) = catalog.routes.get(request.target) else {
        return Err("unknown_target");
    };
    let mut payload = json!({
        "provider": kind,
        "prompt": request.text,
        "request_id": request.request_id,
        // The phone is a separate surface: its start never moves the
        // desktop's visible tab or keyboard.
        "stay_behind": true,
    });
    put_choice(&mut payload, request.model, request.effort)?;
    if let Some(device_id) = &route.device_id {
        payload["device_id"] = json!(device_id);
    }
    payload["checkout_path"] = json!(route.checkout_path);
    Ok(json!({
        "schema_version": crate::state_file::SCHEMA_VERSION,
        "kind": "agent_start_in_checkout",
        "payload": payload,
    }))
}

/// Whether a request id is 1-64 characters of `[A-Za-z0-9_-]`.
pub fn request_id_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The answers the follower keeps, newest last.
pub type Answers = std::sync::Arc<Vec<(String, Answer)>>;

/// Each phone's start request ids, with the answer each got once it had one.
type Seen = HashMap<String, VecDeque<(String, Option<Value>)>>;

/// The start request ids each phone sent, and the answer each got; a repeat
/// of an id is answered from here and never starts a second agent (B43).
#[derive(Default)]
pub struct Desk {
    seen: std::sync::Mutex<Seen>,
    accepted: Option<Box<dyn Fn() + Send + Sync>>,
}

enum Claim {
    Fresh,
    Seen(Option<Value>),
}

impl Desk {
    pub fn new(accepted: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            accepted: Some(Box::new(accepted)),
            ..Self::default()
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn claim(&self, phone_id: &str, request_id: &str) -> Claim {
        let mut seen = self.lock();
        let ids = seen.entry(phone_id.to_owned()).or_default();
        if let Some((_, answer)) = ids.iter().find(|(id, _)| id == request_id) {
            return Claim::Seen(answer.clone());
        }
        if ids.len() >= REMEMBERED_STARTS {
            ids.pop_front();
        }
        ids.push_back((request_id.to_owned(), None));
        Claim::Fresh
    }

    /// Settles a claimed id with its answer; `None` forgets it, because
    /// nothing reached the core and the phone may send it again.
    fn settle(&self, phone_id: &str, request_id: &str, answer: Option<&Value>) {
        let mut seen = self.lock();
        let Some(ids) = seen.get_mut(phone_id) else {
            return;
        };
        match answer {
            Some(answer) => {
                if let Some(entry) = ids.iter_mut().find(|(id, _)| id == request_id) {
                    let first_success = answer["ok"] == true
                        && entry.1.as_ref().is_none_or(|old| old["ok"] != true);
                    entry.1 = Some(answer.clone());
                    if first_success && let Some(accepted) = &self.accepted {
                        accepted();
                    }
                }
            }
            None => ids.retain(|(id, _)| id != request_id),
        }
    }

    /// The start itself: resolve, claim, dispatch, then wait for the core's
    /// answer to this request id for at most `limit`. `dispatch` runs once
    /// for an id, off the async loop, and says why nothing reached the core.
    pub async fn start(
        &self,
        phone_id: &str,
        request: Request<'_>,
        catalog: &Catalog,
        answers: tokio::sync::watch::Receiver<Answers>,
        limit: Duration,
        dispatch: impl FnOnce(Value) -> Result<(), &'static str> + Send + 'static,
    ) -> Value {
        let event = event(&request, catalog);
        self.start_event(
            phone_id,
            request.request_id,
            event,
            answers,
            limit,
            dispatch,
        )
        .await
    }

    /// A start whose core event is already built (a pull request's hand-over
    /// is `pr_delegate`, not `agent_start_in_checkout`): claimed by its request
    /// id, dispatched once and followed to the core's answer the same way.
    pub async fn start_event(
        &self,
        phone_id: &str,
        request_id: &str,
        event: Result<Value, &'static str>,
        answers: tokio::sync::watch::Receiver<Answers>,
        limit: Duration,
        dispatch: impl FnOnce(Value) -> Result<(), &'static str> + Send + 'static,
    ) -> Value {
        let reply = |ok: bool, reason: Option<&str>| json!({"type": "start_result", "request_id": request_id, "ok": ok, "reason": reason});
        let event = match event {
            Ok(event) => event,
            Err(problem) => return reply(false, Some(problem)),
        };
        match self.claim(phone_id, request_id) {
            Claim::Fresh => {}
            // The first start may have landed after its wait ended: a repeat
            // waits for that answer again and never dispatches a second start.
            Claim::Seen(Some(answer)) if answer["reason"] == "timeout" => {
                return self.follow(phone_id, request_id, answers, limit).await;
            }
            Claim::Seen(Some(answer)) => return answer,
            Claim::Seen(None) => return self.repeat(phone_id, request_id, limit).await,
        }
        let sent = tokio::task::spawn_blocking(move || dispatch(event))
            .await
            .unwrap_or(Err("unavailable"));
        if let Err(reason) = sent {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "start.dispatch_failed", "phone_id": phone_id,
                "request_id": request_id, "reason": reason,
            }));
            self.settle(phone_id, request_id, None);
            return reply(false, Some(reason));
        }
        self.follow(phone_id, request_id, answers, limit).await
    }

    /// Waits for the core's answer to `request_id` for at most `limit`, and
    /// settles the id with the frame the phone gets.
    async fn follow(
        &self,
        phone_id: &str,
        request_id: &str,
        mut answers: tokio::sync::watch::Receiver<Answers>,
        limit: Duration,
    ) -> Value {
        let reply = |ok: bool, reason: Option<&str>| json!({"type": "start_result", "request_id": request_id, "ok": ok, "reason": reason});
        let deadline = tokio::time::Instant::now() + limit;
        let answer = loop {
            let found = answers
                .borrow_and_update()
                .iter()
                .find(|(id, _)| id == request_id)
                .map(|(_, answer)| answer.clone());
            if let Some(found) = found {
                break found;
            }
            match tokio::time::timeout_at(deadline, answers.changed()).await {
                Ok(Ok(())) => {}
                // The follower ended, or the core never answered in time.
                Ok(Err(_)) | Err(_) => {
                    break Answer::Failed {
                        reason: "timeout".to_owned(),
                    };
                }
            }
        };
        let frame = match &answer {
            Answer::Started { device_id, pane_id } => {
                let mut frame = reply(true, None);
                frame["device_id"] = json!(device_id);
                frame["pane_id"] = json!(pane_id);
                frame
            }
            Answer::Failed { reason } => reply(false, Some(reason)),
        };
        hide_core::diagnostic!(json!({
            "component": "mobile_phone", "kind": "start.answered", "phone_id": phone_id,
            "request_id": request_id, "ok": frame["ok"],
            "reason": frame["reason"],
        }));
        self.settle(phone_id, request_id, Some(&frame));
        frame
    }

    /// Where a claimed id stands, without claiming it.
    fn peek(&self, phone_id: &str, request_id: &str) -> Option<Option<Value>> {
        self.lock()
            .get(phone_id)?
            .iter()
            .find(|(id, _)| id == request_id)
            .map(|(_, answer)| answer.clone())
    }

    /// A repeat that arrives while the first is still waiting joins its answer.
    async fn repeat(&self, phone_id: &str, request_id: &str, limit: Duration) -> Value {
        let deadline = tokio::time::Instant::now() + limit + REPEAT_POLL;
        loop {
            match self.peek(phone_id, request_id) {
                Some(Some(answer)) => return answer,
                Some(None) if tokio::time::Instant::now() < deadline => {
                    tokio::time::sleep(REPEAT_POLL).await;
                }
                // Forgotten (the first never reached the core) or still
                // pending past the limit: nothing more to wait for.
                _ => {
                    return json!({
                        "type": "start_result", "request_id": request_id, "ok": false, "reason": "in_flight",
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn only_a_first_successful_start_receipt_takes_phone_routing() {
        let desktop = Arc::new(crate::desktop_notices::DesktopNotices::default());
        let t = std::time::Instant::now();
        desktop.set(1, true);
        desktop.activity_at(1, true, t);
        let desk = Desk::new({
            let desktop = Arc::clone(&desktop);
            move || desktop.phone_input(t + Duration::from_secs(2))
        });
        let answers = tokio::sync::watch::channel(Arc::new(vec![
            (
                "bad".to_owned(),
                Answer::Failed {
                    reason: "refused".to_owned(),
                },
            ),
            (
                "good".to_owned(),
                Answer::Started {
                    device_id: "mini".to_owned(),
                    pane_id: "pane".to_owned(),
                },
            ),
        ]))
        .1;
        let failed = desk
            .start_event(
                "phone",
                "bad",
                Ok(json!({})),
                answers.clone(),
                ANSWER_LIMIT,
                |_| Ok(()),
            )
            .await;
        assert_eq!(failed["ok"], false);
        assert!(desktop.rests_phone(), "a refused start never takes over");
        let started = desk
            .start_event(
                "phone",
                "good",
                Ok(json!({})),
                answers.clone(),
                ANSWER_LIMIT,
                |_| Ok(()),
            )
            .await;
        assert_eq!(started["ok"], true);
        assert!(!desktop.rests_phone(), "a successful start takes over");
        desktop.activity_at(1, true, t + Duration::from_secs(3));
        let repeated = desk
            .start_event(
                "phone",
                "good",
                Ok(json!({})),
                answers,
                ANSWER_LIMIT,
                |_| panic!("a duplicate never dispatches"),
            )
            .await;
        assert_eq!(repeated, started);
        assert!(
            desktop.rests_phone(),
            "its duplicate cannot take over again"
        );
    }

    fn rest() -> Value {
        json!({
            "navigator": {
                "devices": [
                    {"id": "local", "label": null, "kind": "local", "state": "local", "host": {"platform": "windows x86_64"}},
                    {"id": "mini", "label": "mini", "kind": "remote", "state": "ready"},
                    {"id": "off", "label": "off", "kind": "remote", "state": "disabled"},
                ],
                "workspaces": [
                    {"id": "w1", "label": "hide", "is_git": true, "path": "/Users/example/projects/hide",
                     "checkouts": [
                        {"id": "c1", "path": "/Users/example/projects/hide", "label": "main", "branch": "main"},
                        {"id": "c2", "path": "/Users/example/projects/hide.worktrees/a", "label": "a", "branch": "prd/a"},
                        {"id": "c3", "path": "/tmp/gone", "label": "gone", "branch": "gone", "exists": false},
                     ]},
                    {"id": "w2", "label": "notes", "is_git": false, "path": "/Users/example/notes",
                     "checkouts": [{"id": "c4", "path": "/Users/example/notes", "label": "notes"}]},
                ],
            },
            "status": {
                "remote": [{"target_id": "mini", "state": "connected", "session": {"workspaces": [
                    {"id": "rw1", "label": "contong", "is_git": true, "path": "/srv/contong",
                     "checkouts": [{"id": "rc1", "path": "/srv/contong", "label": "main", "branch": "main"}]},
                ]}}],
                "background_ai": {"providers": [
                    {"id": "claude", "agent": "claude-code", "device_id": null, "state": "ready", "models": ["opus", "sonnet"],
                     "model_labels": {"opus": "Opus 5.5"}, "cli_default_model": "opus",
                     "model_efforts": {"opus": {"default": "high", "takes": ["low", "high"]}}, "models_unavailable_reason": null},
                    {"id": "codex", "agent": "codex", "device_id": null, "state": "ready", "models": [], "models_unavailable_reason": "codex app-server failed: /Users/example/.codex/config.toml"},
                ]},
            },
            "ui_state": {"agent_start": {"kind": "codex", "models": {"claude": "opus"}}},
        })
    }

    /// An automation's own folder is a project the core keeps off every
    /// list (PRD automations B30): the phone's start sheet offers no place
    /// in it.
    #[test]
    fn an_unlisted_project_is_no_start_target() {
        let mut rest = rest();
        rest["navigator"]["workspaces"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "w3", "label": "automations", "is_git": false, "unlisted": true,
                "path": "/Users/example/hide/automations/a",
                "checkouts": [{"id": "c5", "path": "/Users/example/hide/automations/a", "label": "a"}]}));
        let ids: Vec<_> = Catalog::of(&rest, "local")
            .targets
            .iter()
            .map(|t| t.id.clone())
            .collect();
        assert_eq!(ids, ["c1", "c2", "c4", "rc1"]);
    }

    #[test]
    fn targets_are_this_mac_first_then_devices_and_no_device_has_a_home_target() {
        let catalog = Catalog::of(&rest(), "local");
        let ids: Vec<_> = catalog.targets.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["c1", "c2", "c4", "rc1"]);
        let places: Vec<_> = catalog.targets.iter().map(|t| t.place.as_str()).collect();
        assert_eq!(
            places,
            ["hide · main", "hide · prd/a", "notes", "contong · main"]
        );
        assert_eq!(catalog.targets[0].device_label, None);
        assert_eq!(catalog.core_platform.as_deref(), Some("windows x86_64"));
        assert_eq!(catalog.frame()["core_platform"], "windows x86_64");
        assert_eq!(catalog.targets[3].device_label.as_deref(), Some("mini"));
        assert!(catalog.targets.iter().all(|target| target.connected));
    }

    /// The core puts a start's files on the target's machine, so every place
    /// takes them but those of a machine whose node dials this core.
    #[test]
    fn a_target_takes_files_unless_its_machine_dials_in() {
        let files = |rest: &Value| {
            let frame = Catalog::of(rest, "local").frame();
            let targets = frame["targets"].as_array().unwrap().clone();
            targets
                .into_iter()
                .map(|t| t["files"].clone())
                .collect::<Vec<_>>()
        };
        let mut rest = rest();
        assert_eq!(files(&rest), vec![json!(true); 4]);
        rest["navigator"]["devices"][1]["dials_in"] = json!(true);
        assert_eq!(
            files(&rest),
            [json!(true), json!(true), json!(true), json!(false)]
        );
    }

    /// The sheet asks for a project, then a branch (docs/UI_BEHAVIOR.md, The
    /// phone app): each target names its project and branch apart, which
    /// checkouts are one project, and the main one a project's choice starts
    /// on; a folder has no branch.
    #[test]
    fn a_target_names_its_project_its_branch_and_the_main_checkout() {
        let frame = Catalog::of(&rest(), "local").frame();
        let fields = |index: usize| {
            let target = &frame["targets"][index];
            (
                target["project"].clone(),
                target["project_id"].clone(),
                target["branch"].clone(),
                target["main"].clone(),
            )
        };
        assert_eq!(
            fields(0),
            (json!("hide"), json!("w1"), json!("main"), json!(true))
        );
        assert_eq!(
            fields(1),
            (json!("hide"), json!("w1"), json!("prd/a"), json!(false))
        );
        assert_eq!(
            fields(2),
            (json!("notes"), json!("w2"), json!(null), json!(true))
        );
        assert_eq!(
            fields(3),
            (json!("contong"), json!("rw1"), json!("main"), json!(true))
        );

        // The checkout the core marks primary is the main one wherever the project lists it.
        let mut value = rest();
        value["navigator"]["workspaces"][0]["checkouts"][1]["is_primary"] = json!(true);
        let catalog = Catalog::of(&value, "local");
        let main: Vec<_> = catalog
            .targets
            .iter()
            .map(|t| (t.id.as_str(), t.main))
            .collect();
        assert_eq!(
            main,
            [("c1", false), ("c2", true), ("c4", true), ("rc1", true)]
        );
    }

    /// Past the cap the sheet keeps the places used last, in the order it
    /// lists them, and the frame counts the rest; a device's place used
    /// recently stays though the walk reaches it last.
    #[test]
    fn a_sheet_past_its_cap_keeps_the_places_used_last_and_counts_the_rest() {
        let mut value = rest();
        let projects = (0..MAX_TARGETS + 1)
            .map(|index| {
                let path = format!("/Users/example/p{index}");
                json!({"id": format!("w{index}"), "label": format!("p{index}"), "is_git": false,
                    "path": path, "last_activity_unix_ms": 1_000 + index,
                    "checkouts": [{"id": format!("p{index}"), "path": path, "label": "p"}]})
            })
            .collect::<Vec<_>>();
        value["navigator"]["workspaces"] = json!(projects);
        value["status"]["remote"][0]["session"]["workspaces"][0]["last_activity_unix_ms"] =
            json!(9_000);

        let catalog = Catalog::of(&value, "local");

        let ids: Vec<_> = catalog.targets.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), MAX_TARGETS);
        assert_eq!(ids[0], "p2", "the two used least are left out");
        assert_eq!(
            ids[MAX_TARGETS - 1],
            "rc1",
            "a device's places still follow"
        );
        assert_eq!(catalog.frame()["omitted"], 2);
        assert!(!catalog.routes.contains_key("p0"));
        assert!(catalog.routes.contains_key("rc1"));
        assert_eq!(Catalog::of(&rest(), "local").frame()["omitted"], 0);
    }

    #[test]
    fn a_disconnected_device_is_listed_unconnected() {
        let mut value = rest();
        value["status"]["remote"][0]["state"] = json!("unreachable");
        let catalog = Catalog::of(&value, "local");
        let mini = catalog.targets.iter().find(|t| t.id == "rc1").unwrap();
        assert!(!mini.connected);
    }

    #[test]
    fn the_frame_never_carries_a_path() {
        let text = Catalog::of(&rest(), "local").frame().to_string();
        assert!(!text.contains("/Users"), "{text}");
        assert!(!text.contains("/srv"), "{text}");
        assert!(!text.contains("path"), "{text}");
    }

    /// The sheet's agent list says whose account a start runs in, by the
    /// core's own choice: named where it is a profile's, and nothing on a
    /// machine that lists none; no profile id or account folder goes along.
    #[test]
    fn a_target_names_the_profile_each_kind_starts_with() {
        let mut value = rest();
        value["navigator"]["devices"][0]["kit"] = json!({"profiles": {
            "state": "listed", "defaults": {},
            "profiles": [
                {"id": "p-secret-1", "kind": "claude-code", "name": "회사", "account": "/Users/example/.claude-work"},
                {"id": "p-secret-2", "kind": "codex", "name": "side", "account": "/Users/example/.codex-side"},
            ],
        }});
        value["status"]["start_profiles"] = json!({
            "w1": {"device_id": "local", "root": "/Users/example/projects/hide",
                "profiles": {"claude-code": "p-secret-1", "codex": "default"}},
            "w2": {"device_id": "local", "root": "/Users/example/notes",
                "profiles": {"claude-code": "p-removed", "codex": "p-secret-2"}},
            "rw1": {"device_id": "mini", "root": "/srv/contong",
                "profiles": {"claude-code": "default", "codex": "default"}},
        });
        let frame = Catalog::of(&value, "local").frame();
        assert_eq!(frame["targets"][0]["profiles"], json!({"claude": "회사"}));
        assert_eq!(frame["targets"][2]["profiles"], json!({"codex": "side"}));
        assert!(
            frame["targets"][3].get("profiles").is_none(),
            "mini lists no profile"
        );
        let text = frame.to_string();
        assert!(!text.contains("p-secret"), "{text}");
        assert!(!text.contains(".claude-work"), "{text}");

        // A device names its own list's profiles while it is connected, and
        // none from the list kept of it once it is not.
        value["navigator"]["devices"][1]["kit"] = json!({"profiles": {
            "state": "listed", "defaults": {},
            "profiles": [{"id": "p-secret-3", "kind": "claude-code", "name": "server"}],
        }});
        value["status"]["start_profiles"]["rw1"]["profiles"]["claude-code"] = json!("p-secret-3");
        let device = |value: &Value| {
            Catalog::of(value, "local").frame()["targets"][3]
                .get("profiles")
                .cloned()
        };
        assert_eq!(device(&value), Some(json!({"claude": "server"})));
        value["status"]["remote"][0]["state"] = json!("unreachable");
        assert_eq!(device(&value), None);
    }

    #[test]
    fn kinds_carry_the_catalog_and_the_remembered_choice() {
        let frame = Catalog::of(&rest(), "local").frame();
        assert_eq!(
            frame["kinds"][0],
            json!({
                "id": "claude", "models": ["opus", "sonnet"],
                "efforts": ["low", "medium", "high", "xhigh", "max"],
            })
        );
        assert_eq!(frame["kinds"][1]["models"], json!([]));
        let takes_none = |kind: &Value| kind["id"] == "grok" && kind["efforts"] == json!([]);
        assert!(
            frame["kinds"].as_array().unwrap().iter().any(takes_none),
            "{frame}"
        );
        assert!(!frame.to_string().contains("/Users/example"), "{frame}");
        assert_eq!(frame["remembered"]["kind"], "codex");
        let empty = Catalog::of(&json!({}), "local").frame();
        assert_eq!(empty["remembered"], json!({"kind": null, "models": {}}));
        assert_eq!(empty["kinds"][0]["models"], json!([]));
        assert!(
            empty["targets"].as_array().unwrap().is_empty(),
            "a device with no project has no target"
        );
    }

    /// The phone draws the desktop's menus from the desktop's rows: each
    /// machine's list with its names, default and efforts, and the list of
    /// the profile a start there runs with, by the operator's name for it. A
    /// list read before the profile's last edit, one no target runs with, a
    /// machine with no target and a list's own failure text are left out.
    #[test]
    fn the_agents_carry_each_machines_lists_and_the_profiles_a_start_there_runs_with() {
        let mut value = rest();
        let frame = Catalog::of(&value, "local").frame();
        assert_eq!(
            frame["agents"][0],
            json!({
                "agent": "claude-code", "device_id": null, "state": "ready",
                "models": ["opus", "sonnet"], "model_labels": {"opus": "Opus 5.5"},
                "cli_default_model": "opus",
                "model_efforts": {"opus": {"default": "high", "takes": ["low", "high"]}},
                "profile_models": [],
            })
        );
        assert!(!frame.to_string().contains("/Users/example"), "{frame}");

        value["navigator"]["devices"][0]["kit"] = json!({"profiles": {
            "state": "listed", "defaults": {},
            "profiles": [
                {"id": "p-secret-1", "kind": "claude-code", "name": "work", "version": 3},
                {"id": "p-secret-2", "kind": "claude-code", "name": "side", "version": 1},
            ],
        }});
        value["status"]["start_profiles"] = json!({
            "w1": {"device_id": "local", "profiles": {"claude-code": "p-secret-1"}},
        });
        let read = |id: &str, version: u64, model: &str| json!({"profile": id, "version": version, "models": [model], "models_unavailable_reason": "/Users/example/x"});
        value["status"]["background_ai"]["providers"][0]["profile_models"] =
            json!([read("p-secret-1", 3, "glm"), read("p-secret-2", 1, "side")]);
        for device in ["mini", "elsewhere"] {
            let mut row = value["status"]["background_ai"]["providers"][0].clone();
            row["device_id"] = json!(device);
            row["models"] = json!([device]);
            value["status"]["background_ai"]["providers"]
                .as_array_mut()
                .unwrap()
                .push(row);
        }
        let frame = Catalog::of(&value, "local").frame();
        assert_eq!(
            frame["agents"][0]["profile_models"],
            json!([{"profile": "work", "models": ["glm"]}])
        );
        let machines: Vec<_> = frame["agents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["device_id"].clone(), row["models"].clone()))
            .collect();
        assert_eq!(machines.len(), 3, "{machines:?}");
        assert_eq!(machines[2], (json!("mini"), json!(["mini"])));
        // An older phone's list stays the core's own.
        assert_eq!(frame["kinds"][0]["models"], json!(["opus", "sonnet"]));
        let text = frame.to_string();
        assert!(
            !text.contains("secret") && !text.contains("/Users/example"),
            "{text}"
        );

        value["navigator"]["devices"][0]["kit"]["profiles"]["profiles"][0]["version"] = json!(4);
        let edited = Catalog::of(&value, "local").frame();
        assert_eq!(edited["agents"][0]["profile_models"], json!([]));
    }

    /// A copy the core's definition folder adds is one more kind, with the
    /// copied agent's efforts, offered on the targets whose machine has it,
    /// by its name there, and its models are the ones read in its own folder;
    /// a copy Hide does not start is no kind.
    #[test]
    fn a_copy_is_a_kind_of_its_own_on_the_machines_that_have_it() {
        let mut value = rest();
        value["status"]["agent_definitions"] = json!({"copies": [
            {"id": "mine", "name": "Mine", "based_on": "claude-code", "start": "starts"},
            {"id": "plain", "name": "Plain", "based_on": "claude-code", "start": "no_folder"},
        ]});
        value["navigator"]["devices"][0]["kit"] = json!({"profiles": {
            "state": "listed", "defaults": {},
            "profiles": [{"id": "file-mine", "kind": "mine", "name": "Mine", "version": 5, "startable": true}],
        }});
        value["navigator"]["devices"][1]["kit"] =
            json!({"profiles": {"state": "listed", "defaults": {}, "profiles": []}});
        value["status"]["background_ai"]["providers"][0]["profile_models"] =
            json!([{"profile": "file-mine", "version": 5, "models": ["own"]}]);
        let frame = Catalog::of(&value, "local").frame();
        let kinds = frame["kinds"].as_array().unwrap();
        let mine = kinds.iter().find(|kind| kind["id"] == "mine").unwrap();
        assert_eq!(mine["efforts"], kinds[0]["efforts"]);
        assert!(!kinds.iter().any(|kind| kind["id"] == "plain"), "{frame}");
        assert_eq!(frame["targets"][0]["profiles"], json!({"mine": "Mine"}));
        assert!(frame["targets"][3].get("profiles").is_none());
        assert_eq!(
            frame["agents"][0]["profile_models"],
            json!([{"profile": "Mine", "models": ["own"]}])
        );
    }

    fn request<'a>(target: &'a str, model: Option<&'a str>) -> Request<'a> {
        Request {
            request_id: "r1",
            text: "테스트 고쳐줘\n그리고 PR",
            target,
            kind: "claude",
            model,
            effort: None,
            stages: &[],
        }
    }

    #[test]
    fn a_checkout_target_resolves_to_its_path_and_device() {
        let catalog = Catalog::of(&rest(), "local");
        let local = event(&request("c2", Some("opus")), &catalog).unwrap();
        assert_eq!(local["kind"], "agent_start_in_checkout");
        assert_eq!(
            local["payload"],
            json!({
                "provider": "claude", "prompt": "테스트 고쳐줘\n그리고 PR", "request_id": "r1",
                "model": "opus", "checkout_path": "/Users/example/projects/hide.worktrees/a",
                "stay_behind": true,
            })
        );
        let remote = event(&request("rc1", None), &catalog).unwrap();
        assert_eq!(remote["payload"]["device_id"], "mini");
        assert_eq!(remote["payload"]["checkout_path"], "/srv/contong");
        assert!(remote["payload"].get("model").is_none());
        // A phone from before efforts names none, and a newer one's reaches the core.
        assert!(remote["payload"].get("effort").is_none());
        let deep = Request {
            effort: Some("high"),
            ..request("c1", None)
        };
        assert_eq!(event(&deep, &catalog).unwrap()["payload"]["effort"], "high");
    }

    #[test]
    fn the_old_home_target_ids_lead_nowhere() {
        let catalog = Catalog::of(&rest(), "local");
        for old in ["home:local", "home:mini"] {
            assert_eq!(
                event(&request(old, None), &catalog).unwrap_err(),
                "unknown_target"
            );
        }
    }

    #[test]
    fn a_request_the_core_should_never_see_is_refused_here() {
        let catalog = Catalog::of(&rest(), "local");
        let refuse = |request: Request<'_>| event(&request, &catalog).unwrap_err();
        assert_eq!(refuse(request("/etc", None)), "unknown_target");
        assert_eq!(refuse(request("home:gone", None)), "unknown_target");
        assert_eq!(
            refuse(Request {
                kind: "terminal",
                ..request("c1", None)
            }),
            "unknown_kind"
        );
        assert_eq!(
            refuse(Request {
                text: "  ",
                ..request("c1", None)
            }),
            "empty"
        );
        assert_eq!(
            refuse(Request {
                text: "a\u{1b}b",
                ..request("c1", None)
            }),
            "control_characters"
        );
        // Files alone are an instruction, as they are a reply.
        let stage = ["01234567-0123-4123-8123-0123456789ab".to_owned()];
        assert!(
            event(
                &Request {
                    text: "",
                    stages: &stage,
                    ..request("c1", None)
                },
                &catalog
            )
            .is_ok()
        );
        let long = "가".repeat(MAX_PROMPT_CHARS + 1);
        assert_eq!(
            refuse(Request {
                text: &long,
                ..request("c1", None)
            }),
            "too_long"
        );
        assert_eq!(refuse(request("c1", Some(""))), "unknown_model");
        assert_eq!(
            refuse(Request {
                effort: Some("a\nb"),
                ..request("c1", None)
            }),
            "unknown_effort"
        );
    }

    #[test]
    fn request_ids_are_one_to_sixty_four_safe_characters() {
        assert!(request_id_valid("phone-1_A"));
        assert!(!request_id_valid(""));
        assert!(!request_id_valid(&"a".repeat(65)));
        assert!(request_id_valid(&"a".repeat(64)));
        assert!(!request_id_valid("a b"));
        assert!(!request_id_valid("가"));
    }

    #[test]
    fn answers_come_from_the_task_slot_and_the_last_error() {
        let started = answers_of(
            &json!({"task_operation": {
                "kind": "agent_start", "phase": "ready", "request_id": "r1", "pane_id": "remote:mini:pane:1", "device_id": "mini",
            }}),
            "local",
        );
        assert_eq!(
            started,
            [(
                "r1".to_owned(),
                Answer::Started {
                    device_id: "mini".into(),
                    pane_id: "remote:mini:pane:1".into()
                }
            )]
        );
        let local = answers_of(
            &json!({"task_operation": {
                "kind": "agent_start", "phase": "ready", "request_id": "r2", "pane_id": "w1:p1", "device_id": null,
            }}),
            "local",
        );
        assert_eq!(
            local[0].1,
            Answer::Started {
                device_id: "local".into(),
                pane_id: "w1:p1".into()
            }
        );
        let working = answers_of(
            &json!({"task_operation": {"kind": "agent_start", "phase": "working", "request_id": "r3"}}),
            "local",
        );
        assert!(working.is_empty());
        let other = answers_of(
            &json!({"task_operation": {"kind": "worktree_create", "phase": "ready", "request_id": "r4"}}),
            "local",
        );
        assert!(
            other.is_empty(),
            "a worktree made with no agent is no start"
        );
        let handed = answers_of(
            &json!({"task_operation": {
                "kind": "worktree_create", "agent_kind": "claude", "phase": "ready", "request_id": "r6",
                "pane_id": "w2:p1", "device_id": null,
            }}),
            "local",
        );
        assert_eq!(
            handed,
            [(
                "r6".to_owned(),
                Answer::Started {
                    device_id: "local".into(),
                    pane_id: "w2:p1".into()
                }
            )],
            "a worktree made for a hand-over answers as the agent start it is"
        );
        let refused = answers_of(
            &json!({"status": {"last_error": {"kind": "task_operation.busy", "request_id": "r5"}}}),
            "local",
        );
        assert_eq!(
            refused,
            [(
                "r5".to_owned(),
                Answer::Failed {
                    reason: "task_operation.busy".into()
                }
            )]
        );
        let unlabeled = answers_of(
            &json!({"status": {"last_error": {"kind": "x", "request_id": null}}}),
            "local",
        );
        assert!(unlabeled.is_empty());
    }

    #[test]
    fn recorded_answers_are_capped_and_replaced_by_id() {
        let mut kept = Vec::new();
        let failed = |reason: &str| Answer::Failed {
            reason: reason.into(),
        };
        assert!(record(&mut kept, vec![("a".into(), failed("x"))]));
        assert!(!record(&mut kept, vec![("a".into(), failed("x"))]));
        assert!(record(&mut kept, vec![("a".into(), failed("y"))]));
        for index in 0..KEPT_ANSWERS + 3 {
            record(&mut kept, vec![(format!("id{index}"), failed("x"))]);
        }
        assert_eq!(kept.len(), KEPT_ANSWERS);
        assert!(kept.iter().all(|(id, _)| id != "a"));
    }

    type AnswerChannel = (
        tokio::sync::watch::Sender<Answers>,
        tokio::sync::watch::Receiver<Answers>,
    );
    type Dispatch = Box<dyn FnOnce(Value) -> Result<(), &'static str> + Send>;

    fn channel() -> AnswerChannel {
        tokio::sync::watch::channel(Arc::new(Vec::new()))
    }

    fn counter() -> (Arc<AtomicUsize>, impl Fn() -> Dispatch) {
        let count = Arc::new(AtomicUsize::new(0));
        let make = {
            let count = Arc::clone(&count);
            move || {
                let count = Arc::clone(&count);
                Box::new(move |_: Value| {
                    count.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }) as Dispatch
            }
        };
        (count, make)
    }

    #[tokio::test]
    async fn a_repeated_request_id_starts_once_and_returns_the_first_answer() {
        let desk = Desk::default();
        let catalog = Catalog::of(&rest(), "local");
        let (sender, receiver) = channel();
        let (count, dispatch) = counter();
        sender.send_replace(Arc::new(vec![(
            "r1".to_owned(),
            Answer::Started {
                device_id: "local".into(),
                pane_id: "w1:p9".into(),
            },
        )]));
        let first = desk
            .start(
                "p",
                request("c1", None),
                &catalog,
                receiver.clone(),
                ANSWER_LIMIT,
                dispatch(),
            )
            .await;
        assert_eq!(first["ok"], true);
        assert_eq!(first["pane_id"], "w1:p9");
        let second = desk
            .start(
                "p",
                request("c1", None),
                &catalog,
                receiver.clone(),
                ANSWER_LIMIT,
                dispatch(),
            )
            .await;
        assert_eq!(second, first);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        // Another phone's identical id is its own request.
        desk.start(
            "q",
            request("c1", None),
            &catalog,
            receiver,
            ANSWER_LIMIT,
            dispatch(),
        )
        .await;
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_repeat_while_the_first_waits_joins_its_answer() {
        let desk = Arc::new(Desk::default());
        let catalog = Arc::new(Catalog::of(&rest(), "local"));
        let (sender, receiver) = channel();
        let (count, dispatch) = counter();
        let waiting = {
            let (desk, catalog, receiver, dispatch) = (
                Arc::clone(&desk),
                Arc::clone(&catalog),
                receiver.clone(),
                dispatch(),
            );
            tokio::spawn(async move {
                desk.start(
                    "p",
                    request("c1", None),
                    &catalog,
                    receiver,
                    ANSWER_LIMIT,
                    dispatch,
                )
                .await
            })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        let repeat = {
            let (desk, catalog, receiver, dispatch) = (
                Arc::clone(&desk),
                Arc::clone(&catalog),
                receiver.clone(),
                dispatch(),
            );
            tokio::spawn(async move {
                desk.start(
                    "p",
                    request("c1", None),
                    &catalog,
                    receiver,
                    ANSWER_LIMIT,
                    dispatch,
                )
                .await
            })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        sender.send_replace(Arc::new(vec![(
            "r1".to_owned(),
            Answer::Failed {
                reason: "task_operation.busy".into(),
            },
        )]));
        let (first, repeat) = (waiting.await.unwrap(), repeat.await.unwrap());
        assert_eq!(first["reason"], "task_operation.busy");
        assert_eq!(repeat, first);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_silent_core_times_out_and_a_repeat_waits_for_the_late_answer() {
        let desk = Desk::default();
        let catalog = Catalog::of(&rest(), "local");
        let (sender, receiver) = channel();
        let (count, dispatch) = counter();
        let first = desk
            .start(
                "p",
                request("c1", None),
                &catalog,
                receiver.clone(),
                Duration::from_millis(30),
                dispatch(),
            )
            .await;
        assert_eq!(
            (first["ok"].clone(), first["reason"].clone()),
            (json!(false), json!("timeout"))
        );
        let second = desk
            .start(
                "p",
                request("c1", None),
                &catalog,
                receiver.clone(),
                Duration::from_millis(30),
                dispatch(),
            )
            .await;
        assert_eq!(second, first);
        // The first start lands late: a repeat now gets its answer, still
        // without a second dispatch.
        sender.send_replace(Arc::new(vec![(
            "r1".to_owned(),
            Answer::Started {
                device_id: "local".into(),
                pane_id: "w1:p9".into(),
            },
        )]));
        let third = desk
            .start(
                "p",
                request("c1", None),
                &catalog,
                receiver,
                Duration::from_millis(30),
                dispatch(),
            )
            .await;
        assert_eq!(third["ok"], true, "{third}");
        assert_eq!(third["pane_id"], "w1:p9");
        assert_eq!(
            count.load(Ordering::SeqCst),
            1,
            "the first may still land, so the id is never dispatched again"
        );
    }

    #[tokio::test]
    async fn a_dispatch_that_failed_frees_the_id_for_a_retry() {
        let desk = Desk::default();
        let catalog = Catalog::of(&rest(), "local");
        let (_sender, receiver) = channel();
        let failed = desk
            .start(
                "p",
                request("c1", None),
                &catalog,
                receiver.clone(),
                ANSWER_LIMIT,
                |_| Err("attachment_lost"),
            )
            .await;
        assert_eq!(failed["reason"], "attachment_lost");
        let (count, dispatch) = counter();
        let _ = desk
            .start(
                "p",
                request("c1", None),
                &catalog,
                receiver,
                Duration::from_millis(10),
                dispatch(),
            )
            .await;
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn an_invalid_request_dispatches_nothing() {
        let desk = Desk::default();
        let catalog = Catalog::of(&rest(), "local");
        let (_sender, receiver) = channel();
        let (count, dispatch) = counter();
        let answer = desk
            .start(
                "p",
                request("nowhere", None),
                &catalog,
                receiver,
                ANSWER_LIMIT,
                dispatch(),
            )
            .await;
        assert_eq!(answer["reason"], "unknown_target");
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }
}
