// @effect-diagnostics nodeBuiltinImport:off - Branding scripts are plain file passes run before and after upstream merges.
import * as NodeChildProcess from "node:child_process";

/**
 * Helm's thin branding: user-visible copy says Helm, internal names stay
 * upstream's. `scripts/apply-branding.ts` rewrites the copy and
 * `scripts/check-branding.ts` fails when a merge brings old copy back.
 * See docs/branding.md.
 */

export interface CopyRule {
  readonly pattern: RegExp;
  readonly replacement: string;
}

/**
 * Upstream's `t3 up` (remote access setup) is `remote` here; the command name
 * itself is set by hand in apps/server/src/cli/up.ts and pinned in the registry.
 */
const REMOTE_COMMAND_RULE: CopyRule = { pattern: /\bt3 up\b/g, replacement: "helm remote" };

const CLI_SUBCOMMANDS =
  "help|serve|start|app|pair|auth|environment|browser|project|thread|remote|status|service|update|uninstall|theme|cutover-v1|tasks|trace|doctor|policy|triage|connect";

/**
 * The `t3` command is `helm` here, the launcher the desktop app installs. Rewritten where it
 * names a subcommand, `--help` or a path, which leaves `npx t3` (upstream's npm package),
 * the `t3` MCP server (`mcp add t3 --url`) and `t3` as an identifier alone.
 */
const CLI_COMMAND_RULE: CopyRule = {
  pattern: new RegExp(
    `(?<![\\w./@$-]|npx |bunx |dlx )t3(?= (?:${CLI_SUBCOMMANDS})\\b| --help\\b| \\./)`,
    "g",
  ),
  replacement: "helm",
};

/**
 * The CLI's own prose names the program too ("Remove t3 from this machine"). Quoted `"t3"`,
 * `t3@channel`, paths, `t3.exe` and object keys are upstream's identifiers and stay.
 */
