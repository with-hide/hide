//! A start's migrations over the state folders released builds wrote.
//!
//! Each folder under `tests/fixtures/release-state/` was written by a
//! published release's own programs (`scripts/release_state/generate.py`):
//! a core and an SSH device it dialed, with agents, Views, letters, a moved
//! pane, Memory cards and the rest that store a device's id. The suite runs
//! what `hided` runs before the core reads the folder, `convert` and then
//! `name_devices`, on a copy of each, and holds the start to what an
//! operator upgrading from that release sees: nothing refused, every dialed
//! device named and connected rather than held, every store read by this
//! build's own loader, nothing lost, and a second start that writes
//! nothing.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    CORE_STATE, DELIVERY_LEDGER, MARKER_FILE, MISSIONS, PROJECT_MEMORY, WORKSPACE_VIEWS, convert,
    name_devices,
};
use crate::node::NodeId;

/// A diagnostic `kind` a loader emits when it did not use what was stored.
const NOT_USED: &[&str] = &[
    "unreadable",
    "discard",
    "version_unknown",
    "corrupt",
    "set_aside",
    "rebuilt",
    "dropped",
];

pub(crate) fn fixtures() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/release-state");
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap_or_else(|error| panic!("{}: {error}", root.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// Copies a released folder the way the release left it: every file and
/// folder private to the account, as a core writes them. Git keeps only the
/// bytes, and a store the core reads is refused when others can read it.
fn copy_tree(from: &Path, to: &Path) {
    use std::io::Write;
    hide_platform::fs::private::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            hide_platform::fs::private::create_new_file(&target)
                .unwrap()
                .write_all(&std::fs::read(entry.path()).unwrap())
                .unwrap();
        }
    }
}

/// A copy of a released folder as this build's start leaves it before the
/// core reads it (`convert`, then `name_devices`), for a test of what one
/// store then reads as.
pub(crate) fn started(fixture: &Path) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    started_at(fixture, dir.path());
    dir
}

/// [`started`], with the folder at `state`.
pub(crate) fn started_at(fixture: &Path, state: &Path) {
    copy_tree(fixture, state);
    let node = node_of(state);
    convert(state, &node).unwrap();
    name_devices(state, &node).unwrap();
}

/// What a start over `state` does that a start over a folder an earlier
/// start already converted must not: change or refuse something, or write
/// a file. Empty when it does none of them.
pub(crate) fn second_start(state: &Path) -> Vec<String> {
    let node = node_of(state);
    let mut failures = Vec::new();
    let before = digest(state);
    match (convert(state, &node), name_devices(state, &node)) {
        (Ok(converted), Ok(named)) => {
            if !converted.files.is_empty() || !named.renamed.is_empty() || !named.held.is_empty() {
                failures.push(format!(
                    "a second start changed something: {converted:?} {named:?}"
                ));
            }
        }
        (converted, named) => {
            failures.push(format!("a second start refused: {converted:?} {named:?}"))
        }
    }
    let written = digest(state);
    let changed: Vec<&String> = before
        .iter()
        .filter(|(path, bytes)| written.get(*path) != Some(*bytes))
        .map(|(path, _)| path)
        .chain(written.keys().filter(|path| !before.contains_key(*path)))
        .collect();
    if !changed.is_empty() {
        failures.push(format!("a second start wrote {changed:?}"));
    }
    failures
}

/// The node the core of a released folder ran as, which a start of this
/// build runs as too.
pub(crate) fn node_of(state: &Path) -> NodeId {
    NodeId::parse(json(state, MARKER_FILE)["node"].as_str().unwrap()).unwrap()
}

fn json(state: &Path, name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(state.join(name)).unwrap()).unwrap()
}

/// The ledger as a start reads it: from its store once one exists, from the
/// old file the release left before.
fn ledger(state: &Path) -> Value {
    let store = hide_kit::layout::delivery_store(state);
    if store.exists() {
        crate::delivery::store::read_value(&store).unwrap().unwrap()
    } else {
        json(state, DELIVERY_LEDGER)
    }
}

