import fs from "node:fs";
import path from "node:path";
import { expect, it } from "vitest";
import { generated } from "./gen-types.mjs";

// The other half is the core's: `hide_core::schema` holds the contract to the Rust types
// (contracts/README.md, Snapshot types).
it("keeps src/generated what the contracts say, so a changed contract without `pnpm --dir web gen:types` fails", async () => {
  for (const [name, text] of Object.entries(await generated())) {
    const committed = fs.readFileSync(path.join(import.meta.dirname, "../src/generated", name), "utf8");
    expect(committed.replaceAll("\r\n", "\n"), `src/generated/${name}`).toBe(text);
  }
});
