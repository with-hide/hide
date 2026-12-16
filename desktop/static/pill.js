// The pill a hidden small window leaves (Ask with a hotkey). The host sends what it says: the theme, the OS, its words
// and whether its conversation works now (the dot), or null to draw nothing. The page tells the host where the pill
// stands in its window, so the rest of the window lets the mouse through (`CardPointer`), and when a press on it began
// and ended; the host reads the pointer itself, moves the window while the press is held, and takes a press that did
// not move as a click, which brings the small window back. It never takes the keyboard.
"use strict";

const pill = document.getElementById("pill");
const words = document.getElementById("words");
let held = false;

function tellBox() {
  const box = pill.hidden ? { x: 0, y: 0, width: 0, height: 0 } : pill.getBoundingClientRect();
  window.hidePill.card({ x: box.x, y: box.y, width: box.width, height: box.height, held });
}

window.hidePill.onState((state) => {
  pill.hidden = state === null;
  if (state !== null) {
    document.documentElement.classList.toggle("dark", Boolean(state.dark));
    document.documentElement.dataset.platform = state.platform || "";
    pill.dataset.working = state.working ? "true" : "false";
    words.textContent = state.words;
  }
  tellBox();
});

pill.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  held = true;
  pill.setPointerCapture(event.pointerId);
  tellBox();
  window.hidePill.press("start");
});

function release() {
  if (!held) return;
  held = false;
  tellBox();
  window.hidePill.press("end");
}

pill.addEventListener("pointerup", release);
pill.addEventListener("lostpointercapture", release);
