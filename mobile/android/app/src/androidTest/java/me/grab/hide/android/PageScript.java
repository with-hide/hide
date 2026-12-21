package me.grab.hide.android;

import android.webkit.WebView;
import androidx.test.platform.app.InstrumentationRegistry;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/** A test's scripts in the page of the app's web view. */
final class PageScript {

    private PageScript() {}

    /** Runs a script that acts, once, and answers its value as JSON. */
    static String run(WebView webView, String script) throws InterruptedException {
        String value = ask(webView, script, 10);
        if (value == null) throw new AssertionError("the web view did not answer: " + script);
        return value;
    }

    /**
     * Answers the value of a script that only reads, as JSON. The web view drops the answer of a script it was given while
     * one page took another's place, so a read with no answer is made again.
     */
    static String read(WebView webView, String script) throws InterruptedException {
        for (int attempt = 0; attempt < 5; attempt++) {
            String value = ask(webView, script, 2);
            if (value != null) return value;
        }
        throw new AssertionError("the web view did not answer: " + script);
    }

    /** The script's value, or null when no answer came in {@code seconds}; a script's own null is {@code "null"}. */
    private static String ask(WebView webView, String script, int seconds) throws InterruptedException {
        CountDownLatch done = new CountDownLatch(1);
        AtomicReference<String> value = new AtomicReference<>();
        InstrumentationRegistry.getInstrumentation().runOnMainSync(() -> webView.evaluateJavascript(script, (result) -> {
            value.set(String.valueOf(result));
            done.countDown();
        }));
        return done.await(seconds, TimeUnit.SECONDS) ? value.get() : null;
    }
}
