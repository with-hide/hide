import fs from "node:fs";
import path from "node:path";

type Words = { enum?: string[]; const?: string; oneOf?: Words[]; properties?: Record<string, Words> };

const contract = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../contracts/snapshot-types.schema.json"), "utf8")) as { $defs: Record<string, Words> };

/**
 * Every word of a generated string type, for a test that walks them; of a union, its cases by the words of their `tag`
 * (contracts/README.md, Snapshot types). The core's own order stands only where no word has a description of its own.
 */
export function wireWords<T extends string>(type: string, tag?: string): T[] {
  const read = (words: Words): string[] => words.enum ?? (words.const === undefined ? (words.oneOf ?? []).flatMap(read) : [words.const]);
  const of = contract.$defs[type] ?? {};
  const words = tag === undefined ? read(of) : (of.oneOf ?? []).flatMap((one) => read(one.properties?.[tag] ?? {}));
  if (words.length === 0) throw new Error(`the contract has no words for ${type}`);
  return words as T[];
}
