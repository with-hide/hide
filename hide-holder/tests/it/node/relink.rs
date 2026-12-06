//! A node that outlives its links, as a guest's does
//! (`hided/src/guest_node`), keeps one pane owner across them, while the
//! core opens a new engine, with a new `LinkPanes`, for each link
//! (`hide_core::engine::own::open_device`).

use super::*;
use hide_host::pane_holders::PaneSlot;
use hide_node_link::link_panes::LinkPanes;
use hide_node_link::protocol::Call;
use hide_node_link::{LinkAnswer, LinkError, NodeLink};

/// One link to the resident node: each pane call is answered from the slot
/// every link shares, as `hide_host::serve` answers a guest's links.
struct Linked(PaneSlot);

impl NodeLink for Linked {
    fn call(&self, call: Call, _: Duration) -> Result<LinkAnswer, LinkError> {
        let Call::Pane { call } = call else {
            return Err(LinkError::NotConnected(
                "this test's link carries pane calls only".to_owned(),
            ));
        };
        hide_host::pane_holders::answer(&self.0, call)
            .map(LinkAnswer::Parsed)
            .map_err(LinkError::Refused)
    }
}

/// After a device reconnected, the first new tabs on it failed: the new
/// link numbered its requests from one again, under the same owner, whose
/// numbers up to the last link's highest were already finished.
#[test]
fn a_node_linked_again_starts_the_next_pane_at_once() {
    let folder = Folder::new();
    let Node {
        service,
        holders,
        screens: _screens,
        reports: _reports,
        owner,
    } = Node::start(folder.home.path(), &folder.state);
    drop(owner);
    let service = Arc::new(service);
    // As a guest's node: its holders owned once, for every link.
    let slot = PaneSlot::holding(Arc::new(LocalPanes::new(
        Arc::new(holders),
        Arc::clone(&service),
        PaneShell::Fixed(shell()),
    )));
    slot.own(HANG_LIMIT).unwrap();
    let link = || LinkPanes::new(Arc::new(Linked(slot.clone())), Arc::new(|_| {}));
    let start = |pane: &str| HolderStart {
        pane: pane.to_owned(),
        program: None,
        cwd: hide_platform::path::to_wire(folder.home.path()).unwrap(),
        env: Vec::new(),
        rows: SIZE.rows,
        cols: SIZE.cols,
        notice: None,
    };

    let first = link();
    let owner = first.recovered(HANG_LIMIT).unwrap().owner;
    let before = ["w1:p1", "w1:p2"];
    for pane in before {
        start_pane(&first, &start(pane)).unwrap();
    }
    drop(first);

    let next = link();
    assert_eq!(
        next.recovered(HANG_LIMIT).unwrap().owner,
        owner,
        "the node kept its owner across the links"
    );
    start_pane(&next, &start("w2:p1")).expect("the first pane after the link starts at once");
    for pane in before.into_iter().chain(["w2:p1"]) {
        next.terminate(pane).unwrap();
    }
    service.close();
}
