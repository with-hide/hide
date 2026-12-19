// macOS on-device live-speech helper (docs/ui-behavior/voice-input.md):
// receives the window's 16 kHz PCM16 dictation frames on stdin and streams
// live partial words from Apple's on-device SFSpeechRecognizer on stdout as
// JSON lines. Runs strictly on-device (`requiresOnDeviceRecognition = true`);
// never sends audio to Apple's servers and never logs spoken words.

import AVFoundation
import Foundation
import Speech

private struct Command: Decodable {
    let op: String
    let session: String?
    let language: String?
    let endMs: Int64?
    let epoch: Int?
    let noPrompt: Bool?
}

private func emit(_ fields: [String: Any]) {
    guard let data = try? JSONSerialization.data(withJSONObject: fields, options: [.sortedKeys]),
          var line = String(data: data, encoding: .utf8) else { return }
    line.append("\n")
    if let bytes = line.data(using: .utf8) { FileHandle.standardOutput.write(bytes) }
}

private func logErr(_ message: String) {
    if let bytes = ("live-speech: \(message)\n").data(using: .utf8) { FileHandle.standardError.write(bytes) }
}

private let pcmFormat = AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1)!

private func makePcmBuffer(_ samples: [Int16]) -> AVAudioPCMBuffer? {
    guard !samples.isEmpty else { return nil }
    let count = AVAudioFrameCount(samples.count)
    guard let buffer = AVAudioPCMBuffer(pcmFormat: pcmFormat, frameCapacity: count),
          let dst = buffer.floatChannelData?[0] else { return nil }
    buffer.frameLength = count
    let scale: Float = 1.0 / 32768.0
    for i in 0..<samples.count { dst[i] = Float(samples[i]) * scale }
    return buffer
}

/// Drives one live-speech session at a time on the main queue.
private final class LiveSpeechController {
    private static let maxSessionSeconds: TimeInterval = 150
    private static let maxAudioMs: Int64 = 150_000

    private var recognizers: [String: SFSpeechRecognizer] = [:]
    private var prewarmTask: SFSpeechRecognitionTask?
    private var activeSession: String?
    private var activeRecognizer: SFSpeechRecognizer?
    private var activeRequest: SFSpeechAudioBufferRecognitionRequest?
    private var activeTask: SFSpeechRecognitionTask?
    private var taskGeneration = 0
    private var taskStartedAt = Date()
    private var taskOriginMs: Int64 = 0
    private var taskWrote = false
    private var authorizing = false
    private var pendingConfirmedEndMs: Int64 = 0
    private var readySent = false
    private var currentEpoch = 0

    private var accumulator = TranscriptAccumulator()
    private var ring = AudioRingBuffer()
    private var runs = RunTracker()
    private var lastEmitted = ""
    private var deadlineTimer: Timer?

    func handleCommand(_ cmd: Command) {
        switch cmd.op {
        case "start":
            guard let session = cmd.session, !session.isEmpty, session.count <= 64 else { return }
            start(session: session, language: cmd.language ?? Locale.current.identifier, noPrompt: cmd.noPrompt ?? false)
        case "confirm":
            guard let session = cmd.session, session == activeSession else { return }
            confirm(endMs: cmd.endMs, epoch: cmd.epoch)
        case "reset":
            guard let session = cmd.session, session == activeSession else { return }
            resetCurrent(epoch: cmd.epoch)
        case "prewarm":
            prewarm(language: cmd.language ?? Locale.current.identifier)
        case "stop":
            if cmd.session == nil || cmd.session == activeSession { stopCurrent() }
        case "quit":
            stopCurrent()
            exit(0)
        default:
            logErr("unknown op \(cmd.op)")
        }
    }

    func handleAudio(_ payload: Data) {
        guard let session = activeSession else { return }
        let samples = decodePcm16LE(payload)
        guard !samples.isEmpty else { return }
        if ring.append(samples) >= Self.maxAudioMs {
            failSession(session: session, reason: "failed")
            return
        }
        if !authorizing, let buffer = makePcmBuffer(samples) {
            activeRequest?.append(buffer)
        }
    }

    private func start(session: String, language: String, noPrompt: Bool) {
        stopCurrent()
        activeSession = session
        runs.reset()
        scheduleDeadline(session: session)

        switch SFSpeechRecognizer.authorizationStatus() {
        case .authorized:
            beginRecognition(session: session, language: language, replayFromMs: 0)
        case .denied, .restricted:
            failSession(session: session, reason: "permission_denied")
        case .notDetermined:
            let hasUsage = Bundle.main.object(forInfoDictionaryKey: "NSSpeechRecognitionUsageDescription") != nil
            if noPrompt || !hasUsage {
                if !hasUsage { logErr("NSSpeechRecognitionUsageDescription missing from bundle; skipping prompt") }
                failSession(session: session, reason: "permission_not_determined")
                return
            }
            authorizing = true
            SFSpeechRecognizer.requestAuthorization { [weak self] answer in
                DispatchQueue.main.async {
                    guard let self, self.activeSession == session else { return }
                    self.authorizing = false
                    if answer == .authorized {
                        self.beginRecognition(session: session, language: language, replayFromMs: self.pendingConfirmedEndMs)
                    } else {
                        self.failSession(session: session, reason: "permission_denied")
                    }
                }
            }
        @unknown default:
            failSession(session: session, reason: "permission_denied")
        }
    }

