//! The command line's edge: every answer `hide` prints leaves through here
//! (contract format 2, `docs/delivery/commands.md`).
//!
//! The core, the screen, Desk, the phone and the peer link keep the words
//! they have always used (`machine_unknown`, `access_revoked`, a field
//! `machine`); the command line prints them in their current spelling
//! (`device_unknown`, `bot_revoked`, `device_id`). This table is the one
//! place an old word becomes the new one, so an answer this Hide's core
//! wrote and one a Hide of an earlier version forwarded over the peer link
//! print alike, and nothing below the edge or on the link changes. The
//! contract's `renamed` section, the codes each command declares and its
//! answer names are written from the same table (`cli_contract`).
//!
//! A field is renamed only on the objects a command's typed answer owns, at
//! the paths [`RENAMES`] lists for that command, never by walking an answer:
//! what an answer carries as it was written (a mission's legacy `checkers`,
//! a plan, a letter's body, a store item, a page's result) keeps every key.
//! The renaming reads the answer as the JSON it reaches the command line as,
//! because that is what it is here: the core hands its answer over the
//! socket, and a Hide of an earlier version forwards its own over the peer
//! link with no type of this build to read it into. What binds each path to
//! the typed answer is a test: a path that names nothing fails, against the
//! contract's typed schema where the answer has one and against what the
//! core's types serialize for a mission's and an automation's.

use serde_json::Value;
use std::sync::OnceLock;

/// Each refusal code the core writes in its old spelling, and the spelling
/// the command line prints (`changes.md` C1-C30). Two of them land on codes
/// the core already answers with the same meaning (`device_unknown`,
/// `device_unavailable`).
pub const CODES: &[(&str, &str)] = &[
    ("machine_unknown", "device_unknown"),
    ("machine_unavailable", "device_unavailable"),
    ("machine_not_permitted", "device_not_permitted"),
    (
        "mission_machine_no_repository",
        "mission_device_no_repository",
    ),
    (
        "mission_machine_node_refused",
        "mission_device_node_refused",
    ),
    ("mission_machine_unavailable", "mission_device_unavailable"),
    ("beside_other_machine", "beside_other_device"),
    (
        "agent_sleep_core_machine_only",
        "agent_sleep_core_device_only",
    ),
    ("machine_identity_conflict", "device_identity_conflict"),
    ("access_ambiguous", "bot_ambiguous"),
    ("access_code_invalid", "bot_code_invalid"),
    ("access_core_only", "bot_core_only"),
    ("access_from_pane", "bot_from_pane"),
    ("access_join_pending", "bot_join_pending"),
    ("access_key_exists", "bot_key_exists"),
    ("access_key_unreadable", "bot_key_unreadable"),
    ("access_limit", "bot_limit"),
    ("access_name_taken", "bot_name_taken"),
    ("access_needs_agent", "bot_needs_agent"),
    ("access_not_connected", "bot_not_connected"),
    ("access_not_own_work", "bot_not_own_work"),
    ("access_operator_only", "bot_operator_only"),
    ("access_pending", "bot_pending"),
    ("access_reapprove", "bot_reapprove"),
    ("access_refused", "bot_refused"),
    ("access_request_expired", "bot_request_expired"),
    ("access_revoked", "bot_revoked"),
    ("access_spawn_parent", "bot_spawn_parent"),
    ("access_unavailable", "bot_unavailable"),
    // Not a refusal: the code an automation answer prints for a run that
    // went, and the pause it left, after the core moved to another device.
    // The saved pause reason keeps its spelling (`machine_changed`).
    (
        hide_core::automations::MACHINE_CHANGED,
        "automation_device_changed",
    ),
];

/// The answer fields that carry a device's id under an old name.
pub const FIELDS: &[(&str, &str)] = &[
    ("machine", "device_id"),
    ("machine_label", "device_label"),
    ("parent_machine", "parent_device_id"),
];

/// The contract's answer names that carried the bot topic's old word.
pub const ANSWERS: &[(&str, &str)] = &[
    ("access_list", "bot_list"),
    ("access_left", "bot_left"),
    ("access_standing", "bot_standing"),
];

/// The variable that names the bot a command runs as; both are read
/// (`crate::env`), and the contract names the new one.
pub const VARIABLES: &[(&str, &str)] = &[(crate::env::HIDE_ACCESS, crate::env::HIDE_BOT)];

/// The contract's top-level sections that moved.
pub const SECTIONS: &[(&str, &str)] = &[("access", "bot")];

