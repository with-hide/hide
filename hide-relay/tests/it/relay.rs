use super::support::*;
use futures_util::SinkExt;
use hide_relay::{
    config::Config,
    limits::{DAY, IP_WINDOW, Limits, MAX_FRAME},
};
use hide_relay_protocol::{
    Error,
    admission::{ClientMessage, DeviceHello, DeviceKey, Refusal, ServerMessage},
    frame::{Frame, Kind},
};
use std::{sync::atomic::Ordering, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

#[tokio::test]
async fn pairs_multiple_phones_and_forwards_opaque_messages_in_both_directions() {
    let mut fixture = Fixture::start(Limits::default()).await;
    let mut device = fixture.socket("192.0.2.1").await;
    let key = DeviceKey::from_seed(&[1; 32]);
    let hello = register(&mut device, &key).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    let connection = join(&mut phone, &hello.room, &mut device).await;
    let (mut phone_noise, mut device_noise) = noise(&mut phone, &mut device, connection).await;
    let mut other = fixture.socket("192.0.2.3").await;
    let other_id = join(&mut other, &hello.room, &mut device).await;
    assert_ne!(connection, other_id);
    let (mut other_noise, mut other_device) = noise(&mut other, &mut device, other_id).await;
    exchange(
        &mut phone,
        &mut device,
        &mut phone_noise,
        &mut device_noise,
        b"private pairing credential, never log",
    )
    .await;
    // Send a complete maximum-size message before the phone reads any frame.
    let plaintext = vec![42; 256 * 1024];
    let frames = device_noise.send_message(&plaintext).unwrap();
    assert_eq!(frames.len(), 5);
    for frame in &frames {
        device
            .send(Message::Binary(frame.clone().into()))
            .await
            .unwrap();
    }
    let mut received = None;
    for frame in frames {
        let forwarded = binary(&mut phone).await;
        assert_eq!(forwarded, frame);
        received = phone_noise.recv_message(&forwarded, 0).unwrap();
    }
    assert_eq!(received.unwrap(), plaintext);
    exchange(
        &mut other,
        &mut device,
        &mut other_noise,
        &mut other_device,
        b"other phone",
    )
    .await;
    send(&mut device, ClientMessage::Close { connection }).await;
    assert_eq!(
        control(&mut device).await,
        ServerMessage::PeerLeft { connection }
    );
    closed(&mut phone, 1000).await;
    // A response already being prepared must not tear down the device and its
    // other phones when the destination departs first.
    let late = device_noise
        .send_message(b"late response")
        .unwrap()
        .remove(0);
    device.send(Message::Binary(late.into())).await.unwrap();
    assert_eq!(
        control(&mut device).await,
        ServerMessage::PeerLeft { connection }
    );
    send(&mut device, ClientMessage::Close { connection }).await;
    device.send(Message::Ping(vec![1].into())).await.unwrap();
    assert_eq!(next(&mut device).await, Message::Pong(vec![1].into()));
    let mut replacement = fixture.socket("192.0.2.2").await;
    assert!(join(&mut replacement, &hello.room, &mut device).await > other_id);
    exchange(
        &mut device,
        &mut other,
        &mut other_device,
        &mut other_noise,
        b"still live",
    )
    .await;
    fixture.stop().await;
    let logs = serde_json::to_string(&*fixture.events.lock().unwrap()).unwrap();
    // Nothing names the computer or a phone: no room hash, key or address.
    for secret in [
        "private pairing credential",
        "192.0.2.",
        &hello.device_key,
        &hello.room,
    ] {
        assert!(!logs.contains(secret), "the event log carries {secret}");
    }
    for event in fixture.events.lock().unwrap().iter() {
        let value = serde_json::to_value(event).unwrap();
        assert!(
            value
                .as_object()
                .unwrap()
                .keys()
                .all(|k| ["event", "size", "cap"].contains(&k.as_str()))
        );
    }
    // Byte counts stay: each closed socket says how much it forwarded.
    assert!(
        fixture
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|event| event.event == "peer_closed" && event.size.is_some_and(|size| size > 0))
    );
}

