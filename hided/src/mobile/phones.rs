//! Paired phones and the pairing code (PRD D-04, D-19).
//!
//! One pairing code lives at a time, in memory only: five minutes, one use,
//! and a new code voids the old one. A paired phone holds a credential of its
//! own; `phones.json` keeps only its SHA-256, the phone's name, when it was
//! last seen, its push subscription and how it paired. At most four phones;
//! a phone not seen for seven days is revoked, and a revoke removes the
//! credential and the subscription in one write. The credential's hash stays
//! apart for up to seven more days, only so the phone can be told: it lets
//! nothing in (`Phones::owes_goodbye`).
//!
//! Only the phones paired with the relay's QR are current: they are let in,
//! belled and counted toward the limit. A phone an older build paired
//! through the Tailscale page at `/m/` can no longer connect; it is listed
//! as one to scan the QR again (`Phones::rescan`), counts toward no limit,
//! and leaves by the seven-day rule or a removal (mission-127).

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use subtle::ConstantTimeEq;

use super::store::{
    self, ApnsRegistration, EndedPhone, FcmRegistration, Notifications, Opens, PhoneOrigin,
    PhoneRecord, PhonesFile, PushSubscription,
};

pub const MAX_PHONES: usize = 4;
pub const CODE_TTL_MS: u64 = 5 * 60 * 1000;
pub const INACTIVE_REVOKE_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// How long the relay link stays up for a phone that was let go and has not
/// heard it. Each such link takes one of the relay's connections, so it ends
/// at the phone's first dial or here, whichever comes first.
pub const GOODBYE_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// The ended phones kept to be told, the newest: each is one that was paired
/// within the last week, four at a time.
const MAX_ENDED: usize = 16;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PairRefusal {
    /// Expired, already used, replaced by a newer code, or never issued.
    CodeExpired,
    /// Four phones are paired already at this address.
    PhoneLimit,
}

impl PairRefusal {
    pub fn reason(&self) -> &'static str {
        match self {
            Self::CodeExpired => "code_expired",
            Self::PhoneLimit => "phone_limit",
        }
    }
}

struct PairingCode {
    code: String,
    expires_at_ms: u64,
}

pub struct Phones {
    path: PathBuf,
    file: PhonesFile,
    code: Option<PairingCode>,
}

/// Whether a phone paired with the relay's QR, and so can connect.
fn current(phone: &PhoneRecord) -> bool {
    phone.origin == PhoneOrigin::Relay
}

/// Whether a phone was last seen seven days ago or earlier, which ends it.
pub fn lapsed(phone: &PhoneRecord, now_ms: u64) -> bool {
    now_ms.saturating_sub(phone.last_seen_ms) >= INACTIVE_REVOKE_MS
}

fn waits(ended: &EndedPhone, now_ms: u64) -> bool {
    now_ms.saturating_sub(ended.ended_at_ms) < GOODBYE_MS
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0_u8; N];
    getrandom::getrandom(&mut bytes).expect("getrandom");
    bytes
}

pub fn credential_hash(credential: &str) -> String {
    hex::encode(ring::digest::digest(
        &ring::digest::SHA256,
        credential.as_bytes(),
    ))
}

/// A readable name from the phone's user agent; the PWA cannot read a model.
pub fn name_from_user_agent(user_agent: &str) -> &'static str {
    if user_agent.contains("iPad") {
        "iPad"
    } else if user_agent.contains("iPhone") {
        "iPhone"
    } else if user_agent.contains("Android") {
        "Android"
    } else {
        "Phone"
    }
}

impl Phones {
    pub fn load(path: PathBuf) -> Self {
        let file: PhonesFile = store::read(&path);
        Self {
            path,
            file,
            code: None,
        }
    }

    /// The phones paired with the relay's QR, which connect and count.
    pub fn current(&self) -> impl Iterator<Item = &PhoneRecord> {
        self.file.phones.iter().filter(|phone| current(phone))
    }

    /// The phones an older build paired through the Tailscale page, which
    /// connect no more until they scan the QR again.
    pub fn rescan(&self) -> impl Iterator<Item = &PhoneRecord> {
        self.file.phones.iter().filter(|phone| !current(phone))
    }

    /// Every phone on file, current and to scan again, in pairing order.
    pub fn all(&self) -> impl Iterator<Item = &PhoneRecord> {
        self.file.phones.iter()
    }