/// Where one command's answer carries what [`FIELDS`] and [`CODES`]
/// rename. A path is read inside the answer (the line's `value`, or its
/// `result` on the topics that still print that) or, for `refused`, inside a
/// refusal's `error`: `""` is the object itself, a name steps into a key,
/// and `[]` into each item of a list.
#[derive(Clone, Copy, Debug)]
pub struct Renames {
    /// The command's words as the contract names them, now; the longest
    /// row that starts a command is its.
    pub command: &'static [&'static str],
    /// The objects whose own `machine`, `machine_label` and
    /// `parent_machine` are renamed.
    pub fields: &'static [&'static str],
    /// The same, inside a refusal's `error`.
    pub refused: &'static [&'static str],
    /// Strings that are a code the core wrote, other than the refusal's
    /// own (`error.code`, `reason`), which every command renames.
    pub codes: &'static [&'static str],
}

const AGENT: &[&str] = &["", "spawn"];
const SPAWN: &[&str] = &["spawn"];
const MISSION: &[&str] = &[
    "mission.nodes[]",
    "mission.nodes[].criteria[].checkers[]",
    "node",
    "node.criteria[].checkers[]",
];
const AUTOMATION_CODES: &[&str] = &[
    "paused.code",
    "automation.records[].reason",
    "items[].last_record.reason",
];

const fn answer(command: &'static [&'static str], fields: &'static [&'static str]) -> Renames {
    Renames {
        command,
        fields,
        refused: &[],
        codes: &[],
    }
}

/// Every command whose answer carries a renamed field or a code outside its
/// refusal.
pub const RENAMES: &[Renames] = &[
    Renames {
        command: &["agent"],
        fields: AGENT,
        refused: SPAWN,
        codes: &[],
    },
    answer(&["agent", "list"], &["items[]"]),
    answer(&["skill"], &[""]),
    answer(&["mcp"], &[""]),
    answer(&["bot", "list"], &[""]),
    answer(&["ps"], &["agents[]", "panes[]", "panes[].agent"]),
    answer(&["mission"], MISSION),
    Renames {
        command: &["automation"],
        fields: &[],
        refused: &[],
        codes: AUTOMATION_CODES,
    },
];

/// Commands whose lines stay byte for byte: what one Hide runs on another
/// machine's account, which an older Hide reads and cannot change
/// (`cli_contract::BETWEEN_HIDES`), and the bare documents a tool reads
/// before it knows the contract's format.
fn kept(command: &[&str]) -> bool {
    match command {
        ["device", verb, ..] => crate::cli_contract::BETWEEN_HIDES.contains(verb),
        ["version" | "status" | "contract", ..] => true,
        _ => false,
    }
}

/// `old`'s printed spelling: the new code for an old one, else `old`.
pub fn code(old: &str) -> &str {
    renamed(CODES, old)
}

/// `old`'s printed answer name.
pub fn answer_name(old: &str) -> &str {
    renamed(ANSWERS, old)
}

fn renamed<'a>(table: &'static [(&'static str, &'static str)], old: &'a str) -> &'a str {
    table
        .iter()
        .find(|(from, _)| *from == old)
        .map_or(old, |(_, to)| to)
}

/// The command this process runs, by its current words: set once by
/// `hide`'s `main` before the command runs.
static COMMAND: OnceLock<Vec<String>> = OnceLock::new();

/// Records which command this process prints answers for: the words after
/// `hide`, read as the command they name today.
pub fn begin(args: &[String]) {
    let words = hide_shell::retired::current(args.get(1..).unwrap_or_default());
    let _ = COMMAND.set(words);
}

/// Prints one JSON line of an answer as the command line spells it.
pub fn print(line: &Value) {
    println!("{}", printed(line.clone()));
}

/// `line` as [`print`] writes it, for the command [`begin`] recorded.
pub fn printed(line: Value) -> Value {
    let words: Vec<&str> = COMMAND
        .get()
        .map(|words| words.iter().map(String::as_str).collect())
        .unwrap_or_default();
    line_for(&words, line)
}

/// An error text a command returns, printed on standard error: a refusal's
/// code, which a command returns alone after its JSON line, in its new
/// spelling; any other text as it is, since it may carry what the caller
/// wrote (a path, a name).
pub fn text(error: &str) -> String {
    let words: Vec<&str> = COMMAND
        .get()
        .map(|words| words.iter().map(String::as_str).collect())
        .unwrap_or_default();
    text_for(&words, error)
}

/// [`text`] for `command`.
pub fn text_for(command: &[&str], error: &str) -> String {
    if kept(command) {
        return error.to_owned();
    }
    let trimmed = error.trim_end();
    let printed = code(trimmed);
    if printed == trimmed {
        return error.to_owned();
    }
    format!("{printed}{}", &error[trimmed.len()..])
}

