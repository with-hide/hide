import Security
import UserNotifications
import XCTest
import HidePushCore
import HideShell

/// The notification extension's own class (`HideNotification/NotificationService.swift`, compiled into this bundle too),
/// run in the app on the simulator against the real Keychain group it reads: what it makes of a notice it can open, and
/// that it leaves the fixed text in every other case. `simctl push` does not run service extensions, so this is where the
/// class is exercised on a simulator; the real delivery is only provable on an iPhone.
final class NotificationServiceTests: XCTestCase {
    private let room = String(repeating: "n", count: 43)
    private let other = String(repeating: "o", count: 43)
    private var keychain: PushKeychain!

    override func setUpWithError() throws {
        keychain = PushKeychain(accessGroup: PushKeychain.sharedAccessGroup())
        // The extension reads the default service; these tests use it with rooms nothing else does.
        try keychain.remove(room: room)
        try keychain.remove(room: other)
    }

    override func tearDownWithError() throws {
        try keychain.remove(room: room)
        try keychain.remove(room: other)
        let counts = NoticeCounts(accessGroup: PushKeychain.sharedAccessGroup())
        try counts.remove(room: room)
        try counts.remove(room: other)
    }

    private func deliver(userInfo: [AnyHashable: Any]) throws -> UNNotificationContent {
        let content = UNMutableNotificationContent()
        content.body = "Hide has news"
        content.userInfo = userInfo
        let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
        let done = expectation(description: "content handler")
        var result: UNNotificationContent?
        NotificationService().didReceive(request) { result = $0; done.fulfill() }
        wait(for: [done], timeout: 5)
        return try XCTUnwrap(result)
    }

    func testAQuestionForAHeldKeyOpensTheNamedConversationWithoutAnAction() throws {
        let key = try keychain.create(room: room)
        let hide = try NoticeSealer.seal(NoticeSealer.notice(room: room), to: key)
        let out = try deliver(userInfo: ["hide": hide])
        XCTAssertEqual(out.title, "Fix the build")
        XCTAssertTrue(out.body.contains("Should I update the lockfile too?"))
        XCTAssertEqual(out.categoryIdentifier, NoticeCategory.open)
        XCTAssertEqual(out.userInfo[NoticeInfo.room] as? String, room)
        XCTAssertEqual(out.userInfo[NoticeInfo.deviceId] as? String, "dev")
        XCTAssertEqual(out.userInfo[NoticeInfo.paneId] as? String, "w1:p2")
        XCTAssertNil(out.userInfo["hide"], "the ciphertext is not kept")
    }

    func testRetiringReplyStorageKeepsTheComputerPairing() throws {
        let pairing = PairingKeychain(accessGroup: PairingKeychain.ownAccessGroup())
        let retired = PairingKeychain(service: "me.grab.hide.ios.held-reply", accessGroup: PairingKeychain.ownAccessGroup())
        let item = PairingItem(room: room, noiseKey: String(repeating: "A", count: 43), credential: "test-credential")
        defer { try? pairing.remove(room: room); try? retired.removeAll() }
        try pairing.save(item)
        try retired.save(item)
        UserDefaults.standard.set(["old-request": ["state": "sent"]], forKey: "me.grab.hide.ios.reply-ledger.v1")
        HidePushPlugin().load()
        XCTAssertTrue(try retired.list().isEmpty, "the removed feature must leave no held reply text")
        XCTAssertNil(UserDefaults.standard.object(forKey: "me.grab.hide.ios.reply-ledger.v1"))
        XCTAssertEqual(try pairing.read(room: room), item, "notification retirement must keep the computer paired")
    }

    func testTheInstalledCategoriesHaveNoReplyEvenForAnAlreadyDeliveredQuestion() async {
        let center = UNUserNotificationCenter.current()
        PushCenter.shared.install(center: center)
        let categories = await center.notificationCategories()
        XCTAssertEqual(Set(categories.map(\.identifier)), [NoticeCategory.open, "hide.reply"])
        XCTAssertTrue(categories.allSatisfy { $0.actions.isEmpty })
    }

    func testAnApprovalOffersNoActionAndTheTapOpensTheAgent() throws {
        let key = try keychain.create(room: room)
        let hide = try NoticeSealer.seal(NoticeSealer.notice(room: room, kind: "approval"), to: key)
        let out = try deliver(userInfo: ["hide": hide])
        XCTAssertEqual(out.categoryIdentifier, NoticeCategory.open)
        XCTAssertEqual(out.userInfo[NoticeInfo.paneId] as? String, "w1:p2")
    }