fn length(value: &Value, pointer: &str) -> usize {
    value
        .pointer(pointer)
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

/// The Memory cards of every Project, read from the database as it is.
fn cards(state: &Path) -> i64 {
    let path = state.join(PROJECT_MEMORY);
    if !path.exists() {
        return 0;
    }
    let connection =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    connection
        .query_row("SELECT count(*) FROM memory_items", [], |row| row.get(0))
        .unwrap()
}

/// What an operator would count before and after the upgrade.
#[derive(Debug, Eq, PartialEq)]
struct Counts {
    projects: usize,
    letters: usize,
    cards: i64,
}

fn counts(state: &Path) -> Counts {
    Counts {
        projects: length(&json(state, CORE_STATE), "/workspace_registrations"),
        letters: length(&ledger(state), "/letters"),
        cards: cards(state),
    }
}

/// Every JSON store under `state`, by its path, outside the backups the
/// migrations keep of the originals.
fn json_stores(state: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![state.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name() != Some(std::ffi::OsStr::new(super::BACKUP_DIR)) {
                    folders.push(path);
                }
            } else if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                found.push(path);
            }
        }
    }
    found
}

/// Reads every store with the loader the core starts with, and answers
/// what each did not use, by the loader's typed outcome or its diagnostic.
fn load_every_store(state: &Path, node: &NodeId) -> Vec<String> {
    let mut refused = Vec::new();
    let ((), records) = crate::diagnostics::capture(|| {
        let (ui, _, disposition) = crate::persistence::load(&state.join(CORE_STATE));
        if disposition != crate::persistence::LoadDisposition::Loaded {
            refused.push(format!("{CORE_STATE}: {disposition:?}"));
        }
        if ui.workspace_registrations.is_empty() {
            refused.push(format!("{CORE_STATE}: no project was read"));
        }
        let (_, outcome) = crate::workspace_views::load(&state.join(WORKSPACE_VIEWS), 0);
        if !matches!(outcome, crate::workspace_views::LoadOutcome::Loaded { .. }) {
            refused.push(format!("{WORKSPACE_VIEWS}: {outcome:?}"));
        }
        if let Err(reason) = crate::delivery::store::load(&hide_kit::layout::delivery_store(state))
        {
            refused.push(format!("{}: {reason}", hide_kit::layout::DELIVERY_STORE));
        }
        if let crate::mission_store::Restored::Unreadable(reason) =
            crate::mission_store::MissionStore::new(state).restore()
        {
            refused.push(format!("{MISSIONS}: {reason}"));
        }
        drop(crate::labels::store::LabelStore::open(
            Some(state),
            None,
            node.as_str(),
        ));
        drop(crate::agent_hooks::facts::HookFacts::restore(
            state.join(super::HOOK_FACTS),
            Vec::new,
        ));
        drop(
            crate::composer_store::ComposerStore::new(state.join(super::COMPOSER_MARKS)).restore(0),
        );
        let issues = state.join(super::LOCAL_ISSUES);
        if issues.exists()
            && let Err(reason) = crate::local_issues::load(&issues)
        {
            refused.push(format!("{}: {reason}", super::LOCAL_ISSUES));
        }
        match crate::links::store::LinkStore::open(&state.join(super::LINKS)) {
            Ok((_, crate::links::store::Opened::Existing)) => {}
            Ok((_, opened)) => refused.push(format!("{}: {opened:?}", super::LINKS)),
            Err(reason) => refused.push(format!("{}: {reason}", super::LINKS)),
        }
        let memory = state.join(PROJECT_MEMORY);
        if memory.exists()
            && let Err(error) = hide_memory::MemoryStore::open(&memory)
        {
            refused.push(format!("{PROJECT_MEMORY}: {error}"));
        }
        let usage = hide_kit::layout::usage_store(state);
        if usage.exists()
            && let Err(reason) = crate::usage_ledger::store::Store::open(&usage)
        {
            refused.push(format!("{}: {reason}", hide_kit::layout::USAGE_STORE));
        }
        let suggestions = state.join(hide_kit::layout::SUGGESTIONS_STORE);
        if suggestions.exists() {
            match crate::suggestions::store::SuggestionStore::open(&suggestions) {
                Ok((_, crate::suggestions::store::Opened::Existing)) => {}
                Ok((_, opened)) => refused.push(format!("suggestions: {opened:?}")),
                Err(reason) => refused.push(format!("suggestions: {reason}")),
            }
        }
    });
    refused.extend(
        records
            .iter()
            .filter(|record| {
                record["kind"]
                    .as_str()
                    .is_some_and(|kind| NOT_USED.iter().any(|word| kind.contains(word)))
            })
            .map(Value::to_string),
    );
    refused
}

