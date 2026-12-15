use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hide_relay_protocol::{
    Error,
    admission::{DeviceKey, room_id},
    bot::{
        BotCall, BotClientMessage, BotInvite, BotRefusal, BotServerMessage, MAX_ANSWER,
        MAX_BODY_BYTES, MAX_INVITE_LEN, MAX_LIST_LIMIT, MAX_REQUEST, is_bot,
    },
    noise::{NoiseKeypair, Session},
};
use serde_json::{Value, json};

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn the_fixture_matches_the_invite_and_every_bot_wire_message_byte_for_byte() {
    let fixture: Value = serde_json::from_str(include_str!("../fixtures/bot-relay.json")).unwrap();
    let field = |name: &str| fixture[name].as_str().unwrap();
    let seed: [u8; 32] = hex::decode(field("device_seed"))
        .unwrap()
        .try_into()
        .unwrap();
    let noise: [u8; 32] = URL_SAFE_NO_PAD
        .decode(field("noise_key"))
        .unwrap()
        .try_into()
        .unwrap();
    let code_bytes: [u8; 16] = URL_SAFE_NO_PAD
        .decode(field("code"))
        .unwrap()
        .try_into()
        .unwrap();
    let invite = BotInvite::new(
        &DeviceKey::from_seed(&seed).public_key(),
        &noise,
        &code_bytes,
    )
    .unwrap();
    assert_eq!(invite.encode().unwrap(), field("invite"));
    let decoded = BotInvite::decode(field("invite")).unwrap();
    assert_eq!(decoded, invite);
    assert_eq!(decoded.room, field("room"));
    assert_eq!(decoded.noise_key_bytes().unwrap(), noise);

    let key = field("key").to_owned();
    let client_cases: &[(&str, BotClientMessage)] = &[
        (
            "join",
            BotClientMessage::Join {
                code: field("code").to_owned(),
                key: key.clone(),
            },
        ),
        (
            "list_bots",
            BotClientMessage::Call {
                key: key.clone(),
                call: BotCall::List {
                    bot: None,
                    limit: None,
                },
            },
        ),
        (
            "list_threads",
            BotClientMessage::Call {
                key: key.clone(),
                call: BotCall::List {
                    bot: Some("hide".into()),
                    limit: Some(20),
                },
            },
        ),
        (
            "send",
            BotClientMessage::Call {
                key: key.clone(),
                call: BotCall::Send {
                    bot: "hide".into(),
                    body: "Summarize this week's notes".into(),
                    intent: "k-send-1".into(),
                },
            },
        ),
        (
            "read",
            BotClientMessage::Call {
                key: key.clone(),
                call: BotCall::Read {
                    thread: 7,
                    after: Some(3),
                    before: None,
                    wait: true,
                },
            },
        ),
        (
            "reply",
            BotClientMessage::Call {
                key: key.clone(),
                call: BotCall::Reply {
                    thread: 7,
                    body: "Looks good".into(),
                    intent: "k-reply-1".into(),
                },
            },
        ),
        (
            "status",
            BotClientMessage::Call {
                key: key.clone(),
                call: BotCall::Status {},
            },
        ),
        (
            "leave",
            BotClientMessage::Call {
                key,
                call: BotCall::Leave {},
            },
        ),
    ];
    for (name, message) in client_cases {
        let expected = fixture["client"][name].as_str().unwrap();
        assert_eq!(message.encode().unwrap(), expected, "{name}");
        assert_eq!(
            BotClientMessage::decode(expected).unwrap(),
            *message,
            "{name}"
        );
        let raw: Value = serde_json::from_str(expected).unwrap();
        assert!(is_bot(&raw), "{name}");
    }

    let server_cases: &[(&str, BotServerMessage)] = &[
        (
            "answer_connected",
            BotServerMessage::Answer {
                // Keys in sorted order: this crate has no workspace-hack, so
                // serde_json's `preserve_order` is on when it builds beside
                // hided and off when it builds alone, and the bytes must not
                // depend on which.
                value: json!({
                    "id": "00000000000000c1",
                    "mode": {"bot": "hide", "kind": "bot"},
                    "name": "Muse",
                    "state": "connected"
                }),
            },
        ),
        (
            "error",
            BotServerMessage::Error {
                code: "access_bot_off".into(),
                message: "Hide Bot is off on this machine; ask the operator to turn it on in Settings > Bots, then run the same command again".into(),
            },
        ),
        (
            "refused_unauthorized",
            BotServerMessage::Refused {
                reason: BotRefusal::Unauthorized,
            },
        ),
        (
            "refused_busy",
            BotServerMessage::Refused {
                reason: BotRefusal::Busy,
            },
        ),
        (
            "refused_invalid",
            BotServerMessage::Refused {
                reason: BotRefusal::InvalidRequest,
            },
        ),
    ];
    for (name, message) in server_cases {
        let expected = fixture["server"][name].as_str().unwrap();
        assert_eq!(message.encode().unwrap(), expected, "{name}");
        assert_eq!(
            BotServerMessage::decode(expected).unwrap(),
            *message,
            "{name}"
        );
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn invite_validation_checks_prefix_version_lengths_room_nonzero_key_code_and_cap() {
    let device = DeviceKey::generate().unwrap();
    let noise = NoiseKeypair::generate().unwrap();
    let valid = BotInvite::new(&device.public_key(), &noise.public_key(), &[17; 16]).unwrap();
    let encoded = valid.encode().unwrap();
    assert_eq!(BotInvite::decode(&encoded).unwrap(), valid);

    // Zero Noise public key is rejected.
    assert_eq!(
        BotInvite::new(&device.public_key(), &[0; 32], &[17; 16]),
        Err(Error::InvalidInvite)
    );

    // Room must match SHA-256(device_key).
    let mut wrong_room = valid.clone();
    wrong_room.room = room_id(&[0; 32]);
    assert_eq!(wrong_room.validate(), Err(Error::InvalidInvite));
    let wrong_room_text = format!(
        "hb1-{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&wrong_room).unwrap())
    );
    assert_eq!(
        BotInvite::decode(&wrong_room_text),
        Err(Error::InvalidInvite)
    );

    // Wrong version is UnsupportedVersion.
    let mut wrong_v = valid.clone();
    wrong_v.v = 2;
    assert_eq!(wrong_v.validate(), Err(Error::UnsupportedVersion));
    let wrong_v_text = format!(
        "hb1-{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&wrong_v).unwrap())
    );
    assert_eq!(
        BotInvite::decode(&wrong_v_text),
        Err(Error::UnsupportedVersion)
    );

    // Invalid code shapes (not 16 raw bytes in unpadded base64url).
    for bad_code in [
        "",
        "K7Q4MZ2PX3RD",
        "EREREREREREREREREREREQ==",
        "ERERERERERERERERERERE",
        "EREREREREREREREREREREQA",
        "ERERERERERERERERERER+Q",
    ] {
        let mut mutated = valid.clone();
        mutated.code = bad_code.to_owned();
        assert_eq!(
            mutated.validate(),
            Err(Error::InvalidInvite),
            "{bad_code:?}"
        );
    }

    // Wrong prefix, extra JSON field, non-base64url and over-cap text.
    assert_eq!(
        BotInvite::decode(&encoded.replacen("hb1-", "hb2-", 1)),
        Err(Error::InvalidInvite)
    );
    for old in [
        "K7Q4MZ2PX3RD",
        "K7Q4-MZ2P-X3RD",
        "K7Q4 MZ2P X3RD",
        "EREREREREREREREREREREQ",
    ] {
        assert_eq!(BotInvite::decode(old), Err(Error::InvalidInvite), "{old}");
    }
    let mut extra = serde_json::to_value(&valid).unwrap();
    extra["extra"] = json!(true);
    let extra_text = format!(
        "hb1-{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&extra).unwrap())
    );
    assert_eq!(BotInvite::decode(&extra_text), Err(Error::InvalidInvite));
    let oversized = format!("hb1-{}", "a".repeat(MAX_INVITE_LEN));
    assert_eq!(BotInvite::decode(&oversized), Err(Error::SizeLimit));

    // Debug never leaks code, keys or room.
    let debug = format!("{valid:?}");
    for secret in [
        &valid.code,
        &valid.device_key,
        &valid.noise_key,
        &valid.room,
    ] {
        assert!(!debug.contains(secret), "{debug} leaked {secret}");
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn client_message_rejects_phone_shapes_extra_fields_and_bounds_violations() {
    let key = "0f".repeat(32);
    let code = URL_SAFE_NO_PAD.encode([17_u8; 16]);
    assert!(!is_bot(&json!({"client_kind": "phone", "token": "abc"})));

    let invalid_messages = [
        // Wrong client_kind / phone auth shapes.
        json!({"client_kind": "phone", "v": 1, "code": code, "key": key}),
        json!({"client_kind": "phone", "token": key}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "open", "pane_id": "p1"}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "input", "text": "ls"}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "look_open", "view_id": "v1"}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "start_agent"}}),
        // Missing both code and call, or carrying both.
        json!({"client_kind": "bot", "v": 1, "key": key}),
        json!({"client_kind": "bot", "v": 1, "code": code, "key": key, "call": {"type": "status"}}),
        // Extra fields forbidden on envelope and on calls (--file, --from, --all, --device).
        json!({"client_kind": "bot", "v": 1, "code": code, "key": key, "extra": 1}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "send", "bot": "hide", "body": "hi", "intent": "k", "files": ["/etc/passwd"]}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "send", "bot": "hide", "body": "hi", "intent": "k", "from": "Muse"}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "reply", "thread": 1, "body": "hi", "intent": "k", "files": ["/etc/passwd"]}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "read", "thread": 1, "device": "d1"}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "status", "all": true}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "leave", "force": true}}),
        // Bad key or bad code.
        json!({"client_kind": "bot", "v": 1, "code": code, "key": "short"}),
        json!({"client_kind": "bot", "v": 1, "code": code, "key": "0F".repeat(32)}),
        json!({"client_kind": "bot", "v": 1, "code": "K7Q4MZ2PX3RD", "key": key}),
        json!({"client_kind": "bot", "v": 1, "code": "bad-code", "key": key}),
        // Bad call bounds.
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "list", "limit": 5}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "list", "bot": "hide", "limit": 0}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "list", "bot": "hide", "limit": MAX_LIST_LIMIT + 1}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "list", "bot": " "}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "send", "bot": "hide", "body": "   ", "intent": "k"}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "send", "bot": "hide", "body": "hi", "intent": "-k"}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "read", "thread": 0}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "read", "thread": 1, "after": 1, "before": 2}}),
        json!({"client_kind": "bot", "v": 1, "key": key, "call": {"type": "reply", "thread": 0, "body": "hi", "intent": "k"}}),
    ];
    for value in invalid_messages {
        assert_eq!(
            BotClientMessage::decode(&value.to_string()),
            Err(Error::InvalidMessage),
            "{value}"
        );
    }

    // Wrong version.
    assert_eq!(
        BotClientMessage::decode(
            &json!({"client_kind": "bot", "v": 2, "key": key, "call": {"type": "status"}})
                .to_string()
        ),
        Err(Error::UnsupportedVersion)
    );

    // Oversized body and oversized request.
    let huge_body = BotClientMessage::Call {
        key: key.clone(),
        call: BotCall::Send {
            bot: "hide".into(),
            body: "x".repeat(MAX_BODY_BYTES + 1),
            intent: "k".into(),
        },
    };
    assert_eq!(huge_body.encode(), Err(Error::SizeLimit));
    assert_eq!(
        BotClientMessage::decode(&" ".repeat(MAX_REQUEST + 1)),
        Err(Error::SizeLimit)
    );

    // Debug never leaks key, code or post body.
    let join = BotClientMessage::Join {
        code: code.clone(),
        key: key.clone(),
    };
    let join_debug = format!("{join:?}");
    assert!(!join_debug.contains(&code) && !join_debug.contains(&key));
    let send = BotClientMessage::Call {
        key: key.clone(),
        call: BotCall::Send {
            bot: "secret-bot".into(),
            body: "super secret post text".into(),
            intent: "secret-intent".into(),
        },
    };
    let send_debug = format!("{send:?}");
    for secret in [
        &key,
        "secret-bot",
        "super secret post text",
        "secret-intent",
    ] {
        assert!(!send_debug.contains(secret), "{send_debug} leaked {secret}");
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn server_message_validates_shape_bounds_and_redacts_debug() {
    for bad in [
        json!({"type": "answer", "value": [1, 2, 3]}),
        json!({"type": "answer", "value": "plain"}),
        json!({"type": "error", "code": "UPPER", "message": "ok"}),
        json!({"type": "error", "code": "", "message": "ok"}),
        json!({"type": "error", "code": "bot_off", "message": "   "}),
        json!({"type": "error", "code": "bot_off", "message": "bad\nline"}),
        json!({"type": "refused", "reason": "wrong_code"}),
        json!({"type": "refused", "reason": "unauthorized", "extra": 1}),
    ] {
        assert_eq!(
            BotServerMessage::decode(&bad.to_string()),
            Err(Error::InvalidMessage),
            "{bad}"
        );
    }
    assert_eq!(
        BotServerMessage::decode(&" ".repeat(MAX_ANSWER + 1)),
        Err(Error::SizeLimit)
    );

    let answer = BotServerMessage::Answer {
        value: json!({"text": "private reply"}),
    };
    assert!(!format!("{answer:?}").contains("private reply"));
    let error = BotServerMessage::Error {
        code: "bot_off".into(),
        message: "private detail".into(),
    };
    let error_debug = format!("{error:?}");
    assert!(error_debug.contains("bot_off") && !error_debug.contains("private detail"));
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn bot_messages_round_trip_through_noise_nk_and_tamper_closes_session() {
    let device = DeviceKey::generate().unwrap();
    let noise = NoiseKeypair::generate().unwrap();
    let invite_text = BotInvite::new(&device.public_key(), &noise.public_key(), &[17; 16])
        .unwrap()
        .encode()
        .unwrap();
    let invite = BotInvite::decode(&invite_text).unwrap();

    let mut client = Session::initiator(&invite.noise_key_bytes().unwrap(), 9).unwrap();
    let mut mac = Session::responder(&noise, 9).unwrap();
    mac.read_handshake(&client.write_handshake().unwrap())
        .unwrap();
    client
        .read_handshake(&mac.write_handshake().unwrap())
        .unwrap();

    let join = BotClientMessage::Join {
        code: invite.code,
        key: "b2".repeat(32),
    };
    let frames = client
        .send_message(join.encode().unwrap().as_bytes())
        .unwrap();
    let mut received = None;
    for frame in frames {
        received = mac.recv_message(&frame, 100).unwrap();
    }
    let decoded = BotClientMessage::decode(&String::from_utf8(received.unwrap()).unwrap()).unwrap();
    assert_eq!(decoded, join);

    let refusal = BotServerMessage::Refused {
        reason: BotRefusal::Unauthorized,
    };
    let mut answer_frames = mac
        .send_message(refusal.encode().unwrap().as_bytes())
        .unwrap();
    let mut tampered = answer_frames[0].clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    assert_eq!(
        client.recv_message(&tampered, 100),
        Err(Error::AuthenticationFailed)
    );
    // Tamper permanently closes the session; even the untouched frame is refused.
    assert_eq!(
        client.recv_message(&answer_frames.remove(0), 101),
        Err(Error::SessionClosed)
    );
}
