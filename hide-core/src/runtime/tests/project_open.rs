//! `hide <path>` through the core: a folder a registered checkout holds comes
//! forward with nothing registered, any other folder goes through the same
//! `create_workspace` the Add a project dialog sends, and the request reads
//! its own receipt of how that ended.

use super::*;
use crate::project_open::{ProjectOpenReceipt, Unheld};

fn registered(runtime: &mut Runtime, path: &str, label: &str) -> WorkspaceRegistration {
    let registration = workspace::registration(path, label, crate::node::TEST_NODE).unwrap();
    runtime
        .snapshot
        .ui_state
        .workspace_registrations
        .push(registration.clone());
    registration
}

/// The workspace, checkout and path of the checkout listed for `path`,
/// which the catalog spells as the system does (`/private/tmp` on macOS).
fn checkout_at(runtime: &Runtime, path: &str) -> (String, String, String) {
    runtime
        .snapshot
        .navigator
        .workspaces
        .iter()
        .flat_map(|workspace| {
            workspace
                .checkouts
                .iter()
                .map(move |checkout| (workspace, checkout))
        })
        .find(|(_, checkout)| checkout.path.ends_with(path))
        .map(|(workspace, checkout)| {
            (
                workspace.id.clone(),
                checkout.id.clone(),
                checkout.path.clone(),
            )
        })
        .expect("the checkout is listed")
}

#[test]
fn a_folder_a_registered_checkout_holds_comes_forward_and_registers_nothing() {
    let mut runtime = live_runtime();
    registered(&mut runtime, "/tmp/hide-context-alpha", "Alpha");
    registered(&mut runtime, "/tmp/hide-context-zeta", "Zeta");
    runtime.ingest_session(Ok(context_payload()));
    let (zeta_workspace, zeta, _) = checkout_at(&runtime, "/tmp/hide-context-zeta");
    runtime.focus_checkout(&zeta_workspace, &zeta);
    let (_, alpha, alpha_path) = checkout_at(&runtime, "/tmp/hide-context-alpha");

    let node = runtime.node.as_str().to_owned();
    assert!(
        runtime
            .project_open(
                &node,
                &format!("{alpha_path}/src"),
                "1-open",
                Unheld::Refuse,
                None,
            )
            .unwrap()
    );

    assert_eq!(
        runtime.project_open_receipt("1-open"),
        Some(ProjectOpenReceipt::Opened {
            label: "Alpha".to_owned(),
            path: alpha_path,
            checkout_id: Some(alpha.clone()),
            added: false,
            temporary: false,
        })
    );
    assert_eq!(
        runtime.snapshot.navigator.focused_checkout_id.as_deref(),
        Some(alpha.as_str())
    );
    assert_eq!(runtime.snapshot.ui_state.workspace_registrations.len(), 2);
    assert!(runtime.workspace_creations_in_flight.is_empty());
}

#[test]
fn another_folder_is_added_by_create_workspace_and_its_receipt_follows_the_creation() {
    let mut runtime = live_runtime();
    let node = runtime.node.as_str().to_owned();
    let path = "/tmp/hide-open-new";

    assert!(
        runtime
            .project_open(&node, path, "1-new", Unheld::Register, None)
            .unwrap()
    );
    assert_eq!(
        runtime.project_open_receipt("1-new"),
        Some(ProjectOpenReceipt::Pending)
    );
    assert!(
        runtime.workspace_creations_in_flight.contains(path),
        "the dialog's own creation runs"
    );
    // The same request asked again joins it rather than adding twice.
    assert!(
        !runtime
            .project_open(&node, path, "1-new", Unheld::Register, None)
            .unwrap()
    );

    let registration = workspace::registration(path, "hide-open-new", &node).unwrap();
    assert!(runtime.ingest_workspace_creation(
        path,
        Ok(crate::checkout_owner::open::WorkspaceCreationOutcome {
            registration: registration.clone(),
            base_registrations: Vec::new(),
            registrations: vec![registration],
            workspaces: Vec::new(),
            session: context_payload(),
            created_pane_id: None,
            git_init_error: None,
            paths: Default::default(),
        }),
        3,
    ));
    assert!(matches!(
        runtime.project_open_receipt("1-new"),
        Some(ProjectOpenReceipt::Opened { added: true, .. })
    ));
}

