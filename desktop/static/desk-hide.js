// The desk Hide (Ask with a hotkey). The host sends what it shows: the theme, the OS, its pose (`rest`, `picking`,
// `working`, `asking`, `using`, `done` or `dozing`), one line over it with its action's name or none, the screen edge
// it is docked at, and while the operator picks where its eyes look; null draws nothing. The page tells the host where its body and its line stand in its
// window, so the rest of the window lets the mouse through (`CardPointer`), when a press on the body began and ended
// (the host moves the window while it is held and takes a press that did not move as a click, which unfolds or folds
// the small window), a press on the line's action, and a right press for the tray's menu. It never takes the keyboard.
"use strict";

const hide = document.getElementById("hide");
const badge = document.getElementById("badge");
const bubble = document.getElementById("bubble");
const bubbleText = document.getElementById("bubble-text");
const bubbleAction = document.getElementById("bubble-action");
const eyes = ["i7", "i8"].map((id) => document.getElementById(id)).filter(Boolean);
/** How far the pupils move at most, in the mark's own units: within the lime around them (a pupil is 86 across in a 512 square). */
const LOOK_REACH = 34;
let held = false;
let pose = null;

/** What of the window is Hide's: the body, and the line over it while it shows. */
function tellBox() {
  const parts = [hide, bubble].filter((part) => !part.hidden).map((part) => part.getBoundingClientRect());
  if (parts.length === 0) return window.hideDesk.card({ x: 0, y: 0, width: 0, height: 0, held });
  const left = Math.min(...parts.map((box) => box.left));
  const top = Math.min(...parts.map((box) => box.top));
  const right = Math.max(...parts.map((box) => box.right));
  const bottom = Math.max(...parts.map((box) => box.bottom));
  window.hideDesk.card({ x: left, y: top, width: right - left, height: bottom - top, held });
}

function look(at) {
  for (const eye of eyes) eye.style.transform = at ? `translate(${(at.x * LOOK_REACH).toFixed(1)}px, ${(at.y * LOOK_REACH).toFixed(1)}px)` : "";
}

window.hideDesk.onState((state) => {
  if (state && state.look) return look(pose === "picking" ? state.look : null);
  hide.hidden = state === null;
  if (state === null) {
    bubble.hidden = true;
    pose = null;
    return tellBox();
  }
  document.documentElement.classList.toggle("dark", Boolean(state.dark));
  document.documentElement.dataset.platform = state.platform || "";
  // A finished answer hops when it comes, not each time it is drawn again.
  hide.dataset.fresh = state.pose === "done" && pose !== "done" ? "true" : "false";
  pose = state.pose;
  hide.dataset.pose = pose;
  // Docked at the screen's left edge, the line stands to Hide's right, on the screen.
  document.body.dataset.dock = state.dock || "";
  hide.setAttribute("aria-label", state.label || "");
  if (pose !== "picking") look(null);
  badge.hidden = pose === "rest";
  badge.dataset.pose = pose;
  bubble.hidden = !state.bubble;
  if (state.bubble) {
    bubble.dataset.pose = pose;
    bubbleText.textContent = state.bubble.text;
    bubbleAction.hidden = !state.bubble.action;
    bubbleAction.textContent = state.bubble.action || "";
  }
  tellBox();
});

hide.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  held = true;
  hide.setPointerCapture(event.pointerId);
  tellBox();
  window.hideDesk.press("start");
});

function release() {
  if (!held) return;
  held = false;
  tellBox();
  window.hideDesk.press("end");
}

hide.addEventListener("pointerup", release);
hide.addEventListener("lostpointercapture", release);
bubbleAction.addEventListener("click", () => window.hideDesk.bubble());
// A right press shows the tray's menu of Hide & Peek, the host's own.
hide.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  window.hideDesk.menu();
});
window.addEventListener("resize", tellBox);