/// What went wrong for one released folder; empty when it upgrades.
fn upgrade(fixture: &Path) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    copy_tree(fixture, state);
    let marker = json(state, MARKER_FILE);
    let node = NodeId::parse(marker["node"].as_str().unwrap()).unwrap();
    let core = json(state, CORE_STATE);
    let dialed: Vec<(String, String)> = core["device_registrations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["ssh_alias"].is_string())
        .map(|row| {
            (
                row["id"].as_str().unwrap().to_owned(),
                row.pointer("/host_consent/identity/machine_id")
                    .and_then(Value::as_str)
                    .unwrap()
                    .to_owned(),
            )
        })
        .collect();
    let before = counts(state);
    let mut failures = Vec::new();

    if let Err(refusal) = convert(state, &node) {
        return vec![format!("the conversion refused: {refusal}")];
    }
    let named = match name_devices(state, &node) {
        Ok(named) => named,
        Err(refusal) => return vec![format!("the device naming refused: {refusal}")],
    };
    if !named.held.is_empty() {
        failures.push(format!("devices held unconnected: {:?}", named.held));
    }
    let core = json(state, CORE_STATE);
    for (old, machine) in &dialed {
        let row = core["device_registrations"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| row["ssh_alias"].is_string() && row["id"] == machine.as_str());
        if row.is_none_or(|row| row["naming"] != "named") {
            failures.push(format!("{old} is not registered as {machine}, named"));
        }
        // An old id that still scopes a project, pane, tab or checkout
        // would point at a device that is no longer registered.
        let scoped = format!("remote:{old}:");
        if old != machine {
            // The old ledger file is only read: its store holds the ledger.
            let old_ledger = state.join(DELIVERY_LEDGER);
            for path in json_stores(state)
                .into_iter()
                .filter(|path| *path != old_ledger)
            {
                if std::fs::read_to_string(&path).unwrap().contains(&scoped) {
                    let store = path.strip_prefix(state).unwrap().display().to_string();
                    failures.push(format!("{store} still names {scoped}"));
                }
            }
            if ledger(state).to_string().contains(&scoped) {
                failures.push(format!(
                    "{} still names {scoped}",
                    hide_kit::layout::DELIVERY_STORE
                ));
            }
        }
    }

    failures.extend(second_start(state));

    let after = counts(state);
    if after != before {
        failures.push(format!("counts changed: {before:?} -> {after:?}"));
    }
    failures.extend(load_every_store(state, &node));
    failures.extend(records_kept(fixture, state));
    failures.extend(connections_kept(fixture, state));
    failures
}

