//! Values of the generated snapshot parts as serde writes them, which the
//! contract is held to. Every field is filled, and named here so that a new
//! one does not compile until it is, and between them the values of a part
//! meet every type it brings.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use hide_agent_hooks::mcp::{Reach, Remote, Server};
use hide_kit::store::{
    AdoptConfirmation, Carried, CarriedFile, CarriedItem, Cell, CellFailure, CellState,
    ChangeOutcome, Column, FileEntry, FoundCopy, FoundSkill, ItemKind, ItemReport, Latest, McpBody,
    McpPreview, PastedPick, PastedServer, Preview, Sealed, Source, SourceSpec, StoreChange,
    StorePassRefusal, StoreRefusal, StoreRefusalCause, StoreReport, TrashCause, TrashReport,
    Unmanaged, UpdateDiff, Version,
};
use serde::Serialize;
use serde_json::Value;

use crate::agent_profiles::AnswerState;
use crate::model::StoreAnswer;
use crate::runtime::{StoreAskSnapshot, StoreAskWhat};

/// Each value beside the name of its type in the contract.
pub(super) fn all() -> Vec<(&'static str, Value)> {
    store()
}

fn value(written: impl Serialize) -> Value {
    serde_json::to_value(written).expect("a snapshot part serializes")
}

fn text(words: &str) -> String {
    words.to_owned()
}

fn store() -> Vec<(&'static str, Value)> {
    vec![
        ("StoreReport", value(report())),
        ("StoreReport", value(StoreReport::default())),
        ("StoreAnswer", value(answer())),
        (
            "StoreAnswer",
            value(StoreAnswer {
                outcomes: Vec::new(),
                refused: None,
                ..answer()
            }),
        ),
        (
            "StoreAsk",
            value(StoreAskSnapshot {
                id: text("ask-1"),
                device_id: text("device"),
                pane_id: text("pane"),
                since_unix_ms: 1,
                what: StoreAskWhat::AddMcp { server: remote() },
            }),
        ),
    ]
}

fn local() -> Server {
    Server {
        name: text("files"),
        reach: Reach::Local {
            command: text("npx"),
            args: vec![text("-y")],
            env: vec![text("TOKEN")],
        },
    }
}

fn remote() -> Server {
    Server {
        name: text("docs"),
        reach: Reach::Remote {
            transport: Remote::Http,
            url: text("https://example.com/mcp"),
            headers: vec![text("Authorization")],
        },
    }
}

fn git() -> Source {
    Source::Git {
        url: text("https://git.example.com/acme/skills"),
        path: text("style"),
        reference: Some(text("main")),
        commit: text("0123456789abcdef"),
        tag: Some(text("v1.0")),
    }
}

