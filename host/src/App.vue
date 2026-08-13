<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Icon } from "@iconify/vue";
import MenuBar from "./components/MenuBar.vue";
import ToolBar from "./components/ToolBar.vue";
import TabStrip from "./components/TabStrip.vue";
import SplitHandle from "./components/SplitHandle.vue";
import ChipPanel from "./components/ChipPanel.vue";
import HexBuffer from "./components/HexBuffer.vue";
import ActivityPane from "./components/ActivityPane.vue";
import StatusBar from "./components/StatusBar.vue";
import ProjectView from "./components/ProjectView.vue";
import ToolsView from "./components/ToolsView.vue";
import ContextMenu from "./components/ContextMenu.vue";
import DetectDialog from "./components/DetectDialog.vue";
import RunDialog from "./components/RunDialog.vue";
import OptionsDialog from "./components/OptionsDialog.vue";
import ChipFinderDialog from "./components/ChipFinderDialog.vue";
import SettingsDialog from "./components/SettingsDialog.vue";
import ConfirmDialog from "./components/ConfirmDialog.vue";
import InfoDialog from "./components/InfoDialog.vue";
import GotoDialog from "./components/GotoDialog.vue";
import FindDialog from "./components/FindDialog.vue";
import FillDialog from "./components/FillDialog.vue";
import {
  abortOperation,
  chooseFirmwareImage,
  chooseImage,
  chooseLogDestination,
  chooseProject,
  chooseProjectDestination,
  chooseReadDestination,
  chooseReportDestination,
  closeApplication,
  configureChip,
  connectProgrammer,
  copyFile,
  copyToClipboard,
  createFillImage,
  detectChip,
  diagnoseTarget,
  disconnectProgrammer,
  onProgrammerPresence,
  pingProgrammer,
  programmerIsPresent,
  executePipeline,
  fillFileRange,
  findInFile,
  getSnapshot,
  inspectImage,
  listChips,
  loadProject,
  onCloseRequested,
  onFileDrop,
  onPipelineStage,
  onProgress,
  planPipeline,
  readFileRange,
  releaseFlash,
  runProject,
  runUsbBenchmark,
  saveOperationReport,
  saveProject,
  scanBadBlocks,
  setWindowTitle,
  updateFirmware,
  validateProject,
  writeFileRange,
  writeTextFile,
} from "./bridge";
import { localizeDeviceError } from "./deviceError";
import { LOCALES, locale, setLocale, t, tn } from "./i18n";
import type { Locale } from "./i18n";
import {
  displayProgressText,
  locKey,
  locResult,
  locStage,
  resolveLogText,
} from "./logText";
import { localizePlanWarning, localizeResultMessage } from "./pipelineI18n";
import { projectDisplayName } from "./projectName";
import type {
  AppSnapshot,
  BenchmarkLeg,
  BufferState,
  ChipSummary,
  DetectOutcome,
  DetectRequest,
  DeviceCapabilities,
  DeviceSnapshot,
  DiagnoseOutcome,
  FlashKind,
  HexSelection,
  ImageInfo,
  LayoutState,
  LocString,
  LogEntry,
  MenuEntry,
  MenuSpec,
  Operation,
  OperationPlan,
  OperationProgress,
  Partition,
  PipelineOptions,
  PipelineRequest,
  PipelineResult,
  PipelineStageResult,
  ProjectSettings,
  ProjectState,
  UserSettings,
  ValidationIssue,
  View,
} from "./types";

/* ------------------------------------------------------------------ state */

const emptyDevice: DeviceSnapshot = {
  connected: false,
  transport: "WinUSB",
  firmware_version: "",
  active_slot: 0,
  selected_chip: null,
  target_enabled: false,
  selected_voltage_mv: 0,
  measured_voltage_mv: 0,
  current_clock_khz: 0,
  read_width: 1,
  program_width: 1,
  bad_blocks: [],
};
const emptyCapabilities: DeviceCapabilities = {
  capabilityBits: 0,
  maxPayload: 0,
  maxQspiKhz: 0,
  protocolVersion: 0,
  profileVersion: 0,
  voltageProbe: false,
  skipBlankPages: false,
  usbBenchmark: false,
  flashStream: false,
};
const defaultOptions = (): PipelineOptions => ({
  adaptive: true,
  maximumClockKhz: 72000,
  preferredWidth: 4,
  stabilityReads: 3,
  requireIdMatch: true,
  voltageToleranceMv: 250,
  eraseBeforeProgram: true,
  eraseWholeChip: true,
  /* Standalone Erase/Blank-check are separate toolbar actions; Auto still
   * forces blank-check-after-erase when that workflow is started. */
  blankCheckAfterErase: false,
  verifyAfterProgram: true,
  skipBlankPages: true,
  internalEcc: true,
  raw: false,
  badBlockPolicy: "stop",
  releaseOnComplete: true,
});
const defaultSettings = (): UserSettings => ({
  language: locale.value,
  theme: "system",
  autoConnect: true,
  confirmDestructive: true,
  rejectVoltageMismatch: true,
  releaseOnDisconnect: true,
  confirmExit: true,
  bytesPerRow: "auto",
  hexFontSize: 13,
  showAscii: true,
  logLimit: 2000,
  lastDetectVoltageMv: 3300,
});
const defaultLayout = (): LayoutState => ({
  sidebarWidth: 248,
  activityHeight: 148,
  activityCollapsed: false,
});
const defaultProjectSettings = (): ProjectSettings => ({
  requireIdMatch: true,
  adaptive: true,
  maxFrequencyKhz: 72000,
  minFrequencyKhz: 1000,
  preferredWidth: 4,
  spiMode: 0,
  stabilityReads: 3,
  dataLayout: "main",
  badBlockPolicy: "stop",
  internalEcc: true,
  skipBlankPages: true,
  compareOob: false,
  verifyFrameBytes: 512,
  maxBitErrors: 0,
});
const emptyProject = (): ProjectState => ({
  /* Empty name = untitled; projectDisplayName() localizes it at render time. */
  name: "",
  path: "",
  dirty: false,
  chipModel: "",
  images: [],
  partitions: [],
  settings: defaultProjectSettings(),
  actions: {
    preflight: true,
    erase: true,
    eraseWholeChip: true,
    blankCheck: true,
    program: true,
    verify: true,
  },
});
const uid = () => crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;

function restore<T>(key: string, fallback: () => T): T {
  try {
    const stored = localStorage.getItem(key);
    return stored ? { ...fallback(), ...JSON.parse(stored) } : fallback();
  } catch {
    return fallback();
  }
}

/** Pull language (and only language) forward from the previous settings key. */
function restoreSettings(): UserSettings {
  const next = restore("qkflash.settings.v2", defaultSettings);
  if (localStorage.getItem("qkflash.settings.v2")) return next;
  try {
    const legacy = JSON.parse(localStorage.getItem("qkflash.settings") ?? "null");
    if (legacy?.language === "en" || legacy?.language === "zh-CN")
      next.language = legacy.language;
  } catch {
    /* ignore */
  }
  return next;
}

const app = ref<AppSnapshot>({
  productName: "QKFlash",
  version: "0.1.0",
  norCount: 0,
  nandCount: 0,
  programmableCount: 0,
  device: emptyDevice,
  capabilities: emptyCapabilities,
});
const device = ref<DeviceSnapshot>({ ...emptyDevice });
const capabilities = ref<DeviceCapabilities>({ ...emptyCapabilities });
const chips = ref<ChipSummary[]>([]);
const settings = ref<UserSettings>(restoreSettings());
/* The stored language has to win before any default text is built, otherwise
 * things created during setup — the empty project name, the initial progress
 * message — would be frozen in the browser's language. */
setLocale(settings.value.language);
const layout = ref<LayoutState>(restore("qkflash.layout.v2", defaultLayout));
const recentFiles = ref<string[]>(
  restore<{ list: string[] }>("qkflash.recent", () => ({ list: [] })).list,
);
const view = ref<View>("programmer");

const kindFilter = ref<FlashKind>("nand");
const vendorFilter = ref("");
const chipModel = ref("");
const detectedId = ref("");
const options = ref<PipelineOptions>(defaultOptions());

const buffer = ref<BufferState | null>(null);
const windowStart = ref(0);
const bufferBytes = ref<number[]>([]);
const selection = ref<HexSelection | null>(null);
const hexLoading = ref(false);
const hexRef = ref<InstanceType<typeof HexBuffer> | null>(null);

const rangeAddress = ref(0);
const rangeLength = ref(0);
/* Mirrors the CLI --input-offset: where in the buffer the transfer starts. */
const inputOffset = ref(0);
const wholeChip = ref(true);

const operation = ref<Operation>("program");
const autoRun = ref(false);
const plan = ref<OperationPlan | null>(null);
const planError = ref("");
const runOpen = ref(false);
const busy = ref(false);
const startedAt = ref(0);
const elapsedMs = ref(0);
const progress = ref<OperationProgress>({
  operation: t("app.status.idle"),
  completed: 0,
  total: 0,
  bytes_per_second: 0,
  message: t("app.status.ready"),
});
const stages = ref<PipelineStageResult[]>([]);
const result = ref<PipelineResult | null>(null);
const lastRun = ref<{
  status: "success" | "failed" | "cancelled";
  message: string;
} | null>(null);
const hasReport = ref(false);

const project = ref<ProjectState>(emptyProject());
const benchmark = ref<BenchmarkLeg[]>([]);
const diagnose = ref<DiagnoseOutcome | null>(null);
const firmwarePath = ref("");

const logs = ref<LogEntry[]>([]);
const errorMessage = ref("");

const detectOpen = ref(false);
const detectOutcome = ref<DetectOutcome | null>(null);
const detectError = ref("");
const optionsOpen = ref(false);
const finderOpen = ref(false);
const settingsOpen = ref(false);
const gotoOpen = ref(false);
const findOpen = ref(false);
const fillOpen = ref(false);
const searching = ref(false);
const findStatus = ref("");
const lastPattern = ref<number[] | null>(null);
const infoKind = ref<null | "about" | "help">(null);
const infoTitle = computed(() =>
  infoKind.value === "about" ? t("menu.help.about") : t("menu.help.workflow"),
);
const hexMenu = ref<null | { x: number; y: number }>(null);
const pendingConfirm = ref<null | {
  title: string;
  message: string;
  label: string;
  destructive: boolean;
  action: () => Promise<void> | void;
}>(null);

let logId = 0;
let elapsedTimer: number | undefined;
let connectionPollTimer: number | undefined;
/** Manual Disconnect while the cable is still plugged suppresses auto-reconnect
 * until the device is removed or the user connects again. */
