// The pick overlay's page, one per display (Ask with a hotkey, Doop redesign ①; the label at the pointer, Doop
// "Hide & Peek 마우스 옆 이름표 (12-17)", A).
// The host sends what to draw: this display's bounds, theme and OS, where the
// pointer was at the press, whether the pick shows yet, the windows front to
// back with what the label shows of those the pointer was over (`looks`: the
// window's picture at the press and its app's icon, each once it is in), and
// the picked target, all in screen DIPs. A null state ends the pick: the page
// draws nothing and says so (`cleared`), and the same page draws the next one.
// Nothing dims the apps but a drag, which dims what lies outside its region while
// it runs; the window under the pointer has a lime ring. From the first state
// that shows the pick, Hide's face stands beside the pointer, and over a window it carries that
// window's picture with its app's icon and its app's name, the window a press
// there picks whole and attaches; over no window the face stands alone. The state
// before that (macOS, until the screen's picture has begun) draws nothing, since
// anything drawn then is in the picture. A picked window keeps a strong edge, and
// the label says it is picked while the pointer is over it. The page draws the
// label and the live drag cutout locally at 60fps with zero OS calls, and tells
// the host each change of the window under the pointer, the start of a drag, a
// click, with the id of the window under it, or a finished drag, in screen DIPs.
// The keyboard never comes here: the window cannot be focused, and Escape is the
// host's. A drag picks a region at any time. The overlay takes every click while
// it is up, so the app under it never sees one.
"use strict";

// A press that moves less than this many DIPs is a click; the main process takes the page's call (`ask/pick.ts`).
const DRAG_THRESHOLD = 4;
const TAG_GAP = 6;
const EDGE_PAD = 4;
/** The label's place from the pointer's tip; at the screen's right or bottom edge it stands on the pointer's other side. */
const FACE_OFFSET = { x: 16, y: 18 };

let state = null;
let press = null;
let lastPoint = null;
/** The window id last told to the host as under the pointer (null for none), "" before the first. */
let told = "";
/** This press has shown the pick, so the label stands at the pointer from here until the pick ends. */
let pickShown = false;
/** The window under the pointer, which the label names and a click picks. */
let hovered = null;

const hover = document.getElementById("hover");
const target = document.getElementById("target");
const targetTag = document.getElementById("target-tag");
const drag = document.getElementById("drag");
const dragLabel = document.getElementById("drag-label");
const face = document.getElementById("face");
const facePicture = document.getElementById("face-picture");
const faceIcon = document.getElementById("face-icon");
const faceName = document.getElementById("face-name");

/**
 * Places a box over `rect`, `around` larger on each side for a border drawn around it, cut to this display: a window that
 * fills the screen, or reaches past it, keeps its whole edge in sight.
 */
function place(element, rect, around = 0) {
  const left = Math.max(0, rect.x - state.display.x - around);
  const top = Math.max(0, rect.y - state.display.y - around);
  const right = Math.min(state.display.width, rect.x - state.display.x + rect.width + around);
  const bottom = Math.min(state.display.height, rect.y - state.display.y + rect.height + around);
  element.style.left = `${left}px`;
  element.style.top = `${top}px`;
  element.style.width = `${Math.max(0, right - left)}px`;
  element.style.height = `${Math.max(0, bottom - top)}px`;
}

function overlaps(rect) {
  const d = state.display;
  return rect.x < d.x + d.width && rect.x + rect.width > d.x && rect.y < d.y + d.height && rect.y + rect.height > d.y;
}

function holds(rect, x, y) {
  return x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height;
}

/** A tag's laid-out height, which pick.css sets (`--pick-tag-height`); a tag is shown before it is placed. */
function tagHeight(el) {
  return el && el.offsetHeight > 0 ? el.offsetHeight : 0;
}

function tagWidth(el) {
  return (el && typeof el.offsetWidth === "number" && el.offsetWidth > 0) ? el.offsetWidth : 120;
}

