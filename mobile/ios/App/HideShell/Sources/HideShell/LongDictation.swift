import AVFoundation
import Speech

/// The phone's own recognition from iOS 26 (`SpeechAnalyzer`, docs/ui-behavior/voice-input.md, On the phone): one run for
/// the whole dictation, however long and with whatever pauses, whose settled sentences never change again. Apple's older
/// recognizer (`SFSpeechRecognizer`) starts its text over after a pause and loses what was said before it, so this one
/// writes a dictation's words wherever its model for the language is on the phone.
///
/// Sound may come before the model is ready: it waits here, in order. `finish` answers once the last words are settled.
/// It holds no UIKit or Capacitor, so the same file runs on a Mac against a recording.
@available(iOS 26.0, macOS 26.0, *)
final class LongDictation: @unchecked Sendable {
    /// Which of the system's two models writes: the newer where the hardware runs it, else the keyboard's own.
    enum Model {
        case speech(SpeechTranscriber)
        case keyboard(DictationTranscriber)

        init(_ locale: Locale) {
            if SpeechTranscriber.isAvailable {
                self = .speech(SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: []))
            } else {
                self = .keyboard(DictationTranscriber(locale: locale, preset: .progressiveLongDictation))
            }
        }

        var module: any SpeechModule {
            switch self {
            case .speech(let one): one
            case .keyboard(let one): one
            }
        }

        /// Hands `heard` each result's words, and whether they are settled, until the run ends.
        func read(_ heard: @escaping (String, Bool) -> Void) async throws {
            switch self {
            case .speech(let one): for try await result in one.results { heard(String(result.text.characters), result.isFinal) }
            case .keyboard(let one): for try await result in one.results { heard(String(result.text.characters), result.isFinal) }
            }
        }
    }

    /// Whether the language's model can write now.
    enum Readiness: Equatable {
        case ready(Locale)
        /// The system has it, but not on this phone yet.
        case missing(Locale)
        case unsupported
    }

    static func readiness(of language: String) async -> Readiness {
        guard let locale = match(language, in: SpeechTranscriber.isAvailable ? await SpeechTranscriber.supportedLocales : await DictationTranscriber.supportedLocales) else { return .unsupported }
        let module = Model(locale).module
        switch await AssetInventory.status(forModules: [module]) {
        case .installed:
            // The simulator installs a model it has no audio format to run with.
            return await module.availableCompatibleAudioFormats.isEmpty ? .unsupported : .ready(locale)
        case .supported, .downloading:
            return .missing(locale)
        default:
            return .unsupported
        }
    }

    /// Brings a language's model to the phone for the next dictation. One already there for another app is ready at once.
    static func fetch(_ locale: Locale) async throws {
        try await AssetInventory.assetInstallationRequest(supporting: [Model(locale).module])?.downloadAndInstall()
    }

    /// `language` among the ones the system writes: its own region, else the first region of the same language and script. The
    /// system's own match (`supportedLocale(equivalentTo:)`) answers another region from one call to the next.
    static func match(_ language: String, in supported: [Locale]) -> Locale? {
        let asked = Locale(identifier: language)
        func full(_ locale: Locale) -> Locale.Language { Locale.Language(identifier: locale.language.maximalIdentifier) }
        let same = supported
            .filter { full($0).languageCode == full(asked).languageCode && full($0).script == full(asked).script }
            .sorted { $0.identifier(.bcp47) < $1.identifier(.bcp47) }
        return same.first { $0.region == full(asked).region } ?? same.first
    }

    private let input: AsyncStream<AVAudioPCMBuffer>.Continuation
    private let run: Task<Void, Error>

    /// `heard` gets the whole text so far each time it changes, and `failed` why it ended by itself; neither after `cancel`.
    init(_ locale: Locale, heard: @escaping @Sendable (String) -> Void, failed: @escaping @Sendable (Error) -> Void) {
        let (sound, input) = AsyncStream.makeStream(of: AVAudioPCMBuffer.self)
        self.input = input
        run = Task {
            do {
                try await Self.write(sound, Model(locale), heard)
            } catch {
                if !Task.isCancelled { failed(error) }
                throw error
            }
        }
    }

    /// The microphone's next sound, from its own thread. The caller keeps no hold on `buffer` it could write over.
    func append(_ buffer: AVAudioPCMBuffer) { input.yield(buffer) }

    /// No more sound: returns once the last words were heard.
    func finish() async {
        input.finish()
        _ = try? await run.value
    }

    func cancel() {
        input.finish()
        run.cancel()
    }

    private struct NoFormat: Error {}

    private static func write(_ sound: AsyncStream<AVAudioPCMBuffer>, _ model: Model, _ heard: @escaping @Sendable (String) -> Void) async throws {
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [model.module]) else { throw NoFormat() }
        // The model stays in memory a while, so the next dictation's first word does not wait for it.
        let analyzer = SpeechAnalyzer(modules: [model.module], options: .init(priority: .userInitiated, modelRetention: .lingering))
        let words = Task {
            var settled = ""
            try await model.read { text, isFinal in
                if isFinal { settled += text }
                heard((isFinal ? settled : settled + text).trimmingCharacters(in: .whitespacesAndNewlines))
            }
        }
        let (analyzed, feed) = AsyncStream.makeStream(of: AnalyzerInput.self)
        do {
            try await analyzer.start(inputSequence: analyzed)
            var converter: SoundConverter?
            for await buffer in sound {
                if Task.isCancelled { break }
                if converter?.input != buffer.format { converter = SoundConverter(from: buffer.format, to: format) }
                guard let converter else { throw NoFormat() }
                if let ready = converter.convert(buffer) { feed.yield(AnalyzerInput(buffer: ready)) }
            }
            try Task.checkCancellation()
            feed.finish()
            try await analyzer.finalizeAndFinishThroughEndOfInput()
            // The last results come after the analyzer finished.
            try await words.value
        } catch {
            feed.finish()
            await analyzer.cancelAndFinishNow()
            words.cancel()
            throw error
        }
    }
}
