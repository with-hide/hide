//! Whose work a row is decides which of the operator's lists it reaches
//! (docs/status-model.md, Ownership). The operator's own rows and Hide AI's
//! rows reach the same lists as before external tools existed (PRD
//! hide-external-control B37); an external tool's work reaches them only to
//! ask a person (B26-B29); a View it opened is drawn in its cell (D-38).

use super::*;
use crate::model::{DeclaredHumanTurn, HideAiSnapshot, ToolWorkSnapshot, UnseenViewFact};

/// Who started the row's agent.
#[derive(Clone, Copy, Debug)]
enum Owner {
    Operator,
    HideAi,
    /// An external tool, whose connection stands at Act (`true`) or no
    /// longer does: View only, disconnected or left.
    Tool(bool),
    /// A Hide Bot thread, which started the row's session under itself
    /// (PRD Hide Bot 2 D-22).
    Bot,
}

/// What the row's agent is doing.
#[derive(Clone, Copy, Debug)]
enum Doing {
    Working,
    Resting,
    /// Its own question, unread.
    Question,
    /// Finished a turn the operator has not read.
    Done,
    /// `hide agent ask-human auth github.com/login`.
    HumanTurn,
    /// Opened a View for the operator with `hide file open`, unseen.
    Look,
}

/// Where one row shows, surface by surface, keyed by the inventory's cells.
#[derive(Debug, Default, Eq, PartialEq)]
struct Reach {
    /// L3: its checkout's tree in the sidebar.
    tree: bool,
    /// L5, L6, L16: the raised group it stands in (Needs You or Done), which
    /// the app badge sums.
    raised: Option<&'static str>,
    /// L7: the project's Sessions rows.
    sessions: bool,
    /// L8: a card of the device's 태스크 list.
    task: bool,
    /// L9: the project's Overview count and its Needs You count.
    overview: (usize, usize),
    /// L10: the Project tool's session count.
    project_sessions: usize,
    /// L11: the checkout's summary count, which the sidebar badge reads.
    summary: usize,
    /// L13-L15: its group on the phone, whose notices the phone push and the
    /// desktop notices both follow.
    phone: Option<String>,
    /// L17: the pool ⌘K, links and tabs find an agent in.
    pool: bool,
    /// L18: whether the usage clock counts it as active.
    active: bool,
}

fn row(owner: Owner, doing: Doing) -> SidebarAgentSnapshot {
    let mut agent = crate::sidebar::project_agents(
        serde_json::from_value(serde_json::json!({"agents": [
            {"pane_id": "subject", "agent": "claude", "agent_status": "idle", "state_change_seq": 1}
        ]}))
        .unwrap(),
    )
    .agents
    .remove(0);
    match doing {
        Doing::Working => agent.set_activity("working"),
        Doing::Resting => agent.set_activity("stopped"),
        Doing::Question => {
            agent.set_activity("stopped");
            agent.demand = "question".into();
            agent.unread = true;
        }
        Doing::Done => {
            agent.set_activity("stopped");
            agent.completed = true;
            agent.unread = true;
        }
        Doing::Look => {
            agent.set_activity("stopped");
            agent.unseen_views = vec![UnseenViewFact {
                device_id: crate::node::TEST_NODE.into(),
                path: "/fixture/work".into(),
                view_id: "v1".into(),
                label: "report.html".into(),
                workspace_id: Some("project".into()),
                checkout_id: Some("work".into()),
                opened_unix_ms: 1,
                ancestors_read: false,
            }];
        }
        Doing::HumanTurn => {
            agent.set_activity("working");
            agent.declared_human_turn = Some(DeclaredHumanTurn {
                id: "h1".into(),
                kind: crate::coordination::human_turn::HumanKind::Auth,
                place: "github.com/login".into(),
                device: None,
                since_unix_ms: 1,
            });
        }
    }
    match owner {
        Owner::Operator => {}
        Owner::HideAi => {
            agent.hide_ai = Some(HideAiSnapshot {
                task: None,
                home: Some(crate::coordination::TaskHome::Suggestions),
                workspace_id: None,
                turn: None,
                once: false,
            });
        }
        Owner::Tool(owns) => agent.tool = Some(tool(owns)),
        Owner::Bot => agent.bot_thread = Some(7),
    }
    agent
}

fn tool(owns: bool) -> ToolWorkSnapshot {
    ToolWorkSnapshot {
        connection: "c0ffee00c0ffee00".into(),
        name: "nightly".into(),
        owns,
    }
}

fn reach(agent: SidebarAgentSnapshot) -> Reach {
    reach_among(vec![agent])
}

