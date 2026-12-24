package me.grab.hide.android;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.StringJoiner;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * What hided sends the phone about one line of 내 차례, as {@code push::payload} builds it ({@code hided/src/mobile/push.rs}),
 * read for the parts a notification uses: the twin of the iOS app's {@code Notice}, with the same bounds, the tags of the
 * notifications this notice closes ({@code clear}), which Android closes itself as the web app's service worker does, and
 * how many lines 내 차례 has ({@code needs_you_lines}). Several lines that came at once are one notice ({@code kind}
 * {@code list}, {@code count} lines), which opens 내 차례. The rest of the JSON (the subject, an older computer's
 * {@code ask}) is not kept.
 */
public final class Notice {

    /** The largest notice the app reads: hided's own plaintext bound is 2,897 bytes ({@code push::MAX_APP_PLAINTEXT}). */
    static final int MAX_BYTES = 4096;

    public final String title;
    public final String state;
    public final String statusCode;
    public final String detail;
    public final String place;
    public final String tag;
    public final String deviceId;
    public final String paneId;
    public final String room;
    public final List<String> clear;
    /** How many lines this notice stands for: one, or the count of a batch. */
    public final int count;
    /** How many lines 내 차례 has on this computer as the notice left it; null from a computer that does not say. */
    public final Integer needsYouLines;
    /**
     * The tags of this computer's notices that still stand as this one left it, and whether the set is whole
     * ({@code notice_state}); null from a computer that does not say, whose notice closes by {@link #clear}.
     */
    public final State standing;

    /** What a computer says stands of its notices: the tags that should still show, and whether that is all of them. */
    public static final class State {
        public final Set<String> tags;
        public final boolean complete;

        State(Set<String> tags, boolean complete) {
            this.tags = tags;
            this.complete = complete;
        }

        /** The set in {@code value}, or null when it is not one of the shape hided sends: then the notice closes as an older computer's. */
        static State of(Object value) {
            if (!(value instanceof JSONObject)) return null;
            JSONObject object = (JSONObject) value;
            Object complete = object.opt("complete");
            JSONArray tags = object.optJSONArray("tags");
            if (!(complete instanceof Boolean) || tags == null) return null;
            List<String> read = Notice.tags(tags);
            if (read.size() != tags.length()) return null;
            return new State(Collections.unmodifiableSet(new HashSet<>(read)), (Boolean) complete);
        }
    }

    private Notice(String title, String state, String statusCode, String detail, String place, String tag, String deviceId, String paneId, String room, List<String> clear, int count, Integer needsYouLines, State standing) {
        this.title = title;
        this.state = state;
        this.statusCode = statusCode;
        this.detail = detail;
        this.place = place;
        this.tag = tag;
        this.deviceId = deviceId;
        this.paneId = paneId;
        this.room = room;
        this.clear = clear;
        this.count = count;
        this.needsYouLines = needsYouLines;
        this.standing = standing;
    }

    /**
     * The notice of the demo's sample question: the shape a real one has, for a computer that does not exist, so the title
     * and the body come from the same code ({@link #body}) as a real notification's.
     */
    public static Notice sample(String title, String statusCode, String state, String detail, String place) {
        return new Notice(title, state, statusCode, detail, place, "demo", "demo", "demo", "", List.of(), 1, null, null);
    }

    /** The notice in {@code json}, or null when it is not one of the shape hided sends. */
    public static Notice fromJson(byte[] json) {
        if (json.length > MAX_BYTES) return null;
        JSONObject object;
        try {
            object = new JSONObject(new String(json, StandardCharsets.UTF_8));
        } catch (JSONException e) {
            return null;
        }
        String title = text(object, "title", 1, 512);
        String state = text(object, "state", 0, 64);
        String tag = text(object, "tag", 1, 768);
        // A notice about the computer itself, such as a new phone paired with it, names no agent: both empty, never one.
        String deviceId = text(object, "device_id", 0, 256);
        String paneId = text(object, "pane_id", 0, 512);
        String room = text(object, "room", 0, 64);
        if (title == null || state == null || tag == null || deviceId == null || paneId == null || deviceId.isEmpty() != paneId.isEmpty() || !SealedFiles.isRoom(room)) return null;
        String place = text(object, "place", 0, 512);
        int count = "list".equals(object.opt("kind")) ? Math.max(1, whole(object, "count", 1)) : 1;
        int lines = whole(object, "needs_you_lines", -1);
        return new Notice(title, state, text(object, "status_code", 0, 64), text(object, "detail", 1, 1024), place == null ? "" : place, tag, deviceId, paneId, room, tags(object.optJSONArray("clear")), count, lines >= 0 ? lines : null, State.of(object.opt("notice_state")));
    }

    /** The title: the line's, or for several lines at once {@code 내 차례 N건}, as the web app's worker and the desktop word it. */
    public String headline(NoticeWords words) {
        String batch = words.table.get("notice_batch_title");
        return count > 1 && batch != null ? batch.replace("{{count}}", String.valueOf(count)) : title;
    }

    /**
     * The body: the lead word, then the computer's sentence, then the project, as the web app's worker joins them; for
     * several lines at once, {@code <first line> 외 N-1건}.
     */
    public String body(NoticeWords words) {
        String batch = words.table.get("notice_batch_body");
        if (count > 1 && batch != null) return batch.replace("{{first}}", title).replace("{{rest}}", String.valueOf(count - 1));
        StringJoiner joined = new StringJoiner(" · ");
        for (String part : new String[] { words.lead(statusCode, state), detail, place }) {
            if (part != null && !part.isEmpty()) joined.add(part);
        }
        return joined.toString();
    }

    /** A string field of {@code min} to {@code max} characters, else null. */
    private static String text(JSONObject object, String name, int min, int max) {
        Object value = object.opt(name);
        if (!(value instanceof String)) return null;
        String text = (String) value;
        int length = text.codePointCount(0, text.length());
        return length >= min && length <= max ? text : null;
    }

    /** A whole number field, else {@code otherwise}: JSON's numbers come as Integer or Long, never a string here. */
    private static int whole(JSONObject object, String name, int otherwise) {
        Object value = object.opt(name);
        return value instanceof Integer ? (Integer) value : otherwise;
    }

    private static List<String> tags(JSONArray array) {
        if (array == null) return List.of();
        List<String> tags = new ArrayList<>();
        for (int index = 0; index < array.length(); index++) {
            Object value = array.opt(index);
            if (value instanceof String && !((String) value).isEmpty() && ((String) value).length() <= 768) tags.add((String) value);
        }
        return Collections.unmodifiableList(tags);
    }
}