#[tokio::test]
async fn tamper_and_replay_close_only_the_noise_peer_and_other_phone_keeps_working() {
    for tamper in [true, false] {
        let mut fixture = Fixture::start(Limits::default()).await;
        let mut device = fixture.socket("192.0.2.1").await;
        let hello = register(&mut device, &DeviceKey::from_seed(&[2; 32])).await;
        let mut bad = fixture.socket("192.0.2.2").await;
        let bad_id = join(&mut bad, &hello.room, &mut device).await;
        let (mut bad_noise, mut bad_device) = noise(&mut bad, &mut device, bad_id).await;
        let mut good = fixture.socket("192.0.2.3").await;
        let good_id = join(&mut good, &hello.room, &mut device).await;
        let (mut good_noise, mut good_device) = noise(&mut good, &mut device, good_id).await;
        let mut frame = bad_noise
            .send_message(b"do not deliver this twice")
            .unwrap()
            .remove(0);
        if tamper {
            *frame.last_mut().unwrap() ^= 1;
        } else {
            bad.send(Message::Binary(frame.clone().into()))
                .await
                .unwrap();
            assert_eq!(
                bad_device
                    .recv_message(&binary(&mut device).await, 0)
                    .unwrap(),
                Some(b"do not deliver this twice".to_vec())
            );
        }
        bad.send(Message::Binary(frame.clone().into()))
            .await
            .unwrap();
        let received = binary(&mut device).await;
        assert_eq!(
            received, frame,
            "relay must not pretend it can authenticate ciphertext"
        );
        assert_eq!(
            bad_device.recv_message(&received, 1),
            Err(Error::AuthenticationFailed)
        );
        // Real endpoint failure tears down the logical peer over the public
        // control API; the relay never learns its encrypted contents or cause.
        send(&mut device, ClientMessage::Close { connection: bad_id }).await;
        assert_eq!(
            control(&mut device).await,
            ServerMessage::PeerLeft { connection: bad_id }
        );
        closed(&mut bad, 1000).await;
        exchange(
            &mut good,
            &mut device,
            &mut good_noise,
            &mut good_device,
            b"unaffected",
        )
        .await;
        fixture.stop().await;
        assert!(
            fixture
                .events
                .lock()
                .unwrap()
                .iter()
                .any(|e| e.event == "peer_closed")
        );
    }
}

#[tokio::test]
async fn rejects_bad_replayed_and_expired_admission_without_occupying_room() {
    let mut fixture = Fixture::start(Limits::default()).await;
    let key = DeviceKey::from_seed(&[3; 32]);
    let hello = DeviceHello::new(&key.public_key(), 7).unwrap();
    let mut first = fixture.socket("192.0.2.1").await;
    send(
        &mut first,
        ClientMessage::Device {
            hello: hello.clone(),
        },
    )
    .await;
    let ServerMessage::Challenge { challenge } = control(&mut first).await else {
        panic!()
    };
    let signature = key.sign(&hello, &challenge).unwrap();
    let mut second = fixture.socket("192.0.2.1").await;
    send(
        &mut second,
        ClientMessage::Device {
            hello: hello.clone(),
        },
    )
    .await;
    let _ = control(&mut second).await;
    send(
        &mut second,
        ClientMessage::Proof {
            signature: signature.clone(),
        },
    )
    .await;
    refused(&mut second, Refusal::InvalidProof).await;
    closed(&mut second, 1008).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    send(
        &mut phone,
        ClientMessage::Phone {
            version: 1,
            room: hello.room.clone(),
        },
    )
    .await;
    refused(&mut phone, Refusal::DeviceOffline).await;
    fixture.clock.store(10_000, Ordering::SeqCst);
    send(&mut first, ClientMessage::Proof { signature }).await;
    refused(&mut first, Refusal::Timeout).await;
    let mut valid = fixture.socket("192.0.2.1").await;
    register(&mut valid, &key).await;
    let mut occupied = fixture.socket("192.0.2.1").await;
    send(
        &mut occupied,
        ClientMessage::Device {
            hello: hello.clone(),
        },
    )
    .await;
    let ServerMessage::Challenge { challenge } = control(&mut occupied).await else {
        panic!()
    };
    send(
        &mut occupied,
        ClientMessage::Proof {
            signature: key.sign(&hello, &challenge).unwrap(),
        },
    )
    .await;
    refused(&mut occupied, Refusal::RoomOccupied).await;
    fixture.stop().await;
    let logs = fixture.events.lock().unwrap();
    assert!(logs.iter().any(|e| e.event == "invalid_proof"));
    assert!(logs.iter().any(|e| e.event == "admission_timeout"));
}

#[tokio::test]
async fn refuses_total_connections_and_health_remains_available() {
    let mut fixture = Fixture::start(Limits {
        connections: 2,
        ..Limits::default()
    })
    .await;
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = register(&mut device, &DeviceKey::from_seed(&[4; 32])).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    let id = join(&mut phone, &hello.room, &mut device).await;
    let mut excess = fixture.socket("192.0.2.3").await;
    refused(&mut excess, Refusal::ConnectionLimit).await;
    closed(&mut excess, 1013).await;
    let mut http = TcpStream::connect(fixture.address).await.unwrap();
    http.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut response = String::new();
    timeout(Duration::from_secs(15), http.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.ends_with("ok\n"));
    let (mut p, mut d) = noise(&mut phone, &mut device, id).await;
    exchange(
        &mut phone,
        &mut device,
        &mut p,
        &mut d,
        b"survives connection limit",
    )
    .await;
    fixture.cap("connections");
    fixture.stop().await;
}

