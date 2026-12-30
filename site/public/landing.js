// The front page's motion: the films of the app's own screens, and the drawn scenes between them.
// Everything here only moves what index.html already says at rest, so the page reads the same without it.
import { markElement } from "./platform-marks.js";

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const clamp = n => Math.max(0, Math.min(n, 1));
const smooth = t => t * t * (3 - 2 * t);
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
let held = false;                         // the person pressed a pause button

for (const place of $$("[data-platform]")) place.prepend(...place.dataset.platform.split(" ").map(markElement));

// ---- One rule for every moving scene: it runs while it is on screen, the tab is visible and nobody asked it to stop. ----
const scenes = [];
function sync(scene) {
  const run = scene.inView && !document.hidden && !reduced.matches && !held;
  if (run === scene.running) return;
  scene.running = run;
  scene.element.classList.toggle("rest", !run);
  run ? scene.start() : scene.stop();
}
const syncAll = () => scenes.forEach(sync);
function whileSeen(element, start, stop, threshold = .25) {
  const scene = { element, inView: false, running: false, start, stop };
  scenes.push(scene);
  new IntersectionObserver(([entry]) => { scene.inView = entry.isIntersecting; sync(scene); }, { threshold }).observe(element);
}
document.addEventListener("visibilitychange", syncAll);
reduced.addEventListener("change", syncAll);

const holds = $$(".hold");
for (const button of holds) {
  button.hidden = reduced.matches;
  button.addEventListener("click", () => {
    held = !held;
    document.documentElement.classList.toggle("still", held);
    for (const other of holds) other.setAttribute("aria-label", held ? "Play the motion on this page" : "Pause the motion on this page");
    syncAll();
  });
}

// ---- The films, and the mission's chapters. A chapter pressed under reduced motion shows its frame and stays there. ----
// The phone's film is upright, and so is the picture that stands until it plays.
if (matchMedia("(max-width: 740px)").matches) for (const film of $$("video[data-tall-poster]")) film.poster = film.dataset.tallPoster;
for (const film of $$("video[data-film]")) whileSeen(film, () => film.play().catch(() => {}), () => film.pause());
const mission = $("#mission-film"), parts = $$(".parts button"), told = $("#mission-told"), notes = $$(".note");
const startOf = part => Number(part.dataset.at);
function showChapter() {
  const now = mission.currentTime;
  const index = Math.max(0, parts.findLastIndex(part => now >= startOf(part)));
  const end = parts[index + 1] ? startOf(parts[index + 1]) : mission.duration || startOf(parts[index]) + 1;
  parts.forEach((part, i) => {
    part.setAttribute("aria-pressed", String(i === index));
    part.style.setProperty("--p", i === index ? clamp((now - startOf(part)) / (end - startOf(part))) : 0);
  });
  for (const note of notes) note.classList.toggle("on", now >= Number(note.dataset.from) && now < Number(note.dataset.to));
  mission.dataset.chapter = index;
  if (told.textContent !== parts[index].dataset.told) told.textContent = parts[index].dataset.told;
}
for (const part of parts) part.addEventListener("click", () => { mission.currentTime = startOf(part) + (reduced.matches || held ? .9 : .05); });
mission.addEventListener("timeupdate", showChapter);
mission.addEventListener("seeked", showChapter);
showChapter();

