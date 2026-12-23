import fs from "node:fs";
import path from "node:path";

type Words = { enum?: string[]; const?: string; oneOf?: Words[] };

const contract = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../contracts/snapshot-types.schema.json"), "utf8")) as { $defs: Record<string, Words> };

/** Every word of a generated string type, in no order a test may lean on, for a test that walks them (contracts/README.md, Snapshot types). */
export function wireWords<T extends string>(type: string): T[] {
  const read = (words: Words): string[] => words.enum ?? (words.const === undefined ? (words.oneOf ?? []).flatMap(read) : [words.const]);
  const words = read(contract.$defs[type] ?? {});
  if (words.length === 0) throw new Error(`the contract has no words for ${type}`);
  return words as T[];
}
