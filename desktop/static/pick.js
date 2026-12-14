// The pick overlay's page, one per display (Ask with a hotkey). The host
// sends what to draw: this display's bounds, the windows a click can pick
// front to back, the picked target, all in screen DIPs, and the words. The
// page draws the hover and the drag itself, and tells the host only a click
// or a finished drag, in screen DIPs. The keyboard never comes here: the
// window cannot be focused, and Escape is the host's.
"use strict";

// A press that moves less than this many DIPs is a click; the main process takes the page's call (`ask/pick.ts`).
const DRAG_THRESHOLD = 4;
let state = null;
let press = null;

const target = document.getElementById("target");
const hover = document.getElementById("hover");
const hoverLabel = document.getElementById("hover-label");
const drag = document.getElementById("drag");
const dragLabel = document.getElementById("drag-label");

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

const dims = ["top", "bottom", "left", "right"].map((side) => document.getElementById(`dim-${side}`));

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

function draw() {
  const picked = state.target;
  const shown = picked && overlaps(picked.rect);
  target.hidden = !shown;
  target.dataset.kind = picked ? picked.kind : "";
  if (shown) place(target, picked.rect);
  dimAround(shown ? picked.rect : null).forEach(([x, y, width, height], index) => {
    Object.assign(dims[index].style, { left: `${x}px`, top: `${y}px`, width: `${Math.max(0, width)}px`, height: `${Math.max(0, height)}px` });
  });
}

function windowAt(x, y) {
  return state.windows.find((window) => x >= window.rect.x && y >= window.rect.y && x < window.rect.x + window.rect.width && y < window.rect.y + window.rect.height) || null;
}

function screenPoint(event) {
  return { x: event.clientX + state.display.x, y: event.clientY + state.display.y };
}

function region(from, to) {
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.abs(to.x - from.x), height: Math.abs(to.y - from.y) };
}

window.hidePick.onState((next) => {
  // A new pick session starts with no hover and no drag of the last one; a redraw of the same pick (a
  // window's frame arriving, a new target) keeps a press in progress, so the drag still ends as a region.
  if (!state || state.session !== next.session) {
    press = null;
    hover.hidden = true;
    drag.hidden = true;
  }
  state = next;
  draw();
});

document.addEventListener("mousemove", (event) => {
  if (!state) return;
  const point = screenPoint(event);
  if (press && (Math.abs(point.x - press.x) >= DRAG_THRESHOLD || Math.abs(point.y - press.y) >= DRAG_THRESHOLD)) press.dragging = true;
  if (press && press.dragging) {
    hover.hidden = true;
    const rect = region(press, point);
    drag.hidden = false;
    place(drag, rect);
    dragLabel.textContent = `${state.words.region} · ${Math.round(rect.width)}×${Math.round(rect.height)}`;
    return;
  }
  const under = windowAt(point.x, point.y);
  const picked = state.target && state.target.kind === "window" && under && JSON.stringify(under.rect) === JSON.stringify(state.target.rect);
  hover.hidden = !under || picked;
  if (under && !picked) {
    place(hover, under.rect);
    hoverLabel.textContent = `${under.app} · ${state.words.window}`;
  }
});

document.addEventListener("mousedown", (event) => {
  if (!state || event.button !== 0) return;
  press = { ...screenPoint(event), dragging: false };
});

document.addEventListener("mouseup", (event) => {
  if (!state || !press || event.button !== 0) return;
  const point = screenPoint(event);
  if (press.dragging) window.hidePick.pointer("region", press.x, press.y, point.x, point.y);
  else window.hidePick.pointer("click", point.x, point.y);
  press = null;
  drag.hidden = true;
});
