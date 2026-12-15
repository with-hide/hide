//! One bot's threads by when each last moved, newest first, and the words a
//! person finds one by (`desk_thread_call` `threads`; bot contract B17, B20):
//! 개요's `모든 스레드` and `외부 대화`. What the threads' lines say is judged
//! under the lock; a thread's own record is read after it, on the caller's
//! thread ([`ThreadsRead::run`]), a bounded number of files at a time.

use std::path::{Path, PathBuf};

use super::passes_filter;
use crate::agent_state::phone::pathless;
use crate::desk::thread_store::{ThreadBody, ThreadLine, read_body};
use crate::handle::FindThreads;
use crate::model::{
    DESK_FIND_CHARS, DESK_FOUND_CHARS, DESK_THREAD_ROWS, DeskItem, DeskThreadHit, DeskThreadRow,
    DeskThreadSpot, DeskThreadsPage, DeskThreadsPlace, DeskThreadsRead,
};
use crate::runtime::Runtime;
use crate::runtime::desk::threads::{Facts, shown_title};

/// The record files one find reads at most before it answers with where to
/// go on: a thread's own and each older part of it. A thousand threads are
/// twenty-one answers, each short enough that words typed on meanwhile leave
/// little behind them.
const FIND_FILES: usize = 48;
/// The words one find reads at most before it answers, in bytes. A file
/// holds at most 8 MiB, so this is two full ones.
const FIND_BYTES: usize = 16 * 1024 * 1024;
/// The characters kept before the words in a found line too long for a row.
const FOUND_BEFORE: usize = 24;

/// A page decided under the lock, its threads' records still to be read.
struct ThreadsRead {
    /// Newest first.
    threads: Vec<Thread>,
    /// A thread stands past the last of `threads`.
    more: bool,
    needle: String,
    dir: Option<PathBuf>,
}

struct Thread {
    row: DeskThreadRow,
    spot: DeskThreadSpot,
    found: Found,
}

/// What a thread's line says of the words.
enum Found {
    /// It is listed, with the line the words stand in when that is neither
    /// its title nor its number.
    Listed(Option<DeskThreadHit>),
    /// Its record says: the one memory holds, else its file, from part
    /// `part` back when a page ended inside it.
    Record {
        held: Option<Box<ThreadBody>>,
        part: Option<u64>,
    },
}

impl Runtime {
    /// Reads what `read` asks for as far as the threads' lines say, and
    /// answers the read of the records that say the rest.
    pub(crate) fn desk_threads_read(&self, read: &DeskThreadsRead) -> Result<FindThreads, String> {
        if self.desk.worker.is_none() {
            return Err("desk_unavailable".into());
        }
        let bot = self.desk.bots.live(Some(&read.bot))?.id.clone();
        let needle: String = read
            .find
            .as_deref()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(DESK_FIND_CHARS)
            .collect::<String>()
            .to_lowercase();
        let order = |line: &ThreadLine| (line.last_at_ms, line.number);
        let mut lines: Vec<&ThreadLine> = self
            .desk
            .threads
            .lines()
            .filter(|line| !line.lasting())
            .filter(|line| match read.place {
                DeskThreadsPlace::Room => line.source.is_none(),
                DeskThreadsPlace::Outside => line.source.is_some(),
            })
            .filter(|line| self.desk.bots.owner(line.bot.as_deref()) == bot)
            .filter(|line| passes_filter(line, read.filter.as_ref()))
            .filter(|line| {
                read.from.is_none_or(|from| {
                    let from_at = (from.at_unix_ms, from.thread);
                    order(line) < from_at || (from.part.is_some() && order(line) == from_at)
                })
            })
            .collect();
        lines.sort_unstable_by_key(|line| std::cmp::Reverse(order(line)));
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        let ai = self.agent_summary();
        let mut threads = Vec::new();
        let (mut listed, mut records) = (0, 0);
        let mut more = false;
        for line in lines {
            if listed == DESK_THREAD_ROWS || records == FIND_FILES {
                more = true;
                break;
            }
            let part = read
                .from
                .filter(|from| from.thread == line.number)
                .and_then(|from| from.part);
            let on_line = if part.is_some() {
                None
            } else {
                line_found(line, &shown_title(line, ai), &needle)
            };
            let found = match on_line {
                Some(hit) => {
                    listed += 1;
                    Found::Listed(hit)
                }
                None => {
                    records += 1;
                    Found::Record {
                        held: self.desk.threads.body(line.number).cloned().map(Box::new),
                        part,
                    }
                }
            };
            threads.push(Thread {
                row: self.desk_thread_row_of(line, facts.get(&line.number).unwrap_or(&none)),
                spot: DeskThreadSpot {
                    at_unix_ms: line.last_at_ms,
                    thread: line.number,
                    part: None,
                },
                found,
            });
        }
        let page = ThreadsRead {
            threads,
            more,
            needle,
            dir: self.desk.threads.dir(),
        };
        Ok(Box::new(move || page.run()))
    }
}

