//! Web Push to paired phones (PRD D-09, D-19, D-21, D-23), and the payload
//! every phone's notice carries.
//!
//! The daemon signs with its own VAPID key (RFC 8292, ES256) and encrypts
//! each message for the phone's subscription (RFC 8291, aes128gcm), with
//! `ring` for the curve, HMAC and AES-GCM and `ureq` over rustls for the
//! POST: both are already in the build, and no other TLS stack is added.
//!
//! What is sent is the one notifier's (`crate::notifier`): a notice per line
//! of 내 차례, or one for several that came at once, never a finished turn or
//! a View alone. It goes as data: the line's title, the state
//! (`needs_you`), the row's status code and chosen second-line sentence, the
//! project, the line's kind and how many lines it stands for; never terminal
//! content. The sentence stays untranslated and is never logged. Status
//! words belong to the phone's language, so the phone page hands them to its
//! service worker and the worker composes the body (`web/public/m/sw.js`). A
//! later notice of the same line replaces it (same tag). Notices withdrawn
//! since ride along as tags to close.

use std::collections::BTreeSet;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use serde_json::{Value, json};

use hide_relay_protocol::admission::{self, FcmRequest, PushRequest};

use super::projection::AgentKey;
use super::store::{ApnsRegistration, FcmRegistration, PushMode, PushSubscription};
pub use hide_core::agent_state::push::{LineKind, Notice, NoticeState, is_own};

const RECORD_SIZE: u32 = 4096;
// aes128gcm adds a 16-byte salt, 4-byte record size, 1-byte key length,
// 65-byte P-256 public key, 1-byte delimiter and 16-byte authentication tag.
const MAX_PLAINTEXT_SIZE: usize = 4096 - 86 - 1 - 16;
/// The same body carried by the relay to Apple's push service or to Google's
/// FCM: the ciphertext is at most 3,000 bytes there (`admission::MAX_CIPHERTEXT`),
/// which holds a plaintext of this size (`docs/RELAY_PROTOCOL.md`, The
/// notification body).
pub const MAX_APP_PLAINTEXT: usize = admission::MAX_CIPHERTEXT - 86 - 1 - 16;
const TTL_SECS: u64 = 60 * 60;
const JWT_LIFETIME_SECS: u64 = 12 * 60 * 60;
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

/// The push services a subscription may point at. A paired phone chooses
/// the endpoint, so the daemon only ever posts to a known push service.
const PUSH_HOSTS: [&str; 4] = [
    "push.apple.com",
    "fcm.googleapis.com",
    "push.services.mozilla.com",
    "notify.windows.com",
];

fn host_allowed(host: &str) -> bool {
    PUSH_HOSTS
        .iter()
        .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
}

/// Whether the daemon may post to this endpoint: https to a known push
/// service; a debug build also accepts `http://127.0.0.1:<port>/...` for the
/// e2e fake push service.
pub fn endpoint_allowed(endpoint: &str) -> bool {
    if endpoint.len() > 2048 || endpoint.bytes().any(|b| b.is_ascii_control()) {
        return false;
    }
    // Parsed as the HTTP client will read it; any userinfo is refused
    // outright, because a client splits `host:port@other` differently from a
    // naive check and would connect to `other`.
    let Ok(uri) = endpoint.parse::<axum::http::Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    if authority.as_str().contains('@') {
        return false;
    }
    match uri.scheme_str() {
        Some("https") => {
            matches!(authority.port_u16(), None | Some(443)) && host_allowed(authority.host())
        }
        Some("http") if cfg!(debug_assertions) => {
            authority.host() == "127.0.0.1" && authority.port_u16().is_some()
        }
        _ => false,
    }
}

/// A subscription the phone sent, checked for shape before it is stored.
pub fn subscription_valid(push: &PushSubscription) -> bool {
    let key = URL_SAFE_NO_PAD.decode(push.p256dh.trim_end_matches('='));
    let auth = URL_SAFE_NO_PAD.decode(push.auth.trim_end_matches('='));
    endpoint_allowed(&push.endpoint)
        && key.is_ok_and(|key| key.len() == 65 && key[0] == 4)
        && auth.is_ok_and(|auth| auth.len() == 16)
}

/// The daemon's VAPID key pair.
pub struct Vapid {
    key: EcdsaKeyPair,
}

