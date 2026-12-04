package me.grab.hide.android;

import static org.junit.Assert.assertEquals;

import com.google.android.gms.common.ConnectionResult;
import com.google.mlkit.common.MlKitException;
import org.junit.Test;

/**
 * Why Google's code scanner did not open, as the page is told it: the module still coming, Play services, or anything
 * else. The codes are ML Kit's and Play services' own constants; an MlKitException cannot be made off a phone.
 */
public class ScannerFailureTest {

    @Test
    public void aModuleStillBeingFetchedIsToldApart() {
        // The code the scanner answered on the emulator before Play services had fetched its module.
        assertEquals("scanner_downloading", HideScannerPlugin.failure(ConnectionResult.SUCCESS, 200));
        assertEquals(200, MlKitException.CODE_SCANNER_UNAVAILABLE);
    }

    @Test
    public void playServicesMissingOrTooOldOutranksTheError() {
        for (int state : new int[] { ConnectionResult.SERVICE_MISSING, ConnectionResult.SERVICE_VERSION_UPDATE_REQUIRED, ConnectionResult.SERVICE_DISABLED, ConnectionResult.SERVICE_INVALID }) {
            assertEquals("play_services_missing", HideScannerPlugin.failure(state, MlKitException.UNAVAILABLE));
            assertEquals("play_services_missing", HideScannerPlugin.failure(state, HideScannerPlugin.NO_CODE));
        }
        assertEquals("play_services_missing", HideScannerPlugin.failure(ConnectionResult.SUCCESS, MlKitException.CODE_SCANNER_GOOGLE_PLAY_SERVICES_VERSION_TOO_OLD));
    }

    @Test
    public void anyOtherFailureIsTheScannerFailing() {
        // ML Kit's general UNAVAILABLE is also a server or a closed scanner, never read as the module still coming.
        assertEquals("scanner_failed", HideScannerPlugin.failure(ConnectionResult.SUCCESS, MlKitException.UNAVAILABLE));
        assertEquals("scanner_failed", HideScannerPlugin.failure(ConnectionResult.SUCCESS, MlKitException.INTERNAL));
        assertEquals("scanner_failed", HideScannerPlugin.failure(ConnectionResult.SUCCESS, MlKitException.CODE_SCANNER_PIPELINE_INITIALIZATION_ERROR));
        assertEquals("scanner_failed", HideScannerPlugin.failure(ConnectionResult.SUCCESS, HideScannerPlugin.NO_CODE));
        assertEquals(HideScannerPlugin.NO_CODE, HideScannerPlugin.mlKitCode(new IllegalStateException("x")));
    }
}
