import AVFoundation
import Capacitor
import Network
import Speech
import UIKit
import os

/// Dictation and talk mode's voice on the phone (docs/ui-behavior/voice-input.md, On the phone): the phone's own speech
/// recognition turns the microphone into words as they are said, and the phone's own voice reads an answer aloud. A
/// dictation the computer hears too (`hears`) also hands the page the microphone's sound (`sound`), which the page sends to
/// the person's own computer inside its encrypted session; no sound reaches the page otherwise.
///
/// One plugin owns both, because they share the one audio session: talk mode keeps the microphone open while the phone
/// reads, so the person can speak over it, and a voice that set its own playback category would cut the microphone.
///
/// A session (`start`) listens until `stop` (its last words come back), `cancel`, or something ends it (`ended`): it
/// sends the whole transcript so far as `heard` each time the recognizer revises it, and the sound's loudness as
/// `level`. From iOS 26 a dictation is one run of the system's newer recognition (`LongDictation`) where its model for the
/// language is on the phone; elsewhere, and for a talk, it is a chain of runs of the older one, and what follows each run's
/// end is `SpeechRuns`'. Recognition runs on the phone where the phone can
/// (`requiresOnDeviceRecognition`); where it cannot, or where it failed before a first word (`left_device`, after which
/// this language goes to Apple's server recognition for the app's life), Apple's servers hear the sound, and `start`
/// answers `onDevice` false so the page says so before the person speaks. Where the computer hears too, a recognizer that
/// fails ends only its words (`wordless`) and the sound goes on; where it hears alone, no recognizer runs or is asked for.
@objc(HideSpeechPlugin)
open class HideSpeechPlugin: CAPPlugin, CAPBridgedPlugin, AVSpeechSynthesizerDelegate {
    public let identifier = "HideSpeechPlugin"
    public let jsName = "HideSpeech"
    public let pluginMethods: [CAPPluginMethod] = [
        CAPPluginMethod(name: "abilities", returnType: CAPPluginReturnPromise),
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

    /// Where the microphone's tap sends its sound, read on the audio thread while the main thread picks who hears it: held in
    /// order until then, so the first words wait for no model.
    private final class Feed {
        private let lock = NSLock()
        private var held: [AVAudioPCMBuffer]?
        private var hears: ((AVAudioPCMBuffer) -> Void)?
        func hold() { lock.lock(); defer { lock.unlock() }; hears = nil; held = [] }
        func give(_ next: ((AVAudioPCMBuffer) -> Void)?) {
            lock.lock()
            defer { lock.unlock() }
            if let next { held?.forEach(next) }
            held = nil
            hears = next
        }
        func append(_ buffer: AVAudioPCMBuffer) {
            lock.lock()
            defer { lock.unlock() }
            // Both keep the sound past the tap's own call, which may write over its buffer.
            if let hears { hears(buffer.copy() as? AVAudioPCMBuffer ?? buffer) } else if held != nil, let kept = buffer.copy() as? AVAudioPCMBuffer { held?.append(kept) }
        }
    }

    /// Who hears a session's microphone: the phone's recognizer, the computer too, or the computer alone.
    private enum Hears: String { case phone, both, computer }

    private let synthesizer = AVSpeechSynthesizer()
    /// Each session's own engine, so a format read after a route change is never a stale one's.
    private var engine: AVAudioEngine?
    private let feed = Feed()
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    /// The session's one long run while it has one (`LongDictation`): how it ends with its last words, and without.
    private var long: (finish: () async -> Void, cancel: () -> Void)?
    /// The languages whose newer model the system is bringing for this app now.
    private var fetching = Set<String>()
    private var runStarted = Date()
    private var language = ""
    /// The session the microphone's sound goes to; nil while none listens.
    private var session: String?
    private var runs = SpeechRuns()
    private var hears = Hears.phone
    /// The session's sound for the computer, while it hears.
    private var sound: SoundChunks?
    /// The languages whose recognition on the phone failed before a first word: Apple's server recognition serves them.
    private var offDevice = Set<String>()
    private var stopCall: CAPPluginCall?
    private var stopTimer: Timer?
    private var lastLevel = Date.distantPast
    /// The reading under way and the call it answers.
    private var speaking: (utterance: AVSpeechUtterance, call: CAPPluginCall)?
    private var observers: [NSObjectProtocol] = []
    /// The session's engine's own configuration change, which a route change sends.
    private var routeObserver: NSObjectProtocol?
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
        if let routeObserver { NotificationCenter.default.removeObserver(routeObserver) }
    }

    // MARK: Listening

