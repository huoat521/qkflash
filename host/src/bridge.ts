import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AppSnapshot,
  BenchmarkLeg,
  ChipSummary,
  DetectOutcome,
  DetectRequest,
  DeviceCapabilities,
  DeviceSnapshot,
  DiagnoseOutcome,
  FlashKind,
  ImageInfo,
  OperationPlan,
  OperationProgress,
  PipelineRequest,
  PipelineResult,
  PipelineStageEvent,
  ProjectRunResult,
} from "./types";

export const runningInTauri = "__TAURI_INTERNALS__" in window;

const mockChips: ChipSummary[] = [
  {
    name: "W25N01GV",
    manufacturer: "WINBOND",
    kind: "nand",
    kind_label: "SPI NAND",
    voltage_mv: 3300,
    voltage_label: "3.3 V",
    jedec_id: "EF AA 21",
    total_size: 134217728,
    capacity_label: "128 MiB",
    page_size: 2048,
    oob_size: 64,
    block_size: 131072,
    programmable: true,
    support_reason: "",
    operation_support: "Quad I/O",
  },
  {
    name: "GD5F1GQ4UAYIG",
    manufacturer: "GIGADEVICE",
    kind: "nand",
    kind_label: "SPI NAND",
    voltage_mv: 3300,
    voltage_label: "3.3 V",
    jedec_id: "C8 F1",
    total_size: 134217728,
    capacity_label: "128 MiB",
    page_size: 2048,
    oob_size: 64,
    block_size: 131072,
    programmable: true,
    support_reason: "",
    operation_support: "Quad I/O",
  },
  {
    name: "MX35LF1GE4AB",
    manufacturer: "MACRONIX",
    kind: "nand",
    kind_label: "SPI NAND",
    voltage_mv: 3300,
    voltage_label: "3.3 V",
    jedec_id: "C2 12",
    total_size: 134217728,
    capacity_label: "128 MiB",
    page_size: 2048,
    oob_size: 64,
    block_size: 131072,
    programmable: true,
    support_reason: "",
    operation_support: "Quad Output",
  },
  {
    name: "W25Q128JV",
    manufacturer: "WINBOND",
    kind: "nor",
    kind_label: "SPI NOR",
    voltage_mv: 3300,
    voltage_label: "3.3 V",
    jedec_id: "EF 40 18",
    total_size: 16777216,
    capacity_label: "16 MiB",
    page_size: 256,
    oob_size: 0,
    block_size: 4096,
    programmable: true,
    support_reason: "",
    operation_support: "SFDP · Quad I/O",
  },
  {
    name: "W25Q256JV",
    manufacturer: "WINBOND",
    kind: "nor",
    kind_label: "SPI NOR",
    voltage_mv: 3300,
    voltage_label: "3.3 V",
    jedec_id: "EF 40 19",
    total_size: 33554432,
    capacity_label: "32 MiB",
    page_size: 256,
    oob_size: 0,
    block_size: 4096,
    programmable: true,
    support_reason: "",
    operation_support: "SFDP · 4-byte address",
  },
  {
    name: "MX25L12835F",
    manufacturer: "MACRONIX",
    kind: "nor",
    kind_label: "SPI NOR",
    voltage_mv: 3300,
    voltage_label: "3.3 V",
    jedec_id: "C2 20 18",
    total_size: 16777216,
    capacity_label: "16 MiB",
    page_size: 256,
    oob_size: 0,
    block_size: 4096,
    programmable: true,
    support_reason: "",
    operation_support: "Quad I/O",
  },
];

