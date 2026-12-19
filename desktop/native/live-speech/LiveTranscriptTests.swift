// Unit tests for the pure Swift state & framing logic of `hide-live-speech`
// (`LiveTranscript.swift`). Compiled and run on macOS with `xcrun swiftc`
// (`node desktop/scripts/macos-helpers.mjs --test`).

import Foundation

private func seg(_ text: String, _ sub: String, startMs: Int64, endMs: Int64, timed: Bool = true) -> TimedSegment {
    let range = (text as NSString).range(of: sub)
    precondition(range.location != NSNotFound, "missing substring \(sub) in \(text)")
    return TimedSegment(
        rangeLocation: range.location,
        rangeLength: range.length,
        startMs: startMs,
        endMs: endMs,
        timed: timed
    )
}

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
            expect(acc.ingestPartial("확인"), "detects silent hypothesis reset")
            expect(acc.text == "어제 머지된 PR 중에 윈도우 확인", "commits earlier segment before reset")
            acc.commitSegment()
            expect(!acc.ingestPartial("안 된 거"), "fresh segment after commit")
            expect(acc.text == "어제 머지된 PR 중에 윈도우 확인 안 된 거", "joins committed + live")
            var revision = TranscriptAccumulator()
            revision.ingestPartial("hello world today is good")
            expect(!revision.ingestPartial("hello world"), "shared prefix revision is not a reset")
            expect(revision.text == "hello world", "replaces revised segment")
            acc.reset()
            expect(acc.text.isEmpty, "reset clears both committed and live")
        }

        // 2. Circular AudioRingBuffer: wrap-around, exact startMs, discard, cap, and scrub on clear.
        do {
            var ring = AudioRingBuffer(maxSamples: 16_000 * 2, maxReplaySamples: 16_000)
            expect(ring.append(Array(repeating: Int16(1), count: 16_000)) == 1000, "1s appended")
            expect(ring.append(Array(repeating: Int16(2), count: 16_000)) == 2000, "2s appended")
            expect(ring.append(Array(repeating: Int16(3), count: 8_000)) == 2500, "2.5s wrapped")
            expect(ring.append(Array(repeating: Int16(4), count: 8_000)) == 3000, "3.0s wrapped")
            expect(ring.headSample == 16_000 && ring.tailSample == 48_000, "ring dropped oldest second past cap")

            let crossWrap = ring.slice(fromMs: 2250)
            expect(crossWrap.startMs == 2250, "slice reports exact startMs")
            expect(crossWrap.samples.count == 12_000, "slice spans wrapped boundary (750ms)")
            expect(crossWrap.samples.prefix(4_000).allSatisfy { $0 == 3 }, "first part before wrap matches")
            expect(crossWrap.samples.dropFirst(4_000).allSatisfy { $0 == 4 }, "second part after wrap matches")

            let clamped = ring.slice(fromMs: 0)
            expect(clamped.startMs == 2000 && clamped.samples.count == 16_000, "slice clamps to maxReplaySamples with matching startMs")

            ring.discard(beforeMs: 2500)
            expect(ring.headSample == 40_000 && ring.tailSample == 48_000, "discard advances head without shifting tail")
            let afterDiscard = ring.slice(fromMs: 2000)
            expect(afterDiscard.startMs == 2500 && afterDiscard.samples.count == 8_000 && afterDiscard.samples.allSatisfy { $0 == 4 }, "slice after discard starts at new head")

            expect(ring.append(Array(repeating: Int16(9), count: 16_000 * 3)) == 6000, "oversized chunk appends")
            let afterBig = ring.slice(fromMs: 5000)
            expect(afterBig.startMs == 5000 && afterBig.samples.count == 16_000 && afterBig.samples.allSatisfy { $0 == 9 }, "oversized chunk kept latest samples")

            ring.clear()
            expect(ring.totalMs == 0 && ring.slice(fromMs: 0).samples.isEmpty, "clear resets buffer and timeline")
        }

        // 3. Lagged confirm handoff (~520 ms Apple lag): cuts strictly by Apple word timings + replay offset, never doubling confirmed words.
        do {
            var acc = TranscriptAccumulator()
            var ring = AudioRingBuffer()
            // Phrase 0 spans 0..1400ms (tagged 10), silence 1400..1500ms, Phrase 1 spans 1500..2500ms (tagged 20).
            ring.append(Array(repeating: Int16(10), count: 16_000 * 14 / 10))
            ring.append(Array(repeating: Int16(0), count: 1600))
            ring.append(Array(repeating: Int16(20), count: 16_000))

            // Apple lagged ~520 ms: at fed=1400ms it hadn't seen "PR 중에" yet; at fed=2500ms it delivers real timings for A+B.
            let full = "어제 머지된 PR 중에 윈도우에서 확인"
            acc.ingestPartial(
                full,
                originMs: 0,
                segments: [
                    seg(full, "어제", startMs: 120, endMs: 420),
                    seg(full, "머지된", startMs: 450, endMs: 820),
                    seg(full, "PR", startMs: 860, endMs: 1080),
                    seg(full, "중에", startMs: 1100, endMs: 1380),
                    seg(full, "윈도우에서", startMs: 1520, endMs: 1960),
                    seg(full, "확인", startMs: 1980, endMs: 2240),
                ]
            )
            expect(acc.provisionalTail(afterMs: 1400) == "윈도우에서 확인", "real word timings drop phrase 0 tail even with ~520ms lag")

            // Replay starts at 1400ms (zero phrase-0 samples) and carries replay originMs = 1400 for the next confirm.
            ring.discard(beforeMs: 1400)
            let replay = ring.slice(fromMs: 1400)
            expect(replay.startMs == 1400 && replay.samples.count == 17_600 && !replay.samples.contains(10), "replay holds only post-1400ms audio")

            // Next task's segment timestamps are offset by replay.startMs (1400ms):
            // "윈도우에서" at task-relative 120..580 (= session 1520..1980), "확인" at task-relative 1200..1600 (= session 2600..3000).
            acc.reset()
            let phraseBC = "윈도우에서 확인"
            acc.ingestPartial(
                phraseBC,
                originMs: replay.startMs,
                segments: [
                    seg(phraseBC, "윈도우에서", startMs: replay.startMs + 120, endMs: replay.startMs + 580),
                    seg(phraseBC, "확인", startMs: replay.startMs + 1200, endMs: replay.startMs + 1600),
                ]
            )
            expect(acc.provisionalTail(afterMs: 2400) == "확인", "second confirm applies replay origin offset accurately")

            // Slight trailing overrun (midpoint < endMs) is dropped so Phrase A's last word is never doubled.
            let overrunText = "어제 머지된 PR 중에 윈도우에서"
            var slightOverrun = TranscriptAccumulator()
            slightOverrun.ingestPartial(overrunText, originMs: 0, segments: [
                seg(overrunText, "중에", startMs: 1050, endMs: 1440),
                seg(overrunText, "윈도우에서", startMs: 1520, endMs: 1960),
            ])
            expect(slightOverrun.provisionalTail(afterMs: 1400) == "윈도우에서", "word with midpoint before endMs is dropped")

            // Synthetic 10 ms interim placeholder timings (timed == false) never emit a guessed tail.
            var interimOnly = TranscriptAccumulator()
            interimOnly.ingestPartial(full, originMs: 0, segments: [
                seg(full, "어제", startMs: 0, endMs: 10, timed: false),
                seg(full, "중에", startMs: 30, endMs: 40, timed: false),
                seg(full, "윈도우에서", startMs: 40, endMs: 50, timed: false),
            ])
            expect(interimOnly.provisionalTail(afterMs: 1400).isEmpty, "interim 10ms placeholder timings never double confirmed words")

            // Post-pause task whose originMs >= endMs keeps its words while dropping pre-endMs committed text.
            var postRotation = TranscriptAccumulator()
            postRotation.ingestPartial("어제 머지된 PR 중에", originMs: 0, segments: [seg("어제 머지된 PR 중에", "중에", startMs: 1100, endMs: 1380)])
            postRotation.commitSegment()
            postRotation.ingestPartial("윈도우에서", originMs: 1500, segments: [seg("윈도우에서", "윈도우에서", startMs: 1500, endMs: 1510, timed: false)])
            expect(postRotation.provisionalTail(afterMs: 1400) == "윈도우에서", "task started after endMs keeps its words")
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

        // 5. LocaleResolver: strictly on-device, resolves from system availableLocales, never crosses zh scripts.
        do {
            let available = ["ko-KR", "en-US", "en-GB", "zh-TW", "ja-JP"]
            let installed: Set<String> = ["ko-KR", "en-US", "zh-TW"]
            expect(LocaleResolver.resolve("ko-KR", availableLocales: available, supportsOnDevice: installed.contains) == "ko-KR", "exact match")
            expect(LocaleResolver.resolve("en-AU", availableLocales: available, supportsOnDevice: installed.contains) == "en-US", "same-language fallback from system locales")
            expect(LocaleResolver.resolve("ja-JP", availableLocales: available, supportsOnDevice: installed.contains) == nil, "nil when no on-device model")
            expect(LocaleResolver.resolve("zh-CN", availableLocales: available, supportsOnDevice: installed.contains) == nil, "never falls back from zh-CN to zh-TW")
        }

        // 6. StdinFrameDecoder & decodePcm16LE: handles split writes, multiple frames, and rejects oversized payloads.
        do {
            var decoder = StdinFrameDecoder()
            let cmd = "{\"op\":\"stop\"}".data(using: .utf8)!
            let pcm = Data([0x00, 0x80, 0xff, 0x7f, 0x01, 0x00])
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

        if failures > 0 {
            fputs("FAILED: \(failures) of \(checks) checks failed\n", stderr)
            exit(1)
        }
        print("ok LiveTranscriptTests (\(checks) checks)")
    }
}