/// The outside connections a release approved (the scenario's
/// `outside connections` step), as this build reads them (PRD
/// external-connections D-14, B37): one that reached the whole Hide (schema
/// 1's Act, schema 2's `all`) runs on as a full connection, and one that
/// reached less (schema 1's View only, schema 2's own work) ended, its key
/// asking the operator again. Read from the released JSON, so a folder
/// with no connection checks nothing.
fn connections_kept(fixture: &Path, state: &Path) -> Vec<String> {
    let file = hide_kit::layout::access_store(fixture);
    let Ok(bytes) = std::fs::read(&file) else {
        return Vec::new();
    };
    let released: Value = serde_json::from_slice(&bytes).unwrap();
    let read = std::fs::read(hide_kit::layout::access_store(state)).unwrap();
    let access = match crate::access::decode(&read) {
        Ok(stored) => crate::access::Access::restored(stored),
        Err(reason) => return vec![format!("the connections refused: {reason}")],
    };
    let mut failures = Vec::new();
    for connection in released["connections"].as_array().into_iter().flatten() {
        let name = connection["name"].as_str().unwrap_or_default();
        let whole = connection["mode"]["kind"] == "all" || connection["level"] == "act";
        let key = connection["key_sha256"].as_str().unwrap_or_default();
        let standing = access.standing(key);
        let kept = match standing {
            crate::access::Standing::Connected(ref now) => {
                whole && now.mode == crate::access::Mode::Full
            }
            crate::access::Standing::Ended(crate::access::Ended::Reapprove) => !whole,
            _ => false,
        };
        if !kept {
            failures.push(format!(
                "connection {name} (whole: {whole}) reads as {standing:?}"
            ));
        }
    }
    failures
}