// ---- The orchestrator. One clock runs a list of beats; a press on a step moves the clock. ----
const crew = $("#crew"), thought = $("#thought"), settled = $("#settled"), steps = $$(".turns button");
const seat = who => $(`[data-seat="${who}"]`, crew);
let skipping = false, decisions = 0;      // skipping: beats run only to set the scene, with nothing in flight
const quiet = () => skipping || held || reduced.matches;
function say(who, words, mood = "", seconds = 0) {
  const place = seat(who), bar = $(".bar", place);
  $("span", place).textContent = words;
  place.dataset.mood = mood;
  if (!bar) return;
  bar.style.animation = "none";
  if (seconds && !quiet()) { void bar.offsetWidth; bar.style.animation = `fill ${seconds}s linear forwards`; }
}
const job = (who, name) => { $("b", seat(who)).textContent = name; };
function think(words, decided = 0) {
  decisions += decided;
  settled.textContent = decisions;
  thought.textContent = words;
  thought.style.animation = "none";
  if (quiet()) return;
  void thought.offsetWidth; thought.style.animation = "";
}
function fly(who, toMind, asks = false) {
  if (quiet()) return;
  const path = $(`#way-${who}`), length = path.getTotalLength(), start = performance.now();
  const bead = Object.assign(document.createElement("i"), { className: `bead${asks ? " orange" : ""}` });
  crew.append(bead);
  (function step(now) {
    const t = clamp((now - start) / 380), at = path.getPointAtLength(length * (toMind ? 1 - smooth(t) : smooth(t)));
    bead.style.left = `${at.x / 13.44}%`; bead.style.top = `${at.y / 7.56}%`;
    t < 1 && bead.isConnected ? requestAnimationFrame(step) : bead.remove();
  })(start);
}
const FIRST = {                           // each one's first job: its name, why it got it, how long it takes
  claude: ["Invoice API", "Opus, for the hard part", 5], codex: ["CSV export", "Fast and exact", 6], agy: ["Export guide", "Writes well", 1.2],
  grok: ["Edge cases", "Likes to break things", 3.4], hermes: ["Billing table", "Knows the schema", 6], pi: ["Release notes", "Small job", 7],
};
const everyone = Object.keys(FIRST);
let approved = true;
const beats = [
  [0, () => { decisions = 0; $$(".bead", crew).forEach(bead => bead.remove()); everyone.forEach(who => { job(who, FIRST[who][0]); say(who, "Resting", "rest"); }); say("you", "Ship invoice exports", "speak"); think("Listening"); }],
  [.2, () => fly("you", false)],
  [.6, () => think("Six parts. Each goes to the agent that does it best.", 6)],
  [1.1, () => everyone.forEach(who => fly(who, false))],
  [1.5, () => { everyone.forEach(who => say(who, FIRST[who][1], "work", FIRST[who][2])); say("you", "Nothing needs you"); }],
  [2.7, () => { say("agy", "Guide is written", "done"); fly("agy", true); }],
  [3.1, () => think("Reads well. Now the screenshots.", 1)],
  [3.4, () => fly("agy", false)],
  [3.6, () => { say("codex", "Comma or tab?", "ask"); fly("codex", true); }],
  [3.8, () => { job("agy", "Screenshots"); say("agy", "On it", "work", 6); }],
  [4.0, () => think("Comma. The spec opens it in Excel.", 1)],
  [4.3, () => fly("codex", false)],
  [4.6, () => say("pi", "No move for 20 minutes", "quiet")],
  [4.7, () => say("codex", "Got it", "work", 5)],
  [4.9, () => { think("Pi went quiet. Waking it.", 1); fly("pi", false); }],
  [5.3, () => say("pi", "Back at work", "work", 4)],
  [5.5, () => { say("grok", "All tests pass", "done"); fly("grok", true); }],
  [5.9, () => think("Two cases never ran. Run them.", 1)],
  [6.2, () => fly("grok", false)],
  [6.6, () => say("grok", "Running the other two", "work", 3)],
  [6.7, () => { say("claude", "API is ready", "done"); fly("claude", true); }],
  [7.1, () => think("Codex, read the API before I take it.", 1)],
  [7.4, () => fly("codex", false)],
  [7.8, () => { job("codex", "Review the API"); say("codex", "Reading the diff", "work", 3); }],
  [8.3, () => { say("hermes", "Drop the old column?", "ask"); fly("hermes", true); }],
  [8.7, () => think("That one is not mine to decide.")],
  [9.0, () => fly("you", true, true)],
  [9.4, () => { approved = true; say("you", "Drop the old column?", "turn"); }],
  [11.6, () => { say("you", approved ? "Approved" : "Not now", "done"); fly("you", false); }],
  [12.0, () => { think(approved ? "Approved. Go on." : "Then the column stays."); fly("hermes", false); }],
  [12.4, () => say("hermes", approved ? "Dropping it" : "Leaving it in", "work", 1)],
  [13.2, () => { everyone.forEach(who => say(who, "Done", "done")); think("Six parts in. I asked you once."); say("you", "Six pull requests are ready", "done"); }],
];
const LOOP = 15.6, TURN = [9.4, 11.6], starts = steps.map(startOf), choice = $(".yes-no", crew);
let clock = 0, next = 0, last = 0, frame = 0;
function advance(to) {
  while (next < beats.length && beats[next][0] <= to) beats[next++][1]();
  clock = to;
  const index = Math.max(0, starts.findLastIndex(start => clock >= start));
  steps.forEach((step, i) => step.setAttribute("aria-pressed", String(i === index)));
}
function seek(to) { skipping = true; next = 0; advance(to); skipping = false; }
function tick(now) {
  let to = clock + Math.min(.1, (now - last) / 1000);
  last = now;
  // The question waits for a person whose pointer or focus is on its buttons.
  if (clock >= TURN[0] && clock < TURN[1] && choice.matches(":hover, :focus-within")) to = Math.min(to, TURN[1] - .05);
  to >= LOOP ? seek(0) : advance(to);
  frame = requestAnimationFrame(tick);
}
whileSeen(crew, () => { last = performance.now(); frame = requestAnimationFrame(tick); }, () => cancelAnimationFrame(frame));
steps.forEach((step, i) => step.addEventListener("click", () => {
  seek(reduced.matches || held ? (starts[i + 1] ?? 9.5) - .05 : starts[i]);
  const top = crew.getBoundingClientRect().top;
  if (top < 0) scrollTo({ top: scrollY + top - 14, behavior: reduced.matches ? "auto" : "smooth" });
}));
$$(".yes-no button", crew).forEach((button, i) => button.addEventListener("click", () => {
  if (clock < TURN[0] || clock >= TURN[1]) return;
  approved = i === 0;
  advance(TURN[1]);
  if (reduced.matches || held) advance(12.4);
}));
seek(reduced.matches ? 13.3 : 0);

