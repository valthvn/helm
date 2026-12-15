import * as NodePath from "@effect/platform-node/NodePath";
import * as NodeServices from "@effect/platform-node/NodeServices";
import { assert, describe, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";

import * as DesktopConfig from "./DesktopConfig.ts";
import * as DesktopEnvironment from "./DesktopEnvironment.ts";
import { applyUpcomputerStartupEnvironment } from "./UpcomputerStartupEnvironment.ts";

const posixJoin = (...segments: string[]) => segments.join("/");

const makeEnvironment = (appVersion: string, env: Record<string, string | undefined>) =>
  DesktopEnvironment.DesktopEnvironment.pipe(
    Effect.provide(
      DesktopEnvironment.layer({
        dirname: "/repo/apps/desktop/dist-electron",
        homeDirectory: "/Users/alice",
        platform: "darwin",
        processArch: "arm64",
        appVersion,
        appPath: "/Applications/Helm (Alpha).app/Contents/Resources/app.asar",
        isPackaged: true,
        resourcesPath: "/Applications/Helm (Alpha).app/Contents/Resources",
        runningUnderArm64Translation: false,
      }).pipe(
        Layer.provide(
          Layer.mergeAll(NodeServices.layer, NodePath.layerPosix, DesktopConfig.layerTest(env)),
        ),
      ),
    ),
  );

describe("Helm desktop identity", () => {
  it.effect("keeps V1's home directory, app id and window name", () =>
    Effect.gen(function* () {
      const env: NodeJS.ProcessEnv = {};
      applyUpcomputerStartupEnvironment({
        env,
        appVersion: "0.0.46",
        homeDirectory: "/Users/alice",
        joinPath: posixJoin,
      });
      assert.deepStrictEqual(env, {});

      const environment = yield* makeEnvironment("0.0.46", env);
      assert.equal(environment.baseDir, "/Users/alice/.helm");
      assert.equal(environment.stateDir, "/Users/alice/.helm/userdata");
      assert.equal(environment.appUserModelId, "dev.valthvn.helm");
      assert.equal(environment.displayName, "Helm (Alpha)");
      assert.equal(environment.menuBarName, "Helm (Alpha)");
    }),
  );

  it.effect("maps HELM_ variables before the desktop reads its config", () =>
    Effect.gen(function* () {
      const env: NodeJS.ProcessEnv = {
        HELM_HOME: "/Volumes/work/.helm",
        T3CODE_HOME: "/Users/alice/.helm",
      };
      applyUpcomputerStartupEnvironment({
        env,
        appVersion: "0.0.46",
        homeDirectory: "/Users/alice",
        joinPath: posixJoin,
      });

      const environment = yield* makeEnvironment("0.0.46", env);
      assert.equal(environment.baseDir, "/Volumes/work/.helm");
    }),
  );

  it.effect("isolates a local test build from the Alpha app", () =>
    Effect.gen(function* () {
      const env: NodeJS.ProcessEnv = {
        T3CODE_HOME: "/Users/alice/.helm",
        T3CODE_PORT: "3773",
        VITE_DEV_SERVER_URL: "http://localhost:5173",
      };
      applyUpcomputerStartupEnvironment({
        env,
        appVersion: "0.0.46-localtest.1",
        homeDirectory: "/Users/alice",
        joinPath: posixJoin,
      });
      assert.deepStrictEqual(env, {
        T3CODE_HOME: "/Users/alice/.helm-local-test",
        T3CODE_DISABLE_AUTO_UPDATE: "true",
      });

      const environment = yield* makeEnvironment("0.0.46-localtest.1", env);
      assert.equal(environment.baseDir, "/Users/alice/.helm-local-test");
      assert.equal(environment.stateDir, "/Users/alice/.helm-local-test/userdata");
      assert.equal(environment.appUserModelId, "dev.valthvn.helm.localtest");
      assert.equal(environment.displayName, "Helm Local Test");
      assert.equal(environment.menuBarName, "Helm Local Test");
    }),
  );

  it.effect("isolates a demo build from the Alpha and local test apps", () =>
    Effect.gen(function* () {
      const env: NodeJS.ProcessEnv = {
        T3CODE_HOME: "/Users/alice/.helm-local-test",
        T3CODE_PORT: "3773",
      };
      applyUpcomputerStartupEnvironment({
        env,
        appVersion: "0.0.46-demo.1",
        homeDirectory: "/Users/alice",
        joinPath: posixJoin,
      });
      assert.deepStrictEqual(env, {
        T3CODE_HOME: "/Users/alice/.helm-demo",
        T3CODE_DISABLE_AUTO_UPDATE: "true",
      });

      const environment = yield* makeEnvironment("0.0.46-demo.1", env);
      assert.equal(environment.stateDir, "/Users/alice/.helm-demo/userdata");
      assert.equal(environment.appUserModelId, "dev.valthvn.helm.demo");
      assert.equal(environment.displayName, "Helm Demo");
      assert.equal(environment.menuBarName, "Helm");
    }),
  );
});
