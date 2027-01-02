//! `hide todo` (`docs/ui-behavior/task-board.md`, The command line): the
//! commands' way to what the board's own events do. It says who asks and
//! which to-do they mean, and every change goes through `todos.rs`, the store
//! and the two events the screen sends, so a command and a press are refused
//! alike and are on the board at once.

use serde_json::{Value, json};

use super::todos::{BOARD_OFF, HandOver, TodoId};
use super::*;
use crate::local_issues::{Criterion, Ender, Ending, IssueEdit, LocalIssue, NO_PROJECT, Said};
use crate::tasks::{TodoColumn, TodoSnapshot};
use crate::todos::{TodoCommand, TodoParts, TodoPlace};
use crate::workspace_control::{Caller, Context};

/// The word an id names `내 일` with.
const OWN: &str = "own";

/// Who runs a command.
enum Asker {
    /// The operator, at a terminal of their own.
    Operator,
    Agent {
        pane: String,
        agent: String,
    },
    Bot {
        name: String,
    },
}

impl Asker {
    fn ender(&self) -> Ender {
        match self {
            Self::Operator => Ender::Operator,
            Self::Agent { agent, .. } => Ender::Agent {
                agent: agent.clone(),
            },
            Self::Bot { name } => Ender::Bot { name: name.clone() },
        }
    }
}

/// A screen's code for a refusal, as the command line writes its codes.
fn code(screen: &str) -> String {
    match screen.strip_prefix("local_issue.") {
        Some("missing") => "todo_unknown".into(),
        Some("project_unknown") => "todo_project_unknown".into(),
        Some(code) => format!("todo_{code}"),
        None => screen.replace('.', "_"),
    }
}

fn store_code(error: crate::local_issues::LocalIssueError) -> String {
    code(&crate::model::CodedFailure::from(error).code)
}

impl Runtime {
    /// Runs `command` for the pane capability `caller` of `device`, whose
    /// place is `context`; the answer, and whether anything changed.
    pub(crate) fn todo_command(
        &mut self,
        device: &str,
        caller: &str,
        context: &Context,
        request_id: String,
        command: TodoCommand,
    ) -> Result<(Value, bool), String> {
        if self.snapshot.navigator.task_board.is_none() {
            return Err(BOARD_OFF.into());
        }
        if self.local_issues.is_err() {
            return Err("todo_store_unreadable".into());
        }
        let asker = self.todo_asker(device, caller)?;
        let now = unix_milliseconds();
        let id = match command {
            TodoCommand::List { place } => {
                let place = match place {
                    Some(place) => Some(self.todo_place(device, Some(place), context)?),
                    None => None,
                };
                return Ok((self.todo_list(place.as_ref()), false));
            }
            TodoCommand::Show { id } => {
                let id = self.named_todo(device, context, &asker, id)?;
                let changed = if self.hands(&id, &asker) {
                    self.read_todo(&id)
                } else {
                    Vec::new()
                };
                let mut answer = self.todo_answer(&id)?;
                if !changed.is_empty() {
                    // The read takes the change up, so the answer says there
                    // was one.
                    answer["todo"]["spec_changed"] = json!(true);
                    answer["todo"]["changed"] = json!(changed);
                    answer["todo"]["note"] = json!(crate::todos::READ_AGAIN);
                }
                return Ok((answer, !changed.is_empty()));
            }
            TodoCommand::Add {
                title,
                place,
                parts,
            } => {
                let (machine, path) = self.todo_place(device, place, context)?;
                let edit = todo_edit(None, &parts);
                let store = self
                    .local_issues
                    .as_mut()
                    .map_err(|_| "todo_store_unreadable")?;
                // Every part is judged before a record is made, so a refused
                // one leaves no to-do half written.
                crate::local_issues::LocalIssueStore::judge(&title, &edit).map_err(store_code)?;
                let number = store
                    .create(machine.as_deref(), &path, &title, "", now)
                    .map_err(store_code)?;
                let id = TodoId {
                    machine,
                    path,
                    number,
                };
                self.edit_todo(&id, &edit, None, now)
                    .map_err(|(failure, _)| code(&failure.code))?;
                self.persist_local_issues();
                self.refresh_issue_rows(id.machine.as_deref());
                id
            }
            TodoCommand::Edit {
                id,
                title,
                place,
                parts,
            } => {
                let id = self.named_todo(device, context, &asker, Some(id))?;
                if self.hands(&id, &asker) {
                    return Err("todo_operators_words".into());
                }
                let to = match place {
                    None => None,
                    Some(place) => {
                        let (machine, path) = self.todo_place(device, Some(place), context)?;
                        Some(self.place_workspace(machine.as_deref(), &path)?)
                    }
                };
                self.edit_todo(&id, &todo_edit(title, &parts), to.as_deref(), now)
                    .map_err(|(failure, _)| code(&failure.code))?
            }
            TodoCommand::Criterion { line } => {
                let id = self.named_todo(device, context, &asker, None)?;
                self.write_criterion(&id, &line, now)?;
                id
            }
            TodoCommand::Done { id, because } => {
                let id = self.named_todo(device, context, &asker, id)?;
                self.say_done(&id, &asker, because.as_deref(), now)?;
                id
            }
            TodoCommand::Reopen { id } => {
                let id = self.named_todo(device, context, &asker, Some(id))?;
                if !self.reopen_todo(&id, now) {
                    return Err("todo_open".into());
                }
                id
            }
            TodoCommand::Stop { id } => {
                let id = self.named_todo(device, context, &asker, Some(id))?;
                if self.hands(&id, &asker) {
                    return Err("todo_yours".into());
                }
                self.take_todo_back(&id)?;
                id
            }
            TodoCommand::Start {
                id,
                kind,
                profile,
                model,
                effort,
                brief,
                worktree,
            } => {
                let id = self.named_todo(device, context, &asker, Some(id))?;
                if self.hands(&id, &asker) {
                    return Err("todo_yours".into());
                }
                let hand = self.todo_hand(
                    &id, request_id, kind, profile, model, effort, brief, worktree,
                )?;
                self.hand_todo_over(&id, hand)
                    .map_err(|refused| code(&refused))?;
                id
            }
            TodoCommand::Tell { id } => {
                let id = self.named_todo(device, context, &asker, Some(id))?;
                self.tell_todo(&id)?;
                id
            }
        };
        self.refresh_todos();
        Ok((self.todo_answer(&id)?, true))
    }