let browserDevice: DeviceSnapshot = {
  connected: false,
  transport: "WinUSB",
  firmware_version: "",
  active_slot: 0,
  selected_chip: mockChips[0],
  target_enabled: false,
  selected_voltage_mv: 0,
  measured_voltage_mv: 0,
  current_clock_khz: 0,
  read_width: 1,
  program_width: 1,
  bad_blocks: [],
};
const mockCapabilities: DeviceCapabilities = {
  capabilityBits: 0x01f4_0000,
  maxPayload: 65536,
  maxQspiKhz: 72000,
  protocolVersion: 3,
  profileVersion: 4,
  voltageProbe: true,
  skipBlankPages: true,
  usbBenchmark: true,
  flashStream: true,
};
let mockAbort = false;
const progressHandlers = new Set<(progress: OperationProgress) => void>();
const stageHandlers = new Set<(stage: PipelineStageEvent) => void>();

function cloneDevice(): DeviceSnapshot {
  return structuredClone(browserDevice);
}
function wait(milliseconds: number) {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}
function emitProgress(progress: OperationProgress) {
  progressHandlers.forEach((handler) => handler(progress));
}
function emitStage(stage: PipelineStageEvent) {
  stageHandlers.forEach((handler) => handler(stage));
}

export async function getSnapshot(): Promise<AppSnapshot> {
  if (runningInTauri) return invoke("get_app_snapshot");
  return {
    productName: "QKFlash",
    version: "0.1.0",
    norCount: 551,
    nandCount: 263,
    programmableCount: 814,
    device: cloneDevice(),
    capabilities: mockCapabilities,
  };
}

export async function listChips(
  kind?: FlashKind,
  programmableOnly = false,
): Promise<ChipSummary[]> {
  if (runningInTauri)
    return invoke("list_chips", {
      query: { kind: kind ?? null, programmableOnly },
    });
  return mockChips.filter(
    (chip) =>
      (!kind || chip.kind === kind) && (!programmableOnly || chip.programmable),
  );
}

export async function connectProgrammer(): Promise<DeviceSnapshot> {
  if (runningInTauri) return invoke("connect_programmer");
  await wait(180);
  browserDevice = {
    ...browserDevice,
    connected: true,
    firmware_version: "3.6.0",
  };
  return cloneDevice();
}

export async function disconnectProgrammer(): Promise<DeviceSnapshot> {
  if (runningInTauri) return invoke("disconnect_programmer");
  browserDevice = {
    ...browserDevice,
    connected: false,
    target_enabled: false,
    selected_voltage_mv: 0,
    measured_voltage_mv: 0,
    current_clock_khz: 0,
    bad_blocks: [],
  };
  return cloneDevice();
}

export async function pingProgrammer(): Promise<DeviceSnapshot> {
  if (runningInTauri) return invoke("ping_programmer");
  return cloneDevice();
}

export async function programmerIsPresent(): Promise<boolean> {
  if (runningInTauri) return invoke("programmer_is_present");
  return browserDevice.connected;
}

export async function onProgrammerPresence(
  handler: (present: boolean) => void,
): Promise<UnlistenFn> {
  if (!runningInTauri) return () => undefined;
  return listen<{ present: boolean }>("programmer-presence", (event) =>
    handler(!!event.payload?.present),
  );
}

export async function releaseFlash(): Promise<DeviceSnapshot> {
  if (runningInTauri) return invoke("release_flash");
  browserDevice = {
    ...browserDevice,
    current_clock_khz: 0,
    read_width: 1,
    program_width: 1,
  };
  return cloneDevice();
}

export async function configureChip(
  model: string,
  maximumClockKhz = 72000,
  preferredWidth = 4,
  stabilityReads = 3,
  internalEcc = true,
  adaptive = true,
): Promise<DeviceSnapshot> {
  if (runningInTauri)
    return invoke("configure_chip", {
      request: {
        model,
        adaptive,
        maximumClockKhz,
        preferredWidth,
        stabilityReads,
        internalEcc,
      },
    });
  if (!browserDevice.connected) throw new Error("programmer is not connected");
  const selected = mockChips.find((chip) => chip.name === model);
  if (!selected) throw new Error(`${model} is not in the SPI database`);
  await wait(160);
  browserDevice = {
    ...browserDevice,
    selected_chip: selected,
    target_enabled: true,
    selected_voltage_mv: selected.voltage_mv,
    measured_voltage_mv: selected.voltage_mv - 4,
    current_clock_khz: maximumClockKhz,
    read_width: preferredWidth,
    program_width: Math.min(preferredWidth, 4),
  };
  return cloneDevice();
}

