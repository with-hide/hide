package me.grab.hide.android;

import android.Manifest;
import android.content.Context;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.speech.RecognitionListener;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import android.speech.tts.Voice;
import android.util.Log;
import com.getcapacitor.JSArray;
import com.getcapacitor.JSObject;
import com.getcapacitor.PermissionState;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import com.getcapacitor.annotation.Permission;
import com.getcapacitor.annotation.PermissionCallback;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.TreeSet;
import java.util.UUID;

/**
 * Dictation and talk mode's voice on the phone (docs/ui-behavior/voice-input.md, On the phone), iOS's `HideSpeech` with
 * the same calls and events: the phone's own speech recognition turns the microphone into words as they are said, and the
 * phone's own voice (`TextToSpeech`; Android's web view has no `speechSynthesis`) reads an answer aloud. No sound reaches
 * the page or the computer: the page gets words and sends them as an ordinary message.
 *
 * <p>A session (`start`) listens until `stop` (its last words come back), `cancel`, or something ends it (`ended`): it
 * sends the whole transcript so far as `heard` each time the recognizer revises it, and the sound's loudness as `level`.
 * What follows each run's end is {@link SpeechRuns}'. It uses the phone's own recognizer where Android has one (12 and
 * later); where it has none, or where it failed before a first word ({@code left_device}, after which this language goes
 * to the phone's recognition service for the app's life), the service hears the sound, and `start` answers `onDevice`
 * false so the page says so before the person speaks. The recognizer is used on the main thread only, as Android requires.
 */
@CapacitorPlugin(name = "HideSpeech", permissions = @Permission(strings = { Manifest.permission.RECORD_AUDIO }, alias = HideSpeechPlugin.MICROPHONE))
public class HideSpeechPlugin extends Plugin {
    static final String MICROPHONE = "microphone";
    private static final String TAG = "HideSpeech";
    /** How long `stop` waits for the recognizer's last words before it answers with what it has. */
    private static final long FINAL_WAIT_MS = 3000;
    private static final long LEVEL_INTERVAL_MS = 100;
    private static final int MAX_FIELD = 64;
    private static final int MAX_SPEECH = 4000;

    private final Handler main = new Handler(Looper.getMainLooper());
    private SpeechRecognizer recognizer;
    private String session;
    private String language;
    private boolean onDevice;
    private SpeechRuns runs = new SpeechRuns();
    private long runStarted;
    /** The languages whose recognition on the phone failed before a first word: the phone's service serves them. */
    private final Set<String> offDevice = new HashSet<>();
    private PluginCall stopCall;
    private Runnable stopTimer;
    private Runnable retryTimer;
    private long lastLevel;

    /** The voice, bound on the first reading or `voices`, so a person who never talks binds no service. */
    private TextToSpeech voice;
    /** null while the voice service starts, then whether it can read. */
    private Boolean voiceReady;
    private final List<Runnable> afterVoice = new ArrayList<>();
    private PluginCall speakCall;
    private String speakId;
    private AudioFocusRequest focus;

    // Listening

    @PluginMethod
    public void start(PluginCall call) {
        String id = call.getString("session");
        String lang = call.getString("language");
        if (id == null || id.isEmpty() || id.length() > MAX_FIELD || lang == null || lang.isEmpty() || lang.length() > MAX_FIELD) {
            call.reject("invalid_request", "invalid_request");
            return;
        }
        if (getPermissionState(MICROPHONE) != PermissionState.GRANTED) {
            requestPermissionForAlias(MICROPHONE, call, "microphoneAsked");
            return;
        }
        main.post(() -> begin(call));
    }

    @PermissionCallback
    private void microphoneAsked(PluginCall call) {
        if (getPermissionState(MICROPHONE) != PermissionState.GRANTED) {
            call.reject("microphone_denied", "microphone_denied");
            return;
        }
        main.post(() -> begin(call));
    }

