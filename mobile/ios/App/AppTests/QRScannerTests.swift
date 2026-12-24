import AVFoundation
import UIKit
import XCTest
@testable import HideShell

/// The scanner's ways out: the close button in every state of the camera, a screen that says what to do instead of a
/// black one, one answer per scan, and a code that is not a Hide link answered with why, never its text.
final class QRScannerTests: XCTestCase {
    private let words = ScannerText(["title": "T", "hint": "H", "whereTitle": "W", "whereBody": "B", "deniedTitle": "D", "deniedBody": "DB", "openSettings": "Open", "close": "Close"])!
    /// The QR a computer draws for the longest name it puts in one, as `hide-relay-protocol/tests/fixtures/pairing-qr.json`
    /// holds it: the scanner gives it back whole, not cut and not encoded again.
    private let link = "https://app.withhide.dev/#pair=eyJ2IjoyLCJuYW1lIjoi7ZqM7J2Y7IukIFwiTWFjIFN0dWRpb1wiIFxcIDLsuLUg7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWc7ZWcIDEiLCJkZXZpY2Vfa2V5IjoiNmtwc1ktS2NVZ3EtOVZCN0V5N0YtWlZIZHE2LXZudVNRaDdxYVJSRzBpdyIsIm5vaXNlX2tleSI6IkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWtKQ1FrSkNRa0pDUWsiLCJyb29tIjoiX29Fc0V2T3JUT2FzWGJhYXcxTDVCc3NiRWU5RC16UGlVdTlfOVZJbU9JayIsImNvZGUiOiJFUkVSRVJFUkVSRVJFUkVSRVJFUkVRIn0"

    private func scanner(authorized: Bool, input: @escaping () -> AVCaptureDeviceInput? = { nil }, opened: @escaping () -> Void = {}, done: @escaping (ScanEnd) -> Void) -> QRScannerViewController {
        let controller = QRScannerViewController(text: words, authorized: authorized, makeInput: input, openSettings: opened, completion: done)
        controller.loadViewIfNeeded()
        return controller
    }

    func testARefusedCameraShowsGuidanceWithTheWayToSettingsAndACloseThatEndsTheScan() {
        var answers: [ScanEnd] = []
        var opened = 0
        let controller = scanner(authorized: false, opened: { opened += 1 }, done: { answers.append($0) })
        XCTAssertEqual(controller.mode, .unavailable)
        XCTAssertNotNil(controller.closeButton.superview)
        XCTAssertFalse(controller.settingsButton.isHidden || controller.settingsButton.superview?.isHidden == true)
        controller.settingsButton.sendActions(for: .touchUpInside)
        XCTAssertEqual(opened, 1)
        controller.closeButton.sendActions(for: .touchUpInside)
        controller.closeButton.sendActions(for: .touchUpInside)
        XCTAssertEqual(answers, [.closed], "one answer however many presses")
    }

    /// A camera that cannot be opened (held by another client, a configuration failure) is the same guidance screen, not a black view without a button.
    func testACameraThatCannotBeOpenedIsTheGuidanceScreenWithAClose() {
        var answers: [ScanEnd] = []
        let controller = scanner(authorized: true, input: { nil }, done: { answers.append($0) })
        XCTAssertEqual(controller.mode, .unavailable)
        XCTAssertNotNil(controller.closeButton.superview)
        controller.closeButton.sendActions(for: .touchUpInside)
        XCTAssertEqual(answers.count, 1)
    }

    /// The scanner never reopens silently: any code it reads ends the scan, and one that is not a Hide link says only why.
    func testEveryCodeEndsTheScanAndOnlyAHideLinkGivesItsText() {
        let ends: [(String, ScanEnd)] = [
            (link, .link(link)),
            ("WIFI:S:home;T:WPA;P:secret;;", .refused(.notHide)),
            ("https://example.com/#pair=" + String(repeating: "a", count: 40), .refused(.notHide)),
            ("https://mac.tail1234.ts.net/m/#pair=" + String(repeating: "a", count: 40), .refused(.oldHide)),
        ]
        for (code, end) in ends {
            var answers: [ScanEnd] = []
            let controller = scanner(authorized: false, done: { answers.append($0) })
            controller.handle(code)
            controller.handle(link)
            XCTAssertEqual(answers, [end], code)
        }
    }

    func testTheScannerNeedsEveryWordTheNativeSideDraws() {
        XCTAssertNil(ScannerText(nil))
        XCTAssertNil(ScannerText(["title": "T"]))
        XCTAssertNotNil(ScannerText(["title": "T", "hint": "H", "whereTitle": "W", "whereBody": "B", "deniedTitle": "D", "deniedBody": "DB", "openSettings": "Open", "close": "Close"]))
    }
}
