package me.grab.hide.android;

import android.Manifest;
import android.content.Context;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.speech.RecognitionListener;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import android.speech.tts.Voice;
import android.util.Base64;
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
import java.io.IOException;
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
 * phone's own voice (`TextToSpeech`; Android's web view has no `speechSynthesis`) reads an answer aloud. A dictation the
 * computer hears too (`hears`) also hands the page the microphone's sound (`sound`), which the page sends to the person's own
 * computer inside its encrypted session; no sound reaches the page otherwise.
 *
 * <p>From Android 13 the phone's own recognizer reads a sound the app gives it, so the app opens the microphone itself
 * ({@link PhoneSound}): one microphone feeds the recognizer and the computer, and a pause neither ends the recognizer's run
 * nor sounds its tone. Before that, and for the phone's recognition service, the recognizer opens the microphone, and the
 * computer hears only where it hears alone. Where the computer hears too, a recognizer that fails ends only its words
 * (`wordless`).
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
    /** Who hears the session's microphone: `phone`, the computer too (`both`), or the `computer` alone. */
    private String hears = "phone";
    /** The microphone while the app holds it; null while a recognizer does. */
    private PhoneSound sound;
    /** The end the recognizer's run reads, kept until the next run or the session's end: the service may take it late. */
    private ParcelFileDescriptor runSound;
    /** A language whose words the phone could write once its speech data is downloaded; the system asks after the session. */
    private String wantsData;
    private final Set<String> askedData = new HashSet<>();
    /** The recognizer that asked for the data, kept for the next session: ending one at once drops what it asked. */
    private SpeechRecognizer asker;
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

    /** Whether one microphone feeds the phone's recognizer for `language` and the computer at once. */
    @PluginMethod
    public void abilities(PluginCall call) {
        String lang = call.getString("language", "");
        main.post(() -> {
            JSObject answer = new JSObject();
            answer.put("both", readsOurSound(lang));
            call.resolve(answer);
        });
    }

    private boolean onThePhone(String lang) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && SpeechRecognizer.isOnDeviceRecognitionAvailable(getContext()) && !offDevice.contains(lang);
    }

    /** The phone's own recognizer reads a sound given to it from Android 13. */
    private boolean readsOurSound(String lang) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && onThePhone(lang);
    }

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
        String asked = call.getString("hears", "phone");
        boolean alone = "computer".equals(asked);
        boolean local = !alone && onThePhone(lang);
        if (!alone && !local && !SpeechRecognizer.isRecognitionAvailable(getContext())) {
            call.reject("unavailable", "unavailable");
            return;
        }
        // A talk reads aloud while it listens, which the recognizer's own microphone is tuned for.
        boolean ours = alone || (readsOurSound(lang) && !Boolean.TRUE.equals(call.getBoolean("talk", false)));
        session = call.getString("session");
        language = lang;
        hears = ours ? asked : "phone";
        runs = new SpeechRuns();
        onDevice = local;
        if (ours && !openMicrophone()) {
            teardown();
            call.reject("microphone_missing", "microphone_missing");
            return;
        }
        if (alone) {
            // The computer hears: no service of the phone's does.
            JSObject answer = new JSObject();
            answer.put("onDevice", true);
            call.resolve(answer);
            return;
        }
        if (onDevice && asker != null) {
            recognizer = asker;
            asker = null;
        } else {
            recognizer = onDevice ? SpeechRecognizer.createOnDeviceSpeechRecognizer(getContext()) : SpeechRecognizer.createSpeechRecognizer(getContext());
        }
        recognizer.setRecognitionListener(new Listener());
        startRun();
        JSObject answer = new JSObject();
        answer.put("onDevice", onDevice);
        call.resolve(answer);
    }

    /** Opens the app's own microphone for this session: its sound goes to the page while the computer hears, its loudness always. */
    private boolean openMicrophone() {
        String id = session;
        SoundChunks chunks = hears.equals("phone") ? null : new SoundChunks((chunk, last) -> {
            JSObject data = new JSObject();
            data.put("session", id);
            data.put("data", Base64.encodeToString(chunk, Base64.NO_WRAP));
            data.put("last", last);
            main.post(() -> notifyListeners("sound", data));
        });
        sound = PhoneSound.open(new PhoneSound.Heard() {
            @Override
            public void sound(byte[] heard, int length) {
                if (chunks != null) chunks.append(heard, length);
                double level = PhoneSound.level(heard, length);
                main.post(() -> {
                    if (!id.equals(session)) return;
                    JSObject data = new JSObject();
                    data.put("session", id);
                    data.put("level", level);
                    notifyListeners("level", data);
                });
            }

            @Override
            public void ended(boolean failed) {
                if (chunks != null) chunks.finish();
                main.post(() -> {
                    if (!id.equals(session)) return;
                    if (stopCall == null) {
                        if (failed) end("microphone_missing");
                    } else if (recognizer == null || retryTimer != null) {
                        // No recognizer writes last words: the answer follows the last sound.
                        runs.close();
                        finish();
                    }
                });
            }
        });
        if (sound == null) return false;
        holdFocus();
        return true;
    }

    private void closeRunSound() {
        if (runSound == null) return;
        try {
            runSound.close();
        } catch (IOException error) {
            Log.i(TAG, "a run's sound closed late");
        }
        runSound = null;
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
        if (sound != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            closeRunSound();
            try {
                runSound = sound.pipe();
            } catch (IOException error) {
                Log.w(TAG, "no pipe for the recognizer", error);
                endWords("failed");
                return;
            }
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, runSound);
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1);
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT);
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, PhoneSound.RATE);
            // The run lasts as long as its sound: a pause ends a segment, not the listening.
            intent.putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE);
        }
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
            // The app's own microphone tells its own loudness.
            if (!current() || sound != null || now - lastLevel < LEVEL_INTERVAL_MS) return;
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

        /** A segment of a run on the app's own sound closed: its words stand, and the run goes on. */
        @Override
        public void onSegmentResults(Bundle results) {
            if (!current()) return;
            runs.heard(first(results));
            runs.close();
            heard();
        }

        @Override
        public void onEndOfSegmentedSession() {
            if (current()) runEnded(SpeechRuns.NO_ERROR);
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
        Log.w(TAG, "recognition ended: " + next.end + " (" + error + ")");
        if (next.end.equals("left_device")) offDevice.add(language);
        if (error == SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE && askedData.add(language)) wantsData = language;
        endWords(next.end);
    }

    /** The recognizer writes no more: the session ends with it, unless the computer hears the same sound and goes on. */
    private void endWords(String reason) {
        if (!hears.equals("both")) {
            end(reason);
            return;
        }
        dropRecognizer();
        sound.closePipe();
        JSObject data = new JSObject();
        data.put("session", session);
        data.put("reason", reason);
        notifyListeners("wordless", data);
    }

    /** The session ends by itself and says why, with what it had written. */
    private void end(String reason) {
        String id = session;
        String text = runs.transcript();
        teardown();
        JSObject data = new JSObject();
        data.put("session", id);
        data.put("reason", reason);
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
            if (sound != null) {
                // The recognizer reads to its sound's end and writes its last words; without one, the last sound answers.
                sound.stop();
                stopTimer = () -> {
                    runs.close();
                    finish();
                };
                main.postDelayed(stopTimer, FINAL_WAIT_MS);
                return;
            }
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
            // A stop still waiting for its last words is answered with what there is, and the next press finds the microphone free.
            if (session != null && (id == null || id.equals(session))) {
                if (stopCall != null) {
                    runs.close();
                    finish();
                } else {
                    teardown();
                }
            }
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
        hears = "phone";
        if (sound != null) {
            sound.stop();
            sound = null;
            if (speakCall == null) releaseFocus();
        }
        dropRecognizer();
        if (wantsData != null) askForData();
    }

    private void dropRecognizer() {
        if (recognizer != null) {
            recognizer.cancel();
            recognizer.destroy();
            recognizer = null;
        }
        closeRunSound();
    }

    /** Has the system offer the language's speech data, once an app's life, so a later dictation shows its words as they are said. */
    private void askForData() {
        String lang = wantsData;
        wantsData = null;
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return;
        if (asker == null) asker = SpeechRecognizer.createOnDeviceSpeechRecognizer(getContext());
        asker.triggerModelDownload(new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).putExtra(RecognizerIntent.EXTRA_LANGUAGE, lang));
        // Once it is there the phone's own recognizer is tried again.
        offDevice.remove(lang);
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
                // A call takes the app's own microphone, which would hear silence. The recognizer may take the audio for itself as
                // its run starts, which is no reason to stop.
                if (sound != null && change != AudioManager.AUDIOFOCUS_GAIN && audio.getMode() != AudioManager.MODE_NORMAL) endAll("interrupted");
            }))
            .build();
        if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) Log.i(TAG, "audio focus not granted: the reading goes on");
    }

    private void releaseFocus() {
        // A reading that ends leaves the audio with the app's own microphone while that is open.
        if (focus == null || sound != null) return;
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
            if (asker != null) asker.destroy();
            asker = null;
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