export async function probeId(): Promise<string> {
  if (runningInTauri) return invoke("probe_id");
  if (!browserDevice.target_enabled)
    throw new Error("target is not configured");
  return browserDevice.selected_chip?.jedec_id ?? "";
}

export async function detectChip(
  request: DetectRequest,
): Promise<DetectOutcome> {
  if (runningInTauri) return invoke("detect_chip", { request });
  if (!browserDevice.connected) throw new Error("programmer is not connected");
  await wait(320);
  const candidates = mockChips.filter(
    (chip) =>
      chip.voltage_mv === request.voltageMv &&
      (!request.kind || chip.kind === request.kind),
  );
  const matched = candidates[0] ?? null;
  if (matched)
    browserDevice = {
      ...browserDevice,
      selected_chip: matched,
      target_enabled: true,
      selected_voltage_mv: request.voltageMv,
      measured_voltage_mv: request.voltageMv - 8,
    };
  return {
    voltageMv: request.voltageMv,
    measuredVoltageMv: request.voltageMv - 8,
    id: matched?.jedec_id ?? "00 00",
    probeMode: "standard opcode",
    matched: matched?.name ?? null,
    programmable: !!matched?.programmable,
    confirmed: !!matched?.programmable,
    candidates,
  };
}

export async function diagnoseTarget(request: {
  model: string;
  length: number;
  reads: number;
  adaptive: boolean;
  maximumClockKhz: number;
  preferredWidth: number;
  stabilityReads: number;
  internalEcc: boolean;
}): Promise<DiagnoseOutcome> {
  if (runningInTauri) return invoke("diagnose_target", { request });
  await wait(600);
  return {
    model: request.model,
    id: browserDevice.selected_chip?.jedec_id ?? "",
    passes: request.reads,
    bytesPerPass: request.length,
    crc32: "3F2A11C0",
    seconds: 1.34,
    mibPerSecond: 12.4,
    clockKhz: browserDevice.current_clock_khz || 48000,
  };
}

export async function runUsbBenchmark(request: {
  direction: "in" | "out" | "both";
  total: number;
  verify: boolean;
}): Promise<BenchmarkLeg[]> {
  if (runningInTauri) return invoke("run_usb_benchmark", { request });
  await wait(700);
  const legs: BenchmarkLeg[] = [];
  if (request.direction !== "out")
    legs.push({
      direction: "in",
      bytes: request.total,
      seconds: 1.9,
      mibPerSecond: 34.2,
    });
  if (request.direction !== "in")
    legs.push({
      direction: "out",
      bytes: request.total,
      seconds: 2.3,
      mibPerSecond: 28.7,
    });
  return legs;
}

