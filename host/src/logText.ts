import { messageFor, t, tn } from "./i18n";
import { localizeResultMessage, stageLabel } from "./pipelineI18n";
import type { LocString } from "./types";

/** Build a catalog-backed log fragment (resolved when the log is rendered). */
export function locKey(
  key: string,
  params?: Record<string, string | number>,
): LocString {
  return params ? { key, params } : { key };
}

/** Pipeline stage source (English backend label / id). */
export function locStage(source: string): LocString {
  return { kind: "stage", source };
}

/** Backend result/status source string. */
export function locResult(source: string): LocString {
  return { kind: "result", source };
}

export function formatDuration(ms: number): string {
  const totalSec = Math.max(0, ms) / 1000;
  if (totalSec < 60)
    return t("app.duration.seconds", { value: totalSec.toFixed(1) });
  const minutes = Math.floor(totalSec / 60);
  const seconds = (totalSec - minutes * 60).toFixed(1);
  return t("app.duration.minutes", { minutes, seconds });
}

/** Resolve a progress/status source that may be a catalog key or pipeline label. */
export function displayProgressText(text: string): string {
  if (!text) return text;
  if (text.includes(".")) {
    const translated = t(text);
    if (translated !== text) return translated;
  }
  const staged = stageLabel(text);
  if (staged !== text) return staged;
  return localizeResultMessage(text);
}

/**
 * Resolve a stored log fragment for the active locale. Plain strings are
 * treated as legacy/raw text, with a best-effort remap through stage/result
 * catalogs so older Chinese entries can flip when the UI language changes.
 */
export function resolveLogText(value: LocString): string {
  if (typeof value === "string") return displayProgressText(value);
  if ("kind" in value) {
    return value.kind === "stage"
      ? stageLabel(value.source)
      : localizeResultMessage(value.source);
  }
  const params: Record<string, string | number> = { ...value.params };
  if (typeof params.durationMs === "number") {
    params.duration = formatDuration(params.durationMs);
    delete params.durationMs;
  }
  if (typeof params.alignKind === "string") {
    params.kind = t(`project.align.${params.alignKind}`);
    delete params.alignKind;
  }
  if (typeof params.operationId === "string") {
    params.operation = t(`app.operation.${params.operationId}`);
    delete params.operationId;
  }
  if (typeof params.name === "string") {
    const name = params.name.trim();
    if (
      !name ||
      name === messageFor("en", "app.project.untitled") ||
      name === messageFor("zh-CN", "app.project.untitled")
    ) {
      params.name = t("app.project.untitled");
    }
  }
  if (typeof params.count === "number")
    return tn(value.key, params.count, params);
  return t(value.key, params);
}
