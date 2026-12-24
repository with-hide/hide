//! The holder's contract, checked against the built `hide-holder` started
//! as a node starts it, without a node (docs/TESTING.md, The pane holder).

mod asks;
mod clipboard;
mod connections;
#[cfg(windows)]
mod conpty;
mod desk;
mod fixture_v1;
mod folders;
mod idle;
mod lifecycle;
mod meaning;
mod memory;
mod node;
mod queues;
mod records;
mod role;
mod rooms;
mod screen;
mod support;
mod watch;
