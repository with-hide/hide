import { describe, expect, it } from "vitest";
import { Terminal } from "@xterm/xterm";
import { UnicodeGraphemesAddon } from "@xterm/addon-unicode-graphemes";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { followView, parseView, terminalView } from "./terminalView";

const written = (term: Terminal, data: string) => new Promise<void>((done) => term.write(data, done));

/** A terminal set up as `terminals.ts` sets one up for a pane. */
function paneTerminal(): Terminal {
  const term = new Terminal({ rows: 4, cols: 40, scrollback: 0, allowProposedApi: true });
  term.loadAddon(new Unicode11Addon());
  term.loadAddon(new UnicodeGraphemesAddon());
  followView(term);
  return term;
}

/** The columns `text` takes, written at the start of a row after `view`. */
async function columns(term: Terminal, view: string, text: string): Promise<number> {
  await written(term, `${view}\x1b[1;1H\x1b[2K${text}`);
  return term.buffer.active.cursorX;
}

describe("the holder's view", () => {
  it("reads the flags, measured by grapheme cluster unless bit 2 says code point by code point", () => {
    expect(parseView("4;9;3")).toEqual({ top: 4, bottom: 9, mouse: true, alternate: true, clustered: true });
    expect(parseView("0;0;4")).toEqual({ top: 0, bottom: 0, mouse: false, alternate: false, clustered: false });
    expect(parseView("0;0;8")).toBeNull();
  });

  it("measures an emoji cluster as the holder does, by cluster or by code point as its view says", async () => {
    const term = paneTerminal();
    const trash = "\u{1F5D1}️";
    const family = "\u{1F468}‍\u{1F469}‍\u{1F467}";
    // Before any view, and with the holder's default: two columns each.
    expect(await columns(term, "", trash)).toBe(2);
    expect(await columns(term, "\x1b]7721;0;0;0\x1b\\", family)).toBe(2);
    // The program turned clustering off: its code points' own columns.
    expect(await columns(term, "\x1b]7721;0;0;4\x1b\\", trash)).toBe(1);
    expect(await columns(term, "", family)).toBe(6);
    expect(terminalView(term)?.clustered).toBe(false);
    // And on again.
    expect(await columns(term, "\x1b]7721;0;0;0\x1b\\", trash)).toBe(2);
    term.dispose();
  });
});
