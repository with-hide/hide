//! The post index is still the index an older Hide reads and rewrites.
//! Split off only what it cannot keep. The runtime has one set of lines.
//! The existing root writer orders the two projections after every body.
use super::*;
use crate::desk::bots::{BotList, DEFAULT_BOT, checked_conversation_number};
use crate::model::{
    DeskSelection, DeskThreadAskedIn, DeskThreadOpenedBy, DeskThreadOrigin as Origin,
    DeskThreadSource as Source,
};
use hide_kit::layout;
use std::collections::BTreeSet;

#[derive(Default, Serialize, Deserialize)]
struct Rooms {
    /// Only higher numbers can have been created on an older host.
    #[serde(default)]
    next_number: u64,
    lines: Vec<ThreadLine>,
    links: Vec<Link>,
}

#[derive(Serialize, Deserialize)]
struct Link {
    number: u64,
    at_ms: u64,
    #[serde(default, deserialize_with = "known")]
    origin: Option<Origin>,
    #[serde(default)]
    head_is_start: bool,
    #[serde(default, deserialize_with = "known")]
    source: Option<Source>,
    #[serde(default, deserialize_with = "known")]
    bot_opener: Option<ThreadOpener>,
    // The destination id is reserved before the first body write. A
    // restart can tell exactly which placements are already on disk.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    moving: bool,
}

// A later host's new author or place does not invalidate unrelated lines.
fn known<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    d: D,
) -> Result<Option<T>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(d)?;
    Ok(value.and_then(|value| match serde_json::from_value(value) {
        Ok(value) => Some(value),
        Err(_) => {
            crate::diagnostic!(
                serde_json::json!({"component":"desk","kind":"desk.unknown_room_link"})
            );
            None
        }
    }))
}

pub(super) fn posts(index: &ThreadIndex) -> ThreadIndex {
    let mut posts = index.clone();
    posts.lines.retain(|line| !line.is_conversation());
    for line in &mut posts.lines {
        line.origin = None;
        if line.source != Some(Source::Hotkey) {
            line.source = None;
        }
        if matches!(line.opener, ThreadOpener::Bot { .. }) {
            line.opener = ThreadOpener::default();
        }
    }
    posts
}

pub(super) fn companions(path: &Path, file: Option<&ThreadFile>) -> Result<(), String> {
    if let Some(ThreadFile::Index(index)) = file {
        return save(
            path.parent().ok_or("missing thread folder")?,
            index,
            &BTreeSet::new(),
        );
    }
    archive::companions(path, file)
}

fn save(dir: &Path, index: &ThreadIndex, moving: &BTreeSet<u64>) -> Result<(), String> {
    let mut rooms = Rooms {
        next_number: index.next_number,
        ..Default::default()
    };
    for line in &index.lines {
        if line.is_conversation() {
            rooms.lines.push(line.clone());
        } else if line.source != Some(Source::Hotkey) {
            rooms.links.push(Link {
                number: line.number,
                at_ms: line.at_ms,
                origin: line.origin,
                head_is_start: line.head_is_start,
                source: line.source,
                bot_opener: matches!(line.opener, ThreadOpener::Bot { .. })
                    .then(|| line.opener.clone()),
                moving: line.moving || moving.contains(&line.number),
            });
        }
    }
    let bytes = serde_json::to_vec(&File {
        schema_version: SCHEMA_VERSION,
        value: rooms,
    })
    .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > INDEX_READ_CAP {
        return Err("room index exceeds read limit".into());
    }
    crate::latest_file::write_bytes(&layout::desk_rooms_index(dir), &bytes)
}

