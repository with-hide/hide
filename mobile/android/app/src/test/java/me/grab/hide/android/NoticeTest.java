package me.grab.hide.android;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;

import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;

/** What the message service makes of a body: which key opens it, what it reads, and the words it shows. */
public class NoticeTest {

    private static final String ROOM = "A".repeat(43);
    private static final String OTHER = "B".repeat(43);

    private static PushKeyStore.Key key(String room) {
        PushCipher.Pair pair = PushCipher.generate();
        byte[] auth = new byte[16];
        for (int index = 0; index < 16; index++) auth[index] = (byte) index;
        return new PushKeyStore.Key(room, pair.privateKey, pair.publicKey, auth);
    }

    private static String seal(JSONObject notice, PushKeyStore.Key key) throws Exception {
        return NoticeSealer.seal(notice.toString().getBytes(StandardCharsets.UTF_8), key.publicKey, key.auth);
    }

    private static Notice read(JSONObject notice) {
        return Notice.fromJson(notice.toString().getBytes(StandardCharsets.UTF_8));
    }

    @Test
    public void opensTheNoticeWithTheKeyOfItsComputerAmongSeveral() throws Exception {
        PushKeyStore.Key mine = key(ROOM), theirs = key(OTHER);
        Notice opened = NoticeOpener.open(seal(NoticeSealer.notice(ROOM), mine), List.of(theirs, mine));
        assertNotNull(opened);
        assertEquals("Fix the build", opened.title);
        assertEquals("dev|w1:p2", opened.tag);
        assertEquals(List.of(ROOM, "dev", "w1:p2"), List.of(opened.room, opened.deviceId, opened.paneId));
        assertEquals(List.of("dev|w1:p1"), opened.clear);
    }

    @Test
    public void staysClosedWithNoKeyWithAnotherComputersKeyAndForARoomTheKeyIsNot() throws Exception {
        PushKeyStore.Key mine = key(ROOM);
        String body = seal(NoticeSealer.notice(ROOM), mine);
        assertNull("a computer that was removed has no key", NoticeOpener.open(body, List.of()));
        assertNull(NoticeOpener.open(body, List.of(key(OTHER))));
        assertNull(NoticeOpener.open("not base64 !", List.of(mine)));
        assertNull("this key's computer did not send a notice naming another", NoticeOpener.open(seal(NoticeSealer.notice(OTHER), mine), List.of(mine)));
    }

    @Test
    public void readsNoOddlyShapedNoticeAndIgnoresWhatItDoesNotUse() throws Exception {
        assertNull(read(NoticeSealer.notice(ROOM).put("title", "")));
        assertNull(read(NoticeSealer.notice(ROOM).put("room", "short")));
        assertNull(read(NoticeSealer.notice(ROOM).put("tag", JSONObject.NULL)));
        assertNull(read(NoticeSealer.notice(ROOM).put("title", "x".repeat(513))));
        assertNull(Notice.fromJson(" ".repeat(5000).getBytes(StandardCharsets.UTF_8)));
        assertNull(Notice.fromJson("[]".getBytes(StandardCharsets.UTF_8)));
        // An older computer's ask, a missing status and an odd clear list do not stop a notice.
        Notice older = read(NoticeSealer.notice(ROOM).put("ask", new JSONObject().put("kind", "question").put("turn", "12ab"))
            .put("status_code", JSONObject.NULL).put("detail", "").put("place", JSONObject.NULL).put("clear", new JSONArray().put(3).put("").put("a|b")));
        assertNotNull(older);
        assertNull(older.statusCode);
        assertNull(older.detail);
        assertEquals("", older.place);
        assertEquals(List.of("a|b"), older.clear);
        assertEquals(List.of(), read(NoticeSealer.notice(ROOM).put("clear", JSONObject.NULL)).clear);
    }

    @Test
    public void wordsTheBodyInThePhonesLanguageAndFallsBackToEnglish() throws Exception {
        Notice asking = read(NoticeSealer.notice(ROOM).put("detail", "Which branch?"));
        assertEquals("확인할 것 · Which branch? · contong", asking.body(NoticeWords.forLanguages(List.of("ko-KR"))));
        assertEquals("To check · Which branch? · contong", asking.body(NoticeWords.forLanguages(List.of("en-US"))));
        assertEquals("확인할 것 · Which branch? · contong", asking.body(NoticeWords.forLanguages(List.of("fr-FR", "ko"))));
        assertEquals("To check · Which branch? · contong", asking.body(NoticeWords.forLanguages(List.of("fr-FR"))));
        assertEquals("待确认 · Which branch? · contong", asking.body(NoticeWords.forLanguages(List.of("zh-Hans-CN"))));
        Notice letter = read(NoticeSealer.notice(ROOM).put("state", "letter_undelivered").put("status_code", JSONObject.NULL).put("detail", JSONObject.NULL).put("place", "letter-7"));
        assertEquals("Letter not delivered · letter-7", letter.body(NoticeWords.forLanguages(List.of("en"))));
    }