/// `line`, an answer of `command` (its current words), as the command line
/// prints it.
pub fn line_for(command: &[&str], mut line: Value) -> Value {
    if kept(command) {
        return line;
    }
    if line.get("ok") == Some(&Value::Bool(false)) {
        rename_code(line.pointer_mut("/error/code"));
        rename_code(line.get_mut("reason"));
    }
    let Some(renames) = RENAMES
        .iter()
        .filter(|renames| command.starts_with(renames.command))
        .max_by_key(|renames| renames.command.len())
    else {
        return line;
    };
    for key in ["value", "result"] {
        if let Some(answer) = line.get_mut(key) {
            for path in renames.fields {
                at(answer, path, &mut rename_fields);
            }
            for path in renames.codes {
                at(answer, path, &mut |value| rename_code(Some(value)));
            }
        }
    }
    if let Some(error) = line.get_mut("error") {
        for path in renames.refused {
            at(error, path, &mut rename_fields);
        }
    }
    line
}

fn rename_code(value: Option<&mut Value>) {
    if let Some(value) = value
        && let Some(old) = value.as_str()
    {
        let new = code(old);
        if new != old {
            *value = Value::String(new.to_owned());
        }
    }
}

/// Renames `object`'s own fields, keeping their place in the line.
fn rename_fields(object: &mut Value) {
    let Some(map) = object.as_object_mut() else {
        return;
    };
    if !FIELDS.iter().any(|(old, _)| map.contains_key(*old)) {
        return;
    }
    *map = std::mem::take(map)
        .into_iter()
        .map(|(key, value)| (renamed(FIELDS, &key).to_owned(), value))
        .collect();
}

