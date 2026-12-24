package me.grab.hide.android;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import android.speech.SpeechRecognizer;
import org.junit.Test;

/**
 * What a listening session decides as Android's recognizer ends its runs ({@code SpeechRuns}, docs/ui-behavior/voice-input.md,
 * On the phone): the words kept across pauses, which ends listen again, why a session ends, that the phone's own recognizer
 * failing before a first word leaves the phone rather than goes on off it, one more try for a busy recognizer, and no spin.
 */
public class SpeechRunsTest {

    @Test
    public void eachRunsWordsAreKeptAcrossThePauseThatEndsIt() {
        SpeechRuns runs = new SpeechRuns();
        runs.heard("how many");
        runs.heard("how many pull requests");
        assertListen(runs.runEnded(SpeechRuns.NO_ERROR, true, 4000));
        runs.heard("wait for review");
        assertEquals("how many pull requests wait for review", runs.transcript());
        runs.close();
        assertEquals("how many pull requests wait for review", runs.committed());
    }

    @Test
    public void aPauseWithNothingSaidListensAgain() {
        SpeechRuns runs = new SpeechRuns();
        assertListen(runs.runEnded(SpeechRecognizer.ERROR_NO_MATCH, true, 5000));
        assertListen(runs.runEnded(SpeechRecognizer.ERROR_SPEECH_TIMEOUT, true, 5000));
    }

    @Test
    public void theNetworkIsTheServicesNotThePhones() {
        assertEquals("offline", new SpeechRuns().runEnded(SpeechRecognizer.ERROR_NETWORK, false, 900).end);
        assertEquals("left_device", new SpeechRuns().runEnded(SpeechRecognizer.ERROR_SERVER, true, 900).end);
        SpeechRuns some = new SpeechRuns();
        some.heard("half a");
        assertEquals("failed", some.runEnded(SpeechRecognizer.ERROR_SERVER, true, 900).end);
        assertEquals("half a", some.transcript());
    }

    @Test
    public void thePhonesOwnRecognizerFailingBeforeAWordLeavesThePhone() {
        assertEquals("left_device", new SpeechRuns().runEnded(SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE, true, 200).end);
        assertEquals("unavailable", new SpeechRuns().runEnded(SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED, false, 200).end);
        assertEquals("microphone_denied", new SpeechRuns().runEnded(SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS, true, 200).end);
        // A busy microphone is no reason to leave the phone's own recognizer.
        assertEquals("microphone_missing", new SpeechRuns().runEnded(SpeechRecognizer.ERROR_AUDIO, true, 200).end);
    }

    @Test
    public void aBusyRecognizerGetsOneMoreTry() {
        SpeechRuns runs = new SpeechRuns();
        assertTrue(runs.runEnded(SpeechRecognizer.ERROR_RECOGNIZER_BUSY, false, 10).retry);
        assertEquals("unavailable", runs.runEnded(SpeechRecognizer.ERROR_CLIENT, false, 10).end);
        // A run that listened since, words or not, earns another try.
        SpeechRuns again = new SpeechRuns();
        assertTrue(again.runEnded(SpeechRecognizer.ERROR_CLIENT, false, 10).retry);
        assertListen(again.runEnded(SpeechRecognizer.ERROR_SPEECH_TIMEOUT, false, 5000));
        assertTrue(again.runEnded(SpeechRecognizer.ERROR_RECOGNIZER_BUSY, false, 10).retry);
    }

    @Test
    public void runsThatKeepEndingAtOnceWithNothingEndTheSession() {
        SpeechRuns runs = new SpeechRuns();
        for (int run = 1; run < SpeechRuns.QUICK_RUNS_MAX; run++) assertListen(runs.runEnded(SpeechRecognizer.ERROR_NO_MATCH, true, 100));
        assertEquals("failed", runs.runEnded(SpeechRecognizer.ERROR_NO_MATCH, true, 100).end);
    }

    private static void assertListen(SpeechRuns.Next next) {
        assertNull(next.end);
        assertFalse(next.retry);
    }
}
