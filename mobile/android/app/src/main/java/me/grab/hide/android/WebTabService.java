package me.grab.hide.android;

import android.app.Service;
import android.content.Intent;
import android.os.Binder;
import android.os.IBinder;
import java.util.function.Consumer;

/**
 * What the browser whose tab covers the app binds while that tab is on screen, to keep the app running ({@link WebTab}). It
 * answers nothing; being bound is what it is for, and what the page under the tab is kept by.
 */
public class WebTabService extends Service {

    /** Told, on the main thread, as the browser binds the service and lets it go; null with no tab open. */
    private static Consumer<Boolean> told;

    static void tell(Consumer<Boolean> bound) {
        told = bound;
    }

    @Override
    public IBinder onBind(Intent intent) {
        if (told != null) told.accept(true);
        return new Binder();
    }

    @Override
    public boolean onUnbind(Intent intent) {
        if (told != null) told.accept(false);
        return false;
    }

    /** Another app that starts it, rather than binding it, keeps nothing running. */
    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        stopSelf(startId);
        return START_NOT_STICKY;
    }
}
