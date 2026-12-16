import { expect, it } from "@effect/vitest";
import { HELM_PRODUCT_FLAGS } from "@t3tools/shared/productFlags";
import * as Context from "effect/Context";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";

import { ServerProduct, composeExperimentalServerFeatures } from "../product/ServerProduct.ts";
import * as PeerLinks from "./PeerLinks.ts";
import { descriptorOf, layerLinkingEnvironment } from "./PeerLinks.testkit.ts";

const laptop = descriptorOf("environment-laptop", "Laptop");
const helmProduct = composeExperimentalServerFeatures([], { flags: HELM_PRODUCT_FLAGS });

it.effect("refuses linked environments when the Helm product turns them off", () =>
  Effect.gen(function* () {
    const context = yield* layerLinkingEnvironment(laptop).pipe(
      Layer.provide(Layer.succeed(ServerProduct, helmProduct)),
      Layer.build,
    );
    const links = Context.get(context, PeerLinks.PeerLinks);
    expect(yield* links.enabled).toBe(false);
    const error = yield* links
      .link({ url: "https://example.test", pairingCode: "unused", access: "auto" })
      .pipe(Effect.flip);
    expect(error.reason).toBe("disabled");
    expect(error.message).toBe(PeerLinks.LINKED_ENVIRONMENTS_OFF);
  }),
);
