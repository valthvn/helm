import gtConfig from "../../gt.config.json";

export const DEFAULT_LOCALE = gtConfig.defaultLocale;
// English stays the source text; French is offered first in the language picker.
export const SUPPORTED_LOCALES: ReadonlyArray<string> = Array.from(
  new Set(["fr", DEFAULT_LOCALE, ...gtConfig.locales]),
);