const suppressAutoConnect = ref(false);
const disposers: Array<() => void> = [];

/* ------------------------------------------------------------- computed */

const chip = computed(
  () => chips.value.find((item) => item.name === chipModel.value) ?? null,
);
const projectChip = computed(
  () =>
    chips.value.find((item) => item.name === project.value.chipModel) ?? null,
);
const isNand = computed(() => chip.value?.kind === "nand");
const rawPage = computed(() =>
  chip.value ? chip.value.page_size + chip.value.oob_size : 0,
);
const rawMode = computed(
  () => options.value.raw && isNand.value && rawPage.value > 0,
);
/* Raw mode exposes the spare area, so the address space grows past capacity. */
const capacity = computed(() => {
  if (!chip.value) return 0;
  if (!rawMode.value) return chip.value.total_size;
  const pages = chip.value.total_size / Math.max(chip.value.page_size, 1);
  return pages * rawPage.value;
});
const targetReady = computed(
  () => device.value.connected && device.value.target_enabled && !!chip.value,
);
const canOperate = computed(() => !!chip.value && device.value.connected);
const hexTotal = computed(() => buffer.value?.size ?? 0);
const progressPercent = computed(() => {
  if (!busy.value && lastRun.value?.status === "success") return 100;
  if (!progress.value.total) return 0;
  return Math.min(
    100,
    Math.round((progress.value.completed * 100) / progress.value.total),
  );
});
const effectiveTheme = computed(() =>
  settings.value.theme === "system"
    ? matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light"
    : settings.value.theme,
);
const lastOutcome = computed(() =>
  busy.value ? null : (lastRun.value?.status ?? null),
);
const statusTone = computed<"idle" | "ready" | "busy" | "error" | "success">(
  () =>
    busy.value
      ? "busy"
      : errorMessage.value || lastRun.value?.status === "failed"
        ? "error"
        : lastRun.value?.status === "success"
          ? "success"
          : targetReady.value
            ? "ready"
            : "idle",
);
const statusText = computed(() => {
  void locale.value;
  if (busy.value) return displayProgressText(progress.value.message);
  if (errorMessage.value) return t("app.status.lastFailed");
  if (lastRun.value?.status === "failed") return t("app.status.lastFailed");
  if (lastRun.value?.status === "cancelled")
    return t("app.status.lastCancelled");
  if (lastRun.value?.status === "success") return t("app.status.lastSucceeded");
  if (targetReady.value) return t("app.status.targetReady");
  if (device.value.connected) return t("app.status.targetNotConfigured");
  return t("app.status.notConnected");
});
const activitySummary = computed(() => {
  /* Depend on locale so the summary re-resolves after a language switch. */
  void locale.value;
  if (busy.value)
    return `${displayProgressText(progress.value.operation)} · ${progressPercent.value}%`;
  if (lastRun.value?.message)
    return localizeResultMessage(lastRun.value.message);
  return t("app.status.idle");
});
const imageEnd = computed(() =>
  project.value.images
    .filter((image) => image.enabled)
    .reduce((end, image) => Math.max(end, image.flashOffset + image.length), 0),
);
const projectIssues = computed<ValidationIssue[]>(() => validateProjectState());
const documentTitle = computed(() => {
  const parts: string[] = [];
  if (view.value === "project")
    parts.push(
      `${projectDisplayName(project.value)}${project.value.dirty ? " *" : ""}`,
    );
  else if (buffer.value) parts.push(buffer.value.fileName);
  if (chip.value) parts.push(chip.value.name);
  return [...parts, `QKFlash ${app.value.version}`].join(" — ");
});

/* ------------------------------------------------------------ persistence */

watch(
  settings,
  (value) => localStorage.setItem("qkflash.settings.v2", JSON.stringify(value)),
  { deep: true },
);
watch(
  layout,
  (value) => localStorage.setItem("qkflash.layout.v2", JSON.stringify(value)),
  { deep: true },
);
watch(recentFiles, (value) =>
  localStorage.setItem("qkflash.recent", JSON.stringify({ list: value })),
);
watch(documentTitle, (title) => void setWindowTitle(title), {
  immediate: true,
});
watch(() => settings.value.language, setLocale, { immediate: true });

function rememberFile(path: string) {
  recentFiles.value = [
    path,
    ...recentFiles.value.filter((item) => item !== path),
  ].slice(0, 8);
}

/* ------------------------------------------------------------------- log */

function addLog(
  level: LogEntry["level"] | "Warn",
  stage: LocString,
  message: LocString,
  address = "—",
) {
  logs.value.push({
    id: ++logId,
    time: new Date().toLocaleTimeString("en-GB", { hour12: false }),
    level: level === "Warn" ? "Warning" : level,
    stage,
    address,
    message,
  });
  if (logs.value.length > settings.value.logLimit)
    logs.value.splice(0, logs.value.length - settings.value.logLimit);
}

function logStageResult(
  label: string,
  state: string,
  durationMs: number,
  address = "—",
) {
  /* Keep the English pipeline source in the stage column; resolve at render. */
  const stage = locStage(label);
  if (state === "success") {
    addLog(
      "Success",
      stage,
      locKey("app.log.stageOk", { durationMs }),
      address,
    );
    return;
  }
  if (state === "failed") {
    addLog(
      "Error",
      stage,
      locKey("app.log.stageFailed", { durationMs }),
      address,
    );
    return;
  }
  if (state === "cancelled") {
    addLog(
      "Warning",
      stage,
      locKey("app.log.stageCancelled", { durationMs }),
      address,
    );
    return;
  }
  if (state === "skipped") {
    addLog("Info", stage, locKey("app.log.stageSkipped"), address);
  }
}

function showError(error: unknown, stage: LocString) {
  const raw = error instanceof Error ? error.message : String(error);
  errorMessage.value = localizeDeviceError(raw, t);
  addLog("Error", stage, errorMessage.value);
  if (
    device.value.connected &&
    /WinUSB|transport|not found|not open|bulk (read|write)/i.test(raw)
  ) {
    void pingProgrammer()
      .then(applyDeviceSnapshot)
      .catch(() => undefined);
  }
}
const hex = (value: number) =>
  `0x${Math.max(0, value).toString(16).toUpperCase().padStart(8, "0")}`;

/* --------------------------------------------------------------- device */

async function refreshSnapshot() {
  app.value = await getSnapshot();
  device.value = app.value.device;
  capabilities.value = app.value.capabilities;
}

function idleProgress(): OperationProgress {
  return {
    operation: t("app.status.idle"),
    completed: 0,
    total: 0,
    bytes_per_second: 0,
    message: t("app.status.ready"),
  };
}

function clearTargetLocalState() {
  detectedId.value = "";
  device.value = {
    ...device.value,
    target_enabled: false,
    selected_voltage_mv: 0,
    measured_voltage_mv: 0,
    current_clock_khz: 0,
    bad_blocks: [],
    selected_chip: chip.value,
  };
  /* Never assign null here — StatusBar reads progress fields unconditionally;
   * a null progress throws during render and leaves the previous status text
   * stuck (e.g. “programmer not connected” after a successful reconnect). */
  progress.value = idleProgress();
}

function applyDeviceSnapshot(snapshot: DeviceSnapshot) {
  const wasConnected = device.value.connected;
  device.value = snapshot;
  if (wasConnected && !snapshot.connected) {
    clearTargetLocalState();
    addLog("Warn", locKey("app.stage.device"), locKey("app.log.linkLost"));
  }
}

function logConnected() {
  addLog(
    "Success",
    locKey("app.stage.device"),
    locKey("app.log.connected", {
      transport: device.value.transport,
      version: device.value.firmware_version,
      slot: device.value.active_slot ? "B" : "A",
    }),
  );
}

async function ensureConnected() {
  if (device.value.connected) return;
  device.value = await connectProgrammer();
  await refreshSnapshot();
  /* Keep app.device and the toolbar/status bar on the same snapshot. */
  app.value = { ...app.value, device: device.value };
  suppressAutoConnect.value = false;
  logConnected();
}

async function autoConnectProgrammer(reason: "startup" | "arrival") {
  if (
    !settings.value.autoConnect ||
    suppressAutoConnect.value ||
    busy.value ||
    device.value.connected
  ) {
    return;
  }
  try {
    errorMessage.value = "";
    await ensureConnected();
    if (chip.value) await bringUpTarget();
    if (reason === "arrival") {
      addLog("Info", locKey("app.stage.device"), locKey("app.log.autoReconnected"));
    }
  } catch (error) {
    showError(error, locKey("app.stage.device"));
  }
}

let presenceQueue: Promise<void> = Promise.resolve();

function handleProgrammerPresence(present: boolean) {
  presenceQueue = presenceQueue
    .then(() => applyProgrammerPresence(present))
    .catch(() => undefined);
}

async function applyProgrammerPresence(present: boolean) {
  if (!present) {
    suppressAutoConnect.value = false;
    const wasConnected = device.value.connected;
    await refreshSnapshot();
    device.value = { ...device.value, connected: false };
    app.value = { ...app.value, device: device.value };
    clearTargetLocalState();
    if (wasConnected) {
      addLog("Warn", locKey("app.stage.device"), locKey("app.log.linkLost"));
    }
    return;
  }
  await autoConnectProgrammer("arrival");
}

async function toggleConnection() {
  if (busy.value) return;
  try {
    errorMessage.value = "";
    if (device.value.connected) {
      if (settings.value.releaseOnDisconnect) {
        try {
          await releaseFlash();
        } catch {
          /* disconnecting still closes the device */
        }
      }
      device.value = await disconnectProgrammer();
      detectedId.value = "";
      suppressAutoConnect.value = true;
      addLog("Info", locKey("app.stage.device"), locKey("app.log.disconnected"));
    } else {
      suppressAutoConnect.value = false;
      await ensureConnected();
      if (chip.value) await bringUpTarget();
    }
  } catch (error) {
    showError(error, locKey("app.stage.device"));
  }
}

/* Brings the flash bus up for the selected chip. Selecting a chip while the
 * programmer is online should leave a genuinely configured target behind, not
 * just a flag, so the panel and Device view report real numbers. */
async function bringUpTarget() {
  try {
    await configureTarget();
  } catch (error) {
    showError(error, locKey("app.stage.chip"));
  }
}

async function selectChip(model: string) {
  if (busy.value || !model) return;
  chipModel.value = model.toUpperCase();
  detectedId.value = "";
  device.value = {
    ...device.value,
    selected_chip: chip.value,
    target_enabled: false,
    current_clock_khz: 0,
    bad_blocks: [],
  };
  if (chip.value) {
    kindFilter.value = chip.value.kind;
    if (!isNand.value) options.value.raw = false;
    if (!project.value.chipModel) project.value.chipModel = chip.value.name;
  }
  resetRange();
  selection.value = null;
  plan.value = null;
  if (chip.value && device.value.connected) await bringUpTarget();
}