#[tokio::test]
async fn refuses_fifth_phone_and_keeps_existing_peers() {
    let mut fixture = Fixture::start(Limits::default()).await;
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = register(&mut device, &DeviceKey::from_seed(&[5; 32])).await;
    let mut phones = Vec::new();
    for n in 0..4 {
        let mut phone = fixture.socket(&format!("192.0.2.{}", n + 2)).await;
        let id = join(&mut phone, &hello.room, &mut device).await;
        phones.push((phone, id));
    }
    let mut fifth = fixture.socket("192.0.2.9").await;
    send(
        &mut fifth,
        ClientMessage::Phone {
            version: 1,
            room: hello.room.clone(),
        },
    )
    .await;
    refused(&mut fifth, Refusal::RoomLimit).await;
    closed(&mut fifth, 1013).await;
    let first_id = phones[0].1;
    let (mut p, mut d) = noise(&mut phones[0].0, &mut device, first_id).await;
    exchange(
        &mut phones[0].0,
        &mut device,
        &mut p,
        &mut d,
        b"room still live",
    )
    .await;
    fixture.cap("phones_per_room");
    fixture.stop().await;
}

#[tokio::test]
async fn ip_window_and_record_cap_do_not_reset_on_reconnect() {
    let mut fixture = Fixture::start(Limits {
        connections_per_ip: 2,
        ip_records: 2,
        ..Limits::default()
    })
    .await;
    for _ in 0..2 {
        let mut socket = fixture.socket("192.0.2.1").await;
        send(
            &mut socket,
            ClientMessage::Phone {
                version: 1,
                room: DeviceHello::new(&DeviceKey::from_seed(&[6; 32]).public_key(), 7)
                    .unwrap()
                    .room,
            },
        )
        .await;
        refused(&mut socket, Refusal::DeviceOffline).await;
        closed(&mut socket, 1008).await;
    }
    fixture
        .clock
        .store(IP_WINDOW.as_millis() as u64 - 1, Ordering::SeqCst);
    refused(&mut fixture.socket("192.0.2.1").await, Refusal::RateLimit).await;
    let _other = fixture.socket("192.0.2.2").await;
    refused(&mut fixture.socket("192.0.2.3").await, Refusal::RateLimit).await;
    fixture.cap("connections_per_ip");
    fixture.cap("ip_records");
    fixture
        .clock
        .store(IP_WINDOW.as_millis() as u64, Ordering::SeqCst);
    let mut reset = fixture.socket("192.0.2.1").await;
    register(&mut reset, &DeviceKey::from_seed(&[6; 32])).await;
    fixture.stop().await;
}

#[tokio::test]
async fn daily_bytes_survive_reconnect_and_reset_at_day_boundary() {
    // Four 54-byte handshakes plus a 31-byte authenticated message fit
    // exactly. The first additional byte of traffic must be refused.
    let mut fixture = Fixture::start(Limits {
        bytes_per_room_per_day: 247,
        ..Limits::default()
    })
    .await;
    let key = DeviceKey::from_seed(&[7; 32]);
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = register(&mut device, &key).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    let id = join(&mut phone, &hello.room, &mut device).await;
    let (mut p, mut d) = noise(&mut phone, &mut device, id).await;
    let mut other = fixture.socket("192.0.2.3").await;
    let other_id = join(&mut other, &hello.room, &mut device).await;
    let (_op, _od) = noise(&mut other, &mut device, other_id).await;
    exchange(&mut phone, &mut device, &mut p, &mut d, b"x").await;
    let rejected_frame = p.send_message(b"y").unwrap().remove(0);
    phone
        .send(Message::Binary(rejected_frame.into()))
        .await
        .unwrap();
    refused(&mut phone, Refusal::DailyLimit).await;
    closed(&mut phone, 1013).await;
    assert_eq!(
        control(&mut device).await,
        ServerMessage::PeerLeft { connection: id }
    );
    other.send(Message::Ping(vec![1].into())).await.unwrap();
    assert!(matches!(next(&mut other).await, Message::Pong(_)));
    fixture.cap("bytes_per_room_per_day");
    device.close(None).await.unwrap();
    refused(&mut other, Refusal::DeviceOffline).await;
    let mut device = fixture.socket("192.0.2.1").await;
    register(&mut device, &key).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    let id = join(&mut phone, &hello.room, &mut device).await;
    fixture
        .clock
        .store(DAY.as_millis() as u64 - 1, Ordering::SeqCst);
    let frame = Frame {
        kind: Kind::Handshake,
        connection: id,
        payload: &[0; 48],
    }
    .encode()
    .unwrap();
    phone.send(Message::Binary(frame.into())).await.unwrap();
    refused(&mut phone, Refusal::DailyLimit).await;
    assert_eq!(
        control(&mut device).await,
        ServerMessage::PeerLeft { connection: id }
    );
    fixture
        .clock
        .store(DAY.as_millis() as u64, Ordering::SeqCst);
    let mut phone = fixture.socket("192.0.2.2").await;
    let id = join(&mut phone, &hello.room, &mut device).await;
    noise(&mut phone, &mut device, id).await;
    fixture.stop().await;
}

