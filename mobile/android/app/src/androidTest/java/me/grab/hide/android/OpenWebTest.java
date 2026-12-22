package me.grab.hide.android;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.os.IBinder;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.view.View;
import android.webkit.WebView;
import androidx.browser.customtabs.CustomTabsIntent;
import androidx.browser.customtabs.CustomTabsSessionToken;
import androidx.lifecycle.Lifecycle;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import com.getcapacitor.JSObject;
import com.getcapacitor.PluginCall;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONObject;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;

/**
 * {@code HideApp.openWeb} as the page reaches it, through Capacitor's real bridge in the app's own activity: what the app
 * asks Android to open, on the emulator's image, whose one browser (Chrome) has Custom Tabs. A monitor takes the request in
 * the browser's place, so no test waits on the internet, except where the browser has to cover the app.
 */
@RunWith(AndroidJUnit4.class)
public class OpenWebTest {

    private static final String BROWSER = "com.android.chrome";
    private static final String PAGE = """
        <!doctype html><meta charset="utf-8"><body><script>
        window.answers = [];
        window.ask = (url) => { Capacitor.nativePromise('HideApp', 'openWeb', { url }).then(() => answers.push('opened'), (e) => answers.push(e.code)); };
        </script>
        """;

    private final Instrumentation instrumentation = InstrumentationRegistry.getInstrumentation();
    private final List<Intent> asked = new CopyOnWriteArrayList<>();
    private volatile boolean browserStarts;
    private final Instrumentation.ActivityMonitor browser = new Instrumentation.ActivityMonitor() {
        @Override
        public Instrumentation.ActivityResult onStartActivity(Intent intent) {
            // The scenario covers the app with an activity of its own, which starts as always.
            if (!Intent.ACTION_VIEW.equals(intent.getAction())) return null;
            asked.add(intent);
            if (browserStarts) return null;
            return new Instrumentation.ActivityResult(Activity.RESULT_CANCELED, null);
        }
    };
    private ActivityScenario<ShellActivity> scenario;
    private WebView webView;

    @Before
    public void start() throws Exception {
        scenario = ActivityScenario.launch(ShellActivity.class);
        // After the launch, which the monitor would take too.
        instrumentation.addMonitor(browser);
        AtomicReference<WebView> view = new AtomicReference<>();
        scenario.onActivity((activity) -> {
            view.set(activity.getBridge().getWebView());
            view.get().loadDataWithBaseURL("https://localhost/open-web-test", PAGE, "text/html", "utf-8", null);
        });
        webView = view.get();
        until("typeof window.ask === 'function'");
        // Once the app's own page is gone, which sets its own choice as it starts.
        scenario.onActivity((activity) -> activity.setAppearance("dark"));
    }

    @After
    public void end() throws Exception {
        shell("pm enable " + BROWSER);
        if (scenario == null) return;
        instrumentation.removeMonitor(browser);
        scenario.close();
    }

    @Test
    public void thePageFindsTheCallAndAnHttpsPageOpensInABrowsersTab() throws Exception {
        String has = "Capacitor.PluginHeaders.find((p) => p.name === 'HideApp').methods.some((m) => m.name === '%s')";
        assertEquals("true", PageScript.read(webView, has.formatted("openWeb")));
        assertEquals("false", PageScript.read(webView, has.formatted("noSuchMethod")));

        assertEquals("opened", ask("'https://example.com/docs?a=1#b'"));
        assertEquals(1, asked.size());
        Intent tab = asked.get(0);
        assertEquals(Intent.ACTION_VIEW, tab.getAction());
        assertEquals("https://example.com/docs?a=1#b", tab.getDataString());
        assertEquals(BROWSER, tab.getPackage());
        // What makes a browser show a tab over the app instead of its own window.
        assertTrue(tab.hasExtra(CustomTabsIntent.EXTRA_SESSION));
        assertEquals("a task of its own would not close back to the app", 0, tab.getFlags() & Intent.FLAG_ACTIVITY_NEW_TASK);
        assertEquals(CustomTabsIntent.COLOR_SCHEME_DARK, tab.getIntExtra(CustomTabsIntent.EXTRA_COLOR_SCHEME, -1));
    }

