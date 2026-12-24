//! The schema of the snapshot, which the web shell's types are generated from
//! (`contracts/README.md`, Snapshot types).
//!
//! It is of the serialized form, never of what reading would accept: a field
//! serde always writes is required, `null` included, and one a
//! `skip_serializing_if` can leave out is not.
//!
//! Only tests read it, so it and the snapshot types' own `JsonSchema` are in
//! the test build alone: in every build they took a tenth of the crate's check.

use std::collections::BTreeMap;

use schemars::generate::SchemaSettings;
use schemars::transform::RecursiveTransform;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde_json::{Map, Value, json};

/// The parts of the snapshot whose screen types are generated: each type
/// named here brings every type it reaches.
fn snapshot_parts(generator: &mut SchemaGenerator) {
    // Skills and MCP servers (`KitSnapshot::store`, `status.store_answers`,
    // `status.store_asks`).
    generator.subschema_for::<hide_kit::store::StoreReport>();
    generator.subschema_for::<crate::model::StoreAnswer>();
    generator.subschema_for::<crate::runtime::StoreAskSnapshot>();
    // Disk sizes and a project's cleanup (`Checkout::disk`, `Workspace::disk`,
    // `Workspace::cleanup`).
    generator.subschema_for::<crate::model::DiskUsageSnapshot>();
    generator.subschema_for::<crate::model::ProjectDiskSnapshot>();
    generator.subschema_for::<crate::worktree_cleanup::CleanupSnapshot>();
    // The Overview map (`overview_graph`, `ui_state.overview_graph`).
    generator.subschema_for::<crate::model::OverviewGraphSnapshot>();
    generator.subschema_for::<crate::model::OverviewGraphChoices>();
    // Pull requests, issues and the backlog.
    generator.subschema_for::<crate::model::PullRequestSnapshot>();
    generator.subschema_for::<crate::model::GithubStatusSnapshot>();
    generator.subschema_for::<crate::model::PrWorkSnapshot>();
    generator.subschema_for::<crate::model::IssueWorkSnapshot>();
    generator.subschema_for::<crate::model::IssueSettingsSnapshot>();
    generator.subschema_for::<crate::issues::ProjectIssuesSnapshot>();
    generator.subschema_for::<crate::issues::IssueLinkSnapshot>();
    generator.subschema_for::<crate::tasks::ProjectTasksSnapshot>();
    generator.subschema_for::<crate::model::TaskView>();
    generator.subschema_for::<crate::agent_state::work::family::SessionPulls>();
    generator.subschema_for::<crate::agent_state::work::family::PrGroup>();
    generator.subschema_for::<crate::mission_repos::RepoPr>();
    generator.subschema_for::<crate::links::ledger::PrSettlement>();
    // Adding a project, and the operations its screens follow.
    generator.subschema_for::<crate::model::ProjectAddReceiptSnapshot>();
    generator.subschema_for::<crate::model::TaskOperationSnapshot>();
    generator.subschema_for::<crate::model::RepositoryCloneSnapshot>();
    // A project's Memory, and what the operator does with a card.
    generator.subschema_for::<crate::model::MemorySnapshot>();
    generator.subschema_for::<crate::model::MemoryAction>();
    // Links, work records and the archive.
    generator.subschema_for::<crate::links::LinkPanelSnapshot>();
    generator.subschema_for::<crate::links::LinkSummariesSnapshot>();
    generator.subschema_for::<crate::links::ledger::SessionRecordSnapshot>();
    generator.subschema_for::<crate::links::ledger::SessionWorkSummary>();
    generator.subschema_for::<crate::links::ledger::SessionSearchSnapshot>();
    generator.subschema_for::<crate::session_archive::ArchivedSessionSnapshot>();
    // Each pane's own plan.
    generator.subschema_for::<crate::runtime::plans::PlansSnapshot>();
    // Views, the editor's documents and changed files.
    generator.subschema_for::<crate::model::ViewLayoutSnapshot>();
    generator.subschema_for::<crate::model::ViewFeedbackSnapshot>();
    generator.subschema_for::<crate::model::ViewFeedbackSendSnapshot>();
    generator.subschema_for::<crate::model::OpenedViewSnapshot>();
    generator.subschema_for::<crate::model::LookSnapshot>();
    generator.subschema_for::<crate::model::PaneFindSnapshot>();
    generator.subschema_for::<crate::model::EditorSnapshot>();
    generator.subschema_for::<crate::model::DocumentsWire>();
    generator.subschema_for::<crate::model::ChangesSnapshot>();
    generator.subschema_for::<crate::model::RemainsSnapshot>();
    generator.subschema_for::<crate::model::ExplorerOperationSnapshot>();
    // The install kit, agent profiles and the first run.
    generator.subschema_for::<crate::model::KitSnapshot>();
    generator.subschema_for::<crate::agent_profiles::ProfileAnswer>();
    generator.subschema_for::<crate::model::FirstRun>();
    generator.subschema_for::<crate::model::FirstRunChoices>();
    generator.subschema_for::<crate::model::ScreenIntro>();
    generator.subschema_for::<crate::model::MachineProfilesSnapshot>();
    // Missions, and the events and the brief of the one that is open.
    generator.subschema_for::<crate::runtime::missions::MissionsSnapshot>();
    generator.subschema_for::<crate::runtime::mission_events::MissionEventsSnapshot>();
    generator.subschema_for::<crate::runtime::mission_brief::MissionBriefSnapshot>();
    // Projects, checkouts, tabs and panes, and who works in them.
    generator.subschema_for::<crate::model::WorkspaceSnapshot>();
    generator.subschema_for::<crate::model::InactiveProjectGroupSnapshot>();
    generator.subschema_for::<crate::agent_state::tally::scope::Scope>();
    generator.subschema_for::<crate::agent_state::header::Header>();
    generator.subschema_for::<crate::model::PaneLayoutSnapshot>();
    generator.subschema_for::<crate::model::PaneFloorSnapshot>();
    generator.subschema_for::<crate::model::PaneFocusRequestSnapshot>();
    generator.subschema_for::<crate::model::TerminalPaneSnapshot>();
    generator.subschema_for::<crate::model::InputRequestSnapshot>();
    generator.subschema_for::<crate::model::AsyncOperationSnapshot>();
    generator.subschema_for::<crate::model::InputQueueSnapshot>();
    generator.subschema_for::<crate::model::RecentClosedSnapshot>();
    generator.subschema_for::<crate::model::RecentCheckout>();
    generator.subschema_for::<crate::model::RecentPlace>();
    generator.subschema_for::<crate::model::WorkspaceRegistration>();
    generator.subschema_for::<crate::model::SidebarLens>();
    generator.subschema_for::<crate::model::SidebarSections>();
    generator.subschema_for::<crate::model::SidebarProject>();
    generator.subschema_for::<crate::model::StrayHandOffSnapshot>();
    generator.subschema_for::<crate::model::DetailItem>();
    generator.subschema_for::<crate::model::WorktreeRemovalSnapshot>();
    // Suggestions, background AI and the Conductor's settings.
    generator.subschema_for::<crate::model::SuggestionsSnapshot>();
    generator.subschema_for::<crate::model::BackgroundAiSnapshot>();
    generator.subschema_for::<crate::missions::ConductorSettings>();
    generator.subschema_for::<crate::model::WslDistributionSnapshot>();
    generator.subschema_for::<crate::model::AddedAgentSnapshot>();
    // An agent's session read as a conversation, and the finds in it.
    generator.subschema_for::<crate::model::ThreadCapability>();
    generator.subschema_for::<crate::model::SessionThreadSnapshot>();
    generator.subschema_for::<crate::model::SessionThreadHistorySnapshot>();
    generator.subschema_for::<crate::model::SessionThreadFindSnapshot>();
    // Agents' rows, what a card opens of them, and the sessions asleep.
    generator.subschema_for::<crate::model::SidebarAgentSnapshot>();
    generator.subschema_for::<crate::runtime::turn_answer::TurnAnswerReadSnapshot>();
    // Automations.
    generator.subschema_for::<crate::automations::AutomationsSnapshot>();
    // Hide Bot's sections, and the answers of a call on its threads.
    generator.subschema_for::<crate::model::DeskSnapshot>();
    generator.subschema_for::<crate::model::DeskLiveSnapshot>();
    generator.subschema_for::<crate::model::DeskCommandsSnapshot>();
    generator.subschema_for::<crate::model::DeskMentionsSnapshot>();
    generator.subschema_for::<crate::model::DeskJobsSnapshot>();
    generator.subschema_for::<crate::model::SessionCardsSnapshot>();
    generator.subschema_for::<crate::model::DeskThreadsSection>();
    generator.subschema_for::<crate::model::DeskThreadPage>();
    generator.subschema_for::<crate::model::DeskThreadListPage>();
    generator.subschema_for::<crate::model::DeskThreadsPage>();
    generator.subschema_for::<crate::model::DeskThreadCancelled>();
    generator.subschema_for::<crate::model::DeskThreadStopped>();
    // Everything else the shell holds, which names the parts above.
    generator.subschema_for::<crate::model::RestSections>();
}