    private func recognizerFor(_ localeId: String) -> SFSpeechRecognizer? {
        if let cached = recognizers[localeId] { return cached }
        guard let fresh = SFSpeechRecognizer(locale: Locale(identifier: localeId)) else { return nil }
        recognizers[localeId] = fresh
        return fresh
    }

    private func resolveLocale(_ language: String) -> (String, SFSpeechRecognizer)? {
        let available = SFSpeechRecognizer.supportedLocales().map { $0.identifier.replacingOccurrences(of: "_", with: "-") }
        guard let resolved = LocaleResolver.resolve(language, availableLocales: available, supportsOnDevice: {
            self.recognizerFor($0)?.supportsOnDeviceRecognition ?? false
        }), let recognizer = recognizerFor(resolved) else { return nil }
        return (resolved, recognizer)
    }

    private func prewarm(language: String) {
        guard SFSpeechRecognizer.authorizationStatus() == .authorized,
              let (_, recognizer) = resolveLocale(language) else { return }
        prewarmTask?.cancel()
        prewarmTask = nil
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = false
        request.requiresOnDeviceRecognition = true
        guard let buffer = AVAudioPCMBuffer(pcmFormat: pcmFormat, frameCapacity: 8_000) else { return }
        buffer.frameLength = 8_000
        request.append(buffer)
        request.endAudio()
        var created: SFSpeechRecognitionTask?
        created = recognizer.recognitionTask(with: request) { [weak self] result, error in
            _ = recognizer
            if result?.isFinal == true || error != nil {
                DispatchQueue.main.async { if self?.prewarmTask === created { self?.prewarmTask = nil } }
            }
        }
        prewarmTask = created
    }

    private func beginRecognition(session: String, language: String, replayFromMs: Int64) {
        guard activeSession == session else { return }
        guard let (resolved, recognizer) = resolveLocale(language) else {
            failSession(session: session, reason: "no_on_device_model")
            return
        }
        activeRecognizer = recognizer
        startTask(session: session, replayFromMs: replayFromMs)
        if activeSession == session, activeTask != nil, !readySent {
            readySent = true
            emit(["event": "ready", "session": session, "locale": resolved])
        }
    }

