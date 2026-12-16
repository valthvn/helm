import { expect, it } from "@effect/vitest";
import { COMPUTER_USE_SERVER_FEATURE } from "@t3tools/computer-use-server/feature";
import { HELM_PRODUCT_FLAGS } from "@t3tools/shared/productFlags";
import { TASKS_SERVER_FEATURE } from "@t3tools/tasks-server/feature";

import { LINKED_PROJECTS_SERVER_FEATURE } from "../linkedProjects/serverFeature.ts";
import { USER_SURVEYS_SERVER_FEATURE } from "../userSurveys/serverFeature.ts";
import { PUBLIC_SERVER_PRODUCT } from "./publicProduct.ts";

it("the public server uses Helm's flags and keeps surveys and linked projects out", () => {
  expect(PUBLIC_SERVER_PRODUCT.flags).toEqual(HELM_PRODUCT_FLAGS);
  const ids = PUBLIC_SERVER_PRODUCT.features.map((feature) => feature.id);
  expect(ids).toEqual(
    expect.arrayContaining([COMPUTER_USE_SERVER_FEATURE.id, TASKS_SERVER_FEATURE.id]),
  );
  expect(ids).not.toContain(USER_SURVEYS_SERVER_FEATURE.id);
  expect(ids).not.toContain(LINKED_PROJECTS_SERVER_FEATURE.id);
});
