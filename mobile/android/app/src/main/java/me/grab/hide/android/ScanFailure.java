package me.grab.hide.android;

import com.google.android.gms.common.ConnectionResult;
import com.google.mlkit.common.MlKitException;

/**
 * Why Google's code scanner could not open, as the code {@link HideScannerPlugin} rejects with, so the page says what the
 * person can do instead of pointing at a camera permission the app does not have.
 *
 * <ul>
 *   <li>{@link #DOWNLOADING}: Play services is still fetching the scanner's module (ML Kit's {@code UNAVAILABLE}, or
 *       Play services updating itself); the same tap works a little later.</li>
 *   <li>{@link #PLAY_SERVICES}: Google Play services is missing, disabled or too old to give the scanner; only the
 *       pasted link pairs this phone.</li>
 *   <li>{@link #BUSY}: another scan is already open.</li>
 *   <li>{@link #UNAVAILABLE}: anything else; the exception's code goes to the log.</li>
 * </ul>
 *
 * Only the libraries' constants are read here, which the compiler writes in as numbers, so the JVM tests run it without
 * ML Kit or Play services.
 */
final class ScanFailure {

    static final String DOWNLOADING = "scanner_downloading";
    static final String PLAY_SERVICES = "play_services_unavailable";
    static final String BUSY = "busy";
    static final String CANCELLED = "cancelled";
    static final String UNAVAILABLE = "unavailable";

    private ScanFailure() {}

    /** An ML Kit failure of the scanner ({@code MlKitException.getErrorCode()}). */
    static String ofMlKit(int code) {
        switch (code) {
            case MlKitException.UNAVAILABLE:
                return DOWNLOADING;
            case MlKitException.CODE_SCANNER_GOOGLE_PLAY_SERVICES_VERSION_TOO_OLD:
                return PLAY_SERVICES;
            case MlKitException.CODE_SCANNER_TASK_IN_PROGRESS:
                return BUSY;
            case MlKitException.CODE_SCANNER_CANCELLED:
                return CANCELLED;
            default:
                return UNAVAILABLE;
        }
    }

    /** A Play services status: {@code GoogleApiAvailability}'s answer or an {@code ApiException}'s status code. */
    static String ofPlayServices(int status) {
        switch (status) {
            case ConnectionResult.SERVICE_UPDATING:
                return DOWNLOADING;
            case ConnectionResult.SERVICE_MISSING:
            case ConnectionResult.SERVICE_VERSION_UPDATE_REQUIRED:
            case ConnectionResult.SERVICE_DISABLED:
            case ConnectionResult.SERVICE_INVALID:
            case ConnectionResult.API_UNAVAILABLE:
            case ConnectionResult.SERVICE_MISSING_PERMISSION:
                return PLAY_SERVICES;
            default:
                return UNAVAILABLE;
        }
    }
}