    @Test
    public void thePageGoesOnUnderTheTabWhileTheBrowserKeepsTheAppAndHearsThatThePersonLeftBoth() throws Exception {
        // The real browser: the monitor's answer in its place would bring the app's activity to the front again.
        browserStarts = true;
        assertEquals("opened", ask("'https://localhost:9/'"));
        // What Chrome asks for before it binds the app's service under its tab: a session of the app's own, which only a
        // held connection keeps, and a service another app may bind.
        assertNotNull(CustomTabsSessionToken.getSessionTokenFromIntent(asked.get(0)));
        Intent keeper = asked.get(0).getParcelableExtra("android.support.customtabs.extra.KEEP_ALIVE");
        assertTrue(instrumentation.getTargetContext().getPackageManager().getServiceInfo(keeper.getComponent(), 0).exported);
        untilHeld(true);
        untilWindowGone();

        // Bound here as Chrome binds it once its own first-run screens are past, which this test does not wait for.
        ServiceConnection binding = new ServiceConnection() {
            @Override
            public void onServiceConnected(ComponentName name, IBinder binder) {}

            @Override
            public void onServiceDisconnected(ComponentName name) {}
        };
        assertTrue(instrumentation.getTargetContext().bindService(keeper, binding, Context.BIND_AUTO_CREATE));
        until("document.visibilityState === 'visible'");

        shell("input keyevent KEYCODE_HOME");
        instrumentation.getTargetContext().unbindService(binding);
        until("document.visibilityState === 'hidden'");

        shell("am start -n " + instrumentation.getTargetContext().getPackageName() + "/" + ShellActivity.class.getName());
        untilFront(true);
        until("document.visibilityState === 'visible'");
        untilHeld(false);
    }

    @Test
    public void aPersonWhoLeavesBeforeTheTabComesFindsNoTabAndTheBrowserIsLetGo() throws Exception {
        AtomicReference<String> answer = new AtomicReference<>();
        PluginCall call = new PluginCall(null, "HideApp", "1", "openWeb", new JSObject().put("url", "https://example.com/")) {
            @Override
            public void resolve() {
                answer.set("opened");
            }

            @Override
            public void reject(String message, String code) {
                answer.set(code);
            }
        };
        // In one turn of the main thread, which the browser's own answer waits behind.
        scenario.onActivity((activity) -> {
            ((HideAppPlugin) activity.getBridge().getPlugin("HideApp").getInstance()).openWeb(call);
            instrumentation.callActivityOnPause(activity);
        });
        long deadline = SystemClock.uptimeMillis() + 30_000;
        while (answer.get() == null) {
            if (SystemClock.uptimeMillis() > deadline) throw new AssertionError("the call was never answered");
            SystemClock.sleep(100); // wait-ok: the next look at the answer
        }
        assertEquals("busy", answer.get());
        assertTrue(asked.toString(), asked.isEmpty());
        untilHeld(false);
    }

    @Test
    public void anAddressThatIsNotAnHttpsPageOpensNothing() throws Exception {
        for (String url : List.of("'http://example.com/'", "'tel:+15550100'", "'intent://x#Intent;scheme=https;end'", "'https://localhost/'", "'https:'", "''", "undefined")) {
            assertEquals(url, "refused_address", ask(url));
        }
        assertTrue(asked.toString(), asked.isEmpty());
    }

