import { describe, expect, it } from "vitest";
import { askBundleText, readAskUpdate, type AskBundle } from "../../../../web/src/hostAsk";
import type { AdNode, AdSnapshot, AdWindow } from "./agentDesktop";
import { buildBundle, type BundleInput } from "./bundle";
import { extractPickElements } from "./pick";

// A chat window at (100, 50), 800 by 600 points, on one display, with
// another window in front of its lower right corner. The expected bundles
// below are worked out by hand from these rectangles.
const WINDOW: AdWindow & { bounds: { x: number; y: number; width: number; height: number } } = {
  id: "w-35883",
  title: "Chat",
  app_name: "Chat",
  pid: 4242,
  is_focused: true,
  bounds: { x: 100, y: 50, width: 800, height: 600 },
};
const box = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });
const TREE: AdNode = {
  role: "window",
  name: "Chat",
  bounds: box(100, 50, 800, 600),
  children: [
    {
      role: "toolbar",
      bounds: box(100, 55, 800, 30),
      children: [
        { role: "button", ref_id: "@s1:e1", name: "Back", available_actions: ["Click"], bounds: box(110, 60, 30, 20) },
        { role: "textfield", ref_id: "@s1:e2", name: "Address", value: "example.com/chat", bounds: box(150, 60, 300, 20) },
      ],
    },
    {
      role: "webarea",
      name: "Chat",
      bounds: box(100, 90, 800, 560),
      children: [
        {
          role: "list",
          bounds: box(100, 90, 800, 400),
          children: [
            { role: "listitem", bounds: box(100, 100, 800, 40), children: [{ role: "statictext", value: "Hello there", bounds: box(110, 105, 100, 20) }] },
            // Below the window's bottom edge (650): loaded, never shown.
            { role: "listitem", bounds: box(100, 700, 800, 40), children: [{ role: "statictext", value: "Older", bounds: box(110, 705, 80, 20) }] },
          ],
        },
        // Wholly under the window in front.
        { role: "statictext", value: "Behind", bounds: box(650, 450, 100, 20) },
        { role: "textarea", ref_id: "@s1:e3", name: "Message", value: "draft", states: ["focused"], available_actions: ["SetValue"], bounds: box(110, 600, 600, 30) },
        { role: "image" },
      ],
    },
  ],
};
const SNAPSHOT: AdSnapshot = { app: "Chat", snapshot_id: "s1", complete: true, tree: TREE };
const INPUT: BundleInput = {
  kind: "window",
  unit: "point",
  capturedAt: 1_797_250_000_000,
  readAt: 1_797_250_000_180,
  window: WINDOW,
  frame: "visible",
  snapshot: SNAPSHOT,
  displays: [box(0, 0, 1728, 1117)],
  inFront: [box(600, 400, 400, 300)],
  image: null,
  imageState: "failed",
  textState: "read",
};