function clampPos(el, x, y) {
  const w = tagWidth(el);
  const maxX = Math.max(EDGE_PAD, state.display.width - w - EDGE_PAD);
  const maxY = Math.max(EDGE_PAD, state.display.height - tagHeight(el) - EDGE_PAD);
  el.style.left = `${Math.round(Math.min(Math.max(x, EDGE_PAD), maxX))}px`;
  el.style.top = `${Math.round(Math.min(Math.max(y, EDGE_PAD), maxY))}px`;
}

/** Places a picked region's tag above it, and below one whose small window stands above it (`tagBelow`) or that has no room above; a window has none. */
function placeTargetTag(picked) {
  if (!targetTag) return;
  if (!picked || !picked.tag || !overlaps(picked.rect)) {
    targetTag.hidden = true;
    return;
  }
  targetTag.textContent = picked.tag;
  targetTag.hidden = false;
  const rx = picked.rect.x - state.display.x;
  const ry = picked.rect.y - state.display.y;
  const height = tagHeight(targetTag);
  const above = !picked.tagBelow && ry - height - TAG_GAP >= EDGE_PAD;
  clampPos(targetTag, rx, above ? ry - height - TAG_GAP : ry + picked.rect.height + TAG_GAP);
}

function draw() {
  const picked = state.target;
  const here = picked && overlaps(picked.rect);
  target.hidden = !here;
  target.dataset.kind = picked ? picked.kind : "";
  // A region's dashed edge is drawn in it, as the drag drew it; a window's stands around it.
  if (here) place(target, picked.rect, picked.kind === "region" ? 0 : target.clientLeft || 0);
  placeTargetTag(here ? picked : null);
}

/** The window under a point, front to back: what the label names there, and a click picks; none over one of Hide's own, which covers what is behind it. */
function windowAt(x, y) {
  const hit = state.windows.find((window) => holds(window.rect, x, y));
  return hit && !hit.own ? hit : null;
}

function screenPoint(event) {
  return { x: event.clientX + state.display.x, y: event.clientY + state.display.y };
}

function region(from, to) {
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.abs(to.x - from.x), height: Math.abs(to.y - from.y) };
}

/** Shows an image element with `src`, or hides it; the same picture is not set again, so it is not decoded again. */
function showImage(element, src) {
  element.hidden = !src;
  if (!src || element.dataset.src === src) return;
  element.dataset.src = src;
  element.src = src;
}

/**
 * Draws the label beside the pointer while the pick shows: Hide's face, and over a window its picture with its app's
 * icon on it (the icon alone until the picture is in) and its app's name, which says it is picked while it is the pick;
 * the face alone over no window and while a drag runs. With the pointer on another display it is drawn there.
 */
function drawFace() {
  const shown = Boolean(lastPoint) && pickShown;
  face.hidden = !shown;
  drawHover(shown && !(press && press.dragging) ? hovered : null);
  if (!shown) return;
  const under = press && press.dragging ? null : hovered;
  const look = (under && state.looks && state.looks[under.id]) || null;
  const picked = Boolean(under && state.target && state.target.kind === "window" && state.target.windowId === under.id);
  face.dataset.named = under ? "true" : "false";
  face.dataset.picked = picked ? "true" : "false";
  face.dataset.picture = look && look.picture ? "true" : "false";
  showImage(facePicture, look && look.picture);
  showImage(faceIcon, look && look.icon);
  faceName.hidden = !under;
  faceName.textContent = under ? (picked ? `${under.app} · ${state.words.picked}` : under.app) : "";
  const x = lastPoint.x - state.display.x;
  const y = lastPoint.y - state.display.y;
  const w = face.offsetWidth || 0;
  const h = face.offsetHeight || 0;
  const left = x + FACE_OFFSET.x + w + EDGE_PAD <= state.display.width ? x + FACE_OFFSET.x : x - FACE_OFFSET.x - w;
  const top = y + FACE_OFFSET.y + h + EDGE_PAD <= state.display.height ? y + FACE_OFFSET.y : y - FACE_OFFSET.y - h;
  face.style.translate = `${left}px ${top}px`;
}

/**
 * Rings the window under the pointer, which a click there picks, lime with a soft glow; none over no window, over one
 * of Hide's own, while a drag runs, or over the window already picked, whose edge says so.
 */