impl ThreadsRead {
    /// Reads the records the lines could not answer for and makes the page.
    /// Blocks on the disk, so never on the owner thread.
    fn run(self) -> DeskThreadsPage {
        let mut page = DeskThreadsPage::default();
        let mut budget = Budget::default();
        let mut done: Option<DeskThreadSpot> = None;
        for thread in self.threads {
            if page.rows.len() == DESK_THREAD_ROWS || budget.spent() {
                page.next = done;
                return page;
            }
            let hit = match thread.found {
                Found::Listed(hit) => Some(hit),
                Found::Record { held, part } => {
                    let number = thread.spot.thread;
                    let body = held.or_else(|| read_file(self.dir.as_deref(), number));
                    budget.files += 1;
                    match body.map(|body| {
                        record_found(&body, self.dir.as_deref(), &self.needle, part, &mut budget)
                    }) {
                        None | Some(Walked::Nothing) => None,
                        Some(Walked::Found(hit)) => Some(Some(hit)),
                        Some(Walked::Until(part)) => {
                            page.next = Some(DeskThreadSpot {
                                part: Some(part),
                                ..thread.spot
                            });
                            return page;
                        }
                    }
                }
            };
            if let Some(hit) = hit {
                page.rows.push(thread.row);
                page.hits.extend(hit);
            }
            done = Some(thread.spot);
        }
        page.next = done.filter(|_| self.more);
        page
    }
}

#[derive(Default)]
struct Budget {
    files: usize,
    bytes: usize,
}

impl Budget {
    fn spent(&self) -> bool {
        self.files >= FIND_FILES || self.bytes >= FIND_BYTES
    }
}

/// Thread `number`'s record from its file. One that cannot be read holds no
/// words, said in the log: the rest of the list is still found.
fn read_file(dir: Option<&Path>, number: u64) -> Option<Box<ThreadBody>> {
    match read_body(dir?, number) {
        Ok(body) => body.map(Box::new),
        Err(reason) => {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk.threads_find_unread",
                "thread": number, "reason": reason,
            }));
            None
        }
    }
}

/// What a thread's line says of `needle`, without its record: none when only
/// the record can say. With no words every thread is listed.
fn line_found(line: &ThreadLine, title: &str, needle: &str) -> Option<Option<DeskThreadHit>> {
    if needle.is_empty()
        || pathless(title).to_lowercase().contains(needle)
        || numbered(line.number, needle)
    {
        return Some(None);
    }
    let hit = |item, text| {
        Some(DeskThreadHit {
            thread: line.number,
            item,
            text,
        })
    };
    if let Some(text) = found_line(&line.text, needle) {
        return Some(hit(line.head_item, text));
    }
    line.summary()
        .and_then(|summary| found_line(summary, needle))
        .map(|text| hit(line.last_reply, text))
}

/// Whether `needle` is how number `number` starts, as `#12` or `12`.
fn numbered(number: u64, needle: &str) -> bool {
    let digits = needle.strip_prefix('#').unwrap_or(needle);
    !digits.is_empty() && number.to_string().starts_with(digits)
}