pub(in crate::desk) fn restore(
    dir: &Path,
    bots: &BotList,
    selection: &DeskSelection,
    restored: &mut ThreadsRestored,
) -> Result<(), String> {
    let mut rooms = read_capped(&layout::desk_rooms_index(dir), INDEX_READ_CAP)?
        .map(|bytes| decode::<Rooms>(&bytes))
        .transpose()?
        .unwrap_or_default();
    let index = &mut restored.index;
    let bodies = &mut restored.bodies;
    let mut moving = BTreeSet::new();
    let mut changed = false;
    let links: BTreeMap<_, _> = rooms
        .links
        .into_iter()
        .map(|link| (link.number, link))
        .collect();
    // If only the body made it to disk, adopt it before placing anything.
    // This includes the very first shortcut, before either index existed.
    for bot in bots.live() {
        let n = checked_conversation_number(Some(&bot.id)).ok_or("invalid bot number")?;
        if rooms.lines.iter().any(|line| line.number == n) {
            continue;
        }
        // If the file cannot be inspected, let the per-room read below
        // report the error. Never create an empty room over that file.
        if layout::desk_thread_file(dir, n)
            .try_exists()
            .unwrap_or(true)
            || dir
                .join(layout::desk_thread_parts(n))
                .try_exists()
                .unwrap_or(true)
        {
            let owner = (!bot.is_default()).then(|| bot.id.clone());
            let mut line = centre(bot, owner, selection, 0);
            line.number = n;
            rooms.lines.push(line);
            restored.marked = true;
        }
    }
    let mut centres = BTreeMap::new();
    for mut line in rooms.lines {
        let n = line.number;
        if !line.is_conversation()
            || Some(n) != checked_conversation_number(line.bot.as_deref())
            || centres.contains_key(&n)
        {
            return Err("invalid conversation line".into());
        }
        if bots
            .get(line.bot.as_deref().unwrap_or(DEFAULT_BOT))
            .is_none()
        {
            // The older app removed its bot. Never let its room fall back
            // to the default bot, even before the next normal save.
            restored.marked = true;
            continue;
        }
        let fresh = links.values().any(|link| {
            link.moving
                && link
                    .origin
                    .is_some_and(|o| o.conversation == n && o.item == 1)
        });
        // A stop while the first body is being written can leave parts
        // without a committed tail. Rebuild that first batch from posts,
        // never synthesize a recovery gap in a reserved item range.
        let saved = if fresh {
            read_capped(&layout::desk_thread_file(dir, n), BODY_READ_CAP)
                .and_then(|bytes| bytes.map(|bytes| decode_body(&bytes, n)).transpose())
        } else {
            read_body(dir, n)
        };
        match saved {
            Ok(Some(mut body)) => {
                if line.at_ms == 0 {
                    line.at_ms = body.head.at_ms;
                    line.summarize(&body);
                }
                if line.settle_ask(&mut body) {
                    restored.rebuilt.push(n);
                }
                bodies.insert(n, body);
            }
            Ok(None) if fresh => {
                bodies.insert(n, ThreadBody::centre(&line));
            }
            Ok(None) => {
                restored.rebuilt.push(n);
                bodies.insert(n, ThreadBody::lost(&mut line));
            }
            Err(reason) => unreadable(n, &reason),
        }
        centres.insert(n, line);
    }
    // A deletion, cancellation or sweep commits the link removal before
    // the older projection. A stop there cannot resurrect the old post.
    let before = index.lines.len();
    index.lines.retain(|line| {
        line.number >= rooms.next_number
            || line.source == Some(Source::Hotkey)
            || links.contains_key(&line.number)
    });
    if before != index.lines.len() {
        restored.marked = true;
        bodies.retain(|n, _| {
            centres.contains_key(n) || index.lines.iter().any(|line| line.number == *n)
        });
    }
    let mut last: BTreeMap<_, _> = centres
        .keys()
        .filter_map(|n| Some((*n, bodies.get(n)?.conversation.next_id)))
        .collect();
    for line in &mut index.lines {
        if let Some(link) = links
            .get(&line.number)
            .filter(|link| link.at_ms == line.at_ms)
        {
            line.origin = link.origin;
            line.head_is_start = link.head_is_start;
            line.source = link.source;
            if let Some(opener) = &link.bot_opener {
                line.opener = opener.clone();
            }
            if !link.moving {
                continue;
            }
            if let Some(origin) = link.origin {
                if let Some(high) = last.get_mut(&origin.conversation) {
                    *high = (*high).max(origin.item);
                    moving.insert(line.number);
                } else {
                    line.moving = true;
                }
                continue;
            }
        }
        if line.source.is_some() || line.origin.is_some() {
            continue;
        }
        line.source = match line.opener {
            ThreadOpener::Connection { .. } => Some(Source::Connection),
            ThreadOpener::Operator { from: Some(_) } => Some(Source::Program),
            _ => None,
        };
        if line.source.is_some() {
            changed = true;
            continue;
        }
        let Some(bot) = bots.get(line.bot.as_deref().unwrap_or(DEFAULT_BOT)) else {
            continue;
        };
        if bot.deleting {
            continue;
        }
        let n = checked_conversation_number(line.bot.as_deref()).ok_or("invalid bot number")?;
        centres.entry(n).or_insert_with(|| {
            let mut centre = centre(bot, line.bot.clone(), selection, line.at_ms);
            centre.number = n;
            bodies.insert(n, ThreadBody::centre(&centre));
            centre
        });
        if !bodies.contains_key(&n) {
            // A repair can finish this bot's move on the next start.
            changed |= !links.contains_key(&line.number);
            line.moving = true;
            continue;
        }
        changed = true;
        let item = last.entry(n).or_default();
        *item += 1;
        line.head_is_start = true;
        line.origin = Some(Origin {
            conversation: n,
            item: *item,
            asked_in: DeskThreadAskedIn::Thread,
            opened_by: if line.opener.automation().is_some() {
                DeskThreadOpenedBy::Automation
            } else {
                DeskThreadOpenedBy::Operator
            },
        });
        moving.insert(line.number);
    }
    index.lines.extend(centres.into_values());
    sweep_rooms(dir, bots);
    if changed {
        let bytes = read_capped(&layout::desk_threads_index(dir), INDEX_READ_CAP)?
            .ok_or("post index missing")?;
        keep_first_copy(&layout::desk_posts_backup(dir), &bytes)?;
        save(dir, index, &moving)?;
    }
    if moving.is_empty() {
        return Ok(());
    }
    finish(dir, restored, &moving)
}