    fn save(&self) -> bool {
        store::write_logged(&self.path, &self.file)
    }

    /// Whether no phone can connect, so neither road needs to run.
    pub fn none_current(&self) -> bool {
        self.current().next().is_none()
    }

    /// Whether a phone that can connect was seen in the last seven days, or
    /// is among `connected`, as `sweep` keeps one.
    pub fn let_in(&self, now_ms: u64, connected: &[String]) -> bool {
        self.current()
            .any(|phone| connected.contains(&phone.id) || !lapsed(phone, now_ms))
    }

    pub fn get(&self, id: &str) -> Option<&PhoneRecord> {
        self.file.phones.iter().find(|phone| phone.id == id)
    }

    /// A fresh code, voiding any earlier one.
    pub fn new_code(&mut self, now_ms: u64) -> (String, u64) {
        let code = URL_SAFE_NO_PAD.encode(random_bytes::<16>());
        let expires_at_ms = now_ms + CODE_TTL_MS;
        self.code = Some(PairingCode {
            code: code.clone(),
            expires_at_ms,
        });
        (code, expires_at_ms)
    }

    /// The live code and when it expires, if one was issued and is unused.
    pub fn code(&self) -> Option<(&str, u64)> {
        self.code
            .as_ref()
            .map(|code| (code.code.as_str(), code.expires_at_ms))
    }

    pub fn clear_code(&mut self) {
        self.code = None;
    }

    /// Pairs a phone with the live code. The code is spent only by a pairing
    /// that succeeds; the phone limit leaves it for after a revoke. Two
    /// phones racing on one code are serialized by the caller's lock, so the
    /// second finds it spent.
    pub fn pair(
        &mut self,
        offered: &str,
        user_agent: &str,
        now_ms: u64,
    ) -> Result<(PhoneRecord, String), PairRefusal> {
        let valid = self.code.as_ref().is_some_and(|code| {
            now_ms < code.expires_at_ms
                && code.code.len() == offered.len()
                && bool::from(code.code.as_bytes().ct_eq(offered.as_bytes()))
        });
        if !valid {
            return Err(PairRefusal::CodeExpired);
        }
        if self.current().count() >= MAX_PHONES {
            return Err(PairRefusal::PhoneLimit);
        }
        self.code = None;
        let credential = hex::encode(random_bytes::<32>());
        let base = name_from_user_agent(user_agent);
        let taken = |name: &str| self.current().any(|phone| phone.shown_name() == name);
        let name = if taken(base) {
            (2..)
                .map(|n| format!("{base} {n}"))
                .find(|name| !taken(name))
                .expect("an unused name")
        } else {
            base.to_owned()
        };
        let record = PhoneRecord {
            id: hex::encode(random_bytes::<8>()),
            name,
            chosen_name: None,
            credential_sha256: credential_hash(&credential),
            paired_at_ms: now_ms,
            last_seen_ms: now_ms,
            notifications: Notifications::Unasked,
            push: None,
            apns: None,
            fcm: None,
            origin: PhoneOrigin::Relay,
            opens_own: false,
            opens_list: false,
            reads_notice_state: false,
        };
        self.file.phones.push(record.clone());
        self.save();
        Ok((record, credential))
    }

    /// The current phone a credential belongs to. Every record is compared,
    /// in constant time per record, so the answer's timing does not say
    /// which; a phone to scan again is let in by none.
    pub fn authenticate(&self, credential: &str) -> Option<&PhoneRecord> {
        let offered = credential_hash(credential);
        let mut found = None;
        for phone in &self.file.phones {
            if bool::from(phone.credential_sha256.as_bytes().ct_eq(offered.as_bytes())) {
                found = Some(phone);
            }
        }
        found.filter(|phone| current(phone))
    }

    pub fn touch(&mut self, id: &str, now_ms: u64) {
        if let Some(phone) = self.file.phones.iter_mut().find(|phone| phone.id == id) {
            phone.last_seen_ms = now_ms;
            self.save();
        }
    }

    /// Revokes one phone; `None` when it was already gone, so a second
    /// revoke is a quiet no-op.
    pub fn revoke(&mut self, id: &str, now_ms: u64) -> Option<PhoneRecord> {
        let index = self.file.phones.iter().position(|phone| phone.id == id)?;
        let removed = self.file.phones.remove(index);
        self.owe_goodbye(std::slice::from_ref(&removed), now_ms);
        self.save();
        Some(removed)
    }

