//! What Mobile keeps on disk: `mobile.json` (the push mode, the serve entry
//! hide added, the relay keys and the VAPID key), `phones.json` (each
//! paired phone) and `mobile-views.json` (`look_budget.rs`). All are owner-only and written whole through a temporary file and
//! a rename, so a crash leaves the old file or the new one, never a torn one.
//!
//! Credentials belong to a transport scope; only their hashes are stored.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PushMode {
    #[default]
    #[serde(alias = "off")]
    /// Rest during actual computer use when desktop Needs You notices are on.
    AppClosed,
    Always,
}

impl PushMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "app_closed" => Some(Self::AppClosed),
            "always" => Some(Self::Always),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AppClosed => "app_closed",
            Self::Always => "always",
        }
    }
}

/// The one `tailscale serve` entry hide added: the HTTPS handler at `/` on
/// port `https_port` of this machine's tailnet name, proxying to the
/// daemon's `port` (the direct door, `direct::DIRECT_PORT`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ServeRecord {
    pub dns_name: String,
    /// The HTTPS port of the tailnet name the entry serves. A record written
    /// before the direct road names none: that was the `/m/` page's entry on
    /// 443, which the next pass removes.
    #[serde(default = "legacy_https_port")]
    pub https_port: u16,
    pub port: u16,
    pub added_at: u64,
}

fn legacy_https_port() -> u16 {
    443
}

/// An older build also kept the connection method and the last tailnet name
/// here; this one reads past them, since phones connect whenever one is
/// paired and the road is chosen per connection (mission-127).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct MobileSettings {
    /// An older build's phone switch: `false` says the operator had turned
    /// phone access off, so the phones it kept end at the next start
    /// (`Mobile::start`). Only that `false` is written back, and only until
    /// the list without those phones is on disk, so no write of the settings
    /// before then can let them in again.
    #[serde(default, skip_serializing_if = "not_off")]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub relay_keys: Option<RelayKeys>,
    #[serde(default)]
    pub push_mode: PushMode,
    #[serde(default)]
    pub serve: Option<ServeRecord>,
    /// The VAPID signing key as base64url PKCS#8, made once.
    #[serde(default)]
    pub vapid_pkcs8: Option<String>,
}

fn not_off(enabled: &Option<bool>) -> bool {
    *enabled != Some(false)
}

/// Different key types, persisted only through the private settings writer.
#[derive(Clone, Deserialize, Serialize)]
pub struct RelayKeys {
    pub device_seed: String,
    pub noise_secret: String,
    pub noise_public: String,
}

impl std::fmt::Debug for RelayKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RelayKeys([redacted])")
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Notifications {
    /// The phone never answered the permission question.
    #[default]
    Unasked,
    On,
    Off,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PushSubscription {
    pub endpoint: String,
    /// The phone's P-256 public key, base64url.
    pub p256dh: String,
    /// The subscription's 16-byte authentication secret, base64url.
    pub auth: String,
}

/// An iOS app phone's notifications: the APNs device token and the key hided
/// encrypts the body with, both given inside the paired phone's encrypted
/// session. The token is Apple's address for the install, the key is the
/// phone's; neither is a credential to this daemon (`docs/RELAY_PROTOCOL.md`,
/// Push relay).
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct ApnsRegistration {
    /// Hex, as Apple issues it (`admission::token_valid`).
    pub token: String,
    /// Which of Apple's two push services carries it, as the relay names it.
    pub environment: hide_relay_protocol::admission::PushEnvironment,
    /// The phone's P-256 public key, base64url: the same shape a Web Push
    /// subscription's `p256dh` has, so one encryption path serves both.
    pub p256dh: String,
    /// The 16-byte authentication secret, base64url.
    pub auth: String,
}

/// Never printed: a `Debug` of a phone record would otherwise carry the
/// device token.
impl std::fmt::Debug for ApnsRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApnsRegistration([redacted])")
    }
}

/// An Android app phone's notifications: the FCM registration token and the
/// key hided encrypts the body with, given inside the paired phone's
/// encrypted session like `ApnsRegistration`. FCM has one host, so there is
/// no environment (`docs/RELAY_PROTOCOL.md`, Push relay).
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct FcmRegistration {
    /// Google's registration token (`admission::fcm_token_valid`).
    pub token: String,
    /// The phone's P-256 public key, base64url.
    pub p256dh: String,
    /// The 16-byte authentication secret, base64url.
    pub auth: String,
}

/// Never printed, as `ApnsRegistration` is not.
impl std::fmt::Debug for FcmRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FcmRegistration([redacted])")
    }
}