describe("the ask bundle", () => {
  it("is a window's text in reading order with bounds, its controls, its focus and what showed", () => {
    const expected: AskBundle = {
      v: 2,
      kind: "window",
      unit: "point",
      capturedAt: 1_797_250_000_000,
      readAt: 1_797_250_000_180,
      app: { name: "Chat", pid: 4242 },
      window: { id: "w-35883", title: "Chat", bounds: [100, 50, 800, 600], frame: "visible", url: "example.com/chat" },
      focus: { ref: "@s1:e3", role: "field", name: "Message", value: "draft" },
      pieces: [
        { role: "toolbar", text: "", depth: 0, bounds: { screen: [100, 55, 800, 30], window: [0, 5, 800, 30] }, visible: true },
        { role: "button", text: "Back", depth: 1, ref: "@s1:e1", bounds: { screen: [110, 60, 30, 20], window: [10, 10, 30, 20] }, visible: true },
        { role: "field", text: "Address", depth: 1, ref: "@s1:e2", value: "example.com/chat", bounds: { screen: [150, 60, 300, 20], window: [50, 10, 300, 20] }, visible: true },
        { role: "webarea", text: "Chat", depth: 0, bounds: { screen: [100, 90, 800, 560], window: [0, 40, 800, 560] }, visible: true },
        { role: "list", text: "", depth: 1, bounds: { screen: [100, 90, 800, 400], window: [0, 40, 800, 400] }, visible: true },
        { role: "item", text: "", depth: 2, bounds: { screen: [100, 100, 800, 40], window: [0, 50, 800, 40] }, visible: true },
        { role: "text", text: "Hello there", depth: 3, bounds: { screen: [110, 105, 100, 20], window: [10, 55, 100, 20] }, visible: true },
        { role: "item", text: "", depth: 2, bounds: { screen: [100, 700, 800, 40], window: [0, 650, 800, 40] }, visible: false },
        { role: "text", text: "Older", depth: 3, bounds: { screen: [110, 705, 80, 20], window: [10, 655, 80, 20] }, visible: false },
        { role: "text", text: "Behind", depth: 1, bounds: { screen: [650, 450, 100, 20], window: [550, 400, 100, 20] }, visible: false },
        { role: "field", text: "Message", depth: 1, ref: "@s1:e3", value: "draft", states: ["focused"], bounds: { screen: [110, 600, 600, 30], window: [10, 550, 600, 30] }, visible: true },
      ],
      elements: [
        { ref: "@s1:e1", role: "button", name: "Back", actions: ["click"], bounds: { screen: [110, 60, 30, 20], window: [10, 10, 30, 20] }, visible: true },
        { ref: "@s1:e2", role: "field", name: "Address", value: "example.com/chat", actions: [], bounds: { screen: [150, 60, 300, 20], window: [50, 10, 300, 20] }, visible: true },
        { ref: "@s1:e3", role: "field", name: "Message", value: "draft", states: ["focused"], actions: ["set-value"], bounds: { screen: [110, 600, 600, 30], window: [10, 550, 600, 30] }, visible: true },
      ],
      image: null,
      completeness: { source: "accessibility", complete: true, lists: [], dropped: { empty: 1 }, text: "read", image: "failed" },
    };
    expect(buildBundle(INPUT)).toEqual(expected);
  });

  it("keeps a region's pieces with how much of each it covers, and counts what lay outside", () => {
    const bundle = buildBundle({ ...INPUT, kind: "region", region: box(105, 100, 200, 30) });
    expect(bundle.region).toEqual({ screen: [105, 100, 200, 30], window: [5, 50, 200, 30] });
    expect(bundle.pieces.map(({ role, text, depth, coverage, covered, confidence }) => ({ role, text, depth, coverage, covered, confidence }))).toEqual([
      { role: "webarea", text: "Chat", depth: 0, coverage: "partial", covered: 0.01, confidence: 0.5 },
      { role: "list", text: "", depth: 1, coverage: "partial", covered: 0.02, confidence: 0.5 },
      { role: "item", text: "", depth: 2, coverage: "partial", covered: 0.19, confidence: 0.5 },
      { role: "text", text: "Hello there", depth: 3, coverage: "full", covered: 1, confidence: 1 },
    ]);
    expect(bundle.elements).toEqual([]);
    expect(bundle.focus).toBeNull();
    // Back, Address, Older, Behind and Message lie outside; the image has no bounds, so nothing shows it lies inside.
    expect(bundle.completeness.dropped).toEqual({ outside: 5, unplaced: 1 });
  });

  it("leaves out of a region what has no place on the screen, and counts it", () => {
    const tree: AdNode = { role: "window", bounds: box(100, 50, 800, 600), children: [{ role: "statictext", value: "placed", bounds: box(110, 105, 100, 20) }, { role: "statictext", value: "nowhere" }, { role: "textfield", ref_id: "@s1:e9", name: "Search", states: ["focused"] }] };
    const bundle = buildBundle({ ...INPUT, kind: "region", region: box(105, 100, 200, 30), snapshot: { ...SNAPSHOT, tree } });
    expect(bundle.pieces.map((piece) => piece.text)).toEqual(["placed"]);
    expect(bundle.elements).toEqual([]);
    expect(bundle.focus).toBeNull();
    expect(bundle.completeness.dropped).toEqual({ unplaced: 2 });
  });

  it("drops what did not show, then the end, past the element cap, and keeps a window's newest lines when none showed", () => {
    // 85 buttons, the 3rd and 4th off screen: those two go first, then the last three.
    const buttons = Array.from({ length: 85 }, (_, index): AdNode => ({ role: "button", ref_id: `@s1:e${index}`, name: `b${index}`, bounds: index === 2 || index === 3 ? box(110, 900, 20, 20) : box(110, 60, 20, 20) }));
    const many = buildBundle({ ...INPUT, inFront: [], snapshot: { ...SNAPSHOT, tree: { role: "window", bounds: box(100, 50, 800, 600), children: buttons } } });
    expect(many.elements.map((element) => element.name)).toEqual([0, 1, ...Array.from({ length: 78 }, (_, index) => index + 4)].map((n) => `b${n}`));
    expect(many.completeness.dropped).toMatchObject({ offscreen_elements: 2, elements: 3 });
    // Twenty lines of a thousand characters, all below the window: the newest sixteen stay.
    const below = Array.from({ length: 20 }, (_, index): AdNode => ({ role: "statictext", value: `${String(index).padStart(3, "0")}${"x".repeat(997)}`, bounds: box(110, 700 + index * 25, 600, 20) }));
    const hidden = buildBundle({ ...INPUT, inFront: [], snapshot: { ...SNAPSHOT, tree: { role: "window", bounds: box(100, 50, 800, 600), children: below } } });
    expect(hidden.pieces.map((piece) => piece.text.slice(0, 3))).toEqual(Array.from({ length: 16 }, (_, index) => String(index + 4).padStart(3, "0")));
    expect(hidden.completeness.dropped).toEqual({ offscreen: 4 });
  });

  it("gives every row and part a person presses a ref, called by its words, and one part once", () => {
    const text = (value: string, y: number): AdNode => ({ role: "statictext", value, bounds: box(120, y + 5, 100, 18) });
    // A sidebar as Slack's reads on macOS: a tree whose entry has a part with no name inside it, where a click lands.
    const entry = (name: string, ref: number, y: number): AdNode => ({
      role: "treeitem",
      ref_id: `@s1:t${ref}`,
      name,
      available_actions: ["Click", "Expand", "Collapse"],
      states: ref === 1 ? ["selected"] : [],
      bounds: box(110, y, 300, 28),
      children: [{ role: "group", ref_id: `@s1:g${ref}`, available_actions: ["Click"], bounds: box(118, y, 284, 28), children: [text(name, y)] }],
    });
    // A page's rows drawn as plain groups with no name, that take a click.
    const row = (words: string, ref: number, y: number): AdNode => ({ role: "group", ref_id: `@s1:r${ref}`, available_actions: ["Click"], bounds: box(110, y, 300, 28), children: [text(words, y)] });
    const tree: AdNode = {
      role: "window",
      bounds: box(100, 50, 800, 600),
      children: [
        // A pane that takes a click (Chromium's click ancestor) and holds a list: pressed through what it holds.
        {
          role: "group",
          ref_id: "@s1:pane",
          available_actions: ["Click"],
          bounds: box(100, 60, 320, 200),
          children: [{ role: "outline", ref_id: "@s1:tree", available_actions: ["Select"], bounds: box(100, 60, 320, 200), children: [entry("alpha", 1, 70), entry("beta", 2, 100)] }],
        },
        row("first row", 1, 300),
        row("second row", 2, 330),
        // A wrapper with no name whose only part is a link: the link once.
        { role: "group", ref_id: "@s1:wrap", available_actions: ["Click"], bounds: box(110, 400, 300, 28), children: [{ role: "group", children: [{ role: "link", ref_id: "@s1:link", name: "docs", available_actions: ["Click"], bounds: box(110, 400, 300, 28) }] }] },
        // A button keeps its own press; a picture inside it that says it takes a click is no element of its own.
        { role: "button", ref_id: "@s1:b", name: "Bold", available_actions: ["Click"], bounds: box(110, 440, 30, 20), children: [{ role: "image", ref_id: "@s1:img", available_actions: ["Click"], bounds: box(110, 440, 30, 20) }] },
      ],
    };
    const bundle = buildBundle({ ...INPUT, inFront: [], snapshot: { ...SNAPSHOT, tree } });
    expect(bundle.elements.map(({ ref, role, name, actions, states }) => ({ ref, role, name, actions, ...(states ? { states } : {}) }))).toEqual([
      { ref: "@s1:g1", role: "item", name: "alpha", actions: ["click", "expand", "collapse"], states: ["selected"] },
      { ref: "@s1:g2", role: "item", name: "beta", actions: ["click", "expand", "collapse"] },
      { ref: "@s1:r1", role: "group", name: "first row", actions: ["click"] },
      { ref: "@s1:r2", role: "group", name: "second row", actions: ["click"] },
      { ref: "@s1:link", role: "link", name: "docs", actions: ["click"] },
      { ref: "@s1:b", role: "button", name: "Bold", actions: ["click"] },
    ]);
    // Each row's words are said once, in its own line: the line under one with no name, which says them already, is left out.
    expect(bundle.pieces.map(({ role, text, ref }) => [role, text, ref ?? null])).toEqual([
      ["list", "", null],
      ["item", "alpha", "@s1:g1"],
      ["item", "beta", "@s1:g2"],
      ["group", "first row", "@s1:r1"],
      ["group", "second row", "@s1:r2"],
      ["link", "docs", "@s1:link"],
      ["button", "Bold", "@s1:b"],
    ]);
  });

  it("keeps a window's own controls past the element cap and cuts what stands in its lists first, as in Slack's DM to oneself on Windows", () => {
    // The window as Windows read it when the send button had no ref: each part's role, nesting, whether it takes a
    // press (*), shows off screen (~), has the keyboard (F), is disabled (D) or picked (S); names but the window's own
    // controls are left out (x). 97 elements showed, past the cap of 80, and the composer stands last.
    const outline = `
group x
  button* x
  button* x
  button*~ x
  button* x
  group Chrome Legacy Window
    document x
      toolbar History Navigation
        button* x
        button* Back in history
        button*D Forward in history
        button* Show history
        button* x
        button* Clear search
        button* x
        button* x
      group x
        group* x
          button* x
          group* x
            radiobutton*S x
              statictext x
              statictext x
            menuitem* x
        tablist x
          tab* x
          tab* x
          tab*S x
          tab* x
          tab* x
          tab* x
        group x
          group x
            toolbar Actions
              button* Direct messages
              checkbox* x
              button* New message
            group x
              combobox* Search query
            list Recent conversations
              listitem* x
                image x
              listitem* x
                image x
          slider*~ Sidebar width
          dialog x
            toolbar Primary view actions
              button* Star conversation
              button* x
                image x
              checkbox* Mute conversation
              button* Search in channel
              button* More conversation actions
              button* Close
            tablist x
              tab*S Messages
              tab* x
              button* Add and Edit Channel Tabs
            statictext~ x
            statictext~ x
            statictext~ x
            list~ x
              listitem*~ x
                button*~ x
                image~ x
                button*~ x
              listitem* Jump to date
                button* Jump to date
              listitem*~
              listitem*~ x
                button*~ x
                link*~ x
                statictext~ x
              listitem* x
                link* x
                group Reactions
                checkbox*S x
                button* x
              listitem* Jump to date
                button* Jump to date
              listitem*
              listitem* x
                button* x
                link* x
                statictext x
              listitem* x
                button* x
                link* x
                statictext x
              listitem* x
                button* x
                link* x
                statictext x
              listitem* x
                button* x
                link* x
                statictext x
              listitem* x
                button* x
                link* x
                statictext x
              listitem* Jump to date
                button* Jump to date
              listitem*
              listitem* x
                button* x
                link* x
                statictext x
              listitem*
            group*
            group composer
              toolbar* Formatting
                checkbox* Bold
                checkbox* Italic
                checkbox* Underline
                checkbox* Strikethrough
                button* Paragraph
                checkbox* Link
                checkbox* Ordered list
                checkbox* Bulleted list
                checkbox* Blockquote
                checkbox* Code
                checkbox* Code block
                checkbox* Divider
              textfield*F x
                statictext x
              toolbar Composer actions
                button* Attach
                checkbox*S Show formatting
                button* Emoji
                button* Mention someone
                button* Record video clip
                button* Record audio clip
                button*D Run shortcut
                button* Manage drafts
                button* Send now
                button* Schedule for later
            button* Shift + Enter to add a new line
        toolbar Control strip
          button* Create new
          button* Turn on focus mode
          button* x
            image x
      group~ x
      group`;
    const lines = outline.split("\n").filter((line) => line.trim() !== "");
    let at = 0;
    const parse = (depth: number): AdNode[] => {
      const nodes: AdNode[] = [];
      while (at < lines.length) {
        const line = lines[at]!;
        const indent = line.length - line.trimStart().length;
        if (indent < depth * 2) break;
        const [, role, flags, name] = /^\s*([a-z]+)([*~FDS]*)(?: (.*))?$/.exec(line)!;
        const index = at++;
        const children = parse(depth + 1);
        const off = flags!.includes("~");
        const height = (at - index) * 10;
        const states = [...(flags!.includes("F") ? ["focused"] : []), ...(flags!.includes("D") ? ["disabled"] : []), ...(flags!.includes("S") ? ["selected"] : [])];
        nodes.push({
          role: role!,
          name: name === "x" ? `part ${index}` : (name ?? ""),
          bounds: box(depth, off ? 2_000 + index * 10 : index * 10, 1_000 - depth * 2, height),
          ...(flags!.includes("*") ? { ref_id: `@s1:e${index}`, available_actions: ["Click"] } : {}),
          ...(role === "textfield" ? { value: "x" } : {}),
          ...(states.length > 0 ? { states } : {}),
          ...(children.length > 0 ? { children } : {}),
        });
      }
      return nodes;
    };
    const frame = box(0, 0, 1_000, 1_600);
    const tree: AdNode = { role: "window", bounds: frame, children: parse(0) };
    const bundle = buildBundle({ ...INPUT, window: { ...WINDOW, title: "T", bounds: frame }, displays: [frame], inFront: [], snapshot: { app: "Slack", snapshot_id: "s1", complete: true, tree } });
    expect(bundle.elements).toHaveLength(80);
    const refOf = (text: string): string | undefined => bundle.pieces.find((piece) => piece.text === text)?.ref;
    for (const name of ["Send now", "Attach", "Emoji", "Schedule for later", "Create new", "Back in history", "Search query"]) expect(refOf(name), name).toBeDefined();
    expect(bundle.focus?.ref).toBe(bundle.pieces.find((piece) => piece.role === "field")?.ref);
    // What lost its ref stands in a list, the conversation's last messages, which a scroll of that list brings back.
    const inList = new Set<string>();
    const walk = (node: AdNode, listed: boolean): void => {
      if (listed && node.ref_id) inList.add(node.ref_id);
      for (const child of node.children ?? []) walk(child, listed || node.role === "list");
    };
    walk(tree, false);
    const given = new Set(bundle.elements.map((element) => element.ref));
    const shown = (node: AdNode): AdNode[] => [...(node.ref_id && node.bounds!.y < 2_000 ? [node] : []), ...(node.children ?? []).flatMap(shown)];
    const cut = shown(tree).filter((node) => !given.has(node.ref_id!));
    expect(cut.every((node) => inList.has(node.ref_id!))).toBe(true);
    expect(bundle.completeness.dropped).toMatchObject({ elements: 17 });
    // From the list that holds the most, its oldest first: the sidebar's conversations and the newest messages keep theirs.
    const lists = (node: AdNode): AdNode[] => [...(node.role === "list" ? [node] : []), ...(node.children ?? []).flatMap(lists)];
    const [sidebar, messages] = lists(tree);
    expect(shown(sidebar!).every((node) => given.has(node.ref_id!))).toBe(true);
    const newest = shown(messages!).at(-1)!;
    expect(given.has(newest.ref_id!)).toBe(true);
    expect(cut.every((node) => shown(messages!).includes(node) && node.bounds!.y < newest.bounds!.y)).toBe(true);
  });

  it("calls a part with no name in a region only by the words that lie in the region", () => {
    const tree: AdNode = { role: "window", bounds: box(100, 50, 800, 600), children: [{ role: "group", ref_id: "@s1:row", available_actions: ["Click"], bounds: box(100, 50, 60, 28), children: [{ role: "statictext", value: "A", bounds: box(100, 50, 50, 28) }, { role: "statictext", value: "B", bounds: box(320, 50, 30, 28) }] }] };
    const bundle = buildBundle({ ...INPUT, kind: "region", inFront: [], region: box(100, 50, 60, 28), snapshot: { ...SNAPSHOT, tree } });
    expect(bundle.elements.map((element) => element.name)).toEqual(["A"]);
    expect(bundle.pieces.map((piece) => piece.text).join("")).not.toContain("B");
  });

  it("hands no more refs than the element cap and keeps a window of 3,000 rows within the text cap", () => {
    // The reviewer's input: a page's list of 3,000 rows with no name that take a click, each holding one letter, most below the window.
    const rows = Array.from({ length: 3_000 }, (_, n): AdNode => ({ role: "group", ref_id: `@s1:e${n}`, available_actions: ["Click"], bounds: box(0, n * 25, 300, 24), children: [{ role: "statictext", value: "x", bounds: box(0, n * 25, 30, 20) }] }));
    const page = box(0, 0, 800, 600);
    const tree: AdNode = { role: "window", bounds: page, children: [{ role: "webarea", bounds: page, children: [{ role: "list", bounds: page, children: rows }] }] };
    const bundle = buildBundle({ ...INPUT, window: { ...WINDOW, title: "T", bounds: page }, displays: [page], inFront: [], snapshot: { app: "A", snapshot_id: "s1", complete: true, tree } });
    expect(bundle.elements).toHaveLength(80);
    const refs = bundle.pieces.filter((piece) => piece.ref !== undefined).map((piece) => piece.ref);
    expect(refs.length).toBeLessThanOrEqual(80);
    expect(refs.every((ref) => bundle.elements.some((element) => element.ref === ref))).toBe(true);
    expect(bundle.pieces.reduce((sum, piece) => sum + piece.text.length + (piece.value?.length ?? 0), 0)).toBeLessThanOrEqual(16_000);
    expect(bundle.completeness.dropped).toMatchObject({ offscreen_elements: 2_920 });
    // What the conversation is handed fits its 120 KiB budget, well under the core's 128 KiB cap (`DESK_CONTEXT_BYTES`), 4,900 rows too and more, with the cut counted.
    expect(new TextEncoder().encode(askBundleText(bundle)).length).toBeLessThanOrEqual(120 * 1024);
    for (const length of [4_900, 20_000]) {
      const many: AdNode = { ...tree, children: [{ ...tree.children![0]!, children: [{ ...tree.children![0]!.children![0]!, children: Array.from({ length }, (_, n): AdNode => ({ ...rows[0]!, ref_id: `@s1:e${n}`, bounds: box(0, n * 25, 300, 24), children: [{ role: "statictext", value: "x", bounds: box(0, n * 25, 30, 20) }] })) }] }] };
      const big = buildBundle({ ...INPUT, window: { ...WINDOW, title: "T", bounds: page }, displays: [page], inFront: [], snapshot: { app: "A", snapshot_id: "s1", complete: true, tree: many } });
      expect(new TextEncoder().encode(askBundleText(big)).length, `${length} rows`).toBeLessThanOrEqual(120 * 1024);
      expect(askBundleText(big), `${length} rows`).toMatch(/left out: .*\d+ (offscreen|over_bytes)/);
      expect((big.completeness.dropped.offscreen ?? 0) + (big.completeness.dropped.over_bytes ?? 0), `${length} rows`).toBeGreaterThan(0);
    }
  });

  it("presses a row at the largest part filling it, and never at a small part inside it", () => {
    const part = (ref: string, b: ReturnType<typeof box>, children: AdNode[] = []): AdNode => ({ role: "group", ref_id: ref, available_actions: ["Click"], bounds: b, children });
    const tree: AdNode = {
      role: "window",
      bounds: box(100, 50, 800, 600),
      children: [
        {
          role: "list",
          bounds: box(110, 60, 300, 100),
          children: [
            // Two parts fill the row, one inside the other: the larger one is where the row is pressed, and the other is no element of its own.
            { role: "listitem", ref_id: "@s1:row1", name: "alpha", bounds: box(110, 60, 300, 30), children: [part("@s1:big", box(112, 60, 296, 30), [part("@s1:mid", box(115, 61, 280, 28), [{ role: "statictext", value: "alpha", bounds: box(120, 65, 60, 18) }])])] },
            // A small part inside a row (its own button drawn as a plain group) is not the row: the row keeps its ref, the part is listed by its words.
            { role: "listitem", ref_id: "@s1:row2", name: "beta", bounds: box(110, 100, 300, 30), children: [{ role: "statictext", value: "beta", bounds: box(120, 105, 60, 18) }, part("@s1:mute", box(370, 102, 30, 26), [{ role: "statictext", value: "mute", bounds: box(372, 105, 26, 18) }])] },
          ],
        },
      ],
    };
    // A part as wide as the row but beside it, not over it, is not the row.
    tree.children!.push({ role: "treeitem", ref_id: "@s1:row3", name: "gamma", bounds: box(110, 200, 300, 28), children: [part("@s1:body", box(110, 200, 280, 28), [{ role: "statictext", value: "gamma", bounds: box(120, 204, 60, 18) }]), part("@s1:aside", box(470, 200, 300, 28), [{ role: "statictext", value: "more", bounds: box(480, 204, 40, 18) }])] });
    // Nor is a part larger than the row around it, though it covers the row.
    tree.children!.push({ role: "treeitem", ref_id: "@s1:row4", name: "delta", bounds: box(110, 300, 300, 28), children: [part("@s1:wide", box(100, 290, 600, 60), [{ role: "statictext", value: "delta", bounds: box(120, 304, 60, 18) }])] });
    const bundle = buildBundle({ ...INPUT, inFront: [], snapshot: { ...SNAPSHOT, tree } });
    expect(bundle.elements.map(({ ref, name }) => [ref, name])).toEqual([
      ["@s1:big", "alpha"],
      ["@s1:row2", "beta"],
      ["@s1:mute", "mute"],
      ["@s1:body", "gamma"],
      ["@s1:aside", "more"],
      ["@s1:row4", "delta"],
      ["@s1:wide", "delta"],
    ]);
  });

  it("keeps every line that showed and the last words when a long list is cut to fit", () => {
    const page = box(0, 0, 800, 600);
    const items = Array.from({ length: 6_000 }, (_, n): AdNode => ({ role: "listitem", bounds: box(0, n * 25, 300, 24), children: [{ role: "statictext", value: "x", bounds: box(0, n * 25, 30, 20) }] }));
    const tree: AdNode = { role: "window", bounds: page, children: [{ role: "webarea", bounds: page, children: [{ role: "list", bounds: page, children: items }, { role: "statictext", value: "end", bounds: box(400, 550, 60, 20) }] }] };
    const bundle = buildBundle({ ...INPUT, window: { ...WINDOW, title: "T", bounds: page }, displays: [page], inFront: [], snapshot: { app: "A", snapshot_id: "s1", complete: true, tree } });
    const shown = bundle.pieces.filter((piece) => piece.visible && piece.text !== "");
    expect(shown.length).toBe(25);
    expect(shown.at(-1)!.text).toBe("end");
    expect(new TextEncoder().encode(askBundleText(bundle)).length).toBeLessThanOrEqual(120 * 1024);
  });

  it("cuts a text past its cap within the cap, and counts the cut", () => {
    const long = buildBundle({ ...INPUT, snapshot: { ...SNAPSHOT, tree: { role: "window", bounds: box(100, 50, 800, 600), children: [{ role: "statictext", value: "y".repeat(2_500), bounds: box(110, 60, 600, 20) }] } } });
    expect(long.pieces[0]!.text).toHaveLength(2_000);
    expect(long.pieces[0]!.text.endsWith("…")).toBe(true);
    expect(long.completeness.dropped).toEqual({ cut: 1 });
  });

  it("carries the picture it is given, with where it is and how it was taken", () => {
    const image = { mime: "image/jpeg" as const, data: "anBlZw==", width: 1568, height: 1176, area: [100, 50, 800, 600] as [number, number, number, number], scale: 1.96, source: "window" as const, takenAt: 1_797_250_000_000, complete: true };
    expect(buildBundle({ ...INPUT, image, imageState: "captured" }).image).toEqual(image);
  });

  it("drops what did not show, then the oldest lines, past the text cap, and counts both", () => {
    const line = (index: number, y: number): AdNode => ({ role: "statictext", value: `${String(index).padStart(3, "0")}${"x".repeat(997)}`, bounds: box(110, y, 600, 20) });
    // Twenty shown lines and five below the window, a thousand characters each.
    const children = [...Array.from({ length: 20 }, (_, index) => line(index, 60 + index * 25)), ...Array.from({ length: 5 }, (_, index) => line(20 + index, 700 + index * 25))];
    const bundle = buildBundle({ ...INPUT, inFront: [], snapshot: { ...SNAPSHOT, tree: { role: "window", bounds: box(100, 50, 800, 600), children } } });
    // 16,000 characters hold the newest sixteen of the twenty shown.
    expect(bundle.pieces.map((piece) => piece.text.slice(0, 3))).toEqual(Array.from({ length: 16 }, (_, index) => String(index + 4).padStart(3, "0")));
    expect(bundle.completeness.dropped).toEqual({ offscreen: 5, over_budget: 4 });
  });

  it("notes a list the app gave a total for, and a long web list as loaded only, at most ten", () => {
    const rows = (count: number): AdNode[] => Array.from({ length: count }, (_, index) => ({ role: "statictext", value: `row ${index}`, bounds: box(110, 100 + index, 100, 1) }));
    // A table that says it has 80 rows and shows 5, then twelve web lists of 10 to 21 rows and one of 3.
    const table: AdNode = { role: "table", children_count: 80, bounds: box(100, 100, 300, 200), children: rows(5) };
    const lists: AdNode[] = Array.from({ length: 12 }, (_, index) => ({ role: "list", bounds: box(100, 100, 300, 200), children: rows(10 + index) }));
    const web: AdNode = { role: "webarea", bounds: box(100, 90, 800, 560), children: [...lists, { role: "list", bounds: box(100, 100, 300, 200), children: rows(3) }] };
    const bundle = buildBundle({ ...INPUT, snapshot: { ...SNAPSHOT, tree: { role: "window", bounds: box(100, 50, 800, 600), children: [table, web] } } });
    expect(bundle.completeness.lists).toEqual([
      { role: "table", shown: 5, total: 80, range: "complete" },
      ...[21, 20, 19, 18, 17, 16, 15, 14, 13].map((shown) => ({ role: "list", shown, total: null, range: "loaded" })),
    ]);
    expect(bundle.completeness.dropped).toMatchObject({ rows_not_loaded: 75, lists: 3 });
  });

  it("is read back by the page's reader, and another version is refused", () => {
    const bundle = buildBundle(INPUT);
    const update = { session: "p1", pick: 0, icon: null, preview: null, maxHeight: 640, picking: true, folded: false, state: "ready", target: { kind: "window", app: "Chat", title: "Chat" }, bundle, failure: null };
    expect(readAskUpdate(JSON.parse(JSON.stringify(update)))).toEqual(update);
    expect(readAskUpdate({ ...update, bundle: { ...bundle, v: 1 } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, v: 3 } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: null })).toBeNull();
    // Each state carries exactly its own: reading nothing, failed a reason and no bundle.
    expect(readAskUpdate({ ...update, state: "reading" })).toBeNull();
    expect(readAskUpdate({ ...update, state: "failed", bundle: null, failure: "read" })).not.toBeNull();
    expect(readAskUpdate({ ...update, state: "failed", failure: "read" })).toBeNull();
    // A bundle the page could not read whole is refused at the bridge, not where its text is drawn.
    expect(readAskUpdate({ ...update, bundle: { ...bundle, completeness: { complete: true } } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, readAt: undefined } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, image: { mime: "image/jpeg", data: "x" } } })).toBeNull();
    // Optional fields are checked by kind and type, so the page never meets one it cannot read.
    expect(readAskUpdate({ ...update, bundle: { ...bundle, region: {} } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, picked: { role: "button", name: "x", text: "x", bounds: { screen: [0, 0, 1, 1], window: [0, 0, 1, 1] }, fullyVisible: true } } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, pieces: [{ ...bundle.pieces[0], states: "active" }] } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, pieces: [{ ...bundle.pieces[0], coverage: "full" }] } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, elements: [{ ...bundle.elements[0], value: 3 }] } })).toBeNull();
    // Neither text nor a picture is no bundle.
    expect(readAskUpdate({ ...update, bundle: { ...bundle, completeness: { ...bundle.completeness, text: "unavailable" } } })).toBeNull();
  });

  it("pins a picked element bundle (v2) with role, name, reading-order subtree text, screen/window bounds, visibility and page URL", () => {
    const elements = extractPickElements(TREE, WINDOW.bounds, INPUT.displays, INPUT.inFront);
    const back = elements.find((el) => el.name === "Back")!;
    const bundle = buildBundle({ ...INPUT, kind: "element", picked: back });
    expect(bundle.v).toBe(2);
    expect(bundle.kind).toBe("element");
    expect(bundle.window.url).toBe("example.com/chat");
    expect(bundle.picked).toEqual({
      ref: "@s1:e1",
      role: "button",
      name: "Back",
      text: "Back",
      bounds: { screen: [110, 60, 30, 20], window: [10, 10, 30, 20] },
      fullyVisible: true,
    });
    expect(bundle.elements).toEqual([
      { ref: "@s1:e1", role: "button", name: "Back", actions: ["click"], bounds: { screen: [110, 60, 30, 20], window: [10, 10, 30, 20] }, visible: true },
    ]);
    expect(askBundleText(bundle)).toContain('element: button @s1:e1 "Back" screen(point): 110, 60, 30, 20 window(point): 10, 10, 30, 20');
    const update = {
      session: "p1",
      pick: 0,
      icon: null,
      preview: null,
      maxHeight: 640,
      picking: true,
      folded: false,
      state: "ready",
      target: { kind: "element", app: "Chat", title: "Chat", element: { role: "button", name: "Back", snippet: "Back" } },
      bundle,
      failure: null,
    };
    expect(readAskUpdate(JSON.parse(JSON.stringify(update)))).toEqual(update);
    // Element update without target.element or without bundle.picked is refused.
    expect(readAskUpdate({ ...update, target: { kind: "element", app: "Chat", title: "Chat" } })).toBeNull();
    expect(readAskUpdate({ ...update, bundle: { ...bundle, picked: undefined } })).toBeNull();
    // Review O3: an element chip over a whole window's bundle, and a window chip over an element's, are refused.
    expect(readAskUpdate({ ...update, bundle: { ...bundle, kind: "window", picked: undefined } })).toBeNull();
    expect(readAskUpdate({ ...update, target: { kind: "window", app: "Chat", title: "Chat" } })).toBeNull();
  });
});
