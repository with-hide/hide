package me.grab.hide.android;

import java.net.URI;
import java.net.URISyntaxException;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

/**
 * A Hide pairing link that arrived from outside the app (an App Link from a QR the camera app read, a link in a message)
 * or from the code scanner: the twin of the iOS app's {@code PairLink}.
 *
 * <p>The pairing secret rides in the fragment, {@code https://app.withhide.dev/#pair=<base64url>} (docs/RELAY_PROTOCOL.md).
 * Native code only checks the shape, so a link of another form never reaches the web view at all; the web app decodes it
 * with the same decoder as a scanned QR, which is what validates it, and a person presses Connect. A scanned code that is
 * not one is answered only with its {@link Refusal}, never its text.
 */
public final class PairLink {

    public static final String HOST = "app.withhide.dev";
    public static final int MAX_BYTES = 1024;
    private static final String PREFIX = "pair=";

    private PairLink() {}

    /**
     * Why a scanned code is not a pairing link, as the scanner rejects it: an older Hide's QR (the {@code /m/} page a Mac
     * on Tailscale showed, which this app cannot open) or anything else.
     */
    public enum Refusal {
        NOT_HIDE("not_hide_qr"),
        OLD_HIDE("old_hide_qr");

        public final String code;

        Refusal(String code) {
            this.code = code;
        }
    }

    /** The link as given when it is exactly a pairing link, null for anything else. */
    public static String accept(String text) {
        if (text == null || text.getBytes(StandardCharsets.UTF_8).length > MAX_BYTES) return null;
        URI url;
        try {
            url = new URI(text);
        } catch (URISyntaxException e) {
            return null;
        }
        String host = url.getHost();
        String path = url.getRawPath();
        String fragment = url.getRawFragment();
        if (!"https".equals(url.getScheme()) || host == null || !HOST.equals(host.toLowerCase(Locale.ROOT))) return null;
        if (url.getPort() != -1 || url.getRawUserInfo() != null || url.getRawQuery() != null) return null;
        if (path != null && !path.isEmpty() && !path.equals("/")) return null;
        return pairFragment(fragment) ? text : null;
    }

    /** Why a code that {@link #accept} refused is not one: an older Hide's QR, {@code https://<host>/m/#pair=<base64url>}, or not Hide's. */
    public static Refusal refusal(String text) {
        if (text == null || text.getBytes(StandardCharsets.UTF_8).length > MAX_BYTES) return Refusal.NOT_HIDE;
        URI url;
        try {
            url = new URI(text);
        } catch (URISyntaxException e) {
            return Refusal.NOT_HIDE;
        }
        boolean old = "https".equals(url.getScheme()) && url.getHost() != null && "/m/".equals(url.getRawPath()) && pairFragment(url.getRawFragment());
        return old ? Refusal.OLD_HIDE : Refusal.NOT_HIDE;
    }

    /** {@code pair=} and a non-empty base64url payload. */
    private static boolean pairFragment(String fragment) {
        if (fragment == null || !fragment.startsWith(PREFIX) || fragment.length() == PREFIX.length()) return false;
        for (int i = PREFIX.length(); i < fragment.length(); i++) {
            char c = fragment.charAt(i);
            boolean base64url = (c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || c == '-' || c == '_';
            if (!base64url) return false;
        }
        return true;
    }
}