    /// Whether a phone that was let go may still dial without having heard
    /// it, so the relay link stays up to refuse it: a phone that finds no
    /// computer at the relay reads this one as switched off.
    pub fn owes_goodbye(&self, now_ms: u64) -> bool {
        self.file
            .ended
            .iter()
            .flatten()
            .any(|ended| waits(ended, now_ms))
    }

    /// The phones that can connect were let go: each waits to be told. One to
    /// scan the QR again dials nowhere and waits for nothing.
    fn owe_goodbye(&mut self, gone: &[PhoneRecord], now_ms: u64) {
        let ended = self.file.ended.get_or_insert_default();
        ended.extend(
            gone.iter()
                .filter(|phone| current(phone))
                .map(|phone| EndedPhone {
                    id: phone.id.clone(),
                    credential_sha256: Some(phone.credential_sha256.clone()),
                    ended_at_ms: now_ms,
                }),
        );
        let over = ended.len().saturating_sub(MAX_ENDED);
        if over > 0 {
            ended.drain(..over);
            hide_core::diagnostic!(serde_json::json!({
                "component": "mobile_phone", "kind": "phone.revoke_untold", "reason": "ended_limit",
                "count": over,
            }));
        }
    }

    /// The first start after an older build, which let phones go without
    /// keeping who: with no phone left the relay link waits once for any of
    /// them. `dialed` is whether a phone could have paired here at all. A
    /// list that cannot be read says nothing of who was let go, and is left
    /// as it is.
    pub fn owe_older_goodbyes(&mut self, dialed: bool, now_ms: u64) {
        let readable = || {
            std::fs::read(&self.path)
                .is_ok_and(|bytes| serde_json::from_slice::<PhonesFile>(&bytes).is_ok())
        };
        if self.file.ended.is_some() || !dialed || !readable() {
            return;
        }
        let unknown = self.none_current().then(|| EndedPhone {
            id: "older".to_owned(),
            credential_sha256: None,
            ended_at_ms: now_ms,
        });
        self.file.ended = Some(unknown.into_iter().collect());
        self.save();
    }

    /// The phone with this id heard that it was let go. True when it was
    /// waited for.
    pub fn heard_goodbye(&mut self, id: &str) -> bool {
        self.forget_ended(|ended| ended.id == id)
    }

    /// The same of the phone that dialed with this credential.
    pub fn credential_heard_goodbye(&mut self, credential: &str) -> bool {
        let offered = credential_hash(credential);
        self.forget_ended(|ended| {
            ended
                .credential_sha256
                .as_ref()
                .is_some_and(|hash| bool::from(hash.as_bytes().ct_eq(offered.as_bytes())))
        })
    }

    /// Drops the ended phones whose seven days to be told are over. True when
    /// any was, since the relay link may have run for it alone. One ended
    /// later than now was written by a clock since put back: its seven days
    /// start now, or the link would wait until that clock's time came.
    pub fn drop_late_goodbyes(&mut self, now_ms: u64) -> bool {
        let mut ahead = false;
        for ended in self.file.ended.iter_mut().flatten() {
            if ended.ended_at_ms > now_ms {
                ended.ended_at_ms = now_ms;
                ahead = true;
            }
        }
        if ahead {
            self.save();
        }
        self.forget_ended(|ended| !waits(ended, now_ms))
    }

    fn forget_ended(&mut self, gone: impl Fn(&EndedPhone) -> bool) -> bool {
        let Some(ended) = &mut self.file.ended else {
            return false;
        };
        let before = ended.len();
        ended.retain(|ended| !gone(ended));
        let changed = ended.len() < before;
        if changed {
            self.save();
        }
        changed
    }

    /// Revokes every phone and saves the list once: the phones it ended,
    /// gone from memory either way, and whether the list without them is on
    /// disk (a failed write is logged as `store.write_failed`). Their
    /// operator had switched phones off, so no link waits to tell them.
    pub fn revoke_all(&mut self) -> (Vec<PhoneRecord>, bool) {
        let ended = std::mem::take(&mut self.file.phones);
        self.file.ended = Some(Vec::new());
        (ended, self.save())
    }