#[tokio::test]
async fn frame_limit_and_routing_violations_close_only_sender() {
    for case in ["oversize", "malformed", "foreign_id"] {
        let mut fixture = Fixture::start(Limits::default()).await;
        let mut device = fixture.socket("192.0.2.1").await;
        let hello = register(&mut device, &DeviceKey::from_seed(&[8; 32])).await;
        let mut phone = fixture.socket("192.0.2.2").await;
        let id = join(&mut phone, &hello.room, &mut device).await;
        let mut good = fixture.socket("192.0.2.3").await;
        let good_id = join(&mut good, &hello.room, &mut device).await;
        let (mut p, mut d) = noise(&mut good, &mut device, good_id).await;
        let mut frame = Frame {
            kind: Kind::Transport,
            connection: id,
            payload: &vec![0; MAX_FRAME - 6],
        }
        .encode()
        .unwrap();
        phone
            .send(Message::Binary(frame.clone().into()))
            .await
            .unwrap();
        assert_eq!(binary(&mut device).await.len(), MAX_FRAME);
        match case {
            "oversize" => frame.push(0),
            "malformed" => frame[1] = 99,
            _ => frame[2..6].copy_from_slice(&good_id.to_be_bytes()),
        }
        phone.send(Message::Binary(frame.into())).await.unwrap();
        refused(
            &mut phone,
            if case == "oversize" {
                Refusal::FrameLimit
            } else {
                Refusal::InvalidMessage
            },
        )
        .await;
        closed(&mut phone, if case == "oversize" { 1013 } else { 1008 }).await;
        drop(phone);
        assert_eq!(
            control(&mut device).await,
            ServerMessage::PeerLeft { connection: id }
        );
        exchange(&mut good, &mut device, &mut p, &mut d, b"healthy").await;
        if case == "oversize" {
            fixture.cap("frame_size");
        }
        fixture.stop().await;
    }
}

#[tokio::test]
async fn restart_closes_everyone_and_retains_no_room_or_quota() {
    let mut fixture = Fixture::start(Limits::default()).await;
    let address = fixture.address;
    let key = DeviceKey::from_seed(&[9; 32]);
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = register(&mut device, &key).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    let id = join(&mut phone, &hello.room, &mut device).await;
    noise(&mut phone, &mut device, id).await;
    fixture.stop().await;
    closed(&mut device, 1012).await;
    closed(&mut phone, 1012).await;
    let mut restarted = Fixture::at(Limits::default(), address).await;
    let mut orphan = restarted.socket("192.0.2.2").await;
    send(
        &mut orphan,
        ClientMessage::Phone {
            version: 1,
            room: hello.room.clone(),
        },
    )
    .await;
    refused(&mut orphan, Refusal::DeviceOffline).await;
    let mut device = restarted.socket("192.0.2.1").await;
    register(&mut device, &key).await;
    let mut phone = restarted.socket("192.0.2.2").await;
    let new_id = join(&mut phone, &hello.room, &mut device).await;
    let (mut p, mut d) = noise(&mut phone, &mut device, new_id).await;
    exchange(&mut phone, &mut device, &mut p, &mut d, b"new session").await;
    restarted.stop().await;
}

#[tokio::test]
async fn retained_room_records_are_bounded() {
    let mut fixture = Fixture::start(Limits {
        room_records: 1,
        ..Limits::default()
    })
    .await;
    let mut first = fixture.socket("192.0.2.1").await;
    let hello = register(&mut first, &DeviceKey::from_seed(&[10; 32])).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    join(&mut phone, &hello.room, &mut first).await;
    first.close(None).await.unwrap();
    refused(&mut phone, Refusal::DeviceOffline).await;
    let key = DeviceKey::from_seed(&[11; 32]);
    let hello = DeviceHello::new(&key.public_key(), 7).unwrap();
    let mut excess = fixture.socket("192.0.2.3").await;
    send(
        &mut excess,
        ClientMessage::Device {
            hello: hello.clone(),
        },
    )
    .await;
    let ServerMessage::Challenge { challenge } = control(&mut excess).await else {
        panic!()
    };
    send(
        &mut excess,
        ClientMessage::Proof {
            signature: key.sign(&hello, &challenge).unwrap(),
        },
    )
    .await;
    refused(&mut excess, Refusal::ConnectionLimit).await;
    fixture.cap("room_records");
    fixture
        .clock
        .store(DAY.as_millis() as u64, Ordering::SeqCst);
    register(&mut fixture.socket("192.0.2.3").await, &key).await;
    fixture.stop().await;
}

