package me.grab.hide.android;

import android.annotation.SuppressLint;
import android.content.Context;
import android.util.AttributeSet;
import android.util.Log;
import com.getcapacitor.CapacitorWebView;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

/**
 * The app's web view, Capacitor's with two changes. It takes no Java object into a page. A Java object answers every frame,
 * the sandboxed one that draws agent-made HTML among them. Capacitor 8.6 puts one in for its bridge when it cannot add its
 * web message listener ({@code MessageHandler}), and two of its plugins put one in each; refused here, none is ever in a
 * page. The web view keeps the names it refused, so {@link ShellActivity} can tell that Capacitor fell back to its Java
 * object bridge and make no bridge at all.
 *
 * <p>And it does not tell the page that the app is covered while the browser's tab stands over it ({@link WebTab}): Chromium
 * freezes a page that is hidden for some minutes, one in newer versions, and with it the page's connection to the computer.
 *
 * <p>{@code res/layout/capacitor_bridge_layout_main.xml} puts it in place of Capacitor's: the app's layout of that name
 * replaces the library's.
 */
public class GatedWebView extends CapacitorWebView {

    private static final String TAG = "HideBridge";

    private final Set<String> refused = ConcurrentHashMap.newKeySet();
    /** The browser's tab stands over the app, whose page goes on as if it were seen. */
    private boolean underTab;
    /** The app was covered meanwhile, which the page is told only as the tab is gone. */
    private boolean covered;

    public GatedWebView(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    @SuppressLint("JavascriptInterface")
    @Override
    public void addJavascriptInterface(Object object, String name) {
        refused.add(name);
        Log.w(TAG, "java object refused: " + name);
    }

    /** Off, the page hears that it was away, so what it does on its return it does here too. */
    void setUnderTab(boolean under) {
        underTab = under;
        if (under || !covered) return;
        covered = false;
        super.onWindowVisibilityChanged(GONE);
    }

    @Override
    protected void onWindowVisibilityChanged(int visibility) {
        covered = underTab && visibility != VISIBLE;
        if (!covered) super.onWindowVisibilityChanged(visibility);
    }

    /** True once something tried to put a Java object of this name into the page. */
    boolean refused(String name) {
        return refused.contains(name);
    }
}
