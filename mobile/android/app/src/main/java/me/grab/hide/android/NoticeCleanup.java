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

    /** A notification the app shows now: the computer's tag, the computer ({@code room}) it came from or none, and the system's tag. */
    static final class Shown {
        final String tag;
        final String room;
        final String systemTag;

        Shown(String tag, String room, String systemTag) {
            this.tag = tag;
            this.room = room;
            this.systemTag = systemTag;
        }
    }

    private NoticeCleanup() {}

    /**
     * The system tags of what closes as {@code notice} arrives. With its computer's whole set of what stands, every
     * notification of that computer that is a line's and not in the set; with a set it could not send whole, none; from a
     * computer that sends no set, the tags its {@code clear} names. A notification that is no line's (a new phone's) never
     * closes here.
     */
    static List<String> tags(List<Shown> shown, Notice notice) {
        if (notice.standing == null) return tags(shown, notice.room, notice.clear);
        if (!notice.standing.complete) return List.of();
        List<String> tags = new ArrayList<>();
        for (Shown one : shown) {
            if (notice.room.equals(one.room) && isLine(one.tag) && !one.tag.equals(notice.tag) && !notice.standing.tags.contains(one.tag)) tags.add(one.systemTag);
        }
        return tags;
    }

    /** Whether {@code tag} is a line of 내 차례's, {@code device|pane} with both parts, as the page reads it ({@code openKey}). */
    static boolean isLine(String tag) {
        int bar = tag == null ? -1 : tag.indexOf('|');
        return bar > 0 && bar < tag.length() - 1;
    }

    /** The system tags of {@code room}'s notifications whose computer tags {@code closing} names. */
    static List<String> tags(List<Shown> shown, String room, Collection<String> closing) {
        Set<String> wanted = new HashSet<>(closing);
        List<String> tags = new ArrayList<>();
        for (Shown one : shown) {
            if (one.tag != null && room != null && Objects.equals(one.room, room) && wanted.contains(one.tag)) tags.add(one.systemTag);
        }
        return tags;
    }
}
