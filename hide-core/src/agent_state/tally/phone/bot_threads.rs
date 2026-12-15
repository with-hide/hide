//! A page of a bot's threads by when each last moved, or of those a word
//! finds, as a phone lists them (bot contract B17, B20): the core's
//! `DeskThreadsPage` with each thread as a phone's row.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::bot_thread::pathless;
use super::bots::PhoneThreadRow;
use crate::model::{DeskThreadHit, DeskThreadRow, DeskThreadSpot};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneThreadsPage {
    /// The one that moved last first.
    pub rows: Vec<PhoneThreadRow>,
    /// Where the words of a find stand, a project's path in them left on
    /// the computer.
    pub hits: Vec<DeskThreadHit>,
    /// Where to go on reading, sent back as `from`; null once every thread
    /// was read.
    pub next: Option<DeskThreadSpot>,
}

impl PhoneThreadsPage {
    /// The core's answer to `threads`, as it goes to a phone.
    pub fn of_wire(page: Value) -> Result<Self, serde_json::Error> {
        #[derive(Deserialize)]
        struct PageIn {
            rows: Vec<DeskThreadRow>,
            hits: Vec<DeskThreadHit>,
            next: Option<DeskThreadSpot>,
        }
        let PageIn { rows, hits, next } = serde_json::from_value(page)?;
        Ok(Self {
            rows: rows.iter().map(PhoneThreadRow::of).collect(),
            hits: hits
                .into_iter()
                .map(|hit| DeskThreadHit {
                    text: pathless(&hit.text),
                    ..hit
                })
                .collect(),
            next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::bot_thread::tests::row;
    use super::*;
    use serde_json::json;

    /// A phone gets the rows without what stays on the computer, the words
    /// a find names where they stand, and the place it asks on from as the
    /// core said it.
    #[test]
    fn a_find_s_page_reaches_the_phone_as_its_rows_and_hits() {
        let next = json!({"at_unix_ms": 5, "thread": 2, "part": 1});
        let page = PhoneThreadsPage::of_wire(json!({
            "rows": [row(2)],
            "hits": [{"thread": 2, "item": 7, "text": "see @project(/secret/acme acme)"}],
            "next": next,
        }))
        .unwrap();
        let wire = serde_json::to_value(&page).unwrap();
        assert_eq!(wire["rows"][0]["number"], 2);
        assert_eq!(
            wire["hits"],
            json!([{"thread": 2, "item": 7, "text": "see @project(acme acme)"}])
        );
        assert_eq!(wire["next"], next);
        assert!(!wire.to_string().contains("secret"));
    }
}
