package me.grab.hide.android;

import android.app.Activity;
import android.util.Log;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import com.google.android.gms.common.ConnectionResult;
import com.google.android.gms.common.GoogleApiAvailability;
import com.google.android.gms.common.api.ApiException;
import com.google.android.gms.common.moduleinstall.ModuleInstall;
import com.google.android.gms.common.moduleinstall.ModuleInstallClient;
import com.google.android.gms.common.moduleinstall.ModuleInstallRequest;
import com.google.mlkit.common.MlKitException;
import com.google.mlkit.vision.barcode.common.Barcode;
import com.google.mlkit.vision.codescanner.GmsBarcodeScanner;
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
 * <p>The scanner's screen is a Play services module fetched on demand. The manifest asks Play to fetch it with the app
 * ({@code com.google.mlkit.vision.DEPENDENCIES}), which only an install from Play honours, so each scan first asks
 * {@link ModuleInstallClient} whether it is there and, when not, requests it and answers
 * {@code scanner_downloading}: the person taps again once it has arrived. A scanner Play services cannot give is told
 * apart by {@link ScanFailure} ({@code scanner_downloading}, {@code play_services_unavailable}, {@code busy} or
 * {@code unavailable}) and its code is logged.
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
        Activity activity = getActivity();
        int services = GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(activity);
        if (services != ConnectionResult.SUCCESS) {
            fail(call, ScanFailure.ofPlayServices(services), "play services " + services);
            return;
        }
        GmsBarcodeScannerOptions options = new GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build();
        GmsBarcodeScanner scanner = GmsBarcodeScanning.getClient(activity, options);
        ModuleInstallClient modules = ModuleInstall.getClient(activity);
        // Task listeners run on the main thread, where `scanning` is read and written.
        modules.areModulesAvailable(scanner)
            .addOnSuccessListener((response) -> {
                if (response.areModulesAvailable()) {
                    start(call, scanner, modules);
                } else {
                    install(modules, scanner);
                    fail(call, ScanFailure.DOWNLOADING, "scanner module not installed");
                }
            })
            .addOnFailureListener((error) -> failed(call, error, modules, scanner));
    }

    private void start(PluginCall call, GmsBarcodeScanner scanner, ModuleInstallClient modules) {
        // Not tied to the activity: the scanner's own screen stops it, and a listener bound to it would be dropped then.
        scanner
            .startScan()
            .addOnSuccessListener((barcode) -> answer(call, barcode.getRawValue()))
            .addOnCanceledListener(() -> {
                scanning = false;
                call.reject("cancelled", "cancelled");
            })
            .addOnFailureListener((error) -> failed(call, error, modules, scanner));
    }

    /** Asks Play services to fetch the scanner's module now, so the next tap finds it; the answer is only logged. */
    private static void install(ModuleInstallClient modules, GmsBarcodeScanner scanner) {
        modules.installModules(ModuleInstallRequest.newBuilder().addApi(scanner).build())
            .addOnFailureListener((error) -> Log.w(TAG, "scanner module request failed: " + describe(error)));
    }

    private void failed(PluginCall call, Exception error, ModuleInstallClient modules, GmsBarcodeScanner scanner) {
        String code = error instanceof MlKitException ? ScanFailure.ofMlKit(((MlKitException) error).getErrorCode())
            : error instanceof ApiException ? ScanFailure.ofPlayServices(((ApiException) error).getStatusCode())
            : ScanFailure.UNAVAILABLE;
        if (ScanFailure.DOWNLOADING.equals(code)) install(modules, scanner);
        fail(call, code, describe(error));
    }

    private void fail(PluginCall call, String code, String why) {
        scanning = false;
        if (!ScanFailure.CANCELLED.equals(code)) Log.w(TAG, "scanner unavailable: " + code + " (" + why + ")");
        call.reject(code, code);
    }

    /** The exception's class and code, never its message. */
    private static String describe(Exception error) {
        String name = error.getClass().getSimpleName();
        if (error instanceof MlKitException) return name + " " + ((MlKitException) error).getErrorCode();
        if (error instanceof ApiException) return name + " " + ((ApiException) error).getStatusCode();
        return name;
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
