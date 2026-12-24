// live-tmp.mjs <root> <out> <step...> : headless page over the isolated Hide; steps: stop | shot:<name> | wait:<ms> | say:<words> | goon | again
import fs from "node:fs"; import { chromium } from "@playwright/test";
const [root, out, ...steps] = process.argv.slice(2); const state = JSON.parse(fs.readFileSync(`${root}/state/hided.json`, "utf8"));
const b = await chromium.launch({ headless: true }); const p = await b.newPage({ viewport: { width: 1500, height: 940 }, deviceScaleFactor: 2, locale: "ko-KR" }); p.setDefaultTimeout(15000);
const say = (...a) => console.log(new Date().toISOString().slice(11, 19), ...a);
await p.goto(`http://127.0.0.1:${state.port}/#token=${state.token}`); await p.waitForTimeout(2500);
for (const w of ["계속", "건너뛰기", "나중에", "나중에 고르기", "닫기"]) { const x = p.getByRole("button", { name: w, exact: true }).first(); if (await x.isVisible().catch(() => false)) { await x.click(); await p.waitForTimeout(400); } }
const map = p.locator("[data-mission-summary]").first();
if (!(await map.isVisible().catch(() => false))) { await p.locator("[data-pane-mission-chip], [data-agent-open]").first().click(); await p.waitForTimeout(1200); const chip = p.locator("[data-pane-mission-chip]").first(); if (!(await map.isVisible().catch(() => false)) && await chip.count()) await chip.click(); await p.waitForTimeout(1200); }
const read = async () => say(JSON.stringify({ pill: await p.locator("[data-mission-pill]").first().textContent().catch(() => null), cells: await p.locator("[data-mission-summary] [data-progress-cells]").first().getAttribute("data-progress-cells").catch(() => null), box: (await p.locator("[data-mission-halt]").count()) ? (await p.locator("[data-mission-halt]").innerText()).replace(/\s+/g, " ") : null }));
await read();
for (const s of steps) { const [verb, arg] = [s.split(":")[0], s.slice(s.indexOf(":") + 1)];
  if (verb === "stop") { say("press"); await p.locator("[data-mission-halt-stop]").first().click(); }
  if (verb === "again") await p.locator("[data-mission-halt-again]").first().click();
  if (verb === "wait") await p.waitForTimeout(Number(arg));
  if (verb === "say") await p.locator("[data-mission-halt-input]").first().fill(arg);
  if (verb === "goon") await p.locator("[data-mission-halt-go-on]").first().click();
  if (verb === "shot") await p.screenshot({ path: `${out}/${arg}.png` });
  await read(); }
await b.close();