#[test]
fn a_registration_that_fails_is_the_receipt_s_refusal() {
    let mut runtime = live_runtime();
    let node = runtime.node.as_str().to_owned();
    let path = "/tmp/hide-open-missing";
    runtime
        .project_open(&node, path, "1-missing", Unheld::Register, None)
        .unwrap();

    runtime.ingest_workspace_creation(
        path,
        Err(
            crate::checkout_owner::open::WorkspaceCreationFailure::failed(
                "Workspace path does not exist",
            ),
        ),
        2,
    );
    assert_eq!(
        runtime.project_open_receipt("1-missing"),
        Some(ProjectOpenReceipt::Refused {
            reason: "workspace_create_failed".to_owned()
        })
    );

    // With no engine to open the project's first tab in, the add is refused at once.
    let mut offline = super::runtime();
    let node = offline.node.as_str().to_owned();
    offline
        .project_open(&node, path, "2-offline", Unheld::Register, None)
        .unwrap();
    assert_eq!(
        offline.project_open_receipt("2-offline"),
        Some(ProjectOpenReceipt::Refused {
            reason: "workspace_control_unavailable".to_owned()
        })
    );
}

#[test]
fn every_receipt_still_waiting_refuses_one_more_request() {
    let mut runtime = live_runtime();
    let node = runtime.node.as_str().to_owned();
    for index in 0..32 {
        runtime
            .project_open(
                &node,
                &format!("/tmp/hide-open-{index}"),
                &format!("{index}-wait"),
                Unheld::Register,
                None,
            )
            .unwrap();
    }
    assert_eq!(
        runtime.project_open(
            &node,
            "/tmp/hide-open-more",
            "99-more",
            Unheld::Register,
            None
        ),
        Err("project_open_busy".to_owned())
    );
}

/// A path the daemon admitted only as one inside a registered checkout is
/// never registered by the core: when no registered checkout holds it by
/// the time the core reads it (its registration was removed in between, or
/// the checkout was the engine's alone), the open is refused, so a folder outside
/// home is never added without the question Add a project asks.
#[test]
fn a_folder_admitted_as_a_checkout_s_is_refused_rather_than_registered_when_none_holds_it() {
    let mut runtime = live_runtime();
    let node = runtime.node.as_str().to_owned();
    let path = "/Volumes/Work/project";

    assert!(
        runtime
            .project_open(&node, path, "1-held", Unheld::Refuse, None)
            .unwrap()
    );

    assert_eq!(
        runtime.project_open_receipt("1-held"),
        Some(ProjectOpenReceipt::Refused {
            reason: "needs_confirmation".to_owned()
        })
    );
    assert!(runtime.workspace_creations_in_flight.is_empty());
    assert!(runtime.snapshot.ui_state.workspace_registrations.is_empty());
}

/// A live (or ended) registration of an agent in `pane` on this machine,
/// working in `project`.
fn agent_record(
    id: &str,
    node: &str,
    pane: &str,
    project: Option<&str>,
    ended: bool,
) -> crate::coordination::AgentRecord {
    crate::coordination::AgentRecord {
        id: id.into(),
        name: Some(id.into()),
        machine: node.into(),
        host_scope: "scope".into(),
        native_machine: "fixture-machine".into(),
        session: format!("{id}-session"),
        instance: pane.into(),
        pane: pane.into(),
        parent: None,
        origin: None,
        project: project.map(Into::into),
        actor: crate::delivery::Actor {
            pane_id: pane.into(),
            name: id.into(),
            kind: "codex".into(),
            device_id: node.into(),
            session: None,
        },
        ended,
        ended_explicitly: false,
        terminal_id: None,
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    }
}

fn with_agents(runtime: &mut Runtime, agents: Vec<crate::coordination::AgentRecord>) {
    let ledger = crate::delivery::ledger::Ledger {
        agents,
        ..Default::default()
    };
    runtime.delivery_ledger = Ok(std::sync::Arc::new(ledger));
}

fn temporary_registration(
    runtime: &mut Runtime,
    path: &str,
    opener: Option<&str>,
) -> WorkspaceRegistration {
    let node = runtime.node.as_str().to_owned();
    let registration = WorkspaceRegistration {
        temporary: Some(crate::model::TemporaryProject {
            opener: opener.map(Into::into),
        }),
        ..workspace::registration(path, "", &node).unwrap()
    };
    runtime
        .snapshot
        .ui_state
        .workspace_registrations
        .push(registration.clone());
    registration
}

fn registration_of(runtime: &Runtime, id: &str) -> Option<WorkspaceRegistration> {
    runtime
        .snapshot
        .ui_state
        .workspace_registrations
        .iter()
        .find(|registration| registration.id == id)
        .cloned()
}