    @Test
    public void readsANoticeAboutTheComputerItselfWhichNamesNoAgent() throws Exception {
        Notice paired = read(NoticeSealer.notice(ROOM).put("title", "build-box").put("state", "phone_paired").put("status_code", JSONObject.NULL)
            .put("detail", "Pixel 9").put("place", "").put("tag", "|").put("device_id", "").put("pane_id", ""));
        assertNotNull(paired);
        assertEquals("새 폰이 연결됐어요 · Pixel 9", paired.body(NoticeWords.forLanguages(List.of("ko"))));
        assertEquals(List.of("", ""), List.of(paired.deviceId, paired.paneId));
        assertNull("an agent's notice names both its device and its pane", read(NoticeSealer.notice(ROOM).put("device_id", "")));
        assertNull(read(NoticeSealer.notice(ROOM).put("pane_id", "")));
    }

    @Test
    public void theDemoSampleIsWordedAsARealQuestionIs() {
        Notice sample = Notice.sample("Address review comments", "question", "needs_you", "Apply all 3 review comments?", "demo · fix/review");
        assertEquals("Address review comments", sample.title);
        assertEquals("To check · Apply all 3 review comments? · demo · fix/review", sample.body(NoticeWords.forLanguages(List.of("en"))));
    }

    @Test
    public void aTapOpensTheAgentOnlyForTheShapesTheServiceWritesAndOnce() {
        PushOpenInbox inbox = new PushOpenInbox();
        int[] told = { 0 };
        inbox.setListener(() -> told[0]++);
        assertEquals(false, inbox.offer(null, null, null));
        assertEquals(false, inbox.offer("short", "mini", "w1:p1"));
        assertEquals(false, inbox.offer(ROOM, "", "w1:p1"));
        assertEquals(false, inbox.offer(ROOM, "mini", "x".repeat(513)));
        assertNull(inbox.take());
        assertEquals(true, inbox.offer(ROOM, "mini", "w1:p1"));
        assertEquals(1, told[0]);
        PushOpenInbox.Target target = inbox.take();
        assertEquals(List.of(ROOM, "mini", "w1:p1"), List.of(target.room, target.deviceId, target.paneId));
        assertNull("given out once", inbox.take());
        assertEquals("a notice about the computer itself opens its list", true, inbox.offer(ROOM, "", ""));
        PushOpenInbox.Target computer = inbox.take();
        assertEquals(List.of(ROOM, "", ""), List.of(computer.room, computer.deviceId, computer.paneId));
    }

    @Test
    public void severalLinesAtOnceAreWordedAsTheDesktopWordsThem() throws Exception {
        Notice batch = read(NoticeSealer.notice(ROOM).put("kind", "list").put("count", 4).put("tag", "hide:list|x").put("device_id", "hide:list").put("pane_id", "x"));
        assertEquals("내 차례 4건", batch.headline(NoticeWords.forLanguages(List.of("ko"))));
        assertEquals("Fix the build 외 3건", batch.body(NoticeWords.forLanguages(List.of("ko"))));
        assertEquals("Needs You: 4", batch.headline(NoticeWords.forLanguages(List.of("en"))));
        assertEquals("Fix the build and 3 more", batch.body(NoticeWords.forLanguages(List.of("en"))));
        assertEquals("Fix the build ほか3件", batch.body(NoticeWords.forLanguages(List.of("ja"))));
        assertEquals("Fix the build 等 3 项", batch.body(NoticeWords.forLanguages(List.of("zh-Hans-CN"))));
        Notice one = read(NoticeSealer.notice(ROOM).put("kind", "agent").put("count", 1));
        assertEquals("Fix the build", one.headline(NoticeWords.forLanguages(List.of("ko"))));
        assertEquals("a count is a batch's only with its kind", "Fix the build", read(NoticeSealer.notice(ROOM).put("count", 4)).headline(NoticeWords.forLanguages(List.of("ko"))));
    }

