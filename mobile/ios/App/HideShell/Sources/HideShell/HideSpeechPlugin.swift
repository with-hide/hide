import AVFoundation
import Capacitor
import Speech
import UIKit
import os

/// Dictation and talk mode's voice on the phone (docs/ui-behavior/voice-input.md, On the phone): the phone's own speech
/// recognition turns the microphone into words as they are said, and the phone's own voice reads an answer aloud. No
/// sound leaves the app for the computer: the page gets words and sends them as an ordinary message.
///
/// One plugin owns both, because they share the one audio session: talk mode keeps the microphone open while the phone
/// reads, so the person can speak over it, and a voice that set its own playback category would cut the microphone.
///
/// A session (`start`) listens until `stop` (its last words come back), `cancel`, or something ends it (`ended`): it
/// sends the whole transcript so far as `heard` each time the recognizer revises it, and the sound's loudness as
/// `level`. The recognizer ends a run by itself on a pause or a limit; the session then starts the next run and keeps
/// what the last one wrote, so a session lasts until the page ends it. Recognition runs on the phone where the phone
/// can (`requiresOnDeviceRecognition`); where it cannot, Apple's server recognition hears the sound, and a phone with no
/// network says so (`offline`).
@objc(HideSpeechPlugin)
open class HideSpeechPlugin: CAPPlugin, CAPBridgedPlugin, AVSpeechSynthesizerDelegate {
    public let identifier = "HideSpeechPlugin"
    public let jsName = "HideSpeech"
    public let pluginMethods: [CAPPluginMethod] = [
        CAPPluginMethod(name: "start", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "stop", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "cancel", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "speak", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "stopSpeaking", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "voices", returnType: CAPPluginReturnPromise),
    ]

    /// How long `stop` waits for the recognizer's last words before it answers with what it has.
    static let finalWaitSeconds: TimeInterval = 3
    /// How often the loudness is sent while listening.
    static let levelInterval: TimeInterval = 0.1
    /// A session id or a language longer than this is refused: the page sends a UUID and a BCP 47 tag.
    static let maxField = 64
    /// What one `speak` may read: talk mode cuts an answer far shorter (`speechParts`).
    static let maxSpeech = 4000

    private let engine = AVAudioEngine()
    private let synthesizer = AVSpeechSynthesizer()
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    /// The session the microphone's sound goes to; nil while none listens.
    private var session: String?
    /// What the runs that ended wrote, and what the current run has written so far.
    private var committed = ""
    private var latest = ""
    /// The phone's own recognition failed before it wrote a word (its model for the language is missing): Apple's server
    /// recognition takes over for the rest of the session, and the page is told (`service`).
    private var leftDevice = false
    private var stopCall: CAPPluginCall?
    private var stopTimer: Timer?
    private var lastLevel = Date.distantPast
    private var speakCall: CAPPluginCall?
    private var observers: [NSObjectProtocol] = []
    private var fileSource: Timer?
    /// What went wrong, by its kind and code only: never a word heard.
    private let log = Logger(subsystem: "me.grab.hide.ios", category: "speech")