#[tokio::test]
async fn trusted_proxy_requires_a_single_valid_address() {
    let mut fixture = Fixture::start(Limits::default()).await;
    for value in [None, Some("secret, 192.0.2.1"), Some("secret")] {
        let mut request = format!("ws://{}/ws", fixture.address)
            .into_client_request()
            .unwrap();
        if let Some(value) = value {
            request
                .headers_mut()
                .insert("x-real-ip", value.parse().unwrap());
        }
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        refused(&mut socket, Refusal::InvalidMessage).await;
        closed(&mut socket, 1008).await;
    }
    fixture.stop().await;
    assert!(
        !serde_json::to_string(&*fixture.events.lock().unwrap())
            .unwrap()
            .contains("secret")
    );
}

#[test]
fn cli_config_rejects_unknown_duplicate_and_malformed_arguments_without_values() {
    let config = Config::parse(Vec::new()).unwrap().unwrap();
    assert!(config.listen.ip().is_loopback());
    for args in [
        vec!["--unknown", "secret"],
        vec!["--listen", "secret"],
        vec!["--trusted-proxy", "secret"],
        vec!["--listen", "127.0.0.1:9", "--listen", "127.0.0.1:10"],
    ] {
        let error = Config::parse(args.into_iter().map(str::to_owned))
            .err()
            .unwrap();
        assert!(!error.contains("secret"));
    }
}

#[tokio::test]
#[ignore = "capacity load: requires at least 3200 file descriptors for both ends of 1536 sockets"]
async fn production_capacity_keeps_384_rooms_live_and_refuses_only_socket_1537() {
    let mut fixture = Fixture::start(Limits::default()).await;
    assert_eq!(hide_relay::limits::MAX_CONNECTIONS, 384 * 4);
    let mut rooms = Vec::new();
    for room in 0..384u16 {
        // Four sockets an address, well inside one address's window.
        let ip = format!("10.0.{}.{}", room / 200, room % 200 + 1);
        let mut seed = [7u8; 32];
        seed[..2].copy_from_slice(&room.to_le_bytes());
        let mut device = fixture.socket(&ip).await;
        let hello = register(&mut device, &DeviceKey::from_seed(&seed)).await;
        let mut phones = Vec::new();
        for _ in 0..3 {
            let mut phone = fixture.socket(&ip).await;
            let id = join(&mut phone, &hello.room, &mut device).await;
            let (p, d) = noise(&mut phone, &mut device, id).await;
            phones.push((phone, p, d));
        }
        rooms.push((device, phones));
    }
    let mut excess = fixture.socket("198.51.100.1").await;
    refused(&mut excess, Refusal::ConnectionLimit).await;
    closed(&mut excess, 1013).await;
    // All 1,152 Noise sessions remain usable while all 1,536 slots are
    // occupied: one burst carries 72 MiB of application data in both
    // directions.
    let payload = vec![42; 32 * 1024];
    for (device, phones) in &mut rooms {
        for (phone, p, d) in phones {
            exchange(phone, device, p, d, &payload).await;
            exchange(device, phone, d, p, &payload).await;
        }
    }
    fixture.cap("connections");
    fixture.stop().await;
    for (mut device, phones) in rooms {
        closed(&mut device, 1012).await;
        for (mut phone, _, _) in phones {
            closed(&mut phone, 1012).await;
        }
    }
}

#[tokio::test]
async fn a_nonreading_phone_is_removed_without_closing_the_device_or_other_phone() {
    a_nonreading_phone_is_retired(Limits::default(), "outbound_queue").await;
}

/// The relay-wide queued bytes retire the phone that holds them the way its
/// own eight frames do: with four full frames' worth for the whole relay,
/// the slow phone's thirty-two-kilobyte frames spend it before its own queue
/// fills, and the device and the other phone go on.
#[tokio::test]
async fn the_relays_queued_bytes_retire_a_nonreading_phone_before_its_own_queue_fills() {
    let limits = Limits {
        queued_bytes: 4 * MAX_FRAME,
        ..Limits::default()
    };
    a_nonreading_phone_is_retired(limits, "queued_bytes").await;
}

