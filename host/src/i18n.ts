import { ref } from "vue";
import type { App } from "vue";
import { common } from "./locales/common";
import { menu } from "./locales/menu";
import { shell } from "./locales/shell";
import { chip } from "./locales/chip";
import { hex } from "./locales/hex";
import { activity } from "./locales/activity";
import { dialogs } from "./locales/dialogs";
import { project } from "./locales/project";
import { tools } from "./locales/tools";
import { app } from "./locales/app";

export type Locale = "en" | "zh-CN";

export const LOCALES: ReadonlyArray<{ id: Locale; label: string }> = [
  { id: "en", label: "English" },
  { id: "zh-CN", label: "简体中文" },
];

/** A namespace contributes the same key set to every locale. */
export interface Namespace {
  en: Record<string, string>;
  "zh-CN": Record<string, string>;
}

const namespaces: Namespace[] = [
  common,
  menu,
  shell,
  chip,
  hex,
  activity,
  dialogs,
  project,
  tools,
  app,
];

function merge(id: Locale): Record<string, string> {
  return Object.assign({}, ...namespaces.map((entry) => entry[id]));
}

const tables: Record<Locale, Record<string, string>> = {
  en: merge("en"),
  "zh-CN": merge("zh-CN"),
};

function detect(): Locale {
  const tag = navigator.language?.toLowerCase() ?? "en";
  return tag.startsWith("zh") ? "zh-CN" : "en";
}

export const locale = ref<Locale>(detect());

export function setLocale(next: Locale) {
  locale.value = next;
  document.documentElement.lang = next;
}

/**
 * Looks up `key` for the active locale, falling back to English and finally to
 * the key itself so a missing entry is visible rather than silently blank.
 * Placeholders are written as `{name}` in the message.
 */
/** Raw catalog lookup for a locale (no placeholder substitution). */
export function messageFor(id: Locale, key: string): string | undefined {
  return tables[id][key];
}

export function t(
  key: string,
  params?: Record<string, string | number>,
): string {
  const text = tables[locale.value][key] ?? tables.en[key] ?? key;
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

/** Chooses between a singular and a plural message; Chinese uses one form. */
export function tn(
  key: string,
  count: number,
  params?: Record<string, string | number>,
): string {
  const suffix = locale.value === "en" && count !== 1 ? ".plural" : "";
  const resolved = `${key}${suffix}`;
  const merged = { count, ...params };
  return tables[locale.value][resolved] === undefined && suffix
    ? t(key, merged)
    : t(resolved, merged);
}

export const i18n = {
  install(app: App) {
    app.config.globalProperties.$t = t;
    app.config.globalProperties.$tn = tn;
  },
};

declare module "vue" {
  interface ComponentCustomProperties {
    $t: typeof t;
    $tn: typeof tn;
  }
}

/**
 * Keys that exist in English but not in another locale. `.plural` variants are
 * English-only by design and are not reported.
 */
export function missingKeys(id: Locale): string[] {
  return Object.keys(tables.en).filter(
    (key) => !key.endsWith(".plural") && !(key in tables[id]),
  );
}

if (import.meta.env.DEV)
  for (const { id } of LOCALES) {
    const missing = missingKeys(id);
    if (missing.length)
      console.warn(`i18n: ${id} is missing ${missing.length} keys`, missing);
    const extra = Object.keys(tables[id]).filter((key) => !(key in tables.en));
    if (extra.length)
      console.warn(`i18n: ${id} has ${extra.length} keys English lacks`, extra);
  }
