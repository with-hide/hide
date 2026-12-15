use hide_relay_protocol::{
    admission::DeviceKey,
    noise::NoiseKeypair,
    qr::{APP_URL, PairingQr},
};

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn pairing_material_is_only_in_the_fragment_and_room_matches_device_key() {
    let key = DeviceKey::generate().unwrap();
    let noise = NoiseKeypair::generate().unwrap();
    let qr = PairingQr::new(
        &key.public_key(),
        &noise.public_key(),
        &[17; 16],
        "기기 <img src=x onerror=alert(1)>",
    )
    .unwrap();
    let url = qr.encode().unwrap();
    assert_eq!(url.split('#').next().unwrap(), APP_URL);
    assert!(PairingQr::decode(&url).unwrap() == qr);
    for bad in [
        url.replace("#pair=", "?pair="),
        url.replace("https://", "http://"),
        format!("{url}&extra=1"),
    ] {
        assert!(PairingQr::decode(&bad).is_err());
    }
    let mut wrong = qr.clone();
    wrong.room = hide_relay_protocol::admission::room_id(&[0; 32]);
    assert!(wrong.encode().is_err());
    wrong = qr;
    wrong.v = 1;
    assert!(wrong.encode().is_err());
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn device_name_is_bounded_utf8_plain_text_inside_the_fragment() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use hide_relay_protocol::Error;
    let key = DeviceKey::generate().unwrap();
    let noise = NoiseKeypair::generate().unwrap();
    let mut qr = PairingQr::new(
        &key.public_key(),
        &noise.public_key(),
        &[17; 16],
        "기기 <img src=x onerror=alert(1)>",
    )
    .unwrap();
    let url = qr.encode().unwrap();
    assert_eq!(url.split('#').next().unwrap(), APP_URL);
    assert_eq!(PairingQr::decode(&url).unwrap().name, qr.name);
    for name in ["a".repeat(128), "한".repeat(42)] {
        qr.name = name.clone();
        assert_eq!(PairingQr::decode(&qr.encode().unwrap()).unwrap().name, name);
    }
    for name in [
        "a".repeat(129),
        "한".repeat(43),
        String::new(),
        " \t".into(),
        "device\nname".into(),
    ] {
        qr.name = name;
        assert_eq!(qr.encode(), Err(Error::InvalidQr));
    }
    qr.name = "valid".into();
    let mut json = serde_json::to_vec(&qr).unwrap();
    let start = json.windows(5).position(|part| part == b"valid").unwrap();
    json[start] = 0xff;
    assert_eq!(
        PairingQr::decode(&format!("{APP_URL}#pair={}", URL_SAFE_NO_PAD.encode(json))).err(),
        Some(Error::InvalidQr)
    );
}

/// The QR a computer draws for the longest name it puts in one (128 bytes, with a quote and a backslash), byte for
/// byte: `tests/fixtures/pairing-qr.json` was made from the contract alone (its README), and the phone's own tests
/// read the same text through the app's scanners and the link path (`web/src/mobile/scanInApp.test.ts`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn the_fixture_is_the_qr_a_computer_draws() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/pairing-qr.json")).unwrap();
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
    let code: [u8; 16] = URL_SAFE_NO_PAD
        .decode(field("code"))
        .unwrap()
        .try_into()
        .unwrap();
    let qr = PairingQr::new(
        &DeviceKey::from_seed(&seed).public_key(),
        &noise,
        &code,
        field("name"),
    )
    .unwrap();
    assert_eq!(qr.encode().unwrap(), field("link"));
    let read = PairingQr::decode(field("link")).unwrap();
    assert_eq!(
        (
            read.name.as_str(),
            read.device_key.as_str(),
            read.room.as_str()
        ),
        (field("name"), field("device_key"), field("room"))
    );
}
