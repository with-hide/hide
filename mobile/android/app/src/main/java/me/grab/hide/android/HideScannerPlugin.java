package me.grab.hide.android;

import android.util.Log;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import com.google.android.gms.common.ConnectionResult;
import com.google.android.gms.common.GoogleApiAvailability;
import com.google.android.gms.common.moduleinstall.ModuleInstall;
import com.google.android.gms.common.moduleinstall.ModuleInstallRequest;
import com.google.mlkit.common.MlKitException;
import com.google.mlkit.vision.barcode.common.Barcode;
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions;
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning;

/**
 * The scanner behind the QR scan button, the same call as the iOS app's {@code HideScanner}: the text of one Hide
 * pairing link ({@link PairLink}), which the web app decodes with the decoder every pairing uses.
 *
 * <p>Google's code scanner draws the camera screen in Google Play services and gives the app only the code it read, so
 * the app asks for no camera permission and draws no screen of its own; the words the page sends ({@code text}, which
 * the iOS scanner draws) are checked as iOS checks them and not shown. The scanner closes on the first code it reads: a
 * code that is not a pairing link is rejected with its {@link PairLink.Refusal} code ({@code not_hide_qr} or
 * {@code old_hide_qr}), never its text, and the page says why, as the iOS scanner does. Closing it answers
 * {@code cancelled}.
 *
 * <p>The scanner's screen is a Play services module fetched on demand. The app asks for it ahead of the first scan, for
 * every install source: the manifest's {@code com.google.mlkit.vision.DEPENDENCIES} ({@code barcode_ui}) has Play fetch it
 * with an install from the store, and {@link #fetchScanner} asks Play services for it when the app starts (an adb or
 * sideloaded install included) and again after a scan found it still missing. A scanner that cannot open answers why, which
 * the page words without a permission, since there is none to turn on: {@code scanner_downloading} while the module is
 * still being fetched, {@code play_services_missing} when Play services is missing or too old, {@code scanner_failed}
 * otherwise; the exception's kind, code and message go to the log.
 */
@CapacitorPlugin(name = "HideScanner")
public class HideScannerPlugin extends Plugin {

    private static final String TAG = "HideScanner";

    static final String[] TEXT_KEYS = { "title", "hint", "whereTitle", "whereBody", "deniedTitle", "deniedBody", "openSettings", "close" };

    private boolean scanning;

    /** True when every word the iOS scanner draws is there, as a non-empty string. */
    static boolean validText(JSObject text) {
        if (text == null) return false;
        for (String key : TEXT_KEYS) {
            Object value = text.opt(key);
            if (!(value instanceof String) || ((String) value).isEmpty()) return false;
        }
        return true;
    }

    @Override
    public void load() {
        fetchScanner("start");
    }

    /**
     * Asks Play services for the scanner's module; one that holds it already answers at once. A request that fails
     * (no Play services, no network) is logged, and the next scan that finds the module missing asks again.
     */
    private void fetchScanner(String when) {
        ModuleInstallRequest request = ModuleInstallRequest.newBuilder().addApi(GmsBarcodeScanning.getClient(getContext())).build();
        ModuleInstall.getClient(getContext())
            .installModules(request)
            .addOnSuccessListener((response) -> Log.i(TAG, "scanner module " + (response.areModulesAlreadyInstalled() ? "present" : "requested") + " (" + when + ")"))
            .addOnFailureListener((error) -> Log.w(TAG, "scanner module request failed (" + when + "): " + describe(error)));
    }

    /** An error that is not ML Kit's, which carries no code. */
    static final int NO_CODE = -1;

    /** The ML Kit code of a scan's error ({@link MlKitException#getErrorCode}), or {@link #NO_CODE}. */
    static int mlKitCode(Exception error) {
        return error instanceof MlKitException ? ((MlKitException) error).getErrorCode() : NO_CODE;
    }

    /**
     * Why a scanner did not open, from Play services' state ({@link GoogleApiAvailability}'s answer) and the error's ML
     * Kit code: Play services missing or too old outranks the error, since its module can then never come. Only
     * {@code CODE_SCANNER_UNAVAILABLE} says the module is still being fetched ("Waiting for the Barcode UI module to be
     * downloaded.", seen on the build machine's emulator); ML Kit's general {@code UNAVAILABLE} also covers a server or a
     * closed scanner, so it is the scanner failing.
     */
    static String failure(int playServices, int mlKitCode) {
        if (playServices != ConnectionResult.SUCCESS || mlKitCode == MlKitException.CODE_SCANNER_GOOGLE_PLAY_SERVICES_VERSION_TOO_OLD) return "play_services_missing";
        if (mlKitCode == MlKitException.CODE_SCANNER_UNAVAILABLE) return "scanner_downloading";
        return "scanner_failed";
    }

    /** The exception's kind, its ML Kit code when it has one, and Google's message: no scanned text reaches here. */
    private static String describe(Exception error) {
        int code = mlKitCode(error);
        return error.getClass().getSimpleName() + (code == NO_CODE ? "" : " code=" + code) + " " + error.getMessage();
    }

    @PluginMethod
    public void scan(PluginCall call) {
        if (!validText(call.getObject("text"))) {
            call.reject("invalid_text", "invalid_text");
            return;
        }
        getActivity().runOnUiThread(() -> {
            if (scanning) {
                call.reject("busy", "busy");
                return;
            }
            scanning = true;
            read(call);
        });
    }

    private void read(PluginCall call) {
        String standIn = DebugInputs.scanned();
        if (standIn != null) {
            answer(call, standIn);
            return;
        }
        GmsBarcodeScannerOptions options = new GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build();
        // Not tied to the activity: the scanner's own screen stops it, and a listener bound to it would be dropped then.
        // Task listeners run on the main thread, where `scanning` is read and written.
        GmsBarcodeScanning.getClient(getActivity(), options)
            .startScan()
            .addOnSuccessListener((barcode) -> answer(call, barcode.getRawValue()))
            .addOnCanceledListener(() -> {
                scanning = false;
                call.reject("cancelled", "cancelled");
            })
            .addOnFailureListener((error) -> {
                scanning = false;
                int playServices = GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(getContext());
                String code = failure(playServices, mlKitCode(error));
                Log.w(TAG, "scanner did not open: " + code + " playServices=" + playServices + " " + describe(error));
                if (code.equals("scanner_downloading")) fetchScanner("scan");
                call.reject(code, code);
            });
    }

    /** The scanner has closed on the code it read: a pairing link gives its text, any other code only why it is not one. */
    private void answer(PluginCall call, String scanned) {
        scanning = false;
        String link = PairLink.accept(scanned);
        if (link == null) {
            String code = PairLink.refusal(scanned).code;
            call.reject(code, code);
            return;
        }
        JSObject answer = new JSObject();
        answer.put("value", link);
        call.resolve(answer);
    }
}
