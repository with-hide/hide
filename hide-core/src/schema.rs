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

/// The parts of the snapshot whose screen types are generated: each type
/// named here brings every type it reaches. The rest of `web/src/snapshot.ts`
/// is still written by hand.
fn snapshot_parts(generator: &mut SchemaGenerator) {
    // Skills and MCP servers (`KitSnapshot::store`, `status.store_answers`,
    // `status.store_asks`).
    generator.subschema_for::<hide_kit::store::StoreReport>();
    generator.subschema_for::<crate::model::StoreAnswer>();
    generator.subschema_for::<crate::runtime::StoreAskSnapshot>();
}

/// The name two of `types` asked for: schemars calls the second `<name>2`.
fn shared_name(types: &Map<String, Value>) -> Option<&String> {
    types
        .keys()
        .find(|name| types.contains_key(&format!("{name}2")))
}

/// A schema of what a derived `Serialize` writes. A `Serialize` written by
/// hand, or a field with `serialize_with`, needs a schema written by hand
/// too, which `the_contract_describes_what_serde_writes` below holds.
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

#[cfg(test)]
mod written_parts;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde::ser::SerializeMap;
    use serde::{Serialize, Serializer};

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

    /// What of `value` the type `name` of `contract` does not describe, and
    /// the types that were met on the way.
    fn read(contract: &Value, name: &str, value: &Value) -> (Vec<String>, BTreeSet<String>) {
        let mut types = contract["$defs"].clone();
        let map = types.as_object_mut().unwrap();
        assert!(map.contains_key(name), "the contract has no {name}");
        map.values_mut().for_each(close_inside);
        let validator = jsonschema::validator_for(&json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$ref": format!("#/$defs/{name}"),
            "unevaluatedProperties": false,
            "$defs": types,
        }))
        .unwrap();
        let wrong = validator
            .iter_errors(value)
            .map(|error| format!("{name}{}: {error}", error.instance_path()))
            .collect();
        let read = serde_json::to_value(validator.evaluate(value).list()).unwrap();
        let met = read["details"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|unit| unit["valid"] == true)
            .filter_map(|unit| {
                let (_, place) = unit["schemaLocation"].as_str()?.split_once("$defs/")?;
                Some(place.split('/').next()?.to_owned())
            })
            .collect();
        (wrong, met)
    }

    /// The contract is made from the types' declarations, so a type that
    /// writes itself another way agrees with the committed file and still
    /// says something else than the wire. This holds it to values serde
    /// wrote, and every type of it to being in one of them.
    #[test]
    fn the_contract_describes_what_serde_writes() {
        let contract = snapshot_types();
        let mut wrong = Vec::new();
        let mut met = BTreeSet::new();
        for (name, value) in written_parts::all() {
            let (errors, types) = read(&contract, name, &value);
            wrong.extend(errors);
            met.extend(types);
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        let missed: Vec<&String> = contract["$defs"]
            .as_object()
            .unwrap()
            .keys()
            .filter(|name| !met.contains(*name))
            .collect();
        assert!(
            missed.is_empty(),
            "no value of src/schema/written_parts.rs holds {missed:?}"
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
        let (wrong, _) = read(&contract, "Row", &serde_json::to_value(row).unwrap());
        let wrong = wrong.join("\n");
        assert!(
            wrong.contains("\"draft\" is a required property"),
            "{wrong}"
        );
        assert!(wrong.contains("'state'"), "{wrong}");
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
