// A mission node's page is pictured each time it draws (mission-136): the
// node's worker opens a page with `hide browser open` from its pane, which
// loads off screen and is pictured once the operator shows it; the page
// changes and reloads, a checkout's HTML file is opened too, and the first
// page closes. The desktop window took one picture per draw through its own
// still path, the node keeps only the newest of each page, and the shell
// reads it by name over its token-gated socket after the page closed.
// The operator's app, engine and browser are never used.
import { expect, type ElectronApplication } from "@playwright/test";
import fs from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import path from "node:path";
import type { HideAnswer } from "../../web/e2e/agent-pane";
import { focusTab, tabOfPane, untilLogged, withControl } from "../../web/e2e/daemon-actions";
import { enterWorkspaceWithLane } from "../../web/e2e/wire";
import { fitWindow, hostLog, launchShell, startStack, test, type Stack } from "./fixture";

type Answer = { ok: boolean; value?: Record<string, unknown>; error?: { code?: string; message?: string } };
type Row = { display_id: string; kind: string; closed?: boolean; still?: string };

let server: Server;
let origin: string;
let version = 1;

test.beforeAll(async () => {
  server = createServer((_request, response) => {
    response.writeHead(200, { "content-type": "text/html; charset=utf-8", "cache-control": "no-store" });
    const color = version === 1 ? "#1d4ed8" : "#b91c1c";
    response.end(`<!doctype html><meta charset="utf-8"><title>Made</title><body style="margin:0;background:${color}"><h1 style="color:white;font:700 96px sans-serif">Version ${version}</h1></body>`);
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
});
test.afterAll(async () => {
  await new Promise<void>((resolve) => server?.close(() => resolve()));
});

function last(ran: HideAnswer): Answer {
  return JSON.parse(ran.out.trim().split("\n").at(-1) ?? "null") as Answer;
}

async function ok(run: (args: string[]) => Promise<HideAnswer>, args: string[]): Promise<Answer> {
  const answer = last(await run(args));
  expect(answer?.ok, `${args.join(" ")}: ${JSON.stringify(answer)}`).toBe(true);
  return answer;
}

/** The pictures in the page stills folder, by name. */
function stills(stateDir: string): string[] {
  const dir = path.join(stateDir, "page-stills");
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir).filter((name) => name.endsWith(".jpg")).map((name) => name.slice(0, -4)).sort();
}

/**
 * Reads kept picture `name` as the shell does (`requestStillBytes`): a
 * `file_bytes` read with `still` on a socket opened with `token`. Its bytes,
 * the daemon's refusal, or `closed` when the socket was refused.
 */
async function readStill(daemon: Stack["daemon"], token: string, name: string): Promise<{ bytes: Buffer } | { refused: string } | { closed: number }> {
  const ws = new globalThis.WebSocket(`${daemon.origin.replace(/^http/, "ws")}/ws`, { headers: { origin: daemon.origin } } as never);
  ws.binaryType = "arraybuffer";
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`no answer for ${name}`)), 20_000);
    const done = (value: { bytes: Buffer } | { refused: string } | { closed: number }) => {
      clearTimeout(timer);
      ws.onclose = null;
      ws.close();
      resolve(value);
    };
    const chunks: Buffer[] = [];
    let asked = false;
    ws.onopen = () => ws.send(JSON.stringify({ token, schema_version: 2 }));
    ws.onclose = (event) => done({ closed: event.code });
    ws.onmessage = (event) => {
      if (event.data instanceof ArrayBuffer) {
        const frame = Buffer.from(event.data);
        const length = frame.readUInt32BE(0);
        const header = JSON.parse(frame.subarray(4, 4 + length).toString("utf8")) as { path: string; eof: boolean };
        expect(header.path, "a picture is answered under its name, never a folder path").toBe(name);
        chunks.push(frame.subarray(4 + length));
        if (header.eof) done({ bytes: Buffer.concat(chunks) });
        return;
      }
      const message = JSON.parse(String(event.data)) as { type: string; payload?: { path?: string; reason?: string; kind?: string } };
      if (message.type === "path_refused" && message.payload?.kind === "file_bytes") return done({ refused: message.payload.reason ?? "refused" });
      if (message.type === "snapshot" && !asked) {
        asked = true;
        ws.send(JSON.stringify({ schema_version: 2, kind: "file_bytes", payload: { request_id: "still-1", path: name, still: true, offset: 0, length: null } }));
      }
    };
  });
}

