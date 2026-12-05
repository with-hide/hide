import { afterEach, describe, expect, it } from "vitest";
import { agentProductName, setAgentCopies } from "./agentAdapters";

describe("a copy's product name", () => {
  afterEach(() => setAgentCopies(undefined));

  it("is its own definition's while the core lists the copy", () => {
    setAgentCopies([{ id: "gjc", name: "GJC" }]);
    expect(agentProductName("gjc")).toBe("GJC");
    expect(agentProductName("codex")).not.toBe("GJC");
    setAgentCopies([]);
    expect(agentProductName("gjc")).toBe("gjc");
  });
});
