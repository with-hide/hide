//! A page of a bot's threads by when each last moved, or of those a word
//! finds, as a phone lists them (bot contract B17, B20): the core's
//! `DeskThreadsPage` with each thread as a phone's row.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::bots::PhoneThreadRow;
use super::{LIST_BUDGET, wire_len};
use crate::model::{DeskThreadHit, DeskThreadRow, DeskThreadSpot};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneThreadsPage {
    /// The one that moved last first.
    pub rows: Vec<PhoneThreadRow>,
    /// Where the words of a find stand, which the core read with no
    /// project's path in them.
    pub hits: Vec<DeskThreadHit>,
    /// Where to go on reading, sent back as `from`; null once every thread
    /// was read.
    pub next: Option<DeskThreadSpot>,
    /// The thread that had moved last, which a later read takes as `until`.
    pub newest: Option<DeskThreadSpot>,
    /// The threads a find could not read whole and found nothing in.
    pub unreadable: Vec<u64>,
}

impl PhoneThreadsPage {
    /// The core's answer to `threads`, as it goes to a phone: the rows that
    /// fit one frame with their hits, the next page going on after the last
    /// of them. The first row always goes, without what its sessions made
    /// and run when they alone pass a frame, so a page is never asked for
    /// again in vain.
    pub fn of_wire(page: Value) -> Result<Self, serde_json::Error> {
        #[derive(Deserialize)]
        struct PageIn {
            rows: Vec<DeskThreadRow>,
            hits: Vec<DeskThreadHit>,
            next: Option<DeskThreadSpot>,
            newest: Option<DeskThreadSpot>,
            unreadable: Vec<u64>,
        }
        let PageIn {
            rows,
            mut hits,
            mut next,
            newest,
            unreadable,
        } = serde_json::from_value(page)?;
        let mut shown: Vec<PhoneThreadRow> = Vec::with_capacity(rows.len());
        let mut room = LIST_BUDGET;
        for row in &rows {
            let hit = hits.iter().find(|hit| hit.thread == row.number);
            let mut row = PhoneThreadRow::of(row);
            if shown.is_empty() && wire_len(&row) > room {
                row.made = Default::default();
                row.work = Default::default();
            }
            let cost = wire_len(&row) + hit.map_or(0, wire_len) + 2;
            if cost > room
                && let Some(last) = shown.last()
            {
                next = Some(DeskThreadSpot {
                    at_unix_ms: last.last_at_unix_ms,
                    thread: last.number,
                    part: None,
                });
                hits.retain(|hit| shown.iter().any(|row| row.number == hit.thread));
                break;
            }
            room = room.saturating_sub(cost);
            shown.push(row);
        }
        Ok(Self {
            rows: shown,
            hits,
            next,
            newest,
            unreadable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::bot_thread::tests::row;
    use super::*;
    use serde_json::json;

    /// A phone gets the rows without what stays on the computer, where the
    /// words of a find stand, and the place it asks on from as the core said
    /// it.
    #[test]
    fn a_find_s_page_reaches_the_phone_as_its_rows_and_hits() {
        let next = json!({"at_unix_ms": 5, "thread": 2, "part": 1});
        let page = PhoneThreadsPage::of_wire(json!({
            "rows": [row(2)],
            "hits": [{"thread": 2, "item": 7, "text": "see acme"}],
            "next": next, "newest": {"at_unix_ms": 9, "thread": 4}, "unreadable": [3],
        }))
        .unwrap();
        let wire = serde_json::to_value(&page).unwrap();
        assert_eq!(wire["rows"][0]["number"], 2);
        assert_eq!(
            wire["hits"],
            json!([{"thread": 2, "item": 7, "text": "see acme"}])
        );
        assert_eq!(wire["next"], next);
        assert_eq!(wire["newest"], json!({"at_unix_ms": 9, "thread": 4}));
        assert_eq!(wire["unreadable"], json!([3]));
        assert!(!wire.to_string().contains("secret"));
    }

    fn paged(rows: Value, hits: Value, next: Value) -> PhoneThreadsPage {
        PhoneThreadsPage::of_wire(json!({
            "rows": rows, "hits": hits, "next": next, "newest": null, "unreadable": [],
        }))
        .unwrap()
    }

    /// Rows too long together for one frame are read in more pages, none of
    /// them lost: each goes on after the last row the page before sent, and
    /// a hit comes with its own row.
    #[test]
    fn rows_past_one_frame_are_read_on_from_the_last_sent() {
        let long = |number: u64| {
            let mut row = row(number);
            row["title"] = json!("가".repeat(LIST_BUDGET / 9));
            row["last_at_unix_ms"] = json!(number * 10);
            row
        };
        let rows: Vec<Value> = (1..=5).rev().map(long).collect();
        let hits: Vec<Value> = (1..=5)
            .map(|thread| json!({"thread": thread, "text": "here"}))
            .collect();
        let end = json!({"at_unix_ms": 10, "thread": 1});
        let page =
            paged(json!(rows), json!(hits), json!(end));
        let numbers: Vec<u64> = page.rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [5, 4]);
        assert_eq!(
            serde_json::to_value(page.next).unwrap(),
            json!({"at_unix_ms": 40, "thread": 4})
        );
        let found: Vec<u64> = page.hits.iter().map(|hit| hit.thread).collect();
        assert_eq!(found, [4, 5]);
        assert!(wire_len(&page) <= super::super::FRAME_LIMIT);

        let last = paged(json!([long(1)]), json!([]), json!(null));
        assert_eq!((last.rows.len(), last.next), (1, None));
        // A find that read its share and found nothing still says where to
        // go on.
        let quiet =
            paged(json!([]), json!([]), json!(end));
        assert_eq!(serde_json::to_value(quiet.next).unwrap(), end);

        // One row too long by what its sessions made goes without it.
        let mut full = row(6);
        full["made"]["outputs"] = json!(
            (0..60)
                .map(|at| json!({
                    "id": format!("v{at}"), "kind": "doc", "label": "가".repeat(LIST_BUDGET / 90),
                    "seen": false,
                }))
                .collect::<Vec<_>>()
        );
        let page =
            paged(json!([full]), json!([]), json!(null));
        assert_eq!(page.rows[0].number, 6);
        assert!(wire_len(&page) <= super::super::FRAME_LIMIT);
    }
}
