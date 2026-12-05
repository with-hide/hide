//! Prints what `contracts/notice-surfaces.json` must say (`contracts/README.md`,
//! Notice surfaces).

fn main() {
    let text = serde_json::to_string_pretty(&hide_core::agent_state::notice_table::contract())
        .expect("the contract is JSON");
    println!("{text}");
}
