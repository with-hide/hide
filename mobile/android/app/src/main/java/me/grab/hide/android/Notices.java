package me.grab.hide.android;

import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.os.LocaleList;
import android.service.notification.StatusBarNotification;
import androidx.core.app.NotificationCompat;
import androidx.core.app.NotificationManagerCompat;
import java.util.ArrayList;
import java.util.List;

/**
 * The app's notifications on the phone: a decrypted notice, the fixed text of one the phone could not open, and the demo's
 * sample. One notification per line of 내 차례: a newer notice replaces the one with the same tag, and the tags a notice
 * names to close ({@code clear}), or with the whole set of what stands ({@code notice_state}) every other notification of
 * a line, are closed when it arrives, but only that computer's ({@link NoticeCleanup}). Two computers can send the same tag (each has a mission {@code m1}, and every batch is
 * {@code hide:list|...}), so the system knows a notification by its computer and its tag together ({@link #systemTag}),
 * and keeps both in its extras ({@link #ROOM}, {@link #TAG}). A tap goes to
 * {@link NoticeOpenActivity} with the line the notice named, or with none. Android has no number of its own for the app's
 * icon: a launcher draws a dot or the count of these notifications.
 */
final class Notices {

    static final String CHANNEL = "notices";
    /** Every notification of the app has this id; its tag tells them apart. */
    static final int ID = 1;
    /** The fixed text of notices the phone could not open: one notification, however many arrive. */
    static final String FIXED_TAG = "hide.fixed";
    static final String DEMO_TAG = "hide.demo";
    /** The computer a notification came from, kept in its extras for the cleanup: a pending intent's extras cannot be read. */
    static final String ROOM = "me.grab.hide.room";
    /** The tag the computer gave the notification, kept beside the room: the system's tag joins the two. */
    static final String TAG = "me.grab.hide.tag";

    private Notices() {}

    /** Whether the system shows the app's notifications now: on Android 13 and later, also whether the person allowed them. */
    static boolean allowed(Context context) {
        return NotificationManagerCompat.from(context).areNotificationsEnabled();
    }

    /** The words of the phone's system languages, as the iOS extension reads them: the page's own choice is not readable here. */
    static NoticeWords words() {
        LocaleList locales = LocaleList.getDefault();
        List<String> languages = new ArrayList<>();
        for (int index = 0; index < locales.size(); index++) languages.add(locales.get(index).toLanguageTag());
        return NoticeWords.forLanguages(languages);
    }

    static void show(Context context, Notice notice) {
        NotificationManager manager = manager(context);
        close(manager, NoticeCleanup.tags(shown(manager), notice));
        Intent open = new Intent(context, NoticeOpenActivity.class)
            // One pending intent per line of each computer: extras alone do not tell two pending intents apart.
            .setData(Uri.fromParts("hide-notice", systemTag(notice.room, notice.tag), null))
            .putExtra(NoticeOpenActivity.ROOM, notice.room)
            .putExtra(NoticeOpenActivity.DEVICE_ID, notice.deviceId)
            .putExtra(NoticeOpenActivity.PANE_ID, notice.paneId);
        NoticeWords words = words();
        android.app.Notification shown = build(context, notice.headline(words), notice.body(words), open);
        shown.extras.putString(ROOM, notice.room);
        shown.extras.putString(TAG, notice.tag);
        manager.notify(systemTag(notice.room, notice.tag), ID, shown);
    }

    /** The system's tag of a computer's notification: its room, which has no {@code /}, then the computer's tag. */
    static String systemTag(String room, String tag) {
        return room + "/" + tag;
    }

    /** The notifications the app shows now, each with its tag and the computer it came from. */
    static List<NoticeCleanup.Shown> shown(Context context) {
        return shown(manager(context));
    }

    private static List<NoticeCleanup.Shown> shown(NotificationManager manager) {
        List<NoticeCleanup.Shown> shown = new ArrayList<>();
        for (StatusBarNotification one : manager.getActiveNotifications()) {
            if (one.getId() != ID) continue;
            Bundle extras = one.getNotification().extras;
            String room = extras == null ? null : extras.getString(ROOM);
            String tag = extras == null ? null : extras.getString(TAG);
            // One shown before the computer was kept names no room: no computer's cleanup closes it.
            shown.add(room != null && tag != null ? new NoticeCleanup.Shown(tag, room, one.getTag()) : new NoticeCleanup.Shown(one.getTag(), null, one.getTag()));
        }
        return shown;
    }

    /** Closes the notifications of {@code room} whose tags {@code tags} names; another computer's stay. Returns how many. */
    static int close(Context context, String room, List<String> tags) {
        return close(manager(context), room, tags);
    }

    private static int close(NotificationManager manager, String room, List<String> tags) {
        if (tags.isEmpty()) return 0;
        return close(manager, NoticeCleanup.tags(shown(manager), room, tags));
    }

    private static int close(NotificationManager manager, List<String> systemTags) {
        for (String systemTag : systemTags) manager.cancel(systemTag, ID);
        return systemTags.size();
    }

    static void showFixed(Context context) {
        String text = context.getString(R.string.notice_fixed);
        manager(context).notify(FIXED_TAG, ID, build(context, context.getString(R.string.app_name), text, new Intent(context, NoticeOpenActivity.class)));
    }

    static void showSample(Context context, Notice sample) {
        manager(context).notify(DEMO_TAG, ID, build(context, sample.title, sample.body(words()), new Intent(context, NoticeOpenActivity.class)));
    }

    private static NotificationManager manager(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager.getNotificationChannel(CHANNEL) == null) {
            manager.createNotificationChannel(new NotificationChannel(CHANNEL, context.getString(R.string.notice_channel), NotificationManager.IMPORTANCE_HIGH));
        }
        return manager;
    }

    private static android.app.Notification build(Context context, String title, String text, Intent open) {
        PendingIntent tap = PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        return new NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(new NotificationCompat.BigTextStyle().bigText(text))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setContentIntent(tap)
            .setAutoCancel(true)
            .build();
    }
}
