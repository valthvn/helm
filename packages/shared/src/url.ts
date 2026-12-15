// `URL.parse` and `URL.canParse` are missing before Safari 17/18, and client code ships unpolyfilled.
export function parseUrl(value: string, base?: string): URL | null {
  try {
    return new URL(value, base);
  } catch {
    return null;
  }
}

/** Resolves an app path under a base URL, keeping any base path it carries. */
export function appendUrlPath(base: string, path: string): URL {
  const url = new URL(base);
  const basePath = url.pathname.replace(/\/+$/u, "");
  url.pathname = `${basePath}/${path.replace(/^\/+/u, "")}`;
  url.search = "";
  url.hash = "";
  return url;
}

/** The app path under a base URL's path, or null when the pathname is outside that base. */
export function stripUrlBasePath(pathname: string, base: string): string | null {
  let basePath: string;
  try {
    basePath = new URL(base).pathname.replace(/\/+$/u, "");
  } catch {
    return null;
  }
  if (basePath === "") return pathname;
  if (pathname === basePath) return "/";
  return pathname.startsWith(`${basePath}/`) ? pathname.slice(basePath.length) : null;
}