export async function runProject(
  recipe: Record<string, any>,
): Promise<ProjectRunResult> {
  if (runningInTauri) return invoke("run_project", { recipe });
  mockAbort = false;
  const inputs: any[] = recipe.inputs ?? [];
  const stages: ProjectRunResult["stages"] = [];
  const push = (id: string, label: string) => {
    emitStage({
      id,
      label,
      state: "running",
      completed: 0,
      total: 1,
      durationMs: 0,
      message: "Stage started",
    });
    stages.push({ id, label, state: "success", durationMs: 120, message: "Completed" });
    emitStage({
      id,
      label,
      state: "success",
      completed: 1,
      total: 1,
      durationMs: 120,
      message: "Completed",
    });
  };
  const actions: string[] = recipe.actions ?? [];
  const eraseChip = actions.includes("erase-chip");
  const eraseSegments =
    !eraseChip &&
    actions.some(
      (action) => action === "erase" || action === "erase-if-required",
    );
  const blank = actions.includes("blank-check");
  push("preflight", "Preflight safety checks");
  if (eraseChip) {
    await wait(120);
    push("erase-chip", "Erase entire chip");
  }
  if (blank && eraseChip) {
    await wait(120);
    push("blank-check-chip", "Blank-check entire chip");
  }
  for (const [index, input] of inputs.entries()) {
    const name = String(input.file).split(/[\\/]/).pop() ?? "image";
    for (const [id, label, enabled] of [
      ["erase", "Erase", eraseSegments],
      ["blank-check", "Blank-check", blank && !eraseChip],
      ["program", "Program", actions.includes("program")],
    ] as const) {
      if (!enabled) continue;
      await wait(120);
      push(`${id}#${index}`, `${label} ${name}`);
    }
  }
  if (actions.includes("verify")) {
    for (const [index, input] of inputs.entries()) {
      const name = String(input.file).split(/[\\/]/).pop() ?? "image";
      await wait(120);
      push(`verify#${index}`, `Verify ${name}`);
    }
  }
  return {
    status: mockAbort ? "cancelled" : "success",
    durationMs: 1400,
    bytesProcessed: inputs.reduce(
      (total, input) => total + Number(input.length ?? 0),
      0,
    ),
    detectedId: browserDevice.selected_chip?.jedec_id ?? "",
    badBlocks: [...browserDevice.bad_blocks],
    stages,
    message: "Project completed successfully",
    error: null,
  };
}

export async function copyFile(
  source: string,
  destination: string,
): Promise<Omit<ImageInfo, "id" | "fileOffset" | "flashOffset" | "length" | "fill" | "enabled">> {
  if (runningInTauri) return invoke("copy_file", { source, destination });
  return {
    path: destination,
    fileName: destination.split(/[\\/]/).pop() ?? "buffer.bin",
    size: 8 * 1024 * 1024,
    crc32: "3F2A11C0",
  };
}

export async function createFillImage(
  path: string,
  size: number,
  value: number,
): Promise<Omit<ImageInfo, "id" | "fileOffset" | "flashOffset" | "length" | "fill" | "enabled">> {
  if (runningInTauri)
    return invoke("create_fill_image", { path, size, value });
  return {
    path,
    fileName: path.split(/[\\/]/).pop() ?? "fill.bin",
    size,
    crc32: "00000000",
  };
}

export async function scanBadBlocks(): Promise<number[]> {
  if (runningInTauri) return invoke("scan_bad_blocks");
  if (browserDevice.selected_chip?.kind !== "nand") return [];
  await wait(220);
  browserDevice = { ...browserDevice, bad_blocks: [41, 317, 721] };
  return [...browserDevice.bad_blocks];
}

export async function inspectImage(
  path: string,
): Promise<
  Omit<
    ImageInfo,
    "id" | "fileOffset" | "flashOffset" | "length" | "fill" | "enabled"
  >
> {
  if (runningInTauri) return invoke("inspect_image", { path });
  return {
    path,
    fileName: path.split(/[\\/]/).pop() ?? "image.bin",
    size: 120 * 1024 * 1024,
    crc32: "7A31C9E2",
  };
}

export async function readFileRange(
  path: string,
  offset: number,
  length: number,
): Promise<number[]> {
  if (runningInTauri)
    return invoke("read_file_range", { path, offset, length });
  await wait(20);
  return Array.from({ length }, (_, index) =>
    browserFill.has(path)
      ? (browserFill.get(path) as number)
      : (offset + index * 17 + Math.floor(index / 7) * 13) & 0xff,
  );
}

type BufferInfo = Omit<
  ImageInfo,
  "id" | "fileOffset" | "flashOffset" | "length" | "fill" | "enabled"
>;

/* Browser preview keeps just enough state to make edits and fills visible. */
const browserFill = new Map<string, number>();

export async function writeFileRange(
  path: string,
  offset: number,
  bytes: number[],
): Promise<BufferInfo> {
  if (runningInTauri) return invoke("write_file_range", { path, offset, bytes });
  return inspectImage(path);
}

