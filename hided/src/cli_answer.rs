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
//! link with no type of this build to read it into, and reading it into one
//! would drop every field this build does not name. What binds each path to
//! the typed answer is a test: each command's paths are exactly the objects
//! of its answer's typed schema in the contract that carry an owned field,
//! and a real answer of the real `hide` checks a mission's and an
//! automation's, whose answers have no typed schema there.

use serde_json::{Value, json};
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
    (
        "access_approval_operator_only",
        "bot_approval_operator_only",
    ),
    ("access_bot_deleted", "bot_deleted"),
    ("access_bot_off", "bot_off"),
    ("access_bot_talk_only", "bot_talk_only"),
    ("access_bot_unknown", "bot_unknown"),
    ("access_code_invalid", "bot_code_invalid"),
    ("access_core_only", "bot_core_only"),
    ("access_from_pane", "bot_from_pane"),
    ("access_in_flight", "bot_in_flight"),
    ("access_join_pending", "bot_join_pending"),
    ("access_key_exists", "bot_key_exists"),
    ("access_key_unreadable", "bot_key_unreadable"),
    ("access_limit", "bot_limit"),
    ("access_mode_required", "bot_mode_required"),
    ("access_name_taken", "bot_name_taken"),
    ("access_needs_agent", "bot_needs_agent"),
    ("access_not_connected", "bot_not_connected"),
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
/// rename. A path is read inside the answer (the line's `value`, once the
/// line is in the one shape) or, for `refused`, inside a refusal's `error`: `""` is the object itself, a name steps into a key,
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

const OWN: &[&str] = &[""];
const MISSION: &[&str] = &["mission.nodes[]", "mission.nodes[].criteria[].checkers[]"];
const MISSION_SHOW: &[&str] = &[
    "mission.nodes[]",
    "mission.nodes[].criteria[].checkers[]",
    "node",
    "node.criteria[].checkers[]",
];
const RECORDS: &[&str] = &["automation.records[].reason"];

const fn answer(command: &'static [&'static str], fields: &'static [&'static str]) -> Renames {
    Renames {
        command,
        fields,
        refused: &[],
        codes: &[],
    }
}

const fn codes(command: &'static [&'static str], codes: &'static [&'static str]) -> Renames {
    Renames {
        command,
        fields: &[],
        refused: &[],
        codes,
    }
}

