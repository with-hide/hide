package me.grab.hide.android;

import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.net.Uri;
import androidx.browser.customtabs.CustomTabsClient;
import androidx.browser.customtabs.CustomTabsIntent;
import androidx.browser.customtabs.CustomTabsService;
import androidx.lifecycle.Lifecycle;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import java.util.ArrayList;
import java.util.List;

/**
 * What the web app asks of the app itself, the same calls as the iOS app's {@code HideApp}: its version, the pairing
 * link that opened it, the light or dark the page shows (which the system bars follow), and a web page opened over the
 * app.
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

    /**
     * Opens an https page in a browser's Custom Tab over the app and answers once Android took it; closing the tab shows
     * the page underneath, which was never left. Rejects {@code refused_address} for an address {@link NavigationPolicy}
     * does not send outside, {@code busy} while something already covers the page, and {@code unavailable} on a phone
     * with no browser.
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
            if (!activity.getLifecycle().getCurrentState().isAtLeast(Lifecycle.State.RESUMED)) {
                call.reject("busy", "busy");
                return;
            }
            try {
                showWeb(activity, Uri.parse(address));
            } catch (ActivityNotFoundException e) {
                call.reject("unavailable", "unavailable");
                return;
            }
            call.resolve();
        });
    }

    /**
     * A tab of the person's default browser, or of another browser that has tabs when theirs does not; the default browser
     * itself when none does. The tab names its browser, so an app that claims the address does not open in its place.
     */
    private static void showWeb(ShellActivity activity, Uri url) {
        List<String> withTabs = new ArrayList<>();
        Intent service = new Intent(CustomTabsService.ACTION_CUSTOM_TABS_CONNECTION);
        for (ResolveInfo found : activity.getPackageManager().queryIntentServices(service, 0)) withTabs.add(found.serviceInfo.packageName);
        String browser = CustomTabsClient.getPackageName(activity, withTabs);
        if (browser == null) {
            activity.startActivity(new Intent(Intent.ACTION_VIEW, url));
            return;
        }
        CustomTabsIntent tab = new CustomTabsIntent.Builder()
            .setColorScheme(activity.dark() ? CustomTabsIntent.COLOR_SCHEME_DARK : CustomTabsIntent.COLOR_SCHEME_LIGHT)
            .setShowTitle(true)
            .build();
        tab.intent.setPackage(browser);
        tab.launchUrl(activity, url);
    }
}
