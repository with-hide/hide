// The phone app's service worker (PRD mobile-companion D-16, D-21, B23,
// B31, B32, B34). It caches only the static shell: the page, its hashed
// assets, the manifest and the icons, so the app opens without a network and
// shows the unreachable line rather than a blank page. Agent state, rows,
// replies and the push subscription travel in the encrypted session and are
// never cached here.
//
// A push carries the core's chosen row sentence as detail (or, for a question
// the core asks for the agent, its subject, worded here), the status_code,
// the agent's title, its state
// ("needs_you" | "done" | "observer_unconfirmed" | "letter_undelivered" |
// "phone_paired", a new phone paired with that computer) and
// its place. The words for the state belong to the
// language the phone page is in, so the page posts `{type: "words", words}` on
// load, on every language change and when a subscription is created, and this
// worker keeps them in the Cache API (a closed app must still notify). The
// body joins the row's status word, its untranslated detail and the project
// with " · ", with or without detail (status-marks B22). A payload with no
// status_code, or a cached page that sends only the section words, says the
// section; with no stored words, only detail and place can be drawn.
//
// The manifest the app's origin serves sets start_url `/`
// (web/scripts/build-phone.mjs): the start page opens the computers this
// phone keeps.

// One worker for the app's origin, registered at `/` for the shell and once per
// computer at `/push/<room>/` for that computer's pushes (mission-127: the
// Mac's own `/m/` page is gone).
const ROOT = "/";
const ROOM = new URL(self.registration.scope).pathname.match(/^\/push\/([A-Za-z0-9_-]{43})\/$/)?.[1] ?? null;
const CACHE = "hide-hosted-phone-shell-v1";
const WORDS_CACHE = "hide-phone-words";
const WORDS_URL = ROOM ? `/push/${ROOM}/words.json` : `${ROOT}words.json`;
const SHELL = [ROOT, `${ROOT}manifest.webmanifest`, "/m/icon-192.png", "/m/icon-512.png", "/m/apple-touch-icon.png"];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((key) => key.startsWith("hide-hosted-phone-shell-") && key !== CACHE).map((key) => caches.delete(key))))
      .then(() => self.clients.claim()),
  );
});