/// Where the row `subject` shows among `agents`.
fn reach_among(agents: Vec<SidebarAgentSnapshot>) -> Reach {
    reach_in(&settled(agents))
}

/// Where the row `subject` shows in a settled `runtime`.
fn reach_in(runtime: &Runtime) -> Reach {
    let project = &runtime.snapshot.navigator.workspaces[0];
    let scope = &project.agent_scope;
    let device = &runtime.snapshot.navigator.devices[0].agent_scope;
    let summary = &project.checkouts[0].agent_summary;
    let phone = phone_of(runtime);
    Reach {
        tree: !project.checkouts[0]
            .agent_scope
            .sidebar_tree
            .rows
            .is_empty(),
        raised: device
            .raised
            .iter()
            .find(|raised| raised.shown.iter().any(|row| row.pane_id == "subject"))
            .map(|raised| match raised.group.as_str() {
                "needs_you" => "needs_you",
                "done" => "done",
                other => panic!("raised group {other}"),
            }),
        sessions: scope.rows.iter().any(|row| row.pane_id == "subject"),
        task: device.tasks.cards.iter().any(|card| card.root == "subject"),
        overview: (scope.overview_total, scope.overview_needs_you),
        project_sessions: scope.buckets.turn
            + scope.buckets.working
            + scope.buckets.delegating
            + scope.buckets.resting,
        summary: summary.needs_you + summary.done + summary.working + summary.seen,
        phone: phone
            .agents()
            .find(|listed| listed.pane_id == "subject")
            .map(|listed| listed.group.clone()),
        pool: device.listed.iter().any(|entry| entry.pane_id == "subject"),
        active: crate::agent_state::any_agent_active(&runtime.snapshot.navigator.agents, true),
    }
}

/// The phone's projection of a settled runtime, as `hided` sends it.
fn phone_of(runtime: &Runtime) -> crate::agent_state::phone::Projection {
    let rest = serde_json::json!({"navigator": {
        "agents": &runtime.snapshot.navigator.agents,
        "workspaces": &runtime.snapshot.navigator.workspaces,
    }});
    crate::agent_state::phone::project(&rest, crate::node::TEST_NODE)
}

/// A runtime holding `agents` in one project, settled as a projection settles it.
fn settled(mut agents: Vec<SidebarAgentSnapshot>) -> Runtime {
    let mut runtime = runtime();
    let workspaces = vec![workspace(
        "project",
        "Project",
        "/fixture",
        vec![checkout(
            "project",
            "work",
            "/fixture/work",
            Some(pane("subject", "/fixture/work")),
        )],
    )];
    crate::agent_state::apply_lineage(&mut agents, &workspaces, &[]);
    runtime.snapshot.navigator.agents = agents;
    runtime.snapshot.navigator.workspaces = workspaces;
    // A child's escalation rises to its root here, as on every projection.
    runtime.sync_session_state();
    crate::agent_state::sync_checkout_agent_summaries(
        &mut runtime.snapshot.navigator.workspaces,
        &runtime.snapshot.navigator.agents,
    );
    runtime.refresh_agent_scopes();
    runtime
}

/// Everywhere: an operator's row in `group`, standing in `raised`.
fn everywhere(group: &str, raised: Option<&'static str>) -> Reach {
    Reach {
        tree: true,
        raised,
        sessions: true,
        task: true,
        overview: (1, usize::from(raised == Some("needs_you"))),
        project_sessions: 1,
        summary: 1,
        phone: Some(group.into()),
        pool: true,
        active: matches!(group, "needs_you" | "working"),
    }
}

/// Only where search, links and tabs look.
fn pool_only() -> Reach {
    Reach {
        pool: true,
        ..Reach::default()
    }
}

/// A row its owner keeps that calls the operator: in Needs You and every
/// list that counts it, never in a checkout's tree (PRD hide-ai-work-home
/// D-17). The usage clock reads the row's own axes, which a person's turn
/// is not one of, for every owner alike (L18), so `active` is the case's.
fn called_out(active: bool) -> Reach {
    Reach {
        tree: false,
        active,
        ..everywhere("needs_you", Some("needs_you"))
    }
}