    func testANoticeForAnotherComputerKeepsTheFixedTextAndNamesNothing() throws {
        let key = try keychain.create(room: room)
        let hide = try NoticeSealer.seal(NoticeSealer.notice(room: other), to: key)
        let out = try deliver(userInfo: ["hide": hide])
        XCTAssertEqual(out.body, "Hide has news")
        XCTAssertEqual(out.title, "")
        XCTAssertTrue(out.userInfo.isEmpty)
        XCTAssertEqual(out.categoryIdentifier, "")
    }

    func testABodyNoKeyOpensKeepsTheFixedTextAndForgetsTheCiphertext() throws {
        let made = try keychain.create(room: other)
        try keychain.remove(room: other)
        let hide = try NoticeSealer.seal(NoticeSealer.notice(room: other), to: made)
        let out = try deliver(userInfo: ["hide": hide])
        XCTAssertEqual(out.body, "Hide has news")
        XCTAssertTrue(out.userInfo.isEmpty)
    }

    func testAPushWithNoBodyKeepsTheFixedText() throws {
        _ = try keychain.create(room: room)
        let out = try deliver(userInfo: [:])
        XCTAssertEqual(out.body, "Hide has news")
        XCTAssertTrue(out.userInfo.isEmpty)
    }

    /// The icon number is 내 차례's count of every computer whose notices this phone opens, added: a notice replaces its
    /// own computer's count, keeps another's, and from a computer that does not say leaves the number as it was.
    func testANoticeSetsTheIconNumberToEveryComputersCountAdded() throws {
        let key = try keychain.create(room: room)
        _ = try keychain.create(room: other)
        let counts = NoticeCounts(accessGroup: PushKeychain.sharedAccessGroup())
        try counts.set(room: other, count: 2, keeping: [room, other])
        var notice = NoticeSealer.notice(room: room)
        notice["needs_you_lines"] = 3
        XCTAssertEqual(try deliver(userInfo: ["hide": NoticeSealer.seal(notice, to: key)]).badge?.intValue, 5)
        notice["needs_you_lines"] = 1
        XCTAssertEqual(try deliver(userInfo: ["hide": NoticeSealer.seal(notice, to: key)]).badge?.intValue, 3, "its own count is replaced, never added to")
        notice.removeValue(forKey: "needs_you_lines")
        XCTAssertNil(try deliver(userInfo: ["hide": NoticeSealer.seal(notice, to: key)]).badge?.intValue, "an older computer leaves the number as it was")
        try keychain.remove(room: other)
        notice["needs_you_lines"] = 1
        XCTAssertEqual(try deliver(userInfo: ["hide": NoticeSealer.seal(notice, to: key)]).badge?.intValue, 1, "a removed computer adds nothing")
    }

