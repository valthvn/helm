import { createFileRoute, redirect } from "@tanstack/react-router";

import { UsagePage } from "../components/usage/UsagePage";
import { isProductFeatureShown } from "../product/productFlags";

export const Route = createFileRoute("/_chat/usage")({
  beforeLoad: () => {
    if (!isProductFeatureShown("usageLimits")) throw redirect({ to: "/", replace: true });
  },
  component: UsagePage,
});
