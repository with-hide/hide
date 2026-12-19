// The microphone's sound as the dictation wire takes it (`contracts/hided-ws.schema.json` `voice`): 16 kHz mono signed
// 16-bit little-endian samples, cut into 10 ms frames so on-device live speech and the engine's 20 ms pause detector
// receive speech with minimal buffering delay. The audio thread (`pcm16.worklet.ts`) runs this on each block the
// microphone gives, so it holds no state but what it carries between blocks and allocates nothing per sample.

/** The rate the engine listens at (`hide_voice::RATE`). */
export const VOICE_RATE = 16_000;

/** Samples in one frame sent: 10 ms (160 samples), keeping live speech and VAD buffering delay minimal. */
export const FRAME_SAMPLES = VOICE_RATE / 100;

/**
 * Turns blocks of float samples at the microphone's rate into 16 kHz PCM16 frames: each output sample is the mean of
 * the input samples its span covers, which keeps what lies above 8 kHz from folding back into the voice, and a span
 * that ends inside a block carries its part into the next.
 */
export class Pcm16Frames {
  /** Input samples per output sample: 3 at 48 kHz, 2.75625 at 44.1 kHz. */
  private readonly step: number;
  /** Input samples still owed to the output sample being summed. */
  private owed: number;
  private sum = 0;
  private count = 0;
  private frame = new Int16Array(FRAME_SAMPLES);
  private filled = 0;
  private energy = 0;

  constructor(inputRate: number) {
    if (!(inputRate >= VOICE_RATE)) throw new Error(`the microphone's rate ${inputRate} is below ${VOICE_RATE}`);
    this.step = inputRate / VOICE_RATE;
    this.owed = this.step;
  }

  /** Takes one block of samples in [-1, 1]; calls `done` with each frame it completes and that frame's loudness (RMS, 0 to 1). */
  push(block: Float32Array, done: (frame: Int16Array, level: number) => void): void {
    for (const sample of block) {
      this.sum += sample;
      this.count += 1;
      this.owed -= 1;
      if (this.owed > 0) continue;
      this.owed += this.step;
      this.emit(this.sum / this.count, done);
      this.sum = 0;
      this.count = 0;
    }
  }

  /** Hands over what the frame being filled holds, shorter than a frame; nothing when it is empty. */
  flush(done: (frame: Int16Array, level: number) => void): void {
    if (this.filled === 0) return;
    const part = this.frame.slice(0, this.filled);
    const level = Math.sqrt(this.energy / this.filled);
    this.filled = 0;
    this.energy = 0;
    done(part, level);
  }

  private emit(sample: number, done: (frame: Int16Array, level: number) => void): void {
    const clamped = sample > 1 ? 1 : sample < -1 ? -1 : sample;
    this.frame[this.filled] = Math.round(clamped * 32767);
    this.energy += clamped * clamped;
    this.filled += 1;
    if (this.filled < FRAME_SAMPLES) return;
    const whole = this.frame;
    const level = Math.sqrt(this.energy / FRAME_SAMPLES);
    this.frame = new Int16Array(FRAME_SAMPLES);
    this.filled = 0;
    this.energy = 0;
    done(whole, level);
  }
}

/** Encodes `samples` as signed 16-bit little-endian bytes, whatever the host's byte order. */
export function pcm16Bytes(samples: Int16Array): Uint8Array {
  const bytes = new Uint8Array(samples.length * 2);
  const view = new DataView(bytes.buffer);
  for (let index = 0; index < samples.length; index += 1) view.setInt16(index * 2, samples[index]!, true);
  return bytes;
}

/**
 * One binary `voice_audio` frame of `session`, framed as an attachment's: a 4-byte big-endian header length, the header
 * JSON, then the samples little-endian, whatever the machine's own order.
 */
export function audioFrame(session: string, samples: Int16Array): Uint8Array {
  const header = new TextEncoder().encode(JSON.stringify({ type: "voice_audio", session }));
  const bytes = new Uint8Array(4 + header.length + samples.length * 2);
  const view = new DataView(bytes.buffer);
  view.setUint32(0, header.length, false);
  bytes.set(header, 4);
  const start = 4 + header.length;
  samples.forEach((sample, index) => view.setInt16(start + index * 2, sample, true));
  return bytes;
}
