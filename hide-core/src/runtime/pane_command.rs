//! What `hide pane`, `hide agent read` and `hide checkout purpose` take
//! from the runtime under its lock: the caller's checkout, the pane or agent
//! named, and the engine of the machine it is on (`crate::pane_command`).

use crate::pane_command::{PaneCommand, Prepared, Step};
use crate::workspace::authoritative_session_space;
use crate::workspace_control::{Caller, Context};

use super::Runtime;

impl Runtime {
    /// `hide pane open --focus`: the keyboard goes to the pane the command
    /// opened through Hide's own focus, which tells the engine, since Hide
    /// is the one owner of where the keyboard is and keeps its pane against
    /// an engine focus it did not ask for.
    pub(crate) fn focus_opened_pane(&mut self, pane: &str) {
        self.focus_pane(
            pane.to_owned(),
            super::events::PaneFocusOrigin::Restore,
            None,
        );
        self.request_republish();
    }

    /// Admits `command` for the pane-bound `caller` on `device` whose
    /// checkout is `expected`, and resolves what it acts on. A bare pane id
    /// is a pane of the caller's own machine, as the engine numbered it there.
    pub(crate) fn prepare_pane_command(
        &self,
        device: &str,
        caller: &str,
        expected: &Context,
        command: PaneCommand,
    ) -> Result<Prepared, String> {
        command.check()?;
        // Desk and the operator at a terminal have no pane to open another beside.
        let mut thread_answer = None;
        let (caller_pane, broad_actor, context) = match Caller::parse(caller) {
            Caller::Pane(caller_pane) => {
                let context = self
                    .resolve_caller(device, Caller::Pane(caller_pane))
                    .map_err(|refusal| refusal.reason.to_owned())?;
                if context != *expected {
                    return Err("caller_context_changed".into());
                }
                (caller_pane, None, context)
            }
            broad @ (Caller::Access { .. } | Caller::Desk { .. }) => {
                // A Hide Bot thread types only into the prompts of its own
                // work, the sessions it started under itself and theirs
                // (PRD Hide Bot 2 D-34): never a shell with no card in front
                // of it, another thread's or the operator's session, or a
                // mission's Conductor or workers.
                if let Caller::Desk { grant } = broad
                    && let PaneCommand::Send { pane, .. } = &command
                {
                    let thread = self
                        .desk_grant_thread(grant)
                        .ok_or(crate::access::DESK_NOT_OWN_PANE)?;
                    thread_answer = Some(self.desk_thread_send_target(thread, device, pane)?);
                }
                let actor =
                    self.broad_authority(device, broad, crate::access::pane_need(&command))?;
                ("", Some(actor), expected.clone())
            }
            _ => return Err("pane_required".into()),
        };
        // A pane or an agent of another machine's core is read by that
        // core (PRD device-connect-iroh D-72).
        if let Some(forward) =
            self.core_pane_forward(caller_pane, broad_actor.as_ref(), &command)?
        {
            return Ok(Prepared {
                engine: None,
                step: Step::Core(Box::new(forward)),
                gate: None,
                agent_kind: None,
                noted: None,
                caller: caller_pane.to_owned(),
                runtime: std::sync::Weak::new(),
                thread_answer: None,
            });
        }
        let mut prepared = self.pane_command_as(
            device,
            crate::address::Reader::On(device),
            caller_pane,
            &context,
            command,
        )?;
        prepared.thread_answer = thread_answer;
        Ok(prepared)
    }

    /// What `command` does for a caller already admitted: `caller_pane` is
    /// its pane, empty for one that has none, and `context` where it runs.
    pub(super) fn pane_command_as(
        &self,
        device: &str,
        reader: crate::address::Reader<'_>,
        caller_pane: &str,
        context: &Context,
        command: PaneCommand,
    ) -> Result<Prepared, String> {
        if let Some(step) = self.guest_pane_step(&command)? {
            return Ok(Prepared {
                engine: None,
                step,
                gate: None,
                agent_kind: None,
                noted: None,
                caller: caller_pane.to_owned(),
                runtime: std::sync::Weak::new(),
                thread_answer: None,
            });
        }
        let node = self.node.as_str();
        // A pane named in full stays on the machine it names; a bare one is
        // the caller's. The answer names it as the caller uses it.
        let target = |pane: &str| -> (String, String, String) {
            let (machine, raw) = crate::address::split_pane(device, pane);
            let named = crate::address::pane_for_caller(reader, machine, raw);
            (machine.to_owned(), raw.to_owned(), named)
        };
        let engine_of = |machine: &str| self.delivery_engine(machine).ok_or("engine_unavailable");
        // The observed pane a send types into: input routed to it, like a key
        // the operator typed there, once the write completed (`Prepared::run`),
        // for the draft guard and for typed input waiting on someone to answer
        // the agent's screen (`delivery::typed`).
        let mut sent = None;
        // The agent observed in the pane a command reads or types into, as
        // this core names the pane.
        let observed = |machine: &str, raw: &str| {
            crate::address::pane_for_caller(crate::address::Reader::On(node), machine, raw)
        };
        let kind_in = |pane: &str| {
            self.delivery_observations
                .get(pane)
                .map(|observation| observation.actor.kind.clone())
        };
        let mut agent_kind = None;
        let (machine, step) = match command {
            PaneCommand::ReadScreen { pane } => {
                let (machine, raw, pane) = target(&pane);
                agent_kind = kind_in(&observed(&machine, &raw));
                (machine, Step::ReadScreen { pane, raw })
            }
            PaneCommand::Read { pane, lines } => {
                let (machine, raw, pane) = target(&pane);
                agent_kind = kind_in(&observed(&machine, &raw));
                (machine, Step::Read { pane, raw, lines })
            }
            PaneCommand::Send {
                pane,
                text,
                keys,
                enter,
                paste,
            } => {
                let (machine, raw, pane) = target(&pane);
                let observed = observed(&machine, &raw);
                if paste && !self.takes_one_paste(&observed, &machine) {
                    return Err("paste_unsupported".into());
                }
                // Looked at again right before each write.
                self.pane_send_clear(&observed)?;
                agent_kind = kind_in(&observed);
                sent = Some(observed);
                (
                    machine,
                    Step::Send {
                        pane,
                        raw,
                        text,
                        keys,
                        enter,
                        paste,
                    },
                )
            }
            PaneCommand::AgentRead { agent, lines } => {
                let observation = self.agent_read_target(device, &agent)?;
                agent_kind = Some(observation.actor.kind.clone());
                (
                    observation.actor.device_id.clone(),
                    // The answer names the agent's pane as `hide pane send`
                    // takes it from this caller.
                    Step::Read {
                        pane: crate::address::pane_for_caller(
                            reader,
                            &observation.actor.device_id,
                            &observation.raw_pane_id,
                        ),
                        raw: observation.raw_pane_id.clone(),
                        lines,
                    },
                )
            }
            PaneCommand::Open { command, focus } => {
                // The split would leave a pane under the floor, or its window
                // has not measured it yet, so nothing is opened
                // (`Runtime::split_right_floor`); its turn judges it again.
                if let Err(refusal) = self.split_right_floor(caller_pane) {
                    return Err(super::BesideRefusal::Floor(refusal).code("pane_"));
                }
                let (_, raw) = crate::address::split_pane(node, caller_pane);
                (
                    device.to_owned(),
                    Step::Open {
                        pane: caller_pane.to_owned(),
                        caller: raw.to_owned(),
                        cwd: context.checkout_path.clone(),
                        command,
                        focus,
                    },
                )
            }
            PaneCommand::Purpose { text, checkout } => (
                device.to_owned(),
                self.purpose_step(
                    device,
                    &context.checkout_id,
                    checkout.as_deref(),
                    text.trim().to_owned(),
                )?,
            ),
        };
        Ok(Prepared {
            engine: Some(engine_of(&machine)?),
            step,
            gate: sent.as_ref().map(|_| self.input_gate()),
            agent_kind,
            noted: sent,
            caller: caller_pane.to_owned(),
            runtime: std::sync::Weak::new(),
            thread_answer: None,
        })
    }

