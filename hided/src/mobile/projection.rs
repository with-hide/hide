//! What a phone sees of the agents (PRD D-03, D-08, D-17): every agent this
//! Mac lists and every connected SSH device's, grouped the way the desktop
//! sidebar groups them, each row keyed by device id and pane id. It is built
//! from the core's snapshot `rest` section and carries no files, no paths and
//! nothing else of the snapshot.

use hide_core::agent_state::phone::agent_rows;
pub use hide_core::agent_state::phone::{
    AgentKey, PhoneAgent, PhoneAutomations, PhoneBotTurns, PhoneBots, PhoneMissions, PhoneNotices,
    PhonePrs, PhoneUsage, Projection, conversation_name, conversation_stand, project,
};
use serde_json::Value;

/// Materialize only the phone/start projection's changed inputs. Immutable
/// typed sections arrive directly from the owner; transport bytes and the
/// unrelated editor, layouts and terminal state never enter this follower.
pub fn update_inputs(
    kept: &mut Value,
    rest: &hide_core::RestSections,
    have: u64,
) -> Result<bool, serde_json::Error> {
    if have == 0 || !kept.is_object() {
        *kept = serde_json::json!({"navigator": {}, "status": {}, "ui_state": {}, "missions": {}, "pr_work": {}});
    }
    let mut changed = false;
    macro_rules! field {
        ($group:literal, $key:literal, $stamp:expr) => {
            if $stamp.revision > have {
                kept[$group][$key] = serde_json::to_value($stamp.value.as_ref())?;
                changed = true;
            }
        };
    }
    if rest.navigator.agents.revision > have {
        kept["navigator"]["agents"] = agent_rows(&rest.navigator.agents.value)?;
        changed = true;
    }
    field!("navigator", "workspaces", rest.navigator.workspaces);
    field!("navigator", "devices", rest.navigator.devices);
    field!(
        "navigator",
        "sleeping_sessions",
        rest.navigator.sleeping_sessions
    );
    // The machines this one opens, for the hint that one of them can be added
    // to the phone (PRD device-connect-iroh B56): only the ids and names it
    // reads (`super::other_machines`), so a count another machine tells moves
    // nothing here.
    if rest.navigator.peers.revision > have {
        let peers = rest
            .navigator
            .peers
            .value
            .iter()
            .map(|peer| serde_json::json!({"key": peer.key, "device_id": peer.device_id, "name": peer.name}))
            .collect();
        changed |= replace(&mut kept["navigator"]["peers"], Value::Array(peers));
    }
    if rest.navigator.peer_work.revision > have {
        let work = rest
            .navigator
            .peer_work
            .value
            .iter()
            .map(|work| serde_json::json!({"key": work.key, "device_id": work.device_id}))
            .collect();
        changed |= replace(&mut kept["navigator"]["peer_work"], Value::Array(work));
    }
    // Every list of the scope the phone's notices read, kept here in one
    // place (`push::OwnAsks::read`): what the core counts as the operator's
    // turn. Only these, so a count elsewhere in the scope moves no phone
    // input.
    if rest.navigator.agent_scope.revision > have {
        let scope = &rest.navigator.agent_scope.value;
        let lists = serde_json::json!({
            "automation_asks": scope.automation_asks,
            "automation_looks": scope.automation_looks,
            "mission_asks": scope.mission_asks,
            // The notifier's alone: no phone frame names them (PRD
            // external-connections B21).
            "connection_requests": scope.connection_requests,
        });
        changed |= replace(&mut kept["navigator"]["agent_scope"], lists);
    }
    // The one notice list, whose 내 차례 each machine's number counts
    // (`Projection::devices`).
    field!("navigator", "notices", rest.navigator.notices);
    field!("status", "remote", rest.status.remote);
    field!("status", "background_ai", rest.status.background_ai);
    field!("status", "last_error", rest.status.last_error);
    // The copies of built-in agents name the phone's rows (`Projection::agent_copies`).
    field!("status", "agent_definitions", rest.status.agent_definitions);
    if rest.missions.revision > have {
        kept["missions"] = serde_json::to_value(rest.missions.value.as_ref())?;
        changed = true;
    }
    if rest.pr_work.revision > have {
        // Only what the phone's pull requests read: the cards and the one feedback.
        kept["pr_work"] = serde_json::json!({
            "cards": serde_json::to_value(&rest.pr_work.value.cards)?,
            "feedback": serde_json::to_value(&rest.pr_work.value.feedback)?,
        });
        changed = true;
    }
    if rest.task_operation.revision > have {
        kept["task_operation"] = serde_json::to_value(rest.task_operation.value.as_ref())?;
        changed = true;
    }
    if rest.ui_state.revision > have {
        kept["ui_state"]["agent_start"] = serde_json::to_value(&rest.ui_state.agent_start)?;
        kept["ui_state"]["interface_language"] =
            serde_json::to_value(&rest.ui_state.interface_language)?;
        kept["ui_state"]["color_theme"] = serde_json::to_value(rest.ui_state.color_theme)?;
        changed = true;
    }
    Ok(changed)
}