// ---- The machines: letters fly between them, and wait while one is away. ----
const yard = $("#yard"), cutter = $("#line-cut"), pile = $("#pile"), MOST = 4;
const PLACES = { mac: [21.6, 63], mini: [45, 57], linux: [65.8, 50], phone: [84, 55] };
const LETTERS = [                         // from, to, who wrote it (nobody: the person), the words, whether it asks the person
  ["mac", "linux", "claude-code.png", "Run the export tests on Linux."],
  ["linux", "mac", "codex.png", "38 pass. One needs a Mac."],
  ["mac", "mini", "claude-code.png", "Can you take that one?"],
  ["linux", "mini", "codex.png", "Is the staging database free?"],
  ["mini", "mac", "antigravity.svg", "Done. It passes here."],
  ["mini", "linux", "antigravity.svg", "Yes, go ahead."],
  ["mac", "phone", "claude-code.png", "Merge both?", true],
  ["phone", "mac", null, "Yes, merge them."],
];
const waiting = [];
let away = false, turn = 0, post = 0;
function arrive([, to, mark, words, asks]) {
  const box = $(`[data-mail="${to}"]`, yard);
  const from = mark ? Object.assign(document.createElement("img"), { src: `./assets/agents/${mark}`, alt: "" }) : Object.assign(document.createElement("b"), { textContent: "You" });
  box.replaceChildren(from, Object.assign(document.createElement("span"), { textContent: words }));
  box.classList.toggle("asks", Boolean(asks));
  box.style.animation = "none";
  box.style.opacity = reduced.matches || held ? 1 : "";
  if (reduced.matches || held) return;
  void box.offsetWidth; box.style.animation = "mail 3.4s both";
}
function send(letter, stops = false) {
  if (reduced.matches) { stops ? hold(letter) : arrive(letter); return; }
  const [from, to] = [PLACES[letter[0]], PLACES[letter[1]]], far = Math.abs(from[0] - to[0]), rise = 9 + far * .28, until = stops ? .62 : 1;
  const envelope = Object.assign(document.createElement("img"), { src: "./assets/landing/letter.webp", alt: "", className: "envelope" });
  const frames = Array.from({ length: 17 }, (_, i) => {
    const t = smooth(i / 16) * until, lean = (to[0] > from[0] ? 1 : -1) * (t - .5) * 26, size = .55 + Math.sin(Math.PI * Math.min(1, t / until)) * .45 + (stops ? t * .3 : 0);
    return { left: `${from[0] + (to[0] - from[0]) * t}%`, top: `${from[1] + (to[1] - from[1]) * t - 4 * rise * t * (1 - t)}%`, transform: `translate(-50%, -50%) rotate(${lean}deg) scale(${size})`, opacity: i ? 1 : 0 };
  });
  yard.append(envelope);
  envelope.animate(frames, { duration: 760 + far * 6, fill: "forwards" }).finished.then(() => {
    if (away && letter[1] === "linux") return hold(letter, envelope);     // also one that was on its way when the line went
    envelope.remove();
    arrive(letter);
  }, () => {});
}
function hold(letter, envelope) { waiting.push([letter, envelope]); showPile(); }
function showPile() {
  pile.hidden = !away;
  pile.textContent = waiting.length ? `Away. ${waiting.length} letter${waiting.length > 1 ? "s" : ""} waiting` : "Away. Codex keeps working";
  waiting.forEach(([, envelope], i) => envelope && Object.assign(envelope.style, { zIndex: 3 + i, marginTop: `${-i * 9}px`, marginLeft: `${i * 7}px` }));
}
function deliver() {
  let letter = LETTERS[turn++ % LETTERS.length];
  while (away && letter[0] === "linux") letter = LETTERS[turn++ % LETTERS.length];
  const stops = away && letter[1] === "linux";
  if (!stops || waiting.length < MOST) send(letter, stops);
}
cutter.addEventListener("click", () => {
  away = !away;
  yard.classList.toggle("away", away);
  cutter.textContent = away ? "Bring the server back" : "Cut the server's line";
  if (away) { turn = 0; deliver(); } else waiting.splice(0).forEach(([letter, envelope], i) => { envelope?.remove(); setTimeout(() => send(["mini", ...letter.slice(1)], away), i * 220); });
  showPile();
});
whileSeen(yard, () => { deliver(); post = setInterval(deliver, 1150); }, () => clearInterval(post), .3);
if (reduced.matches) [LETTERS[0], LETTERS[4], LETTERS[6]].forEach(arrive);