    /// Gives a phone the name this computer's operator chose, or with `None`
    /// takes it back to the name it was paired under. The name is on disk
    /// before it is held here, so a list never shows one a restart would
    /// lose. `Ok(false)` when no phone has that id.
    pub fn rename(&mut self, id: &str, chosen: Option<&str>) -> std::io::Result<bool> {
        let Some(index) = self.file.phones.iter().position(|phone| phone.id == id) else {
            return Ok(false);
        };
        if self.file.phones[index].chosen_name.as_deref() == chosen {
            return Ok(true);
        }
        let mut next = self.file.clone();
        next.phones[index].chosen_name = chosen.map(str::to_owned);
        store::write(&self.path, &next)?;
        self.file = next;
        Ok(true)
    }

    /// Revokes every phone not seen for seven days, except the ones in
    /// `connected` (a phone on a live connection is being seen now).
    pub fn sweep(&mut self, now_ms: u64, connected: &[String]) -> Vec<PhoneRecord> {
        let (stale, kept): (Vec<_>, Vec<_>) = self
            .file
            .phones
            .drain(..)
            .partition(|phone| !connected.contains(&phone.id) && lapsed(phone, now_ms));
        self.file.phones = kept;
        if !stale.is_empty() {
            self.owe_goodbye(&stale, now_ms);
            self.save();
        }
        stale
    }

    /// Stores the way a phone is reached, which replaces the other two: a
    /// phone has one way to be reached at a time, and storing one turns its
    /// notifications on. What its app opens stays as it was.
    pub fn set_way(&mut self, id: &str, way: Way) -> bool {
        let Some(opens) = self
            .file
            .phones
            .iter()
            .find(|phone| phone.id == id)
            .map(PhoneRecord::opens)
        else {
            return false;
        };
        self.set_registration(id, way, opens)
    }

    /// A registration as the phone gave it: the way it is reached and
    /// whether its app opens a notice of a line that is no agent's, stored
    /// together, so no notice is sent by one and judged by the other.
    pub fn set_registration(&mut self, id: &str, way: Way, opens: Opens) -> bool {
        let Some(phone) = self.file.phones.iter_mut().find(|phone| phone.id == id) else {
            return false;
        };
        let (push, apns, fcm) = match way {
            Way::Web(push) => (Some(push), None, None),
            Way::Apns(apns) => (None, Some(apns), None),
            Way::Fcm(fcm) => (None, None, Some(fcm)),
        };
        if phone.push == push
            && phone.apns == apns
            && phone.fcm == fcm
            && phone.notifications == Notifications::On
            && phone.opens() == opens
        {
            return false;
        }
        phone.push = push;
        phone.apns = apns;
        phone.fcm = fcm;
        phone.notifications = Notifications::On;
        phone.opens_own = opens.own;
        phone.opens_list = opens.list;
        phone.reads_notice_state = opens.notice_state;
        self.save();
        true
    }

    pub fn set_notifications(&mut self, id: &str, notifications: Notifications) -> bool {
        let Some(phone) = self.file.phones.iter_mut().find(|phone| phone.id == id) else {
            return false;
        };
        let off = notifications == Notifications::Off;
        let reachable = phone.reachable();
        if phone.notifications == notifications && !(off && reachable) {
            return false;
        }
        phone.notifications = notifications;
        if off {
            phone.push = None;
            phone.apns = None;
            phone.fcm = None;
        }
        self.save();
        true
    }

    /// Drops a subscription the push service called gone; the phone
    /// registers a new one on its next connection.
    pub fn drop_subscription(&mut self, id: &str, endpoint: &str) -> bool {
        let Some(phone) = self.file.phones.iter_mut().find(|phone| {
            phone.id == id
                && phone
                    .push
                    .as_ref()
                    .is_some_and(|push| push.endpoint == endpoint)
        }) else {
            return false;
        };
        phone.push = None;
        self.save();
        true
    }

    /// Drops an app registration the push service called gone (Apple's or
    /// Google's), only while `token` is the one stored; the app registers a
    /// new one on its next connection.
    pub fn drop_app(&mut self, id: &str, token: &str) -> bool {
        let Some(phone) = self.file.phones.iter_mut().find(|phone| phone.id == id) else {
            return false;
        };
        if phone.apns.as_ref().is_some_and(|apns| apns.token == token) {
            phone.apns = None;
        } else if phone.fcm.as_ref().is_some_and(|fcm| fcm.token == token) {
            phone.fcm = None;
        } else {
            return false;
        }
        self.save();
        true
    }
}