enum Walked {
    Found(DeskThreadHit),
    Nothing,
    /// The budget ran out before this part was read.
    Until(u64),
}

/// The newest message of `body` that holds `needle`, the operator's or the
/// bot's, as [`super::desk_body_hits`] finds them, from part `from` back.
fn record_found(
    body: &ThreadBody,
    dir: Option<&Path>,
    needle: &str,
    from: Option<u64>,
    budget: &mut Budget,
) -> Walked {
    let hit = |item, text| {
        Walked::Found(DeskThreadHit {
            thread: body.number,
            item: Some(item),
            text,
        })
    };
    let newest = body.conversation.archive.parts + 1;
    let first = from.unwrap_or(newest).min(newest);
    for number in (1..=first).rev() {
        // The part asked for is read whatever it costs, so each page moves.
        if number != first && budget.spent() {
            return Walked::Until(number);
        }
        // The newest part is the record itself, already counted.
        if number != newest {
            budget.files += 1;
        }
        for item in body.history_part(dir, number).iter().rev() {
            let (DeskItem::User { text, .. } | DeskItem::Reply { text, .. }) = item else {
                continue;
            };
            budget.bytes = budget.bytes.saturating_add(text.len());
            if item.id() != body.head.item
                && let Some(text) = found_line(text, needle)
            {
                return hit(item.id(), text);
            }
        }
    }
    found_line(&body.head.text, needle).map_or(Walked::Nothing, |text| hit(body.head.item, text))
}