    /// Who a command of `caller` is from: the agent whose pane it runs in,
    /// the bot whose seat it is, a connected program, or the operator.
    fn todo_asker(&self, device: &str, caller: &str) -> Result<Asker, String> {
        Ok(match Caller::parse(caller).proved() {
            Caller::Pane(pane) => {
                let pane = crate::address::named_pane_id(self.node.as_str(), device, pane);
                match self.session_rows().find(|row| row.pane_id == pane) {
                    Some(row) => Asker::Agent {
                        agent: row.agent_kind.clone(),
                        pane,
                    },
                    None => Asker::Operator,
                }
            }
            Caller::Desk { grant } => {
                let (bot, _) = self.desk_seat_bot(grant).ok_or("desk_not_running")?;
                Asker::Bot {
                    name: self.desk_bot_name(&bot).unwrap_or(bot),
                }
            }
            Caller::Access { connection, .. } if !crate::access::is_local(connection) => {
                let (name, _) = self.access_talker(connection).ok_or("access_revoked")?;
                Asker::Bot { name }
            }
            _ => Asker::Operator,
        })
    }

    /// Whether `asker` is the agent `id` was handed to and works on now.
    fn hands(&self, id: &TodoId, asker: &Asker) -> bool {
        matches!(asker, Asker::Agent { pane, .. } if self.todo_in(pane).as_ref() == Some(id))
    }