export async function fillFileRange(
  path: string,
  offset: number,
  length: number,
  value: number,
): Promise<BufferInfo> {
  if (runningInTauri)
    return invoke("fill_file_range", { path, offset, length, value });
  browserFill.set(path, value);
  return inspectImage(path);
}

export async function findInFile(
  path: string,
  start: number,
  pattern: number[],
  backwards: boolean,
): Promise<number | null> {
  if (runningInTauri)
    return invoke("find_in_file", { path, start, pattern, backwards });
  await wait(120);
  return backwards ? Math.max(0, start - 4096) : start + 4096;
}

export async function planPipeline(
  request: PipelineRequest,
): Promise<OperationPlan> {
  if (runningInTauri) return invoke("plan_operation", { request });
  const chip = mockChips.find((item) => item.name === request.chipModel);
  if (!chip) throw new Error("select a supported SPI flash model");
  const effectiveLength =
    request.length ||
    (request.inputPath ? 120 * 1024 * 1024 - request.inputOffset : 0);
  if (!effectiveLength)
    throw new Error("operation length must be greater than zero");
  const capacity =
    request.options.raw && chip.kind === "nand" && chip.oob_size > 0
      ? (chip.total_size / Math.max(chip.page_size, 1)) *
        (chip.page_size + chip.oob_size)
      : chip.total_size;
  if (request.address + effectiveLength > capacity)
    throw new Error("operation range exceeds flash capacity");
  if (["program", "verify"].includes(request.operation) && !request.inputPath)
    throw new Error("an input image is required");
  const block = Math.max(chip.block_size, 1);
  const endAddress = request.address + effectiveLength;
  const eraseWholeChip =
    request.operation === "program" &&
    request.options.eraseBeforeProgram &&
    request.options.eraseWholeChip;
  const eraseAddress = eraseWholeChip
    ? 0
    : Math.floor(request.address / block) * block;
  const eraseEnd = eraseWholeChip
    ? chip.total_size
    : Math.ceil(endAddress / block) * block;
  const eraseLabel = eraseWholeChip
    ? "Erase entire chip"
    : "Erase destination blocks";
  const stages = [
    { id: "preflight", label: "Preflight safety checks", destructive: false },
  ];
  if (chip.kind === "nand")
    stages.push({
      id: "bad-block-scan",
      label: "Scan NAND bad blocks",
      destructive: false,
    });
  if (request.operation === "read")
    stages.push({
      id: "read",
      label: "Read flash into buffer",
      destructive: false,
    });
  if (request.operation === "program") {
    if (request.options.eraseBeforeProgram) {
      stages.push({
        id: "erase",
        label: eraseLabel,
        destructive: true,
      });
      if (request.options.blankCheckAfterErase)
        stages.push({
          id: "blank-check",
          label: "Blank-check erased blocks",
          destructive: false,
        });
    }
    stages.push({ id: "program", label: "Program image", destructive: true });
    if (request.options.verifyAfterProgram)
      stages.push({
        id: "verify",
        label: "Verify programmed data",
        destructive: false,
      });
  }
  if (request.operation === "verify")
    stages.push({ id: "verify", label: "Verify image", destructive: false });
  if (request.operation === "blank-check")
    stages.push({
      id: "blank-check",
      label: "Blank-check selected range",
      destructive: false,
    });
  if (request.operation === "erase") {
    stages.push({
      id: "erase",
      label: eraseLabel,
      destructive: true,
    });
    if (request.options.blankCheckAfterErase)
      stages.push({
        id: "blank-check",
        label: "Blank-check erased blocks",
        destructive: false,
      });
  }
  stages.push({
    id: "finalize",
    label: "Release target and finalize report",
    destructive: false,
  });
  const warnings: string[] = [];
  if (eraseWholeChip && effectiveLength < chip.total_size) {
    warnings.push(
      `Full-chip erase selected: 0x00000000..0x${eraseEnd.toString(16).toUpperCase().padStart(8, "0")} (image uses 0x${request.address.toString(16).toUpperCase().padStart(8, "0")}..0x${endAddress.toString(16).toUpperCase().padStart(8, "0")})`,
    );
  } else if (
    !eraseWholeChip &&
    (eraseAddress !== request.address || eraseEnd !== endAddress)
  ) {
    warnings.push(
      `Erase range is expanded to block boundaries: 0x${eraseAddress.toString(16).toUpperCase().padStart(8, "0")}..0x${eraseEnd.toString(16).toUpperCase().padStart(8, "0")}`,
    );
  }
  return {
    valid: true,
    operation: request.operation,
    address: request.address,
    effectiveLength,
    endAddress,
    eraseAddress,
    eraseLength: eraseEnd - eraseAddress,
    stages,
    warnings,
  };
}

