import AVFoundation

/// The microphone's sound as the computer's engine takes it (docs/ui-behavior/voice-input.md, On the phone): 16 kHz mono
/// 16-bit little-endian samples, handed on a quarter of a second at a time. The audio thread appends; `finish`, from any
/// other, hands on what is left as the `last`, once. The lock keeps the chunks in the order they were heard.
final class SoundChunks: @unchecked Sendable {
    /// A quarter of a second: small enough that little waits for ✓, large enough for a few messages a second.
    static let chunkBytes = 8_000
    private static let rate = 16_000.0

    private let lock = NSLock()
    private let converter: SoundConverter
    private let emit: (_ sound: Data, _ last: Bool) -> Void
    private var held = Data()
    private var finished = false

    /// Nil for a microphone whose format cannot be turned into the engine's.
    init?(from input: AVAudioFormat, emit: @escaping (_ sound: Data, _ last: Bool) -> Void) {
        guard let output = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Self.rate, channels: 1, interleaved: true),
              let converter = SoundConverter(from: input, to: output) else { return nil }
        self.converter = converter
        self.emit = emit
    }

    func append(_ buffer: AVAudioPCMBuffer) {
        lock.lock()
        defer { lock.unlock() }
        guard !finished, let converted = converter.convert(buffer), let samples = converted.int16ChannelData?[0] else { return }
        held.append(UnsafeBufferPointer(start: samples, count: Int(converted.frameLength)))
        while held.count >= Self.chunkBytes {
            emit(Data(held.prefix(Self.chunkBytes)), false)
            held.removeFirst(Self.chunkBytes)
        }
    }

    func finish() {
        lock.lock()
        defer { lock.unlock() }
        guard !finished else { return }
        finished = true
        emit(held, true)
        held = Data()
    }
}
