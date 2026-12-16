import { createFileRoute, redirect } from "@tanstack/react-router";

import { SnapShotSettings } from "../components/settings/SnapShotSettings";
import { isProductFeatureShown } from "../product/productFlags";

function SettingsSnapShotRoute() {
  return <SnapShotSettings />;
}

export const Route = createFileRoute("/_chat/settings/snap-shot")({
  beforeLoad: () => {
    if (!isProductFeatureShown("snapShots")) throw redirect({ to: "/", replace: true });
  },
  component: SettingsSnapShotRoute,
});