/// The name two of `types` asked for: schemars calls the second `<name>2`.
fn shared_name(types: &Map<String, Value>) -> Option<&String> {
    types
        .keys()
        .find(|name| types.contains_key(&format!("{name}2")))
}

/// A schema of what a derived `Serialize` writes. A `Serialize` written by
/// hand, or a field with `serialize_with`, needs a schema written by hand
/// too, which `written_parts` holds.
fn as_written() -> SchemaSettings {
    SchemaSettings::draft07()
        .for_serialize()
        .with(|settings| settings.definitions_path = "/$defs".into())
        .with_transform(RecursiveTransform(left_out_is_never_null))
}

/// What `contracts/snapshot-types.schema.json` must say: the types the web
/// shell's own are generated from (`contracts/README.md`, Snapshot types).
///
/// Panics when two Rust types ask for one name, which the screen could not
/// tell apart.
fn snapshot_types() -> Value {
    let mut generator = as_written().into_generator();
    snapshot_parts(&mut generator);
    let types = generator.take_definitions(true);
    if let Some(name) = shared_name(&types) {
        panic!("two types are named {name}: give one a #[schemars(rename)]");
    }
    let types: BTreeMap<String, Value> = types.into_iter().collect();
    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$comment": "Generated from hide_core::schema::snapshot::snapshot_types; never edit it by hand.",
        "$defs": types,
    })
}