async fn a_nonreading_phone_is_retired(limits: Limits, cap: &str) {
    let mut fixture = Fixture::start(limits).await;
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = register(&mut device, &DeviceKey::from_seed(&[31; 32])).await;
    let mut slow = fixture.socket("192.0.2.2").await;
    let slow_id = join(&mut slow, &hello.room, &mut device).await;
    let (_, mut slow_device) = noise(&mut slow, &mut device, slow_id).await;
    let mut good = fixture.socket("192.0.2.3").await;
    let good_id = join(&mut good, &hello.room, &mut device).await;
    let (mut good_noise, mut good_device) = noise(&mut good, &mut device, good_id).await;
    let mut departed = false;
    for _ in 0..1024 {
        let frame = slow_device
            .send_message(&[42; 32 * 1024])
            .unwrap()
            .remove(0);
        device.send(Message::Binary(frame.into())).await.unwrap();
        // The pong fences the server's read of this frame, so the loop cannot
        // outrun this phone's input while the slow phone never reads at all.
        // It fences nothing else: the socket writes the pong from its input
        // branch, while `peer_left` is queued for the output branch beside it.
        device.send(Message::Ping(vec![1].into())).await.unwrap();
        loop {
            match next(&mut device).await {
                Message::Text(text) => {
                    assert_eq!(
                        ServerMessage::decode(&text).unwrap(),
                        ServerMessage::PeerLeft {
                            connection: slow_id
                        }
                    );
                    departed = true;
                }
                Message::Pong(_) => break,
                message => panic!("unexpected device message {message:?}"),
            }
        }
        if departed {
            break;
        }
    }
    assert!(
        departed,
        "bounded traffic must retire a non-reading destination"
    );
    fixture.cap(cap);
    // The departure is queued in the device's control FIFO, which a pong does
    // not fence: the socket flushes its pong from the input branch, so more
    // copies of this phone's departure can still be queued behind it. The
    // survivors' frames are read beside them, and a departure for any other
    // connection still fails.
    let retired = [slow_id];
    exchange_beside_departures(
        &mut good,
        &mut device,
        &mut good_noise,
        &mut good_device,
        &retired,
        b"other phone still sends",
    )
    .await;
    exchange_beside_departures(
        &mut device,
        &mut good,
        &mut good_device,
        &mut good_noise,
        &[],
        b"device still sends",
    )
    .await;
    // Resume reads only after the server has reported this phone's departure.
    loop {
        match next(&mut slow).await {
            Message::Binary(_) => {}
            Message::Text(text) => {
                assert_eq!(
                    ServerMessage::decode(&text).unwrap(),
                    ServerMessage::Refused {
                        reason: Refusal::ConnectionLimit
                    }
                );
                break;
            }
            message => panic!("missing slow-peer refusal {message:?}"),
        }
    }
    closed(&mut slow, 1013).await;
    fixture.stop().await;
}

#[tokio::test]
async fn ipv6_host_rotation_shares_the_subnet_budget_but_other_subnets_do_not() {
    let mut fixture = Fixture::start(Limits {
        connections_per_ip: 1,
        ..Limits::default()
    })
    .await;
    let mut first = fixture.socket("2001:db8:1:2::1").await;
    register(&mut first, &DeviceKey::from_seed(&[32; 32])).await;
    let mut rotated = fixture.socket("2001:db8:1:2:ffff::2").await;
    refused(&mut rotated, Refusal::RateLimit).await;
    closed(&mut rotated, 1013).await;
    let mut different = fixture.socket("2001:db8:1:3::1").await;
    register(&mut different, &DeviceKey::from_seed(&[33; 32])).await;
    fixture.cap("connections_per_ip");
    fixture.stop().await;
}

#[tokio::test]
async fn untrusted_forwarding_headers_cannot_change_the_tcp_peer_budget() {
    let mut fixture = Fixture::with_proxy(
        Limits {
            connections_per_ip: 1,
            ..Limits::default()
        },
        "127.0.0.1:0".parse().unwrap(),
        false,
    )
    .await;
    let mut first = fixture.socket("not an address").await;
    register(&mut first, &DeviceKey::from_seed(&[34; 32])).await;
    let mut forged = fixture.socket("192.0.2.99").await;
    refused(&mut forged, Refusal::RateLimit).await;
    closed(&mut forged, 1013).await;
    fixture.cap("connections_per_ip");
    fixture.stop().await;
}

#[tokio::test]
async fn control_size_and_unexpected_or_replayed_proof_have_specific_refusals() {
    let mut fixture = Fixture::start(Limits::default()).await;
    let key = DeviceKey::from_seed(&[35; 32]);
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = DeviceHello::new(&key.public_key(), 7).unwrap();
    send(
        &mut device,
        ClientMessage::Device {
            hello: hello.clone(),
        },
    )
    .await;
    let ServerMessage::Challenge { challenge } = control(&mut device).await else {
        panic!("challenge")
    };
    let signature = key.sign(&hello, &challenge).unwrap();
    send(
        &mut device,
        ClientMessage::Proof {
            signature: signature.clone(),
        },
    )
    .await;
    assert_eq!(
        control(&mut device).await,
        ServerMessage::Registered {
            push: false,
            fcm: false
        }
    );
    send(
        &mut device,
        ClientMessage::Proof {
            signature: signature.clone(),
        },
    )
    .await;
    refused(&mut device, Refusal::InvalidProof).await;
    closed(&mut device, 1008).await;
    let mut unexpected = fixture.socket("192.0.2.2").await;
    send(&mut unexpected, ClientMessage::Proof { signature }).await;
    refused(&mut unexpected, Refusal::InvalidProof).await;
    closed(&mut unexpected, 1008).await;
    let mut oversize = fixture.socket("192.0.2.3").await;
    oversize
        .send(Message::Text(
            "x".repeat(hide_relay_protocol::admission::MAX_CONTROL + 1)
                .into(),
        ))
        .await
        .unwrap();
    refused(&mut oversize, Refusal::FrameLimit).await;
    closed(&mut oversize, 1013).await;
    fixture.cap("control_size");
    fixture.stop().await;
    for name in ["unexpected_proof", "replayed_admission"] {
        assert!(
            fixture
                .events
                .lock()
                .unwrap()
                .iter()
                .any(|e| e.event == name && e.cap.is_none())
        );
    }
}

