import { messageFor, t, type Locale } from "./i18n";

/**
 * Backend pipeline labels are English. Map them (and previously localized
 * UI strings) onto catalog keys so the active locale can be applied at
 * display time — including after the user switches language.
 */
const PIPELINE_STAGES: Record<string, string> = {
  "Preflight safety checks": "app.pipeline.preflight",
  "Scan NAND bad blocks": "app.pipeline.badBlockScan",
  "Read flash to image": "app.pipeline.read",
  "Read flash into buffer": "app.pipeline.read",
  "Erase destination blocks": "app.pipeline.erase",
  "Erase entire chip": "app.pipeline.eraseWholeChip",
  "Erasing destination blocks": "app.pipeline.erase",
  "Erased destination blocks": "app.pipeline.erase",
  "Blank-check erased blocks": "app.pipeline.blankCheckErased",
  "Blank-check selected range": "app.pipeline.blankCheckRange",
  "Blank-check entire chip": "app.pipeline.blankCheckChip",
  "Program image": "app.pipeline.program",
  "Program flash": "app.pipeline.program",
  "erase-chip": "app.pipeline.eraseWholeChip",
  "blank-check-chip": "app.pipeline.blankCheckChip",
  "Verify programmed data": "app.pipeline.verifyProgrammed",
  "Verify image": "app.pipeline.verify",
  "Verify flash": "app.pipeline.verify",
  "Release target and finalize report": "app.pipeline.finalize",
  Erase: "app.pipeline.erase",
  Program: "app.pipeline.program",
  Verify: "app.pipeline.verify",
  "Blank check": "app.pipeline.blankCheckErased",
  Read: "app.pipeline.read",
  preflight: "app.pipeline.preflight",
  erase: "app.pipeline.erase",
  program: "app.pipeline.program",
  verify: "app.pipeline.verify",
  finalize: "app.pipeline.finalize",
  "blank-check": "app.pipeline.blankCheckErased",
  "bad-block-scan": "app.pipeline.badBlockScan",
  read: "app.pipeline.read",
};

const PIPELINE_ACTIONS: Record<string, string> = {
  Erase: "app.pipeline.eraseFile",
  "Blank-check": "app.pipeline.blankCheckFile",
  Program: "app.pipeline.programFile",
  Verify: "app.pipeline.verifyFile",
};

const RESULT_MESSAGES: Record<string, string> = {
  "Flash image was read successfully": "app.result.readOk",
  "Image was programmed successfully and all requested checks passed":
    "app.result.programOk",
  "Flash contents match the selected image": "app.result.verifyOk",
  "Selected flash range was erased and checked": "app.result.eraseOk",
  "Selected flash range is blank": "app.result.blankOk",
  "Project completed successfully": "app.result.projectOk",
};

const LOCALES: Locale[] = ["en", "zh-CN"];

let reverseStages: Record<string, string> | null = null;
let reverseResults: Record<string, string> | null = null;

function buildReverse(keys: Iterable<string>): Record<string, string> {
  const map: Record<string, string> = {};
  for (const key of keys) {
    for (const id of LOCALES) {
      const text = messageFor(id, key);
      if (text) map[text] = key;
    }
  }
  return map;
}

function stageReverse(): Record<string, string> {
  if (!reverseStages) {
    reverseStages = buildReverse(new Set(Object.values(PIPELINE_STAGES)));
  }
  return reverseStages;
}

function resultReverse(): Record<string, string> {
  if (!reverseResults) {
    reverseResults = buildReverse(new Set(Object.values(RESULT_MESSAGES)));
  }
  return reverseResults;
}

function resolveStageKey(label: string): string | undefined {
  return PIPELINE_STAGES[label] ?? stageReverse()[label];
}

/** Localize a pipeline stage id/label for the active UI language. */
export function stageLabel(label: string): string {
  const exact = resolveStageKey(label);
  if (exact) return t(exact);
  const space = label.indexOf(" ");
  if (space > 0) {
    const head = label.slice(0, space);
    const action = PIPELINE_ACTIONS[head];
    if (action) return t(action, { file: label.slice(space + 1) });
    /* Previously localized "<action> <file>" — recover the action key. */
    for (const [english, key] of Object.entries(PIPELINE_ACTIONS)) {
      for (const id of LOCALES) {
        const template = messageFor(id, key);
        if (!template?.includes("{file}")) continue;
        const [prefix, suffix] = template.split("{file}");
        if (
          label.startsWith(prefix) &&
          label.endsWith(suffix) &&
          label.length >= prefix.length + suffix.length
        ) {
          const file = label.slice(prefix.length, label.length - suffix.length);
          return t(key, { file });
        }
      }
      if (head === english) return t(key, { file: label.slice(space + 1) });
    }
  }
  return label;
}

/** Localize a closed-set backend success/status string. */
export function localizeResultMessage(message: string): string {
  const key = RESULT_MESSAGES[message] ?? resultReverse()[message];
  return key ? t(key) : message;
}

/** Localize plan warnings emitted by the Rust/JS planners. */
export function localizePlanWarning(warning: string): string {
  let match = warning.match(
    /^Full-chip erase selected:\s*(0x[0-9A-Fa-f]+)\.\.(0x[0-9A-Fa-f]+)\s*\(image uses\s*(0x[0-9A-Fa-f]+)\.\.(0x[0-9A-Fa-f]+)\)$/,
  );
  if (match) {
    return t("app.log.fullChipErase", {
      eraseStart: match[1].toUpperCase(),
      eraseEnd: match[2].toUpperCase(),
      imageStart: match[3].toUpperCase(),
      imageEnd: match[4].toUpperCase(),
    });
  }
  match = warning.match(
    /^Erase range is expanded to block boundaries:\s*(0x[0-9A-Fa-f]+)\.\.(0x[0-9A-Fa-f]+)$/,
  );
  if (match) {
    return t("app.log.eraseExpanded", {
      eraseStart: match[1].toUpperCase(),
      eraseEnd: match[2].toUpperCase(),
    });
  }
  return warning;
}