/// Takes `null` out of every property that is not required. The one way an
/// `Option` field is left out is `skip_serializing_if = "Option::is_none"`,
/// so it is never written as `null`, which schemars does not say.
fn left_out_is_never_null(schema: &mut Schema) {
    let required = schema.get("required").cloned().unwrap_or_default();
    let Some(Value::Object(properties)) = schema.get_mut("properties") else {
        return;
    };
    for (name, property) in properties {
        let always = required
            .as_array()
            .is_some_and(|names| names.iter().any(|written| written == name));
        if !always {
            without_null(property);
        }
    }
}

fn without_null(property: &mut Value) {
    let Some(property) = property.as_object_mut() else {
        return;
    };
    if let Some(Value::Array(types)) = property.get_mut("type") {
        types.retain(|name| name != "null");
        if let [only] = types.as_slice() {
            let only = only.clone();
            property.insert("type".into(), only);
        }
    }
    if let Some(Value::Array(choices)) = property.get_mut("anyOf") {
        choices.retain(|choice| choice["type"] != "null");
        if choices.len() == 1 {
            // `allOf` keeps the property's own words beside a `$ref`.
            let only = property.remove("anyOf").expect("read above");
            property.insert("allOf".into(), only);
        }
    }
}

/// Every word of the string type `name` of the contract, for a test that
/// walks them.
pub(crate) fn words(name: &str) -> Vec<Value> {
    fn read(schema: &Value) -> Vec<Value> {
        match (&schema["enum"], &schema["const"], &schema["oneOf"]) {
            (Value::Array(words), ..) => words.clone(),
            (_, word @ Value::String(_), _) => vec![word.clone()],
            (_, _, Value::Array(cases)) => cases.iter().flat_map(read).collect(),
            _ => panic!("the contract has no words here: {schema}"),
        }
    }
    read(&snapshot_types()["$defs"][name])
}

mod written_parts;

mod tests {
    use serde::Serialize;

    use super::*;

    const COMMITTED: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../contracts/snapshot-types.schema.json"
    );

    #[test]
    #[ignore = "writes contracts/snapshot-types.schema.json, as contracts/README.md, Snapshot types, says"]
    fn write_the_snapshot_types() {
        let types = serde_json::to_string_pretty(&snapshot_types()).unwrap();
        std::fs::write(COMMITTED, types + "\n").unwrap();
    }

    /// The committed file is what the types say, so a type that changes
    /// without it fails here. Write it again with the command in
    /// `contracts/README.md`, Snapshot types.
    #[test]
    fn the_committed_snapshot_types_are_what_the_core_writes() {
        let committed: Value =
            serde_json::from_str(&std::fs::read_to_string(COMMITTED).unwrap()).unwrap();
        assert!(
            committed == snapshot_types(),
            "contracts/snapshot-types.schema.json is not what the types say; write it again as contracts/README.md, Snapshot types, says"
        );
    }

    #[test]
    fn two_types_of_one_name_are_found_and_a_name_that_ends_in_a_digit_is_not() {
        let names = |names: &[&str]| -> Map<String, Value> {
            names
                .iter()
                .map(|name| ((*name).to_owned(), json!({})))
                .collect()
        };
        assert_eq!(shared_name(&names(&["Sha", "Sha256"])), None);
        assert_eq!(
            shared_name(&names(&["Row", "Source", "Source2"])),
            Some(&"Source".to_owned())
        );
    }

    /// The one difference the screen branches on: a value that is `null`, and
    /// a field that is not there.
    #[test]
    fn a_field_always_written_is_null_and_one_left_out_is_absent() {
        #[derive(Serialize, JsonSchema)]
        struct Row {
            always: Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            left_out: Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            part: Option<Part>,
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            named: BTreeMap<String, Option<u64>>,
        }
        #[derive(Serialize, JsonSchema)]
        struct Part {
            count: u64,
        }
        let schema = as_written()
            .into_generator()
            .into_root_schema_for::<Row>()
            .to_value();
        assert_eq!(schema["required"], json!(["always"]));
        let properties = &schema["properties"];
        assert_eq!(properties["always"]["type"], json!(["string", "null"]));
        assert_eq!(properties["left_out"]["type"], json!("string"));
        assert_eq!(
            properties["part"]["allOf"],
            json!([{"$ref": "#/$defs/Part"}])
        );
        assert_eq!(
            properties["named"]["additionalProperties"]["type"],
            json!(["integer", "null"])
        );
    }
}