async function configureTarget() {
  if (!chip.value) throw new Error(t("app.error.selectChipFirst"));
  await ensureConnected();
  device.value = await configureChip(
    chip.value.name,
    options.value.maximumClockKhz,
    options.value.preferredWidth,
    options.value.stabilityReads,
    options.value.internalEcc,
    options.value.adaptive,
  );
}

async function runDetect(request: DetectRequest) {
  try {
    busy.value = true;
    detectError.value = "";
    detectOutcome.value = null;
    await nextTick();
    await ensureConnected();
    const outcome = await detectChip(request);
    detectOutcome.value = outcome;
    await refreshSnapshot();
    detectedId.value = outcome.id;
    addLog(
      outcome.matched ? "Success" : "Warning",
      locKey("app.stage.detect"),
      outcome.matched
        ? locKey("app.log.detectMatched", {
            model: outcome.matched,
            voltage: request.voltageMv,
            id: outcome.id,
            mode: outcome.probeMode,
          })
        : locKey("app.log.detectNoMatch", {
            id: outcome.id,
            voltage: request.voltageMv,
          }),
    );
  } catch (error) {
    detectError.value = error instanceof Error ? error.message : String(error);
    addLog("Error", locKey("app.stage.detect"), detectError.value);
  } finally {
    busy.value = false;
  }
}

async function applyDetected(model: string, close = true) {
  const id = detectOutcome.value?.id ?? detectedId.value;
  await selectChip(model);
  detectedId.value = id;
  if (close) detectOpen.value = false;
}

async function safeScanBadBlocks() {
  if (!isNand.value) return;
  try {
    busy.value = true;
    await nextTick();
    if (!device.value.target_enabled) await configureTarget();
    device.value.bad_blocks = await scanBadBlocks();
    addLog(
      device.value.bad_blocks.length ? "Warning" : "Success",
      locKey("app.stage.badBlocks"),
      locKey("app.log.badBlocks", {
        count: device.value.bad_blocks.length,
      }),
    );
  } catch (error) {
    showError(error, locKey("app.stage.badBlocks"));
  } finally {
    busy.value = false;
  }
}

async function safeReleaseFlash() {
  try {
    device.value = await releaseFlash();
    detectedId.value = "";
    addLog("Success", locKey("app.stage.device"), locKey("app.log.busReleased"));
  } catch (error) {
    showError(error, locKey("app.stage.device"));
  }
}

/* --------------------------------------------------------------- buffer */

function updateOptions(changes: Partial<PipelineOptions>) {
  options.value = { ...options.value, ...changes };
  plan.value = null;
  if (!isNand.value) options.value.raw = false;
  if (options.value.raw) options.value.internalEcc = false;
  if (wholeChip.value) resetRange();
  void loadWindow(windowStart.value, bufferBytes.value.length || 512, true);
}

function resetRange() {
  rangeAddress.value = 0;
  rangeLength.value = capacity.value;
}
function updateInputOffset(value: number) {
  inputOffset.value = Math.max(0, Math.min(value, buffer.value?.size ?? 0));
  void rebuildPlan();
}
function updateRange(field: "address" | "length", value: number) {
  if (field === "address") rangeAddress.value = value;
  else rangeLength.value = value;
  wholeChip.value = false;
  void rebuildPlan();
}
function toggleWholeChip(value: boolean) {
  wholeChip.value = value;
  if (value) resetRange();
  void rebuildPlan();
}
function toggleEraseWholeChip(value: boolean) {
  options.value = { ...options.value, eraseWholeChip: value };
  void rebuildPlan();
}
function useSelectionAsRange() {
  if (!selection.value) return;
  wholeChip.value = false;
  rangeAddress.value = selection.value.start;
  rangeLength.value = selection.value.end - selection.value.start;
  void rebuildPlan();
}

async function openBufferPath(path: string) {
  const info = await inspectImage(path);
  buffer.value = { ...info, origin: "file" };
  selection.value = null;
  inputOffset.value = 0;
  rememberFile(path);
  await loadWindow(0, 4096, true);
  hexRef.value?.scrollToAddress(0, false);
}

async function openBuffer() {
  try {
    const path = await chooseImage();
    if (!path) return;
    await openBufferPath(path);
  } catch (error) {
    showError(error, locKey("app.stage.buffer"));
  }
}

async function saveBufferAs() {
  if (!buffer.value) {
    return;
  }
  try {
    const suggested =
      buffer.value.origin === "device" && chip.value
        ? `${chip.value.name}-read.bin`
        : buffer.value.fileName || "flash-read.bin";
    const path = await chooseReadDestination(suggested);
    if (!path) return;
    busy.value = true;
    await nextTick();
    const info = await copyFile(buffer.value.path, path);
    buffer.value = { ...info, origin: buffer.value.origin };
    rememberFile(path);
  } catch (error) {
    showError(error, locKey("app.stage.buffer"));
  } finally {
    busy.value = false;
  }
}

async function createFilledBuffer(size: number, value: number) {
  let created = false;
  try {
    const path = await chooseReadDestination();
    if (!path) return;
    busy.value = true;
    await nextTick();
    const info = await createFillImage(path, size, value);
    buffer.value = { ...info, origin: "file" };
    selection.value = null;
    rememberFile(path);
    created = true;
  } catch (error) {
    showError(error, locKey("app.stage.buffer"));
  } finally {
    busy.value = false;
  }
  if (created) {
    await loadWindow(0, 4096, true);
    hexRef.value?.scrollToAddress(0, false);
  }
}

async function fillSelection(start: number, length: number, value: number) {
  if (!buffer.value) return;
  let filled = false;
  try {
    busy.value = true;
    await nextTick();
    const info = await fillFileRange(buffer.value.path, start, length, value);
    buffer.value = { ...info, origin: buffer.value.origin };
    filled = true;
  } catch (error) {
    showError(error, locKey("app.stage.buffer"));
  } finally {
    busy.value = false;
  }
  if (filled) {
    await loadWindow(windowStart.value, bufferBytes.value.length || 4096, true);
  }
}

async function editBytes(offset: number, bytes: number[]) {
  if (!buffer.value) return;
  try {
    const info = await writeFileRange(buffer.value.path, offset, bytes);
    buffer.value = { ...info, origin: buffer.value.origin };
    const index = offset - windowStart.value;
    if (index >= 0 && index < bufferBytes.value.length)
      bufferBytes.value = bufferBytes.value.map((value, position) =>
        position === index ? bytes[0] : value,
      );
  } catch (error) {
    showError(error, locKey("app.stage.buffer"));
  }
}

let windowToken = 0;
async function loadWindow(start: number, length: number, force = false) {
  if (view.value !== "programmer" || busy.value) return;
  const end = start + Math.max(0, length);
  const haveStart = windowStart.value;
  const haveEnd = haveStart + bufferBytes.value.length;
  /* Skip when the viewport is already covered — prevents end-of-file scroll
   * jitter from re-reading the same tail and flashing placeholders. */
  if (!force && start >= haveStart && end <= haveEnd && bufferBytes.value.length)
    return;
  const token = ++windowToken;
  const showSpinner = force || end > haveEnd + 64 || start + 64 < haveStart;
  try {
    if (showSpinner) hexLoading.value = true;
    const nextBuffer = buffer.value
      ? await readFileRange(
          buffer.value.path,
          start,
          Math.max(0, Math.min(length, buffer.value.size - start)),
        )
      : [];
    if (token !== windowToken) return;
    windowStart.value = start;
    bufferBytes.value = nextBuffer;
  } catch (error) {
    if (token === windowToken) showError(error, locKey("app.stage.memory"));
  } finally {
    if (token === windowToken) hexLoading.value = false;
  }
}

async function selectionBytes(limit = 1024 * 1024): Promise<number[]> {
  const range = selection.value;
  if (!range || !buffer.value) return [];
  const length = Math.min(range.end - range.start, limit);
  return readFileRange(buffer.value.path, range.start, length);
}

async function copySelection(asText: boolean) {
  try {
    const bytes = await selectionBytes(64 * 1024);
    if (!bytes.length) return;
    const text = asText
      ? bytes
          .map((byte) =>
            byte >= 0x20 && byte < 0x7f ? String.fromCharCode(byte) : ".",
          )
          .join("")
      : bytes
          .map((byte) => byte.toString(16).toUpperCase().padStart(2, "0"))
          .join(" ");
    await copyToClipboard(text);
  } catch (error) {
    showError(error, locKey("app.stage.buffer"));
  }
}

async function runSearch(pattern: number[], backwards: boolean) {
  if (!buffer.value) return;
  lastPattern.value = pattern;
  const from = selection.value
    ? backwards
      ? selection.value.start
      : selection.value.start + 1
    : backwards
      ? buffer.value.size
      : 0;
  try {
    searching.value = true;
    findStatus.value = "";
    await nextTick();
    const hit = await findInFile(buffer.value.path, from, pattern, backwards);
    if (hit === null) {
      findStatus.value = t(
        backwards ? "app.find.noMatchBefore" : "app.find.noMatchAfter",
        { address: hex(from) },
      );
      return;
    }
    selection.value = { start: hit, end: hit + pattern.length };
    hexRef.value?.scrollToAddress(hit);
    findStatus.value = t("app.find.matchAt", { address: hex(hit) });
  } catch (error) {
    showError(error, locKey("app.stage.find"));
  } finally {
    searching.value = false;
  }
}

function findNext() {
  if (lastPattern.value) void runSearch(lastPattern.value, false);
  else findOpen.value = true;
}

/* ------------------------------------------------------------ operations */

function operationRange() {
  if (!wholeChip.value)
    return { address: rangeAddress.value, length: rangeLength.value };
  const limit = capacity.value;
  if (["program", "verify"].includes(operation.value) && buffer.value)
    return { address: 0, length: Math.min(buffer.value.size, limit) };
  return { address: 0, length: limit };
}