impl Vapid {
    /// A new key pair and its PKCS#8 bytes to store.
    pub fn generate() -> Result<(Self, Vec<u8>), String> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| "VAPID key generation failed".to_owned())?;
        let bytes = pkcs8.as_ref().to_vec();
        Ok((Self::from_pkcs8(&bytes)?, bytes))
    }

    pub fn from_pkcs8(bytes: &[u8]) -> Result<Self, String> {
        EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            bytes,
            &SystemRandom::new(),
        )
        .map(|key| Self { key })
        .map_err(|_| "the stored VAPID key is unreadable".to_owned())
    }

    /// The uncompressed public key, base64url: the phone's `applicationServerKey`.
    pub fn public_key(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.key.public_key().as_ref())
    }

    /// The `Authorization` header value for one push service origin.
    pub fn authorization(
        &self,
        audience: &str,
        subject: &str,
        now_secs: u64,
    ) -> Result<String, String> {
        let header = URL_SAFE_NO_PAD.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = URL_SAFE_NO_PAD.encode(
            json!({"aud": audience, "exp": now_secs + JWT_LIFETIME_SECS, "sub": subject})
                .to_string(),
        );
        let input = format!("{header}.{claims}");
        let signature = self
            .key
            .sign(&SystemRandom::new(), input.as_bytes())
            .map_err(|_| "VAPID signing failed".to_owned())?;
        Ok(format!(
            "vapid t={input}.{}, k={}",
            URL_SAFE_NO_PAD.encode(signature.as_ref()),
            self.public_key()
        ))
    }
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key);
    let mut context = ring::hmac::Context::with_key(&key);
    for part in parts {
        context.update(part);
    }
    let mut out = [0_u8; 32];
    out.copy_from_slice(context.sign().as_ref());
    out
}

