// The document of the desktop host's small windows (`?ask=1`, `?mini=1`): the
// system window is see-through around what the page draws, so nothing under
// it may paint the page's own ground, the app root included.

export function seeThrough(): void {
  for (const element of [document.documentElement, document.body, document.getElementById("root")]) if (element) element.style.background = "transparent";
  // The page is as large as what it draws, and the host sizes the system window after it: no scroll bar of the document's stands meanwhile.
  document.documentElement.style.overflow = "hidden";
}
