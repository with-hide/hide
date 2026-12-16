// The pick overlay's page, one per display (Ask with a hotkey, Doop redesign ①).
// The host sends what to draw: this display's bounds, theme and OS, where the
// pointer was at the press, whether the operator still chooses (Hide's face
// stands beside the pointer then), the windows front to back with their
// pre-sorted hit-testable elements, and the picked target, all in screen
// DIPs. The windows and the target come after the press: until then the page
// draws the face alone and takes a press or a drag all the same. A null state
// ends the pick: the page draws nothing and says so (`cleared`), and the same
// page draws the next one. The page
// draws the face, the hover and the live drag cutout locally at 60fps with zero OS calls, and tells the host
// each change of what it outlines (which reads an unread window, and is what typing without a pick asks about),
// the start of a drag, a click, with the ids of what it outlined there, or a finished drag, in screen DIPs. The keyboard
// never comes here: the window cannot be focused, and Escape is the host's.
// Held down with the system's own modifier (⌘ on macOS, Ctrl on Windows), the pointer outlines and a click picks the
// whole window under it, whatever element it is over: the overlay takes every click while it is up, so the app under it
// never sees that modifier's click.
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
/** The whole-window modifier was held at the pointer's last move. */
let whole = false;

const target = document.getElementById("target");
const targetTag = document.getElementById("target-tag");
const hover = document.getElementById("hover");
const hoverLabel = document.getElementById("hover-label");
const drag = document.getElementById("drag");
const dragLabel = document.getElementById("drag-label");
const face = document.getElementById("face");
const faceWords = document.getElementById("face-words");
const faceWhole = document.getElementById("face-whole");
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
 * Places the primary PickTag above the pick, inside a window that reaches the screen's top, and below an element or a
 * region whose small window stands above it (`tagBelow`) or that has no room above.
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
  const above = !picked.tagBelow && ry - height - TAG_GAP >= EDGE_PAD;
  if (picked.kind === "window" && !above) clampPos(targetTag, rx + TAG_GAP, ry + TAG_GAP);
  else clampPos(targetTag, rx, above ? ry - height - TAG_GAP : ry + picked.rect.height + TAG_GAP);
}

/** Places a quiet PickTag beside a hovered element (right side centered, flipping left/above/below near edges). */
function placeHoverTag(rect, kind) {
  if (!hoverLabel) return;
  const rx = rect.x - state.display.x;
  const ry = rect.y - state.display.y;
  const w = tagWidth(hoverLabel);
  const height = tagHeight(hoverLabel);
  if (kind === "window") {
    const y = ry - height - TAG_GAP >= EDGE_PAD ? ry - height - TAG_GAP : ry + TAG_GAP;
    clampPos(hoverLabel, rx + TAG_GAP, y);
    return;
  }
  const rightX = rx + rect.width + TAG_GAP;
  const leftX = rx - w - TAG_GAP;
  const midY = ry + (rect.height - height) / 2;
  if (rightX + w + EDGE_PAD <= state.display.width) {
    clampPos(hoverLabel, rightX, midY);
  } else if (leftX >= EDGE_PAD) {
    clampPos(hoverLabel, leftX, midY);
  } else {
    const y = ry - height - TAG_GAP >= EDGE_PAD ? ry - height - TAG_GAP : ry + rect.height + TAG_GAP;
    clampPos(hoverLabel, rx, y);
  }
}

function draw() {
  const picked = state.target;
  const shown = picked && overlaps(picked.rect);
  target.hidden = !shown;
  target.dataset.kind = picked ? picked.kind : "";
  // A region's dashed edge is drawn in it, as the drag drew it; a window's and an element's stand around them.
  if (shown) place(target, picked.rect, picked.kind === "region" ? 0 : target.clientLeft || 0);
  if (picked) setDims(shown ? picked.rect : null);
  else for (const dim of dims) Object.assign(dim.style, { width: "0px", height: "0px" });
  placeTargetTag(shown ? picked : null);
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

/** Whether `event` holds the whole-window modifier: ⌘ on macOS, Ctrl on Windows. */
function wholeWindow(event) {
  return state.platform === "darwin" ? event.metaKey : event.ctrlKey;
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
  const under = windowAt(point.x, point.y);
  const el = whole ? null : elementAt(under, point.x, point.y);
  tellOutline(under, el);
  if (!under) {
    hideHover();
    return;
  }
  if (el) {
    const alreadyPicked =
      state.target &&
      state.target.kind === "element" &&
      state.target.windowId === under.id &&
      state.target.elementId === el.id;
    if (alreadyPicked) {
      hideHover();
      return;
    }
    hover.hidden = false;
    hover.dataset.kind = "element";
    place(hover, el.rect);
    if (hoverLabel) {
      hoverLabel.textContent = el.tag;
      hoverLabel.hidden = false;
      placeHoverTag(el.rect, "element");
    }
    return;
  }
  if (state.target && state.target.kind === "window" && state.target.windowId === under.id) {
    hideHover();
    return;
  }
  hover.hidden = false;
  hover.dataset.kind = "window";
  place(hover, under.rect);
  if (hoverLabel) {
    hoverLabel.textContent = `${under.app} · ${state.words.window}`;
    hoverLabel.hidden = false;
    placeHoverTag(under.rect, "window");
  }
}

/** The pick ended: nothing of it is drawn, and once that is on the screen the host puts the window away. */
function clear() {
  state = null;
  press = null;
  lastPoint = null;
  told = "";
  whole = false;
  for (const element of [target, targetTag, hover, hoverLabel, drag, dragLabel, face]) element.hidden = true;
  for (const dim of dims) Object.assign(dim.style, { width: "0px", height: "0px" });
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
    // A modifier held at an earlier press says nothing of this one until the pointer moves or clicks.
    whole = false;
    hideHover();
  }
  state = next;
  faceWords.textContent = next.words.face;
  faceWhole.textContent = next.words.whole;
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
  whole = wholeWindow(event);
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
    whole = wholeWindow(event);
    const under = windowAt(point.x, point.y);
    const el = whole ? null : elementAt(under, point.x, point.y);
    window.hidePick.pointer("click", point.x, point.y, under ? under.id : null, el ? el.id : null);
  }
  press = null;
  drawFace();
});
