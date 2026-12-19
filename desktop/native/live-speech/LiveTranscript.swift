// Pure state and framing logic for the macOS on-device live-speech helper
// (`desktop/native/live-speech/main.swift`, docs/ui-behavior/voice-input.md).
// Kept free of Speech and AVFoundation so unit tests run directly with `swiftc`.

import Foundation

/// Accumulates streaming Apple Speech hypotheses across recognizer pauses and
/// silent hypothesis resets, matching Sokki's `TranscriptAccumulator`.
///
/// Apple Speech does not guarantee one continuous transcription per session:
/// after a pause it may finalize the task mid-session or silently restart the
/// hypothesis so `bestTranscription` suddenly holds only the newest words.
/// Keeping the committed prefix preserves the live words of an unconfirmed
/// phrase until Whisper confirms it.
struct TranscriptAccumulator: Equatable {
    private(set) var committedText = ""
    private(set) var segmentText = ""

    /// Full unconfirmed live transcript so far.
    var text: String {
        Self.joined(committedText, segmentText)
    }

    /// Feeds the latest partial hypothesis. Returns true when a silent reset
    /// was detected and the earlier segment was committed.
    @discardableResult
    mutating func ingestPartial(_ partial: String) -> Bool {
        let trimmed = partial.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return false }
        let didReset = Self.isSegmentReset(previous: segmentText, next: trimmed)
        if didReset {
            commitSegment()
        }
        segmentText = trimmed
        return didReset
    }

    /// Moves the active segment into the committed prefix (on mid-session `isFinal`
    /// or quiet task rotation).
    mutating func commitSegment() {
        committedText = Self.joined(committedText, segmentText)
        segmentText = ""
    }

    /// Clears all live words (on Whisper phrase confirmation, talk reading end,
    /// or session end).
    mutating func reset() {
        committedText = ""
        segmentText = ""
    }

    /// Distinguishes a silent hypothesis reset (much shorter and shares no
    /// meaningful prefix) from an ordinary minor revision.
    static func isSegmentReset(previous: String, next: String) -> Bool {
        guard previous.count >= 12, next.count * 2 < previous.count else { return false }
        let commonPrefix = zip(previous, next).prefix { $0.0 == $0.1 }.count
        return commonPrefix < min(4, next.count)
    }

    private static func joined(_ head: String, _ tail: String) -> String {
        if head.isEmpty { return tail }
        if tail.isEmpty { return head }
        return head + " " + tail
    }
}

/// Rolling window of recent 16 kHz mono Int16 samples keyed by cumulative
/// sample offset from the start of the current session.
///
/// When Whisper confirms a phrase ending at `endMs`, the helper rotates to a
/// fresh `SFSpeechAudioBufferRecognitionRequest` and replays only the samples
/// after `endMs`, so speech already spoken for the next phrase is never clipped
/// and earlier confirmed words never reappear in grey.
struct AudioRingBuffer {
    static let sampleRate: Int64 = 16_000
    /// Keep at most 4 seconds (~128 KiB) in memory: enough for a phrase's
    /// 360 ms pause plus Metal Whisper transcription lag, and no more.
    let maxSamples: Int
    /// Replay at most 3 seconds on a phrase confirmation.
    let maxReplaySamples: Int

    private var samples: [Int16] = []
    private(set) var headSample: Int64 = 0
    private(set) var tailSample: Int64 = 0

    init(maxSamples: Int = 16_000 * 4, maxReplaySamples: Int = 16_000 * 3) {
        self.maxSamples = maxSamples
        self.maxReplaySamples = maxReplaySamples
    }

    /// Total session audio duration appended so far, in milliseconds.
    var totalMs: Int64 {
        (tailSample * 1000) / Self.sampleRate
    }

    /// Appends raw little-endian Int16 samples and returns the new total duration in ms.
    @discardableResult
    mutating func append(_ chunk: [Int16]) -> Int64 {
        guard !chunk.isEmpty else { return totalMs }
        samples.append(contentsOf: chunk)
        tailSample += Int64(chunk.count)
        if samples.count > maxSamples {
            let overflow = samples.count - maxSamples
            samples.removeFirst(overflow)
            headSample += Int64(overflow)
        }
        return totalMs
    }

    /// Returns buffered samples starting at `fromMs` (clamped to the retained
    /// window and `maxReplaySamples`), without changing `tailSample`.
    func slice(fromMs: Int64) -> [Int16] {
        let clampedMs = max(0, fromMs)
        let requested = (clampedMs * Self.sampleRate) / 1000
        let earliest = max(headSample, tailSample - Int64(maxReplaySamples))
        let start = max(requested, earliest)
        guard start < tailSample else { return [] }
        let offset = Int(start - headSample)
        guard offset >= 0, offset < samples.count else { return [] }
        return Array(samples[offset...])
    }

    /// Drops retained samples older than `beforeMs`, preserving cumulative offsets.
    mutating func discard(beforeMs: Int64) {
        let target = max(0, beforeMs) * Self.sampleRate / 1000
        guard target > headSample else { return }
        let drop = Int(min(target, tailSample) - headSample)
        guard drop > 0 else { return }
        if drop >= samples.count {
            samples.removeAll(keepingCapacity: true)
            headSample = tailSample
        } else {
            samples.removeFirst(drop)
            headSample += Int64(drop)
        }
    }

    /// Resets the buffer and sample timeline for a brand-new session or turn.
    mutating func clear() {
        samples.removeAll(keepingCapacity: false)
        headSample = 0
        tailSample = 0
    }
}