    /// One microphone's tap feeds the recognizer and the computer alike, in every language.
    @objc func abilities(_ call: CAPPluginCall) {
        call.resolve(["both": true])
    }

    @objc func start(_ call: CAPPluginCall) {
        guard let id = call.getString("session"), !id.isEmpty, id.count <= Self.maxField,
              let language = call.getString("language"), !language.isEmpty, language.count <= Self.maxField else {
            call.reject("invalid_request", "invalid_request"); return
        }
        let talk = call.getBool("talk") ?? false
        let hears = Hears(rawValue: call.getString("hears") ?? "") ?? .phone
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            guard self.session == nil else { call.reject("busy", "busy"); return }
            // Held until the permissions are answered, so a second press is refused meanwhile.
            self.session = id
            self.hears = hears
            self.authorize(recognition: hears != .computer) { refusal in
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
                // Alone, the computer hears: no service of Apple's does.
                if hears == .computer { call.resolve(["onDevice": true]); return }
                self.pickRecognizer(id: id, language: language, talk: talk) { refusal in
                    if let refusal {
                        self.log.error("speech start refused: \(refusal, privacy: .public)")
                        self.teardown()
                        call.reject(refusal, refusal)
                        return
                    }
                    guard self.session == id else { call.reject("cancelled", "cancelled"); return }
                    call.resolve(["onDevice": self.long != nil || self.request?.requiresOnDeviceRecognition ?? false])
                }
            }
        }
    }

    /// The microphone, then speech recognition where the phone's is used: each asked once, on the person's first press. Nil
    /// when what is needed is allowed.
    private func authorize(recognition: Bool, _ done: @escaping (String?) -> Void) {
        AVAudioSession.sharedInstance().requestRecordPermission { granted in
            DispatchQueue.main.async {
                guard granted else { done("microphone_denied"); return }
                guard recognition else { done(nil); return }
                SFSpeechRecognizer.requestAuthorization { status in
                    DispatchQueue.main.async { done(status == .authorized ? nil : "recognition_denied") }
                }
            }
        }
    }

    /// Who writes the words of a session whose microphone is open already, its sound held: the long run where the newer model
    /// for the language is on the phone, else a first run of the older recognizer. A model that is not there is brought for a
    /// later dictation.
    private func pickRecognizer(id: String, language: String, talk: Bool, _ done: @escaping (String?) -> Void) {
        let older = { done(self.startRun() ? nil : "failed") }
        guard #available(iOS 26.0, *), !talk else { older(); return }
        Task { @MainActor in
            let readiness = await LongDictation.readiness(of: language)
            guard self.session == id else { done(nil); return }
            switch readiness {
            case .ready(let locale):
                self.startLong(id: id, locale: locale)
                done(nil)
            case .missing(let locale):
                self.fetch(locale, language)
                older()
            case .unsupported:
                older()
            }
        }
    }

    @available(iOS 26.0, *)
    private func startLong(id: String, locale: Locale) {
        let run = LongDictation(locale, heard: { [weak self] text in
            DispatchQueue.main.async {
                guard let self, self.session == id, self.long != nil else { return }
                self.runs.heard(text)
                self.notifyListeners("heard", data: ["session": id, "text": self.runs.transcript])
            }
        }, failed: { [weak self] error in
            let failure = error as NSError
            DispatchQueue.main.async {
                guard let self, self.session == id, self.long != nil else { return }
                self.log.error("long dictation failed: \(failure.domain, privacy: .public) \(failure.code, privacy: .public)")
                self.long = nil
                // A ✓ that waits on it is answered by its own end; else the older recognizer goes on from here.
                guard self.stopCall == nil else { return }
                self.runs.close()
                if !self.startRun() { self.endWords(id: id, reason: "failed") }
            }
        })
        long = (finish: { await run.finish() }, cancel: { run.cancel() })
        feed.give { run.append($0) }
    }

    /// Asks the system for a language's newer model, one request at a time, and only on a network that costs nothing by the
    /// megabyte: it is some hundred megabytes, kept by the system for every app. A dictation that still finds it missing, on
    /// such a network later or after a failure, asks again.
    @available(iOS 26.0, *)
    private func fetch(_ locale: Locale, _ language: String) {
        guard fetching.insert(language).inserted else { return }
        let monitor = NWPathMonitor()
        monitor.pathUpdateHandler = { [log, weak self] path in
            // Once: the first answer, on the main queue.
            monitor.cancel()
            guard path.status == .satisfied, !path.isExpensive, !path.isConstrained else {
                self?.fetching.remove(language)
                return
            }
            Task.detached(priority: .utility) {
                do { try await LongDictation.fetch(locale) } catch { log.error("speech model: \((error as NSError).domain, privacy: .public) \((error as NSError).code, privacy: .public)") }
                DispatchQueue.main.async { self?.fetching.remove(language) }
            }
        }
        monitor.start(queue: .main)
    }

    /// Opens the audio session and the microphone, its sound held until `pickRecognizer`; the refusal's code when it cannot.
    private func begin(language: String, talk: Bool) -> String? {
        if hears != .computer {
            guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: language)) else { return "unavailable" }
            if !onDevice(recognizer, language) && !recognizer.isAvailable { return "offline" }
            self.recognizer = recognizer
        }
        self.language = language
        runs = SpeechRuns()
        do {
            try configureAudioSession()
        } catch {
            log.error("speech audio session: \((error as NSError).domain, privacy: .public) \((error as NSError).code, privacy: .public)")
            return "failed"
        }
        let engine = AVAudioEngine()
        self.engine = engine
        let input = engine.inputNode
        // Talk mode reads aloud while it listens: the input's echo cancellation keeps the reading out of the microphone,
        // without lowering the reading itself.
        if talk {
            do {
                try input.setVoiceProcessingEnabled(true)
                if #available(iOS 17.0, *) {
                    input.voiceProcessingOtherAudioDuckingConfiguration = .init(enableAdvancedDucking: false, duckingLevel: .min)
                }
            } catch {
                log.error("speech echo cancellation: \((error as NSError).code, privacy: .public)")
            }
        }
        let format = input.outputFormat(forBus: 0)
        guard format.channelCount > 0, format.sampleRate > 0 else { return "microphone_missing" }
        if hears != .phone, let id = session {
            guard let sound = SoundChunks(from: format, emit: { [weak self] data, last in
                DispatchQueue.main.async { self?.notifyListeners("sound", data: ["session": id, "data": data.base64EncodedString(), "last": last]) }
            }) else { return "microphone_missing" }
            self.sound = sound
        }
        if hears != .computer { feed.hold() }
        let feed = self.feed
        let sound = self.sound
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
            feed.append(buffer)
            sound?.append(buffer)
            self?.measure(buffer)
        }
        engine.prepare()
        do {
            try engine.start()
        } catch {
            return "microphone_missing"
        }
        // A headset coming or going stops the engine by itself: the session ends rather than listen to nothing. Watched
        // once the engine runs, so turning echo cancellation on before it is no change.
        routeObserver = NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in
            self?.log.info("speech route changed: the session ends")
            self?.endAll(reason: "interrupted", reading: false)
        }
        return nil
    }

    private func onDevice(_ recognizer: SFSpeechRecognizer, _ language: String) -> Bool {
        recognizer.supportsOnDeviceRecognition && !offDevice.contains(language)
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
        if onDevice(recognizer, language) { request.requiresOnDeviceRecognition = true }
        self.request = request
        feed.give { request.append($0) }
        runStarted = Date()
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async { self?.heard(id: id, request: request, result: result, error: error) }
        }
        return task != nil
    }

    private func heard(id: String, request: SFSpeechAudioBufferRecognitionRequest, result: SFSpeechRecognitionResult?, error: Error?) {
        // A run that ended, or a session that did: its late answers change nothing.
        guard session == id, self.request === request else { return }
        if let result {
            runs.heard(result.bestTranscription.formattedString)
            notifyListeners("heard", data: ["session": id, "text": runs.transcript])
        }
        guard error != nil || (result?.isFinal ?? false) else { return }
        if stopCall != nil {
            runs.close()
            finish()
            return
        }
        let failure = error.map { (domain: ($0 as NSError).domain, code: ($0 as NSError).code) }
        if let failure { log.info("speech run ended: \(failure.domain, privacy: .public) \(failure.code, privacy: .public)") }
        let offline = recognizer.map { !onDevice($0, language) && !$0.isAvailable } == true
        switch runs.runEnded(error: failure, onDevice: request.requiresOnDeviceRecognition, seconds: Date().timeIntervalSince(runStarted), offline: offline) {
        case .listen:
            if startRun() { return }
            endWords(id: id, reason: "failed")
        case .end(let reason):
            if reason == "left_device" { offDevice.insert(language) }
            log.error("speech recognition ended: \(reason, privacy: .public)")
            endWords(id: id, reason: reason)
        }
    }

    /// The recognizer writes no more: the session ends with it, unless the computer hears the same sound and goes on.
    private func endWords(id: String, reason: String) {
        guard hears == .both else { end(id: id, reason: reason); return }
        feed.give(nil)
        request = nil
        task = nil
        notifyListeners("wordless", data: ["session": id, "reason": reason])
    }

    /// The session ends by itself and says why, with what it had written.
    private func end(id: String, reason: String) {
        let text = runs.transcript
        teardown()
        notifyListeners("ended", data: ["session": id, "reason": reason, "text": text])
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
            self.sound?.finish()
            // A recognizer that never answers still lets the page go on with what it heard.
            self.stopTimer = Timer.scheduledTimer(withTimeInterval: Self.finalWaitSeconds, repeats: false) { [weak self] _ in
                self?.runs.close()
                self?.finish()
            }
            if let long = self.long {
                Task { [weak self] in
                    await long.finish()
                    // After the last words, which came through the same queue.
                    DispatchQueue.main.async {
                        guard let self, self.stopCall === call else { return }
                        self.runs.close()
                        self.finish()
                    }
                }
                return
            }
            guard let request = self.request else {
                // No recognizer writes last words: the answer follows the last sound, which is on its way through this queue.
                DispatchQueue.main.async { [weak self] in
                    guard let self, self.stopCall === call else { return }
                    self.runs.close()
                    self.finish()
                }
                return
            }
            request.endAudio()
        }
    }

    private func finish() {
        let call = stopCall
        let text = runs.committed
        teardown()
        call?.resolve(["text": text])
    }

    @objc func cancel(_ call: CAPPluginCall) {
        let id = call.getString("session")
        DispatchQueue.main.async { [weak self] in
            // A stop still waiting for its last words is answered with what there is, and the next press finds the microphone free.
            if let self, self.session != nil, id == nil || self.session == id {
                if self.stopCall != nil {
                    self.runs.close()
                    self.finish()
                } else {
                    self.teardown()
                }
            }
            call.resolve()
        }
    }

    /// The microphone stops and its engine goes; the run is left to write its last words.
    private func stopSound() {
        feed.give(nil)
        guard let engine else { return }
        self.engine = nil
        if let routeObserver { NotificationCenter.default.removeObserver(routeObserver) }
        routeObserver = nil
        if engine.isRunning { engine.stop() }
        engine.inputNode.removeTap(onBus: 0)
        if engine.inputNode.isVoiceProcessingEnabled {
            do { try engine.inputNode.setVoiceProcessingEnabled(false) } catch { log.error("speech echo cancellation off: \((error as NSError).code, privacy: .public)") }
        }
    }

    private func teardown() {
        stopTimer?.invalidate()
        stopTimer = nil
        stopSound()
        long?.cancel()
        long = nil
        task?.cancel()
        task = nil
        request = nil
        recognizer = nil
        sound = nil
        hears = .phone
        session = nil
        stopCall = nil
        deactivate()
    }

    /// The audio session goes back to the phone once nothing listens or reads, its category back to the app's default.
    private func deactivate() {
        guard session == nil, !synthesizer.isSpeaking, speaking == nil else { return }
        let audio = AVAudioSession.sharedInstance()
        do {
            try audio.setActive(false, options: .notifyOthersOnDeactivation)
            try audio.setCategory(.soloAmbient)
        } catch {
            log.error("speech audio session release: \((error as NSError).code, privacy: .public)")
        }
    }

    private func endAll(reason: String, reading: Bool = true) {
        if let id = session {
            if let call = stopCall {
                runs.close()
                let text = runs.committed
                teardown()
                call.resolve(["text": text])
            } else {
                end(id: id, reason: reason)
            }
        }
        if reading, synthesizer.isSpeaking || speaking != nil { synthesizer.stopSpeaking(at: .immediate) }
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
            if let earlier = self.speaking {
                self.speaking = nil
                earlier.call.resolve(["end": "stopped"])
                self.synthesizer.stopSpeaking(at: .immediate)
            }
            do {
                try self.configureAudioSession()
            } catch {
                call.reject("failed", "failed"); return
            }
            let utterance = AVSpeechUtterance(string: text)
            utterance.voice = AVSpeechSynthesisVoice(language: language)
            self.speaking = (utterance, call)
            self.synthesizer.speak(utterance)
        }
    }

    @objc func stopSpeaking(_ call: CAPPluginCall) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            if self.synthesizer.isSpeaking { self.synthesizer.stopSpeaking(at: .immediate) }
            if let earlier = self.speaking {
                self.speaking = nil
                earlier.call.resolve(["end": "stopped"])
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
        spoke(utterance, "done")
    }

    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        spoke(utterance, "stopped")
    }

    /// The reading of `utterance` ended: its own call is answered, never a later one's.
    private func spoke(_ utterance: AVSpeechUtterance, _ end: String) {
        guard let current = speaking, current.utterance === utterance else { return }
        speaking = nil
        current.call.resolve(["end": end])
        deactivate()
    }
}