    /// The to-do a command means: the one `asker` was handed when it names
    /// none, the one an id as [`Self::todo_name`] prints it names, or a bare
    /// number that only one of the caller's project and `내 일` has.
    fn named_todo(
        &self,
        device: &str,
        context: &Context,
        asker: &Asker,
        name: Option<String>,
    ) -> Result<TodoId, String> {
        let Some(name) = name else {
            let own = match asker {
                Asker::Agent { pane, .. } => self.todo_in(pane),
                _ => None,
            };
            return own.ok_or_else(|| "todo_none_yours".into());
        };
        let places = match name.rsplit_once(':') {
            Some((place, _)) => vec![self.place_named(place.trim())?],
            None => {
                let mut places = vec![(None, NO_PROJECT.to_owned())];
                places.extend(self.todo_place(device, None, context).ok());
                places.dedup();
                places
            }
        };
        let number = name
            .rsplit_once(':')
            .map_or(name.as_str(), |(_, number)| number);
        let number = crate::local_issues::parse_id(number).ok_or("todo_unknown")?;
        let mut named = places
            .into_iter()
            .map(|(machine, path)| TodoId {
                machine,
                path,
                number,
            })
            .filter(|id| self.todo(id).is_some());
        match (named.next(), named.next()) {
            (Some(id), None) => Ok(id),
            (Some(_), Some(_)) => Err("todo_ambiguous".into()),
            (None, _) => Err("todo_unknown".into()),
        }
    }

    /// The place an id's first part names: `own`, a project by its name when
    /// no other has it, or by its folder.
    fn place_named(&self, place: &str) -> Result<(Option<String>, String), String> {
        let mut named = self
            .todo_projects()
            .filter(|project| self.place_name(project) == place)
            .map(|project| (self.project_machine(project), project.path.clone()));
        match (named.next(), named.next()) {
            (Some(place), None) => Ok(place),
            (Some(_), Some(_)) => Err("todo_ambiguous".into()),
            (None, _) if place == OWN => Ok((None, NO_PROJECT.to_owned())),
            (None, _) => Err("todo_unknown".into()),
        }
    }

    /// The projects whose to-dos this core keeps.
    fn todo_projects(&self) -> impl Iterator<Item = &WorkspaceSnapshot> {
        self.catalog_workspaces()
            .filter(|project| self.issue_project_ref(&project.id).is_some())
    }

    fn project_machine(&self, project: &WorkspaceSnapshot) -> Option<String> {
        (project.device_id != self.node.as_str()).then(|| project.device_id.clone())
    }

    /// How an id names `project`: by its name, or by its folder when another
    /// project or `내 일` has that name.
    fn place_name(&self, project: &WorkspaceSnapshot) -> String {
        let alone = project.label != OWN
            && self
                .todo_projects()
                .filter(|other| other.label == project.label)
                .count()
                == 1;
        if alone {
            project.label.clone()
        } else {
            project.path.clone()
        }
    }

    /// How a to-do is named on the command line: `shop:L-3`, `own:L-3`.
    fn todo_name(&self, device: &str, path: &str, number: u32) -> String {
        let place = if path == NO_PROJECT {
            OWN.to_owned()
        } else {
            self.todo_projects()
                .find(|project| project.device_id == device && project.path == path)
                .map_or_else(|| path.to_owned(), |project| self.place_name(project))
        };
        format!("{place}:{}", crate::local_issues::display_id(number))
    }

    /// The place a command names with `--repo` or `--no-repo`, else the
    /// project it runs in, or none for a caller in no project.
    fn todo_place(
        &self,
        device: &str,
        place: Option<TodoPlace>,
        context: &Context,
    ) -> Result<(Option<String>, String), String> {
        let (folder, named) = match &place {
            Some(TodoPlace::Own) => return Ok((None, NO_PROJECT.to_owned())),
            Some(TodoPlace::Repo(folder)) => (folder.as_str(), true),
            None => (context.checkout_path.as_str(), false),
        };
        let found = self
            .todo_projects()
            .filter(|project| project.device_id == device)
            .find(|project| {
                project.path == folder
                    || project
                        .checkouts
                        .iter()
                        .any(|checkout| checkout.path == folder)
            });
        match found {
            Some(project) => Ok((self.project_machine(project), project.path.clone())),
            None if named => Err("todo_project_unknown".into()),
            None => Ok((None, NO_PROJECT.to_owned())),
        }
    }

    /// The id an edit names a place by.
    fn place_workspace(&self, machine: Option<&str>, path: &str) -> Result<String, String> {
        if path == NO_PROJECT {
            return Ok(super::todos::NO_PROJECT_ID.to_owned());
        }
        let device = machine.unwrap_or(self.node.as_str());
        self.todo_projects()
            .find(|project| project.device_id == device && project.path == path)
            .map(|project| project.id.clone())
            .ok_or_else(|| "todo_project_unknown".into())
    }