/// Tracks snapshots of `(audioMs, liveText)` within the current unconfirmed
/// stretch so that when Whisper confirms up to `endMs` while newer words are
/// already visible, we can provisionally strip the confirmed prefix without a
/// blank flash while the rotated task processes the replayed tail.
struct LiveSnapshots {
    private var entries: [(audioMs: Int64, text: String)] = []
    private let limit = 64

    mutating func record(audioMs: Int64, text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        if let last = entries.last, last.text == trimmed { return }
        entries.append((audioMs: audioMs, text: trimmed))
        if entries.count > limit {
            entries.removeFirst(entries.count - limit)
        }
    }

    /// Computes an optional provisional tail for audio after `endMs` when
    /// `totalMs - endMs > 300` and `currentText` strictly extends what was
    /// already shown at or before `endMs`.
    func provisionalTail(currentText: String, endMs: Int64, totalMs: Int64) -> String {
        guard totalMs - endMs > 300 else { return "" }
        let current = currentText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !current.isEmpty else { return "" }
        guard let before = entries.last(where: { $0.audioMs <= endMs })?.text, !before.isEmpty else {
            return ""
        }
        guard current.count > before.count, current.hasPrefix(before) else { return "" }
        return String(current.dropFirst(before.count)).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    mutating func clear() {
        entries.removeAll(keepingCapacity: false)
    }
}

/// Decides whether a recognition task end should rotate to a fresh request
/// (pauses, recognizer task limit) or stop live words for the session without
/// ever falling back off-device.
struct RunTracker {
    enum Next: Equatable {
        case rotate
        case stop(reason: String)
    }

    static let quickRunSeconds: TimeInterval = 1.0
    static let quickRunsMax = 5

    private var quickRuns = 0

    mutating func reset() {
        quickRuns = 0
    }

    /// Evaluates a task termination (`isFinal` with nil error, or an NSError
    /// domain/code). `wrote` is whether this task produced any partial text.
    mutating func taskEnded(error: (domain: String, code: Int)?, wrote: Bool, seconds: TimeInterval) -> Next {
        if let error, !Self.isQuietEnd(domain: error.domain, code: error.code) {
            return .stop(reason: "failed")
        }
        quickRuns = (!wrote && seconds < Self.quickRunSeconds) ? quickRuns + 1 : 0
        if quickRuns >= Self.quickRunsMax {
            return .stop(reason: "failed")
        }
        return .rotate
    }

    /// Expected recognizer ends that are not failures: no speech detected
    /// (1110), cancelled (216), or recognizer-initiated pause/limit (301).
    static func isQuietEnd(domain: String, code: Int) -> Bool {
        domain == "kAFAssistantErrorDomain" && [1110, 216, 301].contains(code)
    }
}

/// Resolves a requested BCP 47 tag to an on-device supported locale identifier,
/// or nil when no on-device model is available. Never selects an off-device
/// recognizer.
enum LocaleResolver {
    private static let defaults: [String: String] = [
        "ko": "ko-KR",
        "en": "en-US",
        "ja": "ja-JP",
        "zh": "zh-CN",
    ]

    static func resolve(_ requested: String, supportsOnDevice: (String) -> Bool) -> String? {
        let cleaned = requested.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return nil }
        if supportsOnDevice(cleaned) { return cleaned }
        let base = cleaned.split(whereSeparator: { $0 == "-" || $0 == "_" }).first.map { String($0).lowercased() } ?? ""
        if let fallback = defaults[base], fallback != cleaned, supportsOnDevice(fallback) {
            return fallback
        }
        return nil
    }
}

/// Length-prefixed stdin frame decoder: 1-byte kind (`0x01` JSON command,
/// `0x02` raw PCM16LE audio), 4-byte big-endian payload length, then payload.
struct StdinFrameDecoder {
    enum Kind: UInt8, Equatable {
        case command = 1
        case audio = 2
    }

    struct Frame: Equatable {
        let kind: Kind
        let payload: Data
    }

    enum DecodeError: Error, Equatable {
        case invalidKind(UInt8)
        case payloadTooLarge(Int)
    }

    static let maxPayloadBytes = 65_536
    private var buffer = Data()

    mutating func push(_ chunk: Data) throws -> [Frame] {
        buffer.append(chunk)
        var frames: [Frame] = []
        while buffer.count >= 5 {
            let rawKind = buffer[buffer.startIndex]
            guard let kind = Kind(rawValue: rawKind) else {
                throw DecodeError.invalidKind(rawKind)
            }
            let b0 = Int(buffer[buffer.startIndex + 1])
            let b1 = Int(buffer[buffer.startIndex + 2])
            let b2 = Int(buffer[buffer.startIndex + 3])
            let b3 = Int(buffer[buffer.startIndex + 4])
            let length = (b0 << 24) | (b1 << 16) | (b2 << 8) | b3
            if length > Self.maxPayloadBytes {
                throw DecodeError.payloadTooLarge(length)
            }
            let total = 5 + length
            guard buffer.count >= total else { break }
            let start = buffer.startIndex + 5
            let payload = Data(buffer[start..<(start + length)])
            buffer.removeFirst(total)
            frames.append(Frame(kind: kind, payload: payload))
        }
        return frames
    }
}

/// Decodes raw little-endian 16-bit signed PCM bytes into `[Int16]`.
func decodePcm16LE(_ data: Data) -> [Int16] {
    let count = data.count / 2
    guard count > 0 else { return [] }
    return data.withUnsafeBytes { raw in
        var out = [Int16](repeating: 0, count: count)
        let bytes = raw.bindMemory(to: UInt8.self)
        for index in 0..<count {
            let lo = UInt16(bytes[index * 2])
            let hi = UInt16(bytes[index * 2 + 1]) << 8
            out[index] = Int16(bitPattern: lo | hi)
        }
        return out
    }
}
