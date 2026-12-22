package me.grab.hide.android;

import android.app.Service;
import android.content.Intent;
import android.os.Binder;
import android.os.IBinder;

/** Does nothing and answers nothing: the browser whose tab covers the app binds it to keep the app running ({@link WebTab}). */
public class WebTabService extends Service {

    @Override
    public IBinder onBind(Intent intent) {
        return new Binder();
    }
}
