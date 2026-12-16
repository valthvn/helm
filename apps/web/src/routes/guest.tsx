import { createFileRoute, redirect } from "@tanstack/react-router";

import { GuestPage } from "../components/guest/GuestPage";
import { isProductFeatureShown } from "../product/productFlags";

export const Route = createFileRoute("/guest")({
  beforeLoad: () => {
    if (!isProductFeatureShown("guestLinks")) throw redirect({ to: "/", replace: true });
  },
  component: GuestPage,
});