fn unreadable(thread: u64, reason: &str) {
    crate::diagnostic!(
        serde_json::json!({"component":"desk","kind":"desk.thread_unreadable","thread":thread,"message":reason})
    );
}

fn centre(
    bot: &crate::desk::bots::Bot,
    owner: Option<String>,
    selection: &DeskSelection,
    at_ms: u64,
) -> ThreadLine {
    let mut own = bot.own_selection();
    if own.agent.is_none() {
        own = if owner.is_some() {
            bot.selection.clone()
        } else {
            selection.clone()
        };
    }
    ThreadLine::centre(owner, &bot.name, own, at_ms)
}

fn sweep_rooms(dir: &Path, bots: &BotList) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(n) = name
            .to_str()
            .and_then(|s| s.strip_suffix(".json").or_else(|| s.strip_suffix(".parts")))
            .and_then(|s| s.strip_prefix("room-"))
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        let Some(id) = n.checked_sub(layout::DESK_CONVERSATION_BASE) else {
            continue;
        };
        if id == 0 || id >= bots.next_id || bots.get(&crate::desk::bots::made_id(id)).is_some() {
            continue;
        }
        if let Err(reason) = archive::remove(dir, n) {
            unreadable(n, &reason);
        }
        if let Err(e) = std::fs::remove_file(layout::desk_thread_file(dir, n))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            unreadable(n, &e.to_string());
        }
    }
}

