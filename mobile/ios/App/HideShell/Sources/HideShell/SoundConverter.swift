import AVFoundation

/// A microphone's buffers in another format, one after another, with no sample lost between them.
final class SoundConverter {
    let input: AVAudioFormat
    private let output: AVAudioFormat
    private let converter: AVAudioConverter

    /// Nil where the system cannot turn one format into the other.
    init?(from input: AVAudioFormat, to output: AVAudioFormat) {
        guard let converter = AVAudioConverter(from: input, to: output) else { return nil }
        converter.downmix = true
        // Every sample is kept: the default priming drops the start of what is converted.
        converter.primeMethod = .none
        self.input = input
        self.output = output
        self.converter = converter
    }

    func convert(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        let capacity = AVAudioFrameCount((Double(buffer.frameLength) * output.sampleRate / buffer.format.sampleRate).rounded(.up)) + 1
        guard let converted = AVAudioPCMBuffer(pcmFormat: output, frameCapacity: capacity) else { return nil }
        var given = false
        var error: NSError?
        let status = converter.convert(to: converted, error: &error) { _, outcome in
            // One buffer a call: the converter keeps its place between them.
            outcome.pointee = given ? .noDataNow : .haveData
            defer { given = true }
            return given ? nil : buffer
        }
        return status == .error || converted.frameLength == 0 ? nil : converted
    }
}
