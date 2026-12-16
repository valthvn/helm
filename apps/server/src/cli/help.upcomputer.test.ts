import * as NodeCrypto from "@effect/platform-node/NodeCrypto";
import * as NodeServices from "@effect/platform-node/NodeServices";
import * as NetService from "@t3tools/shared/Net";
import { UPCOMPUTER_PRODUCT_FLAGS } from "@t3tools/shared/productFlags";
import { assert, describe, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";
import * as TestConsole from "effect/testing/TestConsole";
import { Command } from "effect/cli";

import { makeCli } from "../binCli.ts";

const helpText = (
  args: ReadonlyArray<string>,
  options: { readonly managedPolicy?: boolean; readonly workflows?: boolean } = {},
) =>
  Effect.gen(function* () {
    yield* Command.runWith(
      makeCli({ cloudEnabled: true, triage: UPCOMPUTER_PRODUCT_FLAGS.triage, ...options }),
      { version: "0.0.0" },
    )(args);
    return (yield* TestConsole.logLines).join("\n");
  }).pipe(
    Effect.provide(
      Layer.mergeAll(NodeServices.layer, NodeCrypto.layer, NetService.layer, TestConsole.layer),
    ),
  );

describe("helm --help", () => {
  it.effect.each([
    { args: ["--help"] },
    { args: ["remote", "--help"] },
    { args: ["connect", "--help"] },
  ])("names Helm, not T3: helm $args", ({ args }) =>
    Effect.gen(function* () {
      const text = yield* helpText(args);
      assert.include(text, "helm");
      // Environment variable names such as T3CODE_HOME are real config names and stay.
      assert.notMatch(text, /\bT3\b|\bt3\b/);
      if (args[0] === "--help") assert.notMatch(text, /^\s*triage\b/m);
    }),
  );

  it.effect("shows managed policy and workflows commands by default", () =>
    Effect.gen(function* () {
      const shown = yield* helpText(["--help"]);
      assert.match(shown, /^\s*policy\b/m);
      assert.match(shown, /^\s*workflow\b/m);
    }),
  );

  it.effect("hides managed policy and workflows commands when the product turns them off", () =>
    Effect.gen(function* () {
      const hidden = yield* helpText(["--help"], { managedPolicy: false, workflows: false });
      assert.notMatch(hidden, /^\s*policy\b/m);
      assert.notMatch(hidden, /^\s*workflow\b/m);
    }),
  );
});
