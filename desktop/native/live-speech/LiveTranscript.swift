// Pure state and framing logic for the macOS on-device live-speech helper
// (`desktop/native/live-speech/main.swift`, docs/ui-behavior/voice-input.md).
// Kept free of Speech and AVFoundation so unit tests run directly with `swiftc`.

import Foundation

/// One segment inside an Apple Speech transcription, carrying its UTF-16 range
/// in `formattedString` and cumulative session audio times (`originMs + timestamp`).
struct TimedSegment: Equatable {
    let rangeLocation: Int
    let rangeLength: Int
    let startMs: Int64
    let endMs: Int64
    /// True when Apple reported real audio timing rather than its 10 ms
    /// synthetic interim placeholder (`duration <= 0.02`).
    let timed: Bool

    static func isRealTiming(durationSeconds: TimeInterval) -> Bool {
        durationSeconds > 0.02
    }
}

/// One recognition segment snapshot with the task's cumulative audio origin and
/// Apple's segment timings, used to slice provisional tails without doubling.
struct TimedSnapshot: Equatable {
    let text: String
    let originMs: Int64
    let segments: [TimedSegment]

    var trimmedText: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Extracts only words whose audio belongs after `endMs`, using Apple's own
    /// real word timings (or the task's origin when the entire task began at or
    /// after `endMs`). Never guesses from fed audio length or 10 ms interim
    /// placeholder timings, so confirmed words never double in grey.
    func tail(afterMs endMs: Int64) -> String {
        if originMs >= endMs { return trimmedText }
        guard let firstAfter = segments.first(where: { $0.timed && (($0.startMs + $0.endMs) / 2) >= endMs && $0.endMs > endMs }) else {
            return ""
        }
        let utf16 = text.utf16
        let start = utf16.index(utf16.startIndex, offsetBy: max(0, min(firstAfter.rangeLocation, utf16.count)))
        return String(text[start...]).trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

/// Accumulates streaming Apple Speech hypotheses across recognizer pauses and
/// silent hypothesis resets while keeping segment timings for confirm handoffs.
struct TranscriptAccumulator: Equatable {
    private(set) var committed: [TimedSnapshot] = []
    private(set) var active: TimedSnapshot?

    var text: String {
        (committed.map(\.trimmedText) + [active?.trimmedText ?? ""]).filter { !$0.isEmpty }.joined(separator: " ")
    }

    @discardableResult
    mutating func ingestPartial(_ partial: String, originMs: Int64 = 0, segments: [TimedSegment] = []) -> Bool {
        let trimmed = partial.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return false }
        let didReset = Self.isSegmentReset(previous: active?.trimmedText ?? "", next: trimmed)
        if didReset { commitSegment() }
        active = TimedSnapshot(text: partial, originMs: originMs, segments: segments)
        return didReset
    }

    mutating func commitSegment() {
        if let current = active, !current.trimmedText.isEmpty { committed.append(current) }
        active = nil
    }

    func provisionalTail(afterMs endMs: Int64) -> String {
        (committed + (active.map { [$0] } ?? [])).map { $0.tail(afterMs: endMs) }.filter { !$0.isEmpty }.joined(separator: " ")
    }

    mutating func reset() {
        committed.removeAll(keepingCapacity: false)
        active = nil
    }

    static func isSegmentReset(previous: String, next: String) -> Bool {
        guard previous.count >= 12, next.count * 2 < previous.count else { return false }
        let commonPrefix = zip(previous, next).prefix { $0.0 == $0.1 }.count
        return commonPrefix < min(4, next.count)
    }
}

/// Fixed-capacity circular buffer of recent 16 kHz mono Int16 samples keyed by
/// cumulative sample offset from session start (O(chunk) append, zero memmove).
struct AudioRingBuffer {
    static let sampleRate: Int64 = 16_000
    let maxSamples: Int
    let maxReplaySamples: Int

    private var storage: [Int16]
    private var readIndex = 0
    private var count = 0
    private(set) var headSample: Int64 = 0
    private(set) var tailSample: Int64 = 0

    init(maxSamples: Int = 16_000 * 4, maxReplaySamples: Int = 16_000 * 3) {
        self.maxSamples = max(1, maxSamples)
        self.maxReplaySamples = max(1, min(maxReplaySamples, self.maxSamples))
        self.storage = [Int16](repeating: 0, count: self.maxSamples)
    }

    var totalMs: Int64 { (tailSample * 1000) / Self.sampleRate }

    @discardableResult
    mutating func append(_ chunk: [Int16]) -> Int64 {
        guard !chunk.isEmpty else { return totalMs }
        tailSample += Int64(chunk.count)
        if chunk.count >= maxSamples {
            let start = chunk.count - maxSamples
            for i in 0..<maxSamples { storage[i] = chunk[start + i] }
            readIndex = 0
            count = maxSamples
            headSample = tailSample - Int64(maxSamples)
            return totalMs
        }
        let writeIndex = (readIndex + count) % maxSamples
        let firstPart = min(chunk.count, maxSamples - writeIndex)
        for i in 0..<firstPart { storage[writeIndex + i] = chunk[i] }
        for i in 0..<(chunk.count - firstPart) { storage[i] = chunk[firstPart + i] }
        let nextCount = count + chunk.count
        if nextCount > maxSamples {
            let overflow = nextCount - maxSamples
            readIndex = (readIndex + overflow) % maxSamples
            headSample += Int64(overflow)
            count = maxSamples
        } else {
            count = nextCount
        }
        return totalMs
    }