/// B37 (inventory L3-L18): the operator's own row reaches every list in the
/// group its axes give; Hide AI's reaches them only while it is in Needs
/// You, and no checkout's tree draws it even then. A person's turn a Hide AI
/// agent declares calls the operator out like its own question does, so
/// every list that counts Needs You counts it (inventory L2, the note on
/// raised rows).
#[test]
fn each_row_reaches_the_operators_lists_by_whose_work_it_is() {
    let cases = [
        (Owner::Operator, Doing::Working, everywhere("working", None)),
        (Owner::Operator, Doing::Resting, everywhere("seen", None)),
        (
            Owner::Operator,
            Doing::Question,
            everywhere("needs_you", Some("needs_you")),
        ),
        (
            Owner::Operator,
            Doing::Done,
            everywhere("done", Some("done")),
        ),
        (
            Owner::Operator,
            Doing::HumanTurn,
            everywhere("needs_you", Some("needs_you")),
        ),
        (Owner::HideAi, Doing::Working, pool_only()),
        (Owner::HideAi, Doing::Resting, pool_only()),
        (Owner::HideAi, Doing::Question, called_out(true)),
        (Owner::HideAi, Doing::Done, pool_only()),
        (Owner::HideAi, Doing::HumanTurn, called_out(false)),
        // A View to look at is to read, never the operator's turn
        // (operator decision 2026-12-03).
        (
            Owner::Operator,
            Doing::Look,
            everywhere("done", Some("done")),
        ),
        (Owner::HideAi, Doing::Look, pool_only()),
    ];
    for (owner, doing, expected) in cases {
        assert_eq!(reach(row(owner, doing)), expected, "{owner:?} {doing:?}");
    }
}

/// B26, B28, B29 (D-09, D-37, D-38): a tool's agent reaches the operator's
/// lists only to ask a person; its own question, its done turn, its work and
/// the Views it opened are the tool's to read (the cell draws the eye on its
/// row). Once the tool no longer keeps it (View only, disconnected, left) it
/// is the operator's row in every way (D-14).
#[test]
fn a_tools_agent_reaches_the_operator_only_for_a_person() {
    let cases = [
        (Doing::Working, pool_only()),
        (Doing::Resting, pool_only()),
        (Doing::Question, pool_only()),
        (Doing::Done, pool_only()),
        (Doing::HumanTurn, called_out(false)),
        (Doing::Look, pool_only()),
    ];
    for (doing, expected) in cases {
        assert_eq!(
            reach(row(Owner::Tool(true), doing)),
            expected,
            "kept {doing:?}"
        );
        assert_eq!(
            reach(row(Owner::Tool(false), doing)),
            reach(row(Owner::Operator, doing)),
            "let go {doing:?}"
        );
    }
    let mut asking = row(Owner::Tool(true), Doing::Question);
    crate::agent_state::rederive(&mut asking);
    assert_eq!(
        asking.mark,
        crate::agent_state::RowMark::Waiting,
        "its question waits on the tool, not on the operator"
    );
    assert!(asking.unlisted, "the phone reads the core's one decision");
}

/// B46, D-52: the phone has no tool's cell, so a tool's row that reaches its
/// list, a person's turn, names the tool, on the wire and so on its
/// second line; the operator's own rows send no name, which an older phone
/// therefore never meets.
#[test]
fn a_tools_row_on_the_phone_names_the_tool() {
    let sent = |owner: Owner, doing: Doing| {
        let phone = phone_of(&settled(vec![row(owner, doing)]));
        let listed = phone
            .agents()
            .find(|listed| listed.pane_id == "subject")
            .unwrap_or_else(|| panic!("{owner:?} {doing:?} is on the phone"));
        serde_json::to_value(listed).unwrap().get("tool").cloned()
    };
    let doing = Doing::HumanTurn;
    assert_eq!(
        sent(Owner::Tool(true), doing),
        Some(serde_json::json!("nightly")),
        "kept {doing:?}"
    );
    assert_eq!(
        sent(Owner::Operator, doing),
        None,
        "the operator's {doing:?}"
    );
}

/// B27, B29: a child a tool's agent started with `--parent here` stays off
/// the operator's lists, whatever it asks; only its person's turn rises, to
/// the tool's agent, which then stands in Needs You.
#[test]
fn a_tools_delegated_child_rises_to_the_operator_only_for_a_person() {
    let child = |doing: Doing| {
        let mut child = row(Owner::Tool(true), doing);
        child.pane_id = "child".into();
        child.lineage_session = Some("child-session".into());
        child.spawned_from_pane_id = Some("subject".into());
        child.declared_parent_session = Some("tool-session".into());
        child
    };
    let child_reach = |doing: Doing| {
        let mut parent = row(Owner::Tool(true), Doing::Working);
        parent.lineage_session = Some("tool-session".into());
        let mut agents = vec![parent, child(doing)];
        let workspaces = vec![workspace(
            "project",
            "Project",
            "/fixture",
            vec![checkout(
                "project",
                "work",
                "/fixture/work",
                Some(pane("subject", "/fixture/work")),
            )],
        )];
        crate::agent_state::apply_lineage(&mut agents, &workspaces, &[]);
        assert!(agents[1].delegated);
        assert!(agents[1].unlisted, "{doing:?}: the child is never listed");
        reach_among(agents)
    };
    // A child's View goes through the runtime's own open in
    // `unseen_views::a_tools_delegated_childs_view_follows_every_delegated_childs_rule`.
    for doing in [Doing::Working, Doing::Question, Doing::Done] {
        assert_eq!(child_reach(doing), pool_only(), "{doing:?}");
    }
    assert_eq!(child_reach(Doing::HumanTurn), called_out(false));
}

