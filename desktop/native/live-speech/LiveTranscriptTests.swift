// Unit tests for the pure Swift state & framing logic of `hide-live-speech`
// (`LiveTranscript.swift`). Compiled and run on macOS with `xcrun swiftc`.

import Foundation

@main
struct LiveTranscriptTests {
    static var failures = 0
    static var checks = 0

    static func expect(_ condition: Bool, _ message: String, line: Int = #line) {
        checks += 1
        if !condition {
            failures += 1
            fputs("FAIL line \(line): \(message)\n", stderr)
        }
    }

    static func main() {
        // 1. TranscriptAccumulator: preserves long dictations across silent resets & pauses.
        do {
            var acc = TranscriptAccumulator()
            expect(!acc.ingestPartial("어제 머지된 PR 중에"), "initial partial is not a reset")
            expect(acc.text == "어제 머지된 PR 중에", "keeps initial text")
            expect(!acc.ingestPartial("어제 머지된 PR 중에 윈도우"), "extension is not a reset")
            expect(acc.text == "어제 머지된 PR 중에 윈도우", "revises current segment")
            // Silent recognizer reset: much shorter with different prefix.
            expect(acc.ingestPartial("확인"), "detects silent hypothesis reset")
            expect(acc.text == "어제 머지된 PR 중에 윈도우 확인", "commits earlier segment before reset")
            // Mid-session isFinal commits and keeps going.
            acc.commitSegment()
            expect(!acc.ingestPartial("안 된 거"), "fresh segment after commit")
            expect(acc.text == "어제 머지된 PR 중에 윈도우 확인 안 된 거", "joins committed + live")
            // Ordinary small shortening with shared prefix is NOT a reset.
            var revision = TranscriptAccumulator()
            revision.ingestPartial("hello world today is good")
            expect(!revision.ingestPartial("hello world"), "shared prefix revision is not a reset")
            expect(revision.text == "hello world", "replaces revised segment")
            acc.reset()
            expect(acc.text.isEmpty, "reset clears both committed and live")
        }

        // 2. AudioRingBuffer: cumulative offsets, slice replay, discard, and capacity cap.
        do {
            var ring = AudioRingBuffer(maxSamples: 16_000 * 2, maxReplaySamples: 16_000)
            expect(ring.append(Array(repeating: Int16(1), count: 16_000)) == 1000, "1s appended")
            expect(ring.append(Array(repeating: Int16(2), count: 16_000)) == 2000, "2s appended")
            expect(ring.append(Array(repeating: Int16(3), count: 16_000)) == 3000, "3s appended")
            expect(ring.headSample == 16_000 && ring.tailSample == 48_000, "ring dropped oldest second past cap")
            let tail = ring.slice(fromMs: 2500)
            expect(tail.count == 8000 && tail.allSatisfy { $0 == 3 }, "slice returns exact tail from 2500ms")
            let clamped = ring.slice(fromMs: 0)
            expect(clamped.count == 16_000 && clamped.allSatisfy { $0 == 3 }, "slice clamps to maxReplaySamples")
            ring.discard(beforeMs: 2500)
            expect(ring.headSample == 40_000 && ring.tailSample == 48_000, "discard advances head without shifting tail")
            ring.clear()
            expect(ring.totalMs == 0 && ring.slice(fromMs: 0).isEmpty, "clear resets buffer and timeline")
        }

        // 3. LiveSnapshots: provisional tail strips confirmed prefix only when speech extended past endMs.
        do {
            var snaps = LiveSnapshots()
            snaps.record(audioMs: 1200, text: "어제 머지된 PR 중에")
            snaps.record(audioMs: 2100, text: "어제 머지된 PR 중에 윈도우에서")
            expect(
                snaps.provisionalTail(currentText: "어제 머지된 PR 중에 윈도우에서", endMs: 1500, totalMs: 2100) == "윈도우에서",
                "extracts unconfirmed tail when totalMs - endMs > 300"
            )
            expect(
                snaps.provisionalTail(currentText: "어제 머지된 PR 중에 윈도우에서", endMs: 1900, totalMs: 2100).isEmpty,
                "skips provisional tail when gap is short"
            )
            expect(
                snaps.provisionalTail(currentText: "완전히 다른 문장", endMs: 1500, totalMs: 2100).isEmpty,
                "returns empty when text does not share prefix"
            )
        }

        // 4. RunTracker: rotates across pauses and quiet ends, stops on spin or real failure.
        do {
            var tracker = RunTracker()
            expect(tracker.taskEnded(error: nil, wrote: true, seconds: 5.0) == .rotate, "rotates on normal mid-session final")
            expect(tracker.taskEnded(error: ("kAFAssistantErrorDomain", 1110), wrote: false, seconds: 2.0) == .rotate, "rotates on slow no-speech pause")
            expect(tracker.taskEnded(error: ("kAFAssistantErrorDomain", 203), wrote: false, seconds: 0.2) == .stop(reason: "failed"), "stops on real recognizer error without off-device fallback")
            tracker.reset()
            for i in 1..<RunTracker.quickRunsMax {
                expect(tracker.taskEnded(error: ("kAFAssistantErrorDomain", 1110), wrote: false, seconds: 0.1) == .rotate, "allows quick run \(i)")
            }
            expect(tracker.taskEnded(error: ("kAFAssistantErrorDomain", 1110), wrote: false, seconds: 0.1) == .stop(reason: "failed"), "stops spinning after quickRunsMax empty runs")
        }

        // 5. LocaleResolver: strictly on-device, tries base default fallback, returns nil when absent.
        do {
            let installed: Set<String> = ["ko-KR", "en-US"]
            expect(LocaleResolver.resolve("ko-KR", supportsOnDevice: installed.contains) == "ko-KR", "exact match")
            expect(LocaleResolver.resolve("en-KR", supportsOnDevice: installed.contains) == "en-US", "regional fallback to base default")
            expect(LocaleResolver.resolve("ja-JP", supportsOnDevice: installed.contains) == nil, "nil when no on-device model")
            expect(LocaleResolver.resolve("zh-CN", supportsOnDevice: installed.contains) == nil, "nil for missing zh-CN")
        }

        // 6. StdinFrameDecoder & decodePcm16LE: handles split writes, multiple frames, and rejects oversized payloads.
        do {
            var decoder = StdinFrameDecoder()
            let cmd = "{\"op\":\"stop\"}".data(using: .utf8)!
            let pcm = Data([0x00, 0x80, 0xff, 0x7f, 0x01, 0x00]) // -32768, 32767, 1
            var stream = Data([1, 0, 0, 0, UInt8(cmd.count)])
            stream.append(cmd)
            stream.append(contentsOf: [2, 0, 0, 0, UInt8(pcm.count)])
            stream.append(pcm)

            let firstHalf = try! decoder.push(stream.prefix(7))
            expect(firstHalf.isEmpty, "waits for complete frame across split reads")
            let rest = try! decoder.push(stream.dropFirst(7))
            expect(rest.count == 2, "decodes both frames once bytes arrive")
            expect(rest[0] == .init(kind: .command, payload: cmd), "command payload matches")
            expect(decodePcm16LE(rest[1].payload) == [-32768, 32767, 1], "decodes Int16LE samples accurately")

            var bad = StdinFrameDecoder()
            var threw = false
            do { _ = try bad.push(Data([2, 0x00, 0x02, 0x00, 0x00])) } catch StdinFrameDecoder.DecodeError.payloadTooLarge { threw = true } catch {}
            expect(threw, "rejects payload over 64 KiB cap")
        }

        // 7. Multi-phrase confirm simulation: no samples lost and no phrase doubled across Whisper confirm lag.
        do {
            var acc = TranscriptAccumulator()
            var ring = AudioRingBuffer() // default 4s ring, 3s replay
            var snaps = LiveSnapshots()

            // Phrase 0 spans 0..1400ms (14 frames of 100ms, tagged 10).
            for frame in 1...14 {
                let ms = ring.append(Array(repeating: Int16(10), count: 1600))
                if frame == 14 {
                    acc.ingestPartial("어제 머지된 PR 중에")
                    snaps.record(audioMs: ms, text: acc.text)
                }
            }
            // User pauses 200ms then immediately begins phrase 1 (1600..2100ms, tagged 20) while Whisper transcribes phrase 0.
            ring.append(Array(repeating: Int16(0), count: 3200)) // 1400..1600ms
            for frame in 1...5 {
                let ms = ring.append(Array(repeating: Int16(20), count: 1600))
                if frame == 5 {
                    acc.ingestPartial("어제 머지된 PR 중에 윈도우에서")
                    snaps.record(audioMs: ms, text: acc.text)
                }
            }
            // Whisper confirms phrase 0 with endMs = 1500 while totalMs = 2100.
            let provisional = snaps.provisionalTail(currentText: acc.text, endMs: 1500, totalMs: ring.totalMs)
            expect(provisional == "윈도우에서", "provisional tail keeps phrase 1 without repeating phrase 0")
            ring.discard(beforeMs: 1500)
            let replay = ring.slice(fromMs: 1500)
            // 1500..1600ms is 1600 zeros, 1600..2100ms is 8000 samples of 20 -> 9600 samples total, zero phrase-0 samples.
            expect(replay.count == 9600, "replays exact 600ms tail after endMs")
            expect(replay.prefix(1600).allSatisfy { $0 == 0 }, "keeps post-confirm silence boundary")
            expect(replay.dropFirst(1600).allSatisfy { $0 == 20 }, "preserves every phrase-1 sample without dropping any")
            expect(!replay.contains(10), "replays zero phrase-0 samples so confirmed words cannot double")
            acc.reset()
            snaps.clear()
            acc.ingestPartial("윈도우에서 확인 안 된 거")
            expect(acc.text == "윈도우에서 확인 안 된 거", "fresh task continues phrase 1 cleanly with no phrase 0 prefix")
        }

        if failures > 0 {
            fputs("FAILED: \(failures) of \(checks) checks failed\n", stderr)
            exit(1)
        }
        print("ok LiveTranscriptTests (\(checks) checks)")
    }
}