#[test]
fn an_agent_s_open_adds_a_temporary_project_and_leaves_the_operator_s_screen_where_it_was() {
    let mut runtime = live_runtime();
    registered(&mut runtime, "/tmp/hide-context-alpha", "Alpha");
    registered(&mut runtime, "/tmp/hide-context-zeta", "Zeta");
    runtime.ingest_session(Ok(context_payload()));
    let (zeta_workspace, zeta, _) = checkout_at(&runtime, "/tmp/hide-context-zeta");
    runtime.focus_checkout(&zeta_workspace, &zeta);
    let node = runtime.node.as_str().to_owned();
    with_agents(
        &mut runtime,
        vec![agent_record("agent-1", &node, "w1:p1", None, false)],
    );
    let path = "/tmp/hide-temp-measure";

    assert!(
        runtime
            .project_open(&node, path, "1-agent", Unheld::Register, Some("w1:p1"))
            .unwrap()
    );
    assert!(runtime.workspace_creations_in_flight.contains(path));
    let registration = WorkspaceRegistration {
        temporary: Some(crate::model::TemporaryProject {
            opener: Some("agent-1".into()),
        }),
        ..workspace::registration(path, "hide-temp-measure", &node).unwrap()
    };
    assert!(runtime.ingest_workspace_creation(
        path,
        Ok(crate::checkout_owner::open::WorkspaceCreationOutcome {
            registration: registration.clone(),
            base_registrations: Vec::new(),
            registrations: vec![registration.clone()],
            workspaces: Vec::new(),
            session: context_payload(),
            created_pane_id: None,
            git_init_error: None,
            paths: Default::default(),
        }),
        3,
    ));

    assert!(matches!(
        runtime.project_open_receipt("1-agent"),
        Some(ProjectOpenReceipt::Opened {
            added: true,
            temporary: true,
            ..
        })
    ));
    assert_eq!(
        runtime.snapshot.navigator.focused_checkout_id.as_deref(),
        Some(zeta.as_str()),
        "the operator's checkout stays in front"
    );
    assert!(
        registration_of(&runtime, &registration.id)
            .is_some_and(|kept| kept.temporary == registration.temporary),
        "the project is listed as temporary"
    );
}

#[test]
fn the_operator_s_own_open_of_a_temporary_project_takes_it_and_brings_it_forward() {
    let mut runtime = live_runtime();
    let node = runtime.node.as_str().to_owned();
    with_agents(
        &mut runtime,
        vec![agent_record("agent-1", &node, "w2:p1", None, false)],
    );
    let alpha = temporary_registration(&mut runtime, "/tmp/hide-context-alpha", Some("agent-1"));
    registered(&mut runtime, "/tmp/hide-context-zeta", "Zeta");
    runtime.ingest_session(Ok(context_payload()));
    let (zeta_workspace, zeta, _) = checkout_at(&runtime, "/tmp/hide-context-zeta");
    runtime.focus_checkout(&zeta_workspace, &zeta);
    let (_, alpha_checkout, alpha_path) = checkout_at(&runtime, "/tmp/hide-context-alpha");

    // An agent's open of it leaves it temporary and the screen where it was.
    assert!(
        runtime
            .project_open(
                &node,
                &alpha_path,
                "1-agent",
                Unheld::Register,
                Some("w2:p1")
            )
            .is_ok()
    );
    assert!(matches!(
        runtime.project_open_receipt("1-agent"),
        Some(ProjectOpenReceipt::Opened {
            added: false,
            temporary: true,
            ..
        })
    ));
    assert_eq!(
        runtime.snapshot.navigator.focused_checkout_id.as_deref(),
        Some(zeta.as_str())
    );

    // A shell pane's open is a person's.
    runtime
        .project_open(
            &node,
            &alpha_path,
            "2-person",
            Unheld::Register,
            Some("w9:p9"),
        )
        .unwrap();
    assert!(matches!(
        runtime.project_open_receipt("2-person"),
        Some(ProjectOpenReceipt::Opened {
            added: false,
            temporary: false,
            ..
        })
    ));
    assert_eq!(
        registration_of(&runtime, &alpha.id).map(|kept| kept.temporary),
        Some(None),
        "the operator's open makes it theirs"
    );
    assert_eq!(
        runtime.snapshot.navigator.focused_checkout_id.as_deref(),
        Some(alpha_checkout.as_str())
    );
}

