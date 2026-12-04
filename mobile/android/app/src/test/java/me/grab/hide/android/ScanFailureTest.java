package me.grab.hide.android;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public class ScanFailureTest {

    @Test
    public void aScannerModuleStillOnItsWayIsToldApartFromAMissingPlayServices() {
        // ML Kit's UNAVAILABLE: "Waiting for the Barcode UI module to be downloaded".
        assertEquals("scanner_downloading", ScanFailure.ofMlKit(14));
        // CODE_SCANNER_GOOGLE_PLAY_SERVICES_VERSION_TOO_OLD
        assertEquals("play_services_unavailable", ScanFailure.ofMlKit(207));
        assertEquals("busy", ScanFailure.ofMlKit(204));
        assertEquals("cancelled", ScanFailure.ofMlKit(201));
        // CODE_SCANNER_UNAVAILABLE and any code this table does not know
        assertEquals("unavailable", ScanFailure.ofMlKit(200));
        assertEquals("unavailable", ScanFailure.ofMlKit(13));
    }

    @Test
    public void playServicesMissingOldOrDisabledSaysSoAndAnUpdateInProgressIsWorthAnotherTap() {
        // ConnectionResult: SERVICE_MISSING, SERVICE_VERSION_UPDATE_REQUIRED, SERVICE_DISABLED, SERVICE_INVALID,
        // API_UNAVAILABLE, SERVICE_MISSING_PERMISSION
        for (int status : new int[] { 1, 2, 3, 9, 16, 19 }) assertEquals("play_services_unavailable", ScanFailure.ofPlayServices(status));
        // SERVICE_UPDATING
        assertEquals("scanner_downloading", ScanFailure.ofPlayServices(18));
        assertEquals("unavailable", ScanFailure.ofPlayServices(8));
    }
}
