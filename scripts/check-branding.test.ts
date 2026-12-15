// @effect-diagnostics nodeBuiltinImport:off - Tests run the file check against real and temporary trees.
import * as NodeFS from "node:fs";
import * as NodeOS from "node:os";
import * as NodePath from "node:path";
import * as NodeURL from "node:url";
import { afterEach, describe, expect, it } from "vite-plus/test";

import { findBrandingProblems } from "./check-branding.ts";
import { isCopyFile, rebrandText } from "./lib/branding.ts";

const repoRoot = NodePath.dirname(NodePath.dirname(NodeURL.fileURLToPath(import.meta.url)));
const temporaryDirectories: string[] = [];

afterEach(() => {
  for (const directory of temporaryDirectories.splice(0)) {
    NodeFS.rmSync(directory, { recursive: true, force: true });
  }
});

describe("check-branding", () => {
  it("finds the Helm identity and copy intact in this tree", () => {
    expect(findBrandingProblems(repoRoot)).toEqual([]);
  });

  it("reports an identity that regressed to the upstream value", () => {
    const root = NodeFS.mkdtempSync(NodePath.join(NodeOS.tmpdir(), "helm-branding-"));
    temporaryDirectories.push(root);
    NodeFS.mkdirSync(NodePath.join(root, "apps/desktop"), { recursive: true });
    NodeFS.writeFileSync(
      NodePath.join(root, "apps/desktop/package.json"),
      '{ "productName": "T3 Code (Alpha)" }\n',
    );

    NodeFS.mkdirSync(NodePath.join(root, "apps/server/src/cli"), { recursive: true });
    NodeFS.writeFileSync(
      NodePath.join(root, "apps/server/src/cli/service.ts"),
      'const next = "Run `t3 service install`.";\n',
    );

    const problems = findBrandingProblems(root, [
      "apps/desktop/package.json",
      "apps/server/src/cli/service.ts",
    ]);
    expect(problems).toContain('apps/desktop/package.json: missing "productName": "Helm (Alpha)"');
    expect(problems).toContain(
      "apps/server/src/cli/service.ts:1: T3 copy; run node scripts/apply-branding.ts",
    );
  });

  it("reports a mobile or packaging identity that regressed to an upstream value", () => {
    const root = NodeFS.mkdtempSync(NodePath.join(NodeOS.tmpdir(), "helm-branding-"));
    temporaryDirectories.push(root);
    NodeFS.mkdirSync(NodePath.join(root, "scripts"), { recursive: true });
    NodeFS.writeFileSync(
      NodePath.join(root, "scripts/mobile-native-client.ts"),
      'const bundleId = "com.t3tools.t3code.dev";\n',
    );

    const problems = findBrandingProblems(root, ["scripts/mobile-native-client.ts"]);
    expect(problems).toContain(
      'scripts/mobile-native-client.ts: missing const bundleId = "dev.valthvn.helm.mobile.dev";',
    );
    expect(problems).toContain(
      "scripts/mobile-native-client.ts: contains upstream com.t3tools.t3code.dev",
    );
  });
});

