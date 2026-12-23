//! The JSON Schema of what the core writes, from the types that write it.
//!
//! Every schema here is of the serialized form, never of what reading would
//! accept: a field serde always writes is required, `null` included, and one
//! a `skip_serializing_if` can leave out is not.

use schemars::generate::SchemaSettings;
use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Map, Value, json};

/// The schema of `T` as a command answers it, for the CLI contract
/// (`contracts/hide-cli.json`).
pub(crate) fn written<T: JsonSchema>() -> Value {
    SchemaSettings::draft07()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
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

/// What `contracts/snapshot-types.schema.json` must say: the types the web
/// shell's own are generated from (`contracts/README.md`, Snapshot types).
///
/// Panics when two Rust types ask for one name, which the screen could not
/// tell apart.
pub fn snapshot_types() -> Value {
    let mut generator = SchemaSettings::draft07()
        .for_serialize()
        .with(|settings| settings.definitions_path = "/$defs".into())
        .into_generator();
    snapshot_parts(&mut generator);
    let mut types: Vec<(String, Value)> = generator.take_definitions(true).into_iter().collect();
    types.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, _) in &types {
        // schemars numbers the second type of a name.
        let taken = name.trim_end_matches(|c: char| c.is_ascii_digit());
        assert!(
            taken == name || types.iter().all(|(other, _)| other != taken),
            "two types are named {taken}: give one a #[schemars(rename)]"
        );
    }
    let mut types = Value::Object(types.into_iter().collect::<Map<_, _>>());
    left_out_is_never_null(&mut types);
    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$comment": "Generated from hide_core::schema::snapshot_types; never edit it by hand.",
        "$defs": types,
    })
}

/// Takes `null` out of every property that is not required. The one way an
/// `Option` field is left out is `skip_serializing_if = "Option::is_none"`,
/// so it is never written as `null`, which schemars does not say.
fn left_out_is_never_null(schema: &mut Value) {
    match schema {
        Value::Object(map) => {
            let required = map.get("required").cloned().unwrap_or_default();
            if let Some(Value::Object(properties)) = map.get_mut("properties") {
                for (name, property) in properties {
                    let always = required
                        .as_array()
                        .is_some_and(|names| names.iter().any(|written| written == name));
                    if !always {
                        without_null(property);
                    }
                }
            }
            map.values_mut().for_each(left_out_is_never_null);
        }
        Value::Array(items) => items.iter_mut().for_each(left_out_is_never_null),
        _ => {}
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
mod tests {
    use std::collections::BTreeMap;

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
        let mut schema = written::<Row>();
        left_out_is_never_null(&mut schema);
        assert_eq!(schema["required"], json!(["always"]));
        let properties = &schema["properties"];
        assert_eq!(properties["always"]["type"], json!(["string", "null"]));
        assert_eq!(properties["left_out"]["type"], json!("string"));
        assert_eq!(
            properties["part"]["allOf"],
            json!([{"$ref": "#/definitions/Part"}])
        );
        assert_eq!(
            properties["named"]["additionalProperties"]["type"],
            json!(["integer", "null"])
        );
    }
}
