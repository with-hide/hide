//! Values of the generated snapshot parts as serde writes them, which the
//! contract is held to. Every field is filled, and named here so that a new
//! one does not compile until it is, and between them the values of a part
//! meet every type it brings.
//!
//! Each part's file has a test of its own: CI repeats the tests of a changed
//! file, and every test of the crate for a changed test file that has none
//! (`scripts/ci-repeat.py`, `rust_plan`).

use std::collections::{BTreeMap, BTreeSet};

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use super::*;

mod agents;
mod automations;
mod dashboard;
mod desk;
mod devices;
mod disk;
mod frame;
mod kit;
mod links;
mod memory;
mod missions;
mod overview_graph;
mod plans;
mod pulls;
mod screen;
mod session_threads;
mod store;
mod suggestions;
mod views;
mod workspaces;

/// A value beside the name of its type in the contract.
type Written = (&'static str, Value);

fn all() -> Vec<Written> {
    [
        agents::written(),
        automations::written(),
        dashboard::written(),
        desk::written(),
        devices::written(),
        disk::written(),
        frame::written(),
        kit::written(),
        links::written(),
        memory::written(),
        missions::written(),
        overview_graph::written(),
        plans::written(),
        pulls::written(),
        screen::written(),
        session_threads::written(),
        store::written(),
        suggestions::written(),
        views::written(),
        workspaces::written(),
    ]
    .concat()
}

fn value(written: impl Serialize) -> Value {
    serde_json::to_value(written).expect("a snapshot part serializes")
}

fn text(words: &str) -> String {
    words.to_owned()
}

/// Every schema that describes a whole value refuses a field it does not
/// name, as the screen's types do. A union's cases and the two halves of
/// a flattened type describe one value together, so only the value does.
fn close(schema: &mut Value) {
    close_inside(schema);
    if let Some(map) = schema.as_object_mut()
        && ["properties", "$ref", "allOf", "anyOf", "oneOf"]
            .iter()
            .any(|key| map.contains_key(*key))
    {
        map.insert("unevaluatedProperties".into(), json!(false));
    }
}

fn close_inside(schema: &mut Value) {
    // A tuple, which draft 7 spells `items` and the draft read here does not.
    if let Some(map) = schema.as_object_mut()
        && let Some(Value::Array(mut parts)) = map.get("items").cloned()
    {
        parts.iter_mut().for_each(close);
        map.remove("items");
        map.insert("prefixItems".into(), Value::Array(parts));
    }
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        properties.values_mut().for_each(close);
    }
    for key in ["items", "additionalProperties"] {
        if let Some(whole) = schema.get_mut(key) {
            close(whole);
        }
    }
    for key in ["allOf", "anyOf", "oneOf"] {
        if let Some(Value::Array(parts)) = schema.get_mut(key) {
            parts.iter_mut().for_each(close_inside);
        }
    }
}

/// What of `written` the types of `contract` do not describe, and the types
/// that were met on the way. A validator reads the whole contract, so a name
/// has one for all its values.
fn read(contract: &Value, written: &[Written]) -> (Vec<String>, BTreeSet<String>) {
    let mut types = contract["$defs"].clone();
    let map = types.as_object_mut().unwrap();
    map.values_mut().for_each(close_inside);
    let mut validators = BTreeMap::new();
    let (mut wrong, mut met) = (Vec::new(), BTreeSet::new());
    for (name, value) in written {
        assert!(types.get(name).is_some(), "the contract has no {name}");
        let validator = validators.entry(name).or_insert_with(|| {
            jsonschema::validator_for(&json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "$ref": format!("#/$defs/{name}"),
                "unevaluatedProperties": false,
                "$defs": types,
            }))
            .unwrap()
        });
        wrong.extend(
            validator
                .iter_errors(value)
                .map(|error| format!("{name}{}: {error}", error.instance_path())),
        );
        let read = serde_json::to_value(validator.evaluate(value).list()).unwrap();
        met.extend(
            read["details"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|unit| unit["valid"] == true)
                .filter_map(|unit| {
                    let (_, place) = unit["schemaLocation"].as_str()?.split_once("$defs/")?;
                    Some(place.split('/').next()?.to_owned())
                }),
        );
    }
    (wrong, met)
}

/// The contract is made from the types' declarations, so a type that writes
/// itself another way agrees with the committed file and still says something
/// else than the wire. This holds it to values serde wrote.
fn assert_described(written: Vec<Written>) {
    let (wrong, _) = read(&snapshot_types(), &written);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_value_of_these_files_holds_every_type_of_the_contract() {
    let contract = snapshot_types();
    let (_, met) = read(&contract, &all());
    let missed: Vec<&String> = contract["$defs"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|name| !met.contains(*name))
        .collect();
    assert!(
        missed.is_empty(),
        "no value of src/schema/snapshot/written_parts holds {missed:?}"
    );
}

/// A type whose `Serialize` is written by hand and whose schema is not:
/// the field it leaves out and the one it adds are both found.
#[test]
fn a_schema_that_is_not_what_is_written_is_refused() {
    #[derive(JsonSchema)]
    #[allow(dead_code)]
    struct Pull {
        number: u64,
        draft: bool,
    }
    impl Serialize for Pull {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(Some(2))?;
            map.serialize_entry("number", &self.number)?;
            map.serialize_entry("state", "draft")?;
            map.end()
        }
    }
    #[derive(Serialize, JsonSchema)]
    struct Row {
        pull: Pull,
    }
    let mut generator = as_written().into_generator();
    generator.subschema_for::<Row>();
    let contract = json!({"$defs": generator.take_definitions(true)});
    let row = Row {
        pull: Pull {
            number: 1,
            draft: true,
        },
    };
    let (wrong, _) = read(&contract, &[("Row", value(row))]);
    let wrong = wrong.join("\n");
    assert!(
        wrong.contains("\"draft\" is a required property"),
        "{wrong}"
    );
    assert!(wrong.contains("'state'"), "{wrong}");
}
