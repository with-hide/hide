package me.grab.hide.android;

import android.annotation.SuppressLint;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.os.ParcelFileDescriptor;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.util.Log;
import java.io.IOException;

/**
 * One listening session's microphone, opened by the app itself so one sound feeds the phone's recognizer and the computer
 * alike (docs/ui-behavior/voice-input.md, On the phone): 16 kHz mono 16-bit samples, read on a thread of its own a tenth of
 * a second at a time. The recognizer reads its share from a pipe ({@link #pipe}), one run after another, so a run that ends
 * never closes the microphone. {@link #stop} ends it from any thread; what the microphone still held comes first, then
 * {@link Heard#ended}.
 */
final class PhoneSound {
    static final int RATE = 16_000;
    /** A tenth of a second, which a pipe takes whole or not at all (PIPE_BUF is 4,096). */
    static final int READ_BYTES = 3_200;
    /** Room for what is said while the phone's speech service starts, half a minute; Linux's own F_SETPIPE_SZ, which `OsConstants` leaves out. */
    private static final int F_SETPIPE_SZ = 1031;
    private static final int PIPE_ROOM = 1 << 20;
    private static final String TAG = "HideSpeech";

    /** What the microphone tells, on its own thread. */
    interface Heard {
        /** The next {@code length} bytes of {@code sound}, which the next read writes over. */
        void sound(byte[] sound, int length);

        /** The microphone closed: after a stop, or by itself when {@code failed}. */
        void ended(boolean failed);
    }

    private final AudioRecord record;
    private final Heard heard;
    private volatile boolean stopping;
    /** The recognizer's end of the sound; null while none listens. */
    private ParcelFileDescriptor write;

    private PhoneSound(AudioRecord record, Heard heard) {
        this.record = record;
        this.heard = heard;
    }

    /** Opens the microphone and starts reading it; null when the phone gives it to nobody now. The permission is the caller's. */
    @SuppressLint("MissingPermission")
    static PhoneSound open(Heard heard) {
        int smallest = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
        if (smallest <= 0) return null;
        // A second of room, so a busy moment of the phone loses nothing said.
        AudioRecord record = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, Math.max(smallest, RATE * 2));
        if (record.getState() != AudioRecord.STATE_INITIALIZED) {
            record.release();
            return null;
        }
        try {
            record.startRecording();
        } catch (IllegalStateException refused) {
            record.release();
            return null;
        }
        if (record.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) {
            record.release();
            return null;
        }
        PhoneSound sound = new PhoneSound(record, heard);
        new Thread(sound::read, "hide-microphone").start();
        return sound;
    }

    /** The end a recognizer's next run reads the sound from now on; the run before it reads to its end. The caller closes it. */
    synchronized ParcelFileDescriptor pipe() throws IOException {
        closePipe();
        ParcelFileDescriptor[] ends = ParcelFileDescriptor.createPipe();
        try {
            // A recognizer that stops reading costs its own words, never the computer's sound.
            Os.fcntlInt(ends[1].getFileDescriptor(), OsConstants.F_SETFL, OsConstants.O_NONBLOCK);
        } catch (ErrnoException error) {
            ends[0].close();
            ends[1].close();
            throw new IOException(error);
        }
        try {
            Os.fcntlInt(ends[1].getFileDescriptor(), F_SETPIPE_SZ, PIPE_ROOM);
        } catch (ErrnoException smaller) {
            Log.i(TAG, "the recognizer's sound keeps the system's own room");
        }
        write = ends[1];
        return ends[0];
    }

    /** The recognizer's sound ends here, so it writes its last words. */
    synchronized void closePipe() {
        if (write == null) return;
        try {
            write.close();
        } catch (IOException error) {
            Log.i(TAG, "the recognizer's sound closed late");
        }
        write = null;
    }

    void stop() {
        stopping = true;
    }

    private void read() {
        byte[] sound = new byte[READ_BYTES];
        boolean failed = false;
        while (!stopping) {
            int length = record.read(sound, 0, sound.length);
            if (length < 0) {
                failed = true;
                break;
            }
            hand(sound, length);
        }
        record.stop();
        // What the microphone held when it stopped, its last words' end.
        for (int length = 1; !failed && length > 0; ) {
            length = record.read(sound, 0, sound.length, AudioRecord.READ_NON_BLOCKING);
            if (length > 0) hand(sound, length);
        }
        record.release();
        closePipe();
        heard.ended(failed);
    }

    private void hand(byte[] sound, int length) {
        if (length == 0) return;
        synchronized (this) {
            if (write != null) {
                try {
                    Os.write(write.getFileDescriptor(), sound, 0, length);
                } catch (ErrnoException error) {
                    // Full: it reads too slowly, and loses this tenth of a second. Gone: its run ended.
                    if (error.errno != OsConstants.EAGAIN) closePipe();
                } catch (IOException error) {
                    closePipe();
                }
            }
        }
        heard.sound(sound, length);
    }

    /** The loudness of 16-bit samples as an amplitude from 0 to 1, iOS's measure. */
    static double level(byte[] sound, int length) {
        double sum = 0;
        int samples = length / 2;
        for (int at = 0; at < samples; at++) {
            double sample = (short) ((sound[2 * at] & 0xff) | (sound[2 * at + 1] << 8)) / 32768.0;
            sum += sample * sample;
        }
        return samples == 0 ? 0 : Math.sqrt(sum / samples);
    }
}
