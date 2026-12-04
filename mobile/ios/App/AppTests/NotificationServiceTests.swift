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
        try counts.set(room: other, count: 2)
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

    /// A count outlives its computer only until the next count is written, and however many such records there are, every
    /// paired computer's count is read whole and the arriving notice's badge is right: a late write after a computer's
    /// removal adds nothing and goes with the next write (mission-126).
    func testCountsOfComputersNoLongerPairedGoWithTheNextWriteAndNeverHideAPairedOne() throws {
        let counts = NoticeCounts(accessGroup: PushKeychain.sharedAccessGroup(), service: "me.grab.hide.ios.notice-count.test")
        let name = { (index: Int) in String(("r\(index)" + String(repeating: "q", count: 43)).prefix(43)) }
        let gone = (2..<(PushKeychain.maxItems * 8)).map(name)
        defer { _ = try? counts.prune(keeping: []) }
        // Records left behind first, so a read that stopped at a bound would miss the paired computers written after them.
        for one in gone { try counts.set(room: one, count: 7) }
        try counts.set(room: name(0), count: 2)
        XCTAssertEqual(try counts.total(rooms: [name(0), name(1)]), 2, "a paired computer's count past every left-behind record")
        var notice = NoticeSealer.notice(room: name(1))
        notice["needs_you_lines"] = 3
        let arriving = try XCTUnwrap(Notice(json: JSONSerialization.data(withJSONObject: notice)))
        XCTAssertEqual(NotificationService.badge(after: arriving, rooms: [name(0), name(1)], counts: counts), 5)
        XCTAssertEqual(try counts.rooms().sorted(), [name(0), name(1)], "the write took what removed computers left")
        try counts.set(room: gone[0], count: 7)
        XCTAssertEqual(try counts.total(rooms: [name(0), name(1)]), 5, "a late write for a removed computer adds nothing")
        XCTAssertEqual(try counts.prune(keeping: [name(0), name(1)]), 1)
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
