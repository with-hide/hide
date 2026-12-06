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

    /// The count records stop at `NoticeCounts.maxRecords`: a write past it that a prune cannot make room for is refused
    /// and the number stays; a store a cut-short cleanup left too full is walked at most `maxRecords` names a pass; and
    /// through all of it, and a late write for a removed computer, every paired computer's count is read whole
    /// (mission-126, phone-clear review F7).
    func testCountRecordsStopAtTheirCapAndNoPassWalksPastIt() throws {
        let service = "me.grab.hide.ios.notice-count.test"
        let group = PushKeychain.sharedAccessGroup()
        let counts = NoticeCounts(accessGroup: group, service: service)
        let cap = NoticeCounts.maxRecords
        let name = { (index: Int) in String(("r\(index)" + String(repeating: "q", count: 43)).prefix(43)) }
        var query: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service]
        if let group { query[kSecAttrAccessGroup as String] = group }
        let clear = { _ = SecItemDelete(query as CFDictionary) }
        let stored = { () -> Int in
            var all = query
            all[kSecReturnAttributes as String] = true
            all[kSecMatchLimit as String] = kSecMatchLimitAll
            var result: CFTypeRef?
            let status = SecItemCopyMatching(all as CFDictionary, &result)
            return status == errSecItemNotFound ? 0 : (result as? [[String: Any]])?.count ?? -1
        }
        clear()
        defer { clear() }

        // A store past the cap, as only an older build could leave it: a paired count is read whole, and one pass reads
        // and removes at most `maxRecords` names, never a paired computer's.
        let paired = [name(0), name(1)]
        try counts.set(room: name(0), count: 2, keeping: paired)
        for index in 2..<(cap * 3) {
            var add = query
            add[kSecAttrAccount as String] = name(index)
            add[kSecValueData as String] = Data("7".utf8)
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            XCTAssertEqual(SecItemAdd(add as CFDictionary, nil), errSecSuccess)
        }
        XCTAssertEqual(try counts.total(rooms: paired), 2)
        XCTAssertLessThanOrEqual(try counts.rooms().count, cap, "a read of names stops at the cap")
        let removed = try counts.prune(keeping: paired)
        XCTAssertGreaterThan(removed, 0)
        XCTAssertLessThanOrEqual(removed, cap, "one pass removes at most the cap")
        XCTAssertEqual(stored(), cap * 3 - 1 - removed)
        XCTAssertEqual(try counts.count(room: name(0)), 2)
        clear()

        // At the cap with every record kept, nothing can go: the new record is refused, the stored counts and the number
        // stay. (A delete that fails is the next test's.)
        let full = (0..<cap).map(name)
        for (index, one) in full.enumerated() { try counts.set(room: one, count: index == 0 ? 2 : 1, keeping: full) }
        XCTAssertEqual(stored(), cap)
        XCTAssertThrowsError(try counts.set(room: name(cap), count: 9, keeping: full + [name(cap)])) {
            XCTAssertEqual($0 as? PushKeychainError, .tooMany)
        }
        var notice = NoticeSealer.notice(room: name(cap))
        notice["needs_you_lines"] = 9
        let refused = try XCTUnwrap(Notice(json: JSONSerialization.data(withJSONObject: notice)))
        XCTAssertNil(NotificationService.badge(after: refused, rooms: full + [name(cap)], counts: counts), "a refused count leaves the number")
        XCTAssertEqual(stored(), cap)
        XCTAssertNil(try counts.count(room: name(cap)))
        XCTAssertEqual(try counts.total(rooms: full), 2 + cap - 1)

        // Computers 2 and up are removed while their counts stay behind (the cleanup was cut short): the next new
        // computer's count makes room among them, and late writes for removed computers never pass the cap nor reach
        // the number.
        let now = [name(0), name(1), name(cap)]
        XCTAssertEqual(NotificationService.badge(after: refused, rooms: now, counts: counts), 2 + 1 + 9)
        XCTAssertLessThanOrEqual(stored(), cap)
        for index in 2..<(cap * 3) where index != cap {
            try counts.set(room: name(index), count: 7, keeping: now)
            XCTAssertLessThanOrEqual(stored(), cap)
        }
        XCTAssertEqual(try counts.total(rooms: now), 2 + 1 + 9, "late writes for removed computers add nothing")
        XCTAssertEqual(try counts.count(room: name(cap)), 9)
    }

    /// The bound holds when deletes fail and when the app and the extension write at once (phone-follow-ups review R1,
    /// R2): a prune that fails before any delete refuses the new count and grows nothing; one cut short after a delete
    /// makes the room it made; and two writers adding at the same moment land one past the cap, both counts read right,
    /// and the next new record past it is refused while deletes fail and pruned for once they work. Every paired
    /// computer's count survives each.
    func testCountRecordsHoldTheirCapThroughFailedDeletesAndASecondWriter() throws {
        let cap = NoticeCounts.maxRecords
        let group = PushKeychain.sharedAccessGroup()
        let service = "me.grab.hide.ios.notice-count.test"
        let name = { (index: Int) in String(("r\(index)" + String(repeating: "q", count: 43)).prefix(43)) }
        var query: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service]
        if let group { query[kSecAttrAccessGroup as String] = group }
        let clear = { _ = SecItemDelete(query as CFDictionary) }
        let stored = { () -> Int in
            var all = query
            all[kSecReturnAttributes as String] = true
            all[kSecMatchLimit as String] = kSecMatchLimitAll
            var result: CFTypeRef?
            let status = SecItemCopyMatching(all as CFDictionary, &result)
            return status == errSecItemNotFound ? 0 : (result as? [[String: Any]])?.count ?? -1
        }
        let seed = { (room: String, count: Int) in
            var add = query
            add[kSecAttrAccount as String] = room
            add[kSecValueData as String] = Data(String(count).utf8)
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            XCTAssertEqual(SecItemAdd(add as CFDictionary, nil), errSecSuccess)
        }
        let arriving = { (room: String, lines: Int) throws -> Notice in
            var notice = NoticeSealer.notice(room: room)
            notice["needs_you_lines"] = lines
            return try XCTUnwrap(Notice(json: JSONSerialization.data(withJSONObject: notice)))
        }
        clear()
        defer { clear() }

        // 15 paired computers with counts and 17 records removed computers left: at the cap.
        let paired = (0..<15).map(name)
        for (index, one) in paired.enumerated() { seed(one, index == 0 ? 2 : 1) }
        for index in 100..<117 { seed(name(index), 7) }
        XCTAssertEqual(stored(), cap)
        let newcomer = name(15)
        let kept = paired + [newcomer]

        // Every delete fails: the newcomer's count is refused before anything is added, and the number stays.
        var attempts = 0
        let failing = NoticeCounts(accessGroup: group, service: service, delete: { _ in attempts += 1; return errSecInteractionNotAllowed })
        XCTAssertThrowsError(try failing.set(room: newcomer, count: 9, keeping: kept)) { XCTAssertEqual($0 as? PushKeychainError, .tooMany) }
        XCTAssertNil(NotificationService.badge(after: try arriving(newcomer, 9), rooms: kept, counts: failing), "a refused count leaves the number")
        XCTAssertEqual(stored(), cap, "nothing grows while deletes fail")
        XCTAssertEqual(attempts, 2, "a failed prune stops at its first failed delete")
        XCTAssertNil(try failing.count(room: newcomer))
        XCTAssertEqual(try failing.total(rooms: kept), 2 + 14)

        // A prune cut short after one delete: that delete made the room, the count goes in, every paired count stays.
        var allowed = 1
        let partial = NoticeCounts(accessGroup: group, service: service, delete: { item in
            guard allowed > 0 else { return errSecInteractionNotAllowed }
            allowed -= 1
            return SecItemDelete(item)
        })
        XCTAssertEqual(NotificationService.badge(after: try arriving(newcomer, 9), rooms: kept, counts: partial), 2 + 14 + 9)
        XCTAssertEqual(stored(), cap)

        // Deletes work again: late writes for removed computers keep to the cap and add nothing to the number.
        let counts = NoticeCounts(accessGroup: group, service: service)
        for index in 200..<(200 + cap) {
            try counts.set(room: name(index), count: 7, keeping: kept)
            XCTAssertLessThanOrEqual(stored(), cap)
        }
        XCTAssertEqual(try counts.total(rooms: kept), 2 + 14 + 9)
        clear()

        // Two writers at 31 records (14 paired counts, 17 left behind), each adding a paired computer's first count: the
        // other writer's record lands between this write's check and its add, so both land and the store holds 33, one
        // per writer past the cap, with both counts read right.
        let fourteen = (0..<14).map(name)
        for one in fourteen { seed(one, 1) }
        for index in 100..<117 { seed(name(index), 7) }
        XCTAssertEqual(stored(), cap - 1)
        let (mine, theirs) = (name(14), name(15))
        let both = fourteen + [mine, theirs]
        let racing = NoticeCounts(accessGroup: group, service: service, add: { item in seed(theirs, 4); return SecItemAdd(item, nil) })
        try racing.set(room: mine, count: 5, keeping: both)
        XCTAssertEqual(stored(), cap + 1, "two writers at once land one past the cap")
        XCTAssertEqual(try counts.count(room: mine), 5)
        XCTAssertEqual(try counts.count(room: theirs), 4)
        XCTAssertEqual(try counts.total(rooms: both), 14 + 5 + 4)

        // The next new record past it: refused while deletes fail, with nothing added and the number unchanged; pruned
        // for once they work.
        let next = name(16)
        let all = both + [next]
        let stuck = NoticeCounts(accessGroup: group, service: service, delete: { _ in errSecInteractionNotAllowed })
        XCTAssertThrowsError(try stuck.set(room: next, count: 3, keeping: all)) { XCTAssertEqual($0 as? PushKeychainError, .tooMany) }
        XCTAssertNil(NotificationService.badge(after: try arriving(next, 3), rooms: all, counts: stuck), "a refused count leaves the number")
        XCTAssertEqual(stored(), cap + 1, "a failed delete never adds a record")
        XCTAssertEqual(NotificationService.badge(after: try arriving(next, 3), rooms: all, counts: counts), 14 + 5 + 4 + 3)
        XCTAssertLessThanOrEqual(stored(), cap)
        XCTAssertEqual(try counts.total(rooms: all), 14 + 5 + 4 + 3)
    }

    /// The app and the extension making the same computer's first write at once: the other writer's record, with its
    /// earlier count, lands between this write's update and its add, so the add answers that the record exists; this
    /// later count is written into it instead of being lost until the computer's next notice.
    func testASimultaneousFirstWriteOfOneComputerKeepsTheLaterCount() throws {
        let group = PushKeychain.sharedAccessGroup()
        let service = "me.grab.hide.ios.notice-count.test"
        var query: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service]
        if let group { query[kSecAttrAccessGroup as String] = group }
        let clear = { _ = SecItemDelete(query as CFDictionary) }
        clear()
        defer { clear() }
        let counts = NoticeCounts(accessGroup: group, service: service)
        var landed = 0
        let racing = NoticeCounts(accessGroup: group, service: service, add: { item in
            landed += 1
            do { try counts.set(room: self.room, count: 2, keeping: [self.room]) } catch { XCTFail("the other writer's add: \(error)") }
            return SecItemAdd(item, nil)
        })
        try racing.set(room: room, count: 5, keeping: [room])
        XCTAssertEqual(landed, 1, "the add ran once, after the other writer's record landed")
        XCTAssertEqual(try counts.count(room: room), 5)
        XCTAssertEqual(try counts.rooms(), [room], "one record for the computer")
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
