package me.grab.hide.android;

import static org.junit.Assert.assertEquals;

import com.google.android.gms.common.ConnectionResult;
import com.google.mlkit.common.MlKitException;
import org.junit.Test;

/** Why Google's code scanner did not open, as the page is told it: the module still coming, Play services, or anything else. */
public class ScannerFailureTest {

    private static final MlKitException DOWNLOADING = new MlKitException("Waiting for the Barcode UI module to be downloaded.", MlKitException.UNAVAILABLE);

    @Test
    public void aModuleStillBeingFetchedIsToldApart() {
        assertEquals("scanner_downloading", HideScannerPlugin.failure(ConnectionResult.SUCCESS, DOWNLOADING));
    }

    @Test
    public void playServicesMissingOrTooOldOutranksTheError() {
        for (int state : new int[] { ConnectionResult.SERVICE_MISSING, ConnectionResult.SERVICE_VERSION_UPDATE_REQUIRED, ConnectionResult.SERVICE_DISABLED, ConnectionResult.SERVICE_INVALID }) {
            assertEquals("play_services_missing", HideScannerPlugin.failure(state, DOWNLOADING));
            assertEquals("play_services_missing", HideScannerPlugin.failure(state, new IllegalStateException("x")));
        }
    }

    @Test
    public void anyOtherFailureIsTheScannerFailing() {
        assertEquals("scanner_failed", HideScannerPlugin.failure(ConnectionResult.SUCCESS, new MlKitException("internal", MlKitException.INTERNAL)));
        assertEquals("scanner_failed", HideScannerPlugin.failure(ConnectionResult.SUCCESS, new IllegalStateException("x")));
    }

    @Test
    public void theLogNamesTheKindTheCodeAndGooglesMessage() {
        assertEquals("MlKitException code=14 Waiting for the Barcode UI module to be downloaded.", HideScannerPlugin.describe(DOWNLOADING));
        assertEquals("IllegalStateException x", HideScannerPlugin.describe(new IllegalStateException("x")));
    }
}