function drawHover(under) {
  const picked = Boolean(under && state && state.target && state.target.kind === "window" && state.target.windowId === under.id);
  const ring = under && !picked && overlaps(under.rect) ? under : null;
  hover.hidden = !ring;
  if (ring) place(hover, ring.rect, hover.clientLeft || 0);
}

/** Tells the host the window under the pointer, once per change, so the label gets its picture and icon; null when it is over no window, or left. */
function tellOutline(under) {
  const id = under ? under.id : null;
  if (id === told) return;
  told = id;
  window.hidePick.pointer("outline", lastPoint ? lastPoint.x : 0, lastPoint ? lastPoint.y : 0, id);
}

function updateHover(point) {
  if (!state || !point) return;
  hovered = windowAt(point.x, point.y);
  tellOutline(hovered);
}

/** The pick ended: nothing of it is drawn, and once that is on the screen the host puts the window away. */
function clear() {
  state = null;
  press = null;
  lastPoint = null;
  told = "";
  pickShown = false;
  hovered = null;
  for (const element of [hover, target, targetTag, drag, dragLabel, face]) element.hidden = true;
  window.requestAnimationFrame(() => window.requestAnimationFrame(() => window.hidePick.pointer("cleared", 0, 0)));
}

window.hidePick.onState((next) => {
  if (next === null) return clear();
  // A new press starts with no hover and no drag of the last one, and the pointer where it stood at the press, which no
  // move has told yet; a redraw of the same one (the windows, a frame arriving, a look, a new target) keeps a
  // press in progress, so the drag still ends as a region.
  if (!state || state.session !== next.session) {
    press = null;
    lastPoint = next.pointer;
    told = "";
    pickShown = false;
    hovered = null;
  }
  state = next;
  if (next.shown) pickShown = true;
  if (document.documentElement) {
    if (document.documentElement.classList) document.documentElement.classList.toggle("dark", Boolean(next.dark));
    if (document.documentElement.dataset) document.documentElement.dataset.platform = next.platform || "";
  }
  if (!(press && press.dragging)) {
    drag.hidden = true;
    if (dragLabel) dragLabel.hidden = true;
    draw();
    if (lastPoint) updateHover(lastPoint);
  }
  drawFace();
});

document.addEventListener("mousemove", (event) => {
  if (!state) return;
  const point = screenPoint(event);
  lastPoint = point;
  if (press && (Math.abs(point.x - press.x) >= DRAG_THRESHOLD || Math.abs(point.y - press.y) >= DRAG_THRESHOLD) && !press.dragging) {
    press.dragging = true;
    window.hidePick.pointer("drag", point.x, point.y);
  }
  if (press && press.dragging) {
    target.hidden = true;
    if (targetTag) targetTag.hidden = true;
    const rect = region(press, point);
    drag.hidden = false;
    place(drag, rect);
    if (dragLabel) {
      dragLabel.textContent = `${Math.round(rect.width)} × ${Math.round(rect.height)}`;
      dragLabel.hidden = false;
      clampPos(dragLabel, rect.x - state.display.x + rect.width + TAG_GAP, rect.y - state.display.y + rect.height + TAG_GAP);
    }
  } else updateHover(point);
  drawFace();
});

// The pointer left this display's overlay (for another display, or the small window over it): its label goes, and
// a redraw that comes in later finds no point to label again.
document.addEventListener("mouseout", (event) => {
  if (event.relatedTarget || !state || (press && press.dragging)) return;
  lastPoint = null;
  hovered = null;
  tellOutline(null);
  drawFace();
});

document.addEventListener("mousedown", (event) => {
  if (!state || event.button !== 0) return;
  press = { ...screenPoint(event), dragging: false };
});

document.addEventListener("mouseup", (event) => {
  if (!state || !press || event.button !== 0) return;
  const point = screenPoint(event);
  const dragged = press.dragging;
  // A finished drag stays drawn until the host's next state draws it as the pick, so the screen never flashes between them.
  if (dragged) window.hidePick.pointer("region", press.x, press.y, point.x, point.y);
  else {
    // The click picks the window under the point, by the same test as the label, so the two never differ.
    const under = windowAt(point.x, point.y);
    window.hidePick.pointer("click", point.x, point.y, under ? under.id : null);
  }
  press = null;
  drawFace();
});