/// PRD Hide Bot 2 B17, B19, B20, D-22: a session a Hide Bot thread started
/// is the thread's to answer, so it reaches none of the operator's lists, not
/// even to ask a person: what the thread cannot take up comes as the thread's
/// one bot line (`runtime/desk/parent.rs`). Search, links and tabs still
/// find it, and its question waits on the bot, not on the operator.
#[test]
fn a_bot_threads_session_reaches_none_of_the_operators_lists() {
    for doing in [
        Doing::Working,
        Doing::Resting,
        Doing::Question,
        Doing::Done,
        Doing::HumanTurn,
        Doing::Look,
    ] {
        assert_eq!(reach(row(Owner::Bot, doing)), pool_only(), "{doing:?}");
    }
    let mut asking = row(Owner::Bot, Doing::Question);
    crate::agent_state::rederive(&mut asking);
    assert_eq!(asking.mark, crate::agent_state::RowMark::Waiting);
    assert!(asking.unlisted, "the phone reads the core's one decision");
}

/// Operator 2026-12-04: a thread's session in a tab of its bot's group, its
/// thread's tab or one the operator moved it to there, is drawn in its
/// checkout's tree under the tab, and still reaches none of the other lists
/// B20 keeps it out of; the phone reads the same `unlisted` as before.
#[test]
fn a_bot_threads_session_in_a_tab_of_its_bot_group_is_drawn_in_the_tree_alone() {
    for (doing, thread_tab) in [
        (Doing::Working, true),
        (Doing::Question, true),
        (Doing::Done, true),
        (Doing::Working, false),
    ] {
        let mut runtime = settled(vec![row(Owner::Bot, doing)]);
        assert_eq!(
            reach_in(&runtime),
            pool_only(),
            "{doing:?}: in no bot group yet"
        );
        let threads = if thread_tab {
            vec![crate::model::AgentGroupThreadSnapshot {
                thread: 7,
                tab_id: "work:tab".into(),
                title: None,
            }]
        } else {
            Vec::new()
        };
        runtime.snapshot.navigator.workspaces[0].checkouts[0].agent_groups =
            Some(crate::model::AgentGroupsSnapshot {
                selected: None,
                groups: vec![crate::model::AgentGroupSnapshot {
                    id: Some("bot-group".into()),
                    name: Some("Hide".into()),
                    tabs: vec!["work:tab".into()],
                    role: Some(crate::agent_groups::GroupRole::Desk),
                    bot: Some("hide".into()),
                    threads,
                }],
                drafts: Vec::new(),
                start_receipts: Vec::new(),
            });
        runtime.refresh_agent_scopes();
        assert_eq!(
            reach_in(&runtime),
            Reach {
                tree: true,
                ..pool_only()
            },
            "{doing:?}, in its thread's tab: {thread_tab}"
        );
    }
}

/// B20 with the Conductor's addition (letter-55123): a child the bot's
/// session delegated stays off the operator's lists whatever it asks, and
/// what it raises stops at the bot's session, which the operator never sees
/// in a list either.
#[test]
fn a_bot_sessions_delegated_child_never_reaches_the_operators_lists() {
    for doing in [
        Doing::Working,
        Doing::Question,
        Doing::Done,
        Doing::HumanTurn,
    ] {
        let mut parent = row(Owner::Bot, Doing::Working);
        parent.lineage_session = Some("bot-session".into());
        // The thread's work is its sessions and what they delegated
        // (`coordination::started::bot_work`), so the child is laid as its.
        let mut child = row(Owner::Bot, doing);
        child.pane_id = "child".into();
        child.lineage_session = Some("child-session".into());
        child.spawned_from_pane_id = Some("subject".into());
        child.declared_parent_session = Some("bot-session".into());
        let mut agents = vec![parent, child];
        let workspaces = vec![workspace(
            "project",
            "Project",
            "/fixture",
            vec![checkout(
                "project",
                "work",
                "/fixture/work",
                Some(pane("subject", "/fixture/work")),
            )],
        )];
        crate::agent_state::apply_lineage(&mut agents, &workspaces, &[]);
        assert!(agents[1].delegated && agents[1].unlisted, "{doing:?}");
        assert_eq!(reach_among(agents), pool_only(), "{doing:?}");
    }
}

