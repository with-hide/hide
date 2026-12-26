// The logos every surface draws, by adapter id: the first-run grid, Settings,
// Hide AI and the AgentMark on each pane, tab and row. Every file is listed in
// `assets/agents/manifest.json` with its source and licence note, and every
// built-in agent has one (`scripts/check-agent-logos.mjs`); an agent with none
// draws the neutral `>_` mark.
import { agentAdapter, agentProductName, builtinAgentAdapter } from "./agentAdapters";
import manifest from "./assets/agents/manifest.json";

// A vendor's mark is bundled in the format it publishes: SVG, or PNG where no SVG exists.
const bundled = import.meta.glob<string>(["./assets/agents/*.{svg,png}", "./assets/agent-*.png"], { eager: true, query: "?url", import: "default" });

const LOGOS: Record<string, string> = {};
for (const { id, file } of [...manifest.logos, ...manifest.existing]) {
  const url = bundled[file.startsWith("../") ? `./assets/${file.slice(3)}` : `./assets/agents/${file}`];
  if (url) LOGOS[id] = url;
}

// A mark drawn dark on a transparent ground disappears on the dark theme, and a vendor's mark is never recoloured (docs/BRAND.md), so the manifest names the ones that sit on the plate.
const PLATED = new Set(manifest.logos.filter((logo) => logo.plate).map((logo) => logo.id));

let added = new Map<string, string>();

/** The pictures the operator's definition files name (`status.agent_definitions.logos`), by agent id; one hand-over, which replaces the whole set. */
export function setAddedLogos(logos: Readonly<Record<string, string>> | undefined) {
  added = new Map(Object.entries(logos ?? {}));
}

/** The picture an added agent's file names, a copy's among them; never one in place of a built-in agent's own mark. */
function pictureOf(id: string): string | undefined {
  return builtinAgentAdapter(id) ? undefined : added.get(id);
}

/** The bundled logo of an agent, or the picture its definition file names; null for an agent with none, which draws the neutral `>_` mark. */
export function agentLogo(id: string): string | null {
  const picture = pictureOf(id);
  if (picture) return picture;
  const adapter = agentAdapter(id);
  return LOGOS[adapter?.logo_id ?? id] ?? null;
}

/**
 * The agent an engine kind names, with its logo, for the mark on a pane, tab or
 * row; `logo` is null for an agent with no bundled mark, which draws the
 * neutral mark (design 10). Null for a plain shell and for a kind Hide does
 * not support, which draw the neutral mark too: a retained history logo does
 * not make its name an active agent.
 */
export function agentMarkOf(kind: string | null | undefined): { id: string; logo: string | null; label: string; plated: boolean } | null {
  const adapter = agentAdapter(kind ?? "");
  // An agent a definition file adds draws the picture its file names, else the neutral mark (mission-164), or its base's for a copy.
  const picture = kind ? pictureOf(kind) : undefined;
  if (picture && kind) return { id: kind, logo: picture, label: agentProductName(kind), plated: false };
  if (!adapter) return null;
  const logo = LOGOS[adapter.logo_id] ?? null;
  return { id: adapter.agent_cli, logo, label: agentProductName(kind ?? ""), plated: logo !== null && PLATED.has(adapter.logo_id) };
}