fn report() -> StoreReport {
    StoreReport {
        columns: BTreeMap::from([(
            ItemKind::Skill,
            vec![Column {
                id: text("claude"),
                agents: vec![text("claude")],
                also: vec![text("grok")],
            }],
        )]),
        items: vec![ItemReport {
            id: text("mcp:files"),
            kind: ItemKind::Mcp,
            name: text("files"),
            owner: Some(text("acme")),
            source: git(),
            version: Version::Tag(text("v1.0")),
            update: Some(Version::Unpinned),
            on: true,
            off_for: BTreeSet::from([text("grok")]),
            folder_missing: true,
            description: Some(text("words")),
            files: vec![FileEntry {
                path: text("SKILL.md"),
                size: 1,
                executable: true,
            }],
            server: Some(local()),
            empty_keys: vec![text("TOKEN")],
            digest: text("digest"),
            cells: vec![Cell {
                column: text("claude"),
                state: CellState::Failed,
                reason: Some(text("reason")),
                failure: Some(CellFailure::Keys),
                changed_at_unix_ms: Some(1),
                place: Some(text("place")),
                path: Some(text("/path")),
                server: Some(local()),
            }],
        }],
        unmanaged: vec![Unmanaged {
            kind: ItemKind::Skill,
            name: text("style"),
            copies: vec![FoundCopy {
                place: text("place"),
                agents: vec![text("claude")],
                profiles: vec![text("work")],
                path: text("/path"),
                link: Some(text("/link")),
                digest: text("digest"),
                refused: Some(text("too large")),
                server: Some(local()),
            }],
            same: true,
        }],
        trash: vec![TrashReport {
            id: text("trash"),
            kind: ItemKind::Skill,
            name: text("style"),
            at_unix_ms: 1,
            cause: TrashCause::Replaced {
                place: text("place"),
                path: PathBuf::from("/path"),
            },
        }],
        previews: vec![Preview {
            id: text("preview"),
            source: SourceSpec::Git {
                url: text("acme/skills"),
            },
            url: Some(text("https://git.example.com/acme/skills")),
            commit: Some(text("0123456789abcdef")),
            tag: Some(text("v1.0")),
            reference: Some(text("main")),
            skills: vec![FoundSkill {
                name: text("style"),
                path: text("style"),
                description: Some(text("words")),
                digest: text("digest"),
                taken: true,
            }],
            agents: vec![text("claude")],
            at_unix_ms: 1,
        }],
        diffs: vec![UpdateDiff {
            id: text("diff"),
            item: text("skill:style"),
            from: Version::Tag(text("v1.0")),
            to: Version::Commit(text("0123456")),
            commit: text("0123456789abcdef"),
            summary: vec![text("subject")],
            at_unix_ms: 1,
        }],
        mcp_previews: vec![McpPreview {
            id: text("paste"),
            servers: vec![PastedServer {
                server: remote(),
                given: vec![text("Authorization")],
                taken: true,
                agents: vec![text("claude")],
            }],
            at_unix_ms: 1,
        }],
        checked_at_unix_ms: Some(1),
        follows: true,
        outcomes: vec![outcome(StoreChange::CheckUpdates)],
        refused: Some(text("sentence")),
        refusal: Some(StorePassRefusal::Unreadable),
        home: Some(text("/home")),
        avatars: BTreeMap::from([(text("acme"), text("data:image/png;base64,"))]),
    }
}

fn refusal() -> StoreRefusal {
    StoreRefusal {
        cause: StoreRefusalCause::Differs,
        reason: text("sentence"),
    }
}

fn outcome(change: StoreChange) -> ChangeOutcome {
    ChangeOutcome {
        change,
        refused: Some(refusal()),
        made: Some(text("preview")),
    }
}

fn answer() -> StoreAnswer {
    let carried = |content| StoreChange::Receive {
        item: Box::new(CarriedItem {
            kind: ItemKind::Skill,
            name: text("style"),
            source: git(),
            on: true,
            off_for: BTreeSet::from([text("grok")]),
            latest: Some(Latest {
                commit: text("0123456789abcdef"),
                tag: Some(text("v1.1")),
            }),
            content,
        }),
    };
    let changes = vec![
        StoreChange::Adopt {
            kind: ItemKind::Mcp,
            name: text("files"),
            from: Some(text("place")),
            confirmed: Some(AdoptConfirmation::Mcp { server: local() }),
        },
        carried(Carried::Skill {
            files: vec![CarriedFile {
                path: text("SKILL.md"),
                executable: true,
                data: text("AA=="),
            }],
        }),
        carried(Carried::Mcp {
            body: McpBody { server: local() },
        }),
        StoreChange::ReadMcp {
            text: Sealed::new("paste"),
        },
        StoreChange::AddMcp {
            server: remote(),
            keys: BTreeMap::from([(text("Authorization"), Sealed::new("key"))]),
            from: Some(PastedPick {
                preview: text("paste"),
                index: 0,
            }),
        },
    ];
    StoreAnswer {
        request_id: text("request"),
        device_id: text("device"),
        state: AnswerState::Done,
        outcomes: changes.into_iter().map(outcome).collect(),
        refused: Some(refusal()),
    }
}