/// The tool `nightly` asks to connect under `id` with a key of `digit`s,
/// and the operator approves it in `mode`; its connection's id. A revoked
/// key is refused, so a new connection comes with a new key.
pub(super) fn connect(
    runtime: &mut Runtime,
    id: &str,
    digit: &str,
    mode: crate::access::Mode,
) -> String {
    connect_as(runtime, "nightly", id, digit, mode)
}

/// `connect` under another tool's name.
fn connect_as(
    runtime: &mut Runtime,
    name: &str,
    id: &str,
    digit: &str,
    mode: crate::access::Mode,
) -> String {
    let (asked, _) = runtime.access_call(crate::access::Call::Request {
        name: name.into(),
        key_sha256: crate::access::key_hash(&digit.repeat(64)),
        program: None,
        id: id.into(),
    });
    let connection = asked.unwrap()["id"].as_str().unwrap().to_owned();
    assert!(
        runtime.access_event(crate::runtime::access::AccessEvent::Approve {
            id: connection.clone(),
            mode,
        })
    );
    connection
}

/// B16, D-14, D-40, mission-87: whose the work is follows the bot's
/// connection on the event that moved it. An own-mode bot keeps what it
/// started; the whole Hide works as the operator, so all mode hands the
/// bot's agent to the operator at once, still naming the bot, and own mode
/// takes it back; a disconnect hands it over, and a new connection under the
/// same name is another connection, which takes nothing.
#[test]
fn the_bots_work_is_the_operators_in_all_mode_or_once_it_disconnects() {
    use crate::access::Mode;
    use crate::runtime::access::AccessEvent;
    let mut runtime = runtime();
    runtime.snapshot.navigator.workspaces = vec![workspace(
        "project",
        "Project",
        "/fixture",
        vec![checkout(
            "project",
            "work",
            "/fixture/work",
            Some(pane("subject", "/fixture/work")),
        )],
    )];
    let mut agent = row(Owner::Operator, Doing::Working);
    agent.lineage_session = Some("tool-session".into());
    runtime.snapshot.navigator.agents = vec![agent];
    let connection = connect(&mut runtime, "00000000000000a7", "7", Mode::Own);
    runtime.hide_started.tool_work = vec![crate::coordination::started::ToolWork {
        connection: connection.clone(),
        name: "nightly".into(),
        agent_id: "agent-1".into(),
        pane_id: "subject".into(),
        session: Some("tool-session".into()),
        ended: false,
    }];
    runtime.refresh_agent_lineage();
    runtime.sync_session_state();
    runtime.refresh_agent_scopes();
    let listed = |runtime: &Runtime| {
        let subject = &runtime.snapshot.navigator.agents[0];
        let sessions = runtime.snapshot.navigator.workspaces[0]
            .agent_scope
            .rows
            .iter()
            .any(|row| row.pane_id == "subject");
        assert_eq!(sessions, !subject.unlisted, "one decision for every list");
        (subject.tool.as_ref().map(|tool| tool.owns), sessions)
    };
    assert_eq!(listed(&runtime), (Some(true), false), "kept in own mode");

    assert!(runtime.access_event(AccessEvent::Mode {
        id: connection.clone(),
        mode: Mode::All,
    }));
    assert_eq!(
        listed(&runtime),
        (Some(false), true),
        "the whole Hide works as the operator, still naming the bot"
    );
    assert!(runtime.access_event(AccessEvent::Mode {
        id: connection.clone(),
        mode: Mode::Own,
    }));
    assert_eq!(
        listed(&runtime),
        (Some(true), false),
        "own mode takes it back"
    );

    assert!(runtime.access_event(AccessEvent::Revoke {
        id: connection.clone(),
    }));
    assert_eq!(
        listed(&runtime),
        (Some(false), true),
        "a disconnect lets it go"
    );
    let again = connect(&mut runtime, "00000000000000a8", "8", Mode::Own);
    assert_ne!(again, connection);
    runtime.refresh_agent_lineage();
    runtime.sync_session_state();
    runtime.refresh_agent_scopes();
    assert_eq!(
        listed(&runtime),
        (Some(false), true),
        "a new connection of the same name takes nothing"
    );
}

