//! The calls on Hide Bot's threads (ADR 0066, PRD hide-bot-threads D-02,
//! D-05, D-18, B15, B24, B46): a window's `desk_thread_call` and an agent's
//! `hide thread list|read`, answered here under the lock. A body the call
//! needs and memory does not hold was read off the lock first
//! (`Core::desk_thread_call`), so nothing here reads a file.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::super::Runtime;
use super::jobs::item_panes;
use super::threads::{self, Facts};
use super::{DeskCleared, refused};
use crate::desk::thread_store::ThreadLine;
use crate::model::{
    DESK_KEPT_MAX, DESK_KEPT_MS, DESK_QUEUED_MAX, DESK_THREAD_LIST_DEFAULT, DESK_THREAD_PAGE_BYTES,
    DESK_THREAD_PAGE_ITEMS, DESK_THREAD_READ_BYTES, DESK_THREAD_ROWS, DeskAttachment, DeskItem,
    DeskMentionKind, DeskThreadCall, DeskThreadCancelled, DeskThreadCommand,
    DeskThreadHeadSnapshot, DeskThreadListPage, DeskThreadNewest, DeskThreadPage, DeskThreadRead,
    DeskThreadSend, DeskThreadSent, DeskThreadSpawnedSnapshot,
};

/// The files of a cancelled post, held for the box that took it back.
pub(super) struct Kept {
    until: u64,
    files: Vec<DeskAttachment>,
}

impl Runtime {
    /// The thread a call names, when it names one, so its body is read off
    /// the lock before the call runs.
    pub(crate) fn desk_thread_call_target(&self, call: &DeskThreadCall) -> Option<u64> {
        match call {
            DeskThreadCall::Send(send) => send.thread,
            DeskThreadCall::Read(read) => read.thread.or_else(|| {
                read.pane
                    .as_deref()
                    .and_then(|pane| self.desk_pane_thread(pane))
            }),
            DeskThreadCall::Cancel(cancel) => Some(cancel.thread),
            DeskThreadCall::List(_) => None,
        }
    }