fn finish(
    dir: &Path,
    restored: &mut ThreadsRestored,
    moving: &BTreeSet<u64>,
) -> Result<(), String> {
    let mut touched = BTreeSet::new();
    for line in &restored.index.lines {
        if !moving.contains(&line.number) {
            continue;
        }
        let origin = line.origin.ok_or("missing starting message")?;
        touched.insert(origin.conversation);
        let body = restored
            .bodies
            .get_mut(&origin.conversation)
            .ok_or("missing conversation")?;
        if body.conversation.next_id >= origin.item {
            continue;
        }
        if body.conversation.next_id + 1 != origin.item {
            return Err("unexpected message gap".into());
        }
        let post = read_body(dir, line.number)
            .unwrap_or_else(|reason| {
                unreadable(line.number, &reason);
                None
            })
            .unwrap_or_else(|| ThreadBody::lost(&mut line.clone()));
        body.place(&post.head, line);
        if body.conversation.archive.full() {
            write(
                &layout::desk_thread_file(dir, body.number),
                &ThreadFile::Body(Box::new(body.clone())),
            )?;
        }
    }
    for line in &mut restored.index.lines {
        if touched.contains(&line.number) {
            let body = &restored.bodies[&line.number];
            line.summarize(body);
            write(
                &layout::desk_thread_file(dir, body.number),
                &ThreadFile::Body(Box::new(body.clone())),
            )?;
        }
    }
    save(dir, &restored.index, &BTreeSet::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_move_survives_both_sides_of_the_body_write_and_a_downgrade() {
        let root = tempfile::tempdir().unwrap();
        let dir = layout::desk_threads_dir(root.path());
        fs::create_dir_all(&dir).unwrap();
        let mut posts = ThreadIndex::default();
        let index = layout::desk_threads_index(&dir);
        let append = |posts: &mut ThreadIndex, text: &str, opener: ThreadOpener| {
            let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), text, &[]);
            line.number = posts.next_number;
            line.opener = opener;
            // An old post can reuse a key after a delete. Its reserved
            // placement belongs to that post, not a shortcut retry.
            line.intent = Some("same key".into());
            line.seen = 11;
            line.session = Some("existing".into());
            posts.next_number += 1;
            let mut body = ThreadBody::centre(&line);
            body.head.text = text.into();
            body.head.item = body.conversation.next_id();
            write(
                &layout::desk_thread_file(&dir, line.number),
                &ThreadFile::Body(Box::new(body)),
            )
            .unwrap();
            posts.lines.push(line);
            write(&index, &ThreadFile::Index(posts.clone())).unwrap();
        };
        append(&mut posts, "first", Default::default());
        append(
            &mut posts,
            "outside",
            ThreadOpener::Connection {
                id: "c".into(),
                name: "bridge".into(),
            },
        );
        let old = fs::read(&index).unwrap();
        let n = layout::DESK_CONVERSATION_BASE;
        let start = || {
            let loaded = crate::desk::restore(root.path()).threads_restored;
            assert_eq!(loaded.unreadable, None);
            loaded
        };
        let got = start();
        assert_eq!(got.index.lines[0].session.as_deref(), Some("existing"));
        assert_eq!(got.index.lines[1].source, Some(Source::Connection));
        assert!(got.index.lines[1].origin.is_none());
        assert_eq!(got.bodies[&n].conversation.next_id, 1);
        assert_eq!(got.index.lines[0].origin.unwrap().item, 1);
        assert!(got.index.lines.last().unwrap().session.is_none());
        assert_eq!(fs::read(&index).unwrap(), old);
        let interrupted = || save(&dir, &got.index, &BTreeSet::from([1])).unwrap();
        interrupted();
        fs::remove_file(layout::desk_thread_file(&dir, n)).unwrap();
        assert_eq!(start().bodies[&n].conversation.next_id, 1);
        interrupted();
        assert_eq!(start().bodies[&n].conversation.next_id, 1);
        append(&mut posts, "on the older computer", Default::default());
        assert_eq!(start().index.lines[2].origin.unwrap().item, 2);
        assert!(start().index.lines[0].head_is_start);
        let latest = start();
        assert_eq!(latest.bodies[&n].conversation.next_id, 2);
        assert!(
            matches!(&latest.bodies[&n].conversation.items[1], DeskItem::User {text,..} if text == "on the older computer")
        );
        assert_eq!(fs::read(layout::desk_posts_backup(&dir)).unwrap(), old);

        // A newer host can add a kind this build cannot display. It
        // must not disable the bot or cause an already linked post to move.
        let path = layout::desk_rooms_index(&dir);
        let mut saved: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        saved["links"][0]["origin"]["opened_by"] = "future".into();
        saved["links"][1]["source"] = "future".into();
        fs::write(path, serde_json::to_vec(&saved).unwrap()).unwrap();
        let compatible = start();
        assert_eq!(compatible.bodies[&n].conversation.next_id, 2);
        assert_eq!(compatible.index.lines[2].origin.unwrap().item, 2);
    }

    #[test]
    fn a_bad_post_and_a_missing_one_keep_their_titles_and_a_bad_room_only_stops_its_bot() {
        let root = tempfile::tempdir().unwrap();
        let dir = layout::desk_threads_dir(root.path());
        fs::create_dir_all(&dir).unwrap();
        let mut bots = BotList::of(&Default::default());
        let mut other = bots.bots[0].clone();
        other.id = "b1".into();
        other.name = "Other".into();
        bots.bots.push(other);
        bots.next_id = 2;
        fs::write(
            layout::desk_bots_store(root.path()),
            crate::desk::bots::encode_for_test(&bots),
        )
        .unwrap();
        let mut posts = ThreadIndex::default();
        for n in 1..=1_000 {
            let mut line = ThreadLine::new(n, Some(AdapterId::CLAUDE), &format!("post {n}"), &[]);
            line.number = n;
            if n > 400 {
                line.bot = Some("b1".into());
            }
            match n {
                1 => line.stopped = Some(ThreadStopped::Failed),
                2 => {
                    line.ask = Some(ThreadAsk {
                        item: 11,
                        at_ms: 1,
                        question: "Which?".into(),
                        choices: vec![],
                        session: None,
                        screen: None,
                        screen_host: None,
                    })
                }
                3 => line.line_since_ms = Some(17),
                _ => {}
            }
            // The affected live lines have bodies; all other missing files
            // exercise the same recovery path as a missing archived post.
            if n <= 3 {
                let mut body = ThreadBody::centre(&line);
                body.head.text = line.text.clone();
                write(
                    &layout::desk_thread_file(&dir, n),
                    &ThreadFile::Body(Box::new(body)),
                )
                .unwrap();
            }
            posts.next_number += 1;
            posts.lines.push(line);
        }
        let bad = layout::desk_thread_file(&dir, 41);
        fs::write(&bad, b"{").unwrap();
        write(
            &layout::desk_threads_index(&dir),
            &ThreadFile::Index(posts.clone()),
        )
        .unwrap();
        let start = || crate::desk::restore(root.path()).threads_restored;
        let got = start();
        assert_eq!(got.unreadable, None);
        let room = layout::DESK_CONVERSATION_BASE;
        let other = room + 1;
        assert_eq!(got.index.lines[0].stopped, Some(ThreadStopped::Failed));
        assert_eq!(got.index.lines[1].ask.as_ref().unwrap().question, "Which?");
        assert_eq!(got.index.lines[2].line_since_ms, Some(17));
        assert_eq!(got.bodies[&room].conversation.next_id, 400);
        assert_eq!(got.bodies[&other].conversation.next_id, 600);
        assert!(!got.bodies[&other].conversation.archive.empty());
        for n in [41, 42] {
            assert!(
                matches!(&got.bodies[&room].conversation.items[n-1], DeskItem::User{text,..} if text == &format!("post {n}"))
            );
        }
        assert_eq!(fs::read(bad).unwrap(), b"{");
        fs::write(layout::desk_thread_file(&dir, room), b"{").unwrap();
        let got = start();
        assert_eq!(got.unreadable, None);
        assert!(!got.bodies.contains_key(&room));
        assert_eq!(got.bodies[&other].conversation.next_id, 600);
        assert!(got.index.lines.iter().any(|line| line.number == room));
        // A host before rooms removes the other bot, its posts and no
        // room files. Returning must not assign its words to the default.
        bots.bots.pop();
        fs::write(
            layout::desk_bots_store(root.path()),
            crate::desk::bots::encode_for_test(&bots),
        )
        .unwrap();
        posts.lines.truncate(400);
        write(&layout::desk_threads_index(&dir), &ThreadFile::Index(posts)).unwrap();
        let got = start();
        assert!(!got.index.lines.iter().any(|line| line.number == other));
        assert!(!layout::desk_thread_file(&dir, other).exists());
        assert!(!dir.join(layout::desk_thread_parts(other)).exists());
        assert_eq!(
            fs::read(layout::desk_thread_file(&dir, room)).unwrap(),
            b"{"
        );
    }

    #[test]
    fn an_interrupted_shortcut_reuses_its_item_and_a_removed_link_stays_removed() {
        let root = tempfile::tempdir().unwrap();
        let dir = layout::desk_threads_dir(root.path());
        fs::create_dir_all(&dir).unwrap();
        let n = layout::DESK_CONVERSATION_BASE;
        let mut line = ThreadLine::centre(None, "Hide", Default::default(), 1);
        line.number = n;
        let mut room = ThreadBody::centre(&line);
        let mut post = ThreadLine::new(1, Some(AdapterId::CLAUDE), "straight", &[]);
        post.number = 1;
        post.intent = Some("same".into());
        let mut body = ThreadBody::centre(&post);
        body.head.text = "straight".into();
        assert_eq!(room.place(&body.head, &post), 1);
        write(
            &layout::desk_thread_file(&dir, n),
            &ThreadFile::Body(Box::new(room)),
        )
        .unwrap();
        let start = || crate::desk::restore(root.path()).threads_restored;
        let mut got = start();
        let room = got.bodies.get_mut(&n).unwrap();
        assert_eq!(room.place(&body.head, &post), 1);
        assert_eq!(room.conversation.items.len(), 1);
        // Stop after removing the link but before the old projection lands.
        // A deleted terminal post cannot be imported as an operator message.
        got.index.next_number = 3;
        save(&dir, &got.index, &BTreeSet::new()).unwrap();
        let mut terminal = post.clone();
        terminal.number = 2;
        terminal.intent = None;
        let mut old = got.index;
        old.lines.extend([post, terminal]);
        write(&layout::desk_threads_index(&dir), &ThreadFile::Index(old)).unwrap();
        let got = start();
        assert_eq!(got.index.lines.len(), 1);
        assert_eq!(got.bodies[&n].conversation.next_id, 1);
    }
}
