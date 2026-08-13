import { messageFor, t } from "./i18n";
import type { ProjectState } from "./types";

/** True when the project still uses the default unsaved placeholder name. */
export function isUntitledProject(project: Pick<ProjectState, "name" | "path">): boolean {
  if (project.path) return false;
  const name = project.name.trim();
  if (!name) return true;
  return (
    name === messageFor("en", "app.project.untitled") ||
    name === messageFor("zh-CN", "app.project.untitled")
  );
}

/** Localized title for chrome, logs, and dialogs. */
export function projectDisplayName(
  project: Pick<ProjectState, "name" | "path">,
): string {
  return isUntitledProject(project) ? t("app.project.untitled") : project.name;
}
