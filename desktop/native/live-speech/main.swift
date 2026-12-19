// macOS on-device live-speech helper (docs/ui-behavior/voice-input.md):
// receives the window's 16 kHz PCM16 dictation frames on stdin and streams
// live partial words from Apple's on-device SFSpeechRecognizer on stdout as
// JSON lines. Runs strictly on-device (`requiresOnDeviceRecognition = true`):
// where the Mac has no on-device model for the language or permission is not
// granted, it reports `unavailable` and never sends audio to Apple's servers.
//
// Embedded inside Contents/MacOS/hide-live-speech with the app's identifier
// and NSSpeechRecognitionUsageDescription (desktop/scripts/package.mjs), and
// compiled into desktop/dist/hide-live-speech for unpackaged dev/e2e runs
// (desktop/scripts/build.mjs). Never logs spoken words.

import AVFoundation
import Foundation
import Speech

private struct Command: Decodable {
    let op: String
    let session: String?
    let language: String?
    let endMs: Int64?
    let noPrompt: Bool?
}

/// Serializes JSON events to stdout, one line per event, flushed immediately.
private func emit(_ fields: [String: Any]) {
    guard let data = try? JSONSerialization.data(withJSONObject: fields, options: [.sortedKeys]),
          var line = String(data: data, encoding: .utf8) else { return }
    line.append("\n")
    if let bytes = line.data(using: .utf8) {
        FileHandle.standardOutput.write(bytes)
    }
}

/// Logs diagnostic metadata (never spoken words) to stderr.
private func logErr(_ message: String) {
    if let bytes = ("live-speech: \(message)\n").data(using: .utf8) {
        FileHandle.standardError.write(bytes)
    }
}

/// Thread-safe holder for the active recognition request so audio buffers can
/// be appended immediately without blocking the main run loop.
private final class AudioFeed {
    private let lock = NSLock()
    private var request: SFSpeechAudioBufferRecognitionRequest?

    func set(_ next: SFSpeechAudioBufferRecognitionRequest?) {
        lock.lock()
        request = next
        lock.unlock()
    }

    func append(_ buffer: AVAudioPCMBuffer) {
        lock.lock()
        let current = request
        lock.unlock()
        current?.append(buffer)
    }

    func endAudio() {
        lock.lock()
        let current = request
        lock.unlock()
        current?.endAudio()
    }
}

/// Converts 16 kHz mono Int16 samples into an AVAudioPCMBuffer (Float32, 16 kHz,
/// mono) for `SFSpeechAudioBufferRecognitionRequest.append`.
private let pcmFormat = AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1)!

private func makePcmBuffer(_ samples: [Int16]) -> AVAudioPCMBuffer? {
    guard !samples.isEmpty else { return nil }
    let count = AVAudioFrameCount(samples.count)
    guard let buffer = AVAudioPCMBuffer(pcmFormat: pcmFormat, frameCapacity: count) else { return nil }
    buffer.frameLength = count
    guard let dst = buffer.floatChannelData?[0] else { return nil }
    let scale: Float = 1.0 / 32768.0
    for index in 0..<samples.count {
        dst[index] = Float(samples[index]) * scale
    }
    return buffer
}

/// Drives one live-speech session at a time on the main queue.
private final class LiveSpeechController {
    /// Safety bound matching hide-voice's 2.5 minute wall-clock cap.
    private static let maxSessionSeconds: TimeInterval = 150
    /// Hard audio-length bound (2.5 minutes at 16 kHz).
    private static let maxAudioMs: Int64 = 150_000

    private let feed = AudioFeed()
    /// Recognizers cached per locale so subsequent sessions and rotations skip
    /// recognizer construction overhead.
    private var recognizers: [String: SFSpeechRecognizer] = [:]

    private var activeSession: String?
    private var activeRecognizer: SFSpeechRecognizer?
    private var activeTask: SFSpeechRecognitionTask?
    private var taskGeneration = 0
    private var taskStartedAt = Date()
    private var taskWrote = false
    private var authorizing = false
    private var readySent = false

    private var accumulator = TranscriptAccumulator()
    private var ring = AudioRingBuffer()
    private var snapshots = LiveSnapshots()
    private var runs = RunTracker()
    private var lastEmitted = ""
    private var deadlineTimer: Timer?

