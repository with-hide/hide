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
    lines: Vec<ThreadLine>,
    links: Vec<Link>,
}

#[derive(Serialize, Deserialize)]
struct Link {
    number: u64,
    at_ms: u64,
    origin: Option<Origin>,
    #[serde(default)]
    head_is_start: bool,
    source: Option<Source>,
    bot_opener: Option<ThreadOpener>,
    // The destination id is reserved before the first body write. A
    // restart can tell exactly which placements are already on disk.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    moving: bool,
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
    let mut rooms = Rooms::default();
    for line in &index.lines {
        if line.is_conversation() {
            rooms.lines.push(line.clone());
        } else if line.origin.is_some() || line.source.is_some_and(|s| s != Source::Hotkey) {
            rooms.links.push(Link {
                number: line.number,
                at_ms: line.at_ms,
                origin: line.origin,
                head_is_start: line.head_is_start,
                source: line.source,
                bot_opener: matches!(line.opener, ThreadOpener::Bot { .. })
                    .then(|| line.opener.clone()),
                moving: moving.contains(&line.number),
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
    let rooms = read_capped(&layout::desk_rooms_index(dir), INDEX_READ_CAP)?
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
        .map(|link| ((link.number, link.at_ms), link))
        .collect();
    let mut centres = BTreeMap::new();
    for mut line in rooms.lines {
        let n = line.number;
        if !line.is_conversation()
            || Some(n) != checked_conversation_number(line.bot.as_deref())
            || centres.contains_key(&n)
        {
            return Err("invalid conversation line".into());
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
            read_capped(&layout::desk_thread_file(dir, n), BODY_READ_CAP)?
                .map(|bytes| decode_body(&bytes, n))
                .transpose()?
        } else {
            read_body(dir, n)?
        };
        let body = if let Some(mut body) = saved {
            if line.settle_ask(&mut body) {
                restored.rebuilt.push(n);
            }
            body
        } else if fresh {
            ThreadBody::centre(&line)
        } else {
            restored.rebuilt.push(n);
            ThreadBody::lost(&mut line)
        };
        bodies.insert(n, body);
        centres.insert(n, line);
    }
    let mut last: BTreeMap<_, _> = centres
        .keys()
        .map(|n| (*n, bodies[n].conversation.next_id))
        .collect();
    for line in &mut index.lines {
        if let Some(link) = links.get(&(line.number, line.at_ms)) {
            line.origin = link.origin;
            line.head_is_start = link.head_is_start;
            line.source = link.source;
            if let Some(opener) = &link.bot_opener {
                line.opener = opener.clone();
            }
            if link.moving {
                moving.insert(line.number);
            }
            continue;
        }
        if line.source.is_some() || line.origin.is_some() {
            continue;
        }
        changed = true;
        line.source = match line.opener {
            ThreadOpener::Connection { .. } => Some(Source::Connection),
            ThreadOpener::Operator { from: Some(_) } => Some(Source::Program),
            _ => None,
        };
        if line.source.is_some() {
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
            let mut own = bot.own_selection();
            if own.agent.is_none() {
                own = if line.bot.is_some() {
                    bot.selection.clone()
                } else {
                    selection.clone()
                };
            }
            let mut centre = ThreadLine::centre(line.bot.clone(), &bot.name, own, line.at_ms);
            centre.number = n;
            bodies.insert(n, ThreadBody::centre(&centre));
            centre
        });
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
        let post =
            read_body(dir, line.number)?.unwrap_or_else(|| ThreadBody::lost(&mut line.clone()));
        body.place(&post.head, &line.opener);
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
        assert_eq!(start().bodies[&n].conversation.next_id, 2);
        assert_eq!(fs::read(layout::desk_posts_backup(&dir)).unwrap(), old);
    }
}
