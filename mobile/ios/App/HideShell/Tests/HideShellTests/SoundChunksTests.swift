import AVFoundation
import XCTest
@testable import HideShell

/// What the computer is sent of the microphone (`SoundChunks`): every sample once, at 16 kHz, in quarter-second chunks, the
/// rest with one `last`.
final class SoundChunksTests: XCTestCase {
    func testAMicrophonesSoundComesAsQuarterSecondsOfTheEnginesSamplesAndOneLast() throws {
        let format = try XCTUnwrap(AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 1))
        var chunks: [Data] = []
        var lasts = 0
        let sound = try XCTUnwrap(SoundChunks(from: format) { data, last in
            chunks.append(data)
            if last { lasts += 1 }
        })
        // 1.1 s in the microphone's own small buffers, at a steady half of full loudness.
        let buffer = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 960))
        buffer.frameLength = 960
        for index in 0..<960 { buffer.floatChannelData![0][index] = 0.5 }
        for _ in 0..<55 { sound.append(buffer) }
        XCTAssertEqual(chunks.map(\.count), [8_000, 8_000, 8_000, 8_000])
        sound.finish()
        sound.finish()
        sound.append(buffer)
        XCTAssertEqual(lasts, 1)
        XCTAssertEqual(chunks.count, 5)
        // 1.1 s of 16-bit samples at 16 kHz, but for the few the converter still holds.
        let bytes = chunks.reduce(0) { $0 + $1.count }
        XCTAssertEqual(Double(bytes), 35_200, accuracy: 200)
        // The samples are the sound's: half of full loudness, little-endian.
        let middle = chunks[1].withUnsafeBytes { Int16(littleEndian: $0.loadUnaligned(fromByteOffset: 4_000, as: Int16.self)) }
        XCTAssertEqual(Double(middle), 16_384, accuracy: 200)
    }
}
