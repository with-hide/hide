package me.grab.hide.android;

import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.net.Uri;
import android.os.Build;
import android.view.HapticFeedbackConstants;
import androidx.browser.customtabs.CustomTabsClient;
import androidx.browser.customtabs.CustomTabsIntent;
import androidx.browser.customtabs.CustomTabsService;
import androidx.browser.customtabs.CustomTabsSession;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import java.util.ArrayList;
import java.util.List;

/**
 * What the web app asks of the app itself, the same calls as the iOS app's {@code HideApp}: its version, the pairing
 * link that opened it, the light or dark the page shows (which the system bars follow), a web page opened over the app and
 * a light tap under the finger; and, on Android alone, whether there is anything to go back from.
 */
@CapacitorPlugin(name = "HideApp")
public class HideAppPlugin extends Plugin {

    private final PairLinkInbox inbox = PairLinkInbox.shared();

    @Override
    public void load() {
        // The event carries no link: the page asks for it with `takeLink`, so a secret never travels in an event.
        inbox.setListener(() -> notifyListeners("link", new JSObject()));
    }

    @Override
    protected void handleOnDestroy() {
        inbox.setListener(null);
    }

    @PluginMethod
    public void info(PluginCall call) {
        JSObject answer = new JSObject();
        try {
            PackageInfo info = getContext().getPackageManager().getPackageInfo(getContext().getPackageName(), 0);
            answer.put("version", info.versionName == null ? "" : info.versionName);
            answer.put("build", String.valueOf(info.getLongVersionCode()));
        } catch (PackageManager.NameNotFoundException e) {
            answer.put("version", "");
            answer.put("build", "");
        }
        call.resolve(answer);
    }

    @PluginMethod
    public void takeLink(PluginCall call) {
        JSObject answer = new JSObject();
        String link = inbox.take();
        if (link != null) answer.put("link", link);
        call.resolve(answer);
    }

    @PluginMethod
    public void appearance(PluginCall call) {
        String scheme = call.getString("scheme", "");
        if (!scheme.equals("dark") && !scheme.equals("light") && !scheme.equals("system")) {
            call.reject("invalid_scheme", "invalid_scheme");
            return;
        }
        getActivity().runOnUiThread(() -> {
            ((ShellActivity) getActivity()).setAppearance(scheme);
            call.resolve();
        });
    }

    /** The page says whether it has anything to go back from ({@link ShellActivity#setGoesBack}). */
    @PluginMethod
    public void back(PluginCall call) {
        Boolean can = call.getBoolean("can");
        if (can == null) {
            call.reject("invalid_back", "invalid_back");
            return;
        }
        getActivity().runOnUiThread(() -> {
            ((ShellActivity) getActivity()).setGoesBack(can);
            call.resolve();
        });
    }

    /** One light tap under the finger, which Android leaves out where the person turned touch feedback off; it asks no permission. */
    @PluginMethod
    public void tapFelt(PluginCall call) {
        getActivity().runOnUiThread(() -> {
            int tap = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R ? HapticFeedbackConstants.CONFIRM : HapticFeedbackConstants.VIRTUAL_KEY;
            getBridge().getWebView().performHapticFeedback(tap);
            call.resolve();
        });
    }

    /**
     * Opens an https page in a browser's Custom Tab over the app and answers once Android took it; closing the tab shows
     * the page underneath, which was never left and goes on running ({@link WebTab}). Rejects {@code refused_address} for
     * an address {@link NavigationPolicy} does not send outside, {@code busy} while something already covers the page or the
     * person left it before the tab came, and {@code unavailable} on a phone with no browser.
     */
    @PluginMethod
    public void openWeb(PluginCall call) {
        String address = call.getString("url", "");
        if (NavigationPolicy.decide(address) != NavigationPolicy.Decision.OUTSIDE) {
            call.reject("refused_address", "refused_address");
            return;
        }
        ShellActivity activity = (ShellActivity) getActivity();
        activity.runOnUiThread(() -> {
            if (!activity.inFront()) {
                call.reject("busy", "busy");
                return;
            }
            Uri url = Uri.parse(address);
            String browser = browserWithTabs(activity);
            if (browser == null) {
                activity.webOpened(() -> {});
                show(call, activity, new Intent(Intent.ACTION_VIEW, url));
                return;
            }
            WebTab tab = new WebTab(activity, browser, (session) -> show(call, activity, tabOf(activity, browser, session, url)));
            GatedWebView page = (GatedWebView) getBridge().getWebView();
            WebTabService.tell(page::setUnderTab);
            activity.webOpened(() -> {
                WebTabService.tell(null);
                page.setUnderTab(false);
                tab.close();
            });
        });
    }

    /** Starts what shows the page, unless the person left the app since the press ({@link ShellActivity#opensWeb}). */
    private static void show(PluginCall call, ShellActivity activity, Intent page) {
        if (!activity.opensWeb()) {
            activity.webClosed();
            call.reject("busy", "busy");
            return;
        }
        try {
            activity.startActivity(page);
        } catch (ActivityNotFoundException e) {
            activity.webClosed();
            call.reject("unavailable", "unavailable");
            return;
        }
        call.resolve();
    }

    /** The person's default browser, or another browser that has tabs when theirs does not; null when none does. */
    private static String browserWithTabs(ShellActivity activity) {
        List<String> withTabs = new ArrayList<>();
        Intent service = new Intent(CustomTabsService.ACTION_CUSTOM_TABS_CONNECTION);
        for (ResolveInfo found : activity.getPackageManager().queryIntentServices(service, 0)) withTabs.add(found.serviceInfo.packageName);
        return CustomTabsClient.getPackageName(activity, withTabs);
    }

    /** A tab of {@code browser}, which it names, so an app that claims the address does not open in its place. */
    private static Intent tabOf(ShellActivity activity, String browser, CustomTabsSession session, Uri url) {
        Intent tab = new CustomTabsIntent.Builder(session)
            .setColorScheme(activity.dark() ? CustomTabsIntent.COLOR_SCHEME_DARK : CustomTabsIntent.COLOR_SCHEME_LIGHT)
            .setShowTitle(true)
            .build()
            .intent;
        WebTab.keepAlive(activity, tab);
        return tab.setPackage(browser).setData(url);
    }
}