function buildRequest(): PipelineRequest {
  const range = operationRange();
  const needsInput = ["program", "verify"].includes(operation.value);
  return {
    operation: operation.value,
    chipModel: chip.value?.name ?? "",
    address: range.address,
    length: range.length,
    inputPath: needsInput ? (buffer.value?.path ?? null) : null,
    inputOffset: needsInput ? inputOffset.value : 0,
    /* Read always targets a host scratch buffer; Save picks the real path. */
    outputPath: null,
    partitions: project.value.images
      .filter((image) => image.enabled)
      .map((image) => ({
        name: image.fileName,
        start: image.flashOffset,
        length: image.length,
      })),
    options: {
      ...options.value,
      /* Erase is a dedicated action; blank-check has its own button. Auto /
       * Program may still blank-check after erase via the option/flag. */
      blankCheckAfterErase:
        operation.value === "erase"
          ? false
          : options.value.blankCheckAfterErase,
      /* A standalone blank check never remaps blocks. */
      badBlockPolicy:
        operation.value === "blank-check"
          ? "stop"
          : options.value.badBlockPolicy,
      voltageToleranceMv: settings.value.rejectVoltageMismatch
        ? options.value.voltageToleranceMv
        : 0xffffffff,
    },
  };
}

function finishProgress(
  status: "success" | "failed" | "cancelled",
  message: string,
) {
  /* Keep the English backend source; status/log resolve via localizeResultMessage. */
  const total = Math.max(1, progress.value.total || 1);
  lastRun.value = { status, message };
  progress.value = {
    ...progress.value,
    operation: message,
    message,
    completed: status === "success" ? total : progress.value.completed,
    total,
    bytes_per_second: 0,
  };
  return message;
}

function pendingStages(specs: OperationPlan["stages"]): PipelineStageResult[] {
  return specs.map((stage) => ({
    id: stage.id,
    label: stage.label,
    state: "pending",
    durationMs: 0,
    message: "waiting",
  }));
}

async function rebuildPlan() {
  try {
    planError.value = "";
    const next = await planPipeline(buildRequest());
    plan.value = next;
    stages.value = pendingStages(next.stages);
  } catch (error) {
    plan.value = null;
    planError.value = error instanceof Error ? error.message : String(error);
  }
}

async function requestOperation(next: Operation, auto = false) {
  if (busy.value || !canOperate.value) return;
  errorMessage.value = "";
  view.value = "programmer";
  operation.value = next;
  autoRun.value = auto;
  if (auto)
    options.value = {
      ...options.value,
      eraseBeforeProgram: true,
      eraseWholeChip: true,
      blankCheckAfterErase: true,
      verifyAfterProgram: true,
    };
  await rebuildPlan();
  runOpen.value = true;
}

async function confirmRun() {
  runOpen.value = false;
  if (!plan.value) return;
  /* Let the dialog unmount and paint the busy toolbar before the long
   * pipeline invoke starts, otherwise the window looks frozen on Auto. */
  await nextTick();
  await execute();
}

function startTimer() {
  startedAt.value = Date.now();
  elapsedMs.value = 0;
  window.clearInterval(elapsedTimer);
  elapsedTimer = window.setInterval(
    () => (elapsedMs.value = Date.now() - startedAt.value),
    250,
  );
}
function stopTimer() {
  window.clearInterval(elapsedTimer);
  elapsedTimer = undefined;
}

async function execute() {
  pendingConfirm.value = null;
  if (!plan.value) return;
  try {
    busy.value = true;
    startTimer();
    layout.value.activityCollapsed = false;
    errorMessage.value = "";
    result.value = null;
    lastRun.value = null;
    progress.value = {
      operation: operation.value,
      completed: 0,
      total: plan.value.effectiveLength,
      bytes_per_second: 0,
      message: t("app.status.startingPreflight"),
    };
    stages.value = pendingStages(plan.value.stages);
    addLog(
      "Info",
      locKey("app.stage.run"),
      locKey("app.log.runStarting", {
        operationId: operation.value,
        chip: chip.value?.name ?? "",
      }),
      hex(plan.value.address),
    );
    /* Surface erase-range notes before stages run, not after the summary. */
    for (const warning of plan.value.warnings) {
      addLog(
        "Warning",
        locKey("app.stage.run"),
        localizePlanWarning(warning),
        hex(plan.value.address),
      );
    }
    await nextTick();
    result.value = await executePipeline(buildRequest());
    hasReport.value = true;
    stages.value = result.value.stages;
    const outcomeSource = finishProgress(
      result.value.status,
      result.value.message,
    );
    result.value = {
      ...result.value,
      message: localizeResultMessage(outcomeSource),
    };
    addLog(
      result.value.status === "success"
        ? "Success"
        : result.value.status === "cancelled"
          ? "Warning"
          : "Error",
      locKey("app.stage.run"),
      locResult(outcomeSource),
      hex(plan.value.address),
    );
    addLog(
      "Info",
      locKey("app.stage.run"),
      locKey("app.log.totalDuration", {
        durationMs: result.value.durationMs,
      }),
      hex(plan.value.address),
    );
    if (result.value.status === "success" && operation.value === "read") {
      const path = result.value.outputPath;
      if (path) {
        const info = await inspectImage(path);
        buffer.value = { ...info, origin: "device" };
        selection.value = null;
        inputOffset.value = 0;
        /* Scratch reads stay out of Recent until the user saves. */
      }
    }
    await refreshSnapshot();
    detectedId.value = result.value.detectedId || detectedId.value;
  } catch (error) {
    showError(error, locKey("app.stage.run"));
  } finally {
    busy.value = false;
    stopTimer();
    await loadWindow(windowStart.value, 4096, true);
  }
}

async function stopOperation() {
  if (!busy.value) return;
  try {
    await abortOperation();
    addLog("Warning", locKey("app.stage.run"), locKey("app.log.cancelRequested"));
  } catch (error) {
    showError(error, locKey("app.stage.abort"));
  }
}

/* ----------------------------------------------------------- the project */

function validateProjectState(): ValidationIssue[] {
  const issues: ValidationIssue[] = [];
  const target = projectChip.value;
  if (!target)
    issues.push({
      severity: "error",
      field: "chip",
      message: t("app.issue.noChip"),
    });
  const enabled = project.value.images.filter((image) => image.enabled);
  if (!enabled.length)
    issues.push({
      severity: "error",
      field: "images",
      message: t("app.issue.noImages"),
    });
  for (const image of enabled) {
    if (image.length <= 0)
      issues.push({
        severity: "error",
        field: image.id,
        message: t("app.issue.emptyRange", { file: image.fileName }),
      });
    if (image.fileOffset + image.length > image.size)
      issues.push({
        severity: "error",
        field: image.id,
        message: t("app.issue.exceedsFile", { file: image.fileName }),
      });
    if (target && image.flashOffset + image.length > target.total_size)
      issues.push({
        severity: "error",
        field: image.id,
        message: t("app.issue.exceedsCapacity", { file: image.fileName }),
      });
    if (target?.kind === "nand" && target.page_size > 0) {
      if (image.flashOffset % target.page_size !== 0)
        issues.push({
          severity: "warning",
          field: image.id,
          code: "unaligned-offset",
          message: t("app.issue.unalignedOffset", {
            file: image.fileName,
            align: hex(target.page_size),
          }),
        });
      if (image.length % target.page_size !== 0)
        issues.push({
          severity: "warning",
          field: image.id,
          code: "unaligned-length",
          message: t("app.issue.unalignedLength", {
            file: image.fileName,
            align: hex(target.page_size),
          }),
        });
    }
  }
  const sorted = [...enabled].sort((a, b) => a.flashOffset - b.flashOffset);
  for (let index = 1; index < sorted.length; index += 1) {
    const previous = sorted[index - 1];
    const current = sorted[index];
    if (current.flashOffset < previous.flashOffset + previous.length)
      issues.push({
        severity: "error",
        field: current.id,
        message: t("app.issue.overlap", {
          file: current.fileName,
          other: previous.fileName,
        }),
      });
    /* NAND erase is block-granular: a later image's erase wipes any earlier
     * bytes that share the same erase block, even when ranges do not overlap. */
    if (
      target?.kind === "nand" &&
      target.block_size > 0 &&
      project.value.actions.erase &&
      !project.value.actions.eraseWholeChip
    ) {
      const block = target.block_size;
      const previousEnd = previous.flashOffset + previous.length;
      const previousLastBlock = Math.floor((previousEnd - 1) / block);
      const currentFirstBlock = Math.floor(current.flashOffset / block);
      if (currentFirstBlock <= previousLastBlock)
        issues.push({
          severity: "warning",
          field: current.id,
          code: "shared-erase-block",
          message: t("app.issue.sharedEraseBlock", {
            file: current.fileName,
            other: previous.fileName,
            block: hex(block),
          }),
        });
    }
  }
  const blocks = target?.block_size
    ? Math.floor(target.total_size / target.block_size)
    : 0;
  for (const partition of project.value.partitions) {
    if (partition.lastBlock < partition.startBlock)
      issues.push({
        severity: "error",
        field: partition.id,
        message: t("app.issue.partitionInverted", { name: partition.name }),
      });
    if (blocks && partition.lastBlock >= blocks)
      issues.push({
        severity: "error",
        field: partition.id,
        message: t("app.issue.partitionExceeds", {
          name: partition.name,
          blocks,
        }),
      });
    if (partition.usedBlocks > partition.lastBlock - partition.startBlock + 1)
      issues.push({
        severity: "warning",
        field: partition.id,
        message: t("app.issue.partitionUnderReserved", {
          name: partition.name,
        }),
      });
  }
  if (
    project.value.settings.badBlockPolicy === "partition-skip" &&
    !project.value.partitions.length
  )
    issues.push({
      severity: "warning",
      field: "partitions",
      message: t("app.issue.partitionSkipUnused"),
    });
  if (project.value.actions.program && !project.value.actions.erase)
    issues.push({
      severity: "warning",
      field: "actions",
      message: t("app.issue.programWithoutErase"),
    });
  return issues;
}

function buildRecipe() {
  const target = projectChip.value;
  const actions = project.value.actions;
  const config = project.value.settings;
  return {
    schema: 1,
    chip: {
      model: project.value.chipModel,
      type: target?.kind === "nand" ? "spi-nand" : "spi-nor",
      voltage: target?.voltage_mv === 1800 ? "1.8" : "3.3",
      require_id_match: config.requireIdMatch,
    },
    bus: {
      adaptive: config.adaptive,
      max_frequency_khz: config.maxFrequencyKhz,
      min_frequency_khz: config.minFrequencyKhz,
      preferred_width: config.preferredWidth,
      spi_mode: config.spiMode,
      stability_reads: config.stabilityReads,
    },
    inputs: project.value.images
      .filter((image) => image.enabled)
      .map((image) => ({
        file: image.path,
        file_offset: image.fileOffset,
        flash_offset: image.flashOffset,
        length: image.length,
        fill: image.fill,
      })),
    actions: [
      "preflight",
      ...(actions.erase
        ? [actions.eraseWholeChip ? "erase-chip" : "erase"]
        : []),
      ...(actions.blankCheck ? ["blank-check"] : []),
      ...(actions.program ? ["program"] : []),
      ...(actions.verify ? ["verify"] : []),
    ],
    nand: {
      data_layout: config.dataLayout,
      bad_block_policy: config.badBlockPolicy,
      internal_ecc: config.internalEcc,
      skip_blank_pages: config.skipBlankPages,
      compare_oob: config.compareOob,
      verify_frame_bytes: config.verifyFrameBytes,
      max_bit_errors: config.maxBitErrors,
      partitions: project.value.partitions.map((partition) => ({
        name: partition.name,
        start_block: partition.startBlock,
        last_block: partition.lastBlock,
        used_blocks: partition.usedBlocks,
        image_offset: partition.imageOffset,
      })),
    },
  };
}

