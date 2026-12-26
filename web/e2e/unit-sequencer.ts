// Deals the unit suite's files over `--shard`s by their size: the largest file left goes to the shard with the least so far. vitest
// deals equal numbers of files in the order of their paths' hash, which put the three slowest in one shard of three (docs/testing/runners-and-shards.md).
import { statSync } from "node:fs";
import { BaseSequencer, type TestSpecification } from "vitest/node";

export default class UnitSequencer extends BaseSequencer {
  async shard(files: TestSpecification[]): Promise<TestSpecification[]> {
    const { index, count } = this.ctx.config.shard!;
    const largestFirst = files
      .map((file) => ({ file, bytes: statSync(file.moduleId).size }))
      // Files of one size go by their path, so every shard's own run deals alike.
      .sort((a, b) => b.bytes - a.bytes || (a.file.moduleId < b.file.moduleId ? -1 : 1));
    const shards = Array.from({ length: count }, () => ({ bytes: 0, files: [] as TestSpecification[] }));
    for (const { file, bytes } of largestFirst) {
      const least = shards.reduce((one, other) => (other.bytes < one.bytes ? other : one));
      least.bytes += bytes;
      least.files.push(file);
    }
    return shards[index - 1]!.files;
  }
}