    private func startTask(session: String, replayFromMs: Int64?) {
        guard activeSession == session, let recognizer = activeRecognizer else { return }
        prewarmTask?.cancel()
        prewarmTask = nil
        taskGeneration += 1
        let generation = taskGeneration
        let previousTask = activeTask
        activeTask = nil
        activeRequest = nil
        previousTask?.cancel()

        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.taskHint = .dictation
        request.requiresOnDeviceRecognition = true
        if #available(macOS 13.0, *) { request.addsPunctuation = true }
        activeRequest = request
        taskStartedAt = Date()
        taskWrote = false

        if let fromMs = replayFromMs {
            let sliced = ring.slice(fromMs: fromMs)
            taskOriginMs = sliced.startMs
            if let buffer = makePcmBuffer(sliced.samples) { request.append(buffer) }
        } else {
            taskOriginMs = ring.totalMs
        }

        activeTask = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async {
                guard let self, self.activeSession == session, self.taskGeneration == generation else { return }
                self.handleResult(session: session, result: result, error: error)
            }
        }
        if activeTask == nil { failSession(session: session, reason: "failed") }
    }

    private func handleResult(session: String, result: SFSpeechRecognitionResult?, error: Error?) {
        if let result {
            let text = result.bestTranscription.formattedString
            if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                taskWrote = true
                let segments = result.bestTranscription.segments.map { seg in
                    TimedSegment(
                        rangeLocation: seg.substringRange.location,
                        rangeLength: seg.substringRange.length,
                        startMs: taskOriginMs + Int64((seg.timestamp * 1000.0).rounded()),
                        endMs: taskOriginMs + Int64(((seg.timestamp + seg.duration) * 1000.0).rounded()),
                        timed: TimedSegment.isRealTiming(durationSeconds: seg.duration)
                    )
                }
                accumulator.ingestPartial(text, originMs: taskOriginMs, segments: segments)
                let combined = accumulator.text
                if combined != lastEmitted {
                    lastEmitted = combined
                    emit(["event": "partial", "session": session, "text": combined, "epoch": currentEpoch])
                }
            }
            if result.isFinal {
                accumulator.commitSegment()
                switch runs.taskEnded(error: nil, wrote: taskWrote, seconds: Date().timeIntervalSince(taskStartedAt)) {
                case .rotate: startTask(session: session, replayFromMs: nil)
                case .stop(let reason): failSession(session: session, reason: reason)
                }
                return
            }
        }
        if let error {
            let ns = error as NSError
            logErr("task ended domain=\(ns.domain) code=\(ns.code) wrote=\(taskWrote)")
            accumulator.commitSegment()
            switch runs.taskEnded(error: (ns.domain, ns.code), wrote: taskWrote, seconds: Date().timeIntervalSince(taskStartedAt)) {
            case .rotate: startTask(session: session, replayFromMs: nil)
            case .stop(let reason): failSession(session: session, reason: reason)
            }
        }
    }

    private func confirm(endMs: Int64?, epoch: Int?) {
        guard let session = activeSession else { return }
        currentEpoch = (epoch ?? 0) > currentEpoch ? epoch! : currentEpoch + 1
        if authorizing {
            pendingConfirmedEndMs = max(pendingConfirmedEndMs, endMs ?? ring.totalMs)
            ring.discard(beforeMs: pendingConfirmedEndMs)
            return
        }
        guard activeRecognizer != nil else { return }
        let provisional = endMs.map { accumulator.provisionalTail(afterMs: $0) } ?? ""
        ring.discard(beforeMs: endMs ?? ring.totalMs)
        accumulator.reset()
        runs.reset()
        lastEmitted = provisional
        if !provisional.isEmpty {
            emit(["event": "partial", "session": session, "text": provisional, "epoch": currentEpoch])
        }
        startTask(session: session, replayFromMs: endMs)
    }

    private func resetCurrent(epoch: Int?) {
        guard let session = activeSession else { return }
        currentEpoch = (epoch ?? 0) > currentEpoch ? epoch! : currentEpoch + 1
        if authorizing {
            pendingConfirmedEndMs = max(pendingConfirmedEndMs, ring.totalMs)
            ring.discard(beforeMs: pendingConfirmedEndMs)
            return
        }
        guard activeRecognizer != nil else { return }
        ring.discard(beforeMs: ring.totalMs)
        accumulator.reset()
        runs.reset()
        lastEmitted = ""
        startTask(session: session, replayFromMs: nil)
    }

    private func failSession(session: String, reason: String) {
        stopCurrent()
        emit(["event": "unavailable", "session": session, "reason": reason])
    }

    private func stopCurrent() {
        deadlineTimer?.invalidate()
        deadlineTimer = nil
        taskGeneration += 1
        let task = activeTask
        activeTask = nil
        activeRequest = nil
        task?.cancel()
        activeSession = nil
        activeRecognizer = nil
        authorizing = false
        pendingConfirmedEndMs = 0
        readySent = false
        currentEpoch = 0
        taskOriginMs = 0
        accumulator.reset()
        ring.clear()
        runs.reset()
        lastEmitted = ""
    }

    private func scheduleDeadline(session: String) {
        deadlineTimer?.invalidate()
        deadlineTimer = Timer.scheduledTimer(withTimeInterval: Self.maxSessionSeconds, repeats: false) { [weak self] _ in
            guard let self, self.activeSession == session else { return }
            self.failSession(session: session, reason: "failed")
        }
    }
}

/// Bounds queued PCM16 audio blocks between the stdin reader thread and the
/// main queue (200 frames ≈ 2 s at 10 ms framing); command frames bypass it.
private final class PendingAudioGate {
    private let lock = NSLock()
    private var queued = 0
    func tryAcquire() -> Bool {
        lock.lock(); defer { lock.unlock() }
        guard queued < 200 else { return false }
        queued += 1
        return true
    }
    func release() {
        lock.lock(); queued = max(0, queued - 1); lock.unlock()
    }
}

setbuf(stdout, nil)
private let controller = LiveSpeechController()
private let audioGate = PendingAudioGate()

DispatchQueue.global(qos: .userInitiated).async {
    var decoder = StdinFrameDecoder()
    let stdinFd = FileHandle.standardInput.fileDescriptor
    var chunk = [UInt8](repeating: 0, count: 16_384)
    let quit = Command(op: "quit", session: nil, language: nil, endMs: nil, epoch: nil, noPrompt: nil)
    while true {
        let count = read(stdinFd, &chunk, chunk.count)
        if count <= 0 {
            DispatchQueue.main.async { controller.handleCommand(quit) }
            return
        }
        guard let frames = try? decoder.push(Data(bytes: chunk, count: count)) else {
            logErr("stdin framing error")
            DispatchQueue.main.async { controller.handleCommand(quit) }
            return
        }
        for frame in frames {
            switch frame.kind {
            case .command:
                if let cmd = try? JSONDecoder().decode(Command.self, from: frame.payload) {
                    DispatchQueue.main.async { controller.handleCommand(cmd) }
                }
            case .audio:
                guard audioGate.tryAcquire() else { continue }
                let payload = frame.payload
                DispatchQueue.main.async {
                    defer { audioGate.release() }
                    controller.handleAudio(payload)
                }
            }
        }
    }
}

RunLoop.main.run()
