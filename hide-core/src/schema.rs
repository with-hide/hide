//! The JSON Schema of what the core writes, from the types that write it.
//!
//! The snapshot's is of the serialized form, never of what reading would
//! accept: a field serde always writes is required, `null` included, and one
//! a `skip_serializing_if` can leave out is not.

use std::collections::BTreeMap;

use schemars::generate::SchemaSettings;
use schemars::transform::{RecursiveTransform, ReplaceConstValue};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde_json::{Map, Value, json};

/// The schema of `T`, an answer of a command, as the CLI contract spells it.
///
/// `contracts/hide-cli.json` changes no value within a format, and format 2
/// was written by schemars 0.8: what reading the answer would accept, in that
/// version's spelling ([`as_format_2`]). The next format can say what is
/// written instead (#4392).
pub(crate) fn answer_schema<T: JsonSchema>() -> Value {
    SchemaSettings::draft07()
        .with_transform(ReplaceConstValue::default())
        .with_transform(RecursiveTransform(as_format_2))
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

/// Spells one schema as schemars 0.8 did: one line a paragraph, `required`
/// in order, and an unsigned number's least as a decimal with no greatest.
fn as_format_2(schema: &mut Schema) {
    if let Some(Value::String(text)) = schema.get_mut("description") {
        let paragraphs: Vec<String> = text
            .split("\n\n")
            .map(|paragraph| paragraph.trim().replace('\n', " "))
            .collect();
        *text = paragraphs.join("\n\n");
    }
    let unsigned = |format: &str| format.starts_with("uint");
    if schema
        .get("format")
        .and_then(Value::as_str)
        .is_some_and(unsigned)
    {
        schema.insert("minimum".into(), json!(0.0));
        schema.remove("maximum");
    }
    if let Some(Value::Array(names)) = schema.get_mut("required") {
        names.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
    }
}

/// The word a value of a wire enum is written as, for the kind of an error or
/// of a log line that carries it: the enum's `serde` rename is the one list.
pub(crate) fn word(value: impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(word)) => word,
        other => panic!("a wire enum is written as a word: {other:?}"),
    }
}

/// The parts of the snapshot whose screen types are generated: each type
/// named here brings every type it reaches. The rest of `web/src/snapshot.ts`
/// is still written by hand.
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
pub fn snapshot_types() -> Value {
    let mut generator = as_written().into_generator();
    snapshot_parts(&mut generator);
    let types = generator.take_definitions(true);
    if let Some(name) = shared_name(&types) {
        panic!("two types are named {name}: give one a #[schemars(rename)]");
    }
    let types: BTreeMap<String, Value> = types.into_iter().collect();
    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$comment": "Generated from hide_core::schema::snapshot_types; never edit it by hand.",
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
#[cfg(test)]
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

#[cfg(test)]
mod written_parts;

#[cfg(test)]
mod tests {
    use serde::Serialize;

    use super::*;

    /// The committed file is what the types say, so a type that changes
    /// without it fails here. Write it again with the command in
    /// `contracts/README.md`, Snapshot types.
    #[test]
    fn the_committed_snapshot_types_are_what_the_core_writes() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../contracts/snapshot-types.schema.json"
        );
        let committed: Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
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
