import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DeviceTitle, SidebarHeader } from "./components/sidebar-header";
import { TooltipProvider } from "./components/ui/tooltip";

const MENU = {
  devices: [
    { id: "local", label: "This Mac", link: null, connected: true },
    { id: "mini", label: "mini", link: "ssh" as const, connected: true },
  ],
  frontId: "local",
  tools: [],
  toolFront: null,
  onSelectTool: () => undefined,
  onSelect: () => undefined,
  onAddDevice: () => undefined,
  onShowRail: () => undefined,
};

function title({ rail = true, name = { name: "This Mac", note: null as string | null } } = {}) {
  return renderToStaticMarkup(createElement(TooltipProvider, null, createElement(DeviceTitle, { rail, title: name, deviceMenu: MENU })));
}

function header(searchChord: string | null = "⌘K") {
  return renderToStaticMarkup(createElement(TooltipProvider, null, createElement(SidebarHeader, { searchChord, onSearch: () => undefined })));
}

/** The opening tag of the first element carrying `attribute`. */
function tag(html: string, attribute: string): string | null {
  return html.match(new RegExp(`<[a-z]+[^>]*\\s${attribute}(?=[\\s=>])[^>]*>`))?.[0] ?? null;
}

/** The text of every element carrying `attribute`, in document order. */
function texts(html: string, attribute: string): string[] {
  return [...html.matchAll(new RegExp(`<([a-z]+)[^>]*\\s${attribute}(?=[\\s=>])[^>]*>(.*?)</\\1>`, "g"))].map((match) => match[2]!.replace(/<[^>]+>/g, ""));
}

describe("the device title in the window's top row (PRD sidebar-titlebar-refresh B17, B21)", () => {
  it("names the device in front with its note", () => {
    const html = title({ name: { name: "mini", note: "Remote" } });
    expect(texts(html, "data-sidebar-title-name")).toEqual(["mini"]);
    expect(html).toContain("Remote");
  });

  it("turns the name into the device menu while the rail is hidden", () => {
    const html = title({ rail: false });
    expect(tag(html, "data-sidebar-device-menu")).toContain('aria-label="This Mac, switch device"');
    expect(texts(html, "data-sidebar-title-name")).toEqual(["This Mac"]);
    expect(title({ rail: true })).not.toContain("data-sidebar-device-menu");
  });
});

describe("the sidebar's Overview and Missions rows", () => {
  const rows = renderToStaticMarkup(createElement(TooltipProvider, null, createElement(SidebarHeader, { searchChord: "⌘K", onSearch: () => undefined, overview: { selected: false, chord: "⇧⌘O", onOpen: () => undefined }, missions: { selected: false, chord: null, onOpen: () => undefined } })));

  it("draw no number, since the one 내 차례 count stands on the device rail, a project's chip and the 태스크 list's band", () => {
    expect(texts(rows, "data-sidebar-overview")).toEqual(["Overview⇧⌘O"]);
    expect(texts(rows, "data-sidebar-missions")).toEqual(["Missions"]);
    expect(rows).not.toContain("data-overview-count");
    expect(rows).not.toContain("data-missions-count");
  });
});

describe("the rows of a device reached over SSH or WSL alone", () => {
  const why = ["Automations can't be used on a device connected over SSH", "Connect it as a server to use it on build-box"];
  const row = (off: string[] | null) =>
    renderToStaticMarkup(createElement(TooltipProvider, null, createElement(SidebarHeader, { searchChord: null, onSearch: () => undefined, automations: { selected: false, count: 3, off, onOpen: () => undefined } })));

  it("keeps its place, dimmed, named with its reason and with no count", () => {
    expect(texts(row(why), "data-sidebar-automations")).toEqual(["Automations"]);
    expect(tag(row(why), "data-sidebar-automations")).toContain('aria-disabled="true"');
    expect(tag(row(why), "data-sidebar-automations")).toContain(`aria-label="Automations, ${why.join(", ").replaceAll("'", "&#x27;")}"`);
    expect(tag(row(why), "data-sidebar-automations")).not.toMatch(/\sdisabled(?=[\s=>])/);
    expect(texts(row(null), "data-sidebar-automations")).toEqual(["Automations3"]);
    expect(tag(row(null), "data-sidebar-automations")).not.toContain("aria-disabled=");
  });
});

describe("the sidebar's top line: New agent and Search, half each (operator decision 2026-12-02)", () => {
  const line = (compact: boolean, start = true) =>
    renderToStaticMarkup(createElement(TooltipProvider, null, createElement(SidebarHeader, { searchChord: "⌘K", onSearch: () => undefined, compact, ...(start ? { start: { chord: "⌘N", onOpen: () => undefined } } : {}) })));

  it("puts New agent with its chord before Search, and no Add project row", () => {
    const html = line(false);
    expect(texts(html, "data-sidebar-start-agent")).toEqual(["New agent⌘N"]);
    expect(texts(html, "data-sidebar-search")).toEqual(["Search⌘K"]);
    expect(html.indexOf("data-sidebar-start-agent")).toBeLessThan(html.indexOf("data-sidebar-search"));
    expect(html).not.toContain("data-sidebar-new-workspace");
  });

  it("gives Search the whole line where no agent can be started", () => {
    const html = line(true, false);
    expect(html).not.toContain("data-sidebar-start-agent");
    expect(texts(html, "data-sidebar-search")).toEqual(["Search⌘K"]);
  });
});

describe("the sidebar's Search row (B12)", () => {
  it("is a visible row with the word Search and the chord as bound, and takes no text", () => {
    const html = header("⌃⇧K");
    expect(texts(html, "data-sidebar-search")).toEqual(["Search⌃⇧K"]);
    expect(tag(html, "data-sidebar-search-chord")).toContain('data-sidebar-search-chord="⌃⇧K"');
    expect(html).not.toContain("<input");
    expect(html).not.toContain("data-sidebar-new-workspace");
  });

  it("draws no chord when Search has none bound", () => {
    expect(header(null)).not.toContain("data-sidebar-search-chord");
  });
});
