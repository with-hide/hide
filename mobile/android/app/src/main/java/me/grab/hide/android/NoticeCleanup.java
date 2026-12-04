package me.grab.hide.android;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashSet;
import java.util.List;
import java.util.Objects;
import java.util.Set;

/**
 * Which of the app's notifications close: those of one computer whose lines left its 내 차례, the twin of the iOS app's
 * {@code NoticeCleanup}. A computer names only its own notices, in the tags a notice carries ({@code clear}) or in its list
 * when the app opens, so the same tag of another computer (two computers' missions can share an id) is never closed, nor a
 * notification that names no computer (the fixed text, the demo's sample, one shown by a version before the room was kept).
 */
final class NoticeCleanup {

    /** A notification the app shows now: its tag and the computer ({@code room}) it came from, or none. */
    static final class Shown {
        final String tag;
        final String room;

        Shown(String tag, String room) {
            this.tag = tag;
            this.room = room;
        }
    }

    private NoticeCleanup() {}

    static List<String> tags(List<Shown> shown, String room, Collection<String> closing) {
        Set<String> wanted = new HashSet<>(closing);
        List<String> tags = new ArrayList<>();
        for (Shown one : shown) {
            if (one.tag != null && room != null && Objects.equals(one.room, room) && wanted.contains(one.tag)) tags.add(one.tag);
        }
        return tags;
    }
}
