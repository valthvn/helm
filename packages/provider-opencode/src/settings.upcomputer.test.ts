import * as Schema from "effect/Schema";
import { describe, expect, it } from "vite-plus/test";

import { OpenCodeSettings } from "./settings.ts";

const decode = Schema.decodeUnknownSync(OpenCodeSettings);

describe("OpenCode harness settings", () => {
  it("is enabled by default as a first-class Helm harness", () => {
    expect(decode({}).enabled).toBe(true);
  });

  it("still honors an explicit disable", () => {
    expect(decode({ enabled: false }).enabled).toBe(false);
  });
});