const CLI_PROSE_RULE: CopyRule = {
  pattern: /(?<![\w./@$'"-]|-g |npx |bunx |dlx )t3(?![\w.@/:'"`-])/g,
  replacement: "helm",
};

/** T3 standing alone for the app in the CLI's prose ("Start T3", "your T3 account"); T3 Chat is another product. */
const CLI_PRODUCT_RULE: CopyRule = {
  pattern: /(?<![\w./@$'"`-])T3(?=[\s,;:!?]|'s\b|\.(?!\w))(?! Chat\b)/g,
  replacement: "Helm",
};

/**
 * The earlier Up.computer pass renamed the CLI to `up`; keep converting command
 * hints from the current tree to `helm` as well as upstream's `t3`.
 */
const UP_COMMAND_RULE: CopyRule = {
  pattern: new RegExp(
    `(?<![\\w./@$-])(?<![Ss]et )(?<![Ss]tand )(?<![Ss]ign )(?<![Ss]tart )(?<![Cc]lean )(?<![Cc]atch )(?<![Pp]ick )(?<![Bb]ring )(?<![Ff]ollow )(?<![Oo]pen )(?<![Kk]eep )(?<![Ll]ook )(?<![Mm]ake )(?<![Gg]ive )(?<![Tt]urn )(?<![Tt]ake )(?<![Pp]ut )(?<![Bb]ack )(?<![Bb]reak )(?<![Bb]uild )(?<![Cc]heck )(?<![Cc]over )(?<![Ee]nd )(?<![Ff]ill )(?<![Hh]ead )(?<![Hh]old )(?<![Ll]ine )(?<![Mm]ix )(?<![Pp]ack )(?<![Pp]ay )(?<![Rr]oll )(?<![Ss]hut )(?<![Ss]it )(?<![Ss]plit )(?<![Ss]um )(?<![Tt]hrow )(?<![Tt]ie )(?<![Tt]op )(?<![Tt]une )(?<![Uu]se )(?<![Ww]ake )(?<![Ww]arm )(?<![Ww]ork )(?<![Ww]rap )(?<![Ww]rite )up(?= (?:${CLI_SUBCOMMANDS})\\b| --help\\b| \\./)`,
    "g",
  ),
  replacement: "helm",
};

/**
 * Help names the documented `HELM_*` alias of a variable the user sets
 * (`applyUpcomputerEnvAliases`). service.env keeps the `T3CODE_*` names it stores.
 */
const CLI_ENV_ALIAS_RULE: CopyRule = {
  pattern: /\b(equivalent to|set) T3CODE_(?=[A-Z])/g,
  replacement: "$1 HELM_",
};

/** The earlier Up.computer pass printed `UPCOMPUTER_*`; the alias is `HELM_*` now. */
const CURRENT_CLI_ENV_ALIAS_RULE: CopyRule = {
  pattern: /\b(equivalent to|set) UPCOMPUTER_(?=[A-Z])/g,
  replacement: "$1 HELM_",
};

const isCliFile = (path: string): boolean =>
  path.startsWith("apps/server/src/cli/") && !path.endsWith(".test.ts");

/** T3 standing alone for the app in the iPhone app's copy ("Open T3", "T3 Account"); T3 Chat is another product. */
const MOBILE_PRODUCT_RULE: CopyRule = {
  pattern: /(?<![\w./@$'`-]|"(?=T3"))T3(?=[\s,;:!?"`]|'s\b|\.(?!\w)|$)(?! Chat\b)/g,
  replacement: "Helm",
};

/** The app's name as a message argument (`msg("Open {app}", { app: "T3" })`), as in the widgets. */
const MOBILE_APP_ARGUMENT_RULE: CopyRule = {
  pattern: /\bapp: "T3"/g,
  replacement: 'app: "Helm"',
};

/**
 * The app's native strings (Kotlin, Swift): photo album names, alerts, clipboard labels. Only the
 * phrase rules apply there; "T3" alone in native logs and task names is internal.
 */
const NATIVE_COPY_FILE = /^apps\/mobile\/modules\/.+\.(kt|swift)$/;

// Catalogs also carry shared packages' copy, which the app rule does not rebrand at its source.
const isMobileFile = (path: string): boolean =>
  path.startsWith("apps/mobile/") && !TRANSLATION_FILE.test(path) && !NATIVE_COPY_FILE.test(path);

export const COPY_RULES: ReadonlyArray<CopyRule> = [
  REMOTE_COMMAND_RULE,
  CLI_COMMAND_RULE,
  UP_COMMAND_RULE,
  { pattern: /`up(?=[ `])/g, replacement: "`helm" },
  { pattern: /\$\(up /g, replacement: "$(helm " },
  { pattern: /\bT3 Code\b/g, replacement: "Helm" },
  { pattern: /\ba T3 thread\b/g, replacement: "a Helm thread" },
  {
    pattern: /\bT3 (thread|threads|server|home|process|system footprint)\b/g,
    replacement: "Helm $1",
  },
  { pattern: /\bT3 Server\b/g, replacement: "Helm server" },
  { pattern: /\bT3 Connect\b/g, replacement: "Helm Connect" },
  // Agent feedback goes to our PostHog, so it reaches the Helm team.
  { pattern: /\bthe T3 team\b/g, replacement: "the Helm team" },
  // URL-encoded, as in links that prefill the name in another app.
  { pattern: /\bT3%20Code\b/g, replacement: "Helm" },
  // After the phrase rules, which can leave "a Helm home".
  { pattern: /\b([Aa])n T3\b/g, replacement: "$1 Helm" },
  { pattern: /\b([Aa]) T3\b/g, replacement: "$1 Helm" },
  // The HTML render tools and the device hosts' errors, which agents read and repeat to the user.
  {
    pattern:
      /\bT3('s (?:headless browser|browser|home directory)| (?:is (?:still )?installing|could not (?:install|read)|fits the frame|injects its)\b)/g,
    replacement: "Helm$1",
  },
  // Markdown links to the site. Other t3.codes URLs are upstream's schemas,
  // install scripts and test data.
  { pattern: /\]\(https:\/\/t3\.codes\)/g, replacement: "](https://github.com/valthvn/helm)" },
  // Existing Up.computer copy from the previous fork layer.
  { pattern: /\bUpComputer Connect\b/g, replacement: "Helm Connect" },
  { pattern: /\bUpComputer Local Test\b/g, replacement: "Helm Local Test" },
  { pattern: /\b([Aa])n Up\.computer\b/g, replacement: "$1 Helm" },
  { pattern: /\b([Aa]) Up\.computer\b/g, replacement: "$1 Helm" },
  { pattern: /\bUp\.computer\b/g, replacement: "Helm" },
  { pattern: /\bUpComputer\b/g, replacement: "Helm" },
  // Domains and contact links point at the GitHub repository.
  { pattern: /\bsupport@up\.computer\b/g, replacement: "support@valthvn.dev" },
  { pattern: /https:\/\/app\.up\.computer\b/g, replacement: "https://github.com/valthvn/helm" },
  {
    pattern: /https:\/\/up\.computer\/download\/?/g,
    replacement: "https://github.com/valthvn/helm/releases/latest",
  },
  { pattern: /https:\/\/up\.computer\b/g, replacement: "https://github.com/valthvn/helm" },
  { pattern: /\bapp\.up\.computer\b/g, replacement: "github.com/valthvn/helm" },
  {
    pattern: /\bup\.computer\/download\/?/g,
    replacement: "github.com/valthvn/helm/releases/latest",
  },
  { pattern: /\bup\.computer\b/g, replacement: "github.com/valthvn/helm" },
  // Repository and GitHub links.
  { pattern: /\bkrl-gr\/upcomputer\b/g, replacement: "valthvn/helm" },
  // User-facing environment aliases. Internal symbol names (`UPCOMPUTER_*`) stay.
  {
    pattern:
      /\bUPCOMPUTER_(TELEMETRY_ENABLED|HOME|PORT|HOST|LAN|LOG_WS_EVENTS|CLERK_(?:PUBLISHABLE_KEY|JWT_TEMPLATE|CLI_OAUTH_CLIENT_ID|PASSKEY_RP_DOMAINS)|APPLE_TEAM_ID|MACOS_PROVISIONING_PROFILE|RELAY_URL|WEB_PUSH_VAPID_PUBLIC_KEY)\b/g,
    replacement: "HELM_$1",
  },
  // App identifiers, protocols, home directories.
  { pattern: /\bcomputer\.up\.upcomputer\b/g, replacement: "dev.valthvn.helm" },
  { pattern: /\bupcomputer-dev\b/g, replacement: "helm-dev" },
  { pattern: /\bupcomputer-preview\b/g, replacement: "helm-preview" },
  { pattern: /\bupcomputer:\/\//g, replacement: "helm://" },
  { pattern: /x-scheme-handler\/upcomputer/g, replacement: "x-scheme-handler/helm" },
  { pattern: /~\/\.upcomputer\b/g, replacement: "~/.helm" },
  { pattern: /\.upcomputer-local-test\b/g, replacement: ".helm-local-test" },
  { pattern: /\.upcomputer-demo\b/g, replacement: ".helm-demo" },
  // Home directory paths and tests; keep module suffixes (`.upcomputer.ts`) and
  // product flag fields (`product.upcomputer`) as upstream's identifiers.
  { pattern: /(?<!\w)\.upcomputer(?![\w.])/g, replacement: ".helm" },
];

const COPY_ROOTS = [
  "docs/user/",
  "apps/web/src/",
  "apps/web/index.html",
  "apps/desktop/src/",
  "apps/desktop/scripts/",
  "apps/server/src/",
  "packages/",
  // The mobile app, iOS and Android.
  "apps/mobile/src/",
  // Push notification and Live Activity text from the Connect relay. The rest
  // of infra/relay runs as upstream ships it.
  "infra/relay/src/agentActivity/",
] as const;

const COPY_EXTENSIONS = /\.(ts|tsx|mjs|cjs|js|html|md)$/;

/** The web, desktop and iPhone apps' UI translations (gt catalogs), in every language. */
const TRANSLATION_FILE = /^apps\/(web|desktop|mobile)\/src\/i18n\/translations\/[\w-]+\.json$/;

/**
 * User docs, on top of the copy rules: the home directory, the hosted app, the
 * `helm` command the desktop app installs, and T3 standing alone for the app.
 * Upstream's install scripts, package managers and release links need a manual
 * edit; check-branding does not catch those.
 */
const DOC_RULES: ReadonlyArray<CopyRule> = [
  REMOTE_COMMAND_RULE,
  {
    // T3 Chat is another product; its account link stays hidden in ours.
    pattern: /\bT3(?! Code\b| Connect\b| Chat\b)(?='s\b|-owned\b|-managed\b|\s|$)/g,
    replacement: "Helm",
  },
  { pattern: /~\/\.t3(?=[/\s`)]|$)/g, replacement: "~/.helm" },
  { pattern: /\bapp\.t3\.codes\b/g, replacement: "github.com/valthvn/helm" },
  { pattern: /`t3(?=[ `])/g, replacement: "`helm" },
  { pattern: /\$\(t3 /g, replacement: "$(helm " },
  { pattern: /\bnpx t3(?= )/g, replacement: "helm" },
  { pattern: /\*\*t3 command\*\*/g, replacement: "**helm command**" },
  // Commands at the start of a line, in code blocks.
  { pattern: /^(\s*(?:sudo )?)t3(?=\s|$)/g, replacement: "$1helm" },
  { pattern: /`up(?=[ `])/g, replacement: "`helm" },
  { pattern: /\$\(up /g, replacement: "$(helm " },
  { pattern: /^(\s*(?:sudo )?)up(?=\s|$)/g, replacement: "$1helm" },
];

const isDocFile = (path: string): boolean => path.endsWith(".md");

/**
 * Files whose T3 text is not ours to rebrand: the relay contract follows
 * upstream's relay, which Up.computer runs as is.
 */
const COPY_EXCLUDED = [
  /^packages\/contracts\/src\/relay\.ts$/,
  /\/fixtures\//,
  /\/node_modules\//,
] as const;

export function isCopyFile(path: string): boolean {
  if (TRANSLATION_FILE.test(path) || NATIVE_COPY_FILE.test(path)) return true;
  return (
    COPY_ROOTS.some((root) => path === root || path.startsWith(root)) &&
    COPY_EXTENSIONS.test(path) &&
    !COPY_EXCLUDED.some((pattern) => pattern.test(path))
  );
}

// Comments describe upstream code and stay as upstream wrote them, which also
// keeps them out of merge conflicts.
const COMMENT_LINE = /^\s*(\/\/|\/\*|\*)/;

/** Lines that carry protocol identity rather than copy. */
const KEEP_LINES: ReadonlyArray<{ readonly path: RegExp; readonly line: RegExp }> = [
  // Codex app-server `clientInfo`; the Codex replay fixtures pin it.
  {
    path: /^apps\/server\/src\/provider\/CodexProvider\.ts$/,
    line: /^const CODEX_CLIENT_NAME = "T3 Code";$/,
  },
  {
    path: /^apps\/server\/src\/orchestration-v2\/Adapters\/CodexAdapterV2\.test\.ts$/,
    line: /clientInfo: \{ name: "T3 Code"|userAgent: "T3 Code\//,
  },
  // `codex exec` sends the same name as its originator.
  {
    path: /^apps\/server\/src\/textGeneration\/CodexTextGeneration\.test\.ts$/,
    line: /requireOriginator: "T3 Code"/,
  },
  // Muse MSP `initialize` clientInfo, which the Muse replay fixtures pin, and
  // the replay helper that renames upstream's product in those fixtures.
  {
    path: /^packages\/provider-muse\/src\/server\/sdk\.ts$/,
    line: /clientInfo: \{ name: "t3_code", title: "T3 Code"/,
  },
  {
    path: /^apps\/server\/src\/orchestration-v2\/testkit\/ReplayRuntimeInstructions\.ts$/,
    line: /replaceAll\("T3 Code", UPCOMPUTER_PRODUCT_NAME\)/,
  },
  // Output of the ACP mock agent (apps/server/scripts), which is test data.
  {
    path: /^apps\/server\/src\/orchestration-v2\/Adapters\/AcpAdapterV2\.test\.ts$/,
    line: /snippet: "T3 Code page"/,
  },
  // Suite titles of upstream's `t3 up` tests; renaming them reflows the whole suite.
  {
    path: /^apps\/server\/src\/cli\/up(\.connect)?\.test\.ts$/,
    line: /^it\.layer\(.*\("t3 up", |^  "t3 up with /,
  },
  // A WSL distro has no `up` launcher; the hint names upstream's npm `t3` there.
  { path: /^apps\/desktop\/src\/wsl\/DesktopWslBackend\.ts$/, line: /npx t3@latest/ },
  // Comments in the shell script the SSH tunnel runs on the remote host.
  { path: /^packages\/ssh\/src\/tunnel\.ts$/, line: /^#/ },
  // The upstream recording's sender note, which the replay test rewrites to ours.
  {
    path: /^apps\/server\/src\/mcp\/OrchestratorMcpToolkit\.integration\.test\.ts$/,
    line: /^\s*(?:\.replaceAll\()?"\[T3 Code: the agent in T3 thread ",/,
  },
  // What the remote host's own `t3` binary prints in the tunnel tests; it is upstream's command there.
  { path: /^packages\/ssh\/src\/tunnel\.test\.ts$/, line: /"host t3 serve\\n"/ },
  {
    path: /^packages\/shared\/src\/t3McpToolPresentation\.test\.ts$/,
    line: /^\s*"T3 Code( delegate_task)? ?",$/,
  },
  // The normalized form of the test's "  T3   Code " vocabulary hint, not copy.
  {
    path: /^packages\/shared\/src\/speech\.test\.ts$/,
    line: /^\s*\{ term: "T3 Code", aliases: \[\] \},$/,
  },
  {
    path: /^packages\/shared\/src\/speech\.test\.ts$/,
    line: /^\s*expect\(resolved\.speechHints\)\.toEqual\(\["T3 Code"\]\);$/,
  },
  // Custom words the test dictates ("T 3 code") and passes as hints, not copy.
  {
    path: /^apps\/server\/src\/speech\/SpeechService\.test\.ts$/,
    line: /^\s*\{ term: "T3 Code", aliases: \[\] \},$|^\s*"Open T3 Code and VSCode\. |"Bob", "T3 Code"\]/,
  },
  // Feedback subjects match the agent-facing schema's `t3` command paths, not CLI copy.
  {
    path: /^apps\/server\/src\/feedback\/FeedbackReport\.ts$/,
    line: /^  "t3 [a-z0-9 -]+",$/,
  },
  {
    path: /^apps\/server\/src\/feedback\/FeedbackService\.test\.ts$/,
    line: /subject: "t3 thread show"/,
  },
  // The legacy UPCOMPUTER_ alias test must keep the old prefix.
  {
    path: /^packages\/shared\/src\/upcomputerEnv\.test\.ts$/,
    line: /UPCOMPUTER_/,
  },
  // User docs that state the fork's relationship to Up.computer and T3 Code, or
  // name upstream's npm package, keep those upstream names.
  {
    path: /^docs\/user\/faq\.md$/,
    line: /unofficial fork of \[Up\.computer\]|fork of the open-source \[T3 Code\]/,
  },
  {
    path: /^docs\/user\/updating\.md$/,
    line: /`npx t3` installs upstream T3 Code/,
  },
];

export function rebrandLine(line: string, path = ""): string {
  if (KEEP_LINES.some((keep) => keep.path.test(path) && keep.line.test(line))) return line;
  if (isDocFile(path)) {
    return [...DOC_RULES, ...COPY_RULES].reduce(
      (text, rule) => text.replace(rule.pattern, rule.replacement),
      line,
    );
  }
  if (COMMENT_LINE.test(line)) return line;
  return [
    ...COPY_RULES,
    ...(isCliFile(path)
      ? [CLI_PROSE_RULE, CLI_PRODUCT_RULE, CLI_ENV_ALIAS_RULE, CURRENT_CLI_ENV_ALIAS_RULE]
      : []),
    ...(isMobileFile(path) ? [MOBILE_PRODUCT_RULE, MOBILE_APP_ARGUMENT_RULE] : []),
  ].reduce((text, rule) => text.replace(rule.pattern, rule.replacement), line);
}

export function rebrandText(text: string, path = ""): string {
  return text
    .split("\n")
    .map((line) => rebrandLine(line, path))
    .join("\n");
}

export function listTrackedFiles(repoRoot: string): ReadonlyArray<string> {
  return NodeChildProcess.execFileSync("git", ["ls-files", "-z"], {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  })
    .split("\0")
    .filter((path) => path.length > 0);
}

/**
 * Every place that sets the Up.computer identity, with the text that must be
 * there and the upstream text that must not come back. docs/branding.md
 * explains each entry; `scripts/check-branding.ts` enforces them.
 */
export interface BrandingRegistryEntry {
  readonly path: string;
  readonly requires?: ReadonlyArray<string>;
  readonly forbids?: ReadonlyArray<string>;
}

export const BRANDING_REGISTRY: ReadonlyArray<BrandingRegistryEntry> = [
  // Identity values.
  {
    path: "packages/shared/src/upcomputerIdentity.ts",
    requires: [
      'UPCOMPUTER_PRODUCT_NAME = "Helm"',
      'UPCOMPUTER_APP_ID = "dev.valthvn.helm"',
      'UPCOMPUTER_DESKTOP_PRODUCT_NAME = "Helm (Alpha)"',
      'UPCOMPUTER_NIGHTLY_DESKTOP_PRODUCT_NAME = "Helm (Nightly)"',
      'UPCOMPUTER_USER_DATA_DIR_NAME = "Helm"',
      'UPCOMPUTER_DEVELOPMENT_USER_DATA_DIR_NAME = "Helm (Dev)"',
      'UPCOMPUTER_PROTOCOL_SCHEME = "helm"',
      'UPCOMPUTER_DEVELOPMENT_PROTOCOL_SCHEME = "helm-dev"',
      'UPCOMPUTER_EXECUTABLE_NAME = "helm"',
      'UPCOMPUTER_HOME_DIRECTORY_NAME = ".helm"',
      'UPCOMPUTER_UPDATE_REPOSITORY = "valthvn/helm"',
      'UPCOMPUTER_SITE_URL = "https://github.com/valthvn/helm"',
      'UPCOMPUTER_HOSTED_APP_URL = "https://github.com/valthvn/helm"',
      'UPCOMPUTER_SUPPORT_EMAIL = "support@valthvn.dev"',
      'UPCOMPUTER_LOCAL_TEST_APP_NAME = "Helm Local Test"',
      'UPCOMPUTER_LOCAL_TEST_APP_ID = "dev.valthvn.helm.localtest"',
      'UPCOMPUTER_LOCAL_TEST_HOME_DIRECTORY_NAME = ".helm-local-test"',
      'UPCOMPUTER_DEMO_APP_NAME = "Helm Demo"',
      'UPCOMPUTER_DEMO_APP_ID = "dev.valthvn.helm.demo"',
      'UPCOMPUTER_DEMO_HOME_DIRECTORY_NAME = ".helm-demo"',
    ],
  },
  { path: "apps/desktop/package.json", requires: ['"productName": "Helm (Alpha)"'] },
  {
    path: "apps/desktop/src/app/DesktopEnvironment.ts",
    requires: ["APP_BASE_NAME = UPCOMPUTER_PRODUCT_NAME", "UPCOMPUTER_APP_ID"],
    forbids: ['"com.t3tools.t3code', '"T3 Code"', '"Nightly" : "Beta"'],
  },
  {
    path: "apps/desktop/src/app/DesktopEarlyElectronStartup.ts",
    requires: ["UPCOMPUTER_APP_ID"],
    forbids: ["com.t3tools.T3Code", '"t3code"'],
  },
  {
    path: "apps/desktop/src/app/DesktopStatePaths.ts",
    requires: ["UPCOMPUTER_HOME_DIRECTORY_NAME"],
    forbids: ['".t3"'],
  },
  {
    path: "apps/desktop/src/app/DesktopUserData.ts",
    requires: ["UPCOMPUTER_USER_DATA_DIR_NAME", "UPCOMPUTER_DEVELOPMENT_USER_DATA_DIR_NAME"],
    forbids: ['"t3code-v2"', '"t3code-dev"', '"T3 Code (Alpha)"'],
  },
  {
    path: "apps/desktop/src/app/UpcomputerStartupEnvironment.ts",
    requires: ["applyUpcomputerEnvAliases(env)", "resolveUpcomputerLocalBuildIdentity"],
  },
  {
    path: "apps/desktop/src/main.ts",
    requires: ['import "./app/UpcomputerStartupEnvironmentEffect.ts";'],
  },
  {
    path: "apps/desktop/src/electron/ElectronProtocol.ts",
    requires: ["UPCOMPUTER_PROTOCOL_SCHEME", "UPCOMPUTER_DEVELOPMENT_PROTOCOL_SCHEME"],
    forbids: ['"t3code"', '"t3code-dev"'],
  },
  {
    path: "apps/desktop/src/app/DesktopAssets.ts",
    requires: ['"helm-windows.ico"', '"helm-blueprint-windows.ico"'],
    forbids: ['"t3-black-windows.ico"', '"upcomputer-windows.ico"'],
  },
  {
    path: "apps/desktop/scripts/electron-launcher.mjs",
    requires: [
      '"dev.valthvn.helm"',
      '["helm"]',
      '"Helm (Alpha)"',
      '"Helm (Dev)"',
      '"helm-macos-1024.png"',
      '"helm-blueprint-macos-1024.png"',
    ],
    forbids: ["com.t3tools", '["t3code"]', '"black-macos-1024.png"', "computer.up.upcomputer"],
  },
  {
    path: "scripts/build-desktop-artifact.ts",
    requires: [
      "DESKTOP_APP_ID = UPCOMPUTER_APP_ID",
      "resolveDesktopAppId(version)",
      '"Helm-${version}-${arch}.${ext}"',
      '"Helm-Nightly-${arch}.${ext}"',
      "name: UPCOMPUTER_EXECUTABLE_NAME",
      "executableName: UPCOMPUTER_EXECUTABLE_NAME",
      "protocols: resolveDesktopProtocols(version)",
      "hasMacPasskeySigningConfiguration(releaseEnv)",
      "applyUpcomputerEnvAliases(process.env)",
    ],
    forbids: ['"com.t3tools.t3code"', '"T3-Code-', 'schemes: ["t3code"', '"T3 Tools"'],
  },
  {
    path: "scripts/lib/brand-assets.ts",
    requires: [
      "assets/helm/helm-icon.svg",
      "assets/helm/helm-blueprint-icon.svg",
      "assets/prod/helm-macos-1024.png",
      "assets/dev/helm-blueprint-",
    ],
    forbids: [
      '"assets/prod/black-',
      '"assets/prod/t3-black-',
      '"assets/nightly/nightly-',
      '"assets/prod/upcomputer-',
    ],
  },
  {
    path: "scripts/resolve-nightly-release.ts",
    requires: ["${UPCOMPUTER_PRODUCT_NAME} ${CHANNEL_RELEASE_LABELS[channel]}"],
    forbids: ["`T3 Code ${"],
  },
  {
    path: "scripts/resolve-previous-release-tag.ts",
    requires: ["(core-)?v", 'namespace: corePrefix ? "core" : "official"'],
  },
  { path: "scripts/dev-runner.ts", requires: ["UPCOMPUTER_HOME_DIRECTORY_NAME"] },
  {
    path: "scripts/setup-worktree.ts",
    requires: ['NodePath.join(worktree, ".helm")'],
    forbids: ['NodePath.join(worktree, ".t3")'],
  },
  {
    path: "apps/server/package.json",
    requires: ['"url": "https://github.com/valthvn/helm"'],
    forbids: ["github.com/pingdotgg/t3code", "github.com/krl-gr/upcomputer"],
  },
  // Schemes, home, hosted URL and branch names shared by server and clients.
  {
    path: "apps/server/src/httpCors.ts",
    requires: ["UPCOMPUTER_PROTOCOL_SCHEME", "UPCOMPUTER_DEVELOPMENT_PROTOCOL_SCHEME"],
    forbids: ['"t3code://app"', '"t3code-dev://app"'],
  },
  {
    path: "apps/server/src/os-jank.ts",
    requires: ["UPCOMPUTER_HOME_DIRECTORY_NAME"],
    forbids: ['homedir(), ".t3")'],
  },
  {
    path: "packages/shared/src/devHome.ts",
    requires: ["UPCOMPUTER_HOME_DIRECTORY_NAME"],
    forbids: ['worktreePath, ".t3")'],
  },
  {
    path: "packages/shared/src/codexAuthHandoff.ts",
    requires: ["UPCOMPUTER_PROTOCOL_SCHEME"],
    forbids: ['"t3code:"', '"t3code-dev"'],
  },
  {
    path: "packages/shared/src/providerAuthReturnUrl.ts",
    requires: ["UPCOMPUTER_PROTOCOL_SCHEME"],
    forbids: ['"t3code:"', '"https://app.t3.codes"'],
  },
  {
    path: "packages/shared/src/connectAuth.ts",
    requires: ["DEFAULT_HOSTED_APP_URL = UPCOMPUTER_SITE_URL"],
    forbids: ["DEFAULT_HOSTED_APP_URL = UPCOMPUTER_HOSTED_APP_URL"],
  },
  {
    path: "packages/shared/src/cliRelease.ts",
    requires: ["CLI_RELEASE_REPOSITORY = UPCOMPUTER_UPDATE_REPOSITORY"],
  },
  {
    path: "packages/shared/src/upcomputerEnv.ts",
    requires: [
      'HELM_ENV_PREFIX = "HELM_"',
      'LEGACY_ENV_PREFIX = "UPCOMPUTER_"',
      "applyUpcomputerEnvAliases",
    ],
  },
  {
    path: "packages/shared/src/git.ts",
    requires: [
      'WORKTREE_BRANCH_PREFIX = "helm"',
      "(?:${WORKTREE_BRANCH_PREFIX}|upcomputer|t3code)",
    ],
    forbids: ['WORKTREE_BRANCH_PREFIX = "upcomputer"'],
  },
  {
    path: "packages/shared/src/paletteSearch.ts",
    requires: ["WORKTREE_BRANCH_PREFIX}|upcomputer|t3code"],
    forbids: ["WORKTREE_BRANCH_PREFIX|t3code"],
  },
  {
    path: "packages/contracts/src/settings.ts",
    requires: [
      'branchNamePrefix: TrimmedString.pipe(Schema.withDecodingDefault(Effect.succeed("helm")))',
    ],
    forbids: ['Effect.succeed("upcomputer")'],
  },
  {
    path: "apps/server/src/telemetry/AnalyticsService.ts",
    requires: ['Config.String("T3CODE_TELEMETRY_KEY")', 'Config.withDefault("")'],
    forbids: ["phc_uqRUAQavAKuUny7uFxm8tqr6nyVDpdoSARKsWNzs8wBx", "UPCOMPUTER_POSTHOG_PROJECT_KEY"],
  },
  // HELM_* environment aliases at the entry points.
  { path: "apps/server/src/bin.ts", requires: ["applyUpcomputerEnvAliases(process.env)"] },
  // The CLI's own name, which help and usage lines print; the desktop app installs it as `helm`.
  {
    path: "apps/server/src/binCli.ts",
    requires: [
      "applyUpcomputerEnvAliases(process.env)",
      'Command.make("helm", { ...sharedServerCommandFlags })',
      'commandPath: ["helm"]',
      'commandPath: ["helm", "connect"]',
    ],
    forbids: [
      'Command.make("t3", {',
      'Command.make("up", {',
      'commandPath: ["t3"',
      'commandPath: ["up"',
    ],
  },
  {
    path: "apps/server/src/cli/invocation.ts",
    requires: ['resolveCommandPath("helm")'],
    forbids: ['resolveCommandPath("t3")', 'resolveCommandPath("up")'],
  },
  {
    path: "apps/server/src/cli/up.ts",
    requires: ['Command.make("remote", {', 'command("remote")'],
    forbids: ['Command.make("up", {', 'command("up")'],
  },
  { path: "scripts/lib/public-config.ts", requires: ["applyUpcomputerEnvAliases("] },
  // Links that send users to a repository: stars, issues and help must reach ours.
  {
    path: "apps/web/src/components/GitHubStarPrompt.tsx",
    requires: ['REPOSITORY = "valthvn/helm"'],
    forbids: ["pingdotgg/t3code", "krl-gr/upcomputer"],
  },
  {
    path: "apps/web/src/lib/bootError.ts",
    requires: [
      "https://github.com/valthvn/helm/issues/new",
      'DOWNLOAD_URL = "https://github.com/valthvn/helm/releases/latest"',
      'FALLBACK_TRIAGE_COMMAND = "helm triage"',
    ],
    forbids: ["pingdotgg/t3code", "krl-gr/upcomputer", "t3.codes", "npx t3", "up.computer"],
  },
  {
    path: "apps/web/src/hooks/useStartTriage.ts",
    requires: ['TRIAGE_CLI_COMMAND = "helm triage"'],
  },
  {
    path: "apps/web/src/legalLinks.ts",
    requires: ["https://github.com/valthvn/helm/blob/main/docs/user/telemetry.md"],
    forbids: ["up.computer/privacy"],
  },
  {
    path: "apps/web/src/components/workflows/WorkflowRunsView.tsx",
    requires: ["https://github.com/valthvn/helm/blob/main/docs/user/workflows.md"],
    forbids: ["pingdotgg/t3code"],
  },
  {
    path: "apps/web/src/components/settings/sidebarRowPreviewThreads.ts",
    requires: [
      '"valthvn/helm"',
      "https://github.com/valthvn/helm/pull/",
      "https://github.com/valthvn/helm/issues/",
    ],
    forbids: ["pingdotgg/t3code"],
  },
  {
    path: "apps/server/src/cli/update.ts",
    requires: ["access to valthvn/helm."],
    forbids: ["pingdotgg/t3code"],
  },
  {
    path: "apps/server/src/persistence/Sqlite.ts",
    requires: [
      "Another Helm process, usually a running server",
      "Use the \\`helm\\` that matches the running server",
    ],
    forbids: ["Another Up.computer process", "Use the \\`t3\\` that matches"],
  },
  {
    path: "apps/server/src/preview/PreviewBrowserHost.ts",
    requires: [
      "`helm browser setup`",
      "HELM_SERVER_BROWSER_SANDBOX=0",
      "Manual: `HELM_SERVER_BROWSER_SANDBOX=0 helm serve`",
    ],
    forbids: ["T3CODE_SERVER_BROWSER_SANDBOX=0", "`t3 browser setup`", "Up.computer"],
  },
  {
    path: "docs/user/t3-connect-troubleshooting.md",
    requires: ["https://github.com/valthvn/helm/issues"],
    forbids: ["pingdotgg/t3code", "krl-gr/upcomputer"],
  },
  { path: "apps/server/src/policy/policyTemplates.ts", forbids: ["app.t3.codes"] },
  // Triage clones, searches and files issues in our repository at our release tags.
  {
    path: "apps/server/src/triage/TriageService.ts",
    requires: ['"https://github.com/valthvn/helm"', "`core-v${version}`"],
    forbids: ["app.t3.codes", "pingdotgg/t3code", "krl-gr/upcomputer"],
  },
  ...["apps/server/src/triage/triagePrompt.ts", ".github/triage/PLAYBOOK.md"].map((path) => ({
    path,
    requires: [
      "https://raw.githubusercontent.com/valthvn/helm/main/.github/triage/PLAYBOOK.md",
      "core-v",
      "repos/valthvn/helm --jq .node_id",
      "https://github.com/valthvn/helm/issues/new?template=via-triage.yml",
    ],
    forbids: ["pingdotgg/t3code", "app.t3.codes", "npx t3", "krl-gr/upcomputer"],
  })),
  {
    path: ".github/ISSUE_TEMPLATE/via-triage.yml",
    requires: ["helm triage"],
    forbids: ["t3 triage in"],
  },
  {
    path: "apps/server/src/cloud/servicePreflight.ts",
    requires: ["update the Helm desktop app", "helm service install"],
    forbids: ["t3.codes/install.sh", "~/.local/bin/t3", "~/.local/bin/up", "Up.computer"],
  },
  {
    path: "packages/contracts/src/environmentHttp.ts",
    requires: ["https://github.com/valthvn/helm/blob/main/docs/user/t3-connect-troubleshooting.md"],
    forbids: ["github.com/pingdotgg/t3code", "github.com/krl-gr/upcomputer"],
  },
  // Web shell.
  {
    path: "apps/web/src/branding.ts",
    requires: ["UPCOMPUTER_PRODUCT_NAME"],
    forbids: ['"Dev" : "Beta"'],
  },
  { path: "apps/web/index.html", requires: ["<title>Helm (Alpha)</title>"] },
  {
    path: "apps/web/public/manifest.webmanifest",
    requires: ['"name": "Helm"', '"short_name": "Helm"'],
  },
  {
    path: "apps/web/src/components/T3Wordmark.tsx",
    requires: ['href="/apple-touch-icon.png"'],
  },
  { path: "apps/web/src/components/sidebar/SidebarChrome.tsx", requires: ["{APP_BASE_NAME}"] },
  { path: "apps/web/src/components/onboarding/WelcomePage.tsx", requires: ["{APP_BASE_NAME}"] },
  {
    path: "apps/web/src/components/desktopUpdate.logic.ts",
    requires: ["UPCOMPUTER_UPDATE_REPOSITORY", '"core-v"'],
    forbids: ["pingdotgg/t3code"],
  },
  // Packaging artwork and copy outside the codemod's scope.
  {
    path: "apps/desktop/resources/dmg/dmg-background-latest.svg",
    requires: ["Helm"],
    forbids: ["T3 Code", "Up.computer"],
  },
  {
    path: "apps/desktop/resources/dmg/dmg-background-nightly.svg",
    requires: ["Helm"],
    forbids: ["T3 Code", "Up.computer"],
  },
  { path: ".gitignore", requires: [".helm"] },
  {
    path: ".env.example",
    requires: [
      "HELM_CLERK_PUBLISHABLE_KEY",
      "HELM_RELAY_URL",
      "# HELM_HOSTED_APP_URL=https://github.com/valthvn/helm",
    ],
    forbids: ["relay.t3.codes", "T3CODE_CLERK_PUBLISHABLE_KEY=pk_", "UPCOMPUTER_HOSTED_APP_URL"],
  },
  {
    path: "apps/web/vercel.ts",
    requires: [
      '"helm.valthvn.dev"',
      '"https://latest.helm.valthvn.dev"',
      '"https://nightly.helm.valthvn.dev"',
    ],
    forbids: ["t3.codes", "app.up.computer"],
  },
  // Prompt links open the Helm desktop app and the hosted app at github.com/valthvn/helm.
  {
    path: "packages/shared/src/promptLinks.ts",
    requires: ["UPCOMPUTER_PROTOCOL_SCHEME", "UPCOMPUTER_HOSTED_APP_URL"],
    forbids: ["/^t3code", 'scheme = "t3code"', "DEFAULT_HOSTED_APP_URL"],
  },
  {
    path: "apps/web/src/components/promptLinks/HostedPromptLinkLanding.tsx",
    forbids: ["t3.codes"],
  },
  // Push notifications outside the codemod's scope.
  {
    path: "apps/web/public/push-sw.js",
    requires: ['? data.title : "Helm";'],
    forbids: ['"Up.computer"'],
  },
  // The mobile app: identity in its own config layer, artwork and the thread-link host.
  {
    path: "apps/mobile/app.config.ts",
    requires: ["export default applyUpcomputerAppConfig(config, APP_VARIANT, repoEnv);"],
    forbids: ["assets/upcomputer/", "computer.up.upcomputer", "Up.computer"],
  },
  {
    path: "apps/mobile/app.config.upcomputer.ts",
    requires: [
      'UPCOMPUTER_MOBILE_BUNDLE_IDENTIFIER = "dev.valthvn.helm.mobile"',
      '"./assets/helm/android-icon-foreground.png"',
      '"./assets/helm/android-icon-monochrome.png"',
      '"./assets/helm/android-notification-icon.png"',
      '"./assets/helm/android-icon-background-dev.png"',
      '"./assets/helm/android-icon-background-preview.png"',
      '"./assets/helm/android-icon-background.png"',
      '"./assets/helm/android-splash-icon-dev.png"',
      '"./assets/helm/android-splash-icon-preview.png"',
      '"./assets/helm/android-splash-icon.png"',
      "Allow Helm to access your Face ID biometric data.",
    ],
    forbids: [
      "computer.up.upcomputer",
      "assets/upcomputer/",
      "Allow Up.computer",
      "assets/prod/upcomputer",
    ],
  },
  {
    path: "apps/mobile/src/features/agent-awareness/capabilities.ts",
    requires: ["agentAwarenessPushEnabled !== false"],
  },
  {
    path: "apps/mobile/src/components/T3Wordmark.tsx",
    requires: ['accessibilityLabel="Helm"'],
    forbids: ["M33.4509", "M12 0a12", "UPCOMPUTER_MARK_PATH"],
  },
  {
    path: "apps/mobile/modules/t3-agent-notifications/android/src/main/res/drawable/agent_activity_mark.xml",
    requires: ["Helm"],
    forbids: ["M33.4509", "Up.computer"],
  },
  {
    path: "apps/mobile/src/components/brandAssets.ts",
    requires: ["assets/dev/helm-blueprint-ios-1024.png", "assets/prod/helm-ios-1024.png"],
    forbids: ["black-ios-1024", "nightly-ios", "upcomputer-"],
  },
  {
    path: "apps/mobile/src/components/CompactBrandTitle.tsx",
    requires: ['const WORDMARK_SUFFIX = "Helm";'],
    forbids: ['const WORDMARK_SUFFIX = "Up.computer";'],
  },
  {
    path: "apps/mobile/plugins/withWidgetLogoAsset.cjs",
    requires: ['"HelmMark.svg"'],
    forbids: ["UpcomputerMark.svg"],
  },
  {
    path: "apps/mobile/package.json",
    requires: ["--scheme helm-dev", "--scheme helm-preview", "--scheme helm"],
    forbids: ["upcomputer"],
  },
  {
    path: "apps/mobile/README.md",
    requires: [
      "# Helm Mobile",
      "not published to the App Store or Google Play yet",
      "~/.cache/helm/native-clients/artifacts",
    ],
    forbids: [
      "# T3 Code Mobile",
      "To install the released app from the App Store",
      "~/.cache/t3code",
    ],
  },
  {
    path: "apps/mobile/modules/t3-native-controls/android/src/main/java/expo/modules/t3nativecontrols/T3NativeControlsModule.kt",
    requires: ['"${Environment.DIRECTORY_PICTURES}/Helm"'],
    forbids: ["Pictures/T3 Code"],
  },
  {
    path: "apps/mobile/modules/t3-native-controls/ios/T3NativeControlsModule.swift",
    requires: ['"Allow Helm to add photos in Settings."'],
    forbids: ['"Allow Up.computer to add photos'],
  },
  {
    path: "apps/mobile/modules/t3-native-controls/ios/T3NativeImageViewer.swift",
    requires: ['"Allow Helm to add photos in Settings."'],
    forbids: ['"Allow Up.computer to add photos'],
  },
  {
    path: "scripts/mobile-behavior/device.ts",
    requires: ['APP_ID = "dev.valthvn.helm.mobile.dev"', 'SCHEME = "helm-dev"'],
    forbids: ["computer.up.upcomputer", "upcomputer-dev"],
  },
  {
    path: "scripts/mobile-behavior/run.ts",
    requires: ["Drives the Helm iOS dev client"],
    forbids: ["Drives the T3 Code iOS dev client"],
  },
  {
    path: "scripts/mobile-native-client.ts",
    requires: [
      'const bundleId = "dev.valthvn.helm.mobile.dev";',
      'ios: "HelmDev.app"',
      'path.join(mobile, "ios/HelmDev.xcworkspace")',
      '"valthvn/helm"',
      '".cache/helm/native-clients/artifacts"',
      '".cache/helm/native-clients"',
    ],
    forbids: [
      "com.t3tools.t3code.dev",
      "T3CodeDev",
      '"pingdotgg/t3code"',
      '".cache/t3code/',
      "t3code-dev://",
    ],
  },
  {
    path: "scripts/mobile-showcase.ts",
    requires: [
      'const ANDROID_PACKAGE = "dev.valthvn.helm.mobile";',
      'const APP_SCHEME = "helm";',
      "/Debug-iphonesimulator/Helm.app",
      'NodePath.join(MOBILE_ROOT, "ios/Helm.xcworkspace")',
    ],
    forbids: ["com.t3tools.t3code", "t3code-dev", "T3Code.app", "T3Code.xcworkspace"],
  },
  {
    path: "scripts/mobile-showcase-environment.ts",
    requires: [
      'title: "Helm"',
      'repositoryUrl: "https://github.com/valthvn/helm.git"',
      'id: "helm"',
    ],
    forbids: ["pingdotgg/t3code", "T3 Code", "Up.computer"],
  },
  {
    path: "scripts/mobile-e2e/device.ts",
    requires: ['BUNDLE_ID = "dev.valthvn.helm.mobile.dev"', "helm-dev://expo-development-client/"],
    forbids: ["com.t3tools.t3code.dev", "t3code-dev://"],
  },
  {
    path: "scripts/e2e.config.ts",
    requires: ['"../.helm/scenarios"', 'bundleId: "dev.valthvn.helm.mobile.dev"'],
    forbids: ["../.t3/scenarios", "com.t3tools.t3code.dev"],
  },
  {
    path: "scripts/scenarios/t3-mobile.ts",
    requires: [
      'APP_ID = "dev.valthvn.helm.mobile.dev"',
      'SCHEME = "helm-dev"',
      '".cache/helm/native-clients/artifacts/ios/development"',
      '"HelmDev.app"',
    ],
    forbids: ["com.t3tools.t3code.dev", "t3code-dev", ".cache/t3code", "T3CodeDev.app"],
  },
  {
    path: "scripts/scenarios/start-app.ts",
    requires: ['"--scheme", "helm-dev"'],
    forbids: ['"--scheme", "t3code-dev"'],
  },
  {
    path: "scripts/npm-launcher/t3.mjs",
    requires: [
      '"https://github.com/valthvn/helm/releases/download"',
      "no Helm CLI build is available",
      "could not run Helm",
    ],
    forbids: ["pingdotgg/t3code", "Up.computer", "T3 Code"],
  },
  {
    path: "scripts/build-npm-launcher.ts",
    requires: ["Helm CLI. Downloads the self-contained executable"],
    forbids: ["pingdotgg/t3code", "Up.computer", "T3 Code"],
  },
  {
    path: "scripts/generate-release-notes.ts",
    requires: ["for the Helm update popover"],
    forbids: ["T3 Code", "Up.computer"],
  },
  {
    path: "scripts/notify-discord-release.ts",
    requires: ["A new Helm prerelease", "Post a Helm release announcement to Discord."],
    forbids: ["T3 Code", "Up.computer", "pingdotgg/t3code"],
  },
  {
    path: "apps/desktop/gnome-extension/metadata.json",
    requires: [
      '"name": "Helm SnapShots"',
      '"description": "Allows Helm to capture the focused window',
      '"url": "https://github.com/valthvn/helm"',
    ],
    forbids: ["T3 Code", "Up.computer", "pingdotgg/t3code"],
  },
  {
    path: "apps/desktop/gnome-extension/captureService.js",
    requires: [
      '"dev.valthvn.helm.SnapShot"',
      '"dev.valthvn.helm.Development.SnapShot"',
      '"Only Helm may request a snapshot."',
    ],
    forbids: ["T3 Code", "Up.computer", "com.t3tools.T3Code"],
  },
  {
    path: "apps/desktop/gnome-extension/captureFeedback.js",
    requires: ["Helm's window is not available for activation."],
    forbids: ["T3 Code", "Up.computer"],
  },
  {
    path: "apps/desktop/gnome-extension/extension.js",
    requires: ["Helm capture preview unavailable"],
    forbids: ["T3 Code", "Up.computer"],
  },
  {
    path: "apps/server/README.md",
    requires: [
      "# Server",
      "Node.js WebSocket server for the Helm app",
      "upstream Up.computer",
      "`HELM_*` aliases",
    ],
    forbids: ["# T3 Code Server"],
  },
  {
    path: "infra/relay/README.md",
    requires: ["# Helm Connect Relay", "Helm does not deploy a relay yet"],
    forbids: ["# UpComputer Connect Relay"],
  },
  {
    path: "scripts/mobile-behavior/README.md",
    requires: ["Live Activities and notification taps (they need a Helm Connect relay"],
    forbids: ["T3 Code", "Up.computer"],
  },
  {
    path: "apps/mobile/src/features/settings/lib/legal-document-url.ts",
    forbids: ['"https://t3.codes"'],
  },
  {
    path: "apps/mobile/modules/t3-composer-editor/ios/T3ComposerEditorModule.swift",
    forbids: ["app.t3.codes"],
  },
  {
    path: "apps/mobile/modules/t3-composer-editor/android/src/main/java/expo/modules/t3composereditor/T3ComposerEditorModule.kt",
    forbids: ["app.t3.codes"],
  },
  // Release and Connect workflows.
  {
    path: ".github/workflows/release.yml",
    requires: ['echo "tag=core-v$version"', "--filter=@t3tools/scripts..."],
    forbids: ["blacksmith-", "app.t3.codes"],
  },
  {
    path: ".github/workflows/deploy-relay.yml",
    requires: ["vars.RELAY_DOMAIN != ''", "name: Deploy UpComputer Connect relay"],
    forbids: ["runs-on: blacksmith-"],
  },
  // Upstream workflows and AUR packaging are intentionally untouched until Helm
  // has its own release/relay setup. These pins make any accidental half-rebrand
  // visible instead of letting the check treat the stale upstream names as ours.
  {
    path: ".github/workflows/helm-ci.yml",
    requires: ["name: Helm CI"],
    forbids: ["name: CI"],
  },
  {
    path: ".github/workflows/publish-aur.yml",
    requires: ["# Disabled for Helm: upstream Up.computer workflow"],
  },
  {
    path: "packaging/aur/README.md",
    requires: ["Helm status:", "t3code-bin", "upstream Up.computer/T3 Code values"],
  },
  {
    path: "packaging/aur/t3code-bin/PKGBUILD",
    requires: ["pkgname=t3code-bin", "url='https://github.com/pingdotgg/t3code'"],
  },
  {
    path: "packaging/aur/scripts/release.sh",
    requires: ["repo='pingdotgg/t3code'", "pkgname='t3code-bin'"],
  },
  // The marketing site is branded by hand (its Astro pages are outside the copy
  // pass); these pins keep its site identity, release feed and icons on Helm.
  {
    path: "apps/marketing/src/lib/site.ts",
    requires: [
      'GITHUB_REPOSITORY_URL = "https://github.com/valthvn/helm"',
      'name: "Helm"',
      "url: `${SITE_URL}/`",
    ],
    forbids: ["Up.computer", "krl-gr/upcomputer", "up.computer"],
  },
  {
    path: "apps/marketing/src/lib/releases.ts",
    requires: ['REPO = "valthvn/helm"', "`Helm-${suffix}`", "`Helm-${RELEASE_VERSION}-${suffix}`"],
    forbids: ["Up.computer", "krl-gr/upcomputer"],
  },
  {
    path: "apps/marketing/src/lib/blog.ts",
    requires: ['SITE_URL = "https://helm.valthvn.dev"'],
    forbids: ["up.computer"],
  },
  {
    path: "apps/marketing/astro.config.mjs",
    requires: ['allowedHosts: ["helm.valthvn.dev"]'],
    forbids: ["up.computer"],
  },
  {
    path: "apps/marketing/public/robots.txt",
    requires: ["Sitemap: https://helm.valthvn.dev/sitemap.xml"],
    forbids: ["up.computer"],
  },
  {
    path: "apps/marketing/src/layouts/Layout.astro",
    requires: [
      'og:site_name" content="Helm"',
      'aria-label="Helm home"',
      "Helm. Unofficial fork of Up.computer.",
    ],
    forbids: [
      'aria-label="Up.computer home"',
      'content="Up.computer"',
      "© {new Date().getFullYear()} Up.computer",
    ],
  },
];