    /// What `command` does when it names a guest's pane of this machine
    /// (PRD device-connect-iroh D-77 (5)); `None` for any other pane. Such a
    /// pane is no engine's of this core: its node belongs to the guest, and
    /// this machine holds no text of it, only the tap its screens draw and
    /// type by. So a send types text and Enter through that tap, and a
    /// read, a named key (which the pane's own terminal mode encodes) and a
    /// paste (which needs the agent to be known) are refused.
    fn guest_pane_step(&self, command: &PaneCommand) -> Result<Option<Step>, String> {
        let pane = match command {
            PaneCommand::ReadScreen { pane }
            | PaneCommand::Read { pane, .. }
            | PaneCommand::Send { pane, .. } => pane,
            PaneCommand::AgentRead { .. }
            | PaneCommand::Open { .. }
            | PaneCommand::Purpose { .. } => return Ok(None),
        };
        if !matches!(
            crate::address::PaneAddress::parse(pane),
            Ok(crate::address::PaneAddress::Guest { .. })
        ) {
            return Ok(None);
        }
        let Some(listed) = self
            .snapshot
            .navigator
            .guest_panes
            .iter()
            .flat_map(|guest| &guest.panes)
            .find(|listed| listed.id == *pane)
        else {
            return Err("pane_unavailable".into());
        };
        match command {
            PaneCommand::Send { paste: true, .. } => Err("paste_unsupported".into()),
            PaneCommand::Send { keys, .. } if !keys.is_empty() => Err("guest_pane_keys".into()),
            PaneCommand::Send { text, enter, .. } => Ok(Some(Step::GuestSend {
                pane: pane.clone(),
                terminals: std::sync::Arc::clone(&self.terminals),
                text: text.clone(),
                enter: *enter,
                agent: listed.agent.clone(),
            })),
            _ => Err("guest_pane_read".into()),
        }
    }

    /// Whether the agent in `pane` on `machine` is known to take a paste as
    /// one: an agent kind the composer journey measured taking one, on a
    /// system where it does (`[launch] one_paste`). A pane with no agent
    /// Hide observes, or a device whose system is unknown, is not known to.
    fn takes_one_paste(&self, pane: &str, machine: &str) -> bool {
        let Some(observation) = self.delivery_observations.get(pane) else {
            return false;
        };
        let windows = if machine == self.node.as_str() {
            Some(cfg!(windows))
        } else {
            self.snapshot
                .navigator
                .devices
                .iter()
                .find(|device| device.id == machine)
                .and_then(|device| device.host.platform.as_deref())
                .map(|platform| platform.starts_with("windows"))
        };
        hide_agent_adapter::adapter(&observation.actor.kind)
            .zip(windows)
            .is_some_and(|(row, windows)| {
                row.start
                    .is_some_and(|start| start.one_paste.include(windows))
            })
    }

    /// The agent `hide agent read` reads: the one `key` names (`Runtime::
    /// resolve_target`), as the engine shows it now.
    fn agent_read_target(
        &self,
        device: &str,
        key: &str,
    ) -> Result<&super::delivery::Observation, String> {
        let target = self.resolve_target(None, device, key)?;
        let actor = target
            .as_ref()
            .and_then(super::delivery::Target::actor)
            .ok_or("agent_unavailable")?;
        self.delivery_observations
            .values()
            .find(|observation| observation.actor.same_identity(actor))
            .ok_or_else(|| "agent_unavailable".to_owned())
    }

    /// The checkout row's Set purpose for the checkout the command ran in:
    /// `folder`, the root of the Git checkout it ran in, names another
    /// checkout of the caller's project, so a worktree the caller made is the
    /// one that shows it, never the caller's own (refused while Hide lists no
    /// checkout there); none names the caller's own. A device checkout's
    /// purpose goes to its owner workspace, this machine's to its
    /// authoritative session space and its branch description, as the row
    /// writes them.
    fn purpose_step(
        &self,
        device: &str,
        checkout_id: &str,
        folder: Option<&str>,
        purpose: String,
    ) -> Result<Step, String> {
        let local = self.node == device;
        let workspaces = if local {
            self.snapshot.navigator.workspaces.as_slice()
        } else {
            self.snapshot
                .status
                .remote
                .iter()
                .find(|remote| remote.target_id == device)
                .and_then(|remote| remote.session.as_ref())
                .map_or(&[][..], |session| session.workspaces.as_slice())
        };
        let (workspace, own) = workspaces
            .iter()
            .find_map(|workspace| {
                let checkout = workspace
                    .checkouts
                    .iter()
                    .find(|checkout| checkout.id == checkout_id)?;
                Some((workspace, checkout))
            })
            .ok_or("purpose_no_workspace")?;
        let names = |path: &str| crate::workspace::comparison_by_names(std::path::Path::new(path));
        let checkout = match folder.map(names) {
            Some(folder) if folder != names(&own.path) => workspace
                .checkouts
                .iter()
                .find(|checkout| names(&checkout.path) == folder)
                .ok_or("purpose_checkout_unlisted")?,
            _ => own,
        };
        let (branch, session_workspace_id) = if local {
            (
                checkout.branch.clone(),
                authoritative_session_space(&self.last_session_spaces, workspace, &checkout.path)
                    .map(|space| space.id.clone()),
            )
        } else {
            (None, checkout.owner_workspace_id.clone())
        };
        if branch.is_none() && session_workspace_id.is_none() {
            return Err("purpose_no_workspace".into());
        }
        let git = if local {
            Some(self.live.as_ref().ok_or("engine_unavailable")?.node.clone())
        } else {
            None
        };
        Ok(Step::Purpose {
            request: crate::worktree_control::PurposeTaskRequest {
                id: 0,
                checkout_id: checkout.id.clone(),
                repository_root: workspace.path.clone(),
                branch,
                session_workspace_id,
                purpose,
            },
            path: checkout.path.clone(),
            git,
            remote_target_id: (!local).then(|| device.to_owned()),
        })
    }
}