// ---- The bot's room: three real screens. ----
const rooms = $$(".rooms button"), shots = $$(".bot-shots img");
let room = 0, roomTimer = 0, chosen = false;
function showRoom(index) {
  room = index;
  rooms.forEach((button, i) => button.setAttribute("aria-pressed", String(i === index)));
  shots.forEach((shot, i) => { shot.classList.toggle("on", i === index); shot.setAttribute("aria-hidden", String(i !== index)); });
}
rooms.forEach((button, i) => button.addEventListener("click", () => { chosen = true; clearInterval(roomTimer); showRoom(i); }));
whileSeen($(".bot-shots"), () => { if (!chosen) roomTimer = setInterval(() => showRoom((room + 1) % rooms.length), 3600); }, () => clearInterval(roomTimer), .4);
showRoom(0);

// ---- Memory and switching play each time they come into view. ----
for (const scene of $$("[data-play]")) new IntersectionObserver(([entry]) => scene.classList.toggle("play", entry.isIntersecting), { threshold: .35 }).observe(scene);

// ---- Hide AI's sieve goes from "everything" to "only two" and back. It rests on "only two". ----
const sieve = $("#sieve"), LASTS = [1800, 5100];
let sieveTimer = 0;
function sift(step) { sieve.dataset.step = step; sieveTimer = setTimeout(sift, LASTS[step], 1 - step); }
whileSeen(sieve, () => sift(0), () => { clearTimeout(sieveTimer); sieve.dataset.step = 1; });

// ---- The work that rolls on: the scroll turns the wheel, and halfway another agent takes the ride. ----
const run = $("#run"), strip = $(".run-strip"), roller = $("#roller"), wheel = $(".wheel", roller), rider = $("img", roller);
let rolling = 0, second = false;
function roll() {
  rolling = 0;
  const at = run.getBoundingClientRect();
  if (at.bottom < 0 || at.top > innerHeight) return;
  const p = clamp((innerHeight - at.top) / (innerHeight + at.height)), x = at.width * (-.04 + 1.08 * p), slide = p * 260;
  strip.style.backgroundPositionX = `${-slide}px`;
  roller.style.left = `${x}px`;
  wheel.style.rotate = `${(x + slide) / 52}rad`;
  if (p > .52 === second) return;
  second = !second;
  rider.src = `./assets/agents/${second ? "antigravity.svg" : "claude-code.png"}`;
  roller.classList.remove("hop"); void roller.offsetWidth; roller.classList.add("hop");
}
if (!reduced.matches) {
  addEventListener("scroll", () => { rolling ||= requestAnimationFrame(roll); }, { passive: true });
  addEventListener("resize", () => { rolling ||= requestAnimationFrame(roll); });
  roll();
}
