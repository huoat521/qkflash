export type FlashKind = "nor" | "nand";
export type View = "programmer" | "project" | "tools";
export type Operation = "read" | "program" | "verify" | "erase" | "blank-check";
export type StageState =
  "pending" | "running" | "success" | "failed" | "cancelled" | "skipped";

export interface ChipSummary {
  name: string;
  manufacturer: string;
  kind: FlashKind;
  kind_label: string;
  voltage_mv: number;
  voltage_label: string;
  jedec_id: string;
  total_size: number;
  capacity_label: string;
  page_size: number;
  oob_size: number;
  block_size: number;
  programmable: boolean;
  support_reason: string;
  operation_support: string;
}

export interface DeviceSnapshot {
  connected: boolean;
  transport: string;
  firmware_version: string;
  active_slot: number;
  selected_chip: ChipSummary | null;
  target_enabled: boolean;
  selected_voltage_mv: number;
  measured_voltage_mv: number;
  current_clock_khz: number;
  read_width: number;
  program_width: number;
  nand_ecc_enabled?: boolean | null;
  bad_blocks: number[];
}

export interface DeviceCapabilities {
  capabilityBits: number;
  maxPayload: number;
  maxQspiKhz: number;
  protocolVersion: number;
  profileVersion: number;
  voltageProbe: boolean;
  skipBlankPages: boolean;
  usbBenchmark: boolean;
  flashStream: boolean;
}

export interface AppSnapshot {
  productName: string;
  version: string;
  norCount: number;
  nandCount: number;
  programmableCount: number;
  device: DeviceSnapshot;
  capabilities: DeviceCapabilities;
}

/** A file-backed working buffer: the hex view reads windows from `path`. */
export interface BufferState {
  path: string;
  fileName: string;
  size: number;
  crc32: string;
  origin: "file" | "device";
}

export interface ImageInfo {
  id: string;
  path: string;
  fileName: string;
  size: number;
  crc32: string;
  fileOffset: number;
  flashOffset: number;
  length: number;
  fill: number;
  enabled: boolean;
}

/**
 * Ad-hoc runs accept everything the CLI does. "physical" is deliberately not
 * part of ProjectBadBlockPolicy: the project recipe schema rejects it.
 */
export type BadBlockPolicy =
  "stop" | "skip-globally" | "partition-skip" | "physical";
export type ProjectBadBlockPolicy = Exclude<BadBlockPolicy, "physical">;

export interface PipelineOptions {
  adaptive: boolean;
  maximumClockKhz: number;
  preferredWidth: number;
  stabilityReads: number;
  requireIdMatch: boolean;
  voltageToleranceMv: number;
  eraseBeforeProgram: boolean;
  eraseWholeChip: boolean;
  blankCheckAfterErase: boolean;
  verifyAfterProgram: boolean;
  skipBlankPages: boolean;
  internalEcc: boolean;
  raw: boolean;
  badBlockPolicy: BadBlockPolicy;
  releaseOnComplete: boolean;
}

export interface PipelineRequest {
  operation: Operation;
  chipModel: string;
  address: number;
  length: number;
  inputPath: string | null;
  inputOffset: number;
  outputPath: string | null;
  partitions: Array<{ name: string; start: number; length: number }>;
  options: PipelineOptions;
}

export interface PipelineStageSpec {
  id: string;
  label: string;
  destructive: boolean;
}

export interface OperationPlan {
  valid: boolean;
  operation: Operation;
  address: number;
  effectiveLength: number;
  endAddress: number;
  eraseAddress: number;
  eraseLength: number;
  stages: PipelineStageSpec[];
  warnings: string[];
}

export interface PipelineStageEvent {
  id: string;
  /** Stable display name from the backend (action + image file when relevant). */
  label: string;
  state: StageState;
  completed: number;
  total: number;
  durationMs: number;
  message: string;
}

export interface PipelineStageResult {
  id: string;
  label: string;
  state: StageState;
  durationMs: number;
  message: string;
}

export interface PipelineResult {
  status: "success" | "failed" | "cancelled";
  operation: Operation;
  startedAtMs: number;
  finishedAtMs: number;
  durationMs: number;
  bytesProcessed: number;
  averageBytesPerSecond: number;
  inputPath: string | null;
  outputPath: string | null;
  expectedId: string;
  detectedId: string;
  measuredVoltageMv: number;
  selectedVoltageMv: number;
  clockKhz: number;
  readWidth: number;
  programWidth: number;
  nandEccEnabled?: boolean | null;
  badBlocks: number[];
  stages: PipelineStageResult[];
  warnings: string[];
  message: string;
  error: string | null;
  errorCode?: string | null;
  errorDetails?: unknown;
}

