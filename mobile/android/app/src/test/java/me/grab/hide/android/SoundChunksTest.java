package me.grab.hide.android;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;

import java.io.ByteArrayOutputStream;
import java.util.ArrayList;
import java.util.List;
import org.junit.Test;

/** What the computer is sent of the microphone: every byte once and in order, in quarter seconds, the rest as the last. */
public class SoundChunksTest {
    @Test
    public void theMicrophonesReadsComeAsQuarterSecondsAndOneLast() {
        List<Integer> sizes = new ArrayList<>();
        List<Boolean> lasts = new ArrayList<>();
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        SoundChunks chunks = new SoundChunks((sound, last) -> {
            sizes.add(sound.length);
            lasts.add(last);
            all.write(sound, 0, sound.length);
        });
        byte[] said = new byte[PhoneSound.READ_BYTES * 6];
        for (int at = 0; at < said.length; at++) said[at] = (byte) (at % 251);
        for (int at = 0; at < said.length; at += PhoneSound.READ_BYTES) {
            byte[] read = java.util.Arrays.copyOfRange(said, at, at + PhoneSound.READ_BYTES);
            chunks.append(read, read.length);
        }
        chunks.finish();
        assertEquals(List.of(8_000, 8_000, 3_200), sizes);
        assertEquals(List.of(false, false, true), lasts);
        assertArrayEquals(said, all.toByteArray());
    }

    @Test
    public void theLoudnessIsTheSamplesAmplitude() {
        byte[] half = new byte[200];
        for (int at = 0; at < half.length; at += 2) half[at + 1] = 0x40;
        assertEquals(0.5, PhoneSound.level(half, half.length), 0.001);
        assertEquals(0, PhoneSound.level(new byte[200], 200), 0);
    }
}
