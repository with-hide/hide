//! Prints what `contracts/fixtures/rest-patch.json` must say
//! (`contracts/README.md`, Changed rows): its states as they are, and the
//! step from each to the next as this build writes it.
use serde_json::Value;

fn main() {
    let path = std::env::args().nth(1).expect("the fixture's path");
    let text = std::fs::read_to_string(path).expect("the fixture is readable");
    let fixture: Value = serde_json::from_str(&text).expect("the fixture is JSON");
    let states = fixture["states"].as_array().expect("its states");
    let steps = states
        .windows(2)
        .map(|pair| hide_core::rest_patch_step(&pair[0], &pair[1]).unwrap_or(Value::Null));
    let lines = |values: Vec<String>| values.join(",\n");
    println!(
        "{{\"states\":[\n{}\n],\"steps\":[\n{}\n]}}",
        lines(states.iter().map(Value::to_string).collect()),
        lines(steps.map(|step| step.to_string()).collect())
    );
}