    private void begin(PluginCall call) {
        if (session != null) {
            call.reject("busy", "busy");
            return;
        }
        String lang = call.getString("language");
        boolean local = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && SpeechRecognizer.isOnDeviceRecognitionAvailable(getContext()) && !offDevice.contains(lang);
        if (!local && !SpeechRecognizer.isRecognitionAvailable(getContext())) {
            call.reject("unavailable", "unavailable");
            return;
        }
        session = call.getString("session");
        language = lang;
        runs = new SpeechRuns();
        onDevice = local;
        recognizer = onDevice ? SpeechRecognizer.createOnDeviceSpeechRecognizer(getContext()) : SpeechRecognizer.createSpeechRecognizer(getContext());
        recognizer.setRecognitionListener(new Listener());
        startRun();
        JSObject answer = new JSObject();
        answer.put("onDevice", onDevice);
        call.resolve(answer);
    }

    private void startRun() {
        retryTimer = null;
        if (recognizer == null) return;
        Intent intent = new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH);
        intent.putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM);
        intent.putExtra(RecognizerIntent.EXTRA_LANGUAGE, language);
        intent.putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true);
        intent.putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true);
        intent.putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1);
        intent.putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, getContext().getPackageName());
        runStarted = SystemClock.elapsedRealtime();
        recognizer.startListening(intent);
    }

    private static String first(Bundle results) {
        ArrayList<String> found = results == null ? null : results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
        return found == null || found.isEmpty() || found.get(0) == null ? "" : found.get(0).trim();
    }

    /** The recognizer's events; a recognizer torn down is destroyed and says nothing more. */
    private final class Listener implements RecognitionListener {
        private boolean current() {
            return session != null;
        }

        @Override public void onReadyForSpeech(Bundle params) {}
        @Override public void onBeginningOfSpeech() {}
        @Override public void onBufferReceived(byte[] buffer) {}
        @Override public void onEndOfSpeech() {}
        @Override public void onEvent(int type, Bundle params) {}

        @Override
        public void onRmsChanged(float db) {
            long now = System.currentTimeMillis();
            if (!current() || now - lastLevel < LEVEL_INTERVAL_MS) return;
            lastLevel = now;
            // The recognizer reports about -2 dB in silence and 10 dB for loud speech: as an amplitude like iOS's.
            double level = Math.max(0, Math.min(1, (db + 2) / 12.0)) * 0.4;
            JSObject data = new JSObject();
            data.put("session", session);
            data.put("level", level);
            notifyListeners("level", data);
        }

        @Override
        public void onPartialResults(Bundle partial) {
            if (!current()) return;
            String text = first(partial);
            if (text.isEmpty()) return;
            runs.heard(text);
            heard();
        }

        @Override
        public void onResults(Bundle results) {
            if (!current()) return;
            runs.heard(first(results));
            heard();
            runEnded(SpeechRuns.NO_ERROR);
        }

        @Override
        public void onError(int error) {
            if (!current()) return;
            runEnded(error);
        }
    }

    private void heard() {
        JSObject data = new JSObject();
        data.put("session", session);
        data.put("text", runs.transcript());
        notifyListeners("heard", data);
    }

    /** A run ended: on a stop, the session answers; else `SpeechRuns` says whether the next run listens. */
    private void runEnded(int error) {
        if (stopCall != null) {
            runs.close();
            finish();
            return;
        }
        SpeechRuns.Next next = runs.runEnded(error, onDevice, SystemClock.elapsedRealtime() - runStarted);
        if (next.retry) {
            Log.i(TAG, "recognizer busy (" + error + "): one more try");
            retryTimer = this::startRun;
            main.postDelayed(retryTimer, SpeechRuns.RETRY_MS);
            return;
        }
        if (next.end == null) {
            startRun();
            return;
        }
        Log.w(TAG, "session ended: " + next.end + " (" + error + ")");
        if (next.end.equals("left_device")) offDevice.add(language);
        String id = session;
        String text = runs.transcript();
        teardown();
        JSObject data = new JSObject();
        data.put("session", id);
        data.put("reason", next.end);
        data.put("text", text);
        notifyListeners("ended", data);
    }

    @PluginMethod
    public void stop(PluginCall call) {
        String id = call.getString("session");
        main.post(() -> {
            if (id == null || !id.equals(session) || stopCall != null) {
                call.reject("not_listening", "not_listening");
                return;
            }
            stopCall = call;
            // A run waiting for its one more try has nothing to finish.
            if (retryTimer != null) {
                runs.close();
                finish();
                return;
            }
            recognizer.stopListening();
            stopTimer = () -> {
                runs.close();
                finish();
            };
            main.postDelayed(stopTimer, FINAL_WAIT_MS);
        });
    }

    private void finish() {
        PluginCall call = stopCall;
        String text = runs.committed();
        teardown();
        if (call == null) return;
        JSObject answer = new JSObject();
        answer.put("text", text);
        call.resolve(answer);
    }

    @PluginMethod
    public void cancel(PluginCall call) {
        String id = call.getString("session");
        main.post(() -> {
            if (session != null && (id == null || id.equals(session))) teardown();
            call.resolve();
        });
    }

    private void teardown() {
        if (stopTimer != null) main.removeCallbacks(stopTimer);
        if (retryTimer != null) main.removeCallbacks(retryTimer);
        stopTimer = null;
        retryTimer = null;
        stopCall = null;
        session = null;
        if (recognizer != null) {
            recognizer.cancel();
            recognizer.destroy();
            recognizer = null;
        }
    }

    // Reading aloud

    @PluginMethod
    public void speak(PluginCall call) {
        String text = call.getString("text");
        String lang = call.getString("language");
        if (text == null || text.isEmpty() || text.length() > MAX_SPEECH || lang == null || lang.length() > MAX_FIELD) {
            call.reject("invalid_request", "invalid_request");
            return;
        }
        main.post(() -> whenVoice(() -> {
            if (!speaks()) {
                call.reject("failed", "failed");
                return;
            }
            // One reading at a time: the page reads its sentences one after another.
            spoke(speakId, "stopped");
            int found = voice.setLanguage(Locale.forLanguageTag(lang));
            if (found == TextToSpeech.LANG_MISSING_DATA || found == TextToSpeech.LANG_NOT_SUPPORTED) Log.i(TAG, "no voice for the language: the default reads");
            holdFocus();
            speakCall = call;
            speakId = UUID.randomUUID().toString();
            if (voice.speak(text, TextToSpeech.QUEUE_FLUSH, null, speakId) != TextToSpeech.SUCCESS) spokeFailed(speakId);
        }));
    }

    /** The voice service is bound and can read: not before it answered, nor after the app closed. */
    private boolean speaks() {
        return voice != null && Boolean.TRUE.equals(voiceReady);
    }

    /** Runs `then` once the voice service answered, binding it on first use. */
    private void whenVoice(Runnable then) {
        if (voice == null && voiceReady == null) bindVoice();
        if (voiceReady == null) afterVoice.add(then);
        else then.run();
    }

    private void bindVoice() {
        voice = new TextToSpeech(getContext(), (status) -> main.post(() -> {
            // The app may have closed while the service bound (`handleOnDestroy`): what waits is refused, nothing more.
            TextToSpeech made = voice;
            voiceReady = made != null && status == TextToSpeech.SUCCESS;
            if (made != null && !voiceReady) Log.w(TAG, "voice service not ready: " + status);
            if (made != null) {
                // Read as an assistant's speech, so the phone lowers music under it and a call outranks it.
                made.setAudioAttributes(attributes());
                made.setOnUtteranceProgressListener(new UtteranceProgressListener() {
                    @Override public void onStart(String id) {}
                    @Override public void onDone(String id) { main.post(() -> spoke(id, "done")); }
                    @Override public void onStop(String id, boolean interrupted) { main.post(() -> spoke(id, "stopped")); }
                    @Override @Deprecated public void onError(String id) { main.post(() -> spokeFailed(id)); }
                    @Override public void onError(String id, int code) { main.post(() -> spokeFailed(id)); }
                });
            }
            for (Runnable waiting : afterVoice) waiting.run();
            afterVoice.clear();
        }));
    }

    private static AudioAttributes attributes() {
        return new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANT).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build();
    }

    /**
     * Asks for the audio while the phone reads, others lowered under it. Only a lasting loss stops the reading: talk's own
     * recognizer takes the audio for a moment at each run it starts, which must not stop the answer it listens over; a
     * call ends talk through the app's pause and the recognizer's error.
     */
    private void holdFocus() {
        if (focus != null) return;
        AudioManager audio = (AudioManager) getContext().getSystemService(Context.AUDIO_SERVICE);
        if (audio == null) return;
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
            .setAudioAttributes(attributes())
            .setOnAudioFocusChangeListener((change) -> main.post(() -> {
                if (change == AudioManager.AUDIOFOCUS_LOSS) stopReading();
            }))
            .build();
        if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) Log.i(TAG, "audio focus not granted: the reading goes on");
    }

    private void releaseFocus() {
        if (focus == null) return;
        AudioManager audio = (AudioManager) getContext().getSystemService(Context.AUDIO_SERVICE);
        if (audio != null) audio.abandonAudioFocusRequest(focus);
        focus = null;
    }

    private void stopReading() {
        if (speaks()) voice.stop();
        spoke(speakId, "stopped");
        releaseFocus();
    }

    private void spoke(String id, String end) {
        if (id == null || !id.equals(speakId) || speakCall == null) return;
        PluginCall call = speakCall;
        speakCall = null;
        speakId = null;
        releaseFocus();
        JSObject answer = new JSObject();
        answer.put("end", end);
        call.resolve(answer);
    }

    private void spokeFailed(String id) {
        if (id == null || !id.equals(speakId) || speakCall == null) return;
        PluginCall call = speakCall;
        speakCall = null;
        speakId = null;
        releaseFocus();
        call.reject("failed", "failed");
    }

    @PluginMethod
    public void stopSpeaking(PluginCall call) {
        main.post(() -> {
            stopReading();
            call.resolve();
        });
    }

    /** The languages the phone has a voice for (`ko-KR`, `en-US`). */
    @PluginMethod
    public void voices(PluginCall call) {
        main.post(() -> whenVoice(() -> {
            Set<String> languages = new TreeSet<>();
            Set<Voice> all = speaks() ? voice.getVoices() : null;
            if (all != null) for (Voice one : all) languages.add(one.getLocale().toLanguageTag());
            JSObject answer = new JSObject();
            answer.put("languages", new JSArray(languages));
            call.resolve(answer);
        }));
    }

    // The app leaving the screen ends listening and reading: the page says so too, this is its backstop.
    @Override
    protected void handleOnPause() {
        main.post(() -> endAll("background"));
    }

    @Override
    protected void handleOnDestroy() {
        main.post(() -> {
            endAll("background");
            if (voice != null) voice.shutdown();
            voice = null;
            // A read waiting for the service is refused rather than left unanswered.
            voiceReady = false;
            for (Runnable waiting : afterVoice) waiting.run();
            afterVoice.clear();
        });
    }

    private void endAll(String reason) {
        if (session != null) {
            String id = session;
            if (stopCall != null) {
                runs.close();
                finish();
            } else {
                String text = runs.transcript();
                teardown();
                JSObject data = new JSObject();
                data.put("session", id);
                data.put("reason", reason);
                data.put("text", text);
                notifyListeners("ended", data);
            }
        }
        stopReading();
    }
}