#[cfg(test)]
pub(in crate::runtime) mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::sidebar::SessionSnapshotPayload;
    use crate::workspace_control::Query;

    const NODE: &str = crate::node::TEST_NODE;

    /// The delivery fixture's checkout with its panes `sender` and
    /// `recipient` hosting `writer` and `reader`, with `twin` a pane `third`
    /// hosting another `writer`, and this machine's engine, which no
    /// admission calls.
    fn fixture(
        twin: bool,
    ) -> (
        Runtime,
        Context,
        tempfile::TempDir,
        Arc<crate::engine::fake::FakeEngine<'static>>,
    ) {
        fixture_answering(twin, |method, _| {
            panic!("admission calls no engine method, got {method}")
        })
    }

    /// The fixture, its engine answering with `respond`.
    fn fixture_answering(
        twin: bool,
        respond: impl FnMut(&'static str, &serde_json::Value) -> crate::engine::fake::Reply
        + Send
        + 'static,
    ) -> (
        Runtime,
        Context,
        tempfile::TempDir,
        Arc<crate::engine::fake::FakeEngine<'static>>,
    ) {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = crate::runtime::delivery::tests::fixture(root.path());
        let mut runtime = Arc::try_unwrap(runtime)
            .ok()
            .expect("one owner")
            .into_inner()
            .unwrap();
        let mut agents = vec![
            json!({"id":"writer","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"}),
            json!({"id":"reader","pane_id":"recipient","agent":"codex","agent_status":"idle","state_change_seq":1,"lineage_session":"recipient-session"}),
        ];
        if twin {
            agents.push(json!({"id":"writer","pane_id":"third","agent":"codex","agent_status":"idle","state_change_seq":1,"lineage_session":"third-session"}));
        }
        let payload: SessionSnapshotPayload =
            serde_json::from_value(json!({ "agents": agents })).unwrap();
        runtime.observe_delivery_laid(NODE, &payload, None, None);
        let fake = crate::engine::fake::FakeEngine::start(respond);
        runtime.live = Some(fake.live());
        let context = runtime
            .workspace_control_query(NODE, "sender", Query::Info)
            .unwrap()
            .context;
        (runtime, context, root, fake)
    }

    fn read(
        runtime: &Runtime,
        context: &Context,
        command: PaneCommand,
    ) -> Result<(String, String), String> {
        match runtime
            .prepare_pane_command(NODE, "sender", context, command)?
            .step
        {
            Step::Read { pane, raw, .. } | Step::ReadScreen { pane, raw } => Ok((pane, raw)),
            _ => panic!("a read"),
        }
    }

    fn agent(key: &str) -> PaneCommand {
        PaneCommand::AgentRead {
            agent: key.into(),
            lines: 10,
        }
    }

    #[test]
    fn a_screen_read_preserves_styles_rows_and_truncation_without_sending_input() {
        let screen = "\u{1b}[31mred\u{1b}[0m\r\n  next row";
        let (runtime, context, _root, _fake) = fixture_answering(false, move |method, params| {
            assert_eq!(method, "read_screen");
            assert_eq!(params["pane"], "recipient");
            crate::engine::fake::reply(crate::engine::PaneText {
                text: screen.to_owned(),
                truncated: true,
            })
        });
        let result = runtime
            .prepare_pane_command(
                NODE,
                "sender",
                &context,
                PaneCommand::ReadScreen {
                    pane: "recipient".into(),
                },
            )
            .unwrap()
            .run()
            .unwrap();
        // A cut screen may have lost the agent's input box, so who put any
        // text there cannot be told.
        assert_eq!(
            result,
            json!({"pane": "recipient", "text": screen, "truncated": true,
                "input": {"author": "unknown", "text": null}})
        );
    }

    /// Thread 10, 2026-12-04: Hide Bot read a Claude Code pane and told the
    /// operator the dim suggestion in its input box was their unsent words.
    /// A read says whose the box's text is by the agent's composer
    /// declaration: the suggestion as the agent's, typed text as typed, and
    /// nothing for a pane that runs no agent Hide observes; `text` stays the
    /// pane's text as before.
    #[test]
    fn a_read_says_the_input_box_shows_the_agents_suggestion_or_typed_text() {
        // Tab takes the suggestion without changing a single character.
        let suggested = include_str!(
            "../../../hide-agent-adapter/tests/fixtures/composer/claude-2.1.332-suggest-0-suggested.ansi"
        );
        let taken = include_str!(
            "../../../hide-agent-adapter/tests/fixtures/composer/claude-2.1.332-suggest-6-taken.ansi"
        );
        let mut screens = [suggested, suggested, taken].into_iter();
        let text = "❯ CI 결과 알려줘";
        let (mut runtime, context, _root, _fake) =
            fixture_answering(false, move |method, args| match method {
                "read_pane_with_screen" => crate::engine::fake::reply((
                    crate::engine::PaneText {
                        text: text.into(),
                        truncated: false,
                    },
                    Some(screens.next().unwrap().to_owned()),
                )),
                "read_pane" if args["pane"] == "w1:p9" => {
                    crate::engine::fake::reply(crate::engine::PaneText {
                        text: "shell output".into(),
                        truncated: false,
                    })
                }
                other => panic!("a read reads, got {other}"),
            });
        runtime
            .delivery_observations
            .get_mut("recipient")
            .unwrap()
            .actor
            .kind = "claude".into();
        let run = |command: PaneCommand| {
            runtime
                .prepare_pane_command(NODE, "sender", &context, command)
                .unwrap()
                .run()
                .unwrap()
        };
        let pane_read = || PaneCommand::Read {
            pane: "recipient".into(),
            lines: 10,
        };
        let read = run(pane_read());
        assert_eq!(read["text"], text);
        assert_eq!(
            read["input"],
            json!({"author": "suggestion", "text": "CI 결과 알려줘"})
        );
        assert_eq!(run(agent("reader"))["input"], read["input"]);
        let taken = run(pane_read());
        assert_eq!(taken["text"], read["text"]);
        assert_eq!(
            taken["input"],
            json!({"author": "typed", "text": "CI 결과 알려줘"})
        );
        let shell = run(PaneCommand::Read {
            pane: "w1:p9".into(),
            lines: 10,
        });
        assert_eq!(shell.get("input"), None, "a pane with no agent");
    }

    #[test]
    fn a_timed_out_or_legacy_combined_read_keeps_the_plain_body() {
        let mut responses = [true, false].into_iter();
        let body = |text: &str| crate::engine::PaneText {
            text: text.into(),
            truncated: true,
        };
        let (runtime, context, _root, _fake) =
            fixture_answering(false, move |method, _| match method {
                "read_pane_with_screen" if responses.next().unwrap() => {
                    crate::engine::fake::unanswered(
                        "the linked device did not answer by the deadline",
                    )
                }
                "read_pane_with_screen" => crate::engine::fake::reply((
                    body("old node's plain body"),
                    Option::<String>::None,
                )),
                "read_pane" => {
                    crate::engine::fake::reply(body("plain terminal body after timeout"))
                }
                other => panic!("unexpected call {other}"),
            });
        for text in ["plain terminal body after timeout", "old node's plain body"] {
            let answer = runtime
                .prepare_pane_command(NODE, "sender", &context, agent("reader"))
                .unwrap()
                .run()
                .unwrap();
            assert_eq!(
                answer,
                json!({
                    "pane": "recipient", "text": text, "truncated": true,
                    "input": {"author": "unknown", "text": null},
                })
            );
        }
    }

    #[test]
    fn a_refused_screen_read_is_an_error_not_an_empty_screen() {
        let (runtime, context, _root, _fake) = fixture_answering(false, |method, _| {
            assert_eq!(method, "read_screen");
            crate::engine::fake::refused("pane_not_found", "gone")
        });
        assert_eq!(
            runtime
                .prepare_pane_command(
                    NODE,
                    "sender",
                    &context,
                    PaneCommand::ReadScreen {
                        pane: "recipient".into()
                    },
                )
                .unwrap()
                .run(),
            Err("pane_unavailable".into())
        );
    }

    /// The routes of a host whose guest's tap takes input or does not.
    #[derive(Default)]
    pub(in crate::runtime) struct GuestRoutes {
        pub(in crate::runtime) tap_connected: bool,
        /// The tap's write fails after the permit came.
        pub(in crate::runtime) write_fails: bool,
        pub(in crate::runtime) typed: std::sync::Mutex<Vec<(String, Vec<u8>)>>,
        /// Each prompt handed to the tap: the pane, the agent and the text.
        pub(in crate::runtime) prompted: std::sync::Mutex<Vec<(String, String, Vec<u8>)>>,
    }

    impl hide_node_link::terminal::TerminalNode for GuestRoutes {
        fn control(&self, _control: hide_node_link::terminal::TerminalControl) {}
        fn input_permit(
            &self,
            _pane: &str,
            _bytes: usize,
            reply: hide_node_link::terminal::InputPermitReply,
        ) {
            reply(if self.tap_connected {
                Ok(())
            } else {
                Err(hide_node_link::terminal::InputPermitError::Unavailable)
            });
        }
        fn type_into(
            &self,
            target: hide_node_link::terminal::KeyTarget,
            input: hide_node_link::terminal::ScreenInput,
            _at: u64,
        ) {
            let hide_node_link::terminal::ScreenInput::Keys(bytes) = input else {
                unreachable!("a pane command types into a guest's pane and never pastes there");
            };
            if let hide_node_link::terminal::KeyTarget::Pane(pane) = target {
                self.typed.lock().unwrap().push((pane, bytes));
            }
        }
        fn type_prompt(&self, pane: &str, agent: &str, text: Vec<u8>) -> bool {
            if self.write_fails {
                return false;
            }
            self.prompted
                .lock()
                .unwrap()
                .push((pane.to_owned(), agent.to_owned(), text));
            true
        }
        fn view(&self, _pane: &str, _size: hide_node_link::terminal::GridSize, _new: bool) {}
        fn redraw(&self, _pane: &str) {}
    }

    impl hide_node_link::terminal::TerminalRoutes for GuestRoutes {
        fn install_device(
            &self,
            _device: &str,
            _node: Arc<dyn hide_node_link::terminal::TerminalNode>,
        ) {
        }
        fn remove_device(&self, _device: &str) {}
        fn terminals_unstarted(&self, _device: &str, _reason: &str) {}
        fn keyboard_moved(&self) {}
        fn typed_since_move(&self, _: &str) -> bool {
            true
        }
    }

    /// PRD device-connect-iroh D-77 (5), B10: a guest's pane on this machine
    /// is typed into through the guest's tap and is no pane the core reads.
    /// Text with its Enter goes as one prompt for the agent the guest's core
    /// told, which the guest's node types with the prompt's gap
    /// (with-hide/hide issue 3903); text or Enter alone goes as keys.
    #[test]
    fn a_guests_pane_takes_text_and_enter_through_its_tap_and_no_read_key_or_paste() {
        use crate::engine::keys::PaneKey;
        const PANE: &str = "guest:macbook:pane:w1:p1";
        let send =
            |text: Option<&str>, keys: Vec<PaneKey>, enter: bool, paste: bool| PaneCommand::Send {
                pane: PANE.into(),
                text: text.map(str::to_owned),
                keys,
                enter,
                paste,
            };
        let (mut runtime, context, _root, _fake) = fixture(false);
        let refused = |runtime: &Runtime, command: PaneCommand| {
            runtime
                .prepare_pane_command(NODE, "sender", &context, command)
                .err()
        };
        assert_eq!(
            refused(&runtime, send(Some("ls"), Vec::new(), true, false)).as_deref(),
            Some("pane_unavailable"),
            "a guest pane this machine does not list"
        );

        runtime.snapshot.navigator.guest_panes = vec![crate::guest_panes::GuestPanes {
            device_id: "macbook".into(),
            key: "cd".repeat(32),
            panes: vec![crate::guest_panes::GuestPane {
                folder: None,
                name: None,
                branch: None,
                mark: None,
                agent: Some("codex".into()),
                id: PANE.into(),
                pane: "w1:p1".into(),
                since_unix_ms: 1,
            }],
        }];
        let routes = Arc::new(GuestRoutes {
            tap_connected: true,
            ..GuestRoutes::default()
        });
        runtime.terminals = Arc::clone(&routes) as _;
        for (command, code) in [
            (
                PaneCommand::Read {
                    pane: PANE.into(),
                    lines: 10,
                },
                "guest_pane_read",
            ),
            (
                PaneCommand::ReadScreen { pane: PANE.into() },
                "guest_pane_read",
            ),
            (
                send(Some("ls"), vec![PaneKey::Up], false, false),
                "guest_pane_keys",
            ),
            (
                send(Some("a\nb"), Vec::new(), false, true),
                "paste_unsupported",
            ),
        ] {
            assert_eq!(refused(&runtime, command).as_deref(), Some(code));
        }
        assert!(routes.typed.lock().unwrap().is_empty());

        let sends = |runtime: &Runtime, text: Option<&str>, enter: bool| {
            runtime
                .prepare_pane_command(
                    NODE,
                    "sender",
                    &context,
                    send(text, Vec::new(), enter, false),
                )
                .unwrap()
                .run()
        };
        assert_eq!(
            sends(&runtime, Some("ls"), true),
            Ok(json!({"pane": PANE, "text_sent": true, "keys_sent": [], "enter_sent": true}))
        );
        assert_eq!(
            routes.prompted.lock().unwrap().as_slice(),
            [(PANE.to_owned(), "codex".to_owned(), b"ls".to_vec())],
            "the text and its Enter, one prompt for the pane's agent"
        );
        assert!(routes.typed.lock().unwrap().is_empty());
        assert_eq!(
            sends(&runtime, Some("ls"), false),
            Ok(json!({"pane": PANE, "text_sent": true, "keys_sent": [], "enter_sent": false}))
        );
        assert_eq!(
            sends(&runtime, None, true),
            Ok(json!({"pane": PANE, "text_sent": false, "keys_sent": [], "enter_sent": true}))
        );
        assert_eq!(
            routes.typed.lock().unwrap().as_slice(),
            [
                (PANE.to_owned(), b"ls".to_vec()),
                (PANE.to_owned(), b"\r".to_vec())
            ],
            "text or Enter alone, as keys"
        );
        assert_eq!(routes.prompted.lock().unwrap().len(), 1);

        // The tap's write failed after the permit came: the send says
        // nothing was handed over.
        let failing = Arc::new(GuestRoutes {
            tap_connected: true,
            write_fails: true,
            ..GuestRoutes::default()
        });
        runtime.terminals = Arc::clone(&failing) as _;
        assert_eq!(
            sends(&runtime, Some("ls"), true),
            Err("pane_unavailable".into())
        );

        // The guest's node is not there to take it: nothing is typed and
        // the send says so.
        let away = Arc::new(GuestRoutes::default());
        runtime.terminals = Arc::clone(&away) as _;
        assert_eq!(
            runtime
                .prepare_pane_command(
                    NODE,
                    "sender",
                    &context,
                    send(Some("ls"), Vec::new(), true, false),
                )
                .unwrap()
                .run(),
            Err("pane_unavailable".into())
        );
        assert!(away.typed.lock().unwrap().is_empty());
        assert!(away.prompted.lock().unwrap().is_empty());
    }

    /// A send counts as input routed to the agent's pane, the answer that
    /// lets typed input be typed again (`delivery::typed`), only once its
    /// text reached the pane: a refused write arms nothing.
    #[test]
    fn a_send_counts_as_input_only_once_its_text_reached_the_pane() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let refuse = Arc::new(AtomicBool::new(true));
        let refusing = refuse.clone();
        let (runtime, context, _root, _fake) =
            fixture_answering(false, move |method, _| match method {
                // No composer to read, as on a trust screen: the send goes on.
                "read_screen" => crate::engine::fake::refused("pane_not_found", "no screen"),
                "send_text" if refusing.load(Ordering::SeqCst) => {
                    crate::engine::fake::refused("pane_not_found", "gone")
                }
                "send_text" => crate::engine::fake::reply(()),
                other => panic!("a send calls only send_text, got {other}"),
            });
        let runtime = Arc::new(std::sync::Mutex::new(runtime));
        let send = || {
            let mut prepared = runtime
                .lock()
                .unwrap()
                .prepare_pane_command(
                    NODE,
                    "sender",
                    &context,
                    PaneCommand::Send {
                        pane: "recipient".into(),
                        text: Some("y".into()),
                        keys: Vec::new(),
                        enter: false,
                        paste: false,
                    },
                )
                .unwrap();
            prepared.runtime = Arc::downgrade(&runtime);
            prepared
        };
        // The pane's input generation, not its input time: the fixture's
        // observation and a fast send can read the same millisecond.
        let input = || runtime.lock().unwrap().input_fence("recipient").unwrap();
        let before = input();
        assert_eq!(send().run(), Err("pane_unavailable".into()));
        assert_eq!(input(), before, "a refused write is no input");
        refuse.store(false, Ordering::SeqCst);
        assert!(send().run().is_ok());
        assert_eq!(input(), before + 1, "a completed write is one input");
    }

    /// How the fixture's engine answers a send: the screen a composer read
    /// gets, and which input methods refuse. Every call is recorded.
    #[derive(Default)]
    struct SendEngine {
        screen: Option<&'static str>,
        refuse: Vec<&'static str>,
        /// Methods taken and never answered, a lost reply.
        lose: Vec<&'static str>,
        /// A method during which a person types into `pane` of the runtime,
        /// before its answer.
        typed_during: Option<(
            &'static str,
            &'static str,
            std::sync::Weak<std::sync::Mutex<Runtime>>,
        )>,
        calls: Vec<(String, serde_json::Value)>,
    }

    /// The fixture with an engine answering by `send_engine`, behind the runtime's
    /// mutex as the daemon holds it.
    fn send_fixture(
        send_engine: Arc<std::sync::Mutex<SendEngine>>,
    ) -> (
        Arc<std::sync::Mutex<Runtime>>,
        Context,
        tempfile::TempDir,
        Arc<crate::engine::fake::FakeEngine<'static>>,
    ) {
        let (runtime, context, root, fake) = fixture_answering(false, send_answers(send_engine));
        (
            Arc::new(std::sync::Mutex::new(runtime)),
            context,
            root,
            fake,
        )
    }

    /// How the fake engine answers by `send_engine`.
    fn send_answers(
        send_engine: Arc<std::sync::Mutex<SendEngine>>,
    ) -> impl FnMut(&'static str, &serde_json::Value) -> crate::engine::fake::Reply + Send + 'static
    {
        move |method, params| {
            let mut send_engine = send_engine.lock().unwrap();
            send_engine.calls.push((method.to_owned(), params.clone()));
            if let Some((during, pane, runtime)) = &send_engine.typed_during
                && *during == method
                && let Some(runtime) = runtime.upgrade()
            {
                runtime
                    .lock()
                    .unwrap()
                    .note_delivery_key_at(pane, crate::runtime::unix_milliseconds());
            }
            if send_engine.lose.contains(&method) {
                return crate::engine::fake::unanswered("the reply was lost");
            }
            if send_engine.refuse.contains(&method) {
                return crate::engine::fake::refused("pane_not_found", "refused");
            }
            match method {
                "read_screen" => match send_engine.screen {
                    Some(text) => crate::engine::fake::reply(crate::engine::PaneText {
                        text: text.to_owned(),
                        truncated: false,
                    }),
                    None => crate::engine::fake::refused("pane_not_found", "no screen"),
                },
                "send_text" | "press_pane_keys" | "paste_text" | "send_text_then_keys" => {
                    crate::engine::fake::reply(())
                }
                other => panic!("a send reads the composer and writes input, got {other}"),
            }
        }
    }

    fn send(
        runtime: &Arc<std::sync::Mutex<Runtime>>,
        context: &Context,
        pane: &str,
        text: Option<&str>,
        keys: &[crate::engine::keys::PaneKey],
        enter: bool,
        paste: bool,
    ) -> Result<serde_json::Value, String> {
        let mut prepared = runtime.lock().unwrap().prepare_pane_command(
            NODE,
            "sender",
            context,
            PaneCommand::Send {
                pane: pane.into(),
                text: text.map(str::to_owned),
                keys: keys.to_vec(),
                enter,
                paste,
            },
        )?;
        prepared.runtime = Arc::downgrade(runtime);
        prepared.run()
    }

    fn input_at(runtime: &Arc<std::sync::Mutex<Runtime>>) -> u64 {
        runtime.lock().unwrap().delivery_observations["recipient"].last_input_at_unix_ms
    }

    fn written(
        send_engine: &Arc<std::sync::Mutex<SendEngine>>,
    ) -> Vec<(String, serde_json::Value)> {
        send_engine
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|(method, _)| method != "read_screen")
            .cloned()
            .collect()
    }

    /// The text goes in first, then the keys in order with Enter last, as
    /// one submission whose keys wait the prompt's gap behind the text (an
    /// agent that reads fast keys as a paste, as Codex 0.174 and later do,
    /// would take an Enter right behind them as a line break), and the
    /// answer says what the engine took.
    #[test]
    fn a_send_types_the_text_then_presses_the_keys_and_enter_and_says_what_landed() {
        use crate::engine::keys::PaneKey;
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine::default()));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        let answer = send(
            &runtime,
            &context,
            "recipient",
            Some("2"),
            &[PaneKey::Down, PaneKey::Esc],
            true,
            false,
        )
        .unwrap();
        assert_eq!(
            answer,
            json!({"pane":"recipient","text_sent":true,"keys_sent":["down","esc"],"enter_sent":true})
        );
        assert_eq!(
            written(&send_engine),
            vec![(
                "send_text_then_keys".to_owned(),
                json!({"pane": "recipient","text":"2","paste":false,"keys":["down","esc","enter"]})
            )]
        );
    }

    /// Marks a person's input in the fixture's `recipient` after its last
    /// submission, the core's rule for a draft that may stand there.
    fn person_typed(runtime: &Arc<std::sync::Mutex<Runtime>>) {
        let mut runtime = runtime.lock().unwrap();
        let observation = runtime.delivery_observations.get_mut("recipient").unwrap();
        observation.last_submit_at_unix_ms = 1;
        observation.turn_started(1);
        observation.last_input_at_unix_ms = 2;
    }

    /// A person's draft refuses the send by the two rules a held letter
    /// waits on, before anything is written: input since the last
    /// submission, and text the composer reads now.
    #[test]
    fn a_draft_in_the_composer_refuses_a_send_before_any_write() {
        use crate::engine::keys::PaneKey;
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine {
            screen: Some(include_str!(
                "../../../hide-agent-adapter/tests/fixtures/composer/codex-1-typed.ansi"
            )),
            ..SendEngine::default()
        }));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        person_typed(&runtime);
        let before = input_at(&runtime);
        assert_eq!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Esc],
                false,
                false
            ),
            Err("composer_not_empty".into())
        );
        assert!(written(&send_engine).is_empty());
        assert_eq!(input_at(&runtime), before);
        send_engine.lock().unwrap().screen = Some(include_str!(
            "../../../hide-agent-adapter/tests/fixtures/composer/codex-0-empty.ansi"
        ));
        assert!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Esc],
                false,
                false
            )
            .is_ok()
        );
        send_engine.lock().unwrap().screen = None;
        assert!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Enter],
                false,
                false
            )
            .is_ok()
        );
    }

    /// Codex 0.166's hooks review, the screen of the 2026-10-31 incident,
    /// draws its list cursor `›` where its composer prompt would be, so it
    /// reads as text; with no input since the last submission no person's
    /// draft can stand there, and the key that answers it goes through.
    #[test]
    fn a_screen_no_person_typed_into_takes_the_keys_that_answer_it() {
        use crate::engine::keys::PaneKey;
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine {
            screen: Some(include_str!(
                "../../../hide-agent-adapter/tests/fixtures/composer/codex-0.166-hooks-review.ansi"
            )),
            ..SendEngine::default()
        }));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        assert!(!runtime.lock().unwrap().person_draft("recipient"));
        assert_eq!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Esc],
                false,
                false
            )
            .unwrap()["keys_sent"],
            json!(["esc"])
        );
        assert_eq!(
            written(&send_engine),
            vec![(
                "press_pane_keys".to_owned(),
                json!({"pane": "recipient","keys":["esc"]})
            )]
        );
    }

    /// Text a send left in the composer is its sender's own: the sender's
    /// next keys, such as the Enter an agent's command popup did not take,
    /// go through, and a key a person types after it holds the next send.
    #[test]
    fn a_senders_own_text_is_no_draft_until_a_person_types_after_it() {
        use crate::engine::keys::PaneKey;
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine {
            screen: Some(include_str!(
                "../../../hide-agent-adapter/tests/fixtures/composer/codex-1-typed.ansi"
            )),
            ..SendEngine::default()
        }));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        assert!(
            send(
                &runtime,
                &context,
                "recipient",
                Some("/hooks"),
                &[],
                false,
                false
            )
            .is_ok()
        );
        assert!(!runtime.lock().unwrap().person_draft("recipient"));
        assert!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Enter],
                false,
                false
            )
            .is_ok()
        );
        let typed = input_at(&runtime) + 1;
        runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", typed);
        assert_eq!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Enter],
                false,
                false
            ),
            Err("composer_not_empty".into())
        );
    }

    /// A send that fails before anything lands notes no input.
    #[test]
    fn a_refused_send_is_no_input() {
        use crate::engine::keys::PaneKey;
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine {
            refuse: vec!["press_pane_keys"],
            ..SendEngine::default()
        }));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        let before = input_at(&runtime);
        assert_eq!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Esc],
                false,
                false
            ),
            Err("pane_unavailable".into())
        );
        assert_eq!(input_at(&runtime), before, "a refused key is no input");
    }

    /// The parent of a child whose brief is unconfirmed, with a fake engine
    /// answering by `send_engine`: the brief was typed at `BRIEF_AT`, the child's
    /// state moved right after, and it was judged unconfirmed with nobody
    /// having answered the child's screen, so only an answer lets it be
    /// typed again.
    fn unconfirmed_brief(
        send_engine: Arc<std::sync::Mutex<SendEngine>>,
    ) -> (
        Arc<std::sync::Mutex<Runtime>>,
        Context,
        tempfile::TempDir,
        Arc<crate::engine::fake::FakeEngine<'static>>,
    ) {
        use crate::delivery::typed::{RECORD_WAIT_MS, REREAD_WAIT_MS};
        const BRIEF_AT: u64 = 100_000;
        let (root, mut runtime, _) = crate::runtime::typed_input::tests::spawned(false, BRIEF_AT);
        crate::runtime::typed_input::tests::child_reads(&mut runtime, "idle", None, BRIEF_AT + 1);
        let fake = crate::engine::fake::FakeEngine::start(send_answers(send_engine));
        runtime.live = Some(fake.live());
        let asked = BRIEF_AT + 1 + RECORD_WAIT_MS;
        runtime.typed_input_work(asked);
        runtime.take_session_rereads();
        let work = runtime.typed_input_work(asked + REREAD_WAIT_MS);
        assert_eq!(
            work[0].resubmit.as_ref().map(|resubmit| resubmit.retype),
            Some(false)
        );
        let context = runtime
            .workspace_control_query(NODE, "sender", Query::Info)
            .unwrap()
            .context;
        (
            Arc::new(std::sync::Mutex::new(runtime)),
            context,
            root,
            fake,
        )
    }

    /// Whether the child's screen counts as answered once input is quiet,
    /// the condition the brief is typed again on (`typed::retype_due`).
    fn screen_answered(runtime: &Arc<std::sync::Mutex<Runtime>>) -> Option<bool> {
        let quiet = crate::runtime::unix_milliseconds() + crate::delivery::INPUT_QUIET_MS;
        runtime.lock().unwrap().typed_input_work(quiet)[0]
            .resubmit
            .as_ref()
            .map(|resubmit| resubmit.retype)
    }

    /// A send whose text and keys were refused, or whose reply was lost,
    /// answered nothing: the parent's unconfirmed brief is not typed again
    /// for it, and a lost reply says nothing is known to have landed. The
    /// same send landing whole is the answer that lets the brief be typed
    /// again.
    #[test]
    fn only_a_send_that_landed_whole_lets_an_unconfirmed_brief_be_typed_again() {
        use crate::engine::keys::PaneKey;
        for (send_engine, code) in [
            (
                SendEngine {
                    refuse: vec!["send_text_then_keys"],
                    ..SendEngine::default()
                },
                "pane_unavailable",
            ),
            (
                SendEngine {
                    lose: vec!["send_text_then_keys"],
                    ..SendEngine::default()
                },
                "send_unconfirmed",
            ),
        ] {
            let send_engine = Arc::new(std::sync::Mutex::new(send_engine));
            let (runtime, context, _root, _fake) = unconfirmed_brief(send_engine.clone());
            let refused = send(
                &runtime,
                &context,
                "child",
                Some("t"),
                &[PaneKey::Esc],
                false,
                false,
            )
            .unwrap_err();
            let (refusal, sent) = crate::coordination::split_refusal(&refused);
            assert_eq!(refusal, code);
            if let Some(sent) = sent {
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(sent).unwrap(),
                    json!({"text_sent": false, "keys_sent": [], "enter_sent": false}),
                    "{code}: nothing is known to have landed"
                );
            }
            assert_eq!(
                screen_answered(&runtime),
                Some(false),
                "{code}: nothing answered"
            );
            send_engine.lock().unwrap().refuse.clear();
            send_engine.lock().unwrap().lose.clear();
            send(
                &runtime,
                &context,
                "child",
                None,
                &[PaneKey::Esc],
                false,
                false,
            )
            .unwrap();
            assert_eq!(
                screen_answered(&runtime),
                Some(true),
                "{code}: a whole send answers"
            );
        }
    }

    /// A person who types while a send of text and keys is on its way keeps
    /// their input: the send's text and keys go as one submission, which the
    /// pane's node writes whole before the person's keys, and the person's
    /// input stays a draft the next send is held by.
    #[test]
    fn a_person_typing_during_a_send_keeps_their_draft_and_holds_the_next_send() {
        use crate::engine::keys::PaneKey;
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine {
            screen: Some(include_str!(
                "../../../hide-agent-adapter/tests/fixtures/composer/codex-1-typed.ansi"
            )),
            ..SendEngine::default()
        }));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        {
            let mut runtime = runtime.lock().unwrap();
            let observation = runtime.delivery_observations.get_mut("recipient").unwrap();
            observation.last_submit_at_unix_ms = 1;
            observation.turn_started(1);
            observation.last_input_at_unix_ms = 1;
        }
        send_engine.lock().unwrap().typed_during =
            Some(("send_text_then_keys", "recipient", Arc::downgrade(&runtime)));
        let sent = send(
            &runtime,
            &context,
            "recipient",
            Some("y"),
            &[PaneKey::Down],
            true,
            false,
        )
        .unwrap();
        assert_eq!(
            sent,
            json!({"pane":"recipient","text_sent":true,"keys_sent":["down"],"enter_sent":true})
        );
        assert_eq!(
            written(&send_engine),
            vec![(
                "send_text_then_keys".to_owned(),
                json!({"pane": "recipient", "text": "y", "paste": false, "keys": ["down", "enter"]})
            )],
            "one submission"
        );
        assert!(runtime.lock().unwrap().person_draft("recipient"));
        send_engine.lock().unwrap().typed_during = None;
        assert_eq!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Enter],
                false,
                false
            ),
            Err("composer_not_empty".into())
        );
    }

    /// A paste goes in as one input with each line break a CR, only where
    /// the pane's agent is known to take one; a pane with no agent is
    /// refused before anything is asked.
    #[test]
    fn a_paste_goes_in_whole_only_where_its_agent_is_known_to_take_one() {
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine::default()));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        send(
            &runtime,
            &context,
            "recipient",
            Some("one\ntwo\r\nthree"),
            &[],
            false,
            true,
        )
        .unwrap();
        assert_eq!(
            written(&send_engine),
            vec![(
                "paste_text".to_owned(),
                json!({"pane": "recipient","text":"one\rtwo\rthree"})
            )]
        );
        send_engine.lock().unwrap().calls.clear();
        assert_eq!(
            send(
                &runtime,
                &context,
                "w7:p3",
                Some("one\ntwo"),
                &[],
                false,
                true
            ),
            Err("paste_unsupported".into())
        );
        assert!(send_engine.lock().unwrap().calls.is_empty());
    }

    /// The pane of an agent being put to sleep takes no send.
    #[test]
    fn a_pane_closed_to_input_takes_no_send() {
        use crate::engine::keys::PaneKey;
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine::default()));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        runtime.lock().unwrap().input_gate().close("recipient");
        assert_eq!(
            send(
                &runtime,
                &context,
                "recipient",
                None,
                &[PaneKey::Esc],
                false,
                false
            ),
            Err("pane_asleep".into())
        );
        assert!(send_engine.lock().unwrap().calls.is_empty());
    }

    /// Nothing an agent types starts an agent of a mission the operator
    /// stopped.
    #[test]
    fn an_agent_of_a_stopped_mission_takes_no_send() {
        let send_engine = Arc::new(std::sync::Mutex::new(SendEngine::default()));
        let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
        {
            let mut guard = runtime.lock().unwrap();
            let recipient = guard.delivery_observations["recipient"].actor.clone();
            guard.stopped_mission_for_test(&recipient);
        }
        assert_eq!(
            send(
                &runtime,
                &context,
                "recipient",
                Some("go on"),
                &[],
                true,
                false
            ),
            Err("pane_mission_stopped".into())
        );
        assert!(send_engine.lock().unwrap().calls.is_empty());
    }

    /// A send let in before the operator stopped the mission, which waited
    /// for its turn behind another, writes nothing after it.
    #[test]
    fn a_send_let_in_before_the_stop_writes_nothing_after_it() {
        use crate::engine::keys::PaneKey;
        for (text, keys) in [(Some("go on"), vec![]), (None, vec![PaneKey::Enter])] {
            let send_engine = Arc::new(std::sync::Mutex::new(SendEngine::default()));
            let (runtime, context, _root, _fake) = send_fixture(send_engine.clone());
            let mut prepared = {
                let mut guard = runtime.lock().unwrap();
                let prepared = guard
                    .prepare_pane_command(
                        NODE,
                        "sender",
                        &context,
                        PaneCommand::Send {
                            pane: "recipient".into(),
                            text: text.map(str::to_owned),
                            keys,
                            enter: false,
                            paste: false,
                        },
                    )
                    .unwrap();
                let recipient = guard.delivery_observations["recipient"].actor.clone();
                guard.stopped_mission_for_test(&recipient);
                prepared
            };
            prepared.runtime = Arc::downgrade(&runtime);
            assert_eq!(prepared.run(), Err("pane_mission_stopped".into()));
            assert!(written(&send_engine).is_empty(), "{text:?}");
        }
    }

    /// PRD engine-bundle-1 D-5, B2: an agent is named as a letter's target
    /// is, by its name, its registration id or its pane, and the answer names
    /// its pane as `hide pane send` takes it.
    #[test]
    fn an_agent_is_found_by_its_name_registration_or_pane_and_answers_with_its_pane() {
        let (mut runtime, context, _root, _fake) = fixture(false);
        assert_eq!(
            read(&runtime, &context, agent("reader")),
            Ok(("recipient".into(), "recipient".into()))
        );
        assert_eq!(
            read(&runtime, &context, agent("recipient")),
            Ok(("recipient".into(), "recipient".into()))
        );
        let actor = runtime.delivery_observations["recipient"].actor.clone();
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        ledger.agents.push(crate::coordination::AgentRecord {
            id: "agent-7".into(),
            name: Some("reviewer".into()),
            machine: NODE.into(),
            host_scope: "fixture-scope".into(),
            native_machine: "fixture-machine".into(),
            session: "recipient-session".into(),
            instance: "terminal-recipient".into(),
            pane: "recipient".into(),
            parent: None,
            origin: None,
            project: None,
            actor,
            ended: false,
            ended_explicitly: false,
            terminal_id: None,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        });
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        for key in ["agent-7", "reviewer"] {
            assert_eq!(
                read(&runtime, &context, agent(key)),
                Ok(("recipient".into(), "recipient".into())),
                "{key}"
            );
        }
        assert_eq!(
            read(&runtime, &context, agent("nobody")),
            Err("agent_unavailable".into())
        );
    }

    #[test]
    fn two_agents_of_one_name_are_ambiguous_rather_than_either() {
        let (runtime, context, _root, _fake) = fixture(true);
        assert_eq!(
            read(&runtime, &context, agent("writer")),
            Err("target_ambiguous".into())
        );
        // Each is still reached by its pane.
        assert_eq!(
            read(&runtime, &context, agent("third")).map(|(pane, _)| pane),
            Ok("third".into())
        );
    }

    /// A bare pane id is a pane of the caller's machine; one named in full
    /// is the named device's, whose engine it then needs, and an agent there
    /// is read through that device's engine too.
    #[test]
    fn a_pane_named_in_full_is_read_on_its_device_and_a_bare_one_on_the_callers() {
        let (mut runtime, context, _root, _fake) = fixture(false);
        let pane = |id: &str| PaneCommand::Read {
            pane: id.into(),
            lines: 10,
        };
        assert_eq!(
            read(&runtime, &context, pane("w7:p3")),
            Ok(("w7:p3".into(), "w7:p3".into()))
        );
        assert_eq!(
            read(&runtime, &context, pane("remote:studio:pane:w7:p3")).err(),
            Some("engine_unavailable".into()),
            "the device's engine, not this machine's"
        );
        assert_eq!(
            read(
                &runtime,
                &context,
                PaneCommand::ReadScreen {
                    pane: "w7:p3".into()
                }
            ),
            Ok(("w7:p3".into(), "w7:p3".into()))
        );
        assert_eq!(
            read(
                &runtime,
                &context,
                PaneCommand::ReadScreen {
                    pane: "remote:studio:pane:w7:p3".into()
                }
            )
            .err(),
            Some("engine_unavailable".into())
        );
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"far","pane_id":"w2:p1","agent":"codex","agent_status":"idle","state_change_seq":1,"lineage_session":"far-session"},
        ]}))
        .unwrap();
        runtime.observe_delivery_laid("studio", &payload, None, None);
        assert_eq!(
            read(&runtime, &context, agent("far")).err(),
            Some("engine_unavailable".into())
        );
    }

    /// The fixture's checkout with an engine workspace `w4` that holds its
    /// purpose, and a second worktree of its project, `/checkouts/fixture-wt`
    /// on branch `wt`, that no tab has opened.
    fn with_worktree(runtime: &mut Runtime) {
        let workspace = &mut runtime.snapshot.navigator.workspaces[0];
        workspace.session_workspace_ids = vec!["w4".into()];
        workspace.checkouts.push(crate::model::CheckoutSnapshot {
            id: "worktree".into(),
            workspace_id: "workspace".into(),
            path: "/checkouts/fixture-wt".into(),
            branch: Some("wt".into()),
            exists: true,
            ..Default::default()
        });
        runtime.last_session_spaces = vec![crate::workspace::SessionSpace {
            id: "w4".into(),
            label: "fixture".into(),
            cwds: vec!["/checkouts/fixture/src".into()],
            purpose: None,
            checkout: None,
            owner_mark: None,
        }];
    }

    fn purpose(text: &str, checkout: Option<&str>) -> PaneCommand {
        PaneCommand::Purpose {
            text: text.into(),
            checkout: checkout.map(str::to_owned),
        }
    }

    /// What a purpose resolved to: the write and the checkout's folder.
    fn purpose_target(
        runtime: &Runtime,
        context: &Context,
        command: PaneCommand,
    ) -> Result<(crate::worktree_control::PurposeTaskRequest, String), String> {
        match runtime
            .prepare_pane_command(NODE, "sender", context, command)?
            .step
        {
            Step::Purpose { request, path, .. } => Ok((request, path)),
            _ => panic!("a purpose"),
        }
    }

    /// The write for the checkout `checkout_id` on `branch` whose token is
    /// in `workspace`.
    fn write(
        checkout_id: &str,
        branch: Option<&str>,
        workspace: Option<&str>,
    ) -> crate::worktree_control::PurposeTaskRequest {
        crate::worktree_control::PurposeTaskRequest {
            id: 0,
            checkout_id: checkout_id.into(),
            repository_root: "/checkouts/fixture".into(),
            branch: branch.map(str::to_owned),
            session_workspace_id: workspace.map(str::to_owned),
            purpose: "fix the bell".into(),
        }
    }

    #[test]
    fn a_purpose_is_written_on_the_checkouts_engine_workspace_and_refused_without_one() {
        let (mut runtime, context, _root, _fake) = fixture(false);
        assert_eq!(
            purpose_target(&runtime, &context, purpose("  fix the bell  ", None)).err(),
            Some("purpose_no_workspace".into())
        );
        with_worktree(&mut runtime);
        assert_eq!(
            purpose_target(&runtime, &context, purpose("  fix the bell  ", None)),
            Ok((
                write("checkout", None, Some("w4")),
                "/checkouts/fixture".into()
            ))
        );
        // Run in the caller's own checkout, the folder names it too.
        assert_eq!(
            purpose_target(
                &runtime,
                &context,
                purpose("fix the bell", Some("/checkouts/fixture/"))
            )
            .map(|(request, _)| request.checkout_id),
            Ok("checkout".into())
        );
    }

    /// The bug this guards: run from the root checkout's pane after
    /// `cd <worktree>`, the purpose landed on the root checkout.
    #[test]
    fn a_purpose_run_in_another_worktree_of_the_project_names_that_worktree() {
        let (mut runtime, context, _root, _fake) = fixture(false);
        with_worktree(&mut runtime);
        assert_eq!(
            purpose_target(
                &runtime,
                &context,
                purpose("fix the bell", Some("/checkouts/fixture-wt"))
            ),
            Ok((
                write("worktree", Some("wt"), None),
                "/checkouts/fixture-wt".into()
            )),
            "its branch description holds it until a tab opens there"
        );
        for unlisted in ["/checkouts/fresh", "/checkouts/fixture/nested-wt"] {
            assert_eq!(
                purpose_target(&runtime, &context, purpose("fix", Some(unlisted))).err(),
                Some("purpose_checkout_unlisted".into()),
                "{unlisted} is never the caller's own checkout"
            );
        }
    }

    /// The write the command makes shows on the row at once, and an empty
    /// purpose clears the token it wrote.
    #[test]
    fn a_purpose_shows_on_its_row_and_an_empty_one_clears_it() {
        let written = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = written.clone();
        let (runtime, context, _root, _fake) = fixture_answering(false, move |method, params| {
            assert_eq!(method, "report_workspace_token");
            seen.lock().unwrap().push(params.clone());
            crate::engine::fake::reply(())
        });
        let runtime = Arc::new(std::sync::Mutex::new(runtime));
        with_worktree(&mut runtime.lock().unwrap());
        let run = |text: &str| {
            let mut prepared = runtime
                .lock()
                .unwrap()
                .prepare_pane_command(NODE, "sender", &context, purpose(text, None))
                .unwrap();
            prepared.runtime = Arc::downgrade(&runtime);
            prepared.run()
        };
        let shown = || {
            runtime.lock().unwrap().snapshot.navigator.workspaces[0].checkouts[0]
                .purpose
                .as_ref()
                .map(|purpose| purpose.text.clone())
        };
        assert_eq!(
            run("fix the bell"),
            Ok(json!({"checkout": "/checkouts/fixture", "purpose": "fix the bell"}))
        );
        assert_eq!(shown(), Some("fix the bell".into()));
        assert_eq!(
            run(""),
            Ok(json!({"checkout": "/checkouts/fixture", "purpose": ""}))
        );
        assert_eq!(shown(), None);
        assert_eq!(
            *written.lock().unwrap(),
            vec![
                json!({"workspace": "w4", "token": "purpose", "value": "fix the bell"}),
                json!({"workspace": "w4", "token": "purpose", "value": null}),
            ]
        );
    }

    #[test]
    fn a_caller_whose_checkout_moved_or_that_is_no_pane_is_refused() {
        let (runtime, context, _root, _fake) = fixture(false);
        let moved = Context {
            checkout_id: "another".into(),
            ..context.clone()
        };
        let command = || PaneCommand::Read {
            pane: "recipient".into(),
            lines: 10,
        };
        assert_eq!(
            runtime
                .prepare_pane_command(NODE, "sender", &moved, command())
                .err(),
            Some("caller_context_changed".into())
        );
        assert_eq!(
            runtime
                .prepare_pane_command(
                    NODE,
                    "checkout:key1:/checkouts/fixture",
                    &context,
                    command()
                )
                .err(),
            Some("pane_required".into())
        );
        // A pane the caller opens beside is its own, in its checkout.
        match runtime
            .prepare_pane_command(
                NODE,
                "sender",
                &context,
                PaneCommand::Open {
                    command: "npm test".into(),
                    focus: false,
                },
            )
            .unwrap()
            .step
        {
            Step::Open { caller, cwd, .. } => {
                assert_eq!(
                    (caller.as_str(), cwd.as_str()),
                    ("sender", "/checkouts/fixture")
                );
            }
            _ => panic!("an open"),
        }
    }
}
