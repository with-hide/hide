//! Prints what `contracts/snapshot-types.schema.json` must say
//! (`contracts/README.md`, Snapshot types).

fn main() {
    let text = serde_json::to_string_pretty(&hide_core::schema::snapshot_types())
        .expect("a schema serializes");
    println!("{text}");
}
