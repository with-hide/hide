import XCTest
@testable import HideShell

/// What a listening session decides as its recognizer's runs end (`SpeechRuns`, docs/ui-behavior/voice-input.md, On the
/// phone): the words kept across runs, a stop's last words, which ends are quiet, why a session ends, that a failure on the
/// phone before a first word leaves the phone rather than goes on off it, and that runs ending at once do not spin.
final class SpeechRunsTests: XCTestCase {
    private let noSpeech = (domain: "kAFAssistantErrorDomain", code: 1110)
    private let broken = (domain: "kLSRErrorDomain", code: 300)

    func testEachRunsWordsAreKeptAcrossThePauseThatEndsIt() {
        var runs = SpeechRuns()
        runs.heard("how many")
        runs.heard("how many pull requests")
        XCTAssertEqual(runs.runEnded(error: nil, onDevice: true, seconds: 4, offline: false), .listen)
        runs.heard("wait for review")
        XCTAssertEqual(runs.transcript, "how many pull requests wait for review")
        runs.close()
        XCTAssertEqual(runs.committed, "how many pull requests wait for review")
        XCTAssertEqual(runs.latest, "")
    }

    func testAQuietEndListensAgainAndAFailureEndsWithWhy() {
        var runs = SpeechRuns()
        XCTAssertEqual(runs.runEnded(error: noSpeech, onDevice: false, seconds: 5, offline: false), .listen)
        XCTAssertEqual(runs.runEnded(error: broken, onDevice: false, seconds: 5, offline: true), .end("offline"))
        var nothing = SpeechRuns()
        XCTAssertEqual(nothing.runEnded(error: broken, onDevice: false, seconds: 5, offline: false), .end("unavailable"))
        var some = SpeechRuns()
        some.heard("half a")
        XCTAssertEqual(some.runEnded(error: broken, onDevice: true, seconds: 5, offline: false), .end("failed"))
        XCTAssertEqual(some.transcript, "half a")
    }

    /// The phone's own recognition failing before any word ends the session: the next goes to Apple's servers with its
    /// line shown first, never in the middle of what the person says.
    func testAFailureOnThePhoneBeforeAWordLeavesThePhone() {
        var runs = SpeechRuns()
        XCTAssertEqual(runs.runEnded(error: broken, onDevice: true, seconds: 0.2, offline: false), .end("left_device"))
        var quiet = SpeechRuns()
        XCTAssertEqual(quiet.runEnded(error: noSpeech, onDevice: true, seconds: 0.2, offline: false), .listen)
    }

    func testRunsThatKeepEndingAtOnceWithNothingEndTheSession() {
        var runs = SpeechRuns()
        for _ in 1..<SpeechRuns.quickRunsMax {
            XCTAssertEqual(runs.runEnded(error: noSpeech, onDevice: true, seconds: 0.1, offline: false), .listen)
        }
        XCTAssertEqual(runs.runEnded(error: noSpeech, onDevice: true, seconds: 0.1, offline: false), .end("failed"))
        // A run that wrote words, or lasted, starts the count again.
        var mixed = SpeechRuns()
        for _ in 1..<SpeechRuns.quickRunsMax { _ = mixed.runEnded(error: nil, onDevice: true, seconds: 0.1, offline: false) }
        mixed.heard("hello")
        XCTAssertEqual(mixed.runEnded(error: nil, onDevice: true, seconds: 0.1, offline: false), .listen)
        XCTAssertEqual(mixed.runEnded(error: nil, onDevice: true, seconds: 0.1, offline: false), .listen)
    }

    func testOnlyTheRecognizersOwnEndsAreQuiet() {
        XCTAssertTrue(SpeechRuns.quiet(domain: "kAFAssistantErrorDomain", code: 1110))
        XCTAssertTrue(SpeechRuns.quiet(domain: "kAFAssistantErrorDomain", code: 216))
        XCTAssertTrue(SpeechRuns.quiet(domain: "kAFAssistantErrorDomain", code: 301))
        XCTAssertFalse(SpeechRuns.quiet(domain: "kLSRErrorDomain", code: 301))
        XCTAssertFalse(SpeechRuns.quiet(domain: "kAFAssistantErrorDomain", code: 1101))
    }
}
