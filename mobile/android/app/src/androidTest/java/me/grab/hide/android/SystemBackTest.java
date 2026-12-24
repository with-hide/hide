package me.grab.hide.android;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.webkit.WebView;
import androidx.lifecycle.Lifecycle;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;

/**
 * The system back on the app's own page, its sample computer: an open sheet closes, then the screen goes back to its list,
 * and on the list the press is Android's own, which leaves the app. The page says which it is as it moves, so leave out
 * {@code HideApp.back} on either side and the last step fails.
 */
@RunWith(AndroidJUnit4.class)
public class SystemBackTest {

    private ActivityScenario<ShellTestActivity> scenario;
    private WebView webView;

    @Before
    public void start() throws InterruptedException {
        scenario = ActivityScenario.launch(ShellTestActivity.class);
        AtomicReference<WebView> view = new AtomicReference<>();
        scenario.onActivity((activity) -> view.set(activity.getBridge().getWebView()));
        webView = view.get();
        until("the start page", "location.origin === 'https://localhost' && document.readyState === 'complete'");
        PageScript.run(webView, "fetch('/protocols.json').then((one) => one.json()).then((all) => { location.href = `/p/${Math.max(...all)}/?demo=1`; }); true");
        until("the sample computer's list", onView("[data-phone-tab=\"prs\"]"));
    }

    @After
    public void end() {
        if (scenario != null) scenario.close();
    }

    @Test
    public void closesTheSheetThenTheScreenThenLeavesTheApp() throws Exception {
        press("[data-phone-tab=\"prs\"]");
        until("the list alone leaves back to Android", "!document.querySelector('[data-phone-moving]')", false);
        press("[data-phone-pr]");
        until("a pull request over its list", onView("[data-phone-pr-delegate]"), true);
        press("[data-phone-pr-delegate]");
        until("the sheet over it", "!!document.querySelector('[data-slot=\"sheet-content\"][data-state=\"open\"]')", true);

        back();
        until("the sheet closed and the pull request still there", "!document.querySelector('[data-slot=\"sheet-content\"]') && " + onView("[data-phone-pr-delegate]"), true);
        back();
        until("the list again", onView("[data-phone-tab=\"prs\"]"), false);
        assertEquals(Lifecycle.State.RESUMED, scenario.getState());
        back();
        long deadline = SystemClock.uptimeMillis() + 10_000;
        while (scenario.getState() == Lifecycle.State.RESUMED && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(100); // wait-ok: the next look at whether the app was left
        }
        assertFalse("the app was left", scenario.getState() == Lifecycle.State.RESUMED);
    }

    @Test
    public void anotherPageStartsWithTheBackItsOwnToAnswer() throws Exception {
        until("the list leaves back to Android", "true", false);
        // A page with no script of ours, as a bundle published before the page said anything of its back is to the app.
        scenario.onActivity((activity) -> webView.loadDataWithBaseURL("https://localhost/an-older-bundle", "<!doctype html><title>older</title>", "text/html", "utf-8", null));
        until("a page that says nothing of its back", "document.title === 'older'", true);
    }

    /** The page's tap under the finger is answered; whether a finger feels it only a phone tells. */
    @Test
    public void answersTheTap() throws Exception {
        PageScript.run(webView, "Capacitor.nativePromise('HideApp', 'tapFelt').then(() => { window.tapped = 'yes'; }, (error) => { window.tapped = String(error.code); }); true");
        until("the tap answered", "window.tapped === 'yes'");
    }

    /** Whether the page shows an element of the screen on view. */
    private static String onView(String selector) {
        return "!document.querySelector('[data-phone-moving]') && [...document.querySelectorAll('[data-phone-page=\"top\"] " + selector + "')].some((one) => one.getClientRects().length > 0)";
    }

    private void press(String selector) throws InterruptedException {
        PageScript.run(webView, "document.querySelector('[data-phone-page=\"top\"] " + selector + "').click(); true");
    }

    private static void back() {
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);
    }

    private void until(String what, String reached) throws InterruptedException {
        long deadline = SystemClock.uptimeMillis() + 30_000;
        while (!"true".equals(PageScript.read(webView, reached))) {
            assertTrue("never reached " + what, SystemClock.uptimeMillis() < deadline);
            SystemClock.sleep(100); // wait-ok: the next look at the page
        }
    }

    /** {@code reached} on the page, and the app keeping the system back for it, or leaving it to Android. */
    private void until(String what, String reached, boolean goesBack) throws InterruptedException {
        until(what, reached);
        AtomicBoolean keeps = new AtomicBoolean();
        long deadline = SystemClock.uptimeMillis() + 10_000;
        do {
            scenario.onActivity((activity) -> keeps.set(activity.getOnBackPressedDispatcher().hasEnabledCallbacks()));
            if (keeps.get() == goesBack) return;
            SystemClock.sleep(100); // wait-ok: the next look at what the page told the app
        } while (SystemClock.uptimeMillis() < deadline);
        throw new AssertionError(what + ": the app " + (keeps.get() ? "keeps" : "leaves") + " the system back");
    }
}