    @Test
    public void aSecondPageIsRefusedWhileTheAppIsCovered() throws Exception {
        // Two presses at once: the second comes before Android has paused the app for the browser it is starting.
        browserStarts = true;
        PageScript.run(webView, "ask('https://localhost:9/first'); ask('https://localhost:9/second')");
        until("answers.length === 2");
        assertEquals("\"busy,opened\"", PageScript.read(webView, "answers.sort().join()"));
        untilFront(false);
        assertEquals("busy", ask("'https://localhost:9/second'"));
        assertEquals(1, asked.size());

        browserStarts = false;
        shell("am force-stop " + BROWSER);
        untilFront(true);
        assertEquals("opened", ask("'https://localhost:9/second'"));
    }

    @Test
    public void withoutABrowserWithTabsTheSystemIsAskedAndWithNoBrowserThePageIsTold() throws Exception {
        shell("pm disable-user --user 0 " + BROWSER);
        assertEquals("opened", ask("'https://example.com/'"));
        assertNotNull(asked.get(0).getData());
        assertNull(asked.get(0).getPackage());
        assertFalse(asked.get(0).hasExtra(CustomTabsIntent.EXTRA_SESSION));

        // The person is back in the app, and the same request reaches Android itself, which has no app for it now.
        scenario.moveToState(Lifecycle.State.STARTED);
        scenario.moveToState(Lifecycle.State.RESUMED);
        instrumentation.removeMonitor(browser);
        assertEquals("unavailable", ask("'https://example.com/'"));
    }

    /** The page's call with {@code url}, a script expression, and what it was answered. */
    private String ask(String url) throws Exception {
        PageScript.run(webView, "window.answers = []; ask(" + url + ")");
        until("answers.length === 1");
        return new JSONObject("{\"v\":" + PageScript.read(webView, "answers[0]") + "}").getString("v");
    }

    /** Until the app is in front, or no longer is. */
    private void untilFront(boolean front) {
        long deadline = SystemClock.uptimeMillis() + 30_000;
        while ((scenario.getState() == Lifecycle.State.RESUMED) != front) {
            if (SystemClock.uptimeMillis() > deadline) throw new AssertionError("the app never " + (front ? "came to the front" : "was covered"));
            SystemClock.sleep(100); // wait-ok: the next look at the app's own state
        }
    }

    private void untilWindowGone() {
        AtomicReference<Integer> window = new AtomicReference<>();
        long deadline = SystemClock.uptimeMillis() + 30_000;
        do {
            if (SystemClock.uptimeMillis() > deadline) throw new AssertionError("the app's window never went away");
            SystemClock.sleep(100); // wait-ok: the next look at the window's own state
            instrumentation.runOnMainSync(() -> window.set(webView.getWindowVisibility()));
        } while (window.get() == View.VISIBLE);
    }

    /** Until Android lists the app among those bound to the browser's tab service, or no longer does. */
    private void untilHeld(boolean held) throws Exception {
        String app = instrumentation.getTargetContext().getPackageName();
        long deadline = SystemClock.uptimeMillis() + 30_000;
        while (shell("dumpsys activity services " + BROWSER).contains(app + "/") != held) {
            if (SystemClock.uptimeMillis() > deadline) throw new AssertionError("the browser was " + (held ? "never held" : "never let go"));
            SystemClock.sleep(100); // wait-ok: the next look at Android's own list
        }
    }

    private void until(String condition) throws Exception {
        long deadline = SystemClock.uptimeMillis() + 30_000;
        while (!"true".equals(PageScript.read(webView, "Boolean(" + condition + ")"))) {
            if (SystemClock.uptimeMillis() > deadline) throw new AssertionError("the page never reached " + condition);
            SystemClock.sleep(100); // wait-ok: the next look at the page
        }
    }

    /** Runs a shell command to its end and answers what it printed. */
    private String shell(String command) throws Exception {
        try (InputStream output = new ParcelFileDescriptor.AutoCloseInputStream(instrumentation.getUiAutomation().executeShellCommand(command))) {
            return new String(output.readAllBytes(), StandardCharsets.UTF_8);
        }
    }
}