    /// Returns buffered samples starting at `fromMs` (clamped to retained window
    /// and `maxReplaySamples`) alongside the exact session audio ms of sample 0.
    func slice(fromMs: Int64) -> (startMs: Int64, samples: [Int16]) {
        let requested = (max(0, fromMs) * Self.sampleRate) / 1000
        let start = max(requested, max(headSample, tailSample - Int64(maxReplaySamples)))
        guard start < tailSample else { return (totalMs, []) }
        let offset = Int(start - headSample)
        let length = Int(tailSample - start)
        guard offset >= 0, offset < count, length > 0 else { return (totalMs, []) }
        var out = [Int16](repeating: 0, count: length)
        let startPos = (readIndex + offset) % maxSamples
        let firstPart = min(length, maxSamples - startPos)
        for i in 0..<firstPart { out[i] = storage[startPos + i] }
        for i in 0..<(length - firstPart) { out[firstPart + i] = storage[i] }
        return ((start * 1000) / Self.sampleRate, out)
    }

    mutating func discard(beforeMs: Int64) {
        let target = max(0, beforeMs) * Self.sampleRate / 1000
        guard target > headSample else { return }
        let drop = Int(min(target, tailSample) - headSample)
        guard drop > 0 else { return }
        if drop >= count {
            readIndex = 0
            count = 0
            headSample = tailSample
        } else {
            readIndex = (readIndex + drop) % maxSamples
            count -= drop
            headSample += Int64(drop)
        }
    }

    mutating func clear() {
        for i in 0..<storage.count { storage[i] = 0 }
        readIndex = 0
        count = 0
        headSample = 0
        tailSample = 0
    }
}

/// Decides whether a recognition task end should rotate to a fresh request or
/// stop live words without ever falling back off-device.
struct RunTracker {
    enum Next: Equatable { case rotate; case stop(reason: String) }
    static let quickRunSeconds: TimeInterval = 1.0
    static let quickRunsMax = 5
    private var quickRuns = 0

    mutating func reset() { quickRuns = 0 }

    mutating func taskEnded(error: (domain: String, code: Int)?, wrote: Bool, seconds: TimeInterval) -> Next {
        if let error, !Self.isQuietEnd(domain: error.domain, code: error.code) { return .stop(reason: "failed") }
        quickRuns = (!wrote && seconds < Self.quickRunSeconds) ? quickRuns + 1 : 0
        return quickRuns >= Self.quickRunsMax ? .stop(reason: "failed") : .rotate
    }

    static func isQuietEnd(domain: String, code: Int) -> Bool {
        domain == "kAFAssistantErrorDomain" && [1110, 216, 301].contains(code)
    }
}

/// Resolves a requested BCP 47 tag to an on-device supported locale using the
/// system's supported locales list, never crossing Chinese script variants.
enum LocaleResolver {
    static func resolve(_ requested: String, availableLocales: [String], supportsOnDevice: (String) -> Bool) -> String? {
        let cleaned = requested.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return nil }
        if supportsOnDevice(cleaned) { return cleaned }
        let base = baseLanguage(cleaned)
        guard !base.isEmpty, base != "zh" else { return nil }
        return availableLocales.sorted().first { $0 != cleaned && baseLanguage($0) == base && supportsOnDevice($0) }
    }

    private static func baseLanguage(_ tag: String) -> String {
        tag.split(whereSeparator: { $0 == "-" || $0 == "_" }).first.map { String($0).lowercased() } ?? ""
    }
}

/// Length-prefixed stdin frame decoder (`0x01` JSON command, `0x02` raw PCM16LE audio).
struct StdinFrameDecoder {
    enum Kind: UInt8, Equatable { case command = 1; case audio = 2 }
    struct Frame: Equatable { let kind: Kind; let payload: Data }
    enum DecodeError: Error, Equatable { case invalidKind(UInt8); case payloadTooLarge(Int) }

    static let maxPayloadBytes = 65_536
    private var buffer = Data()

    mutating func push(_ chunk: Data) throws -> [Frame] {
        buffer.append(chunk)
        var frames: [Frame] = []
        while buffer.count >= 5 {
            let rawKind = buffer[buffer.startIndex]
            guard let kind = Kind(rawValue: rawKind) else { throw DecodeError.invalidKind(rawKind) }
            let length = (Int(buffer[buffer.startIndex + 1]) << 24)
                | (Int(buffer[buffer.startIndex + 2]) << 16)
                | (Int(buffer[buffer.startIndex + 3]) << 8)
                | Int(buffer[buffer.startIndex + 4])
            if length > Self.maxPayloadBytes { throw DecodeError.payloadTooLarge(length) }
            let total = 5 + length
            guard buffer.count >= total else { break }
            let start = buffer.startIndex + 5
            frames.append(Frame(kind: kind, payload: Data(buffer[start..<(start + length)])))
            buffer.removeFirst(total)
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
        for i in 0..<count {
            out[i] = Int16(bitPattern: UInt16(bytes[i * 2]) | (UInt16(bytes[i * 2 + 1]) << 8))
        }
        return out
    }
}