/// Every command whose answer carries a renamed field or a code outside its
/// refusal, by its exact words. A command's typed answer in the contract
/// says which of its objects carry an owned field, and the paths here must
/// be exactly those (`cli_contract`,
/// `each_command_renames_exactly_the_paths_its_answer_has`); a mission's and
/// an automation's answers have no typed schema there, and a real answer of
/// the real `hide` checks them (`web/e2e/mission-letters.spec.ts`,
/// `hided/tests/it/automations.rs`).
pub const RENAMES: &[Renames] = &[
    answer(&["agent", "register"], OWN),
    answer(&["agent", "list"], &["items[]"]),
    answer(&["agent", "show"], &["", "spawn"]),
    answer(&["agent", "show", "here"], OWN),
    answer(&["agent", "ask-human"], OWN),
    answer(&["agent", "adopt"], OWN),
    answer(&["agent", "end"], &["", "spawn"]),
    answer(&["agent", "sleep"], OWN),
    answer(&["agent", "switch"], OWN),
    Renames {
        command: &["agent", "spawn"],
        fields: OWN,
        refused: &["spawn"],
        codes: &[],
    },
    answer(&["agent", "catalog"], OWN),
    answer(&["agent", "profile", "list"], OWN),
    answer(&["agent", "profile", "add"], OWN),
    answer(&["agent", "profile", "edit"], OWN),
    answer(&["agent", "profile", "default"], OWN),
    answer(&["agent", "profile", "remove"], OWN),
    answer(&["agent", "profile", "reinstall"], OWN),
    answer(&["skill", "list"], OWN),
    answer(&["skill", "show"], OWN),
    answer(&["skill", "add"], OWN),
    answer(&["skill", "update"], OWN),
    answer(&["skill", "on"], OWN),
    answer(&["skill", "off"], OWN),
    answer(&["skill", "remove"], OWN),
    answer(&["mcp", "list"], OWN),
    answer(&["mcp", "show"], OWN),
    answer(&["mcp", "add"], OWN),
    answer(&["mcp", "edit"], OWN),
    answer(&["mcp", "on"], OWN),
    answer(&["mcp", "off"], OWN),
    answer(&["mcp", "remove"], OWN),
    // `bot status --all`, the connections `bot list` listed before it
    // listed bots (PRD external-connections B33).
    answer(&["bot", "status"], OWN),
    answer(&["ps"], &["agents[]", "panes[]", "panes[].agent"]),
    answer(&["mission", "create"], MISSION),
    answer(&["mission", "plan"], MISSION),
    answer(&["mission", "show"], MISSION_SHOW),
    answer(&["mission", "node"], MISSION),
    answer(&["mission", "record"], MISSION),
    answer(&["mission", "skip"], MISSION),
    answer(&["mission", "defect"], MISSION),
    answer(&["mission", "gate"], MISSION),
    answer(&["mission", "start"], MISSION),
    answer(&["mission", "decide"], MISSION),
    answer(&["mission", "delay"], MISSION),
    answer(&["mission", "close"], MISSION),
    answer(&["mission", "reopen"], MISSION),
    answer(&["mission", "take"], MISSION),
    codes(&["automation", "add"], RECORDS),
    codes(&["automation", "show"], RECORDS),
    codes(&["automation", "edit"], RECORDS),
    codes(&["automation", "pause"], RECORDS),
    codes(&["automation", "resume"], RECORDS),
    codes(
        &["automation", "run"],
        &["paused.code", "automation.records[].reason"],
    ),
    codes(&["automation", "list"], &["items[].last_record.reason"]),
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
/// prints it: in the one shape, `{"ok":true,"value":…}` or
/// `{"ok":false,"error":{"code","message",…}}`, with the old words renamed.
pub fn line_for(command: &[&str], line: Value) -> Value {
    if kept(command) {
        return line;
    }
    let mut line = shaped(command, line);
    if line.get("ok") == Some(&Value::Bool(false)) {
        rename_code(line.pointer_mut("/error/code"));
    }
    let Some(renames) = RENAMES
        .iter()
        .filter(|renames| command.starts_with(renames.command))
        .max_by_key(|renames| renames.command.len())
    else {
        return line;
    };
    if let Some(answer) = line.get_mut("value") {
        for path in renames.fields {
            at(answer, path, &mut rename_fields);
        }
        for path in renames.codes {
            at(answer, path, &mut |value| rename_code(Some(value)));
        }
    }
    if let Some(error) = line.get_mut("error") {
        for path in renames.refused {
            at(error, path, &mut rename_fields);
        }
    }
    line
}

/// A refusal's own keys, which keep their names under `error`
/// (`changes.md` S4). `request_id` is among them only beside `applied`,
/// where it is the caller's retry key ([`shaped`]).
pub const REFUSAL_KEYS: &[&str] = &[
    "detail",
    "applied",
    "view_id",
    "display",
    "page",
    "result",
    "request_id",
];

/// What a success on the result side carries beside `result` that is part
/// of its answer, and so moves into the `value` (`design.md` D1): a loaded
/// page (P+), a View's context and the View (C+), and a pane's reference
/// (B+).
const ANSWER_KEYS: &[&str] = &["page", "context", "view", "reference"];

/// A success's round trip, which the one shape does not print: the
/// transport tag, the daemon's own request id and a hook's installation.
const ROUND_TRIP_KEYS: &[&str] = &["type", "request_id", "install"];

/// `line`, an answer of `command`, in the one shape: the one place each
/// shape 1.2.13 printed becomes it (`design.md` D1). The daemon, the core
/// and the commands answer in those shapes, from this Hide and from an older
/// one alike, so no printer writes the envelope itself.
///
/// - A page action's record (A+, `{"ok":true,"clicked":…}`, `eval`'s
///   `{"ok":true,"value":V}`, or `{"ok":true,"value":V,"type":T}` for a
///   value with no JSON form) is the `value` whole: the page printer
///   (`browser_page::run`) is its only source and always hands that record,
///   whose `eval` form is the same bytes as a line in the one shape. A text
///   a page command was asked to print as JSON (T) is the `value` as it is.
/// - A success on the result side (R+, R2+, P+, and C+ and B+ with no
///   `result`): `result` is the `value`, the keys of [`ANSWER_KEYS`] move
///   into it, and those of [`ROUND_TRIP_KEYS`] go.
/// - A refusal on the result side (R-, R2-, P-, U-): `reason` and
///   `next_action` are the `error`'s `code` and `message`, and the keys of
///   [`REFUSAL_KEYS`] move under `error` by the same names; `request_id`
///   is the daemon's own round trip, except beside `applied`, where it is
///   the key the caller retries with.
///
/// A key no move names stays where it was, after `ok` and the `value` or
/// `error`; a line already in the one shape is only put in that order, and
/// one with no `ok` is printed as it is.
fn shaped(command: &[&str], line: Value) -> Value {
    let page_action = matches!(command, ["browser", verb, ..]
        if crate::browser_page::VERBS.contains(verb));
    let mut map = match line {
        Value::String(_) if page_action => return json!({"ok": true, "value": line}),
        Value::Object(map) => map,
        other => return other,
    };
    match map.get("ok") {
        Some(Value::Bool(true)) if page_action => {
            map.remove("ok");
            let record = Value::Object(std::mem::take(&mut map));
            map.insert("value".to_owned(), record);
        }
        Some(Value::Bool(true))
            if !map.contains_key("value")
                && (map.contains_key("result")
                    || ANSWER_KEYS.iter().any(|key| map.contains_key(*key))) =>
        {
            for key in ROUND_TRIP_KEYS {
                map.remove(*key);
            }
            let mut value = map
                .remove("result")
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
            if let Value::Object(answer) = &mut value {
                for key in ANSWER_KEYS {
                    if let Some(moved) = map.remove(*key) {
                        answer.insert((*key).to_owned(), moved);
                    }
                }
            }
            map.insert("value".to_owned(), value);
        }
        Some(Value::Bool(false)) if !map.contains_key("error") && map.contains_key("reason") => {
            map.remove("type");
            if !map.contains_key("applied") {
                map.remove("request_id");
            }
            let mut error = serde_json::Map::new();
            error.insert(
                "code".to_owned(),
                map.remove("reason").unwrap_or(Value::Null),
            );
            if let Some(message) = map.remove("next_action") {
                error.insert("message".to_owned(), message);
            }
            for key in REFUSAL_KEYS {
                if let Some(value) = map.remove(*key) {
                    error.insert((*key).to_owned(), value);
                }
            }
            map.insert("error".to_owned(), Value::Object(error));
        }
        Some(Value::Bool(_)) => {}
        _ => return Value::Object(map),
    }
    // `ok` first, then the answer or the error, then any key no move named.
    let mut ordered = serde_json::Map::new();
    ordered.insert(
        "ok".to_owned(),
        map.remove("ok").unwrap_or(Value::Bool(true)),
    );
    for key in ["value", "error"] {
        if let Some(value) = map.remove(key) {
            ordered.insert(key.to_owned(), value);
        }
    }
    ordered.extend(map);
    Value::Object(ordered)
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
                json!({"ok": false, "error": {"code": new, "message": "m"}}),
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

    /// What an answer carries as it was written keeps every key: a
    /// mission's legacy `checkers`, a plan, a letter's body, a store item's
    /// own settings, a page's result.
    #[test]
    fn an_authored_or_saved_machine_key_is_never_renamed() {
        let mission = json!({"ok": true, "value": {"mission": {
            "checkers": {"machine": "legacy", "access": "x", "workspace": "w"},
            "plan": {"nodes": [{"key": "n1", "machine": "authored"}]},
            "nodes": [{"key": "n1", "machine": "d1",
                       "criteria": [{"checkers": [{"pane": "p", "machine": "d2"}],
                                     "evidence": {"machine": "kept"}}]}],
        }}});
        assert_eq!(
            line_for(&["mission", "show"], mission),
            json!({"ok": true, "value": {"mission": {
                "checkers": {"machine": "legacy", "access": "x", "workspace": "w"},
                "plan": {"nodes": [{"key": "n1", "machine": "authored"}]},
                "nodes": [{"key": "n1", "device_id": "d1",
                           "criteria": [{"checkers": [{"pane": "p", "device_id": "d2"}],
                                         "evidence": {"machine": "kept"}}]}],
            }}})
        );
        let letter = json!({"ok": true, "value": {"id": "l1", "body": "{\"machine\":\"m\"}",
                                                  "sender": {"machine": "kept"}}});
        assert_eq!(line_for(&["letter", "show"], letter.clone()), letter);
        let store = json!({"ok": true, "value": {"machine": "d1",
            "item": {"settings": {"machine": "kept", "env": {"machine": "kept"}}}}});
        assert_eq!(
            line_for(&["skill", "show"], store),
            json!({"ok": true, "value": {"device_id": "d1",
                "item": {"settings": {"machine": "kept", "env": {"machine": "kept"}}}}})
        );
        let page = json!({"ok": true, "value": {"machine": "page"}});
        assert_eq!(
            line_for(&["browser", "eval"], page),
            json!({"ok": true, "value": {"value": {"machine": "page"}}})
        );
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
            line_for(&["device", "list"], look),
            json!({"ok": false, "error": {"code": "device_unavailable"}, "look": {"machine": "m"}}),
        );
    }

    #[test]
    fn an_error_text_names_its_code_in_the_new_spelling_and_nothing_else() {
        assert_eq!(text("machine_unknown"), "device_unknown");
        assert_eq!(text("access_revoked\n"), "bot_revoked\n");
        assert_eq!(code("access_code_invalid"), "bot_code_invalid");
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

    /// Each shape 1.2.13 printed (`design.md` D1), as 1.2.13 printed it,
    /// through the edge every answer leaves by: the lines are the capture's
    /// (`answers-1.2.13/`), or for a row the capture could not reach (one
    /// that needs a desktop window, or a View that is open) the line
    /// 1.2.13's source builds, named in the row; each expected line is
    /// written from D1's table, not from this module.
    #[test]
    fn every_shape_1_2_13_printed_prints_in_the_one_shape() {
        let rows: Vec<Value> =
            serde_json::from_str(include_str!("../tests/fixtures/one-shape-rows.json")).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for row in &rows {
            let command: Vec<&str> = row["command"]
                .as_array()
                .unwrap()
                .iter()
                .map(|word| word.as_str().unwrap())
                .collect();
            let printed = line_for(&command, row["printed"].clone());
            assert_eq!(
                printed, row["format_2"],
                "{} ({})",
                row["row"], row["source"]
            );
            let keys: Vec<&String> = printed.as_object().unwrap().keys().collect();
            let side = if printed["ok"] == true {
                "value"
            } else {
                "error"
            };
            assert_eq!(keys, ["ok", side], "{}", row["row"]);
            seen.insert(
                row["row"]
                    .as_str()
                    .unwrap()
                    .split(' ')
                    .next()
                    .unwrap()
                    .to_owned(),
            );
        }
        assert_eq!(
            seen.into_iter().collect::<Vec<_>>(),
            [
                "A+", "B+", "C+", "P+", "P-", "R+", "R-", "R2+", "R2-", "T", "U-", "V-"
            ],
        );
    }

    /// A key no move names stays where it was, after the answer.
    #[test]
    fn a_key_no_move_names_stays_where_it_was() {
        let other = json!({"ok": false, "reason": "r", "next_action": "n", "elsewhere": 1});
        assert_eq!(
            line_for(&["wait", "pr"], other),
            json!({"ok": false, "error": {"code": "r", "message": "n"}, "elsewhere": 1}),
        );
        let connect = json!({"ok": true, "machine": "build"});
        assert_eq!(line_for(&["connect"], connect.clone()), connect);
    }

    /// V+ and V-: already the one shape, printed as they are but for the
    /// renamed words.
    #[test]
    fn a_line_in_the_one_shape_keeps_it() {
        let success = json!({"ok": true, "value": {"result": 1, "reason": "kept"}});
        assert_eq!(line_for(&["agent", "read"], success.clone()), success);
        let refusal = json!({"ok": false, "error": {"code": "pane_unknown", "message": "m",
                             "sent": {"bytes": 3}}});
        assert_eq!(line_for(&["pane", "send"], refusal.clone()), refusal);
    }

    /// A line in the one shape that names `error` before `ok`, as a serde
    /// struct of 1.2.13 printed `agent list`'s refusal (row V-), prints
    /// `ok` first; the map compares equal in any order, so the keys are
    /// read in order.
    #[test]
    fn a_line_in_the_one_shape_prints_ok_first() {
        let reversed: Value =
            serde_json::from_str(r#"{"error":{"code":"c","message":"m"},"ok":false}"#).unwrap();
        let printed = line_for(&["agent", "list"], reversed);
        let keys: Vec<&String> = printed.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["ok", "error"]);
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