    @Test
    public void theCountOfNeedsYouIsReadAndAnOlderComputersNoticeHasNone() throws Exception {
        assertEquals(Integer.valueOf(3), read(NoticeSealer.notice(ROOM).put("needs_you_lines", 3)).needsYouLines);
        assertNull("an older computer says nothing", read(NoticeSealer.notice(ROOM)).needsYouLines);
        assertNull(read(NoticeSealer.notice(ROOM).put("needs_you_lines", -1)).needsYouLines);
        assertNull(read(NoticeSealer.notice(ROOM).put("needs_you_lines", "3")).needsYouLines);
    }

    @Test
    public void aComputerClosesOnlyItsOwnNotificationsItNames() {
        List<NoticeCleanup.Shown> shown = List.of(
            shown("mini|w1:p1", ROOM),
            shown("hide:mission|mission-3", OTHER),
            shown("hide:mission|mission-3", ROOM),
            shown("mini|w9:p9", ROOM),
            new NoticeCleanup.Shown(Notices.FIXED_TAG, null, Notices.FIXED_TAG),
            new NoticeCleanup.Shown("mini|w2:p2", null, "mini|w2:p2"));
        List<String> closing = List.of("mini|w1:p1", "hide:mission|mission-3", Notices.FIXED_TAG, "mini|w2:p2");
        // What closes is named by the system's tag, which joins the computer and its tag: the same line of another computer is another notification.
        assertEquals(List.of(ROOM + "/mini|w1:p1", ROOM + "/hide:mission|mission-3"), NoticeCleanup.tags(shown, ROOM, closing));
        assertEquals(List.of(OTHER + "/hide:mission|mission-3"), NoticeCleanup.tags(shown, OTHER, closing));
        assertEquals(List.of(), NoticeCleanup.tags(shown, ROOM, List.of()));
        assertEquals(List.of(), NoticeCleanup.tags(shown, null, closing));
    }

    /**
     * A computer that says what still stands closes the rest of its own notifications of lines: with the whole set,
     * whatever its clear says; with a set it could not send whole, nothing; never a new phone's
     * notification, the arriving line's own, or another computer's (mission-126).
     */
    @Test
    public void aComputersWholeSetOfWhatStandsClosesTheRestOfItsLines() throws Exception {
        List<NoticeCleanup.Shown> shown = List.of(
            shown("mini|w1:p1", ROOM),
            shown("hide:mission|mission-3", ROOM),
            shown("hide:list|x", ROOM),
            shown("|", ROOM),
            shown("dev|w1:p2", ROOM),
            shown("hide:mission|mission-3", OTHER),
            new NoticeCleanup.Shown(Notices.FIXED_TAG, null, Notices.FIXED_TAG));
        JSONObject whole = new JSONObject().put("tags", new JSONArray().put("mini|w1:p1")).put("complete", true);
        Notice arriving = read(NoticeSealer.notice(ROOM).put("notice_state", whole).put("clear", new JSONArray().put("mini|w1:p1")));
        assertEquals(Set.of("mini|w1:p1"), arriving.standing.tags);
        assertEquals(List.of(ROOM + "/hide:mission|mission-3", ROOM + "/hide:list|x"), NoticeCleanup.tags(shown, arriving));
        JSONObject part = new JSONObject().put("tags", new JSONArray()).put("complete", false);
        assertEquals("a part of the set closes nothing", List.of(),
            NoticeCleanup.tags(shown, read(NoticeSealer.notice(ROOM).put("notice_state", part).put("clear", new JSONArray().put("hide:list|x")))));
        Notice older = read(NoticeSealer.notice(ROOM).put("clear", new JSONArray().put("hide:mission|mission-3")));
        assertNull(older.standing);
        assertEquals("an older computer closes by its clear", List.of(ROOM + "/hide:mission|mission-3"), NoticeCleanup.tags(shown, older));
        JSONObject unreadable = new JSONObject().put("tags", new JSONArray().put("a|b").put(3)).put("complete", true);
        assertNull("a set the app cannot read is none", read(NoticeSealer.notice(ROOM).put("notice_state", unreadable)).standing);
    }

    private static NoticeCleanup.Shown shown(String tag, String room) {
        return new NoticeCleanup.Shown(tag, room, Notices.systemTag(room, tag));
    }
}