#[tokio::test]
async fn idle_connection_expires_with_a_timeout_and_no_cap_event() {
    let mut fixture = Fixture::start(Limits {
        idle_timeout: Duration::from_secs(1),
        ..Limits::default()
    })
    .await;
    let mut device = fixture.socket("192.0.2.1").await;
    register(&mut device, &DeviceKey::from_seed(&[36; 32])).await;
    // The embedding lowers the same timer the binary uses; production caps
    // remain the ceiling, and the assertion observes the real socket refusal.
    use futures_util::StreamExt;
    let message = timeout(Duration::from_secs(5), device.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Text(text) = message else {
        panic!("timeout refusal")
    };
    assert_eq!(
        ServerMessage::decode(&text).unwrap(),
        ServerMessage::Refused {
            reason: Refusal::Timeout
        }
    );
    closed(&mut device, 1008).await;
    fixture.stop().await;
    assert!(
        fixture
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.event == "idle_timeout" && e.cap.is_none())
    );
}

#[tokio::test]
async fn restart_waits_for_an_incomplete_http_handshake_and_exits_cleanly() {
    let mut fixture = Fixture::start(Limits::default()).await;
    let mut slow = TcpStream::connect(fixture.address).await.unwrap();
    slow.write_all(b"GET /ws HTTP/1.1\r\nHost: localhost\r\n")
        .await
        .unwrap();
    let mut device = fixture.socket("192.0.2.1").await;
    register(&mut device, &DeviceKey::from_seed(&[37; 32])).await;
    fixture.stop().await;
    closed(&mut device, 1012).await;
    let mut byte = [0];
    assert_eq!(slow.read(&mut byte).await.unwrap(), 0);
    assert!(
        !fixture
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.event == "shutdown_timeout")
    );
}

