import { DEFAULT_HOSTED_APP_URL } from "./connectAuth.ts";
import { isLoopbackHost } from "./preview.ts";
import { stripUrlBasePath } from "./url.ts";
import {
  UPCOMPUTER_DEVELOPMENT_PROTOCOL_SCHEME,
  UPCOMPUTER_PROTOCOL_SCHEME,
} from "./upcomputerIdentity.ts";

/** Only return to a local client or the hosted client, never an arbitrary OAuth-supplied URL. */
export function providerAuthReturnUrl(value: string | undefined): string | undefined {
  if (!value) return undefined;
  try {
    const url = new URL(value);
    const desktop =
      [`${UPCOMPUTER_PROTOCOL_SCHEME}:`, `${UPCOMPUTER_DEVELOPMENT_PROTOCOL_SCHEME}:`].includes(
        url.protocol,
      ) && url.host === "app";
    const loopback = ["http:", "https:"].includes(url.protocol) && isLoopbackHost(url.hostname);
    const hosted =
      ["http:", "https:"].includes(url.protocol) &&
      url.origin === new URL(DEFAULT_HOSTED_APP_URL).origin;
    const appPathname =
      desktop || loopback
        ? url.pathname
        : hosted
          ? stripUrlBasePath(url.pathname, DEFAULT_HOSTED_APP_URL)
          : null;
    if (
      url.username ||
      url.password ||
      appPathname === null ||
      (appPathname !== "/welcome" &&
        appPathname !== "/settings" &&
        !appPathname.startsWith("/settings/"))
    )
      return undefined;
    for (const key of Array.from(url.searchParams.keys())) {
      if (
        appPathname === "/welcome" ||
        !["machine", "project", "checkout", "environmentId", "instanceId"].includes(key)
      ) {
        url.searchParams.delete(key);
      }
    }
    if (appPathname !== "/welcome" || !/^#agents:[\w-]+$/u.test(url.hash)) url.hash = "";
    return url.toString();
  } catch {
    return undefined;
  }
}