/// How a phone paired. Every phone pairs with the relay's QR now and is
/// `Relay`; the other two are phones an older build paired through the
/// Tailscale page at `/m/` (with or without the tailnet name it was paired
/// at), which can no longer connect: they are listed for the operator to
/// scan the QR again, count toward no limit, and leave by the seven-day rule
/// or a removal (mission-127).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneOrigin {
    #[default]
    Unrecorded,
    Paired(String),
    Relay,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneRecord {
    pub id: String,
    /// The name the phone was paired under, from what it said it is.
    pub name: String,
    /// The name this computer's operator chose for it, which Settings ›
    /// Devices and `hide phone list` show instead of `name`
    /// ([`PhoneRecord::shown_name`]); none until they rename it. An older
    /// build reads past it and shows `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen_name: Option<String>,
    /// SHA-256 of the credential, hex. The credential itself is never stored.
    pub credential_sha256: String,
    pub paired_at_ms: u64,
    pub last_seen_ms: u64,
    #[serde(default)]
    pub notifications: Notifications,
    #[serde(default)]
    pub push: Option<PushSubscription>,
    /// An iOS app phone's registration, which stands instead of `push`: the
    /// app cannot receive Web Push, and a phone has one way at a time.
    #[serde(default)]
    pub apns: Option<ApnsRegistration>,
    /// An Android app phone's registration, the third way, standing instead
    /// of either of the others.
    #[serde(default)]
    pub fcm: Option<FcmRegistration>,
    #[serde(default)]
    pub origin: PhoneOrigin,
    /// Its app opens a notice of a line of 내 차례 that is no agent's (a
    /// Hide Bot, mission or automation line, PRD Hide Bot 2 B37), as its
    /// last registration said. An older app opened such a notice as an
    /// agent's, so it is sent none. An older build reads past it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opens_own: bool,
    /// Its app opens 내 차례 from a notice that stands for several lines at
    /// once (`kind: list`, mission-126), as its last registration said. An
    /// older app is sent the batch's first line instead. An older build
    /// reads past it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opens_list: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reads_notice_state: bool,
}

impl PhoneRecord {
    /// What its app opens of a notice, as its last registration said.
    pub fn opens(&self) -> Opens {
        Opens {
            own: self.opens_own,
            list: self.opens_list,
            notice_state: self.reads_notice_state,
        }
    }
}

/// What a phone's app opens of a notice beyond an agent's line, as its
/// registration says (`opens`): a line no agent row carries (`own`), and a
/// batch that opens 내 차례 (`list`). A newer app says so before it is sent
/// anything new; an older one says nothing and is sent what it opens.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Opens {
    pub own: bool,
    pub list: bool,
    pub notice_state: bool,
}

impl PhoneRecord {
    /// The name the phone is shown under: the operator's choice, else its own.
    pub fn shown_name(&self) -> &str {
        self.chosen_name.as_deref().unwrap_or(&self.name)
    }

    /// Whether this phone can be sent a notice: a Web Push subscription or
    /// an app's registration.
    pub fn reachable(&self) -> bool {
        self.push.is_some() || self.apns.is_some() || self.fcm.is_some()
    }
}

/// A phone this computer let go that has not heard it yet
/// (`Phones::owes_goodbye`): no name, address or push registration, only
/// what recognises its credential when it dials again.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EndedPhone {
    pub id: String,
    /// The hash its record held. `None` stands for phones an older build let
    /// go without keeping any, whose number nobody knows.
    pub credential_sha256: Option<String>,
    pub ended_at_ms: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct PhonesFile {
    #[serde(default)]
    pub phones: Vec<PhoneRecord>,
    /// The phones let go and not told yet. Absent from a file an older build
    /// wrote, which reads past it and drops it with its next write.
    #[serde(default)]
    pub ended: Option<Vec<EndedPhone>>,
}

pub fn settings_path(state_dir: &Path) -> PathBuf {
    state_dir.join("mobile.json")
}

pub fn phones_path(state_dir: &Path) -> PathBuf {
    state_dir.join("phones.json")
}

/// What the Views took of the relay's day (`look_budget.rs`).
pub fn views_path(state_dir: &Path) -> PathBuf {
    state_dir.join("mobile-views.json")
}