/// B28, B29: a tool's agent that asks its tool something, such as the
/// decision of a mission it conducts, and also opened a View or waits on a
/// person shows the operator's side only the person's turn, and its own row the
/// View or the person's turn: its mark, its line and `외 N건` leave the tool's
/// question out. The operator's own
/// row keeps counting its question behind its person's turn.
#[test]
fn a_tools_own_question_never_leads_or_counts_on_the_operators_row() {
    let asking = |owner: Owner, doing: Doing| {
        let mut agent = row(owner, doing);
        agent.demand = "question".into();
        agent.unread = true;
        agent.detail = Some("Which order?".into());
        crate::agent_state::rederive(&mut agent);
        agent
    };
    let looking = asking(Owner::Tool(true), Doing::Look);
    assert_eq!(
        looking.group, "seen",
        "the View calls no one: its eye is drawn in the tool's cell"
    );
    assert_eq!(looking.mark, crate::agent_state::RowMark::Look);
    assert_eq!(
        looking.state.ask, None,
        "the row says the View, not the question"
    );
    let person = asking(Owner::Tool(true), Doing::HumanTurn);
    assert_eq!(person.mark, crate::agent_state::RowMark::Turn);
    let ask = person.state.ask.unwrap();
    assert_eq!(
        (ask.what.as_deref(), ask.more),
        (Some("github.com/login"), 0),
        "no 외 N건 for the tool's question"
    );
    let own = asking(Owner::Operator, Doing::HumanTurn);
    assert_eq!(own.state.ask.unwrap().more, 1);

    // A question the operator read, on the tool's pane, is still the tool's:
    // it does not lift the row into the 태스크 list's 내 차례 as the
    // operator's own read question does.
    let read = |owner: Owner| {
        let mut agent = row(owner, Doing::Resting);
        agent.demand = "question".into();
        agent.changed_at_unix_ms = Some(1);
        agent
    };
    assert_eq!(reach(read(Owner::Tool(true))), pool_only());
    assert!(reach(read(Owner::Operator)).task);
}

/// D-45, D-46, D-47, B40, B41, B43, B44: each tool connected at Act has its
/// own cell beside the devices, empty or not, holding only its work; its
/// agent's question is the tool's turn, the cell's grey number, and never
/// the operator's Needs You; an answer typed into the pane takes it out of
/// the tool's turn, and a disconnect takes the cell away.
#[test]
fn a_tools_cell_holds_its_work_and_counts_only_the_tools_turn() {
    use crate::access::Mode;
    use crate::runtime::access::AccessEvent;
    let mut runtime = runtime();
    runtime.snapshot.navigator.workspaces = vec![workspace(
        "project",
        "Project",
        "/fixture",
        vec![checkout(
            "project",
            "work",
            "/fixture/work",
            Some(pane("subject", "/fixture/work")),
        )],
    )];
    let mut agent = row(Owner::Operator, Doing::Working);
    agent.lineage_session = Some("tool-session".into());
    runtime.snapshot.navigator.agents = vec![agent];
    let connection = connect(&mut runtime, "00000000000000a7", "7", Mode::Own);
    let idle = connect_as(&mut runtime, "weekly", "00000000000000a8", "8", Mode::Own);
    runtime.hide_started.tool_work = vec![crate::coordination::started::ToolWork {
        connection: connection.clone(),
        name: "nightly".into(),
        agent_id: "agent-1".into(),
        pane_id: "subject".into(),
        session: Some("tool-session".into()),
        ended: false,
    }];
    let project = |runtime: &mut Runtime| {
        runtime.refresh_agent_lineage();
        runtime.sync_session_state();
        runtime.publish_mission_asks();
        runtime.refresh_agent_scopes();
        let cells = runtime
            .snapshot
            .navigator
            .tools
            .iter()
            .map(|cell| {
                let cards = cell
                    .devices
                    .iter()
                    .flat_map(|device| &device.tasks.cards)
                    .map(|card| (card.root.clone(), card.state))
                    .collect::<Vec<_>>();
                (cell.connection.clone(), cell.turn, cards)
            })
            .collect::<Vec<_>>();
        let operator = &runtime.snapshot.navigator.devices[0].agent_scope;
        // The operator's cell: its 태스크 cards and its Needs You number.
        (
            cells,
            (operator.tasks.cards.len(), operator.groups.needs_you),
        )
    };
    use crate::agent_state::tally::tasks::TaskState;
    assert_eq!(
        project(&mut runtime),
        (
            vec![
                (
                    connection.clone(),
                    0,
                    vec![("subject".to_owned(), TaskState::Working)]
                ),
                (idle.clone(), 0, Vec::new()),
            ],
            (0, 0)
        ),
        "every Act tool has a cell, the one with no work too, and the operator's lists none of it"
    );

    let subject = &mut runtime.snapshot.navigator.agents[0];
    subject.set_activity("stopped");
    subject.demand = "question".into();
    subject.unread = true;
    assert_eq!(
        project(&mut runtime),
        (
            vec![
                (
                    connection.clone(),
                    1,
                    vec![("subject".to_owned(), TaskState::NeedsYou)]
                ),
                (idle.clone(), 0, Vec::new()),
            ],
            (0, 0)
        ),
        "its question is the tool's turn, never the operator's"
    );

    // The operator answers in the agent's pane from the tool's cell.
    let subject = &mut runtime.snapshot.navigator.agents[0];
    subject.set_activity("working");
    subject.demand = String::new();
    subject.unread = false;
    assert_eq!(
        project(&mut runtime).0[0],
        (
            connection.clone(),
            0,
            vec![("subject".to_owned(), TaskState::Working)]
        ),
        "the answer takes it out of the tool's turn and leaves it the tool's"
    );

    assert!(runtime.access_event(AccessEvent::Revoke {
        id: connection.clone(),
    }));
    assert!(runtime.access_event(AccessEvent::Revoke { id: idle.clone() }));
    assert_eq!(
        project(&mut runtime),
        (Vec::new(), (1, 0)),
        "a disconnect ends the cells, and the work let go is the operator's"
    );
}

