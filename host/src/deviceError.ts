/**
 * Turn device/protocol error strings into localized human-readable text.
 * Host messages already include reasons; this remaps status/fault/opcode tags
 * so the UI can show Chinese (or clearer English) instead of bare status 10.
 */

const TAG_RE =
  /\[status=(\d+)(?: detail=(\d+))? op=0x([0-9A-Fa-f]{1,2})?\]\s*$/;
const LEGACY_STATUS_RE = /\bstatus(?:\s*(?:=|:)?\s*|\s+)(\d+)\b/i;

export type TranslateFn = (key: string, params?: Record<string, string | number>) => string;

function opcodeKey(opcode: number): string {
  const map: Record<number, string> = {
    0x01: "getCaps",
    0x02: "getVersion",
    0x10: "setProfile",
    0x11: "probeId",
    0x12: "scanBadBlocks",
    0x13: "readSfdp",
    0x14: "usbBenchmark",
    0x15: "usbStreamBegin",
    0x16: "usbStreamStatus",
    0x17: "flashReadStreamBegin",
    0x18: "flashReadStreamStatus",
    0x19: "flashWriteStreamBegin",
    0x1a: "flashWriteStreamStatus",
    0x20: "read",
    0x21: "program",
    0x22: "erase",
    0x23: "verify",
    0x24: "readRaw",
    0x25: "programRaw",
    0x2f: "abort",
    0x30: "targetEnable",
    0x31: "getTargetState",
    0x32: "releaseFlash",
    0x33: "autoProbeId",
    0x40: "rebootBootloader",
    0x41: "fwBegin",
    0x42: "fwData",
    0x43: "fwCommit",
  };
  return map[opcode] ?? "unknown";
}

function statusKey(status: number): string {
  const map: Record<number, string> = {
    6: "unsupported",
    7: "invalidArgument",
    8: "notConfigured",
    9: "busy",
    10: "ioError",
    11: "timeout",
    12: "cancelled",
    13: "voltageMismatch",
    14: "verifyFailed",
    15: "notBlank",
  };
  return map[status] ?? "generic";
}

function faultKey(detail: number): string | null {
  const map: Record<number, string> = {
    1: "generic",
    2: "notConfigured",
    3: "qspi",
    4: "timeout",
    5: "profile",
    6: "reset",
    7: "feature",
    8: "pageRead",
    9: "data",
    10: "program",
    11: "erase",
    12: "probe",
    13: "busyWait",
    14: "abort",
    15: "badBlockScan",
  };
  return map[detail] ?? null;
}

export function localizeDeviceError(raw: string, t: TranslateFn): string {
  const trimmed = raw.trim();
  const tag = trimmed.match(TAG_RE);
  if (tag) {
    const status = Number(tag[1]);
    const detail = tag[2] !== undefined ? Number(tag[2]) : 0;
    const opcode = tag[3] !== undefined ? Number.parseInt(tag[3], 16) : 0;
    const statusText = t(`app.error.device.status.${statusKey(status)}`);
    const opText =
      opcode !== 0
        ? t(`app.error.device.op.${opcodeKey(opcode)}`)
        : t("app.error.device.op.unknown");
    const opcodeHex = `0x${opcode.toString(16).toUpperCase().padStart(2, "0")}`;
    let reason = "";
    if (status === 10 && detail > 0) {
      if (opcode === 0x41 || opcode === 0x42 || opcode === 0x43) {
        reason = t("app.error.device.fault.firmwareUpdate");
      } else {
        const fault = faultKey(detail);
        reason = fault ? t(`app.error.device.fault.${fault}`) : "";
      }
    } else if (status === 13 && detail > 0) {
      reason = t("app.error.device.extra.measuredMv", { mv: detail });
    } else if (status === 14 && detail > 0) {
      reason = t("app.error.device.extra.mismatchAt", {
        address: `0x${detail.toString(16).toUpperCase()}`,
      });
    } else if (status === 15 && detail > 0) {
      reason = t("app.error.device.extra.notBlankAt", {
        address: `0x${detail.toString(16).toUpperCase()}`,
      });
    } else if (status === 8) {
      reason = t("app.error.device.extra.needProfile");
    } else if (status === 9) {
      reason = t("app.error.device.extra.busyHint");
    }
    if (reason && detail > 0) {
      return t("app.error.device.withFault", {
        op: opText,
        status: statusText,
        fault: reason,
        code: status,
        detail,
        opcode: opcodeHex,
      });
    }
    if (reason) {
      return t("app.error.device.withReason", {
        op: opText,
        status: statusText,
        fault: reason,
        code: status,
        opcode: opcodeHex,
      });
    }
    return t("app.error.device.withStatus", {
      op: opText,
      status: statusText,
      code: status,
      opcode: opcodeHex,
    });
  }

  const legacy = trimmed.match(LEGACY_STATUS_RE);
  if (legacy) {
    const status = Number(legacy[1]);
    return t("app.error.device.legacy", {
      status: t(`app.error.device.status.${statusKey(status)}`),
      code: status,
      raw: trimmed,
    });
  }

  return trimmed;
}