#[test]
fn a_temporary_project_stays_while_its_opener_lives_and_leaves_once_its_agents_end() {
    let mut runtime = live_runtime();
    runtime.guests_resumed = true;
    let node = runtime.node.as_str().to_owned();
    let path = "/tmp/hide-temp-measure";
    with_agents(
        &mut runtime,
        vec![agent_record("agent-1", &node, "w1:p1", None, false)],
    );
    let temporary = temporary_registration(&mut runtime, path, Some("agent-1"));
    runtime.ingest_session(Ok(context_payload()));
    assert!(
        registration_of(&runtime, &temporary.id).is_some(),
        "nothing has started there, and its opener lives"
    );

    // A child registered there lets go of the opener.
    with_agents(
        &mut runtime,
        vec![
            agent_record("agent-1", &node, "w1:p1", None, false),
            agent_record("agent-2", &node, "w3:p1", Some(path), false),
        ],
    );
    assert!(runtime.settle_temporary_projects());
    assert_eq!(
        registration_of(&runtime, &temporary.id).and_then(|kept| kept.temporary),
        Some(crate::model::TemporaryProject { opener: None })
    );

    // The child's end retires it, though the opener still lives.
    with_agents(
        &mut runtime,
        vec![
            agent_record("agent-1", &node, "w1:p1", None, false),
            agent_record("agent-2", &node, "w3:p1", Some(path), true),
        ],
    );
    assert!(runtime.settle_temporary_projects());
    assert!(registration_of(&runtime, &temporary.id).is_none());
    assert!(
        !runtime
            .snapshot
            .navigator
            .workspaces
            .iter()
            .any(|workspace| workspace.id == temporary.id),
        "its row leaves the list"
    );
}

#[test]
fn a_temporary_project_nothing_started_in_leaves_when_its_opener_ends() {
    let mut runtime = live_runtime();
    runtime.guests_resumed = true;
    let node = runtime.node.as_str().to_owned();
    with_agents(
        &mut runtime,
        vec![agent_record("agent-1", &node, "w1:p1", None, true)],
    );
    let temporary = temporary_registration(&mut runtime, "/tmp/hide-temp-unused", Some("agent-1"));
    runtime.ingest_session(Ok(context_payload()));

    assert!(registration_of(&runtime, &temporary.id).is_none());
}

#[test]
fn pinning_a_temporary_project_keeps_it_as_the_operator_s() {
    let mut runtime = live_runtime();
    runtime.guests_resumed = true;
    let node = runtime.node.as_str().to_owned();
    with_agents(
        &mut runtime,
        vec![agent_record("agent-1", &node, "w1:p1", None, false)],
    );
    let temporary = temporary_registration(&mut runtime, "/tmp/hide-temp-pin", Some("agent-1"));
    runtime.ingest_session(Ok(context_payload()));

    assert!(
        runtime.set_workspace_pinned(super::super::events::WorkspacePinSetPayload {
            workspace_id: temporary.id.clone(),
            pinned: true,
        })
    );
    with_agents(
        &mut runtime,
        vec![agent_record("agent-1", &node, "w1:p1", None, true)],
    );
    runtime.settle_temporary_projects();

    let kept = registration_of(&runtime, &temporary.id).expect("a pinned project stays");
    assert!(kept.pinned);
    assert_eq!(kept.temporary, None);
}

#[test]
fn a_registration_reads_a_store_from_before_temporary_projects_as_the_operator_s() {
    let older: WorkspaceRegistration = serde_json::from_str(
        r#"{"id":"workspace:1","label":"app","path":"/tmp/app","device_id":"node","pinned":false}"#,
    )
    .unwrap();
    assert_eq!(older.temporary, None);
    assert!(
        !serde_json::to_string(&older).unwrap().contains("temporary"),
        "an ordinary project writes nothing new"
    );
    let temporary = WorkspaceRegistration {
        temporary: Some(crate::model::TemporaryProject {
            opener: Some("agent-1".into()),
        }),
        ..older
    };
    let read: WorkspaceRegistration =
        serde_json::from_str(&serde_json::to_string(&temporary).unwrap()).unwrap();
    assert_eq!(read, temporary);
}