/// The line of `text` that holds `needle` (lowercase), from a little before
/// it when the line is longer than a row, with `…` where it was cut. A
/// project's chip is read by its name, so neither the words looked for nor a
/// cut inside it ever brings the folder's path, which a phone is not sent.
fn found_line(text: &str, needle: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = pathless(line.trim());
        let lower = line.to_lowercase();
        let at = lower[..lower.find(needle)?].chars().count();
        let length = line.chars().count();
        // A letter can grow as it is lowered, so the place counted there is
        // kept inside the line as it was written.
        let start = if length <= DESK_FOUND_CHARS {
            0
        } else {
            at.saturating_sub(FOUND_BEFORE).min(length - 1)
        };
        let mut found = String::new();
        if start > 0 {
            found.push('…');
        }
        found.extend(line.chars().skip(start).take(DESK_FOUND_CHARS));
        if start + DESK_FOUND_CHARS < length {
            found.push('…');
        }
        Some(found)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::super::tests::{call, started};
    use crate::desk::AdapterId;
    use crate::desk::thread_store::{ThreadBody, ThreadLine, ThreadProject, ThreadVerdict};
    use crate::model::{
        DESK_THREAD_ROWS, DeskItem, DeskThreadOpener, DeskThreadPreview, DeskThreadSource,
    };
    use crate::runtime::Runtime;

    /// A thread titled `text` that last moved at `at`, as `change` makes it.
    fn thread(
        runtime: &mut Runtime,
        text: &str,
        at: u64,
        change: impl FnOnce(&mut ThreadLine),
    ) -> u64 {
        let mut line = ThreadLine {
            last_at_ms: at,
            ..ThreadLine::new(at, Some(AdapterId::CLAUDE), text, &[])
        };
        change(&mut line);
        let body = ThreadBody::lost(&mut line);
        runtime.desk.threads.create(line, body)
    }

    fn from_connection(name: &str) -> impl FnOnce(&mut ThreadLine) {
        let opener = DeskThreadOpener::Connection {
            id: format!("id-{name}"),
            name: name.into(),
        };
        move |line| {
            line.opener = opener;
            line.source = Some(DeskThreadSource::Connection);
        }
    }

    /// The operator writes `words` in thread `number`, one message each.
    fn say(runtime: &mut Runtime, number: u64, words: &[&str]) -> Vec<u64> {
        let body = runtime.desk.threads.body_mut(number).unwrap();
        words
            .iter()
            .map(|text| {
                let id = body.conversation.next_id();
                body.conversation.push(DeskItem::User {
                    id,
                    text: (*text).into(),
                    at_ms: 0,
                    mentions: Vec::new(),
                    attachments: Vec::new(),
                    author: Default::default(),
                    intent: None,
                });
                id
            })
            .collect()
    }

    /// Thread `number`'s record on disk alone, as one at rest stands.
    fn rest_on_disk(runtime: &mut Runtime, number: u64) {
        runtime
            .desk
            .threads
            .changed_written(number)
            .expect("a store keeps the thread")
            .wait(std::time::Duration::from_secs(10))
            .unwrap();
        runtime.desk.threads.drop_body(number);
        assert!(runtime.desk.threads.body(number).is_none());
    }

    fn read(runtime: &mut Runtime, read: Value) -> Value {
        call(runtime, json!({ "threads": read })).unwrap()
    }

    fn numbers(page: &Value) -> Vec<u64> {
        page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["number"].as_u64().unwrap())
            .collect()
    }

    /// Bot contract B20: the thread that moved last stands first, however
    /// long ago it was opened, a page at a time; what was written from
    /// outside stands in its own list alone (B17), and the bot's numbers
    /// count each list as it is read.
    #[test]
    fn threads_are_read_by_when_they_last_moved_and_outside_ones_apart() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let app = ThreadProject {
            id: "/work/app".into(),
            label: "app".into(),
        };
        let mut made = Vec::new();
        for at in 1..=DESK_THREAD_ROWS as u64 + 3 {
            made.push(thread(&mut runtime, "글", at, |line| {
                if at % 2 == 0 {
                    line.projects = vec![app.clone()];
                }
            }));
        }
        // The first one opened moves again, past every later one.
        runtime.desk.threads.line_mut(made[0]).unwrap().last_at_ms = 1_000;
        let outside = [
            thread(&mut runtime, "조회수", 10, from_connection("Hermes")),
            thread(&mut runtime, "공개일", 2_000, from_connection("Hermes")),
            thread(&mut runtime, "메모", 500, |line| {
                line.opener = DeskThreadOpener::Operator {
                    from: Some("Muse".into()),
                };
                line.source = Some(DeskThreadSource::Program);
            }),
        ];
        runtime.compose_desk_threads();

        let mut newest = made.clone();
        newest.rotate_left(1);
        newest.reverse();
        let first = read(&mut runtime, json!({"bot": "hide"}));
        assert_eq!(numbers(&first), newest[..DESK_THREAD_ROWS]);
        let rest = read(&mut runtime, json!({"bot": "hide", "from": first["next"]}));
        assert_eq!(numbers(&rest), newest[DESK_THREAD_ROWS..]);
        assert_eq!(rest["next"], Value::Null);

        let in_app = read(
            &mut runtime,
            json!({"bot": "hide", "filter": {"kind": "project", "id": "/work/app"}}),
        );
        let even: Vec<u64> = newest
            .iter()
            .copied()
            .filter(|number| (number - made[0]) % 2 == 1)
            .collect();
        assert_eq!(numbers(&in_app), even);

        let away = read(&mut runtime, json!({"bot": "hide", "place": "outside"}));
        assert_eq!(numbers(&away), [outside[1], outside[2], outside[0]]);

        let section = serde_json::to_value(runtime.snapshot.desk_threads.as_deref()).unwrap();
        let bot = &section["bots"][0];
        assert_eq!(bot["listed"], made.len());
        assert_eq!(
            bot["outside"],
            json!([
                {"place": "connection", "id": "id-Hermes", "name": "Hermes", "threads": 2, "last_at_unix_ms": 2000},
                {"place": "program", "name": "Muse", "threads": 1, "last_at_unix_ms": 500},
            ])
        );
        let counted: Vec<u64> = bot["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part["threads"].as_u64().unwrap())
            .collect();
        assert_eq!(
            counted,
            [even.len() as u64, (made.len() - even.len()) as u64],
            "a project's number is what its filter lists"
        );
        assert_eq!(
            call(&mut runtime, json!({"threads": {"bot": "gone"}})),
            Err("desk_bot_unknown".into())
        );
    }

    /// Bot contract B20: a thread is found by its title, its number, its
    /// first post and anything written in it, on disk and in an older part
    /// of its record, and a hit past the title says where the words stand.
    #[test]
    fn a_thread_is_found_by_its_title_its_number_and_the_words_written_in_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        runtime.ai_settings = Some(hide_ai::AiSettings {
            enabled: true,
            chosen: true,
            agent_summary: true,
            ..hide_ai::AiSettings::default()
        });
        let titled = thread(&mut runtime, "댓글을 봐 줘", 10, |line| {
            line.ai_title = Some("Thumbnail 문구 후보".into());
        });
        let posted = thread(
            &mut runtime,
            "첫 줄은 다른 말\n둘째 줄에 thumbnail 이야기",
            20,
            |_| {},
        );
        let spoken = thread(&mut runtime, "지난 영상", 30, |_| {});
        let long = format!("{} THUMBNAIL 은 {}", "가".repeat(300), "나".repeat(300));
        let said = say(
            &mut runtime,
            spoken,
            &["처음", &format!("한 줄\n{long}"), "끝"],
        );
        rest_on_disk(&mut runtime, spoken);
        // Enough words that the first ones leave for an older part.
        let old = thread(&mut runtime, "오래된 글", 40, |_| {});
        let mut words = vec!["thumbnail 을 처음 말한 곳"];
        words.resize(1_300, "다른 말");
        let first = say(&mut runtime, old, &words)[0];
        rest_on_disk(&mut runtime, old);
        thread(&mut runtime, "아무 말", 50, |_| {});

        let found = read(&mut runtime, json!({"bot": "hide", "find": " Thumbnail "}));
        assert_eq!(numbers(&found), [old, spoken, posted, titled]);
        assert_eq!(found["next"], Value::Null);
        let hits = found["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 3, "a title needs no line under it");
        assert_eq!(
            hits[0],
            json!({"thread": old, "item": first, "text": "thumbnail 을 처음 말한 곳"})
        );
        assert_eq!(hits[1]["item"], said[1]);
        let line = hits[1]["text"].as_str().unwrap();
        assert!(line.starts_with("…가") && line.ends_with("나…") && line.contains(" THUMBNAIL "));
        assert_eq!(hits[2]["thread"], posted);
        assert_eq!(hits[2]["text"], "둘째 줄에 thumbnail 이야기");

        let by_number = read(
            &mut runtime,
            json!({"bot": "hide", "find": format!("#{posted}")}),
        );
        assert_eq!(numbers(&by_number), [posted]);
        let none = read(&mut runtime, json!({"bot": "hide", "find": "없는 말"}));
        assert_eq!((numbers(&none), &none["next"]), (Vec::new(), &Value::Null));
    }

    /// A find reads so many files and answers where to go on, inside one
    /// long thread too, so every answer is short and every word is reached
    /// once.
    #[test]
    fn a_find_reads_a_bounded_number_of_files_at_a_time_and_reaches_every_word() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        // The oldest words of the oldest thread, past more files than one read takes.
        let long = thread(&mut runtime, "긴 글", 1, |_| {});
        let mut words = vec!["찾을 말"];
        words.resize(100 * (super::FIND_FILES + 10), "다른 말");
        let first = say(&mut runtime, long, &words)[0];
        rest_on_disk(&mut runtime, long);
        for at in 0..super::FIND_FILES as u64 {
            let quiet = thread(&mut runtime, "조용한 글", 10 + at, |_| {});
            rest_on_disk(&mut runtime, quiet);
        }
        let mut from = Value::Null;
        let mut found = Vec::new();
        let mut pages = 0;
        loop {
            let page = read(
                &mut runtime,
                json!({"bot": "hide", "find": "찾을 말", "from": from}),
            );
            pages += 1;
            found.extend(page["hits"].as_array().unwrap().clone());
            from = page["next"].clone();
            if from.is_null() {
                break;
            }
            assert!(pages < 10, "a find goes on from where it ended");
        }
        assert!(pages > 2, "{pages} pages");
        assert_eq!(
            found,
            [json!({"thread": long, "item": first, "text": "찾을 말"})]
        );
    }

    /// A project's chip is found by its name and shown by it: the line is cut
    /// after the folder's path left it, so no part of the path, which a phone
    /// is not sent, comes with the words (PRD Hide Bot 2 B40).
    #[test]
    fn a_found_line_never_holds_a_project_s_path() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let path = format!("/private/{}/account-name", "client/".repeat(40));
        let words = format!("@project({path} app) 정리해 줘");
        // In its title, its first post, the line under its title and a
        // message of its record, each a thread of its own.
        let titled = thread(&mut runtime, &words, 1, |_| {});
        let posted = thread(&mut runtime, "제목", 2, |line| {
            line.text = format!("둘째 줄\n{words}");
        });
        let summed = thread(&mut runtime, "제목", 3, |_| {});
        let line = runtime.desk.threads.line_mut(summed).unwrap();
        line.last_reply = Some(2);
        line.preview = Some(DeskThreadPreview::Text { text: "답".into() });
        line.verdict = Some(ThreadVerdict {
            reply: 2,
            line: words.clone(),
            question: false,
        });
        let said = thread(&mut runtime, "제목", 4, |_| {});
        say(&mut runtime, said, &[&words]);
        let page = read(&mut runtime, json!({"bot": "hide", "find": "app"}));
        let rows: Vec<&Value> = page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| &row["number"])
            .collect();
        assert_eq!(rows, [said, summed, posted, titled]);
        let hits: Vec<&Value> = page["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| &hit["text"])
            .collect();
        assert_eq!(hits, ["@project(app app) 정리해 줘"; 4]);
        for hidden in ["account-name", "client/client"] {
            let page = read(&mut runtime, json!({"bot": "hide", "find": hidden}));
            assert_eq!(page["rows"], json!([]), "{hidden}");
        }
    }

    /// The call and its answer are what `contracts/hided-ws.schema.json` says.
    #[test]
    fn the_contract_names_what_the_call_takes_and_answers() {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../../contracts/hided-ws.schema.json"
        ))
        .unwrap();
        let defs = &schema["$defs"];
        let names = |value: &Value| -> BTreeSet<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        for at in 0..=DESK_THREAD_ROWS as u64 {
            thread(&mut runtime, "첫 말", at, |line| line.head_item = Some(1));
        }
        thread(&mut runtime, "밖", 1, from_connection("Hermes"));
        runtime.compose_desk_threads();
        let spot = names(&defs["deskThreadSpot"]["properties"]);
        assert_eq!(
            spot,
            ["at_unix_ms", "part", "thread"].map(String::from).into()
        );
        // Every field the contract names is one the core takes.
        let every = json!({
            "bot": "hide", "place": "room", "filter": {"kind": "no_project"}, "find": "말",
            "from": {"at_unix_ms": 99, "thread": 99, "part": 1},
        });
        assert_eq!(names(&every), names(&defs["deskThreadsRead"]["properties"]));
        let page = read(&mut runtime, json!({"bot": "hide", "find": "첫"}));
        assert_eq!(names(&page), names(&defs["deskThreadsPage"]["properties"]));
        read(&mut runtime, every);
        let body = thread(&mut runtime, "제목", 200, |line| {
            line.text = "둘째 줄\n찾을 말".into();
            line.head_item = Some(1);
        });
        let hit = read(&mut runtime, json!({"bot": "hide", "find": "찾을 말"}));
        assert_eq!(hit["hits"][0]["thread"], body);
        assert_eq!(
            names(&hit["hits"][0]),
            names(&defs["deskThreadHit"]["properties"])
        );
        let section = serde_json::to_value(runtime.snapshot.desk_threads.as_deref()).unwrap();
        assert_eq!(
            names(&section["bots"][0]["outside"][0]),
            names(&defs["deskOutsidePlace"]["properties"])
        );
    }
}
