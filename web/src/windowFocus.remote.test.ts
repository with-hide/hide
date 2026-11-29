// @vitest-environment jsdom
import { afterEach, expect, it } from "vitest";
import type { BrowserHostEvent } from "./host";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { installKeyboardOwner } from "./viewFocus";
import { installWindowFocus, type FocusScreen } from "./windowFocus";

afterEach(() => {
  delete (window as unknown as { hideRemote?: unknown }).hideRemote;
});

// ADR 0063, the view's keyboard: another machine's page in a desktop tile says
// whether that tile holds the keyboard, as its desktop tells it, never the
// window's. It starts with none, so a tile the operator never entered is not
// read as seen there, and follows each report after.
it("names no screen in a desktop tile until its desktop says the tile holds the keyboard, and none once it lets go", () => {
  let tell: (event: BrowserHostEvent) => void = () => undefined;
  const browser = { sync: () => undefined, endCycle: () => undefined, capture: () => Promise.resolve(null), command: () => undefined, onEvent: (listener: (event: BrowserHostEvent) => void) => {
    tell = listener;
    return () => { tell = () => undefined; };
  } };
  (window as unknown as { hideRemote: unknown }).hideRemote = { bridge: 1, browser };
  useShellStore.setState({ connection: "live" } as never);
  useUiStore.setState({ screen: { kind: "workspace" }, remoteScreen: null } as never);

  const removeOwner = installKeyboardOwner();
  const sent: FocusScreen[] = [];
  const removeFocus = installWindowFocus((screen) => sent.push(screen));
  tell({ kind: "window-focus", focused: true });
  tell({ kind: "window-focus", focused: false });
  removeFocus();
  removeOwner();

  expect(sent).toEqual([null, "workspace", null]);
});
