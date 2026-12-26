//! The Overview's 모아보기.

use super::{Written, assert_described, text, value};
use crate::dashboard::Group;
use crate::model::{
    DashboardAnswer, DashboardPageKind, DashboardPageRow, DashboardPageState, DashboardSnapshot,
    DashboardView,
};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![("Dashboard", value(dashboard_snapshot()))]
}

pub(super) fn dashboard_snapshot() -> DashboardSnapshot {
    DashboardSnapshot {
        pages: vec![
            DashboardPageRow {
                id: text("page-1"),
                device_id: text("device_id"),
                checkout_path: Some(text("checkout_path")),
                kind: DashboardPageKind::Address,
                group: Group::Pinned,
                name: Some(text("name")),
                title: Some(text("title")),
                label: text("localhost:3000"),
                grant: None,
                served: true,
                state: DashboardPageState::Off,
                at_unix_ms: 1,
                stopped_unix_ms: Some(2),
                still: Some(text("still")),
                stays: false,
            },
            DashboardPageRow {
                id: text("page-2"),
                device_id: text("device_id"),
                checkout_path: None,
                kind: DashboardPageKind::Outside,
                group: Group::Made,
                name: None,
                title: None,
                label: text("report.html"),
                grant: Some(text("grant")),
                served: false,
                state: DashboardPageState::Missing,
                at_unix_ms: 1,
                stopped_unix_ms: None,
                still: None,
                stays: true,
            },
        ],
        answers: vec![DashboardAnswer {
            request_id: text("request_id"),
            reason: Some(text("reason")),
            id: Some(text("page-1")),
            view: Some(DashboardView {
                device_id: text("device_id"),
                path: text("path"),
                display_id: text("display_id"),
            }),
        }],
    }
}