/// Reads a store file; a missing file is the empty default. A file that does
/// not parse is reported and read as the default, so a damaged file cannot
/// keep the daemon from starting; the next write replaces it.
pub fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(error) => {
                hide_core::diagnostic!(serde_json::json!({
                    "component": "mobile_store",
                    "kind": "store.unreadable",
                    "path": path.display().to_string(),
                    "message": error.to_string(),
                }));
                T::default()
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => T::default(),
        Err(error) => {
            hide_core::diagnostic!(serde_json::json!({
                "component": "mobile_store",
                "kind": "store.unreadable",
                "path": path.display().to_string(),
                "message": error.to_string(),
            }));
            T::default()
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Store files a test makes unwritable on its own thread, on every
    /// system alike: a permission cannot refuse one file's atomic
    /// replacement on Unix, and an account may write past permissions.
    pub(super) static REFUSED: std::cell::RefCell<Vec<PathBuf>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Writes a store file owner-only: a temporary file in the same folder, then
/// a rename over the old one.
pub fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    #[cfg(test)]
    if REFUSED.with(|refused| refused.borrow().iter().any(|refused| refused == path)) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refused by the test",
        ));
    }
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("store path has no parent"))?;
    hide_platform::fs::private::create_dir_all(directory)?;
    hide_platform::fs::atomic::write_file(
        path,
        &serde_json::to_vec_pretty(value)?,
        hide_platform::fs::Access::Private,
    )
    .map(|_| ())
}

/// Writes a store file and reports a failure as a diagnostic; the caller
/// keeps its in-memory value, which the next successful write carries.
pub fn write_logged<T: Serialize>(path: &Path, value: &T) -> bool {
    match write(path, value) {
        Ok(()) => true,
        Err(error) => {
            hide_core::diagnostic!(serde_json::json!({
                "component": "mobile_store",
                "kind": "store.write_failed",
                "path": path.display().to_string(),
                "message": error.to_string(),
            }));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_file_is_owner_only_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = phones_path(dir.path());
        let file = PhonesFile {
            phones: vec![PhoneRecord {
                id: "p1".into(),
                name: "iPhone".into(),
                chosen_name: Some("회사 폰".into()),
                credential_sha256: "00".repeat(32),
                paired_at_ms: 1,
                last_seen_ms: 2,
                notifications: Notifications::On,
                push: None,
                apns: None,
                fcm: None,
                origin: PhoneOrigin::Relay,
                opens_own: true,
                opens_list: false,
                reads_notice_state: false,
            }],
            ended: None,
        };
        write(&path, &file).unwrap();
        assert!(hide_platform::fs::private::is_private(&path).unwrap());
        let back: PhonesFile = read(&path);
        assert_eq!(back.phones, file.phones);
    }

    #[test]
    fn phone_push_rest_preserves_its_saved_spelling_including_saved_off() {
        for saved in [
            "{}",
            r#"{"push_mode":"off"}"#,
            r#"{"push_mode":"app_closed"}"#,
        ] {
            let settings: MobileSettings = serde_json::from_str(saved).unwrap();
            assert_eq!(settings.push_mode, PushMode::AppClosed);
            assert_eq!(
                serde_json::to_value(&settings).unwrap()["push_mode"],
                "app_closed"
            );
        }
        let always: MobileSettings = serde_json::from_str(r#"{"push_mode":"always"}"#).unwrap();
        assert_eq!(always.push_mode, PushMode::Always);
    }

    #[test]
    fn a_missing_or_damaged_file_reads_as_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path(dir.path());
        let missing: MobileSettings = read(&path);
        assert!(missing.serve.is_none());
        fs::write(&path, b"{not json").unwrap();
        let damaged: MobileSettings = read(&path);
        assert!(damaged.serve.is_none());
        assert_eq!(damaged.push_mode, PushMode::AppClosed);
    }

    /// An older build's file keeps its keys and push mode, reads past the
    /// switch, method and tailnet it kept, and its `/m/` serve entry reads as
    /// one on 443, which the next pass removes.
    #[test]
    fn an_older_settings_file_keeps_its_keys_and_names_its_entry_on_443() {
        let older = r#"{"enabled":true,"method":"tailscale","last_tailnet":"mac.tailnet.ts.net",
            "push_mode":"always","serve":{"dns_name":"mac.tailnet.ts.net","port":4000,"added_at":9},
            "vapid_pkcs8":"abc"}"#;
        let settings: MobileSettings = serde_json::from_str(older).unwrap();
        assert_eq!(settings.push_mode, PushMode::Always);
        assert_eq!(settings.vapid_pkcs8.as_deref(), Some("abc"));
        let serve = settings.serve.unwrap();
        assert_eq!((serve.https_port, serve.port), (443, 4000));
    }
}