    /// Answers a call: its value, and whether the screen changed.
    pub(crate) fn desk_thread_call(
        &mut self,
        call: DeskThreadCall,
    ) -> Result<(Value, bool), String> {
        if self.desk.worker.is_none() {
            return Err("desk_unavailable".into());
        }
        let encode = |value: Result<Value, serde_json::Error>| {
            value.map_err(|error| format!("desk_thread_encode: {error}"))
        };
        match call {
            DeskThreadCall::Send(send) => {
                let check = send.check;
                // Only a window's box sends one, after hided's check.
                if !check {
                    self.note_operator_active(crate::product_analytics::ActiveSurface::Desktop);
                }
                let thread = send.thread;
                let sent = self.desk_thread_send(send).map_err(|code| {
                    match thread {
                        Some(thread) => crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.reply_refused",
                            "thread": thread,
                            "code": code,
                        })),
                        None => crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.post_refused",
                            "code": code,
                        })),
                    }
                    code.to_owned()
                })?;
                Ok((encode(serde_json::to_value(sent))?, !check))
            }
            DeskThreadCall::Read(read) => {
                let page = self.desk_thread_page(&read, DESK_THREAD_PAGE_BYTES)?;
                Ok((encode(serde_json::to_value(page))?, false))
            }
            DeskThreadCall::List(list) => {
                let page = self.desk_thread_list(list.before);
                Ok((encode(serde_json::to_value(page))?, false))
            }
            DeskThreadCall::Cancel(cancel) => {
                let cancelled = self.desk_thread_cancel(cancel.thread)?;
                Ok((encode(serde_json::to_value(cancelled))?, true))
            }
        }
    }

    /// A post or a reply. `check` admits it and changes nothing, so hided
    /// commits the box's files only for a message that will go.
    fn desk_thread_send(&mut self, send: DeskThreadSend) -> Result<DeskThreadSent, &'static str> {
        if !self.desk.stored.settings.enabled {
            return Err("desk_off");
        }
        let text = send.text.trim().to_owned();
        let mut files = send.files;
        files.extend(self.desk_kept_files(&send.kept, send.check)?);
        if send.check {
            self.desk_thread_admits(
                send.thread,
                &text,
                &send.mentions,
                files.len() + send.staged,
            )?;
            return Ok(DeskThreadSent {
                thread: send.thread.unwrap_or(0),
            });
        }
        let thread = match send.thread {
            Some(thread) => {
                self.desk_thread_reply(thread, &text, send.mentions, files, send.again)?;
                thread
            }
            None => self.desk_thread_post(&text, send.mentions, files)?,
        };
        self.desk_changed();
        Ok(DeskThreadSent { thread })
    }

    /// What follows a change a call made: what goes next, and the room.
    fn desk_changed(&mut self) {
        self.desk_dispatch();
        self.save_desk();
        self.compose_desk();
        self.compose_desk_jobs();
    }

    /// Whether a message would be taken now, with nothing changed: the
    /// checks a post or a reply makes before it changes anything.
    fn desk_thread_admits(
        &self,
        thread: Option<u64>,
        text: &str,
        mentions: &[crate::model::DeskMention],
        files: usize,
    ) -> Result<(), &'static str> {
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable");
        }
        if (text.is_empty() && files == 0) || text.len() > crate::desk::MAX_MESSAGE_BYTES {
            return Err("message_size");
        }
        if let Some(code) = Self::desk_message_refusal(text, &[], mentions) {
            return Err(code);
        }
        let agent = match thread {
            Some(thread) => {
                let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
                let body = self.desk.threads.body(thread).ok_or("thread_not_found")?;
                if body.queued.len() >= DESK_QUEUED_MAX {
                    return Err("desk_queued_full");
                }
                line.agent.or(self.desk.stored.selection.agent)
            }
            None => self.desk.stored.selection.agent,
        };
        let agent = agent.ok_or("no_agent")?;
        if self.desk_agent_state(agent) != crate::model::DeskAgentState::Ready {
            return Err("agent_not_ready");
        }
        if thread.is_none() {
            if hide_desk::commands::kind(agent, self.agent_commands_of(agent), text)
                == hide_desk::commands::Kind::LeftOut
            {
                return Err("desk_command_left_out");
            }
            let waiting = self
                .desk
                .threads
                .lines()
                .filter(|line| line.line_since_ms.is_some() && line.last_reply.is_none())
                .count();
            if waiting >= threads::POSTS_WAITING_MAX {
                return Err("desk_posts_full");
            }
        }
        Ok(())
    }

    /// The held files a send names, taken from their hold unless it only
    /// checks; a path no hold has is refused.
    fn desk_kept_files(
        &mut self,
        paths: &[String],
        check: bool,
    ) -> Result<Vec<DeskAttachment>, &'static str> {
        let now = crate::links::now_ms();
        self.desk.kept.retain(|kept| now < kept.until);
        let mut files = Vec::new();
        for path in paths {
            let file = self
                .desk
                .kept
                .iter()
                .flat_map(|kept| kept.files.iter())
                .find(|file| &file.path == path)
                .cloned()
                .ok_or("attachments")?;
            files.push(file);
        }
        if !check {
            for kept in &mut self.desk.kept {
                kept.files.retain(|file| !paths.contains(&file.path));
            }
            self.desk.kept.retain(|kept| !kept.files.is_empty());
        }
        Ok(files)
    }

    /// The files cancelled posts hold for the box, which hided's keep of
    /// Desk's folder never removes.
    pub(super) fn desk_kept_in_use(&self) -> impl Iterator<Item = &DeskAttachment> {
        let now = crate::links::now_ms();
        self.desk
            .kept
            .iter()
            .filter(move |kept| now < kept.until)
            .flat_map(|kept| kept.files.iter())
    }

    /// The thread whose line holds the session a pane runs (B15).
    pub(super) fn desk_pane_thread(&self, pane: &str) -> Option<u64> {
        let index = self.desk_card_index();
        let intent = self
            .desk_cards(&index)
            .into_iter()
            .find(|card| card.pane_id.as_deref() == Some(pane))?
            .id;
        self.desk_intent_thread(&intent)
    }

    /// The thread `hide thread read` names, so its body is read off the
    /// lock first.
    pub(crate) fn desk_thread_command_target(command: &DeskThreadCommand) -> Option<u64> {
        match command {
            DeskThreadCommand::Read { thread, .. } => Some(*thread),
            DeskThreadCommand::List { .. } => None,
        }
    }

    /// `hide thread list|read`: the same rows and pages a window reads, the
    /// newest threads first and a page of at most 64 KiB; Hide Bot switched
    /// off still answers with the threads it left (D-05, B42).
    pub(crate) fn desk_thread_command(&self, command: &DeskThreadCommand) -> Result<Value, String> {
        if !command.valid() {
            return Err("invalid_request".into());
        }
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable".into());
        }
        let value = match command {
            DeskThreadCommand::List { limit } => {
                let limit = limit.unwrap_or(DESK_THREAD_LIST_DEFAULT) as usize;
                let facts = self.desk_all_thread_facts();
                let none = Facts::default();
                let lines: Vec<&ThreadLine> = self.desk.threads.lines().collect();
                serde_json::to_value(DeskThreadNewest {
                    threads: lines
                        .iter()
                        .rev()
                        .take(limit)
                        .map(|line| {
                            self.desk_thread_row_of(line, facts.get(&line.number).unwrap_or(&none))
                        })
                        .collect(),
                    more: lines.len() > limit,
                })
            }
            DeskThreadCommand::Read { thread, before } => {
                let read = DeskThreadRead {
                    thread: Some(*thread),
                    pane: None,
                    before: *before,
                };
                serde_json::to_value(self.desk_thread_page(&read, DESK_THREAD_READ_BYTES)?)
            }
        };
        value.map_err(|error| format!("desk_thread_encode: {error}"))
    }

    /// One page of a thread, its items' text within `budget` bytes.
    pub(crate) fn desk_thread_page(
        &self,
        read: &DeskThreadRead,
        budget: usize,
    ) -> Result<DeskThreadPage, String> {
        let thread = read
            .thread
            .or_else(|| {
                read.pane
                    .as_deref()
                    .and_then(|pane| self.desk_pane_thread(pane))
            })
            .ok_or("thread_not_found")?;
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let body = self.desk.threads.body(thread).ok_or("thread_not_found")?;
        let facts = self.desk_thread_facts_of(thread);
        let items = &body.conversation.items;
        let end = match read.before {
            Some(before) => items
                .iter()
                .position(|item| item.id() == before)
                .ok_or("item_not_found")?,
            None => items.len(),
        };
        let mut start = end;
        let mut bytes = 0;
        while start > 0 && end - start < DESK_THREAD_PAGE_ITEMS {
            let size = items[start - 1].text_bytes();
            if bytes + size > budget && start < end {
                break;
            }
            bytes += size;
            start -= 1;
        }
        // The first post is the page's head, never one of its items.
        let mut page_items: Vec<DeskItem> = items[start..end]
            .iter()
            .filter(|item| item.id() != body.head.item)
            .cloned()
            .collect();
        self.desk_fill_chips(&mut page_items);
        let index = self.desk_card_index();
        let cards = self.desk_cards(&index);
        let spawned = line
            .spawned
            .iter()
            .map(|spawned| {
                let card = cards.iter().find(|card| card.id == spawned.intent).cloned();
                DeskThreadSpawnedSnapshot {
                    job_id: spawned.intent.clone(),
                    pane_id: card.as_ref().and_then(|card| card.pane_id.clone()),
                    card,
                }
            })
            .collect();
        let mut seen = HashSet::new();
        let named = page_items
            .iter()
            .rev()
            .flat_map(item_panes)
            .filter(|pane| seen.insert(*pane))
            .filter_map(|pane| index.rows.get(pane))
            .map(|row| self.desk_row_card(row, &index))
            .collect();
        let named_panes: HashSet<&str> = page_items.iter().flat_map(item_panes).collect();
        let records = self
            .snapshot
            .desk_jobs
            .as_deref()
            .map(|jobs| {
                jobs.records
                    .iter()
                    .filter(|record| named_panes.contains(record.pane_id.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let gone_threads = page_items
            .iter()
            .filter_map(|item| match item {
                DeskItem::User { mentions, .. } => Some(mentions),
                _ => None,
            })
            .flatten()
            .filter(|mention| mention.kind == DeskMentionKind::Thread)
            .filter_map(|mention| mention.id.parse::<u64>().ok())
            .filter(|number| self.desk.threads.line(*number).is_none())
            .collect();
        let cleared = self.desk.cleared.get(&thread);
        Ok(DeskThreadPage {
            row: self.desk_thread_row_of(line, &facts),
            agent: line.agent,
            model: line.model.clone(),
            effort: line.effort.clone(),
            head: DeskThreadHeadSnapshot {
                text: body.head.text.clone(),
                mentions: body.head.mentions.clone(),
                attachments: body.head.attachments.clone(),
                at_unix_ms: body.head.at_ms,
            },
            items: page_items,
            more: start > 0,
            queued: body
                .queued
                .iter()
                .filter(|message| message.id != body.head.item)
                .cloned()
                .collect(),
            queued_max: DESK_QUEUED_MAX,
            queued_paused: line.paused && !body.queued.is_empty(),
            queued_held: threads::held(line) && !body.queued.is_empty(),
            queued_cleared: cleared.map(|cleared: &DeskCleared| crate::model::InputQueueCleared {
                count: cleared.messages.len(),
                until_unix_ms: cleared.until,
                refused: cleared.refused,
            }),
            spawned,
            cards: named,
            records,
            gone_threads,
        })
    }

    /// The threads older than `before`, oldest first.
    pub(crate) fn desk_thread_list(&self, before: u64) -> DeskThreadListPage {
        let older: Vec<&ThreadLine> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.number < before)
            .collect();
        let from = older.len().saturating_sub(DESK_THREAD_ROWS);
        let none = Facts::default();
        let facts = self.desk_all_thread_facts();
        DeskThreadListPage {
            rows: older[from..]
                .iter()
                .map(|line| self.desk_thread_row_of(line, facts.get(&line.number).unwrap_or(&none)))
                .collect(),
            more: from > 0,
        }
    }

    /// A post that waits for a seat, taken back whole (B24): its thread
    /// leaves, and its files are held for the box.
    fn desk_thread_cancel(&mut self, thread: u64) -> Result<DeskThreadCancelled, String> {
        let waits = self.desk.seats.of(thread).is_none()
            && self.desk.threads.body(thread).is_some_and(|body| {
                body.conversation.items.is_empty()
                    && body
                        .queued
                        .first()
                        .is_some_and(|message| message.id == body.head.item)
            });
        if self.desk.threads.line(thread).is_none() {
            return Err("thread_not_found".into());
        }
        if !waits {
            refused("desk_thread_taken");
            return Err("desk_thread_taken".into());
        }
        let body = self.desk.threads.remove(thread).ok_or("thread_not_found")?;
        let head = body.head;
        if !head.attachments.is_empty() {
            if self.desk.kept.len() >= DESK_KEPT_MAX {
                self.desk.kept.pop_front();
            }
            self.desk.kept.push_back(Kept {
                until: crate::links::now_ms() + DESK_KEPT_MS,
                files: head.attachments.clone(),
            });
        }
        self.desk.cleared.remove(&thread);
        self.compose_desk();
        Ok(DeskThreadCancelled {
            text: head.text,
            mentions: head.mentions,
            kept: head.attachments,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc::Receiver;

    use serde_json::{Value, json};

    use super::super::tests::{event, opened, sent};
    use super::super::worker::{Order, Report, TurnOutcome};
    use crate::desk::thread_store::{self, ThreadStore};
    use crate::desk::{AdapterId, DeskStore};
    use crate::model::DeskThreadCommand;
    use crate::runtime::Runtime;
    use hide_kit::layout;

    /// A Desk on Claude whose store lives under `root`, read as a start
    /// reads it, so a second call is the next start of the same folder.
    fn started(root: &Path) -> (Runtime, Receiver<Order>) {
        let (mut runtime, received) = super::super::tests::runtime(root);
        let state = root.join("state");
        let desk = DeskStore::new(layout::desk_store(&state));
        let mut stored = desk.restore();
        stored.settings.enabled = true;
        let dir = layout::desk_threads_dir(&state);
        let restored = thread_store::restore(
            &dir,
            &layout::desk_store(&state),
            &layout::desk_store_backup(&state),
            &mut stored,
        );
        runtime.install_desk_store(desk, stored, ThreadStore::new(dir), restored);
        // A later start reads the choice the first one kept.
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        (runtime, received)
    }

    /// A call as a window writes it.
    fn call(runtime: &mut Runtime, call: Value) -> Result<Value, String> {
        runtime
            .desk_thread_call(serde_json::from_value(call).expect("a call"))
            .map(|(value, _)| value)
    }

    fn rows(runtime: &Runtime) -> Vec<Value> {
        let section = runtime.snapshot.desk_threads.as_deref().expect("threads");
        serde_json::to_value(&section.rows)
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    }

    /// B3, B17, B21: a post is a thread of its own, its page reads its
    /// conversation, and its reply stays unread across a start until the
    /// operator reads it, which also holds across a start.
    #[test]
    fn a_post_makes_a_thread_whose_reply_stays_unread_across_a_start_until_read() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        assert_eq!(
            call(&mut runtime, json!({"send": {"text": "첫 글\n둘째 줄"}})),
            Ok(json!({"thread": 1}))
        );
        let send = sent(&received);
        assert_eq!((send.thread, send.text.as_str()), (1, "첫 글\n둘째 줄"));
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.desk_report(Report::Text {
            tag: send.tag,
            text: "답이에요".into(),
        });
        runtime.desk_report(Report::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Done,
        });

        let page = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
        assert_eq!(page["head"]["text"], "첫 글\n둘째 줄");
        // The first post is the head, never one of the items.
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert_eq!(page["items"][0]["kind"], "reply");
        assert_eq!(page["more"], false);
        assert_eq!(page["row"]["title"], "첫 글");
        assert_eq!(page["row"]["state"], "done");
        assert_eq!(page["row"]["unread"], true);
        let through = page["items"][0]["id"].as_u64().unwrap();
        assert_eq!(
            call(&mut runtime, json!({"list": {"before": 2}})).unwrap()["rows"][0]["number"],
            1
        );
        drop((runtime, received));

        let (mut runtime, received) = started(root.path());
        let row = &rows(&runtime)[0];
        assert_eq!(
            (row["number"].clone(), row["unread"].clone()),
            (json!(1), json!(true))
        );
        assert!(event(
            &mut runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": through})
        ));
        assert_eq!(rows(&runtime)[0]["unread"], false);
        drop((runtime, received));

        let (runtime, _received) = started(root.path());
        assert_eq!(rows(&runtime)[0]["unread"], false);
    }

    /// B34, B35, D-11: why a thread stopped is the thread's, on its line:
    /// another thread taking the seat, and a start, leave it stopped until
    /// it runs again.
    #[test]
    fn a_stopped_thread_stays_stopped_when_another_takes_its_seat_and_across_a_start() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        let send = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.desk_report(Report::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Failed(Some("quota".into())),
        });
        assert_eq!(rows(&runtime)[0]["state"], "stopped");

        call(&mut runtime, json!({"send": {"text": "다음"}})).unwrap();
        assert_eq!(sent(&received).thread, 2, "the second post took the seat");
        let states: Vec<Value> = rows(&runtime)
            .iter()
            .map(|row| row["state"].clone())
            .collect();
        assert_eq!(states, [json!("stopped"), json!("thinking")]);
        drop((runtime, received));

        let (runtime, _received) = started(root.path());
        assert_eq!(rows(&runtime)[0]["state"], "stopped");
    }

    /// B24: a post that waits for the one seat is taken back whole, its
    /// files held for the box's next message once and no more; a post that
    /// runs is not.
    #[test]
    fn a_waiting_post_is_taken_back_with_its_files_held_for_one_next_message() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        sent(&received);
        let file = json!({"name": "a.png", "bytes": 1, "path": "/desk/a.png"});
        assert_eq!(
            call(
                &mut runtime,
                json!({"send": {"text": "다음", "files": [file]}})
            ),
            Ok(json!({"thread": 2}))
        );
        let waiting = &rows(&runtime)[1];
        assert_eq!(
            (waiting["state"].clone(), waiting["wait"].clone()),
            (json!("waiting"), json!(1))
        );

        assert_eq!(
            call(&mut runtime, json!({"cancel": {"thread": 2}})),
            Ok(json!({"text": "다음", "mentions": [], "kept": [file]}))
        );
        assert_eq!(rows(&runtime).len(), 1);
        assert!(
            runtime
                .desk_files_in_use()
                .contains(&"/desk/a.png".to_owned())
        );
        assert_eq!(
            call(&mut runtime, json!({"cancel": {"thread": 1}})),
            Err("desk_thread_taken".into())
        );

        let kept = json!({"send": {"text": "다시", "kept": ["/desk/a.png"]}});
        assert_eq!(call(&mut runtime, kept.clone()), Ok(json!({"thread": 3})));
        let page = call(&mut runtime, json!({"read": {"thread": 3}})).unwrap();
        assert_eq!(page["head"]["attachments"], json!([file]));
        assert_eq!(call(&mut runtime, kept), Err("attachments".into()));
    }

    /// D-05, B40: `hide thread list|read` refuses a limit past its range and
    /// thread 0 as `hide session` refuses its own, and never shortens one.
    #[test]
    fn a_thread_command_past_its_range_is_refused_not_shortened() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "하나"}})).unwrap();
        for wrong in [
            DeskThreadCommand::List { limit: Some(0) },
            DeskThreadCommand::List {
                limit: Some(crate::model::DESK_THREAD_LIST_MAX + 1),
            },
            DeskThreadCommand::Read {
                thread: 0,
                before: None,
            },
        ] {
            assert_eq!(
                runtime.desk_thread_command(&wrong),
                Err("invalid_request".into()),
                "{wrong:?}"
            );
        }
        let most = DeskThreadCommand::List {
            limit: Some(crate::model::DESK_THREAD_LIST_MAX),
        };
        assert_eq!(
            runtime.desk_thread_command(&most).unwrap()["threads"][0]["number"],
            1
        );
    }
}