/// The one way a phone is reached (`Phones::set_way`).
pub enum Way {
    Web(PushSubscription),
    Apns(ApnsRegistration),
    Fcm(FcmRegistration),
}

#[cfg(test)]
mod tests {
    use super::*;

    const UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)";

    fn phones() -> (tempfile::TempDir, Phones) {
        let dir = tempfile::tempdir().unwrap();
        let phones = Phones::load(store::phones_path(dir.path()));
        (dir, phones)
    }

    fn ids(phones: &Phones) -> Vec<String> {
        phones.current().map(|phone| phone.id.clone()).collect()
    }

    fn pair_one(phones: &mut Phones, now: u64) -> (PhoneRecord, String) {
        let (code, _) = phones.new_code(now);
        phones.pair(&code, UA, now).unwrap()
    }

    /// Someone to see what opens with no window: a paired phone seen within
    /// seven days or connected now; one the sweep has yet to end, one to scan
    /// again and one revoked are nobody.
    #[test]
    fn a_phone_is_let_in_until_seven_days_unseen_or_revoked() {
        let (_dir, mut phones) = phones();
        assert!(!phones.let_in(1000, &[]));
        let (phone, _) = pair_one(&mut phones, 1000);
        assert!(phones.let_in(1000 + INACTIVE_REVOKE_MS - 1, &[]));
        assert!(!phones.let_in(1000 + INACTIVE_REVOKE_MS, &[]));
        assert!(phones.let_in(1000 + INACTIVE_REVOKE_MS, std::slice::from_ref(&phone.id)));
        let tailnet = PhoneOrigin::Paired("mac.tailnet.ts.net".into());
        let paired = std::mem::replace(&mut phones.file.phones[0].origin, tailnet);
        assert!(!phones.let_in(1000, &[]));
        phones.file.phones[0].origin = paired;
        phones.revoke(&phone.id, 0);
        assert!(!phones.let_in(1000, &[]));
    }

    /// A phone is reached one way at a time: a Web Push subscription, an iOS
    /// app registration and an Android app registration replace each other in
    /// every order, a token the push service called gone is dropped only while
    /// it is the one stored, and turning notifications off clears whichever is
    /// stored, on disk too.
    #[test]
    fn a_web_push_subscription_and_both_app_registrations_replace_each_other() {
        let (dir, mut phones) = phones();
        let (phone, _) = pair_one(&mut phones, 1);
        let web = || {
            Way::Web(PushSubscription {
                endpoint: "https://web.push.apple.com/abc".into(),
                p256dh: "key".into(),
                auth: "auth".into(),
            })
        };
        let apns = |token: &str| {
            Way::Apns(ApnsRegistration {
                token: token.into(),
                environment: hide_relay_protocol::admission::PushEnvironment::Production,
                p256dh: "key".into(),
                auth: "auth".into(),
            })
        };
        let fcm = |token: &str| {
            Way::Fcm(FcmRegistration {
                token: token.into(),
                p256dh: "key".into(),
                auth: "auth".into(),
            })
        };
        // Which of the three the record on disk holds.
        let stored = |dir: &tempfile::TempDir| -> (bool, bool, bool, Notifications) {
            let record =
                store::read::<PhonesFile>(&store::phones_path(dir.path())).phones[0].clone();
            (
                record.push.is_some(),
                record.apns.is_some(),
                record.fcm.is_some(),
                record.notifications,
            )
        };
        let on = Notifications::On;
        assert!(phones.set_way(&phone.id, web()));
        assert!(phones.set_way(&phone.id, fcm("ff")));
        assert_eq!(stored(&dir), (false, false, true, on));
        assert!(phones.set_way(&phone.id, apns("aa")));
        assert_eq!(stored(&dir), (false, true, false, on));
        assert!(phones.set_way(&phone.id, fcm("ff")));
        assert_eq!(stored(&dir), (false, false, true, on));
        assert!(phones.set_way(&phone.id, web()));
        assert_eq!(stored(&dir), (true, false, false, on));
        assert!(phones.set_way(&phone.id, apns("aa")));
        assert!(
            !phones.set_way(&phone.id, apns("aa")),
            "the same way again changes nothing"
        );
        // A gone answer for a token since replaced leaves the new one.
        assert!(phones.set_way(&phone.id, apns("bb")));
        assert!(!phones.drop_app(&phone.id, "aa"));
        assert!(phones.drop_app(&phone.id, "bb"));
        assert_eq!(stored(&dir), (false, false, false, on));
        assert!(phones.set_way(&phone.id, fcm("f1")));
        assert!(phones.set_way(&phone.id, fcm("f2")));
        assert!(!phones.drop_app(&phone.id, "f1"));
        assert!(phones.drop_app(&phone.id, "f2"));
        assert_eq!(stored(&dir), (false, false, false, on));
        for way in [web(), apns("cc"), fcm("fc")] {
            phones.set_way(&phone.id, way);
            phones.set_notifications(&phone.id, Notifications::Off);
            assert_eq!(stored(&dir), (false, false, false, Notifications::Off));
        }
    }

    /// A phone an older build paired through the Tailscale page, with or
    /// without the tailnet name it paired at, is listed to scan again: no
    /// credential of it lets it in, it fills none of the four, and the
    /// seven-day rule or a removal ends it like any phone (mission-127).
    #[test]
    fn a_phone_paired_the_old_tailscale_way_is_listed_to_scan_again_and_counts_for_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = store::phones_path(dir.path());
        let old = |id: &str, credential: &str, origin: serde_json::Value| {
            let mut record = serde_json::json!({
                "id": id, "name": "iPhone", "credential_sha256": credential_hash(credential),
                "paired_at_ms": 1, "last_seen_ms": 1,
            });
            if !origin.is_null() {
                record["origin"] = origin;
            }
            record
        };
        std::fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({"phones": [
                old("p1", &"a".repeat(64), serde_json::Value::Null),
                old("p2", &"b".repeat(64), serde_json::json!({"paired": "mac.tailnet.ts.net"})),
            ]}))
            .unwrap(),
        )
        .unwrap();
        let mut phones = Phones::load(path);
        let rescan: Vec<_> = phones.rescan().map(|phone| phone.id.clone()).collect();
        assert_eq!(rescan, ["p1", "p2"]);
        assert!(phones.none_current());
        assert!(phones.authenticate(&"a".repeat(64)).is_none());
        assert!(phones.authenticate(&"b".repeat(64)).is_none());
        for _ in 0..MAX_PHONES {
            pair_one(&mut phones, 2);
        }
        assert_eq!(ids(&phones).len(), MAX_PHONES);
        assert_eq!(phones.rescan().count(), 2);
        assert!(phones.revoke("p2", 2).is_some());
        let swept = phones.sweep(INACTIVE_REVOKE_MS + 1, &[]);
        assert_eq!(
            swept
                .iter()
                .map(|phone| phone.id.as_str())
                .collect::<Vec<_>>(),
            ["p1"]
        );
        assert_eq!(phones.rescan().count(), 0);
        assert_eq!(ids(&phones).len(), MAX_PHONES);
    }

    #[test]
    fn a_code_pairs_once_and_a_new_code_voids_the_old() {
        let (_dir, mut phones) = phones();
        let (old, _) = phones.new_code(1_000);
        let (code, expires) = phones.new_code(2_000);
        assert_eq!(expires, 2_000 + CODE_TTL_MS);
        assert_eq!(
            phones.pair(&old, UA, 3_000).unwrap_err(),
            PairRefusal::CodeExpired
        );
        let (record, credential) = phones.pair(&code, UA, 3_000).unwrap();
        assert_eq!(record.name, "iPhone");
        // The second phone on the same code finds it spent.
        assert_eq!(
            phones.pair(&code, UA, 3_001).unwrap_err(),
            PairRefusal::CodeExpired
        );
        assert_eq!(
            phones
                .authenticate(&credential)
                .map(|phone| phone.id.clone()),
            Some(record.id.clone())
        );
        assert!(phones.authenticate("0".repeat(64).as_str()).is_none());
        // Only the hash is on disk.
        let text = std::fs::read_to_string(&phones.path).unwrap();
        assert!(!text.contains(&credential));
        assert!(!text.contains(&code));
    }

    #[test]
    fn a_code_expires_after_five_minutes() {
        let (_dir, mut phones) = phones();
        let (code, expires) = phones.new_code(0);
        assert_eq!(
            phones.pair(&code, UA, expires).unwrap_err(),
            PairRefusal::CodeExpired
        );
        let (code, _) = phones.new_code(0);
        assert!(phones.pair(&code, UA, CODE_TTL_MS - 1).is_ok());
    }

    #[test]
    fn a_fifth_phone_is_refused_and_keeps_the_code() {
        let (_dir, mut phones) = phones();
        for _ in 0..MAX_PHONES {
            let (code, _) = phones.new_code(0);
            phones.pair(&code, UA, 1).unwrap();
        }
        let names: Vec<_> = phones.current().map(|phone| phone.name.clone()).collect();
        assert_eq!(names, ["iPhone", "iPhone 2", "iPhone 3", "iPhone 4"]);
        let (code, _) = phones.new_code(0);
        assert_eq!(
            phones.pair(&code, UA, 1).unwrap_err(),
            PairRefusal::PhoneLimit
        );
        let first = ids(&phones)[0].clone();
        phones.revoke(&first, 0);
        assert!(
            phones.pair(&code, UA, 2).is_ok(),
            "the code survives the refusal"
        );
    }

    #[test]
    fn a_chosen_name_is_kept_beside_the_phones_own_and_saved_first() {
        let (_dir, mut phones) = phones();
        let (code, _) = phones.new_code(0);
        let (record, _) = phones.pair(&code, UA, 1).unwrap();
        assert!(phones.rename(&record.id, Some("회사 폰")).unwrap());
        assert!(!phones.rename("nobody", Some("x")).unwrap());
        let reopened = Phones::load(phones.path.clone());
        let kept = reopened.get(&record.id).unwrap();
        assert_eq!(
            (kept.name.as_str(), kept.shown_name()),
            ("iPhone", "회사 폰")
        );
        // A new phone of the same kind is named apart from the shown names.
        let (code, _) = phones.new_code(0);
        let (second, _) = phones.pair(&code, UA, 2).unwrap();
        assert_eq!(second.name, "iPhone");
        // Taken back, it shows the name it was paired under.
        assert!(phones.rename(&record.id, None).unwrap());
        assert_eq!(phones.get(&record.id).unwrap().shown_name(), "iPhone");
    }

    #[test]
    fn a_rename_that_cannot_be_saved_changes_nothing() {
        let (dir, mut phones) = phones();
        let (code, _) = phones.new_code(0);
        let (record, _) = phones.pair(&code, UA, 1).unwrap();
        // A folder where the file goes makes the write fail.
        phones.path = dir.path().join("blocked");
        std::fs::create_dir_all(phones.path.join("phones.json")).unwrap();
        phones.path = phones.path.join("phones.json");
        assert!(phones.rename(&record.id, Some("회사 폰")).is_err());
        assert_eq!(phones.get(&record.id).unwrap().shown_name(), "iPhone");
    }

    #[test]
    fn revoke_is_idempotent_and_takes_the_subscription_with_it() {
        let (dir, mut phones) = phones();
        let (code, _) = phones.new_code(0);
        let (record, credential) = phones.pair(&code, UA, 1).unwrap();
        phones.set_way(
            &record.id,
            Way::Web(PushSubscription {
                endpoint: "https://web.push.apple.com/x".into(),
                p256dh: "k".into(),
                auth: "a".into(),
            }),
        );
        assert!(phones.revoke(&record.id, 0).is_some());
        assert!(phones.revoke(&record.id, 0).is_none());
        assert!(phones.authenticate(&credential).is_none());
        let reread = Phones::load(store::phones_path(dir.path()));
        assert!(reread.all().next().is_none());
        let text = std::fs::read_to_string(store::phones_path(dir.path())).unwrap();
        assert!(!text.contains("web.push.apple.com"));
    }

    #[test]
    fn seven_days_unseen_revokes_unless_connected() {
        let (_dir, mut phones) = phones();
        let (code, _) = phones.new_code(0);
        let (old, _) = phones.pair(&code, UA, 0).unwrap();
        let (code, _) = phones.new_code(0);
        let (live, _) = phones.pair(&code, UA, 0).unwrap();
        let (code, _) = phones.new_code(0);
        let (recent, _) = phones.pair(&code, UA, 0).unwrap();
        phones.touch(&recent.id, INACTIVE_REVOKE_MS - 10);
        let revoked = phones.sweep(INACTIVE_REVOKE_MS, std::slice::from_ref(&live.id));
        assert_eq!(
            revoked.iter().map(|phone| &phone.id).collect::<Vec<_>>(),
            [&old.id]
        );
        let left = ids(&phones);
        assert_eq!(left, [live.id, recent.id]);
    }

    /// A revoked phone is waited for until it dials and is refused, or for
    /// seven days, and its credential opens nothing meanwhile. The wait
    /// survives a restart, which is when the phone most likely missed it.
    #[test]
    fn a_phone_let_go_is_waited_for_until_it_hears_or_a_week_passes() {
        let (dir, mut phones) = phones();
        assert!(!phones.owes_goodbye(0));
        let (code, _) = phones.new_code(0);
        let (gone, credential) = phones.pair(&code, UA, 0).unwrap();
        let (code, _) = phones.new_code(0);
        let (_, late) = phones.pair(&code, UA, 0).unwrap();
        assert!(!phones.owes_goodbye(0));
        phones.revoke(&gone.id, 5);
        assert_eq!(phones.sweep(INACTIVE_REVOKE_MS, &[]).len(), 1);
        let mut phones = Phones::load(store::phones_path(dir.path()));
        assert!(phones.none_current() && phones.owes_goodbye(INACTIVE_REVOKE_MS));
        for credential in [&credential, &late] {
            assert!(phones.authenticate(credential).is_none());
        }
        assert!(!phones.credential_heard_goodbye("no phone of this computer"));
        assert!(phones.credential_heard_goodbye(&credential));
        assert!(!phones.credential_heard_goodbye(&credential));
        // The other one is still waited for, until its own week is over.
        let over = INACTIVE_REVOKE_MS + GOODBYE_MS;
        assert!(phones.owes_goodbye(over - 1));
        assert!(!phones.owes_goodbye(over));
        assert!(!phones.drop_late_goodbyes(over - 1));
        assert!(phones.drop_late_goodbyes(over));
        let file = std::fs::read_to_string(store::phones_path(dir.path())).unwrap();
        assert!(!file.contains(&credential_hash(&late)));
    }

    /// The newest sixteen are waited for; the one let go longest ago is
    /// forgotten first. A wait written by a clock since put back ends a week
    /// from now, not from that clock's time.
    #[test]
    fn who_is_waited_for_is_bounded_in_number_and_in_time() {
        let (_dir, mut phones) = phones();
        let ahead = 1000 * GOODBYE_MS;
        let mut credentials = Vec::new();
        for _ in 0..=MAX_ENDED {
            let (code, _) = phones.new_code(0);
            let (phone, credential) = phones.pair(&code, UA, 0).unwrap();
            phones.revoke(&phone.id, ahead);
            credentials.push(credential);
        }
        assert!(!phones.credential_heard_goodbye(&credentials[0]));
        assert!(phones.credential_heard_goodbye(&credentials[1]));
        assert!(!phones.drop_late_goodbyes(5));
        assert!(phones.owes_goodbye(5 + GOODBYE_MS - 1));
        assert!(phones.drop_late_goodbyes(5 + GOODBYE_MS));
        assert!(!phones.credential_heard_goodbye(&credentials[2]));
    }

    /// An older build kept no record of the phones it let go: a computer that
    /// had some and has none now waits one week for whoever they were, once.
    #[test]
    fn an_older_computer_with_no_phone_left_waits_once_for_the_ones_it_let_go() {
        let dir = tempfile::tempdir().unwrap();
        let path = store::phones_path(dir.path());
        let mut never = Phones::load(path.clone());
        never.owe_older_goodbyes(true, 0);
        assert!(!never.owes_goodbye(0), "no phone ever paired here");
        std::fs::write(&path, "damaged").unwrap();
        let mut unread = Phones::load(path.clone());
        unread.owe_older_goodbyes(true, 0);
        assert!(!unread.owes_goodbye(0));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "damaged");
        std::fs::write(&path, r#"{"phones":[]}"#).unwrap();
        let mut phones = Phones::load(path.clone());
        phones.owe_older_goodbyes(false, 0);
        assert!(!phones.owes_goodbye(0), "no relay identity a phone knows");
        phones.owe_older_goodbyes(true, 10);
        assert!(phones.owes_goodbye(10));
        assert!(!phones.credential_heard_goodbye("anyone"));
        let mut again = Phones::load(path);
        again.owe_older_goodbyes(true, 10 + GOODBYE_MS);
        assert!(!again.owes_goodbye(10 + GOODBYE_MS));
    }
}