/// RFC 8291 section 3.4 once the ECDH secret is known: derives the key and
/// nonce and returns the whole aes128gcm body (header, then one record).
pub fn encrypt_with_secret(
    ecdh_secret: &[u8],
    auth_secret: &[u8],
    ua_public: &[u8],
    as_public: &[u8],
    salt: &[u8; 16],
    plaintext: &[u8],
) -> Result<Vec<u8>, String> {
    if plaintext.len() > MAX_PLAINTEXT_SIZE {
        return Err("the message exceeds the 4 KiB Web Push body limit".to_owned());
    }
    let prk_key = hmac(auth_secret, &[ecdh_secret]);
    let ikm = hmac(&prk_key, &[b"WebPush: info\0", ua_public, as_public, &[1]]);
    let prk = hmac(salt, &[&ikm]);
    let cek = hmac(&prk, &[b"Content-Encoding: aes128gcm\0", &[1]]);
    let nonce = hmac(&prk, &[b"Content-Encoding: nonce\0", &[1]]);
    let key = ring::aead::UnboundKey::new(&ring::aead::AES_128_GCM, &cek[..16])
        .map_err(|_| "content key rejected".to_owned())?;
    let key = ring::aead::LessSafeKey::new(key);
    let nonce = ring::aead::Nonce::try_assume_unique_for_key(&nonce[..12])
        .map_err(|_| "nonce rejected".to_owned())?;
    let mut record = plaintext.to_vec();
    // The last (and only) record's padding delimiter.
    record.push(2);
    if record.len() + 16 > RECORD_SIZE as usize {
        return Err("the message is longer than one record".to_owned());
    }
    key.seal_in_place_append_tag(nonce, ring::aead::Aad::empty(), &mut record)
        .map_err(|_| "encryption failed".to_owned())?;
    let mut body = Vec::with_capacity(16 + 4 + 1 + as_public.len() + record.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(u8::try_from(as_public.len()).map_err(|_| "key id too long".to_owned())?);
    body.extend_from_slice(as_public);
    body.extend_from_slice(&record);
    Ok(body)
}

/// Encrypts one message for a phone's P-256 key and authentication secret
/// with a fresh sender key and salt: RFC 8291, whether the phone carries the
/// body over Web Push or through the relay to Apple.
pub fn encrypt_for(p256dh: &str, auth: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let ua_public = URL_SAFE_NO_PAD
        .decode(p256dh.trim_end_matches('='))
        .map_err(|_| "the subscription key is not base64url".to_owned())?;
    if ua_public.len() != 65 || ua_public[0] != 4 {
        return Err("the subscription key is not a P-256 point".to_owned());
    }
    let auth = URL_SAFE_NO_PAD
        .decode(auth.trim_end_matches('='))
        .map_err(|_| "the subscription secret is not base64url".to_owned())?;
    if auth.len() != 16 {
        return Err("the subscription secret is not 16 bytes".to_owned());
    }
    let rng = SystemRandom::new();
    let private = ring::agreement::EphemeralPrivateKey::generate(&ring::agreement::ECDH_P256, &rng)
        .map_err(|_| "sender key generation failed".to_owned())?;
    let as_public = private
        .compute_public_key()
        .map_err(|_| "sender key generation failed".to_owned())?;
    let mut salt = [0_u8; 16];
    getrandom::getrandom(&mut salt).map_err(|error| error.to_string())?;
    let peer =
        ring::agreement::UnparsedPublicKey::new(&ring::agreement::ECDH_P256, ua_public.clone());
    let secret = ring::agreement::agree_ephemeral(private, &peer, |secret| secret.to_vec())
        .map_err(|_| "the subscription key is not a P-256 point".to_owned())?;
    encrypt_with_secret(
        &secret,
        &auth,
        &ua_public,
        as_public.as_ref(),
        &salt,
        plaintext,
    )
}

/// Encrypts one message for a Web Push subscription with a fresh sender key
/// and salt.
pub fn encrypt(push: &PushSubscription, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    encrypt_for(&push.p256dh, &push.auth, plaintext)
}

/// Apple's collapse header, which its network reads in plain text. It is an
/// HMAC prefix under the phone's own authentication secret over the agent
/// tag, so it is stable for one agent on one phone and says nothing: never an
/// agent key, a pane id or a title (`docs/RELAY_PROTOCOL.md`, The collapse
/// value). A later notice for the same agent replaces the earlier one.
pub fn collapse(auth: &[u8], tag: &str) -> String {
    URL_SAFE_NO_PAD.encode(&hmac(auth, &[b"hide-collapse\0", tag.as_bytes()])[..24])
}

/// The push request for an iOS app phone: the notice JSON encrypted for the
/// phone's key exactly as Web Push carries it, and the collapse value. The
/// request id is the link's to assign (`docs/RELAY_PROTOCOL.md`, The
/// notification body).
pub fn app_request(
    registration: &ApnsRegistration,
    payload: &Value,
) -> Result<PushRequest, &'static str> {
    let plaintext = notice_plaintext(payload, MAX_APP_PLAINTEXT)?;
    let body = encrypt_for(&registration.p256dh, &registration.auth, &plaintext)
        .map_err(|_| "encrypt_failed")?;
    let auth = URL_SAFE_NO_PAD
        .decode(registration.auth.trim_end_matches('='))
        .map_err(|_| "encrypt_failed")?;
    let tag = payload.get("tag").and_then(Value::as_str).unwrap_or("");
    Ok(PushRequest {
        id: 0,
        environment: registration.environment,
        token: registration.token.clone(),
        collapse: collapse(&auth, tag),
        payload: URL_SAFE_NO_PAD.encode(body),
    })
}

/// The push request for an Android app phone: the same body `app_request`
/// builds, for the phone's key, and no collapse value: FCM has none, and the
/// app replaces an agent's earlier notification by the tag inside the body.
/// The request id is the link's to assign.
pub fn fcm_request(
    registration: &FcmRegistration,
    payload: &Value,
) -> Result<FcmRequest, &'static str> {
    let plaintext = notice_plaintext(payload, MAX_APP_PLAINTEXT)?;
    let body = encrypt_for(&registration.p256dh, &registration.auth, &plaintext)
        .map_err(|_| "encrypt_failed")?;
    Ok(FcmRequest {
        id: 0,
        token: registration.token.clone(),
        payload: URL_SAFE_NO_PAD.encode(body),
    })
}

/// Fit the notice to its transport. The receiver may reconcile only a
/// whole state. The legacy clear list is best effort and can be shortened.
fn notice_plaintext(payload: &Value, budget: usize) -> Result<Vec<u8>, &'static str> {
    let mut payload = payload.clone();
    loop {
        let text = payload.to_string();
        if text.len() <= budget {
            return Ok(text.into_bytes());
        }
        if payload["notice_state"]["complete"] == true {
            payload["notice_state"] = json!({"tags": [], "complete": false});
            continue;
        }
        let Some(clear) = payload
            .get_mut("clear")
            .and_then(Value::as_array_mut)
            .filter(|clear| !clear.is_empty())
        else {
            return Err("payload_too_large");
        };
        clear.pop();
    }
}