export async function executePipeline(
  request: PipelineRequest,
): Promise<PipelineResult> {
  if (runningInTauri) return invoke("execute_pipeline", { request });
  const plan = await planPipeline(request);
  mockAbort = false;
  const startedAtMs = Date.now();
  const stageResults: PipelineResult["stages"] = [];
  let failed: string | null = null;
  for (const stage of plan.stages) {
    if (mockAbort) {
      failed = "operation was cancelled";
      break;
    }
    emitStage({
      id: stage.id,
      label: stage.label,
      state: "running",
      completed: 0,
      total: 1,
      durationMs: 0,
      message: "Stage started",
    });
    const stageStart = performance.now();
    for (let tick = 1; tick <= 5; tick += 1) {
      await wait(80);
      if (mockAbort) break;
      emitProgress({
        operation: stage.label,
        completed: Math.floor((plan.effectiveLength * tick) / 5),
        total: plan.effectiveLength,
        bytes_per_second: 36 * 1024 * 1024,
        message: stage.label,
      });
    }
    if (mockAbort) {
      failed = "operation was cancelled";
      stageResults.push({
        id: stage.id,
        label: stage.label,
        state: "cancelled",
        durationMs: Math.round(performance.now() - stageStart),
        message: failed,
      });
      emitStage({
        id: stage.id,
        label: stage.label,
        state: "cancelled",
        completed: 0,
        total: 1,
        durationMs: Math.round(performance.now() - stageStart),
        message: failed,
      });
      break;
    }
    if (stage.id === "bad-block-scan")
      browserDevice = { ...browserDevice, bad_blocks: [41, 317, 721] };
    const durationMs = Math.round(performance.now() - stageStart);
    stageResults.push({
      id: stage.id,
      label: stage.label,
      state: "success",
      durationMs,
      message: "Completed",
    });
    emitStage({
      id: stage.id,
      label: stage.label,
      state: "success",
      completed: 1,
      total: 1,
      durationMs,
      message: "Completed",
    });
  }
  for (const stage of plan.stages.slice(stageResults.length))
    stageResults.push({
      id: stage.id,
      label: stage.label,
      state: "skipped",
      durationMs: 0,
      message: "Not run",
    });
  const finishedAtMs = Date.now();
  const status = failed ? "cancelled" : "success";
  return {
    status,
    operation: request.operation,
    startedAtMs,
    finishedAtMs,
    durationMs: finishedAtMs - startedAtMs,
    bytesProcessed: failed ? 0 : plan.effectiveLength,
    averageBytesPerSecond: failed
      ? 0
      : Math.round(
          (plan.effectiveLength * 1000) /
            Math.max(1, finishedAtMs - startedAtMs),
        ),
    inputPath: request.inputPath,
    outputPath: request.outputPath,
    expectedId: browserDevice.selected_chip?.jedec_id ?? "",
    detectedId: browserDevice.selected_chip?.jedec_id ?? "",
    measuredVoltageMv: browserDevice.measured_voltage_mv,
    selectedVoltageMv: browserDevice.selected_voltage_mv,
    clockKhz: browserDevice.current_clock_khz,
    readWidth: browserDevice.read_width,
    programWidth: browserDevice.program_width,
    badBlocks: [...browserDevice.bad_blocks],
    stages: stageResults,
    warnings: plan.warnings,
    message: failed ?? `${request.operation} pipeline completed successfully`,
    error: failed,
  };
}

