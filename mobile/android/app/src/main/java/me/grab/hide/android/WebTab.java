package me.grab.hide.android;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import androidx.browser.customtabs.CustomTabsClient;
import androidx.browser.customtabs.CustomTabsServiceConnection;
import androidx.browser.customtabs.CustomTabsSession;
import java.util.function.Consumer;

/**
 * The app's session with the browser whose tab stands over it ({@code HideApp.openWeb}), which keeps the page's connection to
 * the computer. Android freezes an app a minute after another covers it. A browser that knows {@link #EXTRA_KEEP_ALIVE}, as
 * Chrome does, binds {@link WebTabService} for as long as its tab is on screen, which keeps the app running under the tab and
 * not once the person leaves the tab too; it does so only for a session of the app's own, held here from the press until the
 * app is in front again.
 */
final class WebTab extends CustomTabsServiceConnection {

    /** Chrome's own name for it, which the browser library has no constant for. */
    static final String EXTRA_KEEP_ALIVE = "android.support.customtabs.extra.KEEP_ALIVE";
    private static final String TAG = "HideWebTab";
    /** How long the browser has to answer before its tab opens without a session, which only the keeping needs. */
    private static final long SESSION_WITHIN_MS = 1_000;

    private final Context app;
    private final Handler main = new Handler(Looper.getMainLooper());
    /** False where the browser lets no other app bind its service, and there is nothing to let go. */
    private final boolean held;
    /** Opens the tab, with a session or with none; null once it was asked. */
    private Consumer<CustomTabsSession> opening;

    /** Asks {@code browser} for a session and calls {@code opening} once, on the main thread, whatever the browser does. */
    WebTab(Context context, String browser, Consumer<CustomTabsSession> opening) {
        app = context.getApplicationContext();
        this.opening = opening;
        boolean asked = true;
        boolean bound = false;
        try {
            bound = CustomTabsClient.bindCustomTabsService(app, browser, this);
        } catch (SecurityException e) {
            asked = false;
        }
        held = asked;
        main.postDelayed(this::openWithout, bound ? SESSION_WITHIN_MS : 0);
    }

    /** What the tab's intent carries for the browser to keep the app running under it. */
    static void keepAlive(Context context, Intent tab) {
        tab.putExtra(EXTRA_KEEP_ALIVE, new Intent(context, WebTabService.class));
    }

    @Override
    public void onCustomTabsServiceConnected(ComponentName name, CustomTabsClient client) {
        if (opening != null) open(client.newSession(null));
    }

    @Override
    public void onServiceDisconnected(ComponentName name) {}

    private void openWithout() {
        Log.w(TAG, "the browser gave no session; its tab opens without one");
        open(null);
    }

    private void open(CustomTabsSession session) {
        main.removeCallbacksAndMessages(null);
        Consumer<CustomTabsSession> asked = opening;
        opening = null;
        if (asked != null) asked.accept(session);
    }

    /** The app is in front again, was left before the tab came, or ends: a tab not open yet is told so, and the browser is let go. */
    void close() {
        open(null);
        if (held) app.unbindService(this);
    }
}
