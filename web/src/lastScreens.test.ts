// @vitest-environment jsdom
import { UnicodeGraphemesAddon } from "@xterm/addon-unicode-graphemes";
import { Terminal, type IBufferCell } from "@xterm/xterm";
import { afterAll, afterEach, beforeEach, expect, it, vi } from "vitest";
import { keepLastScreen, LAST_SCREEN_BYTES, LAST_SCREENS, lastScreen, retainLastScreens, screenText } from "./lastScreens";
import { useShellStore } from "./store";

// What a window keeps of a terminal it let go: the screen's cells as text that draws the same cells again, bounded by
// count and by bytes, and only for the core run it was drawn under.

// jsdom has no canvas: answer xterm's capability probe at the browser boundary and keep real terminals.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

const terminal = (cols = 40, rows = 6) => {
  const term = new Terminal({ cols, rows, scrollback: 0, allowProposedApi: true });
  term.loadAddon(new UnicodeGraphemesAddon());
  return term;
};
const written = (term: Terminal, data: string) => new Promise<void>((done) => term.write(data, done));

type Drawn = IBufferCell & { fg: number; bg: number; hasExtendedAttrs(): number; extended: { underlineStyle: number; underlineColor: number } };
/** Every cell as it is drawn: its characters, width, colors and flags, and its underline; an empty cell that is colored is drawn as a space. */
const drawn = (term: Terminal) => Array.from({ length: term.rows }, (_, y) => Array.from({ length: term.cols }, (_, x) => {
  const cell = term.buffer.active.getLine(y)!.getCell(x)! as Drawn;
  const line = cell.isUnderline() ? (cell.hasExtendedAttrs() ? [cell.extended.underlineStyle, cell.extended.underlineColor] : [1, 0]) : null;
  // The two bits that only say how the underline is stored are left to `line`.
  return [cell.getWidth() === 0 ? "" : cell.getChars() || (cell.bg ? " " : ""), cell.getWidth(), cell.fg & ~0x10000000, cell.bg & ~0x10000000, line];
}));

const on = (core: string | undefined) => useShellStore.setState({ connection: "live", coreLink: null, daemon: { core_instance: core } as never });
const before = useShellStore.getState();
beforeEach(() => on("a"));
afterEach(() => {
  retainLastScreens(new Set());
  useShellStore.setState(before, true);
});

it("draws the same cells again: colors, styles, underlines, wide and joined characters, each in its column", async () => {
  const term = terminal();
  await written(term, [
    "\x1b[1;1H\x1b[31mred\x1b[0m \x1b[1;93mbright\x1b[0m \x1b[38;5;208m208\x1b[0m \x1b[38;2;1;2;3;48;2;250;251;252mrgb\x1b[0m  end",
    "\x1b[2;1H\x1b[2;3;7mdim\x1b[0m \x1b[9;53mover\x1b[0m \x1b[4mline\x1b[0m \x1b[4:3;58;2;9;8;7mcurl\x1b[0m \x1b[4:2;58;5;33mtwo\x1b[0m",
    "\x1b[3;1H한글과 abc 日本語│─│",
    "\x1b[4;1H👩‍💻 ❤️ e\u0301x 🇰🇷!",
    "\x1b[5;3H\x1b[44m   \x1b[0m after a band   ",
    "\x1b[6;1H\x1b]8;;https://example.com\x1b\\a link\x1b]8;;\x1b\\ \x1b[6;40HZ",
  ].join(""));
  const again = terminal();
  await written(again, screenText(term)!);
  expect(drawn(again)).toEqual(drawn(term));
  // The link keeps its look only: nothing of its address is kept.
  expect(screenText(term)).not.toContain("example.com");
});

it("keeps nothing of an empty screen, and an empty one does not replace what is kept", async () => {
  const term = terminal();
  await written(term, "hello");
  keepLastScreen("one", term);
  expect(screenText(terminal())).toBeNull();
  keepLastScreen("one", terminal());
  expect(lastScreen("one")).toMatchObject({ cols: 40, rows: 6, text: expect.stringContaining("hello") });
});

it("lets the screen left longest ago go past the count", async () => {
  const term = terminal();
  await written(term, "x");
  const all = Array.from({ length: LAST_SCREENS + 1 }, (_, at) => `t${at}`);
  for (const name of all.slice(0, -1)) keepLastScreen(name, term);
  // Left again, the first is the newest.
  keepLastScreen("t0", term);
  keepLastScreen(all.at(-1)!, term);
  expect(all.filter((name) => lastScreen(name) === null)).toEqual(["t1"]);
});

it("lets the screens left longest ago go past the bytes", async () => {
  // Every cell its own color, as many bytes as a screen can take.
  const term = terminal(400, 120);
  await written(term, Array.from({ length: 120 }, (_, y) => `\x1b[${y + 1};1H${Array.from({ length: 400 }, (_, x) => `\x1b[38;2;${x % 256};${y};1;48;2;${y};${x % 256};2mx`).join("")}`).join(""));
  const each = screenText(term)!.length * 2;
  const fit = Math.floor(LAST_SCREEN_BYTES / each);
  expect(fit).toBeLessThan(LAST_SCREENS);
  const all = Array.from({ length: fit + 1 }, (_, at) => `t${at}`);
  for (const name of all) keepLastScreen(name, term);
  expect(all.filter((name) => lastScreen(name) === null)).toEqual(["t0"]);
});

it("gives nothing kept under another core run, while the core's link is down, or on a core that does not say its run", async () => {
  const term = terminal();
  await written(term, "x");
  keepLastScreen("one", term);
  useShellStore.setState({ connection: "reconnecting" });
  expect(lastScreen("one")).toBeNull();
  on("a");
  expect(lastScreen("one"), "the same run's link came back").not.toBeNull();
  on("b");
  expect(lastScreen("one")).toBeNull();
  on("a");
  expect(lastScreen("one"), "nor when the first run's name comes back").toBeNull();
  on(undefined);
  keepLastScreen("one", term);
  expect(lastScreen("one")).toBeNull();
});