    open override func load() {
        synthesizer.delegate = self
        let center = NotificationCenter.default
        // The app leaving the screen ends listening and reading: the page says so too, this is its backstop.
        observers.append(center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
            self?.endAll(reason: "background")
        })
        observers.append(center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] note in
            guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt, AVAudioSession.InterruptionType(rawValue: raw) == .began else { return }
            self?.endAll(reason: "interrupted")
        })
    }

    deinit {
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
    }

    // MARK: Listening

    @objc func start(_ call: CAPPluginCall) {
        guard let id = call.getString("session"), !id.isEmpty, id.count <= Self.maxField,
              let language = call.getString("language"), !language.isEmpty, language.count <= Self.maxField else {
            call.reject("invalid_request", "invalid_request"); return
        }
        let talk = call.getBool("talk") ?? false
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            guard self.session == nil else { call.reject("busy", "busy"); return }
            // Held until the permissions are answered, so a second press is refused meanwhile.
            self.session = id
            self.authorize { refusal in
                if let refusal {
                    self.session = nil
                    call.reject(refusal, refusal)
                    return
                }
                guard self.session == id else { call.reject("cancelled", "cancelled"); return }
                if let refusal = self.begin(language: language, talk: talk) {
                    self.log.error("speech start refused: \(refusal, privacy: .public)")
                    self.teardown()
                    call.reject(refusal, refusal)
                    return
                }
                call.resolve(["onDevice": self.request?.requiresOnDeviceRecognition ?? false])
            }
        }
    }

    /// The microphone, then speech recognition: each asked once, on the person's first press. Nil when both are allowed.
    private func authorize(_ done: @escaping (String?) -> Void) {
        AVAudioSession.sharedInstance().requestRecordPermission { granted in
            DispatchQueue.main.async {
                guard granted else { done("microphone_denied"); return }
                SFSpeechRecognizer.requestAuthorization { status in
                    DispatchQueue.main.async { done(status == .authorized ? nil : "recognition_denied") }
                }
            }
        }
    }

    /// Opens the audio session and the microphone and starts the first run; the refusal's code when it cannot.
    private func begin(language: String, talk: Bool) -> String? {
        guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: language)) else { return "unavailable" }
        // Without recognition on the phone, Apple's servers do it, and they need the network.
        if !recognizer.supportsOnDeviceRecognition && !recognizer.isAvailable { return "offline" }
        self.recognizer = recognizer
        committed = ""
        latest = ""
        leftDevice = false
        do {
            try configureAudioSession()
        } catch {
            log.error("speech audio session: \((error as NSError).domain, privacy: .public) \((error as NSError).code, privacy: .public)")
            return "failed"
        }
        if Self.fileStandIn != nil { return startRun() ? startFile() : "failed" }
        let input = engine.inputNode
        // Talk mode reads aloud while it listens: the input's echo cancellation keeps the reading out of the microphone.
        if talk { try? input.setVoiceProcessingEnabled(true) }
        let format = input.outputFormat(forBus: 0)
        guard format.channelCount > 0, format.sampleRate > 0 else { return "microphone_missing" }
        guard startRun() else { return "failed" }
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
            self?.request?.append(buffer)
            self?.measure(buffer)
        }
        engine.prepare()
        do {
            try engine.start()
        } catch {
            return "microphone_missing"
        }
        return nil
    }

    private func configureAudioSession() throws {
        let audio = AVAudioSession.sharedInstance()
        try audio.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetooth, .duckOthers])
        try audio.setActive(true)
    }

    /// One recognition run, fed by the microphone's tap until the session ends or the recognizer ends the run.
    private func startRun() -> Bool {
        guard let recognizer, let id = session else { return false }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.taskHint = .dictation
        if recognizer.supportsOnDeviceRecognition && !leftDevice { request.requiresOnDeviceRecognition = true }
        self.request = request
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async { self?.heard(id: id, request: request, result: result, error: error) }
        }
        return task != nil
    }

    private func heard(id: String, request: SFSpeechAudioBufferRecognitionRequest, result: SFSpeechRecognitionResult?, error: Error?) {
        // A run that ended, or a session that did: its late answers change nothing.
        guard session == id, self.request === request else { return }
        if let result {
            latest = result.bestTranscription.formattedString
            notifyListeners("heard", data: ["session": id, "text": transcript()])
        }
        let ended = error != nil || (result?.isFinal ?? false)
        guard ended else { return }
        committed = transcript()
        latest = ""
        if stopCall != nil { finish(); return }
        if let error {
            log.info("speech run ended: \((error as NSError).domain, privacy: .public) \((error as NSError).code, privacy: .public)")
        }
        if let error, !Self.quiet(error), request.requiresOnDeviceRecognition, committed.isEmpty, recognizer?.isAvailable == true {
            leftDevice = true
            notifyListeners("service", data: ["session": id, "onDevice": false])
            if startRun() { return }
        }
        if let error, !Self.quiet(error) {
            // The recognizer gave up: say why, with what it had written. One that could not write a first word cannot
            // recognize this language here (the simulator's, whose model is a disk image it cannot open, is one).
            let offline = recognizer.map { !$0.supportsOnDeviceRecognition && !$0.isAvailable } == true
            let reason = offline ? "offline" : committed.isEmpty ? "unavailable" : "failed"
            let text = committed
            teardown()
            notifyListeners("ended", data: ["session": id, "reason": reason, "text": text])
            return
        }
        // A pause or a run's limit: the next run goes on listening.
        if !startRun() {
            let text = committed
            teardown()
            notifyListeners("ended", data: ["session": id, "reason": "failed", "text": text])
        }
    }

    /// An end of a run that is no failure: no speech heard in it, or the run's own limit.
    private static func quiet(_ error: Error) -> Bool {
        let error = error as NSError
        // kAFAssistantErrorDomain 1110: no speech detected; 216 and 301: the run was cancelled or ended by the recognizer.
        return error.domain == "kAFAssistantErrorDomain" && [1110, 216, 301].contains(error.code)
    }

    private func transcript() -> String {
        [committed, latest].filter { !$0.isEmpty }.joined(separator: " ")
    }

    private func measure(_ buffer: AVAudioPCMBuffer) {
        guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return }
        var sum: Float = 0
        for index in 0..<Int(buffer.frameLength) { sum += samples[index] * samples[index] }
        let level = (sum / Float(buffer.frameLength)).squareRoot()
        DispatchQueue.main.async { [weak self] in
            guard let self, let id = self.session, Date().timeIntervalSince(self.lastLevel) >= Self.levelInterval else { return }
            self.lastLevel = Date()
            self.notifyListeners("level", data: ["session": id, "level": Double(min(1, level))])
        }
    }

    @objc func stop(_ call: CAPPluginCall) {
        let id = call.getString("session")
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            guard let id, self.session == id, self.stopCall == nil else { call.reject("not_listening", "not_listening"); return }
            self.stopCall = call
            self.stopSound()
            self.request?.endAudio()
            // A recognizer that never answers still lets the page go on with what it heard.
            self.stopTimer = Timer.scheduledTimer(withTimeInterval: Self.finalWaitSeconds, repeats: false) { [weak self] _ in
                self?.committed = self?.transcript() ?? ""
                self?.finish()
            }
        }
    }

    private func finish() {
        let call = stopCall
        let text = committed
        teardown()
        call?.resolve(["text": text])
    }

    @objc func cancel(_ call: CAPPluginCall) {
        let id = call.getString("session")
        DispatchQueue.main.async { [weak self] in
            if let self, self.session != nil, id == nil || self.session == id { self.teardown() }
            call.resolve()
        }
    }

    /// The microphone stops; the run is left to write its last words.
    private func stopSound() {
        fileSource?.invalidate()
        fileSource = nil
        if engine.isRunning { engine.stop() }
        engine.inputNode.removeTap(onBus: 0)
        try? engine.inputNode.setVoiceProcessingEnabled(false)
    }

    private func teardown() {
        stopTimer?.invalidate()
        stopTimer = nil
        stopSound()
        task?.cancel()
        task = nil
        request = nil
        recognizer = nil
        session = nil
        stopCall = nil
        deactivate()
    }

    /// The audio session goes back to the phone once nothing listens or reads.
    private func deactivate() {
        guard session == nil, !synthesizer.isSpeaking, speakCall == nil else { return }
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    private func endAll(reason: String) {
        if let id = session {
            let text = transcript()
            let call = stopCall
            teardown()
            call?.resolve(["text": text])
            if call == nil { notifyListeners("ended", data: ["session": id, "reason": reason, "text": text]) }
        }
        if synthesizer.isSpeaking || speakCall != nil { synthesizer.stopSpeaking(at: .immediate) }
    }

    // MARK: Reading aloud

    @objc func speak(_ call: CAPPluginCall) {
        guard let text = call.getString("text"), !text.isEmpty, text.count <= Self.maxSpeech,
              let language = call.getString("language"), language.count <= Self.maxField else {
            call.reject("invalid_request", "invalid_request"); return
        }
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            // One reading at a time: the page reads its sentences one after another.
            if let earlier = self.speakCall {
                self.speakCall = nil
                earlier.resolve(["end": "stopped"])
                self.synthesizer.stopSpeaking(at: .immediate)
            }
            do {
                try self.configureAudioSession()
            } catch {
                call.reject("failed", "failed"); return
            }
            let utterance = AVSpeechUtterance(string: text)
            utterance.voice = AVSpeechSynthesisVoice(language: language)
            self.speakCall = call
            self.synthesizer.speak(utterance)
        }
    }

    @objc func stopSpeaking(_ call: CAPPluginCall) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            if self.synthesizer.isSpeaking { self.synthesizer.stopSpeaking(at: .immediate) }
            if let earlier = self.speakCall {
                self.speakCall = nil
                earlier.resolve(["end": "stopped"])
            }
            self.deactivate()
            call.resolve()
        }
    }

    /// The languages the phone has a voice for (`ko-KR`, `en-US`).
    @objc func voices(_ call: CAPPluginCall) {
        let languages = Set(AVSpeechSynthesisVoice.speechVoices().map(\.language))
        call.resolve(["languages": Array(languages).sorted()])
    }

    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        let call = speakCall
        speakCall = nil
        call?.resolve(["end": "done"])
        deactivate()
    }

    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        let call = speakCall
        speakCall = nil
        call?.resolve(["end": "stopped"])
        deactivate()
    }

    // MARK: The simulator's stand-in

    /// A simulator hears no microphone of its own: a debug build reads a recording placed in the app's Documents folder
    /// (`speech-sample.wav`, or the path in `HIDE_SPEECH_FILE`) through the same recognizer, at the pace it was spoken.
    static var fileStandIn: URL? {
#if DEBUG && targetEnvironment(simulator)
        let path = ProcessInfo.processInfo.environment["HIDE_SPEECH_FILE"]
            ?? FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first?.appendingPathComponent("speech-sample.wav").path
        guard let path, FileManager.default.fileExists(atPath: path) else { return nil }
        return URL(fileURLWithPath: path)
#else
        return nil
#endif
    }

    private func startFile() -> String? {
        guard let url = Self.fileStandIn, let file = try? AVAudioFile(forReading: url) else { return "microphone_missing" }
        let format = file.processingFormat
        let frames = AVAudioFrameCount(format.sampleRate * Self.levelInterval)
        fileSource = Timer.scheduledTimer(withTimeInterval: Self.levelInterval, repeats: true) { [weak self] timer in
            guard let self, let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames), (try? file.read(into: buffer, frameCount: frames)) != nil, buffer.frameLength > 0 else {
                timer.invalidate()
                return
            }
            self.request?.append(buffer)
            self.measure(buffer)
        }
        return nil
    }
}
