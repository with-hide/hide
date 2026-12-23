package me.grab.hide.android;

import android.speech.SpeechRecognizer;

/**
 * What a listening session of {@code HideSpeech} decides as its recognizer's runs end, apart from Android so a JVM test can
 * state each case (docs/ui-behavior/voice-input.md, On the phone); iOS's {@code SpeechRuns} with Android's codes.
 *
 * <p>A session is a chain of runs: Android's recognizer ends a run by itself at a pause, and the next run goes on listening,
 * keeping what the last one wrote. A run that fails ends the session with why. A run on the phone that fails before any
 * word ends it as {@code left_device}: the next session goes to the phone's recognition service with its line shown from
 * the start, never in the middle of what the person is saying. A recognizer still busy with the run before is given one
 * more try after a moment, and runs that keep ending at once with nothing written end the session rather than spin.
 */
final class SpeechRuns {
    /** A run shorter than this that wrote nothing counts toward {@link #QUICK_RUNS_MAX}. */
    static final long QUICK_RUN_MS = 1000;
    /** This many such runs in a row end the session ({@code failed}). */
    static final int QUICK_RUNS_MAX = 5;
    /** How long a busy recognizer is given before its one more try. */
    static final long RETRY_MS = 300;
    /** The error a run's final words stand for: none. */
    static final int NO_ERROR = 0;

    /** What follows a run's end: the next run now, the next run after {@link #RETRY_MS}, or the session's end with why. */
    static final class Next {
        static final Next LISTEN = new Next(null, false);
        static final Next RETRY = new Next(null, true);
        final String end;
        final boolean retry;

        private Next(String end, boolean retry) {
            this.end = end;
            this.retry = retry;
        }

        static Next end(String reason) {
            return new Next(reason, false);
        }
    }

    private String committed = "";
    private String latest = "";
    private int quickRuns;
    private boolean retried;

    String committed() {
        return committed;
    }

    /** The session's whole transcript so far. */
    String transcript() {
        if (committed.isEmpty()) return latest;
        if (latest.isEmpty()) return committed;
        return committed + " " + latest;
    }

    /** The current run revised its words to {@code text}; empty words change nothing. */
    void heard(String text) {
        if (!text.isEmpty()) latest = text;
    }

    /** The session stops with what it has: the current run's words join the rest. */
    void close() {
        committed = transcript();
        latest = "";
    }

    /**
     * The current run ended, on {@code error} ({@link SpeechRecognizer}'s code, or {@link #NO_ERROR} with its final words),
     * after {@code elapsedMs}; {@code onDevice} it ran on the phone's own recognizer.
     */
    Next runEnded(int error, boolean onDevice, long elapsedMs) {
        boolean wrote = !latest.isEmpty();
        close();
        // A run that listened gives a busy recognizer its one more try again.
        if (error != SpeechRecognizer.ERROR_RECOGNIZER_BUSY && error != SpeechRecognizer.ERROR_CLIENT) retried = false;
        switch (error) {
            case NO_ERROR:
            case SpeechRecognizer.ERROR_NO_MATCH:
            case SpeechRecognizer.ERROR_SPEECH_TIMEOUT:
                quickRuns = !wrote && elapsedMs < QUICK_RUN_MS ? quickRuns + 1 : 0;
                return quickRuns >= QUICK_RUNS_MAX ? Next.end("failed") : Next.LISTEN;
            // A next run started at once can find the recognizer still closing the last one.
            case SpeechRecognizer.ERROR_RECOGNIZER_BUSY:
            case SpeechRecognizer.ERROR_CLIENT:
                if (retried) return Next.end(committed.isEmpty() ? "unavailable" : "failed");
                retried = true;
                return Next.RETRY;
            case SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS:
                return Next.end("microphone_denied");
            // The microphone could not record (another app holds it): no reason to leave the phone's own recognizer.
            case SpeechRecognizer.ERROR_AUDIO:
                return Next.end("microphone_missing");
            case SpeechRecognizer.ERROR_NETWORK:
            case SpeechRecognizer.ERROR_NETWORK_TIMEOUT:
            case SpeechRecognizer.ERROR_SERVER:
            case SpeechRecognizer.ERROR_SERVER_DISCONNECTED:
                // The network is the service's: the phone's own recognizer failing this way is no missing internet.
                if (!onDevice) return Next.end("offline");
                return Next.end(committed.isEmpty() ? "left_device" : "failed");
            default:
                if (onDevice && committed.isEmpty()) return Next.end("left_device");
                return Next.end(committed.isEmpty() ? "unavailable" : "failed");
        }
    }
}