/// A runtime with one project whose checkout holds `agent` in pane
/// `subject`, registered as the work of a tool `nightly` at Act; answers
/// the connection.
fn kept_by_tool(agent: SidebarAgentSnapshot) -> (Runtime, String) {
    let mut runtime = runtime();
    runtime.snapshot.navigator.workspaces = vec![workspace(
        "project",
        "Project",
        "/fixture",
        vec![checkout(
            "project",
            "work",
            "/fixture/work",
            Some(pane("subject", "/fixture/work")),
        )],
    )];
    let mut agent = agent;
    agent.lineage_session = Some("tool-session".into());
    runtime.snapshot.navigator.agents = vec![agent];
    let connection = connect(
        &mut runtime,
        "00000000000000a7",
        "7",
        crate::access::Mode::Own,
    );
    runtime.hide_started.tool_work = vec![crate::coordination::started::ToolWork {
        connection: connection.clone(),
        name: "nightly".into(),
        agent_id: "agent-1".into(),
        pane_id: "subject".into(),
        session: Some("tool-session".into()),
        ended: false,
    }];
    (runtime, connection)
}

/// B29, B40 (together check, step 5): a tool's agent waiting on a person
/// (`hide agent ask-human`) has not finished, so the tool's cell keeps its
/// task among the work in progress, as a wait, and never in 끝남, however
/// its last turn ended; the person's step is the operator's, in their own
/// Needs You, and never the tool's turn.
#[test]
fn a_tools_agent_waiting_on_a_person_stays_in_progress_in_the_tools_cell() {
    use crate::agent_state::tally::tasks::TaskState;
    let mut agent = row(Owner::Operator, Doing::HumanTurn);
    agent.set_activity("stopped");
    agent.completed = true;
    agent.unread = true;
    let declared = agent.declared_human_turn.clone().unwrap();
    let (mut runtime, connection) = kept_by_tool(agent);
    // As the ledger's standing declaration lays it on every projection.
    runtime.human_turns_laid.insert("subject".into(), declared);
    runtime.refresh_agent_lineage();
    runtime.sync_session_state();
    runtime.publish_mission_asks();
    runtime.refresh_agent_scopes();
    let cell = &runtime.snapshot.navigator.tools[0];
    assert_eq!(cell.connection, connection);
    assert_eq!(
        (
            cell.turn,
            cell.devices
                .iter()
                .flat_map(|device| &device.tasks.cards)
                .map(|card| (card.root.as_str(), card.state))
                .collect::<Vec<_>>()
        ),
        (0, vec![("subject", TaskState::Waiting)]),
        "a person's step is no tool's turn and no finish"
    );
    assert_eq!(
        runtime.snapshot.navigator.devices[0]
            .agent_scope
            .groups
            .needs_you,
        1,
        "the person's step is the operator's"
    );
}

