import { describe, expect, it } from "vitest";
import { audioFrame, FRAME_SAMPLES, Pcm16Frames } from "./pcm16";

describe("the microphone's sound as the dictation wire takes it", () => {
  it("turns 48 kHz into 16 kHz 10 ms frames, each sample the mean of the three it covers", () => {
    const frames: Int16Array[] = [];
    const levels: number[] = [];
    const pcm = new Pcm16Frames(48_000);
    // Three inputs per output: 0.5, 0.5, 0.5 then -0.25 x3, repeated; blocks of 128, as the audio thread gives them.
    // 4800 samples at 48 kHz = 100 ms = 10 frames of 160 samples (10 ms each).
    const input = Float32Array.from({ length: 4800 }, (_, index) => (Math.floor(index / 3) % 2 === 0 ? 0.5 : -0.25));
    for (let at = 0; at < input.length; at += 128) pcm.push(input.subarray(at, at + 128), (frame, level) => (frames.push(frame), levels.push(level)));
    expect(frames).toHaveLength(10);
    expect(frames[0]!.length).toBe(FRAME_SAMPLES);
    expect(Array.from(frames[0]!.subarray(0, 4))).toEqual([16384, -8192, 16384, -8192]);
    expect(levels[0]).toBeCloseTo(Math.sqrt((0.25 + 0.0625) / 2), 3);
  });

  it("carries a span across blocks at 44.1 kHz and hands over the part frame on flush", () => {
    const frames: Int16Array[] = [];
    const pcm = new Pcm16Frames(44_100);
    // One second of a constant, in blocks of 128.
    const second = new Float32Array(44_100).fill(0.25);
    for (let at = 0; at < second.length; at += 128) pcm.push(second.subarray(at, at + 128), (frame) => frames.push(frame));
    pcm.flush((frame) => frames.push(frame));
    const samples = frames.reduce((sum, frame) => sum + frame.length, 0);
    expect(Math.abs(samples - 16_000)).toBeLessThanOrEqual(1);
    expect(frames.every((frame) => frame.every((sample) => sample === 8192))).toBe(true);
    // Nothing left: a second flush hands over nothing.
    pcm.flush((frame) => frames.push(frame));
    expect(frames.reduce((sum, frame) => sum + frame.length, 0)).toBe(samples);
  });

  it("clamps what is past full scale", () => {
    const frames: Int16Array[] = [];
    const pcm = new Pcm16Frames(16_000);
    pcm.push(Float32Array.of(2, -2), () => undefined);
    pcm.flush((frame) => frames.push(frame));
    expect(Array.from(frames[0]!)).toEqual([32767, -32767]);
  });

  it("refuses a rate under the engine's", () => {
    expect(() => new Pcm16Frames(8_000)).toThrow(/below 16000/);
  });

  it("frames a session's samples with a big-endian header length, the header and little-endian samples", () => {
    const bytes = audioFrame("s-1", Int16Array.of(1, -2));
    const view = new DataView(bytes.buffer);
    const length = view.getUint32(0, false);
    expect(JSON.parse(new TextDecoder().decode(bytes.subarray(4, 4 + length)))).toEqual({ type: "voice_audio", session: "s-1" });
    expect(Array.from(bytes.subarray(4 + length))).toEqual([1, 0, 0xfe, 0xff]);
  });
});