#[test]
fn adding_a_temporary_project_s_folder_takes_it_and_brings_it_forward_as_an_add_does() {
    let mut runtime = live_runtime();
    let node = runtime.node.as_str().to_owned();
    with_agents(
        &mut runtime,
        vec![agent_record("agent-1", &node, "w2:p1", None, false)],
    );
    let alpha = temporary_registration(&mut runtime, "/tmp/hide-context-alpha", Some("agent-1"));
    registered(&mut runtime, "/tmp/hide-context-zeta", "Zeta");
    runtime.ingest_session(Ok(context_payload()));
    let (zeta_workspace, zeta, _) = checkout_at(&runtime, "/tmp/hide-context-zeta");
    runtime.focus_checkout(&zeta_workspace, &zeta);
    let (_, alpha_checkout, _) = checkout_at(&runtime, "/tmp/hide-context-alpha");

    runtime.apply(super::super::events::Event::CreateWorkspace(
        super::super::events::CreateWorkspacePayload {
            device_id: None,
            path: alpha.path.clone(),
            label: "Alpha".into(),
            initialize_git: false,
            new_folder: false,
            confirmed_outside_home: None,
            request_id: None,
            temporary: None,
        },
    ));

    assert_eq!(
        registration_of(&runtime, &alpha.id).map(|kept| kept.temporary),
        Some(None)
    );
    assert!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .is_none_or(|error| error.kind != "workspace.create_registered"),
        "the add is answered as an add, not as a folder already added"
    );
    assert_eq!(
        runtime.snapshot.navigator.focused_checkout_id.as_deref(),
        Some(alpha_checkout.as_str())
    );
}

#[test]
fn a_paired_spawn_uses_the_guest_pane_until_it_closes() {
    let mut runtime = live_runtime();
    let path = "/home/me/notes";
    let restore = |runtime: &mut Runtime| {
        // An agent here opened the project first. It has since ended,
        // leaving only the guest's pane in the folder at restart.
        let node = runtime.node.as_str().to_owned();
        with_agents(
            runtime,
            vec![agent_record("agent-1", &node, "w1:p1", None, true)],
        );
        let registration = temporary_registration(runtime, path, Some("agent-1"));
        runtime.ingest_session(Ok(context_payload()));
        assert!(registration_of(runtime, &registration.id).is_some());
        registration.id
    };
    let id = restore(&mut runtime);
    let report = |guests, resumed| {
        serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "kind":"guest_panes", "payload":{"guests":guests,"resumed":resumed}
        }))
        .unwrap()
    };
    runtime.dispatch_json(&report(serde_json::json!([]), false));
    assert!(registration_of(&runtime, &id).is_some());
    runtime.dispatch_json(&report(serde_json::json!([{
        "device_id":"laptop", "key":"a1".repeat(32),
        "panes":[{"id":"guest:laptop:pane:w2:p1","pane":"w2:p1","since_unix_ms":1,"folder":path}]
    }]), true));
    runtime.ingest_session(Ok(context_payload()));
    assert!(registration_of(&runtime, &id).is_some());
    // A tap may have read the old flag before it took this newer list.
    runtime.dispatch_json(&report(serde_json::json!([]), false));
    assert!(registration_of(&runtime, &id).is_none());

    // No panes survived. The complete empty report changes no pane.
    let mut runtime = live_runtime();
    let id = restore(&mut runtime);
    runtime.dispatch_json(&report(serde_json::json!([]), true));
    assert!(registration_of(&runtime, &id).is_none());
}

#[test]
fn an_ssh_project_does_not_wait_for_this_hosts_guest_panes() {
    let mut runtime = live_runtime();
    with_agents(&mut runtime, vec![]);
    let path = "/home/me/notes";
    let device = "ssh-machine";
    let mut registration = workspace::registration(path, "", device).unwrap();
    registration.temporary = Some(Default::default());
    let id = registration.id.clone();
    runtime
        .snapshot
        .ui_state
        .workspace_registrations
        .push(registration);
    let mut row = workspace(&id, "notes", path, vec![checkout(&id, "notes", path, None)]);
    row.device_id = device.into();
    row.remote_target_id = Some(device.into());
    runtime.snapshot.navigator.workspaces.push(row);
    assert!(runtime.settle_temporary_projects());
    assert!(registration_of(&runtime, &id).is_none());
}