/// The agent records a later build reads back about each agent, as the
/// release wrote them: who started under which session and model, which
/// slept or was archived under which conversation, the ledger's agents and
/// each project's choices. Read from the released JSON before any
/// migration, so a field this build's migration or loader drops shows.
fn released_facts(
    fixture: &Path,
) -> (std::collections::BTreeMap<&'static str, Vec<String>>, Value) {
    let core = json(fixture, CORE_STATE);
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let mut facts = std::collections::BTreeMap::new();
    facts.insert(
        "launches",
        core["pane_launches"]
            .as_object()
            .into_iter()
            .flat_map(|rows| rows.values())
            .map(|row| {
                launch_fact(
                    &text(&row["kind"]),
                    &text(&row["name"]),
                    &text(&row["choice"]["model"]),
                    &text(&row["session"]),
                )
            })
            .collect(),
    );
    facts.insert(
        "sleep records",
        core["agent_sleep"]["records"]
            .as_object()
            .into_iter()
            .flat_map(|rows| rows.values())
            .map(|row| {
                sleep_fact(
                    &text(&row["kind"]),
                    &text(&row["session_id"]),
                    &text(&row["identity_label"]),
                )
            })
            .collect(),
    );
    facts.insert(
        "dormant sleeps",
        core["agent_sleep"]["dormant"]
            .as_object()
            .into_iter()
            .flat_map(|rows| rows.iter())
            .map(|(id, row)| {
                let reference = &row["source_reference"];
                dormant_fact(&DormantIdentity {
                    sleep: Some(id.clone()),
                    kind: text(&row["kind"]),
                    session: text(&row["native_session_id"]),
                    reference: text(&reference["kind"]).zip(text(&reference["value"])),
                    owner: text(&row["label_owner"]),
                    label: text(&row["identity_label"]),
                })
            })
            .collect(),
    );
    facts.insert(
        "archived members",
        core["session_archive"]
            .as_object()
            .into_iter()
            .flat_map(|rows| rows.values())
            .flat_map(|row| row["members"].as_array().into_iter().flatten())
            .map(|member| session_fact(&text(&member["kind"]), &text(&member["native_session_id"])))
            .collect(),
    );
    // A device's old Home (PRD retire-hide-home): the registration as the
    // release stored it, flagged `home`, which this build keeps as it was and
    // records as a pending retirement.
    facts.insert(
        "old homes",
        core["workspace_registrations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["home"] == true)
            // By its name and folder: a device's registration id is renamed
            // with the device, and the loaded retirement must follow it, one
            // for each Home (two share the name).
            .map(|row| {
                format!(
                    "{} {}",
                    row["label"].as_str().unwrap_or_default(),
                    row["path"].as_str().unwrap_or_default()
                )
            })
            .collect(),
    );
    facts.insert(
        "ledger agents",
        json(fixture, DELIVERY_LEDGER)["agents"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| {
                agent_fact(
                    &text(&row["id"]),
                    &text(&row["name"]),
                    &text(&row["session"]),
                )
            })
            .collect(),
    );
    (facts, core["project_settings"].clone())
}

fn launch_fact(
    kind: &Option<String>,
    name: &Option<String>,
    model: &Option<String>,
    session: &Option<String>,
) -> String {
    format!("{kind:?} {name:?} model {model:?} session {session:?}")
}

fn sleep_fact(kind: &Option<String>, session: &Option<String>, label: &Option<String>) -> String {
    format!("{kind:?} session {session:?} label {label:?}")
}

fn session_fact(kind: &Option<String>, session: &Option<String>) -> String {
    format!("{kind:?} session {session:?}")
}

/// Who a session asleep with its pane closed is: its sleep, the agent's
/// kind and label, and the native session with the proof its wake checks.
struct DormantIdentity {
    sleep: Option<String>,
    kind: Option<String>,
    session: Option<String>,
    reference: Option<(String, String)>,
    owner: Option<String>,
    label: Option<String>,
}

fn dormant_fact(identity: &DormantIdentity) -> String {
    let DormantIdentity {
        sleep,
        kind,
        session,
        reference,
        owner,
        label,
    } = identity;
    format!(
        "{sleep:?} {kind:?} session {session:?} reference {reference:?} owner {owner:?} label {label:?}"
    )
}

fn agent_fact(id: &Option<String>, name: &Option<String>, session: &Option<String>) -> String {
    format!("{id:?} {name:?} session {session:?}")
}

/// The scenario step (`scripts/release_state/scenario.py`) that puts Pi on
/// the core to sleep with its pane closed.
const DORMANT_STEP: &str = "Pi on the core asleep with its pane closed";

/// What the release's run report (`<tag>.json` beside its folder) says a
/// step did: `None` when the run had no such step.
fn released_step(fixture: &Path, step: &str) -> Option<bool> {
    // Not `with_extension`: a tag's dots are not an extension.
    let mut name = fixture.file_name().unwrap().to_os_string();
    name.push(".json");
    let report = fixture.with_file_name(name);
    let report: Value = serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
    report["steps"]
        .as_array()?
        .iter()
        .find(|row| row["step"] == step)
        .and_then(|row| row["ok"].as_bool())
}

/// The project choices a later build reads, by field, as JSON: an absent
/// field reads as null, as the loader's default for it does.
const PROJECT_FIELDS: &[&str] = &[
    "name",
    "repository",
    "issue_source",
    "new_work",
    "base_branch",
    "auto_fetch",
    "guardrails",
];

/// Whether the loader this build starts with kept every released record:
/// each fact of [`released_facts`] is found in what it loaded, and every
/// store the scenario writes in every release holds at least one.
fn records_kept(fixture: &Path, state: &Path) -> Vec<String> {
    let (released, projects) = released_facts(fixture);
    let (ui, _, _) = crate::persistence::load(&state.join(CORE_STATE));
    let some = |value: &str| Some(value.to_owned());
    let mut loaded: std::collections::BTreeMap<&'static str, Vec<String>> =
        std::collections::BTreeMap::new();
    loaded.insert(
        "launches",
        ui.pane_launches
            .values()
            .map(|row| {
                launch_fact(
                    &some(&row.kind),
                    &some(&row.name),
                    &row.choice.model,
                    &row.session,
                )
            })
            .collect(),
    );
    loaded.insert(
        "sleep records",
        ui.agent_sleep
            .records
            .values()
            .map(|row| {
                sleep_fact(
                    &some(&row.kind),
                    &row.session_id,
                    &some(&row.identity_label),
                )
            })
            .collect(),
    );
    loaded.insert(
        "dormant sleeps",
        ui.agent_sleep
            .dormant
            .iter()
            .map(|(id, row)| {
                dormant_fact(&DormantIdentity {
                    sleep: some(id.as_str()),
                    kind: some(&row.kind),
                    session: some(&row.native_session_id),
                    reference: row
                        .source_reference
                        .as_ref()
                        .map(|reference| (reference.kind.clone(), reference.value.clone())),
                    owner: some(&row.label_owner),
                    label: some(&row.identity_label),
                })
            })
            .collect(),
    );
    loaded.insert(
        "archived members",
        ui.session_archive
            .records
            .values()
            .flat_map(|row| &row.members)
            .map(|member| session_fact(&some(&member.kind), &some(&member.native_session_id)))
            .collect(),
    );
    loaded.insert(
        "old homes",
        ui.home_retire
            .iter()
            .filter_map(|retirement| {
                ui.workspace_registrations
                    .iter()
                    .find(|registration| registration.id == retirement.registration_id)
                    .map(|registration| format!("{} {}", registration.label, registration.path))
            })
            .collect(),
    );
    loaded.insert(
        "ledger agents",
        crate::delivery::store::load(&hide_kit::layout::delivery_store(state))
            .map(|ledger| ledger.agents)
            .unwrap_or_default()
            .iter()
            .map(|row| agent_fact(&some(&row.id), &row.name, &some(&row.session)))
            .collect(),
    );
    let mut failures = Vec::new();
    // A sleep on a device is refused before 1.2.3, and a release whose
    // folder predates the Pi step wrote no dormant sleep; a release whose
    // report says its Pi slept wrote one.
    let pi_slept = released_step(fixture, DORMANT_STEP) == Some(true);
    for (store, facts) in &released {
        let optional = match *store {
            "sleep records" => true,
            "dormant sleeps" => !pi_slept,
            // An old Home is written by the releases that kept one.
            "old homes" => true,
            _ => false,
        };
        if facts.is_empty() && !optional {
            failures.push(format!(
                "the released folder holds no {store}: the scenario no longer writes them"
            ));
        }
        for fact in facts {
            if !loaded[store].contains(fact) {
                failures.push(format!("{store}: {fact} was not loaded"));
            }
        }
        // Each old Home is one pending retirement, no more and no fewer.
        if *store == "old homes" && loaded[store].len() != facts.len() {
            failures.push(format!(
                "{} old Homes were released, {} pending retirements were loaded",
                facts.len(),
                loaded[store].len()
            ));
        }
    }
    // A pending retirement names the device its registration was moved to, so
    // a device re-owned by the move is still asked about its own folder.
    for retirement in &ui.home_retire {
        let device = ui
            .workspace_registrations
            .iter()
            .find(|registration| registration.id == retirement.registration_id)
            .map(|registration| registration.device_id.as_str());
        if device != Some(retirement.device_id.as_str()) {
            failures.push(format!(
                "the pending retirement of {} names {}, its registration {device:?}",
                retirement.registration_id, retirement.device_id
            ));
        }
    }
    // Every record a released build wrote predates agent profiles: it loads
    // as the built-in default, and the start that wakes, resumes or reopens
    // it is the line every agent always had, asking nothing of its machine
    // (PRD agent-profiles D-27, B29).
    let recorded = ui
        .pane_launches
        .values()
        .map(|row| (row.kind.as_str(), row.profile.as_ref()))
        .chain(
            ui.agent_sleep
                .records
                .values()
                .map(|row| (row.kind.as_str(), row.profile.as_ref())),
        )
        .chain(
            ui.agent_sleep
                .dormant
                .values()
                .map(|row| (row.kind.as_str(), row.profile.as_ref())),
        )
        .chain(
            ui.session_archive
                .records
                .values()
                .flat_map(|row| &row.members)
                .map(|member| (member.kind.as_str(), member.profile.as_ref())),
        );
    for (kind, profile) in recorded {
        let argv = vec![kind.to_owned(), "--resume".to_owned()];
        let start = crate::launch::resolve(None, &crate::launch::Request::recorded(kind, profile))
            .map(|launch| (launch.record(), launch.line(argv.clone())));
        let default_line = Ok(crate::launch::StartLine {
            words: argv,
            attempt: None,
        });
        if profile.is_some() || start != Ok((None, default_line)) {
            failures.push(format!(
                "a released {kind} record does not start with the built-in default: {profile:?} {start:?}"
            ));
        }
    }
    // A later build wakes a dormant sleep only from a record that still
    // proves its session (`DormantRecord::validate`).
    for (id, record) in &ui.agent_sleep.dormant {
        if let Err(reason) = record.validate() {
            failures.push(format!("dormant sleep {}: {reason}", id.as_str()));
        }
    }
    let projects = projects.as_object().cloned().unwrap_or_default();
    if projects.is_empty() {
        failures.push("the released folder holds no project settings".to_owned());
    }
    for released in projects.values() {
        let root = released["root"].as_str().unwrap_or_default();
        let Some(read) = ui.project_settings.values().find(|read| read.root == root) else {
            failures.push(format!("the project settings of {root} were not loaded"));
            continue;
        };
        let read = serde_json::to_value(read).unwrap();
        for field in PROJECT_FIELDS {
            let (was, is) = (&released[*field], &read[*field]);
            if was != is {
                failures.push(format!("{root}'s {field} was {was}, loads as {is}"));
            }
        }
    }
    failures
}

/// The upgrade an operator makes from each released build: 1.2.1 users
/// lost their SSH device to a View's opener the renaming never reached.
#[test]
fn every_released_state_folder_upgrades_with_its_devices_named_and_nothing_lost() {
    let fixtures = fixtures();
    assert!(
        fixtures.iter().any(|path| path.ends_with("v1.2.1")),
        "the 1.2.1 folder is missing: {fixtures:?}"
    );
    let failures: Vec<String> = fixtures
        .iter()
        .flat_map(|fixture| {
            let tag = fixture.file_name().unwrap().to_string_lossy().into_owned();
            upgrade(fixture)
                .into_iter()
                .map(move |failure| format!("{tag}: {failure}"))
        })
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Every file under `root` with a digest of its bytes, by its path there.
fn digest(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    use sha2::Digest;
    let mut files = std::collections::BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(root).unwrap().display().to_string();
            files.insert(
                name,
                sha2::Sha256::digest(std::fs::read(&path).unwrap()).to_vec(),
            );
        }
    }
    files
}

