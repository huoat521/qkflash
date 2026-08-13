import type { Namespace } from "../i18n";

/** The central hex buffer view and its context menu. */
export const hex: Namespace = {
  en: {
    "hex.noBuffer": "No buffer",
    "hex.openImage": "Open an image…",
    "hex.origin.device": "read from flash",
    "hex.origin.file": "loaded from file",

    "hex.placeholder.buffer": "Open an image, fill a buffer, or read the flash.",
    "hex.placeholder.noWindow": "No data is loaded for this window.",
    "hex.loading": "Reading…",

    "hex.status.offset": "Offset 0x{address}",
    "hex.status.selected": "Selected 0x{start} – 0x{end} · {count} byte ({size})",
    "hex.status.selected.plural": "Selected 0x{start} – 0x{end} · {count} bytes ({size})",
    "hex.status.noSelection": "No selection",
    "hex.status.rawPage": "Raw page {page} + {oob} B",
    "hex.status.bytesPerRow": "{count} bytes/row",
    "hex.status.bytesPerRowAuto": "{count} bytes/row (auto)",
    "hex.status.addressable": "{size} addressable",
  },
  "zh-CN": {
    "hex.noBuffer": "无缓冲区",
    "hex.openImage": "打开数据…",
    "hex.origin.device": "从闪存读取",
    "hex.origin.file": "从文件加载",

    "hex.placeholder.buffer": "打开数据、填充缓冲区，或读取闪存。",
    "hex.placeholder.noWindow": "此窗口没有已加载的数据。",
    "hex.loading": "读取中…",

    "hex.status.offset": "偏移 0x{address}",
    "hex.status.selected": "已选 0x{start} – 0x{end} · {count} 字节（{size}）",
    "hex.status.selected.plural": "已选 0x{start} – 0x{end} · {count} 字节（{size}）",
    "hex.status.noSelection": "无选区",
    "hex.status.rawPage": "原始页 {page} + {oob} B",
    "hex.status.bytesPerRow": "{count} 字节/行",
    "hex.status.bytesPerRowAuto": "{count} 字节/行（自动）",
    "hex.status.addressable": "可寻址 {size}",
  },
};