export async function abortOperation(): Promise<void> {
  mockAbort = true;
  if (runningInTauri) await invoke("abort_operation");
}

export async function updateFirmware(
  imagePath: string,
  version: number,
): Promise<DeviceSnapshot> {
  if (runningInTauri)
    return invoke("update_firmware", { request: { imagePath, version } });
  await wait(800);
  browserDevice = {
    ...browserDevice,
    connected: true,
    firmware_version: "6.4.3-at32-b",
    active_slot: browserDevice.active_slot ? 0 : 1,
  };
  return cloneDevice();
}

export async function chooseImage(): Promise<string | null> {
  if (!runningInTauri) return "C:\\Images\\AX1800-firmware.bin";
  const result = await open({
    multiple: false,
    directory: false,
    filters: [{ name: "Flash images", extensions: ["bin", "img", "rom"] }],
  });
  return typeof result === "string" ? result : null;
}

export async function chooseFirmwareImage(): Promise<string | null> {
  if (!runningInTauri)
    return "C:\\Firmware\\qkflash_at32_factory.bin";
  const result = await open({
    multiple: false,
    directory: false,
    filters: [
      { name: "Programmer factory image", extensions: ["bin"] },
      { name: "All files", extensions: ["*"] },
    ],
  });
  return typeof result === "string" ? result : null;
}

export async function chooseReadDestination(
  defaultPath = "flash-read.bin",
): Promise<string | null> {
  if (!runningInTauri) return `C:\\Images\\${defaultPath}`;
  return save({
    filters: [{ name: "Binary image", extensions: ["bin"] }],
    defaultPath,
  });
}

export async function chooseProject(): Promise<string | null> {
  if (!runningInTauri) return "C:\\Projects\\AX1800-Recovery.qkflash.json";
  const result = await open({
    multiple: false,
    directory: false,
    filters: [{ name: "QKFlash project", extensions: ["json"] }],
  });
  return typeof result === "string" ? result : null;
}

export async function chooseProjectDestination(
  currentPath = "",
): Promise<string | null> {
  if (!runningInTauri)
    return currentPath || "C:\\Projects\\New-QKFlash-Project.qkflash.json";
  return save({
    filters: [{ name: "QKFlash project", extensions: ["json"] }],
    defaultPath: currentPath || "project.qkflash.json",
  });
}

export async function chooseReportDestination(): Promise<string | null> {
  if (!runningInTauri) return "C:\\Projects\\operation-report.json";
  return save({
    filters: [{ name: "Operation report", extensions: ["json"] }],
    defaultPath: "operation-report.json",
  });
}

export async function onProgress(
  handler: (progress: OperationProgress) => void,
): Promise<UnlistenFn> {
  if (!runningInTauri) {
    progressHandlers.add(handler);
    return () => progressHandlers.delete(handler);
  }
  return listen<OperationProgress>("operation-progress", (event) =>
    handler(event.payload),
  );
}

export async function onPipelineStage(
  handler: (stage: PipelineStageEvent) => void,
): Promise<UnlistenFn> {
  if (!runningInTauri) {
    stageHandlers.add(handler);
    return () => stageHandlers.delete(handler);
  }
  return listen<PipelineStageEvent>("pipeline-stage", (event) =>
    handler(event.payload),
  );
}

