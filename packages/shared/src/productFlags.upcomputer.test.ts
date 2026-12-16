import { describe, expect, it } from "vite-plus/test";

import {
  HELM_PRODUCT_FLAGS,
  HELM_PRODUCT_SURFACES,
  hiddenProductCapabilities,
  isProductKeybindingCommandShown,
  isProductRightPanelSurfaceShown,
  isProductSettingsSearchItemShown,
  UPCOMPUTER_PRODUCT_FLAGS,
  UPSTREAM_PRODUCT_FLAGS,
} from "./productFlags.ts";

describe("Helm product flags", () => {
  it("keeps every product composition on the same flag set", () => {
    const keys = Object.keys(UPSTREAM_PRODUCT_FLAGS).sort();
    expect(Object.keys(UPCOMPUTER_PRODUCT_FLAGS).sort()).toEqual(keys);
    expect(Object.keys(HELM_PRODUCT_FLAGS).sort()).toEqual(keys);
  });

  it("keeps the MVP surfaces and hides deferred features", () => {
    for (const flag of [
      "pullRequests",
      "pullRequestAgentTools",
      "terminalSurface",
      "terminal",
      "cliCommand",
      "mcpApps",
    ] as const) {
      expect(HELM_PRODUCT_FLAGS[flag], flag).toBe(true);
    }
    for (const flag of [
      "threadSettlement",
      "devices",
      "mcpOAuth",
      "scheduledTaskWebhooks",
      "defaultBrowser",
      "usageDataNotice",
      "t3Chat",
      "triage",
      "fleetTrackSwitch",
      "mobileApp",
      "standaloneCli",
      "issues",
      "planner",
      "workflows",
      "snapShots",
      "promptLinks",
      "outsideAgents",
      "browserImport",
      "linkedEnvironments",
      "guestLinks",
      "managedPolicy",
      "usageLimits",
      "textGeneration",
      "multiRepos",
      "onePassword",
    ] as const) {
      expect(HELM_PRODUCT_FLAGS[flag], flag).toBe(false);
    }
  });

  it("uses the composer surfaces and keeps upstream for the rest", () => {
    expect(HELM_PRODUCT_SURFACES).toEqual({
      sidebarProjects: "upstream",
      sidebarThreadRow: "upstream",
      sidebarHeader: "upstream",
      composerFooter: "upcomputer",
      composerContextRow: "upcomputer",
      sidebarVibrancy: "upstream",
      sidebarNotifications: "upstream",
      sidebarLayout: "upstream",
      threadDetailsCard: "upstream",
      onboarding: "upstream",
      connectOnboarding: "upstream",
    });
  });

  it("hides capabilities, shortcuts, settings and surfaces of deferred features", () => {
    expect(hiddenProductCapabilities(HELM_PRODUCT_FLAGS)).toEqual({
      threadSettlement: false,
      threadAutoSettlement: false,
      threadAutoSettleOptOut: false,
      threadAutoSettlementScope: false,
      settledWorktreeCleanup: false,
      triage: false,
      npmReleaseLookup: false,
      usageLimitSources: false,
      threadTitleRegeneration: false,
      peerLinks: false,
      linkThreadStream: false,
      linkClientPairing: false,
      linkPairingForLink: false,
      threadImport: false,
      peerLinkPairingCodes: false,
    });
    for (const command of ["thread.settle", "usage.open"]) {
      expect(isProductKeybindingCommandShown(HELM_PRODUCT_FLAGS, command), command).toBe(false);
    }
    for (const command of [
      "pullRequest.copyNumber",
      "terminal.toggle",
      "script.dev.run",
      "rightPanel.toggle",
    ]) {
      expect(isProductKeybindingCommandShown(HELM_PRODUCT_FLAGS, command), command).toBe(true);
    }
    for (const id of [
      "device-hub",
      "workflows-beta",
      "workflow-skipped-runs",
      "snap-shot-enabled",
      "mcp-url",
      "authorized-clients",
      "linked-environments",
      "linked-environments-beta",
      "remote-environments",
      "load-balancing",
      "guest-links",
      "usage-providers",
      "auto-resume-limited-threads",
      "snooze-limited-threads",
      "text-generation-model",
      "thread-title-instructions",
      "text-generators",
      "source-control-writing-style",
      "source-control-writer-model",
      "speech-post-processing",
      "speech-post-processing-model",
      "speech-correction-word",
      "project-repositories",
    ]) {
      expect(isProductSettingsSearchItemShown(HELM_PRODUCT_FLAGS, id), id).toBe(false);
    }
    for (const id of ["terminal-font", "code-font", "pull-request-merge-method"]) {
      expect(isProductSettingsSearchItemShown(HELM_PRODUCT_FLAGS, id), id).toBe(true);
    }
    for (const label of ["My tasks", "My routines", "Device"]) {
      expect(isProductRightPanelSurfaceShown(HELM_PRODUCT_FLAGS, label), label).toBe(false);
    }
    for (const label of ["Browser", "Terminal", "Files", "Diff", "Pull request", "Linked items"]) {
      expect(isProductRightPanelSurfaceShown(HELM_PRODUCT_FLAGS, label), label).toBe(true);
    }
  });
});
