import {
  HELM_PRODUCT_FLAGS,
  HELM_PRODUCT_SURFACES,
  UPSTREAM_PRODUCT_FLAGS,
  UPSTREAM_PRODUCT_SURFACES,
} from "@t3tools/shared/productFlags";
import { afterEach, describe, expect, it, vi } from "vite-plus/test";

import { promptLinkFor } from "../components/promptLinks/copyPromptLink.ts";
import { projectLinksByKey } from "../linkedProjects/projectScope.ts";
import {
  isProductFeatureShown,
  isProductKeybindingShown,
  isProductSettingsSearchItemVisible,
  isSettingsPathShown,
  productSurface,
  terminalCommandTarget,
  withoutHiddenProductSurfaces,
} from "./productFlags.ts";

const product = vi.hoisted(() => ({ helm: true }));
vi.mock("./productEntry", async () => {
  const { composeExperimentalWebFeatures } = await import("./WebProduct");
  return {
    WEB_PRODUCT: {
      ...composeExperimentalWebFeatures([]),
      get flags() {
        return product.helm ? HELM_PRODUCT_FLAGS : UPSTREAM_PRODUCT_FLAGS;
      },
      get surfaces() {
        return product.helm ? HELM_PRODUCT_SURFACES : UPSTREAM_PRODUCT_SURFACES;
      },
    },
  };
});

afterEach(() => {
  product.helm = true;
});

describe("Helm product flags in the web app", () => {
  it("shows the MVP features and hides the deferred ones", () => {
    for (const flag of [
      "pullRequests",
      "pullRequestAgentTools",
      "terminalSurface",
      "terminal",
      "cliCommand",
      "mcpApps",
    ] as const) {
      expect(isProductFeatureShown(flag), flag).toBe(true);
    }
    for (const flag of [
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
      expect(isProductFeatureShown(flag), flag).toBe(false);
    }
  });

  it("uses the composer surfaces and keeps upstream for the rest", () => {
    expect(productSurface("composerFooter")).toBe("upcomputer");
    expect(productSurface("composerContextRow")).toBe("upcomputer");
    expect(productSurface("sidebarProjects")).toBe("upstream");
    expect(productSurface("onboarding")).toBe("upstream");
  });

  it("hides the settings pages and shortcuts of deferred features", () => {
    expect(isSettingsPathShown("/settings/devices")).toBe(false);
    expect(isSettingsPathShown("/settings/snap-shot")).toBe(false);
    expect(isSettingsPathShown("/settings/general")).toBe(true);
    expect(isSettingsPathShown("/settings/labs")).toBe(true);
    for (const command of ["usage.open", "thread.settle"]) {
      expect(isProductKeybindingShown(command), command).toBe(false);
    }
    for (const command of [
      "terminal.toggle",
      "script.dev.run",
      "pullRequest.copyNumber",
      "rightPanel.toggle",
    ]) {
      expect(isProductKeybindingShown(command), command).toBe(true);
    }
    expect(terminalCommandTarget("right-panel")).toBe("right-panel");
    expect(terminalCommandTarget("drawer")).toBe("drawer");
  });

  it("hides deferred feature settings from settings search", () => {
    for (const id of [
      "device-hub",
      "workflows-beta",
      "workflow-skipped-runs",
      "snap-shot-enabled",
      "mcp-url",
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
      expect(isProductSettingsSearchItemVisible({ id }), id).toBe(false);
    }
    expect(isProductSettingsSearchItemVisible({ id: "pull-requests-page" })).toBe(false);
    for (const id of ["terminal-font", "code-font", "pull-request-merge-method"]) {
      expect(isProductSettingsSearchItemVisible({ id }), id).toBe(true);
    }
  });

  it("hides deferred right-panel surfaces", () => {
    const labels = withoutHiddenProductSurfaces([
      { label: "Device" },
      { label: "Browser" },
      { label: "Terminal" },
      { label: "Pull request" },
    ]).map((action) => action.label);
    expect(labels).toEqual(["Browser", "Terminal", "Pull request"]);
  });

  it("drops prompt links and multi-repo links when their flags are off", () => {
    const projects = [{ environmentId: "env-1", id: "p-1", linkedProjectIds: ["p-2"] }];
    expect(promptLinkFor("Fix the login flow")).toBeNull();
    expect(projectLinksByKey(projects).size).toBe(0);

    product.helm = false;
    expect(promptLinkFor("Fix the login flow")).toMatch(/^https:\/\//);
    expect(projectLinksByKey(projects).get("env-1:p-1")).toEqual(["p-2"]);
  });
});