function newProject() {
  const reset = () => {
    pendingConfirm.value = null;
    project.value = emptyProject();
    project.value.chipModel = chip.value?.name ?? "";
  };
  if (!project.value.dirty) return reset();
  pendingConfirm.value = {
    title: t("app.confirm.discard.title"),
    message: t("app.confirm.discard.message"),
    label: t("app.confirm.discard.label"),
    destructive: true,
    action: reset,
  };
}

function normalizeBadBlockPolicy(
  value: unknown,
): ProjectSettings["badBlockPolicy"] {
  return value === "partition-skip"
    ? "partition-skip"
    : value === "skip" || value === "skip-globally"
      ? "skip-globally"
      : "stop";
}

async function openProjectPath(path: string) {
  const recipe = await loadProject(path);
  const model = String(recipe.chip?.model ?? "").toUpperCase();
  if (!chips.value.some((item) => item.name === model))
    throw new Error(t("app.error.chipNotInDatabase", { model }));
  const images: ImageInfo[] = [];
  for (const input of recipe.inputs ?? []) {
    const info = await inspectImage(String(input.file));
    images.push({
      id: uid(),
      ...info,
      fileOffset: Number(input.file_offset ?? 0),
      flashOffset: Number(input.flash_offset ?? 0),
      length: Number(
        input.length || info.size - Number(input.file_offset ?? 0),
      ),
      fill: Number(input.fill ?? 255),
      enabled: true,
    });
  }
  const actions: string[] = recipe.actions ?? [];
  project.value = {
    name:
      path
        .split(/[\\/]/)
        .pop()
        ?.replace(/\.qkflash\.json$|\.json$/i, "") ||
      t("app.project.fallbackName"),
    path,
    dirty: false,
    chipModel: model,
    images,
    partitions: (recipe.nand?.partitions ?? []).map((partition: any) => ({
      id: uid(),
      name: String(partition.name ?? "partition"),
      startBlock: Number(partition.start_block ?? 0),
      lastBlock: Number(partition.last_block ?? 0),
      usedBlocks: Number(partition.used_blocks ?? 0),
      imageOffset: Number(partition.image_offset ?? 0),
    })),
    settings: {
      ...defaultProjectSettings(),
      requireIdMatch: recipe.chip?.require_id_match ?? true,
      adaptive: recipe.bus?.adaptive ?? true,
      maxFrequencyKhz: Number(recipe.bus?.max_frequency_khz ?? 72000),
      minFrequencyKhz: Number(recipe.bus?.min_frequency_khz ?? 1000),
      preferredWidth: Number(recipe.bus?.preferred_width ?? 4),
      spiMode: Number(recipe.bus?.spi_mode ?? 0),
      stabilityReads: Number(recipe.bus?.stability_reads ?? 3),
      dataLayout: recipe.nand?.data_layout === "main+oob" ? "main+oob" : "main",
      badBlockPolicy: normalizeBadBlockPolicy(recipe.nand?.bad_block_policy),
      internalEcc: recipe.nand?.internal_ecc ?? true,
      skipBlankPages: recipe.nand?.skip_blank_pages ?? true,
      compareOob: recipe.nand?.compare_oob ?? false,
      verifyFrameBytes: Number(recipe.nand?.verify_frame_bytes ?? 512),
      maxBitErrors: Number(recipe.nand?.max_bit_errors ?? 0),
    },
    actions: {
      preflight: true,
      erase: actions.some((action) => action.startsWith("erase")),
      eraseWholeChip:
        actions.includes("erase-chip") ||
        !actions.some(
          (action) => action === "erase" || action === "erase-if-required",
        ),
      blankCheck: actions.includes("blank-check"),
      program: actions.includes("program"),
      verify: actions.includes("verify"),
    },
  };
  await selectChip(model);
  view.value = "project";
}

async function openProjectFile() {
  try {
    const path = await chooseProject();
    if (!path) return;
    await openProjectPath(path);
  } catch (error) {
    showError(error, locKey("app.stage.project"));
  }
}

async function saveCurrentProject(saveAs = false) {
  try {
    const recipe = buildRecipe();
    await validateProject(recipe);
    const path =
      !saveAs && project.value.path
        ? project.value.path
        : await chooseProjectDestination(project.value.path);
    if (!path) return;
    await saveProject(path, recipe);
    project.value.path = path;
    project.value.name =
      path
        .split(/[\\/]/)
        .pop()
        ?.replace(/\.qkflash\.json$|\.json$/i, "") || project.value.name;
    project.value.dirty = false;
  } catch (error) {
    showError(error, locKey("app.stage.project"));
  }
}

function alignUp(value: number, unit: number): number {
  if (unit <= 1) return Math.max(0, value);
  return Math.ceil(Math.max(0, value) / unit) * unit;
}

function alignmentUnit(kind: "page" | "block"): number {
  const chip = projectChip.value;
  if (!chip) return 0;
  return kind === "block" ? chip.block_size : chip.page_size;
}

function alignmentWarnings(): ValidationIssue[] {
  return validateProjectState().filter(
    (issue) =>
      issue.severity === "warning" &&
      (issue.code === "unaligned-offset" ||
        issue.code === "unaligned-length" ||
        issue.code === "shared-erase-block"),
  );
}

function logAlignmentReminders() {
  const warnings = alignmentWarnings();
  if (!warnings.length) return;
  layout.value.activityCollapsed = false;
  for (const warning of warnings)
    addLog("Warning", locKey("app.stage.project"), warning.message);
}

/** Pack enabled images back-to-back on page or erase-block boundaries. */
function alignProjectImages(kind: "page" | "block") {
  const unit = alignmentUnit(kind);
  if (!unit) {
    addLog(
      "Warning",
      locKey("app.stage.project"),
      locKey("app.log.alignUnavailable", { alignKind: kind }),
    );
    return;
  }
  layout.value.activityCollapsed = false;
  let cursor = 0;
  let changed = 0;
  for (const image of project.value.images) {
    if (!image.enabled) continue;
    const offset = alignUp(cursor, unit);
    if (image.flashOffset !== offset) {
      image.flashOffset = offset;
      changed += 1;
    }
    cursor = offset + image.length;
  }
  project.value.dirty = true;
  addLog(
    "Success",
    locKey("app.stage.project"),
    locKey("app.log.alignApplied", {
      alignKind: kind,
      align: hex(unit),
      count: changed,
    }),
  );
  logAlignmentReminders();
}

async function addProjectImage() {
  try {
    const path = await chooseImage();
    if (!path) return;
    const info = await inspectImage(path);
    const page = projectChip.value?.page_size ?? 0;
    const flashOffset = page > 0 ? alignUp(imageEnd.value, page) : imageEnd.value;
    if (page > 0 && flashOffset !== imageEnd.value) {
      layout.value.activityCollapsed = false;
      addLog(
        "Info",
        locKey("app.stage.project"),
        locKey("app.log.alignNewImage", {
          file: info.fileName,
          address: hex(flashOffset),
          align: hex(page),
        }),
      );
    }
    project.value.images.push({
      id: uid(),
      ...info,
      fileOffset: 0,
      flashOffset,
      length: info.size,
      fill: 255,
      enabled: true,
    });
    project.value.dirty = true;
    logAlignmentReminders();
  } catch (error) {
    showError(error, locKey("app.stage.project"));
  }
}
function updateProjectImage(
  id: string,
  field: keyof ImageInfo,
  value: string | number | boolean,
) {
  const image = project.value.images.find((item) => item.id === id);
  if (!image) return;
  (image as Record<string, unknown>)[field] = value;
  project.value.dirty = true;
}
function moveProjectImage(id: string, direction: -1 | 1) {
  const index = project.value.images.findIndex((image) => image.id === id);
  const target = index + direction;
  if (index < 0 || target < 0 || target >= project.value.images.length) return;
  const list = [...project.value.images];
  [list[index], list[target]] = [list[target], list[index]];
  project.value.images = list;
  project.value.dirty = true;
}
function removeProjectImage(id: string) {
  project.value.images = project.value.images.filter(
    (image) => image.id !== id,
  );
  project.value.dirty = true;
}
function addPartition() {
  const previous =
    project.value.partitions[project.value.partitions.length - 1];
  const start = previous ? previous.lastBlock + 1 : 0;
  project.value.partitions.push({
    id: uid(),
    name: `partition${project.value.partitions.length + 1}`,
    startBlock: start,
    lastBlock: start,
    usedBlocks: 1,
    imageOffset: 0,
  });
  project.value.dirty = true;
}
function updatePartition(
  id: string,
  field: keyof Partition,
  value: string | number,
) {
  const partition = project.value.partitions.find((item) => item.id === id);
  if (!partition) return;
  (partition as Record<string, unknown>)[field] = value;
  project.value.dirty = true;
}
function removePartition(id: string) {
  project.value.partitions = project.value.partitions.filter(
    (partition) => partition.id !== id,
  );
  project.value.dirty = true;
}
function updateProjectSettings(changes: Partial<ProjectSettings>) {
  project.value.settings = { ...project.value.settings, ...changes };
  project.value.dirty = true;
}
function updateProjectAction(
  action: keyof ProjectState["actions"],
  value: boolean,
) {
  project.value.actions[action] = value;
  project.value.dirty = true;
}
function selectProjectChip(model: string) {
  project.value.chipModel = model;
  project.value.dirty = true;
}