/// D-17 of PRD hide-ai-work-home applied to a tool's work (together check,
/// issue 2): the checkout Hide made for a tool's spawn is published beside
/// Hide AI's, naming the tool, while the tool keeps its work, so the
/// sidebar tree leaves it out by the same rule; once the tool lets go it is
/// the operator's ordinary checkout and leaves the list.
#[test]
fn a_tools_checkout_is_listed_with_hide_ais_only_while_the_tool_acts() {
    use crate::coordination::started::{CheckoutTool, StartedCheckout};
    use crate::runtime::access::AccessEvent;
    let (mut runtime, connection) = kept_by_tool(row(Owner::Operator, Doing::Working));
    runtime.hide_started.checkouts = vec![
        StartedCheckout {
            machine: crate::node::TEST_NODE.into(),
            path: "/fixture/.hide/worktrees/fixture/helper-task".into(),
            task: None,
            tool: Some(CheckoutTool {
                connection: connection.clone(),
                name: "nightly".into(),
            }),
        },
        StartedCheckout {
            machine: crate::node::TEST_NODE.into(),
            path: "/fixture/.hide/worktrees/fixture/hide-memory-m72".into(),
            task: None,
            tool: None,
        },
    ];
    // The level event itself republishes the list: the snapshot is read right after it, with no refresh of the
    // test's own.
    runtime.refresh_agent_lineage();
    let listed = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .hide_ai_checkouts
            .iter()
            .map(|listed| {
                (
                    listed.path.rsplit('/').next().unwrap().to_owned(),
                    listed.tool.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed(&runtime),
        [
            ("helper-task".to_owned(), Some("nightly".to_owned())),
            ("hide-memory-m72".to_owned(), None)
        ]
    );
    assert!(runtime.access_event(AccessEvent::Revoke { id: connection }));
    assert_eq!(
        listed(&runtime),
        [("hide-memory-m72".to_owned(), None)],
        "a disconnect hands the checkout to the operator"
    );
}

/// Operator decision 2026-11-15 (the tool's space reads as the operator's
/// own, D-55): the tool's cell carries, for each checkout its sessions work
/// in, the tree of those sessions drawn by the operator's checkout tree's
/// rule, a delegated child open under its root, and the marks the
/// checkout's badge counts; the operator's own tree and badge of the same
/// checkout still hold only the operator's agent.
#[test]
fn a_tools_cell_carries_the_tree_of_its_sessions_in_each_checkout_they_work_in() {
    let (mut runtime, connection) = kept_by_tool(row(Owner::Operator, Doing::Working));
    let work = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0];
    for (tab_id, pane_id) in [("work:child", "child"), ("work:mine", "mine")] {
        let mut tab = work.tabs[0].clone();
        tab.id = Some(tab_id.into());
        tab.panes = vec![pane(pane_id, "/fixture/work")];
        work.tabs.push(tab);
    }
    let mut child = row(Owner::Operator, Doing::Working);
    child.pane_id = "child".into();
    child.lineage_session = Some("child-session".into());
    child.declared_parent_pane_id = Some("subject".into());
    child.declared_parent_session = Some("tool-session".into());
    let mut mine = row(Owner::Operator, Doing::Working);
    mine.pane_id = "mine".into();
    mine.lineage_session = Some("mine-session".into());
    runtime.snapshot.navigator.agents.extend([child, mine]);
    runtime
        .hide_started
        .tool_work
        .push(crate::coordination::started::ToolWork {
            connection: connection.clone(),
            name: "nightly".into(),
            agent_id: "agent-2".into(),
            pane_id: "child".into(),
            session: Some("child-session".into()),
            ended: false,
        });
    // The operator opened the session's tree, a choice the cell's tree follows as theirs does.
    runtime.snapshot.ui_state.expanded_agent_pane_ids = vec!["subject".into()];
    runtime.refresh_agent_lineage();
    runtime.sync_session_state();
    crate::agent_state::sync_checkout_agent_summaries(
        &mut runtime.snapshot.navigator.workspaces,
        &runtime.snapshot.navigator.agents,
    );
    runtime.publish_mission_asks();
    runtime.refresh_agent_scopes();

    let rows = |tree: &crate::agent_state::tally::lineage::Tree| {
        tree.visible_rows
            .iter()
            .map(|row| (row.pane_id.clone(), row.depth))
            .collect::<Vec<_>>()
    };
    let cell = &runtime.snapshot.navigator.tools[0];
    assert_eq!(cell.connection, connection);
    let trees = cell
        .devices
        .iter()
        .flat_map(|device| &device.checkouts)
        .map(|checkout| {
            (
                checkout.project_id.as_str(),
                checkout.checkout_id.as_str(),
                rows(&checkout.sidebar_tree),
                checkout.marks,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        trees,
        vec![(
            "project",
            "work",
            vec![("subject".to_owned(), 0), ("child".to_owned(), 1)],
            crate::model::MarkCountsSnapshot {
                going: 2,
                ..Default::default()
            },
        )],
        "the tool's session with its delegated child under it, and both on the checkout's badge"
    );
    let operator = &runtime.snapshot.navigator.workspaces[0].checkouts[0];
    assert_eq!(
        (
            rows(&operator.agent_scope.sidebar_tree),
            operator.agent_summary.marks.going
        ),
        (vec![("mine".to_owned(), 0)], 1),
        "the operator's tree and badge of the same checkout hold only the operator's agent"
    );
}
