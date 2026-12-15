import { describe, expect, it } from "vite-plus/test";

import { applyUpcomputerEnvAliases } from "./upcomputerEnv.ts";

describe("applyUpcomputerEnvAliases", () => {
  it("maps each HELM_ variable to its T3CODE_ name", () => {
    const env: Record<string, string | undefined> = {
      HELM_HOME: "/Users/alice/.helm",
      HELM_TELEMETRY_ENABLED: "false",
      PATH: "/usr/bin",
    };

    applyUpcomputerEnvAliases(env);

    expect(env).toEqual({
      HELM_HOME: "/Users/alice/.helm",
      HELM_TELEMETRY_ENABLED: "false",
      T3CODE_HOME: "/Users/alice/.helm",
      T3CODE_TELEMETRY_ENABLED: "false",
      PATH: "/usr/bin",
    });
  });

  it("keeps the legacy UPCOMPUTER_ alias, with HELM_ winning", () => {
    const legacy = applyUpcomputerEnvAliases({
      T3CODE_PORT: "3773",
      UPCOMPUTER_PORT: "4848",
    });
    expect(legacy.T3CODE_PORT).toBe("4848");

    const both = applyUpcomputerEnvAliases({
      T3CODE_PORT: "3773",
      UPCOMPUTER_PORT: "4848",
      HELM_PORT: "5858",
    });
    expect(both.T3CODE_PORT).toBe("5858");
  });

  it("keeps T3CODE_ variables that have no Helm alias", () => {
    const env = applyUpcomputerEnvAliases({
      T3CODE_PORT: "3773",
      UPCOMPUTER_HOME: undefined,
      HELM_HOME: undefined,
    });

    expect(env).toEqual({
      T3CODE_PORT: "3773",
      UPCOMPUTER_HOME: undefined,
      HELM_HOME: undefined,
    });
  });
});
