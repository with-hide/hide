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

/// The tool `nightly` asks to connect under `id` with a key of `digit`s as
/// `mode`, and the operator approves it; its connection's id. A revoked key
/// is refused, so a new connection comes with a new key.
pub(super) fn connect(
    runtime: &mut Runtime,
    id: &str,
    digit: &str,
    mode: crate::access::Mode,
) -> String {
    let (asked, _) = runtime.access_call(crate::access::Call::Request {
        name: "nightly".into(),
        key_sha256: crate::access::key_hash(&digit.repeat(64)),
        program: None,
        id: id.into(),
        mode: Some(mode),
    });
    let connection = asked.unwrap()["id"].as_str().unwrap().to_owned();
    assert!(
        runtime.access_event(crate::runtime::access::AccessEvent::Approve {
            id: connection.clone(),
        })
    );
    connection
}

/// PRD external-connections D-12: a full connection's agent is the
/// operator's work from the start, naming the connection that started it,
/// and stays the operator's once the connection ends; a new connection under
/// the same name takes nothing.
#[test]
fn a_connections_work_is_the_operators_and_names_the_connection() {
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
    let connection = connect(&mut runtime, "00000000000000a7", "7", Mode::Full);
    runtime.hide_started.tool_work = vec![crate::coordination::started::ToolWork {
        connection: connection.clone(),
        name: "nightly".into(),
        agent_id: "agent-1".into(),
        pane_id: "subject".into(),
        session: Some("tool-session".into()),
        ended: false,
    }];
    let listed = |runtime: &mut Runtime| {
        runtime.refresh_agent_lineage();
        runtime.sync_session_state();
        runtime.publish_mission_asks();
        runtime.refresh_agent_scopes();
        let subject = &runtime.snapshot.navigator.agents[0];
        let sessions = runtime.snapshot.navigator.workspaces[0]
            .agent_scope
            .rows
            .iter()
            .any(|row| row.pane_id == "subject");
        assert_eq!(sessions, !subject.unlisted, "one decision for every list");
        assert!(runtime.snapshot.navigator.tools.is_empty(), "no tool cell");
        (
            subject
                .tool
                .as_ref()
                .map(|tool| (tool.name.clone(), tool.owns)),
            sessions,
        )
    };
    let operators = (Some(("nightly".to_owned(), false)), true);
    assert_eq!(listed(&mut runtime), operators, "the operator's, naming it");

    assert!(runtime.access_event(AccessEvent::Revoke {
        id: connection.clone(),
    }));
    assert_eq!(
        listed(&mut runtime),
        operators,
        "a disconnect changes nothing"
    );
    let again = connect(&mut runtime, "00000000000000a8", "8", Mode::Full);
    assert_ne!(again, connection);
    assert_eq!(
        listed(&mut runtime),
        operators,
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

/// PRD external-connections D-12, D-17 of PRD hide-ai-work-home: the
/// checkout Hide made for a connection's spawn is the operator's ordinary
/// checkout, never listed beside Hide AI's.
#[test]
fn a_connections_checkout_is_the_operators_and_not_listed_with_hide_ais() {
    use crate::coordination::started::{CheckoutTool, StartedCheckout};
    let mut runtime = runtime();
    let connection = connect(
        &mut runtime,
        "00000000000000a7",
        "7",
        crate::access::Mode::Full,
    );
    runtime.hide_started.checkouts = vec![
        StartedCheckout {
            machine: crate::node::TEST_NODE.into(),
            path: "/fixture/.hide/worktrees/fixture/helper-task".into(),
            task: None,
            tool: Some(CheckoutTool {
                connection,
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
    runtime.refresh_agent_lineage();
    let listed = runtime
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
        .collect::<Vec<_>>();
    assert_eq!(listed, [("hide-memory-m72".to_owned(), None)]);
}
