//! An agent as hided holds one, through `hide-desk`: in a room of the built
//! holder, over ACP, against a stand-in agent this binary plays.

pub(crate) mod host;
mod read_ahead;

use hide_desk::host::House;
use hide_kit::panes::rooms::Rooms;

use crate::support::{Home, source};

/// The rooms of a home of its own, which goes with it.
fn house(home: &Home) -> House {
    let state = home.path().join("s");
    let rooms = Rooms::open(home.path(), &state, |event| println!("{event}")).unwrap();
    House {
        rooms: rooms.into(),
        holder: source(),
    }
}