async function validateCurrentProject() {
  layout.value.activityCollapsed = false;
  const local = validateProjectState();
  const localErrors = local.filter((issue) => issue.severity === "error");
  const localWarnings = local.filter((issue) => issue.severity === "warning");
  for (const issue of localWarnings)
    addLog("Warning", locKey("app.stage.project"), issue.message);
  if (localErrors.length) {
    for (const issue of localErrors)
      addLog("Error", locKey("app.stage.project"), issue.message);
    errorMessage.value = tn("project.blockingIssues", localErrors.length);
    return;
  }
  try {
    const report = await validateProject(buildRecipe());
    const warnings: string[] = Array.isArray(report?.warnings)
      ? report.warnings
      : [];
    for (const warning of warnings)
      addLog("Warning", locKey("app.stage.project"), warning);
    const end = Number(report?.image_end ?? imageEnd.value);
    addLog(
      "Success",
      locKey("app.stage.project"),
      locKey("app.log.recipeValid", { address: hex(end) }),
    );
    errorMessage.value = "";
  } catch (error) {
    showError(error, locKey("app.stage.project"));
  }
}

async function runCurrentProject() {
  const start = async () => {
    pendingConfirm.value = null;
    try {
      busy.value = true;
      startTimer();
        layout.value.activityCollapsed = false;
      errorMessage.value = "";
      lastRun.value = null;
      stages.value = [];
      progress.value = {
        operation: "project",
        completed: 0,
        total: imageEnd.value,
        bytes_per_second: 0,
        message: t("app.status.startingProject"),
      };
      addLog(
        "Info",
        locKey("app.stage.project"),
        locKey("app.log.projectRunning", {
          /* Empty / default untitled is re-localized when the log renders. */
          name: project.value.name,
        }),
      );
      logAlignmentReminders();
      await nextTick();
      const outcome = await runProject(buildRecipe());
      stages.value = outcome.stages;
      const outcomeSource = finishProgress(outcome.status, outcome.message);
      addLog(
        outcome.status === "success"
          ? "Success"
          : outcome.status === "cancelled"
            ? "Warning"
            : "Error",
        locKey("app.stage.project"),
        locResult(outcomeSource),
      );
      addLog(
        "Info",
        locKey("app.stage.project"),
        locKey("app.log.totalDuration", {
          durationMs: outcome.durationMs,
        }),
      );
      await refreshSnapshot();
    } catch (error) {
      showError(error, locKey("app.stage.project"));
    } finally {
      busy.value = false;
      stopTimer();
    }
  };
  if (settings.value.confirmDestructive && project.value.actions.program) {
    pendingConfirm.value = {
      title: t("app.confirm.runProject.title"),
      message: tn(
        "app.confirm.runProject.message",
        project.value.images.filter((image) => image.enabled).length,
        { chip: project.value.chipModel },
      ),
      label: t("app.confirm.runProject.label"),
      destructive: true,
      action: start,
    };
  } else await start();
}

/* ----------------------------------------------------------------- tools */

async function runBenchmark(request: {
  direction: "in" | "out" | "both";
  total: number;
  verify: boolean;
}) {
  try {
    busy.value = true;
    layout.value.activityCollapsed = false;
    progress.value = {
      operation: "app.stage.tools",
      completed: 0,
      total: request.total,
      bytes_per_second: 0,
      message: "tools.usbThroughput",
    };
    /* Paint the busy chrome before the long WinUSB transfer starts. */
    await nextTick();
    benchmark.value = await runUsbBenchmark(request);
    addLog(
      "Success",
      locKey("app.stage.tools"),
      benchmark.value
        .map((leg) => `${leg.direction} ${leg.mibPerSecond.toFixed(2)} MiB/s`)
        .join("; "),
    );
  } catch (error) {
    showError(error, locKey("app.stage.tools"));
  } finally {
    busy.value = false;
  }
}

async function runDiagnose(request: { length: number; reads: number }) {
  if (!chip.value) return;
  try {
    busy.value = true;
    layout.value.activityCollapsed = false;
    progress.value = {
      operation: "app.stage.tools",
      completed: 0,
      total: Math.max(1, request.reads),
      bytes_per_second: 0,
      message: "tools.readStability",
    };
    await nextTick();
    diagnose.value = await diagnoseTarget({
      model: chip.value.name,
      length: request.length,
      reads: request.reads,
      adaptive: options.value.adaptive,
      maximumClockKhz: options.value.maximumClockKhz,
      preferredWidth: options.value.preferredWidth,
      stabilityReads: options.value.stabilityReads,
      internalEcc: options.value.internalEcc,
    });
    await refreshSnapshot();
    addLog(
      "Success",
      locKey("app.stage.tools"),
      locKey("app.log.diagnosed", {
        passes: diagnose.value.passes,
        crc: diagnose.value.crc32,
        rate: diagnose.value.mibPerSecond.toFixed(2),
      }),
    );
  } catch (error) {
    showError(error, locKey("app.stage.tools"));
  } finally {
    busy.value = false;
  }
}

async function requestFirmwareUpdate() {
  if (!device.value.connected || busy.value) return;
  const path = await chooseFirmwareImage();
  if (!path) return;
  firmwarePath.value = path;
  pendingConfirm.value = {
    title: t("app.confirm.firmware.title"),
    message: t("app.confirm.firmware.message"),
    label: t("app.confirm.firmware.label"),
    destructive: true,
    action: async () => {
      pendingConfirm.value = null;
      try {
        busy.value = true;
        layout.value.activityCollapsed = false;
        progress.value = {
          operation: "app.stage.firmware",
          completed: 0,
          total: 1,
          bytes_per_second: 0,
          message: "app.stage.firmware",
        };
        await nextTick();
        /* Metadata version is unused by Studio; bootloader picks the inactive slot. */
        const snapshot = await updateFirmware(firmwarePath.value, 0);
        addLog(
          "Success",
          locKey("app.stage.firmware"),
          locKey("app.log.firmwareApplied"),
        );
        device.value = snapshot;
        await refreshSnapshot();
        progress.value = idleProgress();
        if (device.value.connected) {
          logConnected();
          if (chip.value) await bringUpTarget();
        } else {
          clearTargetLocalState();
          addLog(
            "Warn",
            locKey("app.stage.firmware"),
            locKey("app.log.firmwareWaitingReconnect"),
          );
        }
      } catch (error) {
        /* Commit may have already rebooted the MCU; drop the stale session. */
        try {
          applyDeviceSnapshot(await disconnectProgrammer());
        } catch {
          device.value = { ...device.value, connected: false };
          clearTargetLocalState();
        }
        showError(error, locKey("app.stage.firmware"));
      } finally {
        busy.value = false;
      }
    },
  };
}

/** Slow backup for missed WM_DEVICECHANGE notifications. */
async function pollProgrammerLink() {
  if (busy.value) return;
  try {
    const present = await programmerIsPresent();
    if (!present && device.value.connected) {
      applyDeviceSnapshot(await pingProgrammer());
      if (!device.value.connected) await refreshSnapshot();
      return;
    }
    if (present && !device.value.connected) {
      await autoConnectProgrammer("arrival");
      return;
    }
    if (device.value.connected) {
      applyDeviceSnapshot(await pingProgrammer());
      if (!device.value.connected) await refreshSnapshot();
    }
  } catch {
    /* ignore poll races while another command holds the lock */
  }
}

async function saveReport() {
  try {
    const path = await chooseReportDestination();
    if (!path) return;
    await saveOperationReport(path);
  } catch (error) {
    showError(error, locKey("app.stage.report"));
  }
}

async function exportLog() {
  try {
    const path = await chooseLogDestination();
    if (!path) return;
    const text = logs.value
      .map(
        (entry) =>
          `${entry.time}\t${entry.level}\t${resolveLogText(entry.stage)}\t${entry.address}\t${resolveLogText(entry.message)}`,
      )
      .join("\r\n");
    await writeTextFile(path, `${text}\r\n`);
  } catch (error) {
    showError(error, locKey("app.stage.log"));
  }
}

/* ------------------------------------------------------------ menu model */

const menus = computed<MenuSpec[]>(() => [
  {
    name: t("menu.file"),
    items: [
      { id: "open-image", label: t("menu.file.openImage"), accel: "Ctrl+O" },
      { id: "save-buffer", label: t("menu.file.saveBuffer"), accel: "Ctrl+S" },
      { id: "fill-buffer", label: t("menu.file.fillBuffer") },
      { separator: true },
      { id: "new-project", label: t("menu.file.newProject"), accel: "Ctrl+N" },
      {
        id: "open-project",
        label: t("menu.file.openProject"),
        accel: "Ctrl+Shift+O",
      },
      { id: "save-project", label: t("menu.file.saveProject") },
      {
        id: "save-project-as",
        label: t("menu.file.saveProjectAs"),
        accel: "Ctrl+Shift+S",
      },
      ...(recentFiles.value.length
        ? ([{ separator: true }] as MenuEntry[]).concat(
            recentFiles.value.map((path, index) => ({
              id: `recent:${path}`,
              label: `${index + 1}  ${path.split(/[\\/]/).pop()}`,
            })),
          )
        : []),
      { separator: true },
      { id: "exit", label: t("menu.file.exit"), accel: "Alt+F4" },
    ],
  },
  {
    name: t("menu.device"),
    items: [
      {
        id: "connection",
        label: device.value.connected
          ? t("menu.device.disconnect")
          : t("menu.device.connect"),
        accel: "F2",
      },
      { id: "detect", label: t("menu.device.detect"), accel: "Ctrl+D" },
      { id: "find-chip", label: t("menu.device.findChip"), accel: "Ctrl+F" },
      { separator: true },
      {
        id: "scan-bad-blocks",
        label: t("menu.device.scanBadBlocks"),
        accel: "Ctrl+B",
      },
      { id: "release", label: t("menu.device.release") },
      { separator: true },
      {
        id: "update-firmware",
        label: t("menu.device.updateFirmware"),
        danger: true,
      },
    ],
  },
  {
    name: t("menu.operation"),
    items: [
      { id: "auto", label: t("menu.operation.auto"), accel: "F9" },
      { separator: true },
      { id: "read", label: t("menu.operation.read"), accel: "Ctrl+R" },
      {
        id: "program",
        label: t("menu.operation.program"),
        accel: "Ctrl+P",
        danger: true,
      },
      { id: "verify", label: t("menu.operation.verify"), accel: "Ctrl+Y" },
      {
        id: "erase",
        label: t("menu.operation.erase"),
        accel: "Ctrl+E",
        danger: true,
      },
      { id: "blank-check", label: t("menu.operation.blankCheck"), accel: "F7" },
      { separator: true },
      { id: "stop", label: t("menu.operation.stop"), accel: "Esc" },
      { id: "options", label: t("menu.operation.options"), accel: "Ctrl+," },
    ],
  },
  {
    name: t("menu.buffer"),
    items: [
      { id: "goto", label: t("menu.buffer.goto"), accel: "Ctrl+G" },
      { id: "find-bytes", label: t("menu.buffer.find"), accel: "Ctrl+K" },
      { id: "find-next", label: t("menu.buffer.findNext"), accel: "F3" },
      { separator: true },
      { id: "select-all", label: t("menu.buffer.selectAll"), accel: "Ctrl+A" },
      { id: "copy-hex", label: t("menu.buffer.copyHex"), accel: "Ctrl+C" },
      { id: "copy-text", label: t("menu.buffer.copyText") },
      { id: "fill-selection", label: t("menu.buffer.fillSelection") },
      { separator: true },
      {
        id: "range-from-selection",
        label: t("menu.buffer.rangeFromSelection"),
      },
    ],
  },
  {
    name: t("menu.settings"),
    items: [
      { id: "preferences", label: t("menu.settings.preferences") },
      { separator: true },
      {
        id: "theme-light",
        label: t("menu.settings.themeLight"),
        checked: settings.value.theme === "light",
      },
      {
        id: "theme-dark",
        label: t("menu.settings.themeDark"),
        checked: settings.value.theme === "dark",
      },
      {
        id: "theme-system",
        label: t("menu.settings.themeSystem"),
        checked: settings.value.theme === "system",
      },
      { separator: true },
      ...LOCALES.map((option) => ({
        id: `language-${option.id}`,
        label: option.label,
        checked: settings.value.language === option.id,
      })),
    ],
  },
  {
    name: t("menu.help"),
    items: [
      { id: "help-workflow", label: t("menu.help.workflow"), accel: "F1" },
      { separator: true },
      { id: "help-about", label: t("menu.help.about") },
    ],
  },
]);