/// Puts `next` in `slot` and says whether that changed it.
fn replace(slot: &mut Value, next: Value) -> bool {
    if *slot == next {
        return false;
    }
    *slot = next;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_core::agent_state::phone::{Group, GroupRow, Line};
    use serde_json::json;

    /// The agent at `at` among a group's top rows, shown then folded,
    /// which is never a sleeping row.
    fn top(group: &Group, at: usize) -> &PhoneAgent {
        match group.rows.iter().chain(&group.more).nth(at).unwrap() {
            GroupRow::Agent(agent) => agent,
            GroupRow::Sleeping(_) => panic!("row {at} sleeps"),
        }
    }

    #[test]
    fn typed_projection_retains_omissions_and_reset_removes_old_phone_state() {
        let options: hide_core::CoreOptions = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let mut snapshot = hide_core::Snapshot::initial(&options);
        let first = hide_core::RestSections::capture(&snapshot, None, 1);
        let mut fast = Value::Null;
        let mut slow = json!({"navigator": {"agents": [agent("old", "working", json!({}))]}});
        assert!(update_inputs(&mut fast, &first, 0).unwrap());
        assert!(update_inputs(&mut slow, &first, 0).unwrap());
        assert_eq!(fast, slow);
        assert_eq!(
            project(&fast, "local"),
            project(&serde_json::to_value(&first).unwrap(), "local")
        );
        snapshot.zoomed = Some("fixture:p1".to_owned());
        let selected = hide_core::RestSections::capture(&snapshot, Some(&first), 2);
        let retained = fast.clone();
        assert!(!update_inputs(&mut fast, &selected, 1).unwrap());
        assert_eq!(fast, retained);
        assert!(update_inputs(&mut slow, &selected, 0).unwrap());
        assert_eq!(
            fast, slow,
            "a reader reset independently reconstructs the same phone inputs"
        );
        fast["status"]["remote"] = json!([{"target_id":"retired", "session":{"agents":[]}}]);
        assert!(update_inputs(&mut fast, &selected, 0).unwrap());
        assert_eq!(fast["status"]["remote"], json!([]));
    }

    fn agent(pane: &str, group: &str, extra: Value) -> Value {
        let mut value = json!({
            "pane_id": pane, "group": group, "mark": "going", "identity_label": format!("task {pane}"),
            "agent_kind": "claude", "changed_at_unix_ms": 1_790_000_000_000_u64, "status_code": "idle", "demand": "none",
        });
        for (key, field) in extra.as_object().unwrap() {
            value[key] = field.clone();
        }
        value
    }

    fn line(text: &str, mode: &str, tone: &str) -> Value {
        json!({"text": text, "mode": mode, "tone": {"kind": tone, "read": false}})
    }

    /// A task card as the core publishes it: its root, its state and the
    /// group the state stands in, and its members.
    fn card(root: &str, state: &str, group: &str, members: &[&str]) -> Value {
        json!({"root": root, "state": state, "group": group, "members": members, "checkouts": [], "recency": ""})
    }

    fn rest() -> Value {
        json!({
            "navigator": {
                "agents": [
                    agent("w1:p1", "working", json!({"activity": "working", "lineage_child_pane_ids": ["w1:p3"]})),
                    agent("w1:p2", "needs_you", json!({"demand": "approval", "mark": "turn", "state": {"line": line("Bash(cargo test) 실행을 허용할까요?", "request", "warning")}})),
                    agent("w1:p3", "working", json!({"lineage_parent_pane_id": "w1:p1", "delegated": true, "demand": "question"})),
                    agent("w1:p4", "seen", json!({"mark": "quiet", "state": {"line": line("quiet sentence", "quiet", "subtle")}})),
                ],
                "workspaces": [
                    {"label": "hide", "is_git": true, "checkouts": [
                        {"label": "main", "branch": "prd/mobile-companion", "tabs": [{"panes": [{"id": "w1:p1"}, {"id": "w1:p2"}]}]},
                    ]},
                    {"label": "notes", "is_git": false, "checkouts": [
                        {"label": "notes", "branch": null, "tabs": [{"panes": [{"id": "w1:p4"}]}]},
                    ]},
                ],
                // Each machine's tasks as the core's scope publishes them (`tasks::Card`).
                "devices": [
                    {"id": "local", "label": null, "agent_scope": {"tasks": {"cards": [
                        card("w1:p2", "needs_you", "needs_you", &["w1:p2"]),
                        card("w1:p1", "working", "working", &["w1:p1", "w1:p3"]),
                        card("w1:p4", "resting", "resting", &["w1:p4"]),
                    ]}}},
                    {"id": "mini", "label": "mini", "agent_scope": {"tasks": {"cards": [
                        card("remote:mini:pane:w2:p1", "done", "done", &["remote:mini:pane:w2:p1"]),
                    ]}}},
                ],
            },
            "status": {"remote": [
                {"target_id": "mini", "state": "connected", "session": {
                    "agents": [agent("remote:mini:pane:w2:p1", "done", json!({"activity": "stopped", "mark": "done", "unread": true, "state": {"line": line("PR #186", "news", "news")}}))],
                    "workspaces": [{"label": "contong", "is_git": true, "checkouts": [{"label": "main", "branch": "main", "tabs": [{"panes": [{"id": "remote:mini:pane:w2:p1"}]}]}]}],
                }},
                {"target_id": "gone", "state": "unreachable", "session": {"agents": [agent("remote:gone:pane:w1:p1", "needs_you", json!({}))]}},
            ]},
        })
    }

    #[test]
    fn sleeping_conversations_have_no_pane_or_native_reference_on_the_phone() {
        let input = json!({"navigator": {"agents": [], "sleeping_sessions": [{
            "sleep_id": "sleep-a-1", "node_id": "local", "kind": "pi",
            "identity_label": "Review parser", "group": "seen", "phase": "sleeping",
            "since_unix_ms": 12, "wake_available": true, "checking": false, "reason": null,
            "checkout_path": "/private/never-send", "native_session_id": "native-secret",
            "old_pane_id": "retired-pane", "label_owner": "private-proof",
        }, {
            "sleep_id": "sleep-a-2", "node_id": "another-device", "kind": "pi",
            "identity_label": "Other device", "group": "seen", "phase": "sleeping",
            "since_unix_ms": 12, "wake_available": true, "checking": false, "reason": null,
        }]}});
        let projection = project(&input, "local");
        assert_eq!(projection.groups.len(), 1);
        assert_eq!(projection.groups[0].group, "seen", "it rests in 쉬는 중");
        assert_eq!(projection.groups[0].count, 1);
        assert_eq!(projection.agents().count(), 0);
        let GroupRow::Sleeping(session) = &projection.groups[0].more[0] else {
            panic!("the group's one row is the sleeping conversation");
        };
        assert_eq!(session.title, "Review parser");
        let sent = serde_json::to_string(&projection).unwrap();
        for private in [
            "path",
            "native",
            "retired-pane",
            "private-proof",
            "pane_id",
            "another-device",
        ] {
            assert!(
                !sent.contains(private),
                "private field reached phone: {private}"
            );
        }
    }

    #[test]
    fn groups_come_in_the_sidebar_order_with_devices_included() {
        let projection = project(&rest(), "local");
        let order: Vec<_> = projection
            .groups
            .iter()
            .map(|group| (group.group.as_str(), group.count))
            .collect();
        assert_eq!(
            order,
            [("needs_you", 1), ("done", 1), ("working", 1), ("seen", 1)],
            "a delegated child hangs under its parent and is no row of a group"
        );
        let parent = top(&projection.groups[2], 0);
        assert_eq!(parent.pane_id, "w1:p1");
        assert_eq!(parent.children.len(), 1);
        assert_eq!(parent.children[0].pane_id, "w1:p3");
        let done = top(&projection.groups[1], 0);
        assert_eq!(done.device_id, "mini");
        assert_eq!(done.device_label.as_deref(), Some("mini"));
        assert_eq!(done.place.as_deref(), Some("contong · main"));
        assert_eq!(done.mark, "done");
        assert_eq!(
            done.line,
            Some(Line {
                text: "PR #186".into(),
                mode: "news".into(),
                tone: "news",
                pull_request: None,
                pull_reference: None,
                subject: None,
            })
        );
        assert_eq!(done.key().engine_pane_id(), "w2:p1");
        // The unreachable device lists nothing.
        assert!(projection.agents().all(|agent| agent.device_id != "gone"));
    }

    /// The phone draws the desktop's mark and line as the core decided them:
    /// a waiting root's cause line, a read question's dimmed request, a
    /// delegated child's quiet mark beside its request, work left kept.
    #[test]
    fn phone_rows_take_the_core_mark_and_line() {
        let input = json!({"navigator": {"agents": [
            agent("root", "working", json!({"wait": "children", "mark": "waiting", "lineage_child_pane_ids": ["child"],
                "descendant_counts": {"working": 2}, "wait_count": 2, "subagents": 3, "wait_subagents": 3,
                "state": {"line": line("", "waiting", "subtle")}})),
            agent("read-question", "seen", json!({"demand": "question", "mark": "turn",
                "state": {"line": line("  answer me  ", "request", "warning")}})),
            agent("child", "seen", json!({"lineage_parent_pane_id": "root", "delegated": true,
                "demand": "error", "mark": "quiet",
                "state": {"line": line("failed", "request", "warning")}})),
            agent("stopped", "done", json!({"mark": "unread", "unread": true,
                "state": {"line": line("deploy left", "news", "news")}})),
            agent("kept", "seen", json!({"mark": "quiet",
                "state": {"line": line("tests left", "kept", "subtle")}})),
            agent("unknown", "seen", json!({"mark": "unknown",
                "state": {"line": line("quiet", "quiet", "subtle")}})),
        ], "devices": [{"id": "local", "agent_scope": {"tasks": {"cards": [
            card("stopped", "done", "done", &["stopped"]),
            card("root", "waiting", "working", &["root", "child"]),
            {"root": "read-question", "state": "resting", "group": "resting", "members": ["read-question"], "checkouts": [], "recency": "3"},
            {"root": "kept", "state": "resting", "group": "resting", "members": ["kept"], "checkouts": [], "recency": "2"},
            {"root": "unknown", "state": "resting", "group": "resting", "members": ["unknown"], "checkouts": [], "recency": "1"},
        ]}}}]}});
        let projection = project(&input, "local");
        let rows: Vec<_> = projection
            .agents()
            .map(|row| {
                (
                    row.pane_id.as_str(),
                    row.root_pane_id.as_str(),
                    row.mark.as_str(),
                    row.line
                        .as_ref()
                        .map(|line| (line.text.as_str(), line.mode.as_str(), line.tone)),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "stopped",
                    "stopped",
                    "unread",
                    Some(("deploy left", "news", "news"))
                ),
                ("root", "root", "waiting", Some(("", "waiting", "subtle"))),
                (
                    "child",
                    "root",
                    "quiet",
                    Some(("failed", "request", "warning"))
                ),
                (
                    "read-question",
                    "read-question",
                    "turn",
                    Some(("answer me", "request", "warning"))
                ),
                (
                    "kept",
                    "kept",
                    "quiet",
                    Some(("tests left", "kept", "subtle"))
                ),
                ("unknown", "unknown", "unknown", None),
            ]
        );
        let root = projection
            .agents()
            .find(|row| row.pane_id == "root")
            .unwrap();
        assert_eq!(
            (root.wait.as_deref(), root.descendants_working),
            (Some("children"), 2)
        );
        // The counts its line says reach the phone (operator decision 2026-11-14).
        assert_eq!((root.wait_count, root.wait_subagents), (2, 3));
    }

    /// The request view's words (the operator's request, its summary and
    /// the earlier turns', the agent's reply, the turn card's answer, letters
    /// and questions) stay on the desktop: the
    /// phone's rows carry none of them (PRD overview-request-view Risks,
    /// pane-last-request D-13).
    #[test]
    fn the_request_views_text_never_reaches_a_phone_row() {
        let mut rest = rest();
        rest["navigator"]["agents"][0]["request"] = json!({
            "verb": "working", "verb_since_unix_ms": 1,
            "request": {"text": "secret request words", "cut": false, "images": 0, "at_unix_ms": 1, "sender": {"kind": "operator"}},
            "request_summary": "secret summary",
            "recent_turns": [{"request": "secret earlier summary", "sender": {"kind": "operator"}, "end": "done", "line": "secret earlier line", "at_unix_ms": 0}],
            "reply": {"text": "secret reply words", "cut": false, "at_unix_ms": 2},
            "later_by": null, "pull_requests": [],
            "answer": {"offset": 1, "end": "done", "line": "secret answer line", "head": "secret answer head", "whole": true, "at_unix_ms": 2},
            "letters": {"total": 1, "progress": 0, "recent": [{"direction": "received", "peer": {"kind": "named", "name": "secret peer"}, "mark": "block", "line": "secret letter line", "at_unix_ms": 3}]},
            "asked": [{"line": "secret question", "at_unix_ms": 4, "current": false}],
        });
        let projection = project(&rest, "local");
        let sent = serde_json::to_string(&projection.groups).unwrap();
        assert!(!sent.contains("secret"), "{sent}");
    }

    #[test]
    fn rows_carry_place_line_and_lineage_root() {
        let projection = project(&rest(), "local");
        let asking = top(&projection.groups[0], 0);
        assert_eq!(asking.place.as_deref(), Some("hide · prd/mobile-companion"));
        // The list's row names the project alone; the detail names the branch too.
        assert_eq!(asking.project.as_deref(), Some("hide"));
        assert_eq!(asking.mark, "turn");
        assert_eq!(asking.line.as_ref().unwrap().tone, "warning");
        assert_eq!(asking.key().engine_pane_id(), "w1:p2");
        let child = projection
            .agents()
            .find(|agent| agent.pane_id == "w1:p3")
            .unwrap();
        assert_eq!(child.root_pane_id, "w1:p1");
        let seen = top(&projection.groups[3], 0);
        assert_eq!(seen.place.as_deref(), Some("notes"));
        assert_eq!(seen.project.as_deref(), Some("notes"));
        assert_eq!(seen.line, None, "a quiet sentence is not drawn");
        assert!(
            serde_json::to_string(&projection)
                .unwrap()
                .find("path")
                .is_none()
        );
    }

    #[test]
    fn the_interface_language_is_read_as_stored_and_a_change_makes_the_projection_differ() {
        let mut rest = rest();
        assert_eq!(project(&rest, "local").interface_language, None, "absent");
        rest["ui_state"] = json!({"interface_language": null});
        let unset = project(&rest, "local");
        assert_eq!(unset.interface_language, None, "null");
        rest["ui_state"] = json!({"interface_language": 7});
        assert_eq!(
            project(&rest, "local").interface_language,
            None,
            "not a string"
        );
        rest["ui_state"] = json!({"interface_language": "ko"});
        let korean = project(&rest, "local");
        assert_eq!(korean.interface_language.as_deref(), Some("ko"));
        assert_ne!(korean, unset, "the watch channel must republish");
        rest["ui_state"] = json!({"interface_language": "zh-CN"});
        assert_eq!(
            project(&rest, "local").interface_language.as_deref(),
            Some("zh-CN"),
            "the string is not validated here"
        );
    }

    /// PRD device-connect-iroh B56, through the follower's own input
    /// boundary: the machines this one opens that tell it work reach
    /// `other_machines` from the typed snapshot on the first read, a new one
    /// joins on a later read, a count another machine tells moves nothing,
    /// and a machine whose work is gone leaves.
    #[test]
    fn the_machines_this_one_opens_reach_the_follower_and_leave_it() {
        let options: hide_core::CoreOptions = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let peer = |key: &str, device: &str, name: &str| {
            serde_json::from_value(json!({
                "key": key, "device_id": device, "name": name, "opens": "active",
                "opened_by": null, "connected": true, "path": null, "reason": null, "update": null,
            }))
            .unwrap()
        };
        let work = |key: &str, device: &str, needs_you: u32| {
            serde_json::from_value(
                json!({"key": key, "device_id": device, "needs_you": needs_you, "done": 0}),
            )
            .unwrap()
        };
        let mini = "a".repeat(64);
        let pc = "b".repeat(64);
        let mut snapshot = hide_core::Snapshot::initial(&options);
        snapshot.navigator.peers =
            vec![peer(&mini, "mini", "맥미니"), peer(&pc, "pc", "Windows PC")];
        snapshot.navigator.peer_work = vec![work(&mini, "mini", 1)];
        let first = hide_core::RestSections::capture(&snapshot, None, 1);
        let mut kept = Value::Null;
        assert!(update_inputs(&mut kept, &first, 0).unwrap());
        let named = |kept: &Value| -> Vec<String> {
            super::super::other_machines(kept)
                .into_iter()
                .map(|machine| format!("{}={}", machine.machine, machine.name))
                .collect()
        };
        assert_eq!(named(&kept), ["mini=맥미니"]);

        snapshot.navigator.peer_work = vec![work(&mini, "mini", 1), work(&pc, "pc", 0)];
        let joined = hide_core::RestSections::capture(&snapshot, Some(&first), 2);
        assert!(update_inputs(&mut kept, &joined, 1).unwrap());
        assert_eq!(named(&kept), ["pc=Windows PC", "mini=맥미니"]);

        snapshot.navigator.peer_work = vec![work(&mini, "mini", 3), work(&pc, "pc", 2)];
        let counted = hide_core::RestSections::capture(&snapshot, Some(&joined), 3);
        assert!(
            !update_inputs(&mut kept, &counted, 2).unwrap(),
            "a count moves no phone input"
        );

        snapshot.navigator.peer_work = vec![work(&pc, "pc", 2)];
        let left = hide_core::RestSections::capture(&snapshot, Some(&counted), 4);
        assert!(update_inputs(&mut kept, &left, 3).unwrap());
        assert_eq!(named(&kept), ["pc=Windows PC"]);
    }

    #[test]
    fn the_color_theme_reaches_the_phone_and_a_change_makes_the_projection_differ() {
        let options: hide_core::CoreOptions = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let mut snapshot = hide_core::Snapshot::initial(&options);
        let first = hide_core::RestSections::capture(&snapshot, None, 1);
        let mut kept = Value::Null;
        assert!(update_inputs(&mut kept, &first, 0).unwrap());
        let hide = project(&kept, "local");
        assert_eq!(hide.color_theme.as_deref(), Some("hide"), "the default");
        snapshot.ui_state.color_theme = serde_json::from_value(json!("neutral")).unwrap();
        let neutral = hide_core::RestSections::capture(&snapshot, Some(&first), 2);
        assert!(update_inputs(&mut kept, &neutral, 1).unwrap());
        let projected = project(&kept, "local");
        assert_eq!(projected.color_theme.as_deref(), Some("neutral"));
        assert_ne!(projected, hide, "the watch channel must republish");
    }

    /// A copy (`based_on`) reaches the phone with its name and its base, so
    /// the phone draws its base's mark under its own name (ADR 0018).
    #[test]
    fn the_copies_of_built_in_agents_reach_the_phone_with_their_base() {
        let options: hide_core::CoreOptions = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let mut snapshot = hide_core::Snapshot::initial(&options);
        let first = hide_core::RestSections::capture(&snapshot, None, 1);
        let mut kept = Value::Null;
        assert!(update_inputs(&mut kept, &first, 0).unwrap());
        let none = project(&kept, "local");
        assert!(none.agent_copies.is_empty(), "before a read");
        let mut read = snapshot.status.agent_definitions.take().unwrap_or_default();
        read.copies = vec![hide_core::CopiedDefinitionSnapshot {
            id: "gjc".to_owned(),
            name: "GJC".to_owned(),
            based_on: "codex".to_owned(),
            start: hide_agent_adapter::definition::CopyStart::NoFolder,
        }];
        snapshot.status.agent_definitions = Some(read);
        let read = hide_core::RestSections::capture(&snapshot, Some(&first), 2);
        assert!(update_inputs(&mut kept, &read, 1).unwrap());
        let projected = project(&kept, "local");
        let copies: Vec<_> = projected
            .agent_copies
            .iter()
            .map(|copy| (copy.id.as_str(), copy.name.as_str(), copy.based_on.as_str()))
            .collect();
        assert_eq!(copies, [("gjc", "GJC", "codex")]);
        assert_ne!(projected, none, "the watch channel must republish");
    }
}