/// Calls `act` on each value `path` names inside `value`.
fn at(value: &mut Value, path: &str, act: &mut dyn FnMut(&mut Value)) {
    if path.is_empty() {
        act(value);
        return;
    }
    let (step, rest) = path.split_once('.').unwrap_or((path, ""));
    let (key, each) = match step.strip_suffix("[]") {
        Some(key) => (key, true),
        None => (step, false),
    };
    let Some(inner) = value.get_mut(key) else {
        return;
    };
    if each {
        for item in inner.as_array_mut().into_iter().flatten() {
            at(item, rest, act);
        }
    } else {
        at(inner, rest, act);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_old_code_prints_its_new_spelling_in_a_refusal_of_either_shape() {
        for (old, new) in CODES {
            let value_side = json!({"ok": false, "error": {"code": old, "message": "m"}});
            assert_eq!(
                line_for(&["agent", "spawn"], value_side),
                json!({"ok": false, "error": {"code": new, "message": "m"}}),
            );
            let result_side = json!({"ok": false, "reason": old, "next_action": "m"});
            assert_eq!(
                line_for(&["mission", "node"], result_side),
                json!({"ok": false, "reason": new, "next_action": "m"}),
            );
        }
        // A code that did not move, and a `reason` of a success, stay.
        let kept = json!({"ok": false, "error": {"code": "device_unknown", "message": "m"}});
        assert_eq!(line_for(&["agent", "list"], kept.clone()), kept);
        let success = json!({"ok": true, "reason": "machine_unknown"});
        assert_eq!(line_for(&["letter", "send"], success.clone()), success);
    }

    /// A 1.2.13 peer forwards its core's answer as it wrote it; the edge
    /// prints it like this Hide's own.
    #[test]
    fn a_peers_old_code_and_field_print_in_the_new_spelling() {
        let forwarded =
            json!({"ok": false, "error": {"code": "machine_unavailable", "message": "m"}});
        assert_eq!(
            line_for(&["pane", "read"], forwarded)["error"]["code"],
            "device_unavailable"
        );
        let listed = json!({"ok": true, "value": {"items": [
            {"id": "a1", "machine": "d1", "pane": "p"},
            {"id": "a2", "machine": "d2", "pane": "q"},
        ]}});
        assert_eq!(
            line_for(&["agent", "list"], listed),
            json!({"ok": true, "value": {"items": [
                {"id": "a1", "device_id": "d1", "pane": "p"},
                {"id": "a2", "device_id": "d2", "pane": "q"},
            ]}}),
        );
    }

    #[test]
    fn fields_are_renamed_at_the_listed_paths_and_keep_their_place() {
        let ps = json!({"ok": true, "value": {
            "panes": [{"machine": "d1", "machine_label": "mini", "pane": "p",
                       "agent": {"machine": "d1", "parent_machine": null}}],
            "agents": [{"machine": "d2", "parent_machine": "d1"}],
        }});
        let printed = line_for(&["ps"], ps);
        assert_eq!(
            printed,
            json!({"ok": true, "value": {
                "panes": [{"device_id": "d1", "device_label": "mini", "pane": "p",
                           "agent": {"device_id": "d1", "parent_device_id": null}}],
                "agents": [{"device_id": "d2", "parent_device_id": "d1"}],
            }})
        );
        let keys: Vec<&String> = printed["value"]["panes"][0]
            .as_object()
            .expect("a pane")
            .keys()
            .collect();
        assert_eq!(keys, ["device_id", "device_label", "pane", "agent"]);
        let spawn = json!({"ok": false, "error": {"code": "machine_unknown", "message": "m",
                                                  "spawn": {"id": "s1", "machine": "d1"}}});
        assert_eq!(
            line_for(&["agent", "spawn"], spawn)["error"],
            json!({"code": "device_unknown", "message": "m",
                   "spawn": {"id": "s1", "device_id": "d1"}})
        );
        let catalog = json!({"ok": true, "value": {"machine": null, "items": []}});
        assert_eq!(
            line_for(&["agent", "catalog"], catalog)["value"],
            json!({"device_id": null, "items": []})
        );
    }

    /// Each value `path` names inside `value`; empty when a step is absent.
    fn reached<'a>(value: &'a Value, path: &str) -> Vec<&'a Value> {
        if path.is_empty() {
            return vec![value];
        }
        let (step, rest) = path.split_once('.').unwrap_or((path, ""));
        let (key, each) = step
            .strip_suffix("[]")
            .map_or((step, false), |key| (key, true));
        let Some(inner) = value.get(key) else {
            return Vec::new();
        };
        if each {
            inner
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|item| reached(item, rest))
                .collect()
        } else {
            reached(inner, rest)
        }
    }

    /// A mission's and an automation's answers have no typed schema in the
    /// contract (its `mission` and `automation` answers name their top keys
    /// only), so each path the table lists for them is checked here against
    /// an answer built from what the core's types serialize: a node's own
    /// `machine` (`NodeView::machine`), a checker's (`Checker`, through its
    /// own serde), and an automation's records (`Run`) as `show` and `list`
    /// print them (`automation_cli::printed_item`). A path that names nothing
    /// in them fails; every other row's paths are checked against the
    /// contract's typed schemas (`cli_contract`,
    /// `each_listed_field_path_is_in_the_answer_schema_it_names`).
    #[test]
    fn each_listed_path_of_an_untyped_answer_is_in_the_answer_it_names() {
        let checker: hide_core::mission_criteria::Checker =
            serde_json::from_value(json!({"worker": {"agent": "claude"}, "machine": "d2"}))
                .unwrap();
        let node = json!({"key": "n1", "machine": "d1",
                          "criteria": [{"key": "c1", "checkers": [checker]}]});
        let mission = json!({"mission": {"id": "mission-1", "nodes": [node.clone()]},
                             "mission_id": "mission-1", "node": node});
        let moved = hide_core::automations::MACHINE_CHANGED;
        let run: hide_core::automations::Run = serde_json::from_value(json!({
            "number": 1, "trigger": "manual", "started_at_unix_ms": 1,
            "state": "failed", "attempt": 1, "reason": moved,
        }))
        .unwrap();
        let item = json!({"id": "a1", "reads_as": null, "next_run_at_unix_ms": null,
                          "paused": null, "records": [run]});
        let automation = json!({
            "automation": crate::automation_cli::printed_item(item.clone(), true),
            "items": [crate::automation_cli::printed_item(item, false)],
            "paused": {"code": moved},
        });
        for (command, answer) in [("mission", mission), ("automation", automation)] {
            let row = RENAMES.iter().find(|row| row.command == [command]).unwrap();
            for path in row.fields {
                let objects = reached(&answer, path);
                assert!(!objects.is_empty(), "{command}: {path} names nothing");
                for object in objects {
                    assert!(
                        object.get("machine").is_some(),
                        "{command}: {path} has no machine"
                    );
                }
            }
            for path in row.codes {
                let codes = reached(&answer, path);
                assert!(!codes.is_empty(), "{command}: {path} names nothing");
                assert!(codes.iter().all(|code| *code == moved), "{command}: {path}");
            }
        }
    }

    /// What an answer carries as it was written keeps every key: a
    /// mission's legacy `checkers`, a plan, a letter's body, a store item's
    /// own settings, a page's result.
    #[test]
    fn an_authored_or_saved_machine_key_is_never_renamed() {
        let mission = json!({"ok": true, "result": {"mission": {
            "checkers": {"machine": "legacy", "access": "x", "workspace": "w"},
            "plan": {"nodes": [{"key": "n1", "machine": "authored"}]},
            "nodes": [{"key": "n1", "machine": "d1",
                       "criteria": [{"checkers": [{"pane": "p", "machine": "d2"}],
                                     "evidence": {"machine": "kept"}}]}],
        }}});
        assert_eq!(
            line_for(&["mission", "show"], mission),
            json!({"ok": true, "result": {"mission": {
                "checkers": {"machine": "legacy", "access": "x", "workspace": "w"},
                "plan": {"nodes": [{"key": "n1", "machine": "authored"}]},
                "nodes": [{"key": "n1", "device_id": "d1",
                           "criteria": [{"checkers": [{"pane": "p", "device_id": "d2"}],
                                         "evidence": {"machine": "kept"}}]}],
            }}})
        );
        let letter = json!({"ok": true, "result": {"id": "l1", "body": "{\"machine\":\"m\"}",
                                                  "sender": {"machine": "kept"}}});
        assert_eq!(line_for(&["letter", "show"], letter.clone()), letter);
        let store = json!({"ok": true, "value": {"machine": "d1",
            "item": {"settings": {"machine": "kept", "env": {"machine": "kept"}}}}});
        assert_eq!(
            line_for(&["skill", "show"], store),
            json!({"ok": true, "value": {"device_id": "d1",
                "item": {"settings": {"machine": "kept", "env": {"machine": "kept"}}}}})
        );
        let page = json!({"ok": true, "value": {"value": {"machine": "page"}}});
        assert_eq!(line_for(&["browser", "eval"], page.clone()), page);
    }

    #[test]
    fn an_automation_prints_the_moved_core_as_its_new_code() {
        let changed = json!({"ok": true, "value": {
            "automation": {"paused": {"reason": "machine_changed"},
                           "records": [{"reason": "automation_machine_changed"}]},
            "paused": {"code": "automation_machine_changed", "fix": "f"},
        }});
        assert_eq!(
            line_for(&["automation", "run"], changed),
            json!({"ok": true, "value": {
                "automation": {"paused": {"reason": "machine_changed"},
                               "records": [{"reason": "automation_device_changed"}]},
                "paused": {"code": "automation_device_changed", "fix": "f"},
            }})
        );
        let listed = json!({"ok": true, "value": {"items": [
            {"last_record": {"reason": "automation_machine_changed"}}]}});
        assert_eq!(
            line_for(&["automation", "list"], listed)["value"]["items"][0]["last_record"]["reason"],
            "automation_device_changed"
        );
    }

    /// What one Hide runs on another, and the bare documents, stay byte for
    /// byte; a command outside every row renames codes only.
    #[test]
    fn the_verbs_between_hides_and_the_bare_documents_print_as_they_were() {
        let look = json!({"ok": false, "reason": "machine_unavailable", "look": {"machine": "m"}});
        for verb in crate::cli_contract::BETWEEN_HIDES {
            assert_eq!(line_for(&["device", verb], look.clone()), look);
        }
        let connect = json!({"ok": true, "machine": "build"});
        assert_eq!(line_for(&["connect"], connect.clone()), connect);
        assert_eq!(
            line_for(&["device", "list"], look)["reason"],
            "device_unavailable"
        );
    }

    #[test]
    fn an_error_text_names_its_code_in_the_new_spelling_and_nothing_else() {
        assert_eq!(text("machine_unknown"), "device_unknown");
        assert_eq!(text("access_revoked\n"), "bot_revoked\n");
        // Text around a word is the caller's or a message: a brief file the
        // caller named keeps its path.
        let missing = "--brief-file /missing/machine_unknown.txt could not be read: No such file or directory (os error 2)";
        assert_eq!(text(missing), missing);
        assert_eq!(
            text("access_revoked: run hide bot status"),
            "access_revoked: run hide bot status"
        );
        assert_eq!(
            text_for(&["device", "look-ssh"], "machine_unavailable"),
            "machine_unavailable"
        );
    }

    #[test]
    fn the_table_names_each_old_word_once_and_no_new_word_is_old() {
        for table in [CODES, FIELDS, ANSWERS, VARIABLES, SECTIONS] {
            let olds: std::collections::BTreeSet<&str> =
                table.iter().map(|(old, _)| *old).collect();
            assert_eq!(olds.len(), table.len());
            for (_, new) in table {
                assert!(!olds.contains(new), "{new}");
            }
        }
    }
}