    /// The agent read its to-do: what it goes by is the spec as it is now.
    fn read_todo(&mut self, id: &TodoId) -> Vec<&'static str> {
        let Some(spec) = self.todo(id).map(LocalIssue::spec) else {
            return Vec::new();
        };
        let Some(run) = self.todo_mut(id).and_then(LocalIssue::run_mut) else {
            return Vec::new();
        };
        let changed = crate::local_issues::changed_parts(&run.read, &spec);
        if !changed.is_empty() {
            run.read = spec;
            self.persist_local_issues();
        }
        changed
    }

    /// The agent's own line for the criterion the operator left blank; one
    /// it wrote itself it may write again.
    fn write_criterion(&mut self, id: &TodoId, line: &str, now: u64) -> Result<(), String> {
        let todo = self.todo(id).ok_or("todo_unknown")?;
        if todo.criterion.is_some() && !todo.criterion_by_agent {
            return Err("todo_criterion_written".into());
        }
        let read = todo.run().is_some_and(|run| run.read == todo.spec());
        let edit = IssueEdit {
            criterion: Some(Criterion::Said {
                text: line.to_owned(),
            }),
            ..IssueEdit::default()
        };
        self.edit_todo(id, &edit, None, now)
            .map_err(|(failure, _)| code(&failure.code))?;
        if let Some(todo) = self.todo_mut(id) {
            todo.criterion_by_agent = todo.criterion.is_some();
        }
        // Its own line is no change it has not read.
        if read {
            self.read_todo(id);
        }
        self.persist_local_issues();
        Ok(())
    }

    /// `done`: what it does is the criterion's, and who says it
    /// (`docs/ui-behavior/task-board.md`, How a run ends).
    fn say_done(
        &mut self,
        id: &TodoId,
        asker: &Asker,
        because: Option<&str>,
        now: u64,
    ) -> Result<(), String> {
        let because = because
            .map(crate::local_issues::validated_words)
            .transpose()
            .map_err(store_code)?
            .filter(|words| !words.is_empty());
        let todo = self.todo(id).ok_or("todo_unknown")?;
        if !todo.open {
            return Err("todo_ended".into());
        }
        if !matches!(asker, Asker::Operator) {
            let text = because.clone().ok_or("todo_because_needed")?;
            if self.hands(id, asker) {
                let read = todo.run().is_some_and(|run| run.read == todo.spec());
                if !read {
                    return Err("todo_spec_changed".into());
                }
                match &todo.criterion {
                    None => return Err("todo_criterion_needed".into()),
                    Some(Criterion::Merge) => return Err("todo_waits_for_merge".into()),
                    Some(Criterion::Confirm) => {
                        // Said again while it still waits, it is the same ask
                        // and rings no more.
                        let stands = self.todo_seen(id).said;
                        if let Some(run) = self.todo_mut(id).and_then(LocalIssue::run_mut) {
                            let at_unix_ms = run
                                .said
                                .as_ref()
                                .filter(|_| stands)
                                .map_or(now, |said| said.at_unix_ms);
                            run.said = Some(Said { at_unix_ms, text });
                        }
                        self.persist_local_issues();
                        return Ok(());
                    }
                    Some(Criterion::Said { .. }) => {}
                }
            } else if todo.criterion == Some(Criterion::Confirm) {
                return Err("todo_operators_to_end".into());
            }
        }
        let ending = Ending {
            by: asker.ender(),
            text: because,
        };
        if self.end_todo(id, ending, now) {
            Ok(())
        } else {
            Err("todo_ended".into())
        }
    }

    /// The hand over `start` asks for, with the start panel's last choice for
    /// what it leaves out.
    #[allow(clippy::too_many_arguments)] // one option of the command each
    fn todo_hand(
        &self,
        id: &TodoId,
        request_id: String,
        kind: Option<String>,
        profile: Option<String>,
        model: Option<String>,
        effort: Option<String>,
        brief: Option<String>,
        worktree: bool,
    ) -> Result<HandOver, String> {
        let last = &self.snapshot.ui_state.agent_start;
        let kind = kind
            .or_else(|| last.kind.clone())
            .ok_or("todo_kind_needed")?;
        let kind = hide_agent_adapter::start_kind(&kind).ok_or("todo_kind_unknown")?;
        let machine = id.machine.as_deref().unwrap_or(self.node.as_str());
        let profile = profile
            .map(|name| {
                crate::launch::chosen(&kind, &name, self.machine_profiles(machine))
                    .map(|profile| profile.0.0)
            })
            .transpose()
            .map_err(|refused| crate::coordination::split_refusal(&refused).0.to_owned())?;
        Ok(HandOver {
            request_id,
            profile,
            model: model.or_else(|| last.models.get(&kind).cloned()),
            effort: effort.or_else(|| last.efforts.get(&kind).cloned()),
            kind,
            words: brief.unwrap_or_default(),
            worktree,
        })
    }

    /// `list`: what stands in which column, as the board has it; the ones
    /// that ended before today are counted alone.
    fn todo_list(&self, place: Option<&(Option<String>, String)>) -> Value {
        let board = self.snapshot.navigator.task_board.as_ref();
        let here = |todo: &&TodoSnapshot| {
            place.is_none_or(|(machine, path)| {
                todo.project_path == *path
                    && todo.device_id == machine.as_deref().unwrap_or(self.node.as_str())
            })
        };
        let todos: Vec<&TodoSnapshot> = board
            .into_iter()
            .flat_map(|board| &board.todos)
            .filter(here)
            .collect();
        let past = todos
            .iter()
            .filter(|todo| todo.column == TodoColumn::Past)
            .count();
        let shown: Vec<Value> = todos
            .iter()
            .filter(|todo| todo.column != TodoColumn::Past)
            .map(|todo| self.todo_line(todo))
            .collect();
        json!({ "todos": shown, "past": past })
    }

    fn todo_line(&self, todo: &TodoSnapshot) -> Value {
        let number = crate::tasks::parse_local_key(&todo.key).map_or(0, |(_, number)| number);
        let project = (todo.project_path != NO_PROJECT).then_some(&todo.project_path);
        json!({
            "id": self.todo_name(&todo.device_id, &todo.project_path, number),
            "title": todo.title,
            "column": todo.column,
            "project": project,
            "device_id": todo.device_id,
            "why": todo.why,
            "pane_id": todo.pane_id,
            "spec_changed": todo.spec_changed,
            "since_unix_ms": todo.since_unix_ms,
        })
    }

    /// One to-do whole: its line on the board, its written parts and its
    /// runs, newest last.
    fn todo_answer(&self, id: &TodoId) -> Result<Value, String> {
        let todo = self.todo(id).ok_or("todo_unknown")?;
        let (device, key) = (
            id.machine.as_deref().unwrap_or(self.node.as_str()),
            id.key(),
        );
        let mut answer = self
            .snapshot
            .navigator
            .task_board
            .as_ref()
            .and_then(|board| {
                board
                    .todos
                    .iter()
                    .find(|todo| todo.device_id == device && todo.key == key)
            })
            .map(|todo| self.todo_line(todo))
            .ok_or("todo_unknown")?;
        answer["work"] = json!(todo.work);
        answer["memo"] = json!(todo.body);
        answer["criterion"] = json!(todo.criterion);
        answer["criterion_by_agent"] = json!(todo.criterion_by_agent);
        answer["runs"] = todo
            .runs
            .iter()
            .map(|run| {
                json!({
                    "agent": run.agent,
                    "model": run.model,
                    "effort": run.effort,
                    "brief": run.words,
                    "started_at_unix_ms": run.started_at_unix_ms,
                    "failure": run.failure,
                    "said": run.said,
                    "ended": run.ended,
                })
            })
            .collect();
        Ok(json!({ "todo": answer }))
    }
}

fn todo_edit(title: Option<String>, parts: &TodoParts) -> IssueEdit {
    IssueEdit {
        title,
        work: parts.work.clone(),
        body: parts.memo.clone(),
        criterion: parts.criterion(),
    }
}