/// The engine's session with project `old` on tab `w-old:t1` and, once it is
/// opened, `new` on `w-new:t1`, each tab one pane, with the engine's
/// keyboard in the last one.
fn two_projects(old: &str, new: Option<&str>) -> SessionSnapshotPayload {
    let rows = [Some(("w-old", old)), new.map(|path| ("w-new", path))];
    let each = |row: &dyn Fn(&str, &str) -> serde_json::Value| {
        rows.iter()
            .flatten()
            .map(|(id, path)| row(id, path))
            .collect::<Vec<_>>()
    };
    let rect = serde_json::json!({"x": 0, "y": 0, "width": 80, "height": 24});
    crate::sidebar::owned_label_fixture(serde_json::json!({
        "agents": [],
        "focused_workspace_id": if new.is_some() { "w-new" } else { "w-old" },
        "focused_pane_id": if new.is_some() { "w-new:p1" } else { "w-old:p1" },
        "workspaces": each(&|id, _| serde_json::json!({
            "workspace_id": id, "label": id, "active_tab_id": format!("{id}:t1")})),
        "tabs": each(&|id, _| serde_json::json!({
            "workspace_id": id, "tab_id": format!("{id}:t1"), "label": "", "number": 1})),
        "panes": each(&|id, path| serde_json::json!({
            "pane_id": format!("{id}:p1"), "cwd": path})),
        "layouts": each(&|id, _| serde_json::json!({
            "workspace_id": id, "tab_id": format!("{id}:t1"), "zoomed": false, "area": rect,
            "focused_pane_id": format!("{id}:p1"),
            "panes": [{"pane_id": format!("{id}:p1"), "rect": rect}], "splits": []})),
    }))
    .expect("two projects' session")
}

/// The opening reads the engine's session itself, so a session the engine
/// published before it can be applied after it. The project's tab stays in
/// front with the keyboard, and takes a press, until a session lists it; from
/// then on it is the engine's, and goes when the engine closes it.
#[test]
fn a_session_from_before_a_project_opened_does_not_take_its_first_tab_away() {
    let old = "/private/tmp/hide-open-order-old";
    let new = "/private/tmp/hide-open-order-new";
    let mut runtime = live_runtime();
    let node = runtime.node.as_str().to_owned();
    let base = vec![workspace::registration(old, "old", &node).unwrap()];
    let opened = workspace::registration(new, "new", &node).unwrap();
    let both = vec![base[0].clone(), opened.clone()];
    runtime.snapshot.ui_state.workspace_registrations = base.clone();
    let publish = |runtime: &mut Runtime, session: SessionSnapshotPayload| {
        let registrations = runtime.snapshot.ui_state.workspace_registrations.clone();
        let catalog = session_sync::PrecomputedCatalog::here(
            registrations,
            &session,
            &runtime.worktree_catalog,
        );
        runtime.ingest_session_with_catalog(Ok(session), Some(catalog));
    };
    // Each session the engine publishes carries the tabs it moved to since
    // the one before, which is what answers a press the core told it of.
    let mut engine = EngineMoves::new();
    publish(&mut runtime, engine.after(&[], two_projects(old, None)));

    let session = two_projects(old, Some(new));
    let catalog =
        session_sync::PrecomputedCatalog::here(both.clone(), &session, &runtime.worktree_catalog);
    assert!(runtime.ingest_workspace_creation(
        new,
        Ok(crate::checkout_owner::open::WorkspaceCreationOutcome {
            registration: opened.clone(),
            base_registrations: base,
            registrations: both,
            workspaces: catalog.workspaces,
            paths: catalog.paths,
            session,
            created_pane_id: Some("w-new:p1".to_owned()),
            git_init_error: None,
        }),
        3,
    ));
    let checkout = workspace::checkout_id_for_path(&opened.id, Path::new(new));
    let in_front = |runtime: &Runtime| {
        (
            runtime.snapshot.navigator.focused_checkout_id.clone(),
            runtime.focused_visible_tab_id(),
            runtime.snapshot.terminal.pane_id.clone(),
        )
    };
    let new_tab = (
        Some(checkout.clone()),
        Some("w-new:t1".to_owned()),
        Some("w-new:p1".to_owned()),
    );
    assert_eq!(in_front(&runtime), new_tab);

    publish(&mut runtime, engine.after(&[], two_projects(old, None)));
    assert_eq!(in_front(&runtime), new_tab, "the earlier session");
    runtime.dispatch_json(
        &serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION, "kind": "focus_tab",
            "payload": {"workspace_id": opened.id, "checkout_id": checkout, "tab_id": "w-new:t1"}
        }))
        .unwrap(),
    );
    assert_eq!(runtime.snapshot.status.last_error, None);

    let listed = engine.after(&["w-new:t1"], two_projects(old, Some(new)));
    publish(&mut runtime, listed);
    assert_eq!(in_front(&runtime), new_tab);
    let closed = engine.after(&["w-old:t1"], two_projects(old, None));
    publish(&mut runtime, closed);
    assert_eq!(in_front(&runtime).1, None, "the engine closed the tab");
}