/// The check of a released folder's connections holds this build to D-14
/// and says so when it does not: a schema 2 store's `all` connection runs on
/// as a full one and its `own` one asks again, and a store whose own-work
/// connection still runs fails the check.
#[test]
fn a_released_folders_connections_are_held_to_what_this_build_keeps() {
    let released = tempfile::tempdir().unwrap();
    let connection = |name: &str, kind: &str, key: char| {
        serde_json::json!({"id": format!("c-{name}"), "name": name, "mode": {"kind": kind},
            "created_ms": 1, "last_used_ms": 1, "key_sha256": key.to_string().repeat(64)})
    };
    let file = hide_kit::layout::access_store(released.path());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        serde_json::json!({"schema_version": 2, "connections": [
            connection("rs-whole", "all", 'a'), connection("rs-own", "own", 'b')]})
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        connections_kept(released.path(), released.path()),
        Vec::<String>::new()
    );

    let kept_both = tempfile::tempdir().unwrap();
    let file = hide_kit::layout::access_store(kept_both.path());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        serde_json::json!({"schema_version": 2, "connections": [
            connection("rs-whole", "all", 'a'), connection("rs-own", "all", 'b')]})
        .to_string(),
    )
    .unwrap();
    let failures = connections_kept(released.path(), kept_both.path());
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].starts_with("connection rs-own"), "{failures:?}");
}
