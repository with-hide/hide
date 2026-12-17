// The pick overlay's page, one per display (Ask with a hotkey, Doop redesign ①).
// The host sends what to draw: this display's bounds, theme and OS, where the
// pointer was at the press, whether the operator still chooses (Hide's face
// stands beside the pointer then), the windows front to back with their
// pre-sorted hit-testable elements, and the picked target, all in screen
// DIPs. The windows and the target come after the press: until then the page
// draws the face alone and takes a press or a drag all the same. A null state
// ends the pick: the page draws nothing and says so (`cleared`), and the same
// page draws the next one. From the first state that shows the face or a pick,
// every display dims but what is outlined at the pointer, so the person sees at
// once that the pick is on; the state before that (macOS, until the screen's
// picture has begun) draws nothing, since anything drawn then is in the picture. The page
// draws the face, the hover, the dim and the live drag cutout locally at 60fps with zero OS calls, and tells the host
// each change of what it outlines (which reads an unread window, and is what typing without a pick asks about),
// the start of a drag, a click, with the ids of what it outlined there, or a finished drag, in screen DIPs. The keyboard
// never comes here: the window cannot be focused, and Escape is the host's.
// The whole window comes first: before anything is picked the pointer outlines, and a click picks, the window under it
// alone, lightly tinted with the rest of the screen dimmed. Once a pick stands, the elements of its window are outlined,
// dashed and unfilled so that only the pick looks picked, and a click there narrows the pick to one; any other window is
// still outlined, and picked, whole. A drag picks a region at any time. The overlay takes every click
// while it is up, so the app under it never sees one.
"use strict";

// A press that moves less than this many DIPs is a click; the main process takes the page's call (`ask/pick.ts`).
const DRAG_THRESHOLD = 4;
const TAG_GAP = 6;
const EDGE_PAD = 4;
/** The face's place from the pointer's tip; at the screen's right or bottom edge it stands on the pointer's other side. */
const FACE_OFFSET = { x: 16, y: 18 };

let state = null;
let press = null;
let lastPoint = null;
/** The window and element last told to the host as outlined. */
let told = "";
/** This press has shown the face or a pick, so the screen dims from here until the pick ends. */
let pickShown = false;
/** The window outlined whole at the pointer, which stays clear of the dim while nothing is picked. */
let hovered = null;

const target = document.getElementById("target");
const targetTag = document.getElementById("target-tag");
const hover = document.getElementById("hover");
const hoverLabel = document.getElementById("hover-label");
const drag = document.getElementById("drag");
const dragLabel = document.getElementById("drag-label");
const face = document.getElementById("face");
const faceWords = document.getElementById("face-words");
const dims = ["top", "bottom", "left", "right"].map((side) => document.getElementById(`dim-${side}`));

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

/** The four panels around the clear rectangle, in this display's own pixels; with the pick on another display, the top one covers it all. */
function dimAround(clear) {
  const w = state.display.width;
  const h = state.display.height;
  if (!clear) return [[0, 0, w, h], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]];
  const x = Math.max(0, clear.x - state.display.x);
  const y = Math.max(0, clear.y - state.display.y);
  const right = Math.min(w, clear.x + clear.width - state.display.x);
  const bottom = Math.min(h, clear.y + clear.height - state.display.y);
  return [[0, 0, w, y], [0, bottom, w, h - bottom], [0, y, x, bottom - y], [right, y, w - right, bottom - y]];
}

function undim() {
  for (const dim of dims) Object.assign(dim.style, { width: "0px", height: "0px" });
}

