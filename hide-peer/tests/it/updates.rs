//! A machine updates a machine it opens while the two are connected
//! (with-hide/hide#3786): each tells how its Hide takes an update, the
//! opener asks and hears the answer, and only a machine that opens the
//! other may ask it to keep itself matched.

use hide_peer::loopback::Net;
use hide_peer::peers::{OpenError, PeerEvent};
use hide_peer::protocol::hello::{GrantState, Takes};

use crate::{Machine, granted, pair};

#[tokio::test]
async fn a_live_connection_carries_the_update_facts_the_ask_its_answer_and_the_matching() {
    let net = Net::new();
    let mut mac = Machine::new(&net, "macbook");
    let mut mini = Machine::new(&net, "mac-mini");
    // The Mac opens the mini; the mini does not open the Mac.
    pair(&mini, &mac);
    let link = mac.peers.dial(&mini.addr()).await.unwrap();
    granted(&mut mac, mini.key(), GrantState::Active).await;
    let back = mini.peers.link(&mac.key()).expect("one connection");
    assert!(link.takes_updates() && back.takes_updates());
    assert!(back.opens_here(), "the Mac opens the mini");
    assert!(!link.opens_here(), "the mini does not open the Mac");

    // The mini tells how its Hide takes an update.
    back.tell_updates(Takes::Auto, false);
    let told = mac
        .event("the mini's update facts", |event| match event {
            PeerEvent::UpdatesTold {
                key,
                takes,
                auto_match,
            } if *key == mini.key() => Some((*takes, *auto_match)),
            _ => None,
        })
        .await;
    assert_eq!(told, (Takes::Auto, false));

    // The Mac asks, the mini hears it and answers.
    link.request_update().unwrap();
    let asked = mini
        .event("the Mac's ask", |event| match event {
            PeerEvent::UpdateRequested { key } => Some(*key),
            _ => None,
        })
        .await;
    assert_eq!(asked, mac.key());
    back.answer_update(false, Some("none_newer".to_owned()));
    let answered = mac
        .event("the mini's answer", |event| match event {
            PeerEvent::UpdateAnswered {
                key,
                started,
                reason,
            } if *key == mini.key() => Some((*started, reason.clone())),
            _ => None,
        })
        .await;
    assert_eq!(answered, (false, Some("none_newer".to_owned())));

    // The Mac asks the mini to keep itself matched; the mini, which holds
    // no grant on the Mac, cannot ask the same of it.
    link.ask_auto_match(true).unwrap();
    let on = mini
        .event("the Mac's ask to match", |event| match event {
            PeerEvent::AutoMatchAsked { key, on } if *key == mac.key() => Some(*on),
            _ => None,
        })
        .await;
    assert!(on);
    assert!(matches!(
        back.ask_auto_match(true),
        Err(OpenError::NoGrant(_))
    ));
    assert!(matches!(back.request_update(), Err(OpenError::NoGrant(_))));
}