    /// The counts the first form of the store kept (one item per computer, its room as the account) go with the next new
    /// count, so nothing of that uncapped form outlives an update.
    func testTheFirstFormOfTheCountStoreGoesWithTheNextNewCount() throws {
        let group = PushKeychain.sharedAccessGroup()
        var first: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "me.grab.hide.ios.notice-count"]
        if let group { first[kSecAttrAccessGroup as String] = group }
        var add = first
        add[kSecAttrAccount as String] = other
        add[kSecValueData as String] = Data("7".utf8)
        _ = SecItemDelete(first as CFDictionary)
        XCTAssertEqual(SecItemAdd(add as CFDictionary, nil), errSecSuccess)
        let counts = NoticeCounts(accessGroup: group)
        try counts.set(room: room, count: 2, keeping: [room])
        XCTAssertEqual(SecItemCopyMatching(first as CFDictionary, nil), errSecItemNotFound)
        XCTAssertEqual(try counts.count(room: room), 2)
    }

    /// The test store of the count tests: its own service in the shared group, cleared before and after, read whole by
    /// `stored`, and seeded the way `NoticeCounts` keeps a count (`slot-N` as the account, the room as the label).
    private struct CountStore {
        let service = "me.grab.hide.ios.notice-counts.test"
        let group = PushKeychain.sharedAccessGroup()
        var query: [String: Any] {
            var query: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service]
            if let group { query[kSecAttrAccessGroup as String] = group }
            return query
        }
        func clear() { _ = SecItemDelete(query as CFDictionary) }
        func stored() -> Int {
            var all = query
            all[kSecReturnAttributes as String] = true
            all[kSecMatchLimit as String] = kSecMatchLimitAll
            var result: CFTypeRef?
            let status = SecItemCopyMatching(all as CFDictionary, &result)
            return status == errSecItemNotFound ? 0 : (result as? [[String: Any]])?.count ?? -1
        }
        @discardableResult
        func seed(account: String, room: String, count: Int) -> OSStatus {
            var add = query
            add[kSecAttrAccount as String] = account
            add[kSecAttrLabel as String] = room
            add[kSecValueData as String] = Data(String(count).utf8)
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            return SecItemAdd(add as CFDictionary, nil)
        }
        func counts(add: @escaping (CFDictionary) -> OSStatus = { SecItemAdd($0, nil) }, delete: @escaping (CFDictionary) -> OSStatus = SecItemDelete) -> NoticeCounts {
            NoticeCounts(accessGroup: group, service: service, add: add, delete: delete)
        }
    }

    private func name(_ index: Int) -> String { String(("r\(index)" + String(repeating: "q", count: 43)).prefix(43)) }

    private func arriving(_ room: String, lines: Int) throws -> Notice {
        var notice = NoticeSealer.notice(room: room)
        notice["needs_you_lines"] = lines
        return try XCTUnwrap(Notice(json: JSONSerialization.data(withJSONObject: notice)))
    }

    /// The counts stop at `NoticeCounts.maxRecords`: a count past them that a prune cannot make room for is refused and
    /// the number stays; a store holding more items than that (none of this form's making) is walked at most
    /// `maxRecords` names a pass; and through all of it, and a late write for a removed computer, every paired
    /// computer's count is read whole (mission-126, phone-clear review F7).
    func testCountRecordsStopAtTheirCapAndNoPassWalksPastIt() throws {
        let store = CountStore()
        let counts = store.counts()
        let cap = NoticeCounts.maxRecords
        store.clear()
        defer { store.clear() }

        // Items past the cap, which only something other than this store could add: a paired count is read whole, and
        // one pass reads and removes at most `maxRecords` names, never a paired computer's.
        let paired = [name(0), name(1)]
        try counts.set(room: name(0), count: 2, keeping: paired)
        for index in 2..<(cap * 3) { XCTAssertEqual(store.seed(account: "other-\(index)", room: name(index), count: 7), errSecSuccess) }
        XCTAssertEqual(try counts.total(rooms: paired), 2)
        XCTAssertLessThanOrEqual(try counts.rooms().count, cap, "a read of names stops at the cap")
        let removed = try counts.prune(keeping: paired)
        XCTAssertGreaterThan(removed, 0)
        XCTAssertLessThanOrEqual(removed, cap, "one pass removes at most the cap")
        XCTAssertEqual(store.stored(), cap * 3 - 1 - removed)
        XCTAssertEqual(try counts.count(room: name(0)), 2)
        store.clear()

        // At the cap with every count kept, nothing can go: the new count is refused, the stored counts and the number
        // stay. (A delete that fails is the next test's.)
        let full = (0..<cap).map(name)
        for (index, one) in full.enumerated() { try counts.set(room: one, count: index == 0 ? 2 : 1, keeping: full) }
        XCTAssertEqual(store.stored(), cap)
        XCTAssertThrowsError(try counts.set(room: name(cap), count: 9, keeping: full + [name(cap)])) {
            XCTAssertEqual($0 as? PushKeychainError, .tooMany)
        }
        let refused = try arriving(name(cap), lines: 9)
        XCTAssertNil(NotificationService.badge(after: refused, rooms: full + [name(cap)], counts: counts), "a refused count leaves the number")
        XCTAssertEqual(store.stored(), cap)
        XCTAssertNil(try counts.count(room: name(cap)))
        XCTAssertEqual(try counts.total(rooms: full), 2 + cap - 1)

        // Computers 2 and up are removed while their counts stay behind (the cleanup was cut short): the next new
        // computer's count makes room among them, and late writes for removed computers never pass the cap nor reach
        // the number.
        let now = [name(0), name(1), name(cap)]
        XCTAssertEqual(NotificationService.badge(after: refused, rooms: now, counts: counts), 2 + 1 + 9)
        XCTAssertLessThanOrEqual(store.stored(), cap)
        for index in 2..<(cap * 3) where index != cap {
            try counts.set(room: name(index), count: 7, keeping: now)
            XCTAssertLessThanOrEqual(store.stored(), cap)
        }
        XCTAssertEqual(try counts.total(rooms: now), 2 + 1 + 9, "late writes for removed computers add nothing")
        XCTAssertEqual(try counts.count(room: name(cap)), 9)
    }

    /// The cap holds when deletes fail and when the app and the extension write at once (phone-follow-ups review R1, R2):
    /// a prune that fails before any delete refuses the new count and grows nothing; one cut short after a delete makes
    /// the room it made; and when the other process takes the last free slot between this write's read and its add, the
    /// Keychain refuses this add, so with every delete failing and nothing to undo the counts still end at the cap.
    /// Every paired computer's count survives each.
    func testCountRecordsHoldTheirCapThroughFailedDeletesAndASecondWriter() throws {
        let store = CountStore()
        let cap = NoticeCounts.maxRecords
        store.clear()
        defer { store.clear() }

        // 15 paired computers with counts and 17 counts removed computers left: every slot taken.
        let paired = (0..<15).map(name)
        for (index, one) in paired.enumerated() { store.seed(account: NoticeCounts.slot(index), room: one, count: index == 0 ? 2 : 1) }
        for index in 15..<cap { store.seed(account: NoticeCounts.slot(index), room: name(100 + index), count: 7) }
        XCTAssertEqual(store.stored(), cap)
        let newcomer = name(15)
        let kept = paired + [newcomer]

        // Every delete fails: the newcomer's count is refused, nothing is added, and the number stays.
        var attempts = 0
        let failing = store.counts(delete: { _ in attempts += 1; return errSecInteractionNotAllowed })
        XCTAssertThrowsError(try failing.set(room: newcomer, count: 9, keeping: kept)) { XCTAssertEqual($0 as? PushKeychainError, .tooMany) }
        XCTAssertNil(NotificationService.badge(after: try arriving(newcomer, lines: 9), rooms: kept, counts: failing), "a refused count leaves the number")
        XCTAssertEqual(store.stored(), cap, "nothing grows while deletes fail")
        XCTAssertEqual(attempts, 2, "a failed prune stops at its first failed delete")
        XCTAssertNil(try failing.count(room: newcomer))
        XCTAssertEqual(try failing.total(rooms: kept), 2 + 14)

        // A prune cut short after one delete: that delete freed a slot, the count goes in, every paired count stays.
        var allowed = 1
        let partial = store.counts(delete: { item in
            guard allowed > 0 else { return errSecInteractionNotAllowed }
            allowed -= 1
            return SecItemDelete(item)
        })
        XCTAssertEqual(NotificationService.badge(after: try arriving(newcomer, lines: 9), rooms: kept, counts: partial), 2 + 14 + 9)
        XCTAssertEqual(store.stored(), cap)

        // Deletes work again: late writes for removed computers keep to the cap and add nothing to the number.
        let counts = store.counts()
        for index in 200..<(200 + cap) {
            try counts.set(room: name(index), count: 7, keeping: kept)
            XCTAssertLessThanOrEqual(store.stored(), cap)
        }
        XCTAssertEqual(try counts.total(rooms: kept), 2 + 14 + 9)
        store.clear()

        // Two writers at 31 counts (14 paired, 17 left behind whose deletes keep failing), each adding a paired computer's
        // first count: the other process takes the last free slot between this write's read and its add, and that
        // writer is cut short there. The Keychain refuses this add into the taken slot, no prune can free one, and this
        // write is refused with nothing to undo: the counts end at the cap, the other writer's count and every paired one
        // stay. The same holds whichever of the two runs first.
        let fourteen = (0..<14).map(name)
        for (index, one) in fourteen.enumerated() { store.seed(account: NoticeCounts.slot(index), room: one, count: 1) }
        for index in 14..<(cap - 1) { store.seed(account: NoticeCounts.slot(index), room: name(100 + index), count: 7) }
        XCTAssertEqual(store.stored(), cap - 1)
        let (mine, theirs) = (name(14), name(15))
        let both = fourteen + [mine, theirs]
        var landed = false
        let racing = store.counts(
            add: { item in
                if !landed { landed = true; XCTAssertEqual(store.seed(account: NoticeCounts.slot(cap - 1), room: theirs, count: 4), errSecSuccess) }
                return SecItemAdd(item, nil)
            },
            delete: { _ in errSecInteractionNotAllowed }
        )
        XCTAssertThrowsError(try racing.set(room: mine, count: 5, keeping: both)) { XCTAssertEqual($0 as? PushKeychainError, .tooMany) }
        XCTAssertTrue(landed)
        XCTAssertEqual(store.stored(), cap, "no count past the cap, with every delete failing")
        XCTAssertNil(try counts.count(room: mine))
        XCTAssertEqual(try counts.count(room: theirs), 4)
        XCTAssertEqual(try counts.total(rooms: both), 14 + 4)
    }

    /// Several lines at once are one notice worded as the desktop words it, and a tap opens 내 차례.
    func testSeveralLinesAtOnceAreOneNoticeThatOpensNeedsYou() throws {
        let key = try keychain.create(room: room)
        var notice = NoticeSealer.notice(room: room)
        notice.merge(["kind": "list", "count": 3, "tag": "hide:list|dev|w1:p2", "device_id": "hide:list", "pane_id": "dev|w1:p2"]) { $1 }
        let out = try deliver(userInfo: ["hide": NoticeSealer.seal(notice, to: key)])
        let words = NoticeWords.current
        XCTAssertEqual(out.title, words.table["notice_batch_title"]!.replacingOccurrences(of: "{{count}}", with: "3"))
        XCTAssertTrue(out.body.hasPrefix("Fix the build"))
        XCTAssertEqual(out.userInfo[NoticeInfo.deviceId] as? String, "hide:list")
    }
}