test("a node's page is pictured each time it draws and its newest picture reads by name after it closes", async () => {
  const stack = await startStack("node-stills", { family: true });
  let app: ElectronApplication | null = null;
  try {
    const [lead, worker] = stack.fixture.panes;
    const conductor = stack.fixture.runAs(lead);
    const asWorker = stack.fixture.runAs(worker);
    // Both panes' agents are registered before the Conductor's first command,
    // which is read, never made again (docs/testing/strategy.md: a poll observes).
    type Listed = { items: { id: string; pane: string }[] };
    const registered = async () => ((last(await conductor(["agent", "list"]))?.value as Listed | undefined)?.items ?? []);
    await expect.poll(async () => (await registered()).filter((agent) => agent.pane === lead || agent.pane === worker).length).toBe(2);
    const workerId = (await registered()).find((agent) => agent.pane === worker)!.id;

    const launched = await launchShell(stack.run.env);
    app = launched.app;
    await fitWindow(app, { width: 1200, height: 800 });
    // The lane is up, so the page an open puts on the desk is drawn.
    await enterWorkspaceWithLane(launched.page, "fixture");

    await ok(conductor, ["mission", "create", "--title", "그림 확인"]);
    await ok(conductor, ["mission", "plan", "--inline", JSON.stringify({ scope: "pr", nodes: [
      { key: "make", title: "만들기", kind: "change", delivery: "pr", criteria: ["만들었다"] },
    ] })]);
    await ok(conductor, ["mission", "start"]);
    await ok(conductor, ["mission", "node", "make", "--status", "working", "--agent-id", workerId]);

    // A picture that does not come leaves the page and picture log lines beside the results.
    const dump = (error: unknown): never => {
      const out = test.info().outputPath("stills-logs");
      fs.mkdirSync(out, { recursive: true });
      const logs = path.join(stack.daemon.stateDir, "Logs");
      for (const file of fs.existsSync(logs) ? fs.readdirSync(logs) : []) {
        const lines = fs.readFileSync(path.join(logs, file), "utf8").split("\n").filter((line) => /still|browser\./.test(line));
        fs.writeFileSync(path.join(out, file), lines.slice(-200).join("\n"));
      }
      fs.writeFileSync(path.join(out, "host.json"), JSON.stringify(hostLog(stack.run.env).filter((line) => /browser|still|page/.test(line.event)), null, 1));
      throw error;
    };

    // The core's rows of the node's Views.
    const rowsOf = (rest: Record<string, unknown>): Row[] => {
      const missions = rest.missions as { items?: { nodes: { key: string; views?: Row[] }[] }[] } | undefined;
      return missions?.items?.[0]?.nodes.find((node) => node.key === "make")?.views ?? [];
    };
    // Rows are drawn once a node is done: wait for the worker's `count`th line, name the new file.
    const pictured = async (display: string, count: number, known: string[]): Promise<string> => {
      await untilLogged(stack.daemon, { kind: "page_still.kept", view_id: display }, count, `picture ${count} of ${display}`);
      const added = stills(stack.daemon.stateDir).filter((name) => !known.includes(name));
      expect(added).toHaveLength(1);
      return added[0]!;
    };

    // An agent's page loads off screen, on its worker's tab, which is not in
    // front: loaded, it has drawn nothing, so no picture is taken yet.
    const opened = await ok(asWorker, ["browser", "open", `${origin}/made`, "--wait"]);
    const view = (opened.value as { view_id: string }).view_id;
    expect(opened.value).toMatchObject({ page: { state: "loaded" } });
    expect(stills(stack.daemon.stateDir)).toEqual([]);

    // The operator opens it from its worker's `N views` list: the page is
    // shown, and its one owed picture is taken.
    await withControl(stack.daemon, async (control) => {
      const tab = await control.until((rest) => tabOfPane(rest, worker), "the worker's tab");
      await focusTab(control, stack.fixture, tab);
    });
    await launched.page.locator(`[data-pane-views="${worker}"]`).click();
    await launched.page.locator(`[data-pane-views-list="${worker}"] [data-desk-view-row="${view}"]`).click();
    const first = await pictured(view, 1, []).catch(dump);
    expect(stills(stack.daemon.stateDir)).toEqual([first]);

    // The page changes and reloads while shown: a new picture replaces the first.
    version = 2;
    await ok(asWorker, ["browser", "eval", view, "location.reload()"]);
    const second = await pictured(view, 2, [first]).catch(dump);
    // The first goes once the missions' files no longer name it.
    await expect.poll(() => stills(stack.daemon.stateDir)).toEqual([second]);

    // A checkout's own HTML file, the page a worker most often makes, is
    // pictured the same way though no caller but a pane drives a file page.
    const made = path.join(stack.fixture.root, "fixture", "out", "a");
    fs.mkdirSync(made, { recursive: true });
    fs.writeFileSync(path.join(made, "index.html"), `<!doctype html><meta charset="utf-8"><title>File</title><body style="margin:0;background:#15803d"><h1 style="color:white;font:700 96px sans-serif">File page</h1></body>`);
    const filed = await ok(asWorker, ["browser", "open", path.join(made, "index.html"), "--wait"]);
    expect(filed.value).toMatchObject({ page: { state: "loaded" } });
    const filePicture = await pictured((filed.value as { view_id: string }).view_id, 1, [second]).catch(dump);
    expect(stills(stack.daemon.stateDir)).toEqual([second, filePicture].sort());

    // Closed and the node done, its row carries the newest picture's name.
    await ok(asWorker, ["view", "close", view]);
    await ok(asWorker, ["mission", "record", "make", "c1", "--pass", "--evidence", "the pages", "--summary", "만들었다"]);
    await ok(conductor, ["mission", "node", "make", "--status", "done"]);
    const rows = await withControl(stack.daemon, (control) => control.until((rest) => {
      const listed = rowsOf(rest);
      return listed.some((one) => one.closed) && listed;
    }, "the done node's rows with its closed page"));
    expect(rows.map((one) => ({ closed: one.closed === true, still: one.still }))).toEqual([
      { closed: true, still: second },
      { closed: false, still: filePicture },
    ]);

    // The shell reads it by name on its token-gated socket, after the page closed.
    const read = await readStill(stack.daemon, stack.daemon.token, second!);
    expect("bytes" in read, JSON.stringify(read)).toBe(true);
    const bytes = (read as { bytes: Buffer }).bytes;
    expect([...bytes.subarray(0, 3)]).toEqual([0xff, 0xd8, 0xff]);
    expect(bytes.equals(fs.readFileSync(path.join(stack.daemon.stateDir, "page-stills", `${second}.jpg`)))).toBe(true);
    // The two pictures stay beside the test's results, to look at.
    fs.writeFileSync(test.info().outputPath("page-picture.jpg"), bytes);
    fs.copyFileSync(path.join(stack.daemon.stateDir, "page-stills", `${filePicture}.jpg`), test.info().outputPath("file-page-picture.jpg"));
    // A picture replaced, and a name that climbs out of the folder, read as not found.
    expect(await readStill(stack.daemon, stack.daemon.token, first!)).toMatchObject({ refused: expect.any(String) });
    expect(await readStill(stack.daemon, stack.daemon.token, "../hided.json")).toMatchObject({ refused: expect.any(String) });
    // A socket without the daemon's token is refused before it can ask.
    expect(await readStill(stack.daemon, "not-the-token", second!)).toMatchObject({ closed: expect.any(Number) });
  } finally {
    await app?.close().catch(() => undefined);
    stack.stop();
  }
});