export async function loadProject(path: string): Promise<Record<string, any>> {
  if (runningInTauri) return invoke("load_project", { path });
  return {
    schema: 1,
    chip: {
      model: "W25N01GV",
      type: "spi-nand",
      voltage: "3.3",
      require_id_match: true,
    },
    inputs: [
      {
        file: "C:\\Images\\AX1800-firmware.bin",
        file_offset: 0,
        flash_offset: 2097152,
        length: 125829120,
        fill: 255,
      },
    ],
    bus: {
      adaptive: true,
      max_frequency_khz: 72000,
      min_frequency_khz: 18000,
      preferred_width: 4,
      spi_mode: 0,
      stability_reads: 3,
    },
    actions: [
      "preflight",
      "erase-if-required",
      "blank-check",
      "program",
      "verify",
    ],
    nand: {
      data_layout: "main",
      bad_block_policy: "partition-skip",
      internal_ecc: true,
      skip_blank_pages: true,
      compare_oob: false,
      verify_frame_bytes: 512,
      max_bit_errors: 0,
      partitions: [
        {
          name: "Firmware",
          start_block: 16,
          last_block: 991,
          used_blocks: 960,
          image_offset: 0,
        },
      ],
    },
  };
}

export async function saveProject(
  path: string,
  recipe: Record<string, any>,
): Promise<Record<string, any>> {
  if (runningInTauri) return invoke("save_project", { path, recipe });
  return {
    valid: true,
    warnings: [],
    image_end: recipe.inputs?.[0]?.length ?? 0,
  };
}

export async function validateProject(
  recipe: Record<string, any>,
): Promise<Record<string, any>> {
  if (runningInTauri) return invoke("validate_project", { recipe });
  if (!recipe.inputs?.length) throw new Error("project has no input images");
  return {
    valid: true,
    warnings: [],
    image_end: recipe.inputs.reduce(
      (end: number, input: any) =>
        Math.max(end, Number(input.flash_offset) + Number(input.length || 0)),
      0,
    ),
  };
}

export async function saveOperationReport(path: string): Promise<void> {
  if (runningInTauri) await invoke("save_operation_report", { path });
}

export async function closeApplication(): Promise<void> {
  if (!runningInTauri) return;
  /* Prefer destroy() so we do not re-enter onCloseRequested via close(). */
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().destroy();
}

export async function setWindowTitle(title: string): Promise<void> {
  if (!runningInTauri) {
    document.title = title;
    return;
  }
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().setTitle(title);
}

/**
 * Intercepts the window close button so unsaved work can be confirmed.
 * `confirmClose` resolves true when closing may proceed. The browser fallback
 * cannot await a dialog, so it falls back to the synchronous `hasUnsavedWork`.
 */
export async function onCloseRequested(
  hasUnsavedWork: () => boolean,
  confirmClose: () => Promise<boolean> | boolean,
): Promise<UnlistenFn> {
  if (!runningInTauri) {
    const guard = (event: BeforeUnloadEvent) => {
      if (hasUnsavedWork()) event.preventDefault();
    };
    window.addEventListener("beforeunload", guard);
    return () => window.removeEventListener("beforeunload", guard);
  }
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const appWindow = getCurrentWindow();
  return appWindow.onCloseRequested(async (event) => {
    /* Keep the window alive while the confirm dialog is shown. Tauri then
     * destroys it automatically when preventDefault was not called. */
    const allowed = await confirmClose();
    if (!allowed) event.preventDefault();
  });
}

export async function onFileDrop(
  handler: (paths: string[]) => void,
): Promise<UnlistenFn> {
  if (!runningInTauri) return () => undefined;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow().onDragDropEvent((event) => {
    if (event.payload.type === "drop") handler(event.payload.paths);
  });
}

export async function chooseLogDestination(): Promise<string | null> {
  if (!runningInTauri) return "C:\\Projects\\qkflash-log.txt";
  return save({
    filters: [{ name: "Text log", extensions: ["txt", "log"] }],
    defaultPath: "qkflash-log.txt",
  });
}

export async function writeTextFile(
  path: string,
  contents: string,
): Promise<void> {
  if (!runningInTauri) return;
  const bytes = [...new TextEncoder().encode(contents)];
  await invoke("create_fill_image", { path, size: bytes.length, value: 0 });
  await invoke("write_file_range", { path, offset: 0, bytes });
}

export async function copyToClipboard(text: string): Promise<void> {
  await navigator.clipboard?.writeText(text);
}
