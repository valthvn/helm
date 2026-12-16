import { COMPUTER_USE_WEB_FEATURE } from "@t3tools/computer-use-web/feature";
import { TASKS_WEB_FEATURE } from "@t3tools/tasks-web/feature";
import { HELM_PRODUCT_FLAGS, HELM_PRODUCT_SURFACES } from "@t3tools/shared/productFlags";

import { LINKED_PROJECTS_WEB_FEATURE } from "../linkedProjects/feature";
import { THREAD_PROJECT_MOVE_WEB_FEATURE } from "../threadProjectMove/feature";
import { composeExperimentalWebFeatures } from "./WebProduct";

/**
 * The web product this build ships: core plus its web features, with the
 * upstream features Helm does not ship hidden. Another product build replaces
 * this module with its own composition.
 */
export const WEB_PRODUCT = composeExperimentalWebFeatures(
  [
    COMPUTER_USE_WEB_FEATURE,
    ...(HELM_PRODUCT_FLAGS.multiRepos
      ? [LINKED_PROJECTS_WEB_FEATURE, THREAD_PROJECT_MOVE_WEB_FEATURE]
      : []),
    TASKS_WEB_FEATURE,
  ],
  { flags: HELM_PRODUCT_FLAGS, surfaces: HELM_PRODUCT_SURFACES },
);
