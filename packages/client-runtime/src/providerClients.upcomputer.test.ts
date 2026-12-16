import { describe, expect, it } from "vite-plus/test";

import { providerClients } from "./providerClients.ts";

const featured = () =>
  providerClients.definitions
    .filter((definition) => definition.featured !== false)
    .map((definition) => definition.driverKind);

describe("Helm harness surfaces", () => {
  it("features the first-class harnesses up front", () => {
    const kinds = featured();
    expect(kinds).toEqual(expect.arrayContaining(["codex", "claudeAgent", "opencode"]));
  });

  it("keeps Grok Build and inherited providers out of the default grid", () => {
    const featuredKinds = featured();
    for (const driver of ["grok", "cursor", "antigravity", "kiro", "pi", "muse", "fx"]) {
      expect(featuredKinds).not.toContain(driver);
    }
  });
});