function isShell(url) {
  // The words store is this worker's own state: neither cached as shell nor
  // answered from the network.
  if (url.pathname === WORDS_URL) return false;
  return url.origin === self.location.origin && (url.pathname.startsWith("/m/") || url.pathname.startsWith("/assets/") || url.pathname === "/" || url.pathname === "/protocols.json" || url.pathname === "/manifest.webmanifest" || /^\/p\/[1-9][0-9]*\//.test(url.pathname));
}

self.addEventListener("fetch", (event) => {
  const request = event.request;
  const url = new URL(request.url);
  if (request.method !== "GET" || !isShell(url) || url.pathname === "/sw.js") return;
  // A frame's page (an HTML file drawn in look-frame.html) is no shell: a navigation is keyed by the app's page below,
  // so caching the frame would put it in the app's place.
  if (request.mode === "navigate" && request.destination !== "document") return;
  if (url.pathname.startsWith("/assets/")) {
    // Hashed file names never change content: the cache answers first.
    event.respondWith(
      caches.match(request).then(
        (hit) =>
          hit ??
          fetch(request).then((response) => {
            if (response.ok) {
              const copy = response.clone();
              event.waitUntil(putShell(request, copy));
            }
            return response;
          }),
      ),
    );
    return;
  }
  // The page and the manifest: the network first, so a new build lands at once.
  const key = request.mode === "navigate" ? url.pathname : request;
  event.respondWith(
    fetch(request)
      .then((response) => {
        if (response.ok) {
          const copy = response.clone();
          event.waitUntil(putShell(key, copy));
        }
        return response;
      })
      .catch(() => caches.match(key).then((hit) => hit ?? Response.error())),
  );
});

function isWord(value) {
  return typeof value === "string" && value.length > 0;
}

// Only notification words are kept. Row-status and delivery words are
// optional, so a page from before them still works.
self.addEventListener("message", (event) => {
  const data = event.data;
  if (!data || data.type !== "words" || !data.words || typeof data.words !== "object") return;
  const { needs_you, done, observer_unconfirmed, letter_undelivered, phone_paired, notice_batch_title, notice_batch_body } = data.words;
  if (!isWord(needs_you) || !isWord(done)) return;
  const statusWords = Object.fromEntries([...["question", "approval", "error", "working", "done", "idle", "unknown", "waiting", "stopped", "unfinished", "look"].map((code) => `status_${code}`), "subject_plan_review", "subject_mission_decision", "subject_mission_attention", ...["merged_unproven", "worker_ended", "pr_closed", "unplanned_pr", "conductor_failed", "wake_refused", "close_refused"].map((reason) => `subject_mission_attention_${reason}`), "subject_input_unconfirmed_brief", "subject_input_unconfirmed_letter", "subject_input_unconfirmed_brief_held", "subject_input_unconfirmed_letter_held", "subject_human_turn", "subject_human_turn_auth", "subject_human_turn_permission", "subject_human_turn_install", "subject_child_unanswered", "subject_child_unanswered_here", ...["folder_trust", "sign_in", "another_account", "refused_send", "usage_limit"].map((asks) => `subject_screen_${asks}`)].map((key) => [key, data.words[key]]).filter(([, word]) => isWord(word)));
  const words = JSON.stringify({ needs_you, done, observer_unconfirmed, letter_undelivered, phone_paired, notice_batch_title, notice_batch_body, ...statusWords });
  event.waitUntil(
    caches
      .open(WORDS_CACHE)
      .then((cache) => cache.put(WORDS_URL, new Response(words, { headers: { "Content-Type": "application/json" } }))),
  );
});

// A question the core asks for the agent comes as its subject; the page
// posted its words with `{{count}}` left for the steps. A mission decision
// carries its own line, led by the word the page posted for it, and a mission
// node raised to the operator its title and why. A cause
// this worker does not know falls back to the payload's plain sentence.
function subjectWords(words, subject) {
  if (!subject || typeof subject !== "object" || typeof subject.cause !== "string") return null;
  if (subject.cause === "mission_decision") return isWord(subject.line) ? subject.line : null;
  // A mission node raised to the operator: its title and why, in the words the page posted for each reason.
  if (subject.cause === "mission_attention") {
    const why = words[`subject_mission_attention_${subject.reason}`];
    return isWord(subject.node) && isWord(why) ? `${subject.node} · ${why}` : null;
  }
  // A person's turn: its kind's word, where, and the device it waits on (PRD ask-human B13).
  if (subject.cause === "human_turn") {
    const kind = words[`subject_human_turn_${subject.kind}`];
    return isWord(kind) && isWord(subject.place) ? [kind, subject.place, subject.device].filter(isWord).join(" · ") : null;
  }
  // A parent that rests without answering its child's question: the page's words, the child's title put in place of `{{child}}`.
  if (subject.cause === "child_unanswered") {
    const template = subject.answer_here === true ? words.subject_child_unanswered_here : words.subject_child_unanswered;
    return isWord(template) && isWord(subject.child) ? template.replace("{{child}}", () => subject.child) : null;
  }
  // A stop on a screen only a person ends is worded by what stopped it.
  if (subject.cause === "screen") {
    const why = words[`subject_screen_${subject.asks}`];
    return isWord(why) ? why : null;
  }
  // A brief or a letter the agent has not confirmed is worded by which it
  // was, and as not received when its composer still held it.
  const key = subject.cause === "input_unconfirmed" ? `subject_input_unconfirmed_${subject.input}${subject.held === true ? "_held" : ""}` : `subject_${subject.cause}`;
  const template = words[key];
  return isWord(template) ? template.replace("{{count}}", String(subject.steps)) : null;
}

function subjectLead(words, subject) {
  if (!subject) return null;
  const lead = subject.cause === "mission_decision" ? words.subject_mission_decision : subject.cause === "mission_attention" ? words.subject_mission_attention : subject.cause === "human_turn" ? words.subject_human_turn : null;
  return isWord(lead) ? lead : null;
}

async function storedWords() {
  const hit = await (await caches.open(WORDS_CACHE)).match(WORDS_URL);
  if (!hit) return {};
  try {
    const words = await hit.json();
    return words && typeof words === "object" ? words : {};
  } catch {
    return {};
  }
}

async function closeTags(tags) {
  if (!Array.isArray(tags) || tags.length === 0) return;
  const shown = await self.registration.getNotifications();
  for (const notification of shown) if (tags.includes(notification.tag)) notification.close();
}

// Several lines of 내 차례 at once are one notice (`kind` `list`, `count`
// lines), worded "내 차례 N건 · <first> 외 N-1건" by the words the page posted;
// a page from before them words it as its first line.
function batchTitle(words, payload) {
  if (payload.kind !== "list" || !Number.isInteger(payload.count) || !isWord(words.notice_batch_title)) return null;
  return words.notice_batch_title.replace("{{count}}", String(payload.count));
}

function batchBody(words, payload) {
  if (payload.kind !== "list" || !Number.isInteger(payload.count) || !isWord(words.notice_batch_body)) return null;
  return words.notice_batch_body.replace("{{first}}", payload.title).replace("{{rest}}", String(payload.count - 1));
}

self.addEventListener("push", (event) => {
  let payload = null;
  try {
    payload = event.data ? event.data.json() : null;
  } catch {
    payload = null;
  }
  if (!payload || typeof payload.title !== "string") return;
  event.waitUntil(
    Promise.all([closeTags(payload.clear), storedWords()]).then(([, words]) =>
      self.registration.showNotification(batchTitle(words, payload) || payload.title, {
        body: batchBody(words, payload) || [subjectLead(words, payload.subject) || words[`status_${payload.status_code}`] || words[payload.state], subjectWords(words, payload.subject) || payload.detail, payload.place].filter(isWord).join(" · "),
        tag: payload.tag,
        icon: "/m/icon-192.png",
        badge: "/m/icon-192.png",
        data: { device_id: payload.device_id, pane_id: payload.pane_id, room: ROOM },
      }),
    ),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const data = event.notification.data ?? {};
  const tag = data.device_id && data.pane_id ? `${data.device_id}|${data.pane_id}` : null;
  event.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((windows) => {
      const query = new URLSearchParams();
      if (data.room) query.set("host", data.room);
      if (tag) query.set("open", tag);
      const url = `/?${query}`;
      const existing = windows.find((client) => new URL(client.url).origin === self.location.origin);
      if (existing) return existing.navigate(url).then((client) => client?.focus());
      return self.clients.openWindow(url);
    }),
  );
});


// Bound versioned static assets too; no runtime frame is ever admitted here.
async function putShell(key, response) {
  const cache = await caches.open(CACHE);
  await cache.put(key, response);
  const keys = await cache.keys();
  for (const expired of keys.slice(0, Math.max(0, keys.length - 128))) await cache.delete(expired);
}
