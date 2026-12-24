package me.grab.hide.android;

import java.net.URI;
import java.net.URISyntaxException;
import java.util.Locale;

/**
 * Where the web view may go, the twin of the iOS app's {@code NavigationPolicy}: one rule for a navigation and for a new
 * window ({@code window.open} and a link with a target, which the web view, making no second window, turns into a
 * navigation of its own).
 *
 * <p>Capacitor would hand every address outside the app to the system ({@code Intent.ACTION_VIEW}) whatever its scheme, so
 * a page could open {@code tel:}, {@code intent:} or another app's scheme, and it would load an address of the app's host
 * on another port. {@link ShellWebViewClient} carries out this answer instead: an address inside the app's origin loads,
 * an {@code https} address opens outside, anything else is cancelled.
 */
public final class NavigationPolicy {

    public enum Decision {
        /** The app's own origin, or a frame the page makes of itself: the web view loads it. */
        INSIDE,
        /** Any other https address, another port of the app's host included: a browser opens it, never the web view. */
        OUTSIDE,
        /** Every other scheme. */
        CANCEL,
    }

    private NavigationPolicy() {}

    /**
     * {@code https:x} and {@code https://user@:443/} name none. {@link URI#getHost} cannot say so: it is null for a real host
     * with an underscore too.
     */
    private static boolean namesAHost(URI url) {
        String authority = url.getRawAuthority();
        return authority != null && !authority.replaceFirst("^.*@", "").replaceFirst(":[0-9]*$", "").isEmpty();
    }

    public static Decision decide(String address) {
        URI url;
        try {
            url = new URI(address);
        } catch (URISyntaxException | NullPointerException e) {
            return Decision.CANCEL;
        }
        String scheme = url.getScheme() == null ? "" : url.getScheme().toLowerCase(Locale.ROOT);
        if (scheme.equals("about") || scheme.equals("blob")) return Decision.INSIDE;
        if (!scheme.equals("https") || !namesAHost(url)) return Decision.CANCEL;
        return BridgeGate.isAppOrigin(url) ? Decision.INSIDE : Decision.OUTSIDE;
    }
}