/* A single source of truth for what is greyed out in menus and context menus. */
const disabledCommands = computed(() => {
  const off = new Set<string>();
  const add = (...ids: string[]) => ids.forEach((id) => off.add(id));
  if (busy.value)
    add(
      "open-image",
      "save-buffer",
      "fill-buffer",
      "new-project",
      "open-project",
      "save-project",
      "save-project-as",
      "connection",
      "detect",
      "find-chip",
      "scan-bad-blocks",
      "release",
      "auto",
      "read",
      "program",
      "verify",
      "erase",
      "blank-check",
      "options",
      "fill-selection",
      "reset-layout",
    );
  else add("stop");
  if (!buffer.value)
    add(
      "save-buffer",
      "goto",
      "find-bytes",
      "find-next",
      "select-all",
      "copy-hex",
      "copy-text",
    );
  if (!selection.value)
    add("copy-hex", "copy-text", "fill-selection", "range-from-selection");
  if (!canOperate.value)
    add("auto", "read", "program", "verify", "erase", "blank-check");
  if (!buffer.value) add("program", "verify", "auto");
  if (!device.value.connected)
    add("scan-bad-blocks", "release", "update-firmware");
  if (!isNand.value) add("scan-bad-blocks");
  if (busy.value) add("update-firmware");
  if (!project.value.dirty && project.value.path) add("save-project");
  return off;
});

function openHexMenu(x: number, y: number) {
  hexMenu.value = { x, y };
}

const hexMenuItems = computed<MenuEntry[]>(() => [
  { id: "copy-hex", label: t("menu.buffer.copyHex"), accel: "Ctrl+C" },
  { id: "copy-text", label: t("menu.buffer.copyText") },
  { separator: true },
  { id: "select-all", label: t("menu.buffer.selectAll"), accel: "Ctrl+A" },
  { id: "fill-selection", label: t("menu.buffer.fillSelection") },
  { separator: true },
  { id: "goto", label: t("menu.buffer.goto"), accel: "Ctrl+G" },
  { id: "find-bytes", label: t("menu.buffer.find"), accel: "Ctrl+K" },
  { separator: true },
  { id: "range-from-selection", label: t("menu.buffer.rangeFromSelection") },
]);

async function command(id: string) {
  if (disabledCommands.value.has(id)) return;
  if (id.startsWith("recent:")) {
    const path = id.slice(7);
    try {
      if (/\.json$/i.test(path)) await openProjectPath(path);
      else await openBufferPath(path);
    } catch (error) {
      showError(error, locKey("app.stage.open"));
      recentFiles.value = recentFiles.value.filter((item) => item !== path);
    }
    return;
  }
  switch (id) {
    case "open-image":
      return openBuffer();
    case "save-buffer":
      return saveBufferAs();
    case "fill-buffer":
    case "fill-selection":
      fillOpen.value = true;
      return;
    case "new-project":
      return newProject();
    case "open-project":
      return openProjectFile();
    case "save-project":
      return saveCurrentProject(false);
    case "save-project-as":
      return saveCurrentProject(true);
    case "exit":
      return requestExit();
    case "connection":
      return toggleConnection();
    case "detect":
      detectOpen.value = true;
      return;
    case "find-chip":
      finderOpen.value = true;
      return;
    case "scan-bad-blocks":
      return safeScanBadBlocks();
    case "release":
      return safeReleaseFlash();
    case "update-firmware":
      return requestFirmwareUpdate();
    case "auto":
      return requestOperation("program", true);
    case "read":
    case "program":
    case "verify":
    case "erase":
    case "blank-check":
      return requestOperation(id as Operation);
    case "stop":
      return stopOperation();
    case "options":
      optionsOpen.value = true;
      return;
    case "preferences":
      settingsOpen.value = true;
      return;
    case "goto":
      gotoOpen.value = true;
      return;
    case "find-bytes":
      findOpen.value = true;
      return;
    case "find-next":
      return findNext();
    case "select-all":
      selection.value = { start: 0, end: hexTotal.value };
      return;
    case "copy-hex":
      return copySelection(false);
    case "copy-text":
      return copySelection(true);
    case "range-from-selection":
      return useSelectionAsRange();
    case "view-programmer":
    case "view-project":
    case "view-tools":
      view.value = id.slice(5) as View;
      return;
    case "toggle-activity":
      layout.value.activityCollapsed = !layout.value.activityCollapsed;
      return;
    case "toggle-ascii":
      settings.value.showAscii = !settings.value.showAscii;
      return;
    case "theme-light":
    case "theme-dark":
    case "theme-system":
      settings.value.theme = id.slice(6) as UserSettings["theme"];
      return;
    case "reset-layout":
      layout.value = defaultLayout();
      return;
    case "help-workflow":
      infoKind.value = "help";
      return;
    case "help-about":
      infoKind.value = "about";
      return;
  }
  if (id.startsWith("language-"))
    settings.value.language = id.slice(9) as Locale;
}

/* ------------------------------------------------------------- shortcuts */

const anyDialogOpen = computed(
  () =>
    runOpen.value ||
    detectOpen.value ||
    optionsOpen.value ||
    finderOpen.value ||
    settingsOpen.value ||
    gotoOpen.value ||
    findOpen.value ||
    fillOpen.value ||
    !!infoKind.value ||
    !!pendingConfirm.value,
);

function onGlobalKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && !anyDialogOpen.value && busy.value) {
    event.preventDefault();
    return void stopOperation();
  }
  if (anyDialogOpen.value) return;
  const target = event.target as HTMLElement | null;
  const typing =
    target instanceof HTMLInputElement ||
    target instanceof HTMLSelectElement ||
    target instanceof HTMLTextAreaElement;

  if (!event.ctrlKey && !event.altKey && !event.metaKey) {
    if (typing) return;
    switch (event.key) {
      case "F1":
        event.preventDefault();
        return void command("help-workflow");
      case "F2":
        event.preventDefault();
        return void command("connection");
      case "F3":
        event.preventDefault();
        return void command("find-next");
      case "F7":
        event.preventDefault();
        return void command("blank-check");
      case "F9":
        event.preventDefault();
        return void command("auto");
    }
    return;
  }
  if (!event.ctrlKey || event.altKey) return;
  const key = event.key.toLowerCase();
  const shift = event.shiftKey;
  const map: Record<string, string> = {
    o: shift ? "open-project" : "open-image",
    s: shift ? "save-project-as" : "save-buffer",
    n: "new-project",
    d: "detect",
    f: "find-chip",
    b: "scan-bad-blocks",
    r: "read",
    p: "program",
    y: "verify",
    e: "erase",
    g: "goto",
    k: "find-bytes",
    l: "toggle-activity",
    ",": "options",
    "1": "view-programmer",
    "2": "view-project",
    "3": "view-tools",
  };
  /* Ctrl+A and Ctrl+C belong to the focused control unless the hex view owns it. */
  const inHex = !!target?.closest(".hex-scroll");
  if (key === "a" && inHex) {
    event.preventDefault();
    return void command("select-all");
  }
  if (key === "c" && inHex) {
    event.preventDefault();
    return void command("copy-hex");
  }
  const id = map[key];
  if (!id) return;
  if (typing && !["o", "s", "n", "1", "2", "3", "l"].includes(key)) return;
  event.preventDefault();
  void command(id);
}

/* ------------------------------------------------------------- lifecycle */

async function requestExit() {
  if (await confirmDiscard()) await closeApplication();
}
function confirmDiscard(): Promise<boolean> {
  if (!settings.value.confirmExit || !project.value.dirty)
    return Promise.resolve(true);
  return new Promise((resolve) => {
    let settled = false;
    const finish = (allowed: boolean) => {
      if (settled) return;
      settled = true;
      pendingConfirm.value = null;
      resolve(allowed);
    };
    pendingConfirm.value = {
      title: t("app.confirm.exit.title"),
      message: t("app.confirm.exit.message", {
        name: projectDisplayName(project.value),
      }),
      label: t("app.confirm.exit.label"),
      destructive: true,
      action: () => finish(true),
    };
    const stop = watch(pendingConfirm, (value) => {
      if (value === null) {
        stop();
        finish(false);
      }
    });
  });
}

async function handleDroppedFiles(paths: string[]) {
  const path = paths[0];
  if (!path) return;
  try {
    if (/\.json$/i.test(path)) await openProjectPath(path);
    else await openBufferPath(path);
  } catch (error) {
    showError(error, locKey("app.stage.open"));
  }
}

