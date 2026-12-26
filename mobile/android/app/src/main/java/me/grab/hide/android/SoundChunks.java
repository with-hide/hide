package me.grab.hide.android;

import java.io.ByteArrayOutputStream;
import java.util.Arrays;

/**
 * The microphone's sound as the page sends it to the computer: a quarter of a second at a time, iOS's {@code SoundChunks}.
 * Used on the microphone's thread only.
 */
final class SoundChunks {
    static final int CHUNK_BYTES = 8_000;

    interface Emit {
        /** The next chunk, or, once, what was left as the {@code last}. */
        void chunk(byte[] sound, boolean last);
    }

    private final Emit emit;
    private final ByteArrayOutputStream held = new ByteArrayOutputStream(CHUNK_BYTES * 2);

    SoundChunks(Emit emit) {
        this.emit = emit;
    }

    void append(byte[] sound, int length) {
        held.write(sound, 0, length);
        if (held.size() < CHUNK_BYTES) return;
        byte[] all = held.toByteArray();
        int at = 0;
        for (; at + CHUNK_BYTES <= all.length; at += CHUNK_BYTES) emit.chunk(Arrays.copyOfRange(all, at, at + CHUNK_BYTES), false);
        held.reset();
        held.write(all, at, all.length - at);
    }

    void finish() {
        emit.chunk(held.toByteArray(), true);
        held.reset();
    }
}