/// `https://host[:port]` of an endpoint: the JWT audience.
fn origin_of(endpoint: &str) -> String {
    let (scheme, rest) = endpoint.split_once("://").unwrap_or(("https", endpoint));
    let host = rest.split('/').next().unwrap_or("");
    format!("{scheme}://{host}")
}

/// How a send ended.
#[derive(Debug, Eq, PartialEq)]
pub enum SendOutcome {
    Delivered,
    /// The push service says the subscription no longer exists (404, 410).
    Gone(u16),
    Failed(String),
}

/// A fully encrypted and signed Web Push, ready for its one HTTP attempt.
/// Separating preparation lets Mobile keep closes when no request can be made.
pub struct Prepared {
    endpoint: String,
    body: Vec<u8>,
    authorization: String,
    topic: String,
}

pub fn prepare(
    vapid: &Vapid,
    subject: &str,
    push: &PushSubscription,
    payload: &Value,
    now_secs: u64,
) -> Result<Prepared, String> {
    if !endpoint_allowed(&push.endpoint) {
        return Err("the endpoint is not a known push service".to_owned());
    }
    let plaintext = notice_plaintext(payload, MAX_PLAINTEXT_SIZE)?;
    let body = encrypt(push, &plaintext)?;
    let authorization = vapid.authorization(&origin_of(&push.endpoint), subject, now_secs)?;
    let topic = URL_SAFE_NO_PAD.encode(
        &ring::digest::digest(
            &ring::digest::SHA256,
            payload
                .get("tag")
                .and_then(Value::as_str)
                .unwrap_or("")
                .as_bytes(),
        )
        .as_ref()[..24],
    );
    Ok(Prepared {
        endpoint: push.endpoint.clone(),
        body,
        authorization,
        topic,
    })
}

impl Prepared {
    pub fn send(self) -> SendOutcome {
        let agent = hide_tls::https::agent(
            ureq::Agent::config_builder()
                .timeout_global(Some(HTTP_TIMEOUT))
                .http_status_as_error(false)
                // The allowlisted service answers itself; a redirect could send
                // the signed request anywhere.
                .max_redirects(0)
                .build(),
        );
        let result = agent
            .post(&self.endpoint)
            .header("Authorization", &self.authorization)
            .header("Content-Encoding", "aes128gcm")
            .header("Content-Type", "application/octet-stream")
            .header("TTL", &TTL_SECS.to_string())
            .header("Urgency", "high")
            .header("Topic", &self.topic)
            .send(&self.body[..]);
        match result {
            Ok(response) => match response.status().as_u16() {
                200..=299 => SendOutcome::Delivered,
                status @ (404 | 410) => SendOutcome::Gone(status),
                status => SendOutcome::Failed(format!("the push service answered {status}")),
            },
            Err(error) => SendOutcome::Failed(error.to_string()),
        }
    }
}

/// The saved `app_closed` spelling is retained for compatibility; its policy
/// rests only during actual computer use with a desktop notice route enabled.
pub fn mode_allows(mode: PushMode, computer_in_use: bool) -> bool {
    mode == PushMode::Always || !computer_in_use
}

/// Whether a notice's payload ([`payload`]) is a line's no agent row
/// carries, or a batch's: only a phone whose app opens it is sent one.
pub fn payload_is_own(payload: &Value) -> bool {
    payload
        .get("device_id")
        .and_then(Value::as_str)
        .is_some_and(|device| {
            is_own(&AgentKey {
                device_id: device.to_owned(),
                pane_id: String::new(),
            })
        })
}

/// Whether an iOS app phone's registration can be stored: a device token the
/// relay accepts, and the key and secret in the same shape a Web Push
/// subscription carries.
pub fn registration_valid(registration: &ApnsRegistration) -> bool {
    admission::token_valid(&registration.token)
        && encrypt_for(&registration.p256dh, &registration.auth, &[]).is_ok()
}

