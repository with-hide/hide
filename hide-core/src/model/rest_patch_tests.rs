use super::*;
use crate::model::Snapshot;

/// The window lays the same steps on the same states
/// (`web/src/restPatch.test.ts`), so what one side writes the other reads.
#[test]
fn each_step_of_the_shared_states_is_the_one_the_file_names() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/rest-patch.json")).unwrap();
    let states = fixture["states"].as_array().unwrap();
    let steps = fixture["steps"].as_array().unwrap();
    assert_eq!(states.len(), steps.len() + 1);
    for (at, (pair, wanted)) in states.windows(2).zip(steps).enumerate() {
        assert_eq!(
            &step(&pair[0], &pair[1]).unwrap_or(Value::Null),
            wanted,
            "from state {at}; contracts/README.md, Changed rows, says how to write the file again"
        );
    }
}

/// A field that holds no patched list still travels in `rest`, so a reader
/// gets every change once, in one place or the other.
#[test]
fn a_patched_delta_carries_each_changed_field_once() {
    let options: crate::model::CoreOptions = serde_json::from_value(serde_json::json!({
        "schema_version": 2, "node_id": "test-node", "app_state_path": ""
    }))
    .unwrap();
    let mut snapshot = Snapshot::initial(&options);
    let first = RestSections::capture(&snapshot, None, 1);
    assert!(
        RestPatch::between(1, &first, &first.clone())
            .unwrap()
            .is_none()
    );

    snapshot.navigator.devices[0].agent_count = 7;
    snapshot.navigator.siblings_shown = 9;
    let second = RestSections::capture(&snapshot, Some(&first), 2);
    let patch = RestPatch::between(1, &first, &second).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&patch).unwrap(),
        serde_json::json!({"base": 1, "navigator": {"devices": {
            "key": "id",
            "rows": {snapshot.navigator.devices[0].id.clone(): {"in": {"agent_count": {"to": 7}}}},
        }}})
    );
    let rest = |form| {
        serde_json::to_value(crate::model::RestWire {
            rest: &second,
            have_revision: 1,
            form,
        })
        .unwrap()
    };
    assert_eq!(
        rest(crate::model::RestForm::Rows),
        serde_json::json!({"navigator": {"siblings_shown": 9}})
    );
    // A reader that asked for whole fields still gets both.
    assert_eq!(
        rest(crate::model::RestForm::Fields),
        serde_json::json!({"navigator": {
            "siblings_shown": 9,
            "devices": snapshot.navigator.devices,
        }})
    );
}