function setDims(clear) {
  dimAround(clear).forEach(([x, y, width, height], index) => {
    Object.assign(dims[index].style, {
      left: `${x}px`,
      top: `${y}px`,
      width: `${Math.max(0, width)}px`,
      height: `${Math.max(0, height)}px`,
    });
  });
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

/**
 * Places the primary PickTag inside a picked window's bottom left, clear of the title and tool bars the pointer goes to
 * next, as much of the window as this display shows; above an element or a region, and below one whose small window
 * stands above it (`tagBelow`) or that has no room above.
 */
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
  if (picked.kind === "window") {
    const bottom = Math.min(state.display.height, ry + picked.rect.height);
    clampPos(targetTag, Math.max(0, rx) + TAG_GAP, bottom - height - TAG_GAP);
    return;
  }
  const above = !picked.tagBelow && ry - height - TAG_GAP >= EDGE_PAD;
  clampPos(targetTag, rx, above ? ry - height - TAG_GAP : ry + picked.rect.height + TAG_GAP);
}

/** Places a window's quiet PickTag above it, or inside its top left where the screen ends above it. */
function placeHoverTag(rect) {
  if (!hoverLabel) return;
  const rx = Math.max(0, rect.x - state.display.x);
  const ry = Math.max(0, rect.y - state.display.y);
  const height = tagHeight(hoverLabel);
  const y = ry - height - TAG_GAP >= EDGE_PAD ? ry - height - TAG_GAP : ry + TAG_GAP;
  clampPos(hoverLabel, rx + TAG_GAP, y);
}

/**
 * Dims everything but the pick, or before one the window outlined at the pointer (all of this display when there is
 * none here), once the press is shown; a window that fills its display leaves nothing to dim. A finished drag stays as
 * it was drawn until the host's next state.
 */
function drawDims() {
  if (!pickShown) return undim();
  if (!drag.hidden) return;
  const picked = state.target;
  if (picked) return setDims(overlaps(picked.rect) ? picked.rect : null);
  setDims(hovered ? hovered.rect : null);
}

function draw() {
  const picked = state.target;
  const here = picked && overlaps(picked.rect);
  target.hidden = !here;
  target.dataset.kind = picked ? picked.kind : "";
  // A region's dashed edge is drawn in it, as the drag drew it; a window's and an element's stand around them.
  if (here) place(target, picked.rect, picked.kind === "region" ? 0 : target.clientLeft || 0);
  drawDims();
  placeTargetTag(here ? picked : null);
}

function windowAt(x, y) {
  return state.windows.find((window) => holds(window.rect, x, y)) || null;
}

/** First match in the window's pre-sorted (`area ASC, depth DESC`) elements array. */
function elementAt(win, x, y) {
  const list = win && Array.isArray(win.elements) ? win.elements : null;
  if (!list || list.length === 0) return null;
  for (let i = 0; i < list.length; i += 1) {
    if (holds(list[i].rect, x, y)) return list[i];
  }
  return null;
}

/**
 * What the page outlines, and a click picks, at a point: the window under it, and an element of it only when that window
 * is the one already picked, so the first click takes the whole window and a second one inside it narrows the pick.
 */
function outlineAt(x, y) {
  const under = windowAt(x, y);
  const picked = state.target && state.target.windowId;
  return { under, el: under && picked === under.id ? elementAt(under, x, y) : null };
}

function screenPoint(event) {
  return { x: event.clientX + state.display.x, y: event.clientY + state.display.y };
}

function region(from, to) {
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.abs(to.x - from.x), height: Math.abs(to.y - from.y) };
}

/** Draws Hide's face beside the pointer while the operator chooses, and alone while they drag; with the pointer on another display it is drawn there. */
function drawFace() {
  const dragging = Boolean(press && press.dragging);
  const shown = Boolean(lastPoint) && (dragging || state.choosing);
  face.dataset.dragging = dragging ? "true" : "false";
  face.hidden = !shown;
  if (!shown) return;
  const x = lastPoint.x - state.display.x;
  const y = lastPoint.y - state.display.y;
  const w = face.offsetWidth || 0;
  const h = face.offsetHeight || 0;
  const left = x + FACE_OFFSET.x + w + EDGE_PAD <= state.display.width ? x + FACE_OFFSET.x : x - FACE_OFFSET.x - w;
  const top = y + FACE_OFFSET.y + h + EDGE_PAD <= state.display.height ? y + FACE_OFFSET.y : y - FACE_OFFSET.y - h;
  face.style.translate = `${left}px ${top}px`;
}

