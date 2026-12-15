// The pick overlay's page, one per display (Ask with a hotkey, Doop redesign ①).
// The host sends what to draw: this display's bounds, theme and OS, the windows
// front to back with their pre-sorted hit-testable elements, and the picked
// target, all in screen DIPs. The page draws element/window hover and live
// drag cutouts locally at 60fps with zero OS calls, notifies the host once when
// hovering an unread background window (lazy I1 load), and tells the host only
// a click, with the ids of what it outlined there, or a finished drag in screen DIPs. The keyboard never comes here: the
// window cannot be focused, and Escape is the host's.
"use strict";

// A press that moves less than this many DIPs is a click; the main process takes the page's call (`ask/pick.ts`).
const DRAG_THRESHOLD = 4;
const TAG_GAP = 6;
const EDGE_PAD = 4;

let state = null;
let press = null;
let lastPoint = null;
const requestedWindows = new Set();

const target = document.getElementById("target");
const targetTag = document.getElementById("target-tag");
const hover = document.getElementById("hover");
const hoverLabel = document.getElementById("hover-label");
const drag = document.getElementById("drag");
const dragLabel = document.getElementById("drag-label");
const dims = ["top", "bottom", "left", "right"].map((side) => document.getElementById(`dim-${side}`));

function place(element, rect) {
  element.style.left = `${rect.x - state.display.x}px`;
  element.style.top = `${rect.y - state.display.y}px`;
  element.style.width = `${rect.width}px`;
  element.style.height = `${rect.height}px`;
}

function overlaps(rect) {
  const d = state.display;
  return rect.x < d.x + d.width && rect.x + rect.width > d.x && rect.y < d.y + d.height && rect.y + rect.height > d.y;
}

function holds(rect, x, y) {
  return x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height;
}

/** The four panels around the clear rectangle, in this display's own pixels; with nothing picked here, the top one covers it all. */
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

/** Places the primary PickTag above a window/element (or below a picked region), clamped inside this display. */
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
  const preferBelow = picked.kind === "region" || ry - height - TAG_GAP < EDGE_PAD;
  const y = preferBelow ? ry + picked.rect.height + TAG_GAP : ry - height - TAG_GAP;
  clampPos(targetTag, rx, y);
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
  if (shown) place(target, picked.rect);
  setDims(shown ? picked.rect : null);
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

function screenPoint(event) {
  return { x: event.clientX + state.display.x, y: event.clientY + state.display.y };
}

function region(from, to) {
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.abs(to.x - from.x), height: Math.abs(to.y - from.y) };
}

function hideHover() {
  hover.hidden = true;
  if (hoverLabel) hoverLabel.hidden = true;
  if (state && state.target && overlaps(state.target.rect)) placeTargetTag(state.target);
}

function updateHover(point) {
  if (!state || !point) return;
  const under = windowAt(point.x, point.y);
  if (!under) {
    hideHover();
    return;
  }
  // I1: lazily trigger a snapshot once when the pointer enters an unread window.
  if (under.id && under.loaded === false && !requestedWindows.has(under.id)) {
    requestedWindows.add(under.id);
    window.hidePick.pointer("hover", point.x, point.y, under.id);
  }
  const el = elementAt(under, point.x, point.y);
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
    // Keep the hovered element's tag as the single focus peak when hovering inside the picked window (Doop ①).
    if (targetTag && state.target && state.target.windowId === under.id) targetTag.hidden = true;
    return;
  }
  const pickedWindow =
    state.target &&
    state.target.kind === "window" &&
    (state.target.windowId ? state.target.windowId === under.id : JSON.stringify(under.rect) === JSON.stringify(state.target.rect));
  if (pickedWindow) {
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

window.hidePick.onState((next) => {
  // A new pick session starts with no hover and no drag of the last one; a redraw of the same pick (a
  // window's frame or element tree arriving, a new target) keeps a press in progress, so the drag still ends as a region.
  if (!state || state.session !== next.session) {
    press = null;
    lastPoint = null;
    requestedWindows.clear();
    hover.hidden = true;
    if (hoverLabel) hoverLabel.hidden = true;
    drag.hidden = true;
    if (dragLabel) dragLabel.hidden = true;
  }
  state = next;
  if (document.documentElement) {
    if (document.documentElement.classList) document.documentElement.classList.toggle("dark", Boolean(next.dark));
    if (document.documentElement.dataset) document.documentElement.dataset.platform = next.platform || "";
  }
  if (!(press && press.dragging)) {
    draw();
    if (lastPoint) updateHover(lastPoint);
  }
});

document.addEventListener("mousemove", (event) => {
  if (!state) return;
  const point = screenPoint(event);
  lastPoint = point;
  if (press && (Math.abs(point.x - press.x) >= DRAG_THRESHOLD || Math.abs(point.y - press.y) >= DRAG_THRESHOLD)) press.dragging = true;
  if (press && press.dragging) {
    hover.hidden = true;
    if (hoverLabel) hoverLabel.hidden = true;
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
  hideHover();
});

document.addEventListener("mousedown", (event) => {
  if (!state || event.button !== 0) return;
  press = { ...screenPoint(event), dragging: false };
});

document.addEventListener("mouseup", (event) => {
  if (!state || !press || event.button !== 0) return;
  const point = screenPoint(event);
  if (press.dragging) window.hidePick.pointer("region", press.x, press.y, point.x, point.y);
  else {
    // The click picks what this page outlines at the point, by the same test as the hover, so the two never differ.
    const under = windowAt(point.x, point.y);
    const el = elementAt(under, point.x, point.y);
    window.hidePick.pointer("click", point.x, point.y, under ? under.id : null, el ? el.id : null);
  }
  press = null;
  drag.hidden = true;
  if (dragLabel) dragLabel.hidden = true;
  draw();
});