describe("apply-branding rules", () => {
  it("rewrites copy but keeps comments and protocol identity", () => {
    const source = [
      "// T3 Code owns this comment.",
      'const title = "Restart T3 Code to finish.";',
      'const label = "Open a T3 Code terminal";',
      'const connect = "Sign in to T3 Connect";',
      'const hint = "Run `t3 up --lan`, then `t3 update`.";',
      'const heading = "T3 system footprint: not a child of the T3 Server";',
      'const CODEX_CLIENT_NAME = "T3 Code";',
    ].join("\n");

    expect(rebrandText(source, "apps/server/src/provider/CodexProvider.ts")).toBe(
      [
        "// T3 Code owns this comment.",
        'const title = "Restart Helm to finish.";',
        'const label = "Open a Helm terminal";',
        'const connect = "Sign in to Helm Connect";',
        'const hint = "Run `helm remote --lan`, then `helm update`.";',
        'const heading = "Helm system footprint: not a child of the Helm server";',
        'const CODEX_CLIENT_NAME = "T3 Code";',
      ].join("\n"),
    );
    // The MCP server introduces itself to agents, so its name is copy.
    expect(rebrandText('  name: "T3 Code",', "apps/server/src/mcp/McpHttpServer.ts")).toBe(
      '  name: "Helm",',
    );
  });

  it("names the CLI `helm` in command hints, but not upstream's package, MCP server or files", () => {
    const source = [
      'const usage = "Use \\"t3 --help\\" or \\"t3 ./my-project\\"; run `sudo t3 browser setup`.";',
      'const examples = [{ command: "t3 status --json" }];',
      'const upstream = "npx t3 pair, pnpm dlx t3 serve, t3@nightly, bin/t3 serve, t3.exe";',
      'const mcp = "codex mcp add t3 --url https://host/mcp";',
      'const prose = "Remove t3 from this machine?";',
    ].join("\n");

    expect(rebrandText(source, "apps/web/src/example.ts")).toBe(
      [
        'const usage = "Use \\"helm --help\\" or \\"helm ./my-project\\"; run `sudo helm browser setup`.";',
        'const examples = [{ command: "helm status --json" }];',
        'const upstream = "npx t3 pair, pnpm dlx t3 serve, t3@nightly, bin/t3 serve, t3.exe";',
        'const mcp = "codex mcp add t3 --url https://host/mcp";',
        'const prose = "Remove t3 from this machine?";',
      ].join("\n"),
    );
    // The CLI's own prose names the program, but its identifiers and tests stay upstream's.
    expect(
      rebrandText(
        'const text = `t3 is already on ${version}.`; const manifest = { t3: "./bin/t3.mjs" }; if (name === "t3") {}',
        "apps/server/src/cli/update.ts",
      ),
    ).toBe(
      'const text = `helm is already on ${version}.`; const manifest = { t3: "./bin/t3.mjs" }; if (name === "t3") {}',
    );
    expect(rebrandText('it("t3 is not on PATH")', "apps/server/src/cli/update.test.ts")).toBe(
      'it("t3 is not on PATH")',
    );
    expect(
      rebrandText(
        'const help = "Data directory (equivalent to T3CODE_HOME). Or set T3CODE_PORT."; const note = "T3CODE_HOST=1 in service.env";',
        "apps/server/src/cli/config.ts",
      ),
    ).toBe(
      'const help = "Data directory (equivalent to HELM_HOME). Or set HELM_PORT."; const note = "T3CODE_HOST=1 in service.env";',
    );
    expect(
      rebrandText(
        'const note = "Configure it with set UPCOMPUTER_HOME or set UPCOMPUTER_PORT.";',
        "apps/server/src/cli/config.ts",
      ),
    ).toBe('const note = "Configure it with set HELM_HOME or set HELM_PORT.";');
    // T3 alone is the app in the CLI's prose; T3 Chat, env names and identifiers stay.
    expect(
      rebrandText(
        'const text = "Start T3, then sign in with your T3 account for T3\'s browser. Link T3 Chat with T3CODE_HOME."; const home = resolveWorktreeT3Home(); const env = "T3_UNINSTALL_RUNTIME";',
        "apps/server/src/cli/connect.ts",
      ),
    ).toBe(
      'const text = "Start Helm, then sign in with your Helm account for Helm\'s browser. Link T3 Chat with T3CODE_HOME."; const home = resolveWorktreeT3Home(); const env = "T3_UNINSTALL_RUNTIME";',
    );
  });

  it("names the app where the mobile app says T3 alone, but not monograms", () => {
    const source =
      'const a = gt("T3 Account"); const b = "Open T3 to refresh"; const c = `${n} more in T3`; const d = ["t3code", "T3", "teal"]; const e = "Link T3 Chat"; const f = msg("Open {app}", { app: "T3" });';
    expect(rebrandText(source, "apps/mobile/src/widgets/SubscriptionUsage.tsx")).toBe(
      'const a = gt("Helm Account"); const b = "Open Helm to refresh"; const c = `${n} more in Helm`; const d = ["t3code", "T3", "teal"]; const e = "Link T3 Chat"; const f = msg("Open {app}", { app: "Helm" });',
    );
    expect(isCopyFile("apps/mobile/src/widgets/SubscriptionUsage.tsx")).toBe(true);
    expect(isCopyFile("apps/mobile/src/widgets/SubscriptionUsage.android.tsx")).toBe(true);
  });

  it("rebrands the app's native strings but keeps T3 alone in native logs", () => {
    const kotlin = "apps/mobile/modules/t3-native-controls/android/src/main/java/A.kt";
    expect(isCopyFile(kotlin)).toBe(true);
    expect(isCopyFile("apps/mobile/modules/t3-native-controls/ios/A.swift")).toBe(true);
    expect(isCopyFile("apps/mobile/modules/t3-source-text/UPSTREAM.md")).toBe(false);
    expect(
      rebrandText(
        'put(PATH, "Pictures/T3 Code"); beginBackgroundTask(withName: "T3 grace")',
        kotlin,
      ),
    ).toBe('put(PATH, "Pictures/Helm"); beginBackgroundTask(withName: "T3 grace")');
  });

  it("rewrites the HTML render tool copy", () => {
    expect(
      rebrandText(
        'const text = "T3 fits the frame. T3 is still installing its browser in T3\'s home directory. The gateway sent an answer T3 could not read.";',
      ),
    ).toBe(
      'const text = "Helm fits the frame. Helm is still installing its browser in Helm\'s home directory. The gateway sent an answer Helm could not read.";',
    );
  });

  it("rewrites user docs: names, home, hosted app and the helm command", () => {
    const doc = [
      "Run `t3 serve` or `npx t3 pair` on a T3 server; T3's data lives in `~/.t3/userdata`.",
      "Open app.t3.codes, sign in to T3 Connect, and keep `T3CODE_HOME` and `@t3tools/web`.",
      "t3 thread list",
      "id=$(t3 thread start .)",
      "sudo t3 browser setup",
      "t3 up --lan",
      "Run `t3 up` here, then `t3 update`.",
    ].join("\n");
    const rebranded = rebrandText(doc, "docs/user/example.md");
    expect(rebranded).toBe(
      [
        "Run `helm serve` or `helm pair` on a Helm server; Helm's data lives in `~/.helm/userdata`.",
        "Open github.com/valthvn/helm, sign in to Helm Connect, and keep `T3CODE_HOME` and `@t3tools/web`.",
        "helm thread list",
        "id=$(helm thread start .)",
        "sudo helm browser setup",
        "helm remote --lan",
        "Run `helm remote` here, then `helm update`.",
      ].join("\n"),
    );
    expect(rebrandText(rebranded, "docs/user/example.md")).toBe(rebranded);
  });

  it("keeps upstream module names and product flags while rewriting home paths", () => {
    const source = [
      'import { helper } from "./feature.upcomputer.ts";',
      'const home = "~/.upcomputer/userdata";',
      "const enabled = product.upcomputer;",
      'const hosted = "UPCOMPUTER_HOSTED_APP_URL";',
    ].join("\n");
    expect(rebrandText(source, "packages/shared/src/example.ts")).toBe(
      [
        'import { helper } from "./feature.upcomputer.ts";',
        'const home = "~/.helm/userdata";',
        "const enabled = product.upcomputer;",
        'const hosted = "UPCOMPUTER_HOSTED_APP_URL";',
      ].join("\n"),
    );
  });

  it("is idempotent", () => {
    const once = rebrandText('const text = "Read a T3 thread in T3 Code";');
    expect(rebrandText(once)).toBe(once);
    expect(once).toBe('const text = "Read a Helm thread in Helm";');
  });
});