function hideHover() {
  hover.hidden = true;
  if (hoverLabel) hoverLabel.hidden = true;
  hovered = null;
}

/** Tells the host what this page outlines at the pointer, once per change; nothing when it is over no window, or left. */
function tellOutline(under, el) {
  const ids = [under ? under.id : null, el ? el.id : null];
  const key = JSON.stringify(ids);
  if (key === told) return;
  told = key;
  window.hidePick.pointer("outline", lastPoint ? lastPoint.x : 0, lastPoint ? lastPoint.y : 0, ids[0], ids[1]);
}

function updateHover(point) {
  if (!state || !point) return;
  const { under, el } = outlineAt(point.x, point.y);
  tellOutline(under, el);
  outline(under, el);
  drawDims();
}

/** Draws what is outlined at the pointer: an element of the picked window as a light dashed line alone, or a window whole. */
function outline(under, el) {
  if (!under) return hideHover();
  if (el) {
    const alreadyPicked = state.target && state.target.kind === "element" && state.target.windowId === under.id && state.target.elementId === el.id;
    hideHover();
    if (alreadyPicked) return;
    hover.hidden = false;
    hover.dataset.kind = "element";
    place(hover, el.rect);
    return;
  }
  if (state.target && state.target.kind === "window" && state.target.windowId === under.id) return hideHover();
  hovered = under;
  hover.hidden = false;
  hover.dataset.kind = "window";
  place(hover, under.rect);
  if (hoverLabel) {
    hoverLabel.textContent = `${under.app} · ${state.words.window}`;
    hoverLabel.hidden = false;
    placeHoverTag(under.rect);
  }
}

/** The pick ended: nothing of it is drawn, and once that is on the screen the host puts the window away. */
function clear() {
  state = null;
  press = null;
  lastPoint = null;
  told = "";
  pickShown = false;
  hovered = null;
  for (const element of [target, targetTag, hover, hoverLabel, drag, dragLabel, face]) element.hidden = true;
  undim();
  window.requestAnimationFrame(() => window.requestAnimationFrame(() => window.hidePick.pointer("cleared", 0, 0)));
}

window.hidePick.onState((next) => {
  if (next === null) return clear();
  // A new press starts with no hover and no drag of the last one, and the pointer where it stood at the press, which no
  // move has told yet; a redraw of the same one (the windows, a frame or an element tree arriving, a new target) keeps a
  // press in progress, so the drag still ends as a region.
  if (!state || state.session !== next.session) {
    press = null;
    lastPoint = next.pointer;
    told = "";
    pickShown = false;
    hideHover();
  }
  state = next;
  if (next.choosing || next.target) pickShown = true;
  faceWords.textContent = next.words.face;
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
  drawFace();
  if (press && press.dragging) {
    hideHover();
    target.hidden = true;
    if (targetTag) targetTag.hidden = true;
    const rect = region(press, point);
    drag.hidden = false;
    place(drag, rect);
    setDims(rect);
    if (dragLabel) {
      dragLabel.textContent = `${Math.round(rect.width)} × ${Math.round(rect.height)}`;
      dragLabel.hidden = false;
      clampPos(dragLabel, rect.x - state.display.x + rect.width + TAG_GAP, rect.y - state.display.y + rect.height + TAG_GAP);
    }
    return;
  }
  updateHover(point);
});

// The pointer left this display's overlay (for another display, or the small window over it): its outline goes, and
// a redraw that comes in later finds no point to outline again.
document.addEventListener("mouseout", (event) => {
  if (event.relatedTarget || !state || (press && press.dragging)) return;
  lastPoint = null;
  tellOutline(null, null);
  hideHover();
  drawDims();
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
    // The click picks what this page outlines at the point, by the same test as the hover, so the two never differ.
    const { under, el } = outlineAt(point.x, point.y);
    window.hidePick.pointer("click", point.x, point.y, under ? under.id : null, el ? el.id : null);
  }
  press = null;
  drawFace();
});
