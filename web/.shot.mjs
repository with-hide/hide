import { createServer } from "vite";
import { chromium } from "@playwright/test";
const [out, ...jobs] = process.argv.slice(2); // state?query|theme|width|scale|lang
const server = await createServer({ configFile: "vite.config.ts", server: { port: 5391, host: "127.0.0.1" }, logLevel: "error" });
await server.listen();
const port = server.httpServer.address().port;
const browser = await chromium.launch();
const shoot = async (job) => {
  const [state, theme = "light", width = "393", scale = "1", lang = "ko"] = job.split("|");
  const [name, query = ""] = state.split("?");
  const page = await browser.newPage({ viewport: { width: Number(width), height: 852 }, deviceScaleFactor: 2, hasTouch: true });
  page.on("pageerror", (e) => console.log(name, "ERR", e.message));
  await page.goto(`http://127.0.0.1:${port}/gallery?scene=mobile&state=${name}&theme=${theme}&language=${lang}&scale=${scale}&${query}`, { timeout: 90000 });
  await page.waitForSelector('[data-scene-ready="true"]', { timeout: 60000 }).catch(() => console.log(name, "not ready"));
  await page.waitForTimeout(1200);
  await page.screenshot({ path: `${out}/${name}-${theme}-${width}-${scale}${lang === "ko" ? "" : "-" + lang}.png` });
  await page.close();
};
await shoot(jobs[0]);
for (let i = 1; i < jobs.length; i += 4) await Promise.all(jobs.slice(i, i + 4).map(shoot));
await browser.close(); await server.close(); process.exit(0);