export interface ProjectRunResult {
  status: "success" | "failed" | "cancelled";
  durationMs: number;
  bytesProcessed: number;
  detectedId: string;
  badBlocks: number[];
  stages: PipelineStageResult[];
  message: string;
  error: string | null;
}

export interface OperationProgress {
  operation: string;
  completed: number;
  total: number;
  bytes_per_second: number;
  message: string;
}

export interface DetectRequest {
  voltageMv: 1800 | 3300;
  kind: FlashKind | null;
  idLength: number;
  internalEcc: boolean;
  /** Max QSPI clock used when confirming a matched chip (kHz). */
  maximumClockKhz: number;
}

export interface DetectOutcome {
  voltageMv: number;
  measuredVoltageMv: number;
  id: string;
  probeMode: string;
  matched: string | null;
  programmable: boolean;
  confirmed: boolean;
  candidates: ChipSummary[];
}

export interface DiagnoseOutcome {
  model: string;
  id: string;
  passes: number;
  bytesPerPass: number;
  crc32: string;
  seconds: number;
  mibPerSecond: number;
  clockKhz: number;
}

export interface BenchmarkLeg {
  direction: "in" | "out";
  bytes: number;
  seconds: number;
  mibPerSecond: number;
}

export interface Partition {
  id: string;
  name: string;
  startBlock: number;
  lastBlock: number;
  usedBlocks: number;
  imageOffset: number;
}

/** Recipe-level knobs. These are stored with the project, not with the app. */
export interface ProjectSettings {
  requireIdMatch: boolean;
  adaptive: boolean;
  maxFrequencyKhz: number;
  minFrequencyKhz: number;
  preferredWidth: number;
  spiMode: number;
  stabilityReads: number;
  dataLayout: "main" | "main+oob";
  badBlockPolicy: ProjectBadBlockPolicy;
  internalEcc: boolean;
  skipBlankPages: boolean;
  compareOob: boolean;
  verifyFrameBytes: number;
  maxBitErrors: number;
}

export interface ProjectState {
  name: string;
  path: string;
  dirty: boolean;
  chipModel: string;
  images: ImageInfo[];
  partitions: Partition[];
  settings: ProjectSettings;
  actions: {
    preflight: boolean;
    erase: boolean;
    /** When erase is on, erase the whole chip once instead of each image range. */
    eraseWholeChip: boolean;
    blankCheck: boolean;
    program: boolean;
    verify: boolean;
  };
}

export interface ValidationIssue {
  severity: "error" | "warning" | "info";
  field: string;
  message: string;
  /** Stable id for filtering (e.g. alignment warnings). */
  code?: string;
}

/** "auto" fits as many byte columns as the hex pane can show. */
export type BytesPerRow = "auto" | 8 | 16 | 32 | 64;

export interface UserSettings {
  language: "en" | "zh-CN";
  theme: "light" | "dark" | "system";
  autoConnect: boolean;
  confirmDestructive: boolean;
  rejectVoltageMismatch: boolean;
  releaseOnDisconnect: boolean;
  confirmExit: boolean;
  bytesPerRow: BytesPerRow;
  hexFontSize: number;
  showAscii: boolean;
  logLimit: number;
  lastDetectVoltageMv: 1800 | 3300;
}

export interface LayoutState {
  sidebarWidth: number;
  activityHeight: number;
  activityCollapsed: boolean;
}

/** Half-open byte range [start, end) inside the active buffer. */
export interface HexSelection {
  start: number;
  end: number;
}

export interface MenuItemSpec {
  id: string;
  label: string;
  accel?: string;
  checked?: boolean;
  danger?: boolean;
}

export type MenuEntry = MenuItemSpec | { separator: true };

export interface MenuSpec {
  /**
   * Win32-style title where `&` marks the Alt accelerator, as in `&File` or
   * `文件(&F)`. Marking the letter rather than storing an index lets a
   * translation move the accelerator without touching the caller.
   */
  name: string;
  items: MenuEntry[];
}

/**
 * Log text is stored as a catalog key / pipeline source and only resolved
 * when rendered, so switching UI language updates existing log lines.
 */
export type LocString =
  | string
  | { key: string; params?: Record<string, string | number> }
  | { kind: "stage"; source: string }
  | { kind: "result"; source: string };

export interface LogEntry {
  id: number;
  time: string;
  level: "Info" | "Warning" | "Error" | "Success";
  stage: LocString;
  address: string;
  message: LocString;
}