/// Whether an Android app phone's registration can be stored: a token the
/// relay accepts and the key in the shape `registration_valid` checks.
pub fn fcm_registration_valid(registration: &FcmRegistration) -> bool {
    admission::fcm_token_valid(&registration.token)
        && encrypt_for(&registration.p256dh, &registration.auth, &[]).is_ok()
}

/// The JSON a phone's service worker receives.
pub fn payload(notice: &Notice, clear: &BTreeSet<AgentKey>) -> Value {
    json!({
        "title": notice.title,
        "state": notice.state.as_str(),
        "status_code": notice.status_code,
        "detail": notice.detail,
        "subject": notice.subject,
        "place": notice.place,
        "tag": notice.key.tag(),
        "device_id": notice.key.device_id,
        "pane_id": notice.key.pane_id,
        "kind": notice.kind.as_str(),
        "count": notice.count,
        "clear": clear.iter().map(AgentKey::tag).collect::<Vec<_>>(),
    })
}

/// Reconciliation for a phone that advertised the capability. Its exact
/// size is checked again together with the notice before encryption.
pub(super) fn with_notice_state(payload: &mut Value, tags: Vec<String>) {
    payload["notice_state"] = json!(crate::notifier::notice_state(tags, MAX_PLAINTEXT_SIZE));
    payload
        .as_object_mut()
        .expect("notice payload")
        .remove("clear");
}

/// What a notice asks of the person, for the app's notification to offer the action that fits (a Reply to a
/// question, an Approve to an approval) and for that action to be checked later against the same ask: `turn` is
/// the agent's last change of state, which `input` compares with the agent's now. Only a notice that sends the
/// person to an agent waiting on a question or an approval carries one.
pub fn with_ask(payload: &mut Value, agent: &super::projection::PhoneAgent) {
    if payload.get("state").and_then(Value::as_str) != Some("needs_you") {
        return;
    }
    let (Some(at), "question" | "approval") = (agent.changed_at_unix_ms, agent.demand.as_str())
    else {
        return;
    };
    payload["ask"] = json!({"kind": agent.demand, "turn": at.to_string()});
}

