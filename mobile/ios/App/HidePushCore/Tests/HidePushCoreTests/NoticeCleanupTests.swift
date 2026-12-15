import XCTest
@testable import HidePushCore

/// What closes and what the icon says: the parts of mission-126's phone cleanup that are decided without a phone.
final class NoticeCleanupTests: XCTestCase {
    let room = String(repeating: "A", count: 43)
    let other = String(repeating: "B", count: 43)

    func notice(_ extra: [String: Any]) throws -> Notice {
        var object: [String: Any] = [
            "title": "fix the build", "state": "needs_you", "status_code": "question", "detail": "Which branch?", "place": "contong",
            "tag": "mini|w2:p1", "device_id": "mini", "pane_id": "w2:p1", "room": room,
        ]
        object.merge(extra) { $1 }
        return try XCTUnwrap(Notice(json: try JSONSerialization.data(withJSONObject: object)))
    }

    func testANoticeClosesOnlyItsOwnComputersNoticesItNames() throws {
        let arriving = try notice(["clear": ["mini|w1:p1", "hide:mission|mission-3", 7, ""]])
        XCTAssertEqual(arriving.clear, ["mini|w1:p1", "hide:mission|mission-3"], "only tags are read")
        let delivered = [
            DeliveredNotice(identifier: "a", room: room, tag: "mini|w1:p1"),
            DeliveredNotice(identifier: "b", room: other, tag: "hide:mission|mission-3"),
            DeliveredNotice(identifier: "c", room: room, tag: "hide:mission|mission-3"),
            DeliveredNotice(identifier: "d", room: room, tag: "mini|w9:p9"),
            DeliveredNotice(identifier: "fixed", room: nil, tag: ""),
        ]
        XCTAssertEqual(NoticeCleanup.identifiers(of: delivered, room: arriving.room, closing: arriving.clear), ["a", "c"])
        XCTAssertEqual(NoticeCleanup.identifiers(of: delivered, room: room, closing: []), [])
    }

    /// A computer that says what still stands closes the rest of its own notices of lines: with the whole set, whatever
    /// its `clear` says; with a set it could not send whole, nothing; never a new phone's notice, the arriving line's own,
    /// or another computer's (mission-126).
    func testAComputersWholeSetOfWhatStandsClosesTheRestOfItsLines() throws {
        let delivered = [
            DeliveredNotice(identifier: "stands", room: room, tag: "mini|w1:p1"),
            DeliveredNotice(identifier: "left", room: room, tag: "hide:mission|mission-3"),
            DeliveredNotice(identifier: "batch", room: room, tag: "hide:list|x"),
            DeliveredNotice(identifier: "phone", room: room, tag: "|"),
            DeliveredNotice(identifier: "older", room: room, tag: "mini|w2:p1"),
            DeliveredNotice(identifier: "theirs", room: other, tag: "hide:mission|mission-3"),
            DeliveredNotice(identifier: "fixed", room: nil, tag: ""),
        ]
        let whole = try notice(["notice_state": ["tags": ["mini|w1:p1"], "complete": true], "clear": ["mini|w1:p1"]])
        XCTAssertEqual(whole.standing, NoticeState(tags: ["mini|w1:p1"], complete: true))
        XCTAssertEqual(NoticeCleanup.identifiers(of: delivered, arriving: whole), ["left", "batch"])
        let part = try notice(["notice_state": ["tags": [], "complete": false], "clear": ["hide:list|x"]])
        XCTAssertEqual(NoticeCleanup.identifiers(of: delivered, arriving: part), [], "a part of the set closes nothing")
        let older = try notice(["clear": ["hide:mission|mission-3"]])
        XCTAssertNil(older.standing)
        XCTAssertEqual(NoticeCleanup.identifiers(of: delivered, arriving: older), ["left"], "an older computer closes by its clear")
        XCTAssertNil(try notice(["notice_state": ["tags": ["a|b", 3], "complete": true]]).standing, "a set the app cannot read is none")
        XCTAssertNil(try notice(["notice_state": ["tags": ["a|b"]]]).standing)
    }

    func testTheCountOfNeedsYouIsReadAndAnOlderComputersNoticeHasNone() throws {
        XCTAssertEqual(try notice(["needs_you_lines": 3]).needsYouLines, 3)
        XCTAssertNil(try notice([:]).needsYouLines, "an older computer says nothing, and the number stays")
        XCTAssertNil(try notice(["needs_you_lines": -1]).needsYouLines)
        XCTAssertNil(try notice(["needs_you_lines": "3"]).needsYouLines)
    }

    func testTheIconNumberAddsEveryComputerWhoseNoticesThePhoneOpens() {
        let counts = [room: 2, other: 3, String(repeating: "C", count: 43): 5]
        XCTAssertEqual(NoticeCounts.total(counts, rooms: [room, other]), 5, "a removed computer's count adds nothing")
        XCTAssertEqual(NoticeCounts.total(counts, rooms: [room, room]), 2)
        XCTAssertEqual(NoticeCounts.total([:], rooms: [room]), 0)
        XCTAssertEqual(NoticeCounts.total([room: 9000, other: 9000], rooms: [room, other]), NoticeCounts.maxCount)
    }

    func testSeveralLinesAtOnceAreWordedAsTheDesktopWordsThem() throws {
        let batch = try notice(["kind": "list", "count": 4, "title": "Fix the build", "tag": "hide:list|x", "device_id": "hide:list", "pane_id": "x"])
        XCTAssertEqual(batch.headline(words: NoticeWords.forLanguages(["ko"])), "내 차례 4건")
        XCTAssertEqual(batch.body(words: NoticeWords.forLanguages(["ko"])), "Fix the build 외 3건")
        XCTAssertEqual(batch.headline(words: NoticeWords.forLanguages(["en"])), "Needs You: 4")
        XCTAssertEqual(batch.body(words: NoticeWords.forLanguages(["en"])), "Fix the build and 3 more")
        XCTAssertEqual(batch.body(words: NoticeWords.forLanguages(["ja"])), "Fix the build ほか3件")
        XCTAssertEqual(batch.body(words: NoticeWords.forLanguages(["zh-Hans"])), "Fix the build 等 3 项")
        let one = try notice(["kind": "agent", "count": 1])
        XCTAssertEqual(one.headline(words: NoticeWords.forLanguages(["ko"])), "fix the build")
        XCTAssertEqual(one.body(words: NoticeWords.forLanguages(["ko"])), "확인할 것 · Which branch? · contong")
        XCTAssertEqual(try notice(["count": 4]).headline(words: NoticeWords.forLanguages(["ko"])), "fix the build", "a count is a batch's only with its kind")
    }
}
