import Foundation

/// What a listening session of `HideSpeech` decides as its recognizer's runs end, apart from Speech and AVFoundation so a
/// test can state each case (docs/ui-behavior/voice-input.md, On the phone).
///
/// A session is a chain of runs: the recognizer ends a run by itself at a pause or its own limit, and the next run goes on
/// listening, keeping what the last one wrote. A run that fails ends the session with why. A run on the phone that fails
/// before any word ends it as `left_device`: the phone's own recognition cannot serve this language here, and the next
/// session goes to Apple's server recognition with its line shown from the start, never in the middle of what the
/// person is saying. Runs that keep ending at once with nothing written end the session rather than spin.
public struct SpeechRuns {
    /// What follows a run's end.
    public enum Next: Equatable {
        /// The next run listens.
        case listen
        /// The session ends, saying why: `left_device`, `offline`, `unavailable` or `failed`.
        case end(String)
    }

    /// A run shorter than this that wrote nothing counts toward `quickRunsMax`.
    public static let quickRunSeconds: TimeInterval = 1
    /// This many such runs in a row end the session (`failed`).
    public static let quickRunsMax = 5

    /// What the runs that ended wrote, and what the current run has written so far.
    public private(set) var committed = ""
    public private(set) var latest = ""
    private var quickRuns = 0

    public init() {}

    /// The session's whole transcript so far.
    public var transcript: String {
        [committed, latest].filter { !$0.isEmpty }.joined(separator: " ")
    }

    /// The current run revised its words to `text`.
    public mutating func heard(_ text: String) {
        latest = text
    }

    /// The session stops with what it has: the current run's words join the rest.
    public mutating func close() {
        committed = transcript
        latest = ""
    }

    /// The current run ended, on `error` (its domain and code) or with its final words (`error` nil), after `seconds`;
    /// `onDevice` it ran on the phone, `offline` the phone has no network for Apple's recognition and none of its own.
    public mutating func runEnded(error: (domain: String, code: Int)?, onDevice: Bool, seconds: TimeInterval, offline: Bool) -> Next {
        let wrote = !latest.isEmpty
        close()
        if let error, !Self.quiet(domain: error.domain, code: error.code) {
            if onDevice && committed.isEmpty && !offline { return .end("left_device") }
            return .end(offline ? "offline" : committed.isEmpty ? "unavailable" : "failed")
        }
        quickRuns = !wrote && seconds < Self.quickRunSeconds ? quickRuns + 1 : 0
        return quickRuns >= Self.quickRunsMax ? .end("failed") : .listen
    }

    /// An end of a run that is no failure: no speech heard in it, or the run's own limit.
    public static func quiet(domain: String, code: Int) -> Bool {
        // kAFAssistantErrorDomain 1110: no speech detected; 216 and 301: the run was cancelled or ended by the recognizer.
        domain == "kAFAssistantErrorDomain" && [1110, 216, 301].contains(code)
    }
}
