import UserNotifications
import HidePushCore

/// Replaces the fixed text of a push with the notice it carries, when this phone holds the key of the computer that
/// sent it. It has no network and no web view: it reads the Keychain items of the shared group, decrypts and sets the
/// title, the body, the category and what a tap needs. In every other case, and when the time it was given ends, the
/// fixed text stays as Apple delivered it and the notification opens nothing.
/// An opened notice also closes that computer's delivered notices whose lines left its 내 차례 (those outside the whole set
/// of what stands it carries, `notice_state`, none for a set it could not send whole, or from a computer that sends no set
/// the tags its `clear` names), and keeps the
/// computer's 내 차례 count for the icon number, which it sets to every computer's count added (mission-126): Hide's relay
/// sends alert pushes only, so this is the first moment the phone hears of a line that left.
final class NotificationService: UNNotificationServiceExtension {
    private var handler: ((UNNotificationContent) -> Void)?
    private var delivered = false
    /// `finish` is reached from the delivered-notification query's queue and from the time running out.
    private let finishing = NSLock()
    /// What Apple delivered, which stays the notification whenever it is not opened.
    private var fixed: UNNotificationContent?

    override func didReceive(_ request: UNNotificationRequest, withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void) {
        handler = contentHandler
        let fixed = request.content
        self.fixed = fixed
        guard let content = fixed.mutableCopy() as? UNMutableNotificationContent,
              let hide = fixed.userInfo["hide"] as? String,
              let keys = try? PushKeychain(accessGroup: PushKeychain.sharedAccessGroup()).all(),
              let notice = NoticeOpener.open(hide: hide, keys: keys) else {
            finish(fixed, forgetCiphertext: true)
            return
        }
        let words = NoticeWords.current
        content.title = notice.headline(words: words)
        content.body = notice.body(words: words)
        content.categoryIdentifier = NoticeCategory.open
        content.threadIdentifier = notice.tag
        content.userInfo = NoticeInfo.of(notice)
        if let badge = Self.badge(after: notice, rooms: keys.map(\.room)) { content.badge = NSNumber(value: badge) }
        Self.close(notice, center: .current()) { [weak self] in self?.finish(content, forgetCiphertext: false) }
    }

    /// The icon number once this notice's computer says how many lines its 내 차례 has: nil (the number stays) from a
    /// computer that does not say, or when the counts cannot be kept.
    static func badge(after notice: Notice, rooms: [String], counts: NoticeCounts = NoticeCounts(accessGroup: PushKeychain.sharedAccessGroup())) -> Int? {
        guard let lines = notice.needsYouLines, (try? counts.set(room: notice.room, count: lines)) != nil else { return nil }
        // What a removed computer left goes with this write; the number does not wait on it.
        _ = try? counts.prune(keeping: rooms)
        return try? counts.total(rooms: rooms)
    }

    /// Removes the delivered notices `notice` closes, then calls `done`; with nothing it could close, at once.
    static func close(_ notice: Notice, center: UNUserNotificationCenter, done: @escaping () -> Void) {
        guard notice.standing.map(\.complete) ?? !notice.clear.isEmpty else { done(); return }
        center.getDeliveredNotifications { shown in
            let ids = NoticeCleanup.identifiers(of: shown.map(DeliveredNotice.init), arriving: notice)
            if !ids.isEmpty { center.removeDeliveredNotifications(withIdentifiers: ids) }
            done()
        }
    }

    override func serviceExtensionTimeWillExpire() {
        if let fixed { finish(fixed, forgetCiphertext: true) }
    }

    private func finish(_ content: UNNotificationContent, forgetCiphertext: Bool) {
        finishing.lock()
        let first = !delivered
        delivered = true
        finishing.unlock()
        guard first else { return }
        if forgetCiphertext, let mutable = content.mutableCopy() as? UNMutableNotificationContent {
            // The ciphertext is of no use to anything past this point, and a tap on the fixed text opens no agent.
            mutable.userInfo = [:]
            handler?(mutable)
        } else {
            handler?(content)
        }
    }
}
