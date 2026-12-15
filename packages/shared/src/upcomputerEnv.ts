/**
 * Helm documents its environment variables as `HELM_*`, while the code keeps
 * upstream's `T3CODE_*` names. Entry points call this before anything reads the
 * environment: every `HELM_<NAME>` is copied to `T3CODE_<NAME>` and wins; the
 * legacy `UPCOMPUTER_<NAME>` alias still works when no `HELM_<NAME>` is set.
 */
const HELM_ENV_PREFIX = "HELM_";
const LEGACY_ENV_PREFIX = "UPCOMPUTER_";
const T3CODE_ENV_PREFIX = "T3CODE_";

export function applyUpcomputerEnvAliases<Env extends Record<string, string | undefined>>(
  env: Env,
): Env {
  const target = env as Record<string, string | undefined>;
  const helmNames = new Set<string>();
  for (const [name, value] of Object.entries(env)) {
    if (!name.startsWith(HELM_ENV_PREFIX) || value === undefined) continue;
    helmNames.add(name);
    target[`${T3CODE_ENV_PREFIX}${name.slice(HELM_ENV_PREFIX.length)}`] = value;
  }
  for (const [name, value] of Object.entries(env)) {
    if (!name.startsWith(LEGACY_ENV_PREFIX) || value === undefined) continue;
    const suffix = name.slice(LEGACY_ENV_PREFIX.length);
    if (helmNames.has(`${HELM_ENV_PREFIX}${suffix}`)) continue;
    target[`${T3CODE_ENV_PREFIX}${suffix}`] = value;
  }
  return env;
}
