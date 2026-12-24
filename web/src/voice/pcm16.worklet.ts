// The audio thread's side of the microphone (`microphone.ts`): each block of the microphone's sound becomes 16 kHz
// PCM16 (`Pcm16Frames`), and each finished frame goes to the page with its loudness, its buffer handed over rather
// than copied. `flush` hands over the part frame too, then says so, so the page sends the last words before it stops.

import { Pcm16Frames } from "./pcm16";

// The worklet scope's own names, which the DOM library does not declare.
declare const sampleRate: number;
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
}
declare function registerProcessor(name: string, processor: new () => AudioWorkletProcessor & { process(inputs: Float32Array[][]): boolean }): void;

/** The processor's name, which `microphone.ts` creates its node by. */
const NAME = "hide-pcm16";

class Pcm16Processor extends AudioWorkletProcessor {
  private readonly frames = new Pcm16Frames(sampleRate);
  private readonly mixed = new Float32Array(128);

  constructor() {
    super();
    this.port.onmessage = (event: MessageEvent<string>) => {
      if (event.data !== "flush") return;
      this.frames.flush(this.send);
      this.port.postMessage({ flushed: true });
    };
  }

  private readonly send = (frame: Int16Array, level: number) => {
    this.port.postMessage({ frame, level }, [frame.buffer]);
  };

  process(inputs: Float32Array[][]): boolean {
    const channels = inputs[0];
    const first = channels?.[0];
    if (!channels || !first) return true;
    // A device that gives two channels despite the one asked for is heard as their mean.
    let block = first;
    if (channels.length > 1) {
      const mixed = this.mixed.length === first.length ? this.mixed : new Float32Array(first.length);
      mixed.fill(0);
      for (const channel of channels) channel.forEach((sample, index) => (mixed[index] = (mixed[index] ?? 0) + sample / channels.length));
      block = mixed;
    }
    this.frames.push(block, this.send);
    return true;
  }
}

registerProcessor(NAME, Pcm16Processor);