    func handleCommand(_ cmd: Command) {
        switch cmd.op {
        case "start":
            guard let session = cmd.session, !session.isEmpty, session.count <= 64 else { return }
            let language = cmd.language ?? Locale.current.identifier
            start(session: session, language: language, noPrompt: cmd.noPrompt ?? false)
        case "confirm":
            guard let session = cmd.session, session == activeSession else { return }
            confirm(endMs: cmd.endMs)
        case "reset":
            guard let session = cmd.session, session == activeSession else { return }
            resetCurrent()
        case "prewarm":
            let language = cmd.language ?? Locale.current.identifier
            prewarm(language: language)
        case "stop":
            if cmd.session == nil || cmd.session == activeSession {
                stopCurrent()
            }
        case "quit":
            stopCurrent()
            exit(0)
        default:
            logErr("unknown op \(cmd.op)")
        }
    }

    func handleAudio(_ payload: Data) {
        guard activeSession != nil else { return }
        let samples = decodePcm16LE(payload)
        guard !samples.isEmpty else { return }
        let totalMs = ring.append(samples)
        if totalMs >= Self.maxAudioMs {
            stopCurrent()
            return
        }
        if !authorizing, let buffer = makePcmBuffer(samples) {
            feed.append(buffer)
        }
    }

    private func start(session: String, language: String, noPrompt: Bool) {
        stopCurrent()
        activeSession = session
        lastEmitted = ""
        runs.reset()
        scheduleDeadline(session: session)

        let status = SFSpeechRecognizer.authorizationStatus()
        switch status {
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
                        self.beginRecognition(session: session, language: language, replayFromMs: 0)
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

    private func prewarm(language: String) {
        guard SFSpeechRecognizer.authorizationStatus() == .authorized else { return }
        guard let resolved = LocaleResolver.resolve(language, supportsOnDevice: { id in
            guard let rec = self.recognizerFor(id) else { return false }
            return rec.supportsOnDeviceRecognition
        }), let recognizer = recognizerFor(resolved) else { return }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = false
        request.requiresOnDeviceRecognition = true
        guard let buffer = AVAudioPCMBuffer(pcmFormat: pcmFormat, frameCapacity: 8_000) else { return }
        buffer.frameLength = 8_000
        request.append(buffer)
        request.endAudio()
        recognizer.recognitionTask(with: request) { _, _ in
            _ = recognizer
        }
    }

    private func beginRecognition(session: String, language: String, replayFromMs: Int64) {
        guard activeSession == session else { return }
        guard let resolved = LocaleResolver.resolve(language, supportsOnDevice: { id in
            guard let rec = self.recognizerFor(id) else { return false }
            return rec.supportsOnDeviceRecognition
        }), let recognizer = recognizerFor(resolved) else {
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

    private func makeRequest() -> SFSpeechAudioBufferRecognitionRequest {
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.taskHint = .dictation
        // Strictly on-device: never send audio to Apple's servers.
        request.requiresOnDeviceRecognition = true
        if #available(macOS 13.0, *) {
            request.addsPunctuation = true
        }
        return request
    }

    private func startTask(session: String, replayFromMs: Int64?) {
        guard activeSession == session, let recognizer = activeRecognizer else { return }
        taskGeneration += 1
        let generation = taskGeneration
        let previousTask = activeTask
        activeTask = nil
        feed.set(nil)
        previousTask?.cancel()

        let request = makeRequest()
        feed.set(request)
        taskStartedAt = Date()
        taskWrote = false

        if let fromMs = replayFromMs {
            let buffered = ring.slice(fromMs: fromMs)
            if let buffer = makePcmBuffer(buffered) {
                request.append(buffer)
            }
        }

        activeTask = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async {
                guard let self, self.activeSession == session, self.taskGeneration == generation else { return }
                self.handleResult(session: session, result: result, error: error)
            }
        }
        if activeTask == nil {
            failSession(session: session, reason: "failed")
        }
    }

    private func handleResult(session: String, result: SFSpeechRecognitionResult?, error: Error?) {
        if let result {
            let text = result.bestTranscription.formattedString
            if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                taskWrote = true
                accumulator.ingestPartial(text)
                let combined = accumulator.text
                snapshots.record(audioMs: ring.totalMs, text: combined)
                if combined != lastEmitted {
                    lastEmitted = combined
                    emit(["event": "partial", "session": session, "text": combined])
                }
            }
            if result.isFinal {
                // Mid-session final after a pause: commit live prefix and
                // rotate to a fresh task so long dictations keep streaming.
                accumulator.commitSegment()
                let elapsed = Date().timeIntervalSince(taskStartedAt)
                switch runs.taskEnded(error: nil, wrote: taskWrote, seconds: elapsed) {
                case .rotate:
                    startTask(session: session, replayFromMs: nil)
                case .stop(let reason):
                    failSession(session: session, reason: reason)
                }
                return
            }
        }
        if let error {
            let ns = error as NSError
            let elapsed = Date().timeIntervalSince(taskStartedAt)
            logErr("task ended domain=\(ns.domain) code=\(ns.code) wrote=\(taskWrote)")
            accumulator.commitSegment()
            switch runs.taskEnded(error: (ns.domain, ns.code), wrote: taskWrote, seconds: elapsed) {
            case .rotate:
                startTask(session: session, replayFromMs: nil)
            case .stop(let reason):
                failSession(session: session, reason: reason)
            }
        }
    }

    private func confirm(endMs: Int64?) {
        guard let session = activeSession, activeRecognizer != nil, !authorizing else { return }
        let provisional: String
        if let endMs {
            provisional = snapshots.provisionalTail(currentText: accumulator.text, endMs: endMs, totalMs: ring.totalMs)
            ring.discard(beforeMs: endMs)
        } else {
            provisional = ""
            ring.discard(beforeMs: ring.totalMs)
        }
        accumulator.reset()
        snapshots.clear()
        runs.reset()
        lastEmitted = provisional
        if !provisional.isEmpty {
            emit(["event": "partial", "session": session, "text": provisional])
        }
        startTask(session: session, replayFromMs: endMs)
    }

    private func resetCurrent() {
        guard let session = activeSession, activeRecognizer != nil, !authorizing else { return }
        ring.discard(beforeMs: ring.totalMs)
        accumulator.reset()
        snapshots.clear()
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
        feed.set(nil)
        task?.cancel()
        activeSession = nil
        activeRecognizer = nil
        authorizing = false
        readySent = false
        accumulator.reset()
        ring.clear()
        snapshots.clear()
        runs.reset()
        lastEmitted = ""
    }

    private func scheduleDeadline(session: String) {
        deadlineTimer?.invalidate()
        deadlineTimer = Timer.scheduledTimer(withTimeInterval: Self.maxSessionSeconds, repeats: false) { [weak self] _ in
            guard let self, self.activeSession == session else { return }
            self.stopCurrent()
        }
    }
}

// MARK: - Entry point

setbuf(stdout, nil)
private let controller = LiveSpeechController()

DispatchQueue.global(qos: .userInitiated).async {
    var decoder = StdinFrameDecoder()
    let stdinFd = FileHandle.standardInput.fileDescriptor
    var chunk = [UInt8](repeating: 0, count: 16_384)
    while true {
        let count = read(stdinFd, &chunk, chunk.count)
        if count <= 0 {
            DispatchQueue.main.async {
                controller.handleCommand(Command(op: "quit", session: nil, language: nil, endMs: nil, noPrompt: nil))
            }
            return
        }
        let data = Data(bytes: chunk, count: count)
        let frames: [StdinFrameDecoder.Frame]
        do {
            frames = try decoder.push(data)
        } catch {
            logErr("stdin framing error: \(error)")
            DispatchQueue.main.async {
                controller.handleCommand(Command(op: "quit", session: nil, language: nil, endMs: nil, noPrompt: nil))
            }
            return
        }
        for frame in frames {
            switch frame.kind {
            case .command:
                guard let cmd = try? JSONDecoder().decode(Command.self, from: frame.payload) else {
                    logErr("invalid command JSON")
                    continue
                }
                DispatchQueue.main.async {
                    controller.handleCommand(cmd)
                }
            case .audio:
                DispatchQueue.main.async {
                    controller.handleAudio(frame.payload)
                }
            }
        }
    }
}

RunLoop.main.run()
