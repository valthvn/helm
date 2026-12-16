import { COMPUTER_USE_WEB_FEATURE } from "@t3tools/computer-use-web/feature";
import { TASKS_WEB_FEATURE } from "@t3tools/tasks-web/feature";
import { HELM_PRODUCT_FLAGS, HELM_PRODUCT_SURFACES } from "@t3tools/shared/productFlags";
import { describe, expect, it } from "vite-plus/test";

import { LINKED_PROJECTS_WEB_FEATURE } from "../linkedProjects/feature";
import { THREAD_PROJECT_MOVE_WEB_FEATURE } from "../threadProjectMove/feature";
import { USER_SURVEYS_WEB_FEATURE } from "../userSurvey/feature";
import { WEB_PRODUCT } from "./productEntry.ts";

describe("Helm web product composition", () => {
  it("uses Helm's flags and surfaces", () => {
    expect(WEB_PRODUCT.flags).toEqual(HELM_PRODUCT_FLAGS);
    expect(WEB_PRODUCT.surfaces).toEqual(HELM_PRODUCT_SURFACES);
  });

  it("includes the MVP features and excludes surveys and multi-repo features", () => {
    const ids = WEB_PRODUCT.features.map((feature) => feature.id);
    expect(ids).toEqual(
      expect.arrayContaining([COMPUTER_USE_WEB_FEATURE.id, TASKS_WEB_FEATURE.id]),
    );
    expect(ids).not.toContain(USER_SURVEYS_WEB_FEATURE.id);
    expect(ids).not.toContain(LINKED_PROJECTS_WEB_FEATURE.id);
    expect(ids).not.toContain(THREAD_PROJECT_MOVE_WEB_FEATURE.id);
  });
});