/// How many lines 내 차례 has as the notice leaves (`needs_you_lines`), the
/// number the phone's app shows on its icon for this computer: an older app
/// ignores it, and a notice that is no line of 내 차례 (a phone paired)
/// carries none, so the app keeps the number it had.
pub fn with_lines(payload: &mut Value, lines: usize) {
    payload["needs_you_lines"] = json!(lines);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::mobile::projection::project;

    fn b64(text: &str) -> Vec<u8> {
        URL_SAFE_NO_PAD.decode(text).unwrap()
    }

    /// RFC 8291 Appendix A: the example's inputs produce its header and
    /// ciphertext byte for byte.
    #[test]
    fn rfc8291_appendix_a_vector() {
        let as_public = b64(
            "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8",
        );
        let ua_public = b64(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        );
        let secret = b64("kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs");
        let auth = b64("BTBZMqHH6r4Tts7J_aSIgg");
        let salt: [u8; 16] = b64("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let plaintext = b64("V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24");
        let body =
            encrypt_with_secret(&secret, &auth, &ua_public, &as_public, &salt, &plaintext).unwrap();
        let expected_header = b64(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8",
        );
        let expected_cipher =
            b64("8pfeW0KbunFT06SuDKoJH9Ql87S1QUrdirN6GcG7sFz1y1sqLgVi1VhjVkHsUoEsbI_0LpXMuGvnzQ");
        assert_eq!(&body[..86], &expected_header[..]);
        assert_eq!(&body[86..], &expected_cipher[..]);
        // The intermediate keys the appendix lists.
        let prk_key = hmac(&auth, &[&secret]);
        assert_eq!(
            URL_SAFE_NO_PAD.encode(prk_key),
            "Snr3JMxaHVDXHWJn5wdC52WjpCtd2EIEGBykDcZW32k"
        );
        let ikm = hmac(
            &prk_key,
            &[b"WebPush: info\0", &ua_public, &as_public, &[1]],
        );
        assert_eq!(
            URL_SAFE_NO_PAD.encode(ikm),
            "S4lYMb_L0FxCeq0WhDx813KgSYqU26kOyzWUdsXYyrg"
        );
    }

    /// The iOS app's body is the same RFC 8291 bytes, base64url: Appendix A's
    /// inputs give the `hide` value `docs/RELAY_PROTOCOL.md` lists, which the
    /// relay's own test wraps in Apple's body.
    #[test]
    fn the_app_body_vector_is_appendix_a_in_base64url() {
        let body = encrypt_with_secret(
            &b64("kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs"),
            &b64("BTBZMqHH6r4Tts7J_aSIgg"),
            &b64("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"),
            &b64("BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8"),
            &b64("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap(),
            b"When I grow up, I want to be a watermelon",
        )
        .unwrap();
        assert_eq!(URL_SAFE_NO_PAD.encode(body), APP_BODY_VECTOR);
    }

    /// The `hide` value of the documented vector (`docs/RELAY_PROTOCOL.md`).
    const APP_BODY_VECTOR: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

    /// Apple reads the collapse value in plain text: stable for one agent on
    /// one phone, different across agents and phones, and never the tag.
    #[test]
    fn the_collapse_value_is_opaque_and_stable_per_phone_and_agent() {
        let tag = "device-1:w1:p1";
        let one = collapse(&[1; 16], tag);
        assert_eq!(one, collapse(&[1; 16], tag));
        assert_ne!(one, collapse(&[2; 16], tag));
        assert_ne!(one, collapse(&[1; 16], "device-1:w1:p2"));
        assert_eq!(one.len(), 32);
        assert!(one.len() <= admission::MAX_COLLAPSE);
        assert!(!one.contains("w1") && !one.contains("device"));
    }

    /// Past the bound only the tags to close shrink, from the end; a notice
    /// that still does not fit is refused rather than cut.
    #[test]
    fn an_app_plaintext_sheds_tags_to_close_and_never_its_notice() {
        let tags: Vec<String> = (0..400).map(|n| format!("device-1:w1:p{n}")).collect();
        let payload = json!({"title": "task", "tag": "device-1:w1:p1", "clear": tags});
        let plain: Value =
            serde_json::from_slice(&notice_plaintext(&payload, MAX_APP_PLAINTEXT).unwrap())
                .unwrap();
        assert!(plain.to_string().len() <= MAX_APP_PLAINTEXT);
        assert_eq!(plain["title"], "task");
        let kept = plain["clear"].as_array().unwrap();
        assert!(!kept.is_empty() && kept.len() < 400);
        assert_eq!(kept[0], "device-1:w1:p0");
        let huge = json!({"title": "x".repeat(MAX_APP_PLAINTEXT), "clear": []});
        assert_eq!(
            notice_plaintext(&huge, MAX_APP_PLAINTEXT),
            Err("payload_too_large")
        );
    }

    #[test]
    fn notice_state_that_cannot_fit_with_a_push_is_marked_incomplete() {
        let mut payload =
            json!({"title": "x".repeat(MAX_APP_PLAINTEXT / 2), "clear": ["node|gone"]});
        with_notice_state(
            &mut payload,
            vec![
                "hide:list|z".repeat(45),
                "hide:list|y".repeat(45),
                "hide:list|w".repeat(45),
            ],
        );
        assert_eq!(payload["notice_state"]["complete"], true);
        let plain: Value =
            serde_json::from_slice(&notice_plaintext(&payload, MAX_APP_PLAINTEXT).unwrap())
                .unwrap();
        assert_eq!(plain["title"], payload["title"]);
        assert_eq!(
            plain["notice_state"],
            json!({"tags": [], "complete": false})
        );
        assert!(plain.get("clear").is_none());
    }

    /// A message encrypted for a subscription decrypts with the phone's key.
    #[test]
    fn a_message_round_trips_through_ecdh() {
        let rng = SystemRandom::new();
        let phone =
            ring::agreement::EphemeralPrivateKey::generate(&ring::agreement::ECDH_P256, &rng)
                .unwrap();
        let phone_public = phone.compute_public_key().unwrap();
        let auth = [7_u8; 16];
        let push = PushSubscription {
            endpoint: "https://web.push.apple.com/abc".into(),
            p256dh: URL_SAFE_NO_PAD.encode(phone_public.as_ref()),
            auth: URL_SAFE_NO_PAD.encode(auth),
        };
        assert!(subscription_valid(&push));
        let body = encrypt(&push, b"{\"title\":\"t\"}").unwrap();
        let salt: [u8; 16] = body[..16].try_into().unwrap();
        let as_public = body[21..86].to_vec();
        let peer =
            ring::agreement::UnparsedPublicKey::new(&ring::agreement::ECDH_P256, as_public.clone());
        let secret =
            ring::agreement::agree_ephemeral(phone, &peer, |secret| secret.to_vec()).unwrap();
        let prk_key = hmac(&auth, &[&secret]);
        let ikm = hmac(
            &prk_key,
            &[b"WebPush: info\0", phone_public.as_ref(), &as_public, &[1]],
        );
        let prk = hmac(&salt, &[&ikm]);
        let cek = hmac(&prk, &[b"Content-Encoding: aes128gcm\0", &[1]]);
        let nonce = hmac(&prk, &[b"Content-Encoding: nonce\0", &[1]]);
        let key = ring::aead::LessSafeKey::new(
            ring::aead::UnboundKey::new(&ring::aead::AES_128_GCM, &cek[..16]).unwrap(),
        );
        let mut record = body[86..].to_vec();
        let plain = key
            .open_in_place(
                ring::aead::Nonce::try_assume_unique_for_key(&nonce[..12]).unwrap(),
                ring::aead::Aad::empty(),
                &mut record,
            )
            .unwrap();
        assert_eq!(plain, b"{\"title\":\"t\"}\x02");
    }

    #[test]
    fn the_vapid_token_verifies_with_the_public_key() {
        let (vapid, pkcs8) = Vapid::generate().unwrap();
        let reloaded = Vapid::from_pkcs8(&pkcs8).unwrap();
        assert_eq!(vapid.public_key(), reloaded.public_key());
        let header = reloaded
            .authorization("https://web.push.apple.com", "mailto:hide@localhost", 1_000)
            .unwrap();
        let token = header
            .strip_prefix("vapid t=")
            .unwrap()
            .split(", k=")
            .next()
            .unwrap();
        let (input, signature) = token.rsplit_once('.').unwrap();
        let claims: Value = serde_json::from_slice(&b64(input.split('.').nth(1).unwrap())).unwrap();
        assert_eq!(claims["aud"], "https://web.push.apple.com");
        assert_eq!(claims["exp"], 1_000 + JWT_LIFETIME_SECS);
        let public = b64(&reloaded.public_key());
        ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, public)
            .verify(input.as_bytes(), &b64(signature))
            .expect("signature verifies");
    }

    #[test]
    fn only_known_push_services_are_reachable() {
        assert!(endpoint_allowed("https://web.push.apple.com/QGuW"));
        assert!(endpoint_allowed("https://fcm.googleapis.com/fcm/send/x"));
        assert!(endpoint_allowed(
            "https://updates.push.services.mozilla.com/wpush/v2/x"
        ));
        assert!(!endpoint_allowed("https://example.com/push"));
        assert!(!endpoint_allowed("https://push.apple.com.evil.test/x"));
        assert!(!endpoint_allowed("https://user@web.push.apple.com/x"));
        assert!(!endpoint_allowed(
            "https://web.push.apple.com:1@evil.test/x"
        ));
        assert!(!endpoint_allowed("https://fcm.googleapis.com:8443/x"));
        assert!(!endpoint_allowed("http://web.push.apple.com/x"));
        assert!(!endpoint_allowed("http://10.0.0.1:80/x"));
        // The e2e fake service, in this debug test build only.
        assert_eq!(
            endpoint_allowed("http://127.0.0.1:4000/push/1"),
            cfg!(debug_assertions)
        );
    }

    /// The worker receives the row's sentence and status unchanged, not a
    /// translated body. An old worker ignores the additive fields.
    #[test]
    fn the_payload_carries_the_rows_sentence_and_status_unchanged() {
        let notice = Notice {
            key: AgentKey {
                device_id: "mini".into(),
                pane_id: "w2:p1".into(),
            },
            kind: LineKind::Agent,
            count: 1,
            title: "fix the build".into(),
            state: NoticeState::NeedsYou,
            status_code: Some("question".into()),
            detail: Some("빌드 수정 완료".into()),
            subject: None,
            place: "contong".into(),
        };
        let clear = BTreeSet::from([AgentKey {
            device_id: "local".into(),
            pane_id: "w1:p1".into(),
        }]);
        assert_eq!(
            payload(&notice, &clear),
            json!({
                "title": "fix the build",
                "state": "needs_you",
                "status_code": "question",
                "detail": "빌드 수정 완료",
                "subject": null,
                "place": "contong",
                "tag": "mini|w2:p1",
                "device_id": "mini",
                "pane_id": "w2:p1",
                "kind": "agent",
                "count": 1,
                "clear": ["local|w1:p1"],
            })
        );
        // A question the core asks for the agent goes as what it is; the
        // phone words it (hide-plan B14).
        let review = Notice {
            detail: None,
            subject: serde_json::from_value(json!({"cause": "plan_review", "steps": 5})).unwrap(),
            ..notice.clone()
        };
        assert_eq!(
            payload(&review, &clear)["subject"],
            json!({"cause": "plan_review", "steps": 5})
        );
        let asking = Notice {
            state: NoticeState::NeedsYou,
            place: String::new(),
            ..notice
        };
        let payload = payload(&asking, &BTreeSet::new());
        assert_eq!(payload["state"], "needs_you");
        assert_eq!(payload["place"], "");
        assert!(payload.get("body").is_none());
    }

    /// A notice asks an action of the person only while its agent waits on a question or an approval, and carries the
    /// state change the action is later checked against.
    #[test]
    fn a_notice_carries_the_ask_its_action_is_checked_against_only_for_a_question_or_an_approval() {
        let agent = |demand: &str, changed_at: Option<u64>| {
            let row = json!({
                "pane_id": "w1:p1", "group": "needs_you", "mark": "turn", "identity_label": "t",
                "agent_kind": "claude", "status_code": demand, "demand": demand,
                "changed_at_unix_ms": changed_at,
            });
            project(&json!({"navigator": {"agents": [row]}}), "local")
                .agents()
                .next()
                .cloned()
                .unwrap()
        };
        let ask = |state: &str, demand: &str, at: Option<u64>| {
            let mut payload = json!({"state": state});
            with_ask(&mut payload, &agent(demand, at));
            payload.get("ask").cloned()
        };
        assert_eq!(
            ask("needs_you", "question", Some(5)),
            Some(json!({"kind": "question", "turn": "5"}))
        );
        assert_eq!(
            ask("needs_you", "approval", Some(6)),
            Some(json!({"kind": "approval", "turn": "6"}))
        );
        assert_eq!(
            ask("needs_you", "error", Some(5)),
            None,
            "no action for any other demand"
        );
        assert_eq!(
            ask("needs_you", "question", None),
            None,
            "no turn to check against, no action"
        );
        assert_eq!(
            ask("done", "question", Some(5)),
            None,
            "a finished task offers none"
        );
    }

    /// RFC 8291 overhead belongs inside the push service's 4096-byte cap,
    /// not just inside its record. A maximal payload fits; one more byte is
    /// a reported failure, without logging or truncating its sentence.
    #[test]
    fn the_encrypted_push_body_is_at_most_four_kibibytes() {
        let notice = Notice {
            key: AgentKey {
                device_id: "mini".into(),
                pane_id: "w2:p1".into(),
            },
            kind: LineKind::Agent,
            count: 1,
            title: "🦀".repeat(80),
            state: NoticeState::NeedsYou,
            status_code: Some("done".into()),
            detail: Some("🦀".repeat(80)),
            subject: None,
            place: String::new(),
        };
        let mut data = payload(&notice, &BTreeSet::new());
        let remaining = 3993 - data.to_string().len();
        data["place"] = json!("p".repeat(remaining));
        let mut plaintext = data.to_string().into_bytes();
        assert_eq!(plaintext.len(), 3993);
        let encrypted =
            encrypt_with_secret(&[0; 32], &[0; 16], &[0; 65], &[0; 65], &[0; 16], &plaintext)
                .unwrap();
        assert_eq!(encrypted.len(), 4096);
        plaintext.push(b' ');
        assert!(
            encrypt_with_secret(&[0; 32], &[0; 16], &[0; 65], &[0; 65], &[0; 16], &plaintext)
                .is_err()
        );
    }

    #[test]
    fn the_mode_decides_by_computer_use() {
        assert!(mode_allows(PushMode::AppClosed, false));
        assert!(!mode_allows(PushMode::AppClosed, true));
        assert!(mode_allows(PushMode::Always, true));
    }
}