#[tokio::test]
async fn an_unauthenticated_phone_burst_cannot_evict_the_device_or_hide_peer_left() {
    use futures_util::StreamExt;
    let mut fixture = Fixture::start(Limits {
        queued_controls: 4,
        ..Limits::default()
    })
    .await;
    let mut device = fixture.socket_with_small_receive_window("192.0.2.1").await;
    let hello = register(&mut device, &DeviceKey::from_seed(&[38; 32])).await;
    let mut good = fixture.socket("192.0.2.2").await;
    let good_id = join(&mut good, &hello.room, &mut device).await;
    let (mut good_noise, mut good_device) = noise(&mut good, &mut device, good_id).await;
    let mut attacker = fixture.socket("192.0.2.3").await;
    let attack_id = join(&mut attacker, &hello.room, &mut device).await;
    // The attacker knows only the room hash and has never completed Noise.
    // Keep the device unread while sending bounded hostile handshake traffic.
    let frame = Frame {
        kind: Kind::Handshake,
        connection: attack_id,
        payload: &vec![0; MAX_FRAME - 6],
    }
    .encode()
    .unwrap();
    let (mut sender, mut receiver) = attacker.split();
    let message = {
        let burst = async {
            for _ in 0..1024 {
                if sender
                    .send(Message::Binary(frame.clone().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            std::future::pending::<()>().await;
        };
        tokio::pin!(burst);
        tokio::select! {
            message = timeout(Duration::from_secs(15), receiver.next()) => message.unwrap().unwrap().unwrap(),
            _ = &mut burst => unreachable!(),
        }
    };
    let Message::Text(text) = message else {
        panic!("attacker refusal")
    };
    assert_eq!(
        ServerMessage::decode(&text).unwrap(),
        ServerMessage::Refused {
            reason: Refusal::ConnectionLimit
        }
    );
    let Message::Close(Some(close)) = timeout(Duration::from_secs(15), receiver.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
    else {
        panic!("attacker close")
    };
    assert_eq!(u16::from(close.code), 1013);
    fixture.cap("outbound_queue");
    // Hold admitted phones until their departure reservations exhaust the
    // lowered control budget. This does not depend on kernel send-buffer size
    // or whether pending lifecycle messages have already reached the device.
    let mut churn = Vec::new();
    let mut control_refused = false;
    for host in 10..30 {
        let mut phone = fixture.socket(&format!("192.0.2.{host}")).await;
        send(
            &mut phone,
            ClientMessage::Phone {
                version: 1,
                room: hello.room.clone(),
            },
        )
        .await;
        match control(&mut phone).await {
            ServerMessage::Joined { connection, .. } => {
                churn.push((connection, phone));
            }
            ServerMessage::Refused {
                reason: Refusal::ConnectionLimit,
            } => {
                closed(&mut phone, 1013).await;
                control_refused = true;
                break;
            }
            message => panic!("unexpected join response {message:?}"),
        }
    }
    assert!(
        control_refused,
        "bounded lifecycle queue must refuse new joins"
    );
    fixture.cap("control_queue");
    assert!(
        !churn.is_empty(),
        "accepted phones must retain departure reservations"
    );
    for (connection, phone) in &mut churn {
        send(
            phone,
            ClientMessage::Close {
                connection: *connection,
            },
        )
        .await;
        closed(phone, 1000).await;
    }
    // Drain already forwarded attack frames; lifecycle metadata still arrives
    // after that data, before the healthy phone's next frame.
    loop {
        match next(&mut device).await {
            Message::Binary(frame) => {
                assert_eq!(Frame::decode(&frame).unwrap().connection, attack_id)
            }
            Message::Text(text) => {
                assert_eq!(
                    ServerMessage::decode(&text).unwrap(),
                    ServerMessage::PeerLeft {
                        connection: attack_id
                    }
                );
                break;
            }
            message => panic!("device was not kept live {message:?}"),
        }
    }
    for (connection, _) in &churn {
        assert_eq!(
            control(&mut device).await,
            ServerMessage::PeerJoined {
                connection: *connection
            }
        );
    }
    for (connection, _) in &churn {
        assert_eq!(
            control(&mut device).await,
            ServerMessage::PeerLeft {
                connection: *connection
            }
        );
    }
    exchange(
        &mut good,
        &mut device,
        &mut good_noise,
        &mut good_device,
        b"healthy phone still sends",
    )
    .await;
    exchange(
        &mut device,
        &mut good,
        &mut good_device,
        &mut good_noise,
        b"device still sends",
    )
    .await;
    fixture.stop().await;
}

fn forwarded(fixture: &Fixture) -> Vec<u64> {
    fixture
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|event| event.event == "forwarded_bytes")
        .map(|event| event.size.expect("a count"))
        .collect()
}

fn envelope(connection: u32, payload: usize) -> Vec<u8> {
    Frame {
        kind: Kind::Transport,
        connection,
        payload: &vec![7; payload],
    }
    .encode()
    .unwrap()
}

#[tokio::test]
async fn forwarded_bytes_count_what_reached_a_peer_and_nothing_else() {
    let mut fixture = Fixture::start(Limits::default()).await;
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = register(&mut device, &DeviceKey::from_seed(&[30; 32])).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    let connection = join(&mut phone, &hello.room, &mut device).await;
    let up = envelope(connection, 100);
    phone
        .send(Message::Binary(up.clone().into()))
        .await
        .unwrap();
    assert_eq!(binary(&mut device).await, up);
    let down = envelope(connection, 300);
    device
        .send(Message::Binary(down.clone().into()))
        .await
        .unwrap();
    assert_eq!(binary(&mut phone).await, down);
    // A frame for a phone that left reaches nobody, so it is not counted.
    send(&mut device, ClientMessage::Close { connection }).await;
    assert_eq!(
        control(&mut device).await,
        ServerMessage::PeerLeft { connection }
    );
    device
        .send(Message::Binary(envelope(connection, 500).into()))
        .await
        .unwrap();
    assert_eq!(
        control(&mut device).await,
        ServerMessage::PeerLeft { connection }
    );
    fixture.stop().await;
    // One number for the hour the restart cut short.
    assert_eq!(forwarded(&fixture), [(up.len() + down.len()) as u64]);
}

#[tokio::test]
async fn forwarded_bytes_are_logged_every_period_and_start_again() {
    let mut fixture = Fixture::start(Limits {
        forwarded_report: Duration::from_millis(50),
        ..Limits::default()
    })
    .await;
    let mut device = fixture.socket("192.0.2.1").await;
    let hello = register(&mut device, &DeviceKey::from_seed(&[31; 32])).await;
    let mut phone = fixture.socket("192.0.2.2").await;
    let connection = join(&mut phone, &hello.room, &mut device).await;
    let frame = envelope(connection, 100);
    phone
        .send(Message::Binary(frame.clone().into()))
        .await
        .unwrap();
    assert_eq!(binary(&mut device).await, frame);
    // The line that carries the frame, then one for a period with nothing.
    timeout(Duration::from_secs(15), async {
        loop {
            let counts = forwarded(&fixture);
            if let Some(at) = counts.iter().position(|size| *size > 0)
                && counts.len() > at + 1
            {
                assert_eq!(counts[at], frame.len() as u64);
                assert!(counts[at + 1..].iter().all(|size| *size == 0));
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await; // wait-ok: the next forwarded_bytes line
        }
    })
    .await
    .expect("no count was logged while serving");
    fixture.stop().await;
    assert_eq!(forwarded(&fixture).iter().sum::<u64>(), frame.len() as u64);
}