onMounted(async () => {
  try {
    chips.value = await listChips();
    await refreshSnapshot();
    if (await programmerIsPresent()) await autoConnectProgrammer("startup");
  } catch (error) {
    showError(error, locKey("app.stage.start"));
  }

    disposers.push(
    await onProgrammerPresence((present) => {
      handleProgrammerPresence(present);
    }),
  );
  disposers.push(
    await onProgress((value) => {
      progress.value = {
        ...value,
        operation: value.operation,
        message: value.message || value.operation,
      };
    }),
  );
  disposers.push(
    await onPipelineStage((event) => {
      const existing = stages.value.find((stage) => stage.id === event.id);
      const label = event.label || event.id;
      const address = plan.value ? hex(plan.value.address) : "—";
      if (existing) {
        existing.label = label;
        existing.state = event.state;
        existing.durationMs = event.durationMs;
        existing.message = event.message;
        if (event.state === "running") {
          progress.value = {
            ...progress.value,
            operation: label,
            message: label,
            completed: event.completed,
            total: event.total || progress.value.total,
          };
        } else {
          logStageResult(label, event.state, event.durationMs, address);
        }
      } else {
        stages.value.push({
          id: event.id,
          label,
          state: event.state,
          durationMs: event.durationMs,
          message: event.message,
        });
        if (event.state === "running") {
          progress.value = {
            ...progress.value,
            operation: label,
            message: label,
            completed: event.completed,
            total: event.total || progress.value.total,
          };
        } else if (event.state !== "pending") {
          logStageResult(label, event.state, event.durationMs, address);
        }
      }
    }),
  );
  disposers.push(await onFileDrop(handleDroppedFiles));
  disposers.push(
    await onCloseRequested(
      () => settings.value.confirmExit && project.value.dirty,
      confirmDiscard,
    ),
  );
  window.addEventListener("keydown", onGlobalKeydown);
  /* Backend already polls ~300ms; keep a sparse UI safety net only. */
  connectionPollTimer = window.setInterval(() => {
    void pollProgrammerLink();
  }, 5000);
});

onBeforeUnmount(() => {
  disposers.forEach((dispose) => dispose());
  window.removeEventListener("keydown", onGlobalKeydown);
  stopTimer();
  window.clearInterval(connectionPollTimer);
  connectionPollTimer = undefined;
});
</script>

<template>
  <div class="app-shell" :data-theme="effectiveTheme">
    <MenuBar :menus="menus" :disabled="disabledCommands" @select="command">
      <span class="app-caption"
        ><Icon icon="mdi:memory" />QKFlash {{ app.version }}</span
      >
    </MenuBar>

    <ToolBar
      :operation="operation"
      :busy="busy"
      :connected="device.connected"
      :can-operate="canOperate"
      :has-buffer="!!buffer"
      :is-programmer-view="view === 'programmer'"
      @open="command('open-image')"
      @save="command('save-buffer')"
      @detect="command('detect')"
      @find="command('find-chip')"
      @auto="command('auto')"
      @action="command($event)"
      @stop="command('stop')"
      @options="command('options')"
      @connection="command('connection')"
    />

    <TabStrip
      :view="view"
      :project-dirty="project.dirty"
      @navigate="view = $event"
    />

    <div v-if="errorMessage" class="error-banner" role="alert">
      <Icon icon="mdi:alert-circle" /><span>{{
        errorMessage
      }}</span
      ><button
        type="button"
        :title="$t('app.dismiss')"
        @click="errorMessage = ''"
      >
        <Icon icon="mdi:close" />
      </button>
    </div>

    <div class="work-area">
      <div v-if="view === 'programmer'" class="programmer-grid">
        <ChipPanel
          :style="{ width: `${layout.sidebarWidth}px` }"
          :chips="chips"
          :chip="chip"
          :detected-id="detectedId"
          :busy="busy"
          :kind-filter="kindFilter"
          :vendor-filter="vendorFilter"
          @update-kind="
            kindFilter = $event;
            vendorFilter = '';
          "
          @update-vendor="vendorFilter = $event"
          @select-model="selectChip"
          @detect="command('detect')"
          @find="command('find-chip')"
        />
        <SplitHandle
          orientation="vertical"
          :value="layout.sidebarWidth"
          :min="200"
          :max="360"
          @update="layout.sidebarWidth = $event"
        />
        <HexBuffer
          ref="hexRef"
          :buffer="buffer"
          :chip="chip"
          :device="device"
          :options="options"
          :raw="rawMode"
          :bytes="bufferBytes"
          :window-start="windowStart"
          :total="hexTotal"
          :bytes-per-row="settings.bytesPerRow"
          :font-size="settings.hexFontSize"
          :show-ascii="settings.showAscii"
          :selection="selection"
          :loading="hexLoading"
          :editable="!busy"
          :busy="busy"
          :max-clock-mhz="
            capabilities.maxQspiKhz ? Math.round(capabilities.maxQspiKhz / 1000) : 120
          "
          @request-window="loadWindow"
          @update-selection="selection = $event"
          @edit="editBytes"
          @context-menu="openHexMenu"
          @open-buffer="command('open-image')"
          @update-options="updateOptions"
        />
      </div>

      <ProjectView
        v-else-if="view === 'project'"
        :project="project"
        :chips="chips"
        :chip="projectChip"
        :issues="projectIssues"
        :busy="busy"
        :image-end="imageEnd"
        @new-project="command('new-project')"
        @open="command('open-project')"
        @save="command('save-project')"
        @save-as="command('save-project-as')"
        @select-chip="selectProjectChip"
        @add-image="addProjectImage"
        @remove-image="removeProjectImage"
        @move-image="moveProjectImage"
        @update-image="updateProjectImage"
        @add-partition="addPartition"
        @remove-partition="removePartition"
        @update-partition="updatePartition"
        @update-settings="updateProjectSettings"
        @update-action="updateProjectAction"
        @align-images="alignProjectImages"
        @validate="validateCurrentProject"
        @run="runCurrentProject"
      />

      <ToolsView
        v-else
        :device="device"
        :chip="chip"
        :busy="busy"
        :usb-benchmark="capabilities.usbBenchmark"
        :benchmark="benchmark"
        :diagnose="diagnose"
        @run-benchmark="runBenchmark"
        @run-diagnose="runDiagnose"
        @scan-bad-blocks="command('scan-bad-blocks')"
      />
    </div>

    <SplitHandle
      v-if="!layout.activityCollapsed"
      orientation="horizontal"
      :value="layout.activityHeight"
      :min="80"
      :max="360"
      inverted
      @update="layout.activityHeight = $event"
    />

    <ActivityPane
      :style="
        layout.activityCollapsed
          ? undefined
          : { height: `${layout.activityHeight}px` }
      "
      :entries="logs"
      :summary="activitySummary"
      :has-result="hasReport"
      :collapsed="layout.activityCollapsed"
      :outcome="lastOutcome"
      @clear="logs = []"
      @save-report="saveReport"
      @export-log="exportLog"
      @toggle-collapsed="layout.activityCollapsed = !layout.activityCollapsed"
    />

    <StatusBar
      :status="statusText"
      :tone="statusTone"
      :chip="chip"
      :device="device"
      :progress="progress"
      :percent="progressPercent"
      :outcome="lastOutcome"
      :busy="busy"
      :elapsed-ms="elapsedMs"
    />

    <ContextMenu
      v-if="hexMenu"
      :x="hexMenu.x"
      :y="hexMenu.y"
      :items="hexMenuItems"
      :disabled="disabledCommands"
      @select="command"
      @close="hexMenu = null"
    />

    <DetectDialog
      v-if="detectOpen"
      :busy="busy"
      :outcome="detectOutcome"
      :error="detectError"
      :supported="capabilities.voltageProbe"
      :connected="device.connected"
      :initial-voltage-mv="settings.lastDetectVoltageMv"
      :initial-clock-mhz="Math.round(options.maximumClockKhz / 1000)"
      :max-clock-mhz="
        capabilities.maxQspiKhz ? Math.round(capabilities.maxQspiKhz / 1000) : 120
      "
      @detect="runDetect"
      @apply="applyDetected($event)"
      @update-voltage="settings.lastDetectVoltageMv = $event"
      @close="detectOpen = false"
    />
    <RunDialog
      v-if="runOpen"
      :operation="operation"
      :auto="autoRun"
      :chip="chip"
      :buffer="buffer"
      :plan="plan"
      :plan-error="planError"
      :busy="busy"
      :range-address="wholeChip ? 0 : rangeAddress"
      :range-length="wholeChip ? capacity : rangeLength"
      :input-offset="inputOffset"
      :whole-chip="wholeChip"
      :erase-whole-chip="options.eraseWholeChip"
      :has-selection="!!selection"
      :capacity="capacity"
      @confirm="confirmRun"
      @cancel="runOpen = false"
      @update-range="updateRange"
      @update-input-offset="updateInputOffset"
      @toggle-whole-chip="toggleWholeChip"
      @toggle-erase-whole-chip="toggleEraseWholeChip"
      @use-selection="useSelectionAsRange"
      @options="
        runOpen = false;
        optionsOpen = true;
      "
    />
    <OptionsDialog
      v-if="optionsOpen"
      :options="options"
      :defaults="defaultOptions()"
      :is-nand="isNand"
      :skip-blank-supported="capabilities.skipBlankPages"
      :max-clock-khz="capabilities.maxQspiKhz"
      @save="
        updateOptions($event);
        optionsOpen = false;
      "
      @cancel="optionsOpen = false"
    />
    <ChipFinderDialog
      v-if="finderOpen"
      :chips="chips"
      @select="
        selectChip($event.name);
        finderOpen = false;
      "
      @close="finderOpen = false"
    />
    <SettingsDialog
      v-if="settingsOpen"
      v-model="settings"
      @reset="settings = defaultSettings()"
      @close="settingsOpen = false"
    />
    <GotoDialog
      v-if="gotoOpen"
      :total="hexTotal"
      :current="selection?.start ?? windowStart"
      :block-size="chip?.block_size ?? 0"
      @go="
        selection = { start: $event, end: $event + 1 };
        hexRef?.scrollToAddress($event);
      "
      @close="gotoOpen = false"
    />
    <FindDialog
      v-if="findOpen"
      :searching="searching"
      :status="findStatus"
      @search="runSearch"
      @close="
        findOpen = false;
        findStatus = '';
      "
    />
    <FillDialog
      v-if="fillOpen"
      :selection="selection"
      :buffer-size="buffer?.size ?? 0"
      :capacity="capacity"
      @fill-selection="fillSelection"
      @create-buffer="createFilledBuffer"
      @close="fillOpen = false"
    />
    <ConfirmDialog
      v-if="pendingConfirm"
      :title="pendingConfirm.title"
      :message="pendingConfirm.message"
      :confirm-label="pendingConfirm.label"
      :destructive="pendingConfirm.destructive"
      @confirm="pendingConfirm.action"
      @cancel="pendingConfirm = null"
    />
    <InfoDialog
      v-if="infoKind"
      :title="infoTitle"
      :kind="infoKind"
      :version="app.version"
      @close="infoKind = null"
    />
  </div>
</template>
